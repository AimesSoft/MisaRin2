// From crates/misa-rin-core in a Windows Developer Command Prompt:
// cl /std:c++17 /EHsc /W4 tests\wintab_win32.cpp user32.lib && wintab_win32.exe
// No pen, pointer injection or changes to the system driver are required.
#include "../native/wintab_win32.cpp"
#include <cassert>
#include <cstdio>
#include <vector>

struct Sample {
    uint32_t phase;
    double x, y, pressure, tx, ty, twist;
    uint64_t time;
    bool inverted;
};
struct Trace {
    std::vector<Sample> samples;
    bool inside = true;
    static bool receive(void* user, uint32_t phase, double x, double y, double pressure,
                        double tx, double ty, double twist, uint64_t time, bool inverted) {
        auto& self = *static_cast<Trace*>(user);
        self.samples.push_back({phase, x, y, pressure, tx, ty, twist, time, inverted});
        return self.inside;
    }
};

static LogContext configuration() {
    LogContext c{};
    c.data = kFields | kAngles;
    c.message = kPacket;
    c.systemOrigin[0] = -1920;
    c.systemOrigin[1] = 240;
    c.systemExtent[0] = 1920;
    c.systemExtent[1] = 1080;
    c.outExtent[0] = 1920 * 64;
    c.outExtent[1] = -1080 * 64;
    return c;
}

static Mapping defaults() {
    Mapping m;
    m.pressure = {10, 2010, 0, 0};
    m.angles[0] = m.angles[2] = {0, 3599, 3, 3600u << 16};
    m.angles[1] = {-900, 900, 3, 3600u << 16};
    assert(m.configure(configuration()));
    return m;
}

static Packet sample(UINT pressure, int x = 100) {
    return Packet{0, DWORD(GetTickCount64() - 10), 0, x * 64 + 32, 10 * 64,
                  pressure, 900, 450, 300};
}

static void contacts() {
    auto m = defaults();
    Trace t;
    Contact c{&t, Trace::receive};
    c.packet(m, sample(10)); // hover
    c.packet(m, sample(1010));
    c.packet(m, sample(3010)); // pressure-only move, same position
    c.packet(m, sample(0, 130));
    c.interrupt();
    assert(t.samples.size() == 3);
    const auto& pen = t.samples[0];
    assert(pen.phase == Down && pen.x == -1819.5 && pen.y == 250 && !pen.inverted);
    assert(pen.pressure == 0.5 && std::abs(pen.tx - 45.0) < 0.001);
    assert(std::abs(pen.ty) < 0.001 && pen.twist == 30);
    assert(t.samples[1].phase == Move && t.samples[1].pressure == 1);
    assert(t.samples[2].phase == Up && t.samples[2].pressure == 0);
    assert(t.samples[1].time >= pen.time && t.samples[2].time >= t.samples[1].time);
    t.samples.clear();
    auto eraser = sample(100);
    eraser.status = kInvert;
    c.packet(m, eraser);
    c.packet(m, sample(200));
    c.interrupt(); // loss of proximity, followed by deactivation
    c.interrupt();
    assert(t.samples.size() == 3 && t.samples[0].inverted && t.samples[1].inverted);
    assert(t.samples.back().phase == Interrupted && t.samples.back().inverted);

    t.samples.clear();
    t.inside = false;
    c.packet(m, sample(30));
    t.inside = true;
    c.packet(m, sample(100));
    c.packet(m, sample(0));
    assert(t.samples.size() == 1 && t.samples[0].phase == Down);
    auto button = sample(15);
    button.buttons = 2;
    c.packet(m, button);
    c.packet(m, sample(20));
    c.packet(m, sample(0));
    assert(t.samples.size() == 1);
    c.packet(m, sample(20));
    c.packet(m, sample(0));
    assert(t.samples.size() == 3 && t.samples.back().phase == Up);
    auto config = configuration();
    config.outExtent[1] = 1080;
    assert(m.configure(config));
    assert(m.originY + m.scaleY * 1070 == 250);
    config.outExtent[1] = 0;
    assert(!m.configure(config));

    auto flat = defaults();
    flat.pressure.max = flat.pressure.min;
    assert(!flat.configure(configuration()));
    // A driver may use a real-screen origin and round the output extents.
    auto physical = configuration();
    physical.outOrigin[0] = physical.systemOrigin[0];
    physical.outOrigin[1] = physical.systemOrigin[1];
    physical.outExtent[0] = 1920;
    physical.outExtent[1] = -1080;
    assert(m.configure(physical));
    assert(m.originX + m.scaleX * -1860 == -1860 && m.originY + m.scaleY * 260 == 260);

    // Some drivers signal tip contact a packet before pressure increases.
    // Erasers may be indicated only by negative altitude.
    t.samples.clear();
    auto zero = sample(10);
    zero.altitude = -450;
    zero.azimuth = 1800;
    zero.twist = -300;
    zero.buttons = 1;
    c.packet(m, zero);
    auto delayed = zero;
    delayed.time -= 2;
    delayed.pressure = 120;
    c.packet(m, delayed);
    zero.buttons = 0;
    c.packet(m, zero);
    assert(t.samples.size() == 3 && t.samples[0].phase == Down && t.samples[2].phase == Up);
    assert(t.samples[0].pressure == 0 && t.samples[1].pressure > 0 && t.samples[0].inverted);
    assert(t.samples[1].time >= t.samples[0].time && t.samples[2].time >= t.samples[1].time);
    assert(std::abs(t.samples[0].ty - 45) < 0.001 && t.samples[0].twist == 330);
}

static int nextPacket = 0;
static int packetCount = 70;
static int WINAPI packets(Context, int count, void* data) {
    int n = std::min(packetCount - nextPacket, count);
    for (int i = 0; i < n; ++i, ++nextPacket) {
        const auto p = sample(nextPacket == packetCount - 1 ? 0 : 100, nextPacket);
        std::memcpy(static_cast<unsigned char*>(data) + i * 24, &p, 24);
    }
    return n;
}
static int WINAPI brokenQueue(Context, int, void*) { return -1; }
static std::vector<int> queueRequests;
static BOOL WINAPI setQueueTest(Context, int count) {
    queueRequests.push_back(count);
    return count <= 64;
}
static bool closed = false;
static BOOL WINAPI closeTest(Context) { closed = true; return TRUE; }
static BOOL WINAPI enableTest(Context, BOOL) { return TRUE; }
static BOOL WINAPI overlapTest(Context, BOOL) { return TRUE; }
static LogContext opened{};
static int attempts = 0;
static Context WINAPI openTest(HWND, LogContext* c, BOOL enabled) {
    assert(!enabled);
    ++attempts;
    if (c->data & kAngles) return nullptr;
    opened = *c;
    return reinterpret_cast<Context>(1);
}
static BOOL WINAPI getTest(Context, LogContext* c) { *c = opened; return TRUE; }

static void installAndDeactivate() {
    Trace t;
    Tablet tablet{GetDesktopWindow(), &t, Trace::receive};
    auto d = std::make_shared<Driver>();
    d->config = configuration();
    d->mapping = defaults();
    d->open = openTest;
    d->get = getTest;
    d->enable = enableTest;
    d->overlap = overlapTest;
    d->close = closeTest;
    d->queueSize = setQueueTest;
    d->ready = true;
    tablet.pending = d;
    tablet.install();
    assert(attempts == 2 && tablet.context && !d->mapping.orientation);
    assert(queueRequests == std::vector<int>({128, 64}));
    assert(opened.data == kFields && opened.move == kFields);
    tablet.activate(true);
    assert(tablet.enabled);
    tablet.contact.packet(d->mapping, sample(150));
    // Unrelated device changes must not emit an extra interrupted stroke.
    auto same = std::make_shared<Driver>();
    same->config = d->config;
    same->mapping = defaults();
    same->ready = true;
    tablet.pending = same;
    tablet.install();
    assert(tablet.driver == d && !closed && t.samples.size() == 1);
    assert(tablet.contact.owned && attempts == 2);
    tablet.activate(false);
    tablet.activate(false);
    assert(!tablet.enabled && t.samples.size() == 2 && t.samples.back().phase == Interrupted);
    tablet.activate(true);
    auto pen = sample(150);
    pen.buttons = 1;
    tablet.contact.packet(d->mapping, pen);
    // A rescan with no pressure device must release the context and stroke.
    tablet.pending = std::make_shared<Driver>();
    tablet.install();
    assert(t.samples.size() == 4 && t.samples.back().phase == Interrupted);
    assert(closed && !tablet.context && !tablet.enabled && !tablet.driver);
    closed = false;
}

static void drainAndFallback() {
    // Exercise the real window subclass and asynchronous system probe without
    // opening or activating any tablet context on a connected machine.
    Trace t;
    HWND h = CreateWindowExW(0, L"STATIC", L"", WS_POPUP, 0, 0, 0, 0,
                             nullptr, nullptr, GetModuleHandleW(nullptr), nullptr);
    assert(h);
    auto owner = static_cast<Owner*>(misarin_wintab_attach(h, &t, Trace::receive));
    assert(owner);
    auto& tablet = **owner;
    auto originalTicket = tablet.ticket;
    SendMessageW(h, WM_DEVICECHANGE, 0, 0);
    SendMessageW(h, WM_DISPLAYCHANGE, 0, 0);
    assert(tablet.rescan && tablet.ticket == originalTicket);
    auto start = GetTickCount64();
    while (tablet.pending && GetTickCount64() - start < 10000) {
        MSG msg{};
        if (PeekMessageW(&msg, h, readyMessage(), readyMessage(), PM_REMOVE)) {
            if (!tablet.rescan && tablet.pending->ready.load()) {
                std::puts("System driver has a pressure device, skipping hardware acquisition.");
                tablet.pending.reset();
            } else {
                DispatchMessageW(&msg);
                std::puts("No pressure device, Windows pointer fallback active.");
            }
        } else Sleep(1);
    }
    assert(tablet.ticket == originalTicket + 1 && !tablet.rescan);
    assert(!tablet.pending && !tablet.context && !tablet.enabled);
    misarin_wintab_drain(owner);
    assert(t.samples.empty());

    auto d = std::make_shared<Driver>();
    d->mapping = defaults();
    d->mapping.orientation = false;
    d->packets = packets;
    d->close = closeTest;
    tablet.driver = d;
    tablet.context = reinterpret_cast<Context>(1);
    tablet.enabled = true;
    // No real focus changes. A message-only test window stands in for the
    // foreground check in drain by exercising the queue reader directly.
    tablet.drainPackets();
    assert(t.samples.size() == 70 && t.samples.back().phase == Up);
    for (int i = 0; i < 70; ++i) {
        assert(t.samples[i].x == -1919.5 + i);
        assert(t.samples[i].tx == 0 && t.samples[i].ty == 0 && t.samples[i].twist == 0);
    }
    // Never starve input if a driver has more than four batches queued.
    t.samples.clear();
    nextPacket = 0;
    packetCount = 189;
    tablet.drainPackets();
    assert(nextPacket == 128 && t.samples.size() == 128 && tablet.contact.owned);
    tablet.drainPackets();
    assert(nextPacket == 189 && t.samples.size() == 189 && t.samples.back().phase == Up);
    // A read error during the next stroke interrupts it exactly once and
    // releases the context, allowing routed Windows input to take over.
    nextPacket = 0;
    tablet.drainPackets();
    assert(tablet.contact.owned);
    d->packets = brokenQueue;
    tablet.drainPackets();
    assert(closed && !tablet.enabled && !tablet.draining && !tablet.context && !tablet.driver);
    assert(t.samples.size() == 189 + 128 + 1 && t.samples.back().phase == Interrupted);
    misarin_wintab_detach(owner);
    assert(closed);
    DestroyWindow(h);
    misarin_wintab_detach(nullptr);
    misarin_wintab_drain(nullptr);
}

int main() {
    contacts();
    installAndDeactivate();
    drainAndFallback();
    std::puts("WinTab contact, mapping, queue and lifetime checks passed.");
}
