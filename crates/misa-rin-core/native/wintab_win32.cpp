// Optional WinTab 1.1 input for the Windows drawing surface. A single context
// follows activation of the owning HWND. All callbacks run on its UI thread.
// ABI reference: Wacom-Developer/wacom-device-kit-windows, WintabSDK/{WINTAB,PKTDEF}.H.
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>
#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <memory>
#include <thread>

#ifdef _MSC_VER
#pragma comment(lib, "comctl32.lib")
#endif

namespace {
using Context = HANDLE;
struct LogContext {
    WCHAR name[40];
    UINT options, status, locks, message, device, rate;
    DWORD data, mode, move, buttonsDown, buttonsUp;
    LONG inOrigin[3], inExtent[3], outOrigin[3], outExtent[3];
    DWORD sensitivity[3];
    BOOL systemMode;
    int systemOrigin[2], systemExtent[2];
    DWORD systemSensitivity[2];
};
struct Axis { LONG min, max; UINT units; DWORD resolution; };
struct Packet {
    UINT status;
    DWORD time, buttons;
    LONG x, y;
    UINT pressure;
    // Absent on drivers that don't advertise PK_ORIENTATION.
    int azimuth, altitude, twist;
};
static_assert(sizeof(LogContext) == 212 && sizeof(Axis) == 16 && sizeof(Packet) == 36);

constexpr UINT kSystemContext = 4, kDevices = 100;
constexpr UINT kPacketData = 6, kPressure = 15, kOrientation = 17;
constexpr DWORD kFields = 0x0002 | 0x0004 | 0x0040 | 0x0080 | 0x0100 | 0x0400;
constexpr DWORD kAngles = 0x1000;
constexpr UINT kMessages = 0x0004, kSystem = 0x0001, kInvert = 0x0010;
constexpr UINT kPacket = 0x7ff0, kClose = kPacket + 2, kProximity = kPacket + 5,
               kInfoChange = kPacket + 6;
constexpr double kPi = 3.14159265358979323846;
enum Phase : uint32_t { Down, Move, Up, Interrupted };
// phase, screen pixels, normalized pressure, tilt in degrees, twist in degrees,
// timestamp in milliseconds and inverted tip. False on Down leaves the entire
// contact with the standard Windows pointer path.
using Deliver = bool (*)(void*, uint32_t, double, double, double, double, double,
                         double, uint64_t, bool);

struct Mapping {
    Axis pressure{}, angles[3]{};
    double originX = 0, originY = 0, scaleX = 1, scaleY = 1;
    bool orientation = false;

    bool configure(const LogContext& ctx) {
        if (pressure.max <= pressure.min || ctx.outExtent[0] == 0 || ctx.outExtent[1] == 0 ||
            ctx.systemExtent[0] <= 0 || ctx.systemExtent[1] <= 0) return false;
        scaleX = double(ctx.systemExtent[0]) / ctx.outExtent[0];
        scaleY = double(ctx.systemExtent[1]) / std::abs(double(ctx.outExtent[1]));
        originX = ctx.systemOrigin[0] - ctx.outOrigin[0] * scaleX;
        originY = ctx.systemOrigin[1];
        if (ctx.outExtent[1] > 0) {
            // Drivers insisting on a positive extent use the tablet's Y-up axis.
            originY += ctx.systemExtent[1];
            scaleY = -scaleY;
        }
        originY -= ctx.outOrigin[1] * scaleY;
        orientation = (ctx.data & kAngles) != 0;
        return true;
    }

    static double degrees(int value, const Axis& axis) {
        // TU_CIRCLE resolution is fixed-point counts per revolution. Older
        // tablets sometimes report only the standard tenths-of-a-degree unit.
        if (axis.units == 3 && axis.resolution)
            return value * (360.0 * 65536.0 / axis.resolution);
        return value / 10.0;
    }

    void tilt(const Packet& p, double& x, double& y, double& twist) const {
        x = y = twist = 0;
        if (!orientation) return;
        if (angles[2].max > angles[2].min)
            twist = std::fmod(degrees(p.twist, angles[2]) + 360.0, 360.0);
        if (angles[0].max <= angles[0].min || angles[1].max <= angles[1].min) return;
        double a = degrees(p.azimuth, angles[0]) * kPi / 180;
        double h = std::min(90.0, std::abs(degrees(p.altitude, angles[1]))) * kPi / 180;
        double horizontal = std::cos(h), vertical = std::sin(h);
        x = std::atan2(std::sin(a) * horizontal, vertical) * 180 / kPi;
        y = std::atan2(-std::cos(a) * horizontal, vertical) * 180 / kPi;
    }
};

struct Contact {
    void* user;
    Deliver deliver;
    bool touching = false, owned = false, inverted = false;
    uint64_t lastTime = 0;

    void interrupt() {
        bool notify = owned;
        touching = owned = false;
        if (notify && deliver) deliver(user, Interrupted, 0, 0, 0, 0, 0, 0, lastTime, inverted);
    }

    void packet(const Mapping& m, const Packet& p) {
        if (!deliver) return;
        double pressure = std::clamp((double(p.pressure) - m.pressure.min) /
            (double(m.pressure.max) - m.pressure.min), 0.0, 1.0);
        bool down = pressure > 0 || (p.buttons & 1u);
        Phase phase = !touching ? Down : (down ? Move : Up);
        if (!touching && !down) return;
        touching = down;
        if (phase == Down) {
            // Keep side-button clicks, panning and modified mouse gestures on
            // the existing routed-event path. Don't adopt a rejected contact
            // later when it crosses from a toolbar into the canvas.
            if (p.buttons & ~1u) return;
            inverted = (p.status & kInvert) != 0 || (m.orientation && p.altitude < 0);
        } else if (!owned) {
            return;
        }
        // PK_TIME is a wrapping system millisecond counter. Preserve packet
        // intervals (including equal timestamps) across the 49-day boundary.
        const auto now = GetTickCount64();
        auto time = p.time ? now - DWORD(DWORD(now) - p.time) : now;
        if (time > now || now - time > 60000) time = now;
        lastTime = std::max<uint64_t>(lastTime, time);
        double tx, ty, twist;
        m.tilt(p, tx, ty, twist);
        if (phase == Up) owned = false;
        bool accepted = deliver(user, phase, m.originX + p.x * m.scaleX,
            m.originY + p.y * m.scaleY, pressure, tx, ty, twist, lastTime, inverted);
        if (phase == Down) owned = accepted;
    }
};

struct Driver {
    HMODULE module = nullptr;
    UINT (WINAPI *info)(UINT, UINT, void*) = nullptr;
    Context (WINAPI *open)(HWND, LogContext*, BOOL) = nullptr;
    BOOL (WINAPI *close)(Context) = nullptr;
    BOOL (WINAPI *get)(Context, LogContext*) = nullptr;
    BOOL (WINAPI *enable)(Context, BOOL) = nullptr;
    BOOL (WINAPI *overlap)(Context, BOOL) = nullptr;
    BOOL (WINAPI *queueSize)(Context, int) = nullptr;
    int (WINAPI *packets)(Context, int, void*) = nullptr;
    Mapping mapping;
    LogContext config{};
    std::atomic<bool> ready{false};
    ~Driver() { if (module) FreeLibrary(module); }

    template<typename Fn> bool resolve(Fn& fn, const char* name) {
        fn = reinterpret_cast<Fn>(GetProcAddress(module, name));
        return fn != nullptr;
    }

    template<typename T> bool query(UINT category, UINT item, T& value) const {
        return info(category, item, nullptr) == sizeof(T) &&
               info(category, item, &value) == sizeof(T);
    }

    bool sameDeviceSetup(const Driver& other) const {
        // Both SDK structures have a fixed, padding-free layout. Compare the
        // requested settings, not the possibly rounded extents from WTGet.
        return module == other.module &&
               std::memcmp(&config, &other.config, sizeof(config)) == 0 &&
               std::memcmp(&mapping.pressure, &other.mapping.pressure, sizeof(Axis)) == 0 &&
               std::memcmp(mapping.angles, other.mapping.angles, sizeof(mapping.angles)) == 0;
    }

    bool probe() {
        module = LoadLibraryExW(L"Wintab32.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
        if (!module || !resolve(info, "WTInfoW") || !resolve(open, "WTOpenW") ||
            !resolve(close, "WTClose") || !resolve(get, "WTGetW") ||
            !resolve(enable, "WTEnable") || !resolve(overlap, "WTOverlap") ||
            !resolve(packets, "WTPacketsGet") || !info(0, 0, nullptr)) return false;
        resolve(queueSize, "WTQueueSizeSet");
        UINT count = 0;
        if (!query(1, 4, count) || !count || !query(kSystemContext, 0, config)) return false;
        UINT device = kDevices + (config.device < count ? config.device : 0);
        if (!query(device, kPressure, mapping.pressure) ||
            mapping.pressure.max <= mapping.pressure.min) return false;
        DWORD supported = 0;
        bool angles = query(device, kPacketData, supported) && (supported & kAngles) &&
                      query(device, kOrientation, mapping.angles);
        config.message = kPacket;
        config.options |= kSystem | kMessages;
        config.data = config.move = kFields | (angles ? kAngles : 0);
        config.mode = 0; // Absolute buttons, positions and pressure.
        config.buttonsUp = config.buttonsDown;
        // Preserve the driver's tablet crop and monitor mapping. Request 1/64
        // pixel output, accounting for any rounding the driver reports back.
        for (int i = 0; i < 2; ++i) {
            int extent = config.systemExtent[i];
            if (extent <= 0 || extent > LONG_MAX / 64) return false;
            config.outOrigin[i] = 0;
            config.outExtent[i] = extent * (i ? -64 : 64);
        }
        return true;
    }
};

// The DLL and device query can take hundreds of milliseconds with a sleeping
// tablet service. A worker owns only the probe, never the window or canvas.
// A registered message publishes it on the UI thread without a blocking join.
UINT readyMessage() {
    static UINT id = RegisterWindowMessageW(L"com.misarin.studio.WintabReady");
    return id;
}
struct Tablet;
using Owner = std::shared_ptr<Tablet>;
struct Tablet {
    HWND window;
    Contact contact;
    std::shared_ptr<Driver> driver, pending;
    Context context = nullptr;
    UINT_PTR ticket = 0;
    bool enabled = false, draining = false, rescan = false;

    Tablet(HWND hwnd, void* user, Deliver deliver) : window(hwnd), contact{user, deliver} {}

    void shutdown() {
        contact.interrupt();
        auto old = context;
        context = nullptr;
        enabled = false;
        if (old) driver->close(old);
        driver.reset();
    }

    void discover() noexcept {
        if (!window) return;
        if (pending) {
            // The probe may already have read the old device count or mapping.
            // Coalesce notifications without dropping the last hot-plug.
            rescan = true;
            return;
        }
        try {
            static std::atomic<UINT_PTR> next{0};
            ticket = ++next;
            pending = std::make_shared<Driver>();
            std::thread([target = window, probe = pending, id = ticket] {
                probe->ready.store(probe->probe(), std::memory_order_release);
                PostMessageW(target, readyMessage(), id, 0);
            }).detach();
        } catch (...) {
            pending.reset(); // Windows pointer input remains available.
        }
    }

    void activate(bool active) {
        if (!active) contact.interrupt();
        if (!context || !driver) return;
        if (active == enabled) return;
        enabled = false;
        if (driver->enable(context, active) && active) {
            enabled = true;
            driver->overlap(context, TRUE);
        }
    }

    void install() {
        if (!pending) return;
        auto probe = std::move(pending);
        if (rescan) {
            rescan = false;
            discover();
            return;
        }
        if (!window || !probe->ready.load(std::memory_order_acquire)) {
            shutdown();
            return;
        }
        // Windows broadcasts WM_DEVICECHANGE even for unrelated USB devices.
        // Do not split a stroke if the original tablet is still usable.
        LogContext current{};
        if (context && driver && enabled && driver->sameDeviceSetup(*probe) &&
            driver->get(context, &current)) return;
        shutdown();
        if (!window) return;
        driver = probe;
        auto config = driver->config;
        context = driver->open(window, &config, FALSE);
        if (!context && (config.data & kAngles)) {
            config = driver->config;
            config.data = config.move = kFields;
            context = driver->open(window, &config, FALSE);
        }
        LogContext actual{};
        if (!context || !driver->get(context, &actual) || actual.message != kPacket ||
            (actual.data != kFields && actual.data != (kFields | kAngles)) ||
            (actual.mode & actual.data) || !driver->mapping.configure(actual)) {
            shutdown();
            return;
        }
        if (driver->queueSize && !driver->queueSize(context, 128))
            driver->queueSize(context, 64);
        activate(GetForegroundWindow() == window && IsWindowEnabled(window));
    }

    void drain() {
        if (!enabled || draining || !context || !window) return;
        if (GetForegroundWindow() != window || !IsWindowEnabled(window)) {
            activate(false);
            return;
        }
        drainPackets();
    }

    void drainPackets() {
        draining = true;
        auto source = driver;
        auto handle = context;
        const size_t stride = source->mapping.orientation ? sizeof(Packet) : offsetof(Packet, azimuth);
        alignas(Packet) unsigned char data[32 * sizeof(Packet)];
        // A notification is queued per packet. Consume the queue in one pass
        // and cap work per message to avoid starving keyboard and UI events.
        for (int batch = 0; batch < 4 && enabled && context == handle; ++batch) {
            int n = source->packets(handle, 32, data);
            if (n < 0 || n > 32) {
                shutdown();
                break;
            }
            for (int i = 0; i < n && enabled && context == handle; ++i) {
                Packet p{};
                std::memcpy(&p, data + i * stride, stride);
                contact.packet(source->mapping, p);
            }
            if (n < 32) break;
        }
        draining = false;
    }

    static LRESULT CALLBACK procedure(HWND hwnd, UINT msg, WPARAM w, LPARAM l,
                                       UINT_PTR id, DWORD_PTR ref) {
        // Keep the receiver alive if a callback synchronously unloads the view.
        auto self = *reinterpret_cast<Owner*>(ref);
        if (msg == readyMessage() && w == self->ticket) {
            self->install();
            return 0;
        }
        if (msg == kPacket && self->context && reinterpret_cast<Context>(l) == self->context) {
            self->drain();
            return 0;
        }
        if (msg == kProximity && self->context && reinterpret_cast<Context>(w) == self->context && !LOWORD(l)) {
            self->drain();
            self->contact.interrupt();
        } else if (msg == kClose && self->context && reinterpret_cast<Context>(w) == self->context) {
            self->context = nullptr;
            self->shutdown();
            self->discover();
        } else if (msg == WM_ACTIVATE) {
            self->activate(LOWORD(w) != WA_INACTIVE && !HIWORD(w) && IsWindowEnabled(hwnd));
        } else if (msg == WM_ENABLE) {
            self->activate(w && GetForegroundWindow() == hwnd);
        } else if (msg == WM_DEVICECHANGE || msg == WM_DISPLAYCHANGE || msg == kInfoChange) {
            self->discover();
        } else if (msg == WM_NCDESTROY) {
            RemoveWindowSubclass(hwnd, procedure, id);
            self->window = nullptr;
            self->shutdown();
        }
        return DefSubclassProc(hwnd, msg, w, l);
    }
};
} // namespace

extern "C" void* misarin_wintab_attach(HWND hwnd, void* user, Deliver deliver) noexcept {
    if (!hwnd || !deliver || !readyMessage()) return nullptr;
    try {
        auto owner = std::make_unique<Owner>(std::make_shared<Tablet>(hwnd, user, deliver));
        const auto id = reinterpret_cast<UINT_PTR>(owner.get());
        if (!SetWindowSubclass(hwnd, Tablet::procedure, id, id)) return nullptr;
        (*owner)->discover();
        return owner.release();
    } catch (...) {
        return nullptr;
    }
}

extern "C" void misarin_wintab_drain(void* handle) noexcept {
    if (!handle) return;
    auto self = *static_cast<Owner*>(handle);
    self->drain();
}

extern "C" void misarin_wintab_detach(void* handle) noexcept {
    if (!handle) return;
    std::unique_ptr<Owner> owner(static_cast<Owner*>(handle));
    auto& self = *owner;
    if (self->window)
        RemoveWindowSubclass(self->window, Tablet::procedure, reinterpret_cast<UINT_PTR>(handle));
    self->window = nullptr;
    self->contact.deliver = nullptr; // The canvas finalizes any active stroke on unload.
    self->shutdown();
}
