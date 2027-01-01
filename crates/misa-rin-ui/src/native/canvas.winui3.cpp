// Co-located WinUI 3 native 240Hz
// high-refresh painting canvas surface (`id: canvas_surface`) powered by:
//   1. Dedicated above-normal-priority Direct3D 11 + Direct2D 1.1 render thread with
//      triple-buffered `IDXGISwapChain2` (`DXGI_SWAP_EFFECT_FLIP_DISCARD`,
//      `DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT`, `SetMaximumFrameLatency(1)`)
//      for true 240Hz VBlank pacing and zero UI-thread GPU blocking.
//   2. Zero-JSON pan/zoom/rotate pipeline with per-VBlank input coalescing, exponentially
//      damped smooth mouse-wheel zoom, horizontal wheel pan, and 1:1 precision touchpad tracking.
//   3. Single-pass GPU glyph-atlas rulers (`rulerGlyphAtlas`) with pre-rotated -90° vertical
//      digits: 0 offscreen `SetTarget` switches, 0 `DrawTextLayout`, 0 `SetTransform(Rotation)`,
//      and 0 heap allocations per frame.
//   4. `overlay_rev`-gated JSON parsing + canvas-space cached `ID2D1PathGeometry` and
//      fixed-width `ID2D1StrokeStyle1` ring for zero-allocation 240Hz marching ants.
//   5. XAML composition cadence shared with the status bar, independent of dirty presents.
//
// Compiled inside `namespace bern::winui::native_*`,
// so `bern_pch.h` already brings in `<windows.h>`, `<d3d11.h>`, `<dxgi1_6.h>`, `<d2d1_3.h>`,
// `<dwrite.h>`, `<thread>`, `<mutex>`, `<atomic>`, `<chrono>`, `<cmath>`, `<algorithm>`,
// `<array>`, `<vector>`, `<string>`, `<memory>`, `<cstring>`, `xaml::*`, `controls::*`,
// `media::*`, `dispatching::*`, `Reactive::Run`, `BERN_WINUI`, `Props`, `Actions`, `Theme`,
// and `IBernWinUISwapChainPanelNative`.
// Do NOT add `#include <...>` inside this file because it is included inside a namespace.

#if BERN_WINUI && BERN_FIRST_FRAME
// Driver initialization can overlap WinUI startup. Only the first render
// thread can take this free-threaded device. No UI or engine state crosses
// the thread boundary. If the canvas gets here first, discard any late result.
struct InitialCanvasDevice {
    std::mutex mutex;
    bool requested = false;
    winrt::com_ptr<ID3D11Device> ready;
    // The worker never takes a stop token. On MSVC jthread would import
    // MSVCP140_ATOMIC_WAIT.dll before the runtime can select either frontend.
    std::thread worker;

    ~InitialCanvasDevice() {
        if (worker.joinable()) worker.join();
    }

    static InitialCanvasDevice& Instance() {
        static InitialCanvasDevice startup;
        return startup;
    }

    static void Prepare() noexcept {
        try {
            auto& startup = Instance();
            if (startup.worker.joinable()) return;
            startup.worker = std::thread([&startup] {
                if (FAILED(CoInitializeEx(nullptr, COINIT_MULTITHREADED))) return;
                {
                    winrt::com_ptr<ID3D11Device> device;
                    if (SUCCEEDED(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr,
                            D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, D3D11_SDK_VERSION,
                            device.put(), nullptr, nullptr))) {
                        std::lock_guard lock(startup.mutex);
                        if (!startup.requested) startup.ready = std::move(device);
                    }
                }
                CoUninitialize();
            });
        } catch (std::exception const&) {
            // Thread creation is optional. The regular render path retries.
        }
    }

    winrt::com_ptr<ID3D11Device> Take() {
        std::lock_guard lock(mutex);
        requested = true;
        return std::move(ready);
    }
};
static bern::Host::WinUIStartup const prepareCanvasDevice{&InitialCanvasDevice::Prepare};
#endif

struct MisarinBridgeViewport {
    double zoom;
    double pan_x;
    double pan_y;
    double rotation_deg;
    uint32_t canvas_w;
    uint32_t canvas_h;
    uint32_t flags;       // bit 0: show_rulers, bit 1: show_pixel_grid, bit 2: mirror_preview, bit 3: black_white_preview, bit 4: has_active_overlay, bit 5: is_spraying, bit 6: perf_overlay_enabled
    uint32_t _pad;
    uint64_t viewport_rev;
    uint64_t overlay_rev;
    uint64_t pixel_rev;
};
static_assert(sizeof(MisarinBridgeViewport) == 72, "MisarinBridgeViewport ABI layout mismatch");

extern "C" {
void* misarin_wintab_attach(HWND, void*, bool (*)(void*, uint32_t, double, double, double,
                                                 double, double, double, uint64_t, bool)) noexcept;
void misarin_wintab_drain(void*) noexcept;
void misarin_wintab_detach(void*) noexcept;
int32_t misarin_bridge_canvas_dimensions(uint32_t* out_w, uint32_t* out_h);
int32_t misarin_bridge_pull_dirty_bgra_premul(
    uint8_t* out_buf,
    size_t buf_len,
    uint32_t* out_w,
    uint32_t* out_h,
    uint32_t* out_x,
    uint32_t* out_y,
    uint32_t* out_rw,
    uint32_t* out_rh,
    uint64_t* out_pixel_rev
);
int32_t misarin_bridge_invalidate_present();
int32_t misarin_bridge_pointer_event(
    uint32_t kind,
    double x,
    double y,
    double pressure,
    double tilt_x,
    double tilt_y,
    uint32_t device_type,
    uint32_t modifiers,
    double timestamp_ms
);
int32_t misarin_bridge_pointer_event_ext(
    uint32_t kind,
    double x,
    double y,
    double pressure,
    double tilt_x,
    double tilt_y,
    double barrel_rotation_deg,
    uint32_t device_type,
    uint32_t modifiers,
    double timestamp_ms
);
int32_t misarin_bridge_gesture(
    uint32_t kind,
    double scale,
    double rotation_rad,
    double dx,
    double dy
);
int32_t misarin_bridge_gesture_at(
    uint32_t kind,
    double scale,
    double rotation_rad,
    double dx,
    double dy,
    double focal_dx,
    double focal_dy
);
int32_t misarin_bridge_spray_tick(double timestamp_ms);
int32_t misarin_bridge_fit_view(double view_w, double view_h);
void misarin_bridge_set_canvas_viewport(double view_w, double view_h, double ruler_px);
int32_t misarin_bridge_overlay_json(uint8_t* out_buf, size_t buf_len);
uint64_t misarin_bridge_revision();
uint64_t misarin_bridge_pixel_revision();
uint64_t misarin_bridge_overlay_revision();
uint32_t misarin_bridge_dark_canvas_bg_rgb();
uint32_t misarin_bridge_dark_ruler_bg_rgb();
float misarin_bridge_live_brush_cursor_diameter();
uint64_t misarin_bridge_viewport_revision();
int32_t  misarin_bridge_read_viewport(MisarinBridgeViewport* out_vp);
uint32_t misarin_bridge_frame_tick(double timestamp_ms);
void     misarin_bridge_reset_frame_clock();
void     misarin_bridge_set_render_backend(
    uint8_t const* platform_ptr,
    size_t platform_len,
    uint8_t const* backend_ptr,
    size_t backend_len
);
int32_t  misarin_bridge_text_is_editing();
int32_t  misarin_bridge_is_scene3d_camera_dragging();
int32_t  misarin_bridge_is_freehand_stroke_active();
int32_t  misarin_bridge_text_insert(uint8_t const* utf8_ptr, size_t utf8_len);
int32_t  misarin_bridge_text_set_preedit(
    uint8_t const* utf8_ptr,
    size_t utf8_len,
    uint32_t sel_start_utf16,
    uint32_t sel_len_utf16
);
int32_t  misarin_bridge_text_clear_preedit();
int32_t  misarin_bridge_text_key_action(uint32_t action_code, uint32_t modifiers);
int32_t  misarin_bridge_text_pointer_click(
    double canvas_x,
    double canvas_y,
    uint32_t click_count,
    uint32_t modifiers
);
int32_t  misarin_bridge_text_copy_selection(
    uint8_t* out_buf,
    size_t buf_len,
    int32_t cut
);
int32_t  misarin_bridge_text_get_content_utf8(
    uint8_t* out_buf,
    size_t buf_len
);
int32_t  misarin_bridge_text_set_selection_utf16(uint32_t loc, uint32_t len);
int32_t  misarin_bridge_text_get_ime_state(
    float* out_x0,
    float* out_y0,
    float* out_x1,
    float* out_y1,
    uint32_t* out_sel_loc,
    uint32_t* out_sel_len,
    uint32_t* out_marked_loc,
    uint32_t* out_marked_len
);
}

static constexpr uint32_t TEXT_ACTION_LEFT = 1;
static constexpr uint32_t TEXT_ACTION_RIGHT = 2;
static constexpr uint32_t TEXT_ACTION_UP = 3;
static constexpr uint32_t TEXT_ACTION_DOWN = 4;
static constexpr uint32_t TEXT_ACTION_HOME = 5;
static constexpr uint32_t TEXT_ACTION_END = 6;
static constexpr uint32_t TEXT_ACTION_DOC_START = 7;
static constexpr uint32_t TEXT_ACTION_DOC_END = 8;
static constexpr uint32_t TEXT_ACTION_BACKSPACE = 9;
static constexpr uint32_t TEXT_ACTION_DELETE = 10;
static constexpr uint32_t TEXT_ACTION_NEWLINE = 11;
static constexpr uint32_t TEXT_ACTION_TAB = 12;
static constexpr uint32_t TEXT_ACTION_SELECT_ALL = 13;
static constexpr uint32_t TEXT_ACTION_UNDO = 14;
static constexpr uint32_t TEXT_ACTION_REDO = 15;
static constexpr uint32_t TEXT_ACTION_COMMIT = 16;
static constexpr uint32_t TEXT_ACTION_CANCEL = 17;
static constexpr uint32_t TEXT_ACTION_TOGGLE_BOLD = 18;
static constexpr uint32_t TEXT_ACTION_TOGGLE_ITALIC = 19;
static constexpr uint32_t TEXT_ACTION_TOGGLE_UNDERLINE = 20;
static constexpr uint32_t TEXT_ACTION_INCREASE_FONT_SIZE = 21;
static constexpr uint32_t TEXT_ACTION_DECREASE_FONT_SIZE = 22;
static constexpr uint32_t TEXT_ACTION_INCREASE_LETTER_SPACING = 23;
static constexpr uint32_t TEXT_ACTION_DECREASE_LETTER_SPACING = 24;
static constexpr uint32_t TEXT_ACTION_INCREASE_LINE_HEIGHT = 25;
static constexpr uint32_t TEXT_ACTION_DECREASE_LINE_HEIGHT = 26;
static constexpr uint32_t TEXT_ACTION_TOGGLE_STRIKETHROUGH = 27;

// Local declaration of ID3D11Multithread (same IID as ID3D10Multithread in d3d11_4.h)
// so we can enable D3D11 multithread protection without needing `<d3d11_4.h>` in pch.
struct __declspec(uuid("9B7E4E00-342C-4106-A19F-4F2704F689F0")) IMisarinD3D11Multithread : ::IUnknown {
    virtual void __stdcall Enter() = 0;
    virtual void __stdcall Leave() = 0;
    virtual BOOL __stdcall SetMultithreadProtected(BOOL bMTProtect) = 0;
    virtual BOOL __stdcall GetMultithreadProtected() = 0;
};

#if BERN_WINUI
using CanvasSwapChainPanelNative = IBernWinUISwapChainPanelNative;
#else
using CanvasSwapChainPanelNative = IBernIslandsSwapChainPanelNative;
#endif

struct CanvasSurfaceState : std::enable_shared_from_this<CanvasSurfaceState> {
    static constexpr double kRulerSize = 18.0;
    static constexpr double kPi = 3.14159265358979323846;

    // Viewport flags bitmask (strictly aligned with Rust `MisarinBridgeViewport.flags`).
    static constexpr uint32_t kFlagShowRulers        = 1u << 0;
    static constexpr uint32_t kFlagShowPixelGrid     = 1u << 1;
    static constexpr uint32_t kFlagMirrorPreview     = 1u << 2;
    static constexpr uint32_t kFlagBlackWhitePreview = 1u << 3;
    static constexpr uint32_t kFlagHasActiveOverlay  = 1u << 4;
    static constexpr uint32_t kFlagIsSpraying        = 1u << 5;
    static constexpr uint32_t kFlagPerfOverlay       = 1u << 6;

    // GPU glyph atlas layout (256x64 DIP, 16x16 cells).
    static constexpr float kAtlasDipW = 256.0f;
    static constexpr float kAtlasDipH = 64.0f;
    static constexpr float kAtlasCellW = 16.0f;
    static constexpr float kAtlasCellH = 16.0f;
    static constexpr size_t kAtlasGlyphCount = 12; // '0'..'9', '-', '.'
    static constexpr size_t kMarchingDashSlots = 40; // 0.25 DIP step over 10.0 DIP dash cycle

    struct SrwGuard {
        SRWLOCK* lock;
        explicit SrwGuard(SRWLOCK& l) : lock(&l) { AcquireSRWLockExclusive(lock); }
        ~SrwGuard() { ReleaseSRWLockExclusive(lock); }
        SrwGuard(SrwGuard const&) = delete;
        SrwGuard& operator=(SrwGuard const&) = delete;
    };

    struct ComApartmentGuard {
        ComApartmentGuard() { winrt::init_apartment(winrt::apartment_type::multi_threaded); }
        ~ComApartmentGuard() { winrt::uninit_apartment(); }
        ComApartmentGuard(ComApartmentGuard const&) = delete;
        ComApartmentGuard& operator=(ComApartmentGuard const&) = delete;
    };

    // Lightweight cached overlay structs (parsed ONLY on render thread when `overlay_rev` advances).
    struct PerspLine {
        double x0 = 0.0;
        double y0 = 0.0;
        double x1 = 0.0;
        double y1 = 0.0;
        bool isHorizon = false;
    };
    struct Pt2 {
        double x = 0.0;
        double y = 0.0;
    };
    struct FtHandle {
        double x = 0.0;
        double y = 0.0;
        bool isRotation = false;
    };
    struct SelectionPreview {
        bool active = false;
        std::wstring shape;
        bool additive = true;
        bool subtract = false;
        bool fill = true;
        bool closed = false;
        double bounds[4] = {0.0, 0.0, 0.0, 0.0};
        std::vector<Pt2> points;
        bool hasHover = false;
        Pt2 hover{};
    };
    struct ShapePreview {
        bool active = false;
        std::wstring variant;
        bool filled = false;
        double strokeWidth = 2.0;
        uint32_t colorArgb = 0xFF000000u;
        Pt2 start{};
        Pt2 end{};
        std::vector<Pt2> points;
    };
    struct PerspectivePenPreview {
        bool active = false;
        Pt2 anchor{};
        Pt2 target{};
        Pt2 snapped{};
        bool valid = false;
    };
    struct BucketPlaidDragPreview {
        bool active = false;
        Pt2 origin{};
        Pt2 current{};
        double angleDeg = 0.0;
        double tileSize = 64.0;
        bool dragged = false;
        bool scaleUnlocked = false;
    };
    struct SymmetryLine {
        double x0 = 0.0;
        double y0 = 0.0;
        double x1 = 0.0;
        double y1 = 0.0;
    };
    struct CurvePenState {
        bool active = false;
        bool placing = false;
        bool hasAnchor = false;
        Pt2 anchor{};
        bool hasEnd = false;
        Pt2 end{};
        bool hasControl = false;
        Pt2 control{};
        std::vector<Pt2> previewPoints;
    };
    struct VectorPenAnchor {
        Pt2 pos{};
        bool hasIn = false;
        Pt2 handleIn{};
        bool hasOut = false;
        Pt2 handleOut{};
        bool selected = false;
    };
    struct VectorPenState {
        bool active = false;
        bool closed = false;
        int32_t selected = -1;
        std::vector<VectorPenAnchor> anchors;
        std::vector<Pt2> curvePoints;
        std::vector<Pt2> rubberPoints;
        std::wstring hoverKind = L"none";
        bool hasHoverPoint = false;
        Pt2 hoverPoint{};
    };
    struct TextHandle {
        std::wstring kind;
        Pt2 pos{};
    };
    struct TextQuad {
        std::array<Pt2, 4> pts{};
    };
    struct TextSegment {
        Pt2 p0{};
        Pt2 p1{};
    };
    struct TextPreview {
        bool active = false;
        uint64_t sessionSeq = 0;
        Pt2 origin{};
        double bounds[4] = {0.0, 0.0, 0.0, 0.0};
        bool hasBounds = false;
        bool hasCorners = false;
        std::array<Pt2, 4> corners{};
        bool hasCaret = false;
        TextSegment caret{};
        std::vector<TextQuad> selectionQuads;
        std::vector<TextSegment> preeditUnderlines;
        std::vector<TextHandle> handles;
        std::wstring hoverCursor = L"ibeam";
        bool isBoxMode = false;
        double rotationDeg = 0.0;
        bool hasPreedit = false;
        bool hasSelection = false;
        bool hasCreatingBox = false;
        double creatingBox[4] = {0.0, 0.0, 0.0, 0.0};
        uint64_t caretRev = 0;
        bool vertical = false;
    };
    struct TextHover {
        bool active = false;
        double bounds[4] = {0.0, 0.0, 0.0, 0.0};
        bool hasCorners = false;
        std::array<Pt2, 4> corners{};
    };

    struct CanvasChrome {
        uint32_t backdrop = 0x282828;
        uint32_t paperBorder = 0x323232;
        uint32_t rulerBg = 0x323232;
        uint32_t rulerBorder = 0x444444;
        uint32_t rulerMajor = 0x626262;
        uint32_t rulerMinor = 0x404040;
        uint32_t rulerText = 0xA2A2A2;

        bool operator==(CanvasChrome const& o) const {
            return backdrop == o.backdrop && paperBorder == o.paperBorder &&
                rulerBg == o.rulerBg && rulerBorder == o.rulerBorder &&
                rulerMajor == o.rulerMajor && rulerMinor == o.rulerMinor &&
                rulerText == o.rulerText;
        }
        bool operator!=(CanvasChrome const& o) const { return !(*this == o); }

        static uint32_t Pack(winrt::Windows::UI::Color c) {
            return (static_cast<uint32_t>(c.R) << 16) |
                (static_cast<uint32_t>(c.G) << 8) | static_cast<uint32_t>(c.B);
        }
        static uint32_t Mix(uint32_t a, uint32_t b, double t) {
            double clampedT = (std::clamp)(t, 0.0, 1.0);
            auto channel = [clampedT](uint32_t x, uint32_t y) {
                double value = static_cast<double>(std::lround(
                    static_cast<double>(x) + (static_cast<double>(y) - static_cast<double>(x)) * clampedT));
                return static_cast<uint32_t>((std::clamp)(value, 0.0, 255.0));
            };
            return (channel((a >> 16) & 0xFFu, (b >> 16) & 0xFFu) << 16) |
                (channel((a >> 8) & 0xFFu, (b >> 8) & 0xFFu) << 8) |
                channel(a & 0xFFu, b & 0xFFu);
        }
        static uint32_t Over(winrt::Windows::UI::Color fg, uint32_t bg) {
            double alpha = static_cast<double>(fg.A) / 255.0;
            return Mix(bg, Pack(fg), alpha);
        }
        static uint32_t Gray(int v) {
            uint32_t g = static_cast<uint32_t>((std::clamp)(v, 0, 255));
            return (g << 16) | (g << 8) | g;
        }
        static D2D1_COLOR_F ToColor(uint32_t rgb, float alpha = 1.0f) {
            return D2D1::ColorF(
                static_cast<float>((rgb >> 16) & 0xFFu) / 255.0f,
                static_cast<float>((rgb >> 8) & 0xFFu) / 255.0f,
                static_cast<float>(rgb & 0xFFu) / 255.0f,
                alpha);
        }
        static CanvasChrome FromTheme(Theme const& theme, bool dark) {
            CanvasChrome c;
            uint32_t baseBg = dark ? 0x1E1F25u : 0xF7F7FAu;
            uint32_t canvasSurface = Over(theme.role("surface.canvas"), baseBg);
            uint32_t panel = Over(theme.role("surface.panel"), canvasSurface);
            uint32_t accent = Over(theme.role("accent"), panel);
            uint32_t border = Over(theme.role("control.border"), panel);
            uint32_t textPrimary = Over(theme.role("text.primary"), panel);
            c.backdrop = Mix(panel, accent, dark ? 0.06 : 0.05);
            c.rulerBg = Mix(panel, textPrimary, dark ? 0.12 : 0.07);
            c.rulerText = Over(theme.role("text.secondary"), c.rulerBg);
            c.paperBorder = Mix(border, c.rulerText, 0.15);
            c.rulerBorder = c.paperBorder;
            c.rulerMajor = Mix(c.rulerBg, c.rulerText, 0.55);
            c.rulerMinor = Mix(c.rulerBg, c.paperBorder, 0.82);
            return c;
        }
        static CanvasChrome Neutral(bool dark) {
            CanvasChrome c;
            if (dark) {
                int canvas = static_cast<int>(misarin_bridge_dark_canvas_bg_rgb() & 0xFFu);
                int ruler = static_cast<int>(misarin_bridge_dark_ruler_bg_rgb() & 0xFFu);
                c.backdrop = Gray(canvas);
                c.paperBorder = Gray(canvas + 46);
                c.rulerBg = Gray(ruler);
                c.rulerBorder = Gray(ruler + 36);
                c.rulerMajor = Gray(ruler + 64);
                c.rulerMinor = Gray(ruler + 30);
                c.rulerText = Gray(ruler + 128);
            } else {
                c.backdrop = 0xECECEF;
                c.paperBorder = 0xBCBCC6;
                c.rulerBg = 0xE5E5E9;
                c.rulerBorder = 0xBCBCC6;
                c.rulerMajor = 0x8E8E98;
                c.rulerMinor = 0xB8B8C2;
                c.rulerText = 0x52525C;
            }
            return c;
        }
    };

    struct GlyphAtlasKey {
        uint64_t dpiScaleBits = 0;
        bool isDark = true;
        CanvasChrome chrome;

        bool operator==(GlyphAtlasKey const& o) const {
            return dpiScaleBits == o.dpiScaleBits &&
                   isDark == o.isDark &&
                   chrome == o.chrome;
        }
        bool operator!=(GlyphAtlasKey const& o) const { return !(*this == o); }
    };

    // Short-lock shared mailbox between UI thread and independent 240Hz render thread.
    struct SharedInputState {
        // Panel metrics (written on UI thread: Loaded / SizeChanged / CompositionScaleChanged)
        double panelWidth = 0.0;
        double panelHeight = 0.0;
        float scaleX = 1.0f;
        float scaleY = 1.0f;

        // Theme & reactive props (written on UI thread: Reactive::Run / ActualThemeChanged)
        bool isDark = true;
        CanvasChrome chrome = CanvasChrome::Neutral(true);
        bool propShowPixelGrid = false;
        bool propMonochromePreview = false;
        bool propMirrorPreview = false;
        int64_t propCanvasFilterMode = 0;
        uint32_t propCanvasWidth = 1024;
        uint32_t propCanvasHeight = 1024;
        double propZoom = 1.0;
        double propRotationDeg = 0.0;
        bool propDirty = true;

        // Hover & interaction state (written on UI thread, consumed on render thread)
        bool hoverValid = false;
        double hoverViewX = 0.0;
        double hoverViewY = 0.0;
        bool navOverlayHidden = false;
        bool pointerDown = false;
        bool isSpraying = false;
        double lastDispatchTsMs = 0.0;
        double lastDispatchNowMs = 0.0;

        // Zero-JSON frame-batched pan/rotate/touchpad-zoom deltas
        double pendingPanDx = 0.0;
        double pendingPanDy = 0.0;
        double pendingRotateRad = 0.0;
        double pendingImmediateZoom = 1.0;
        double immediateZoomFocalDx = 0.0;
        double immediateZoomFocalDy = 0.0;

        // Exponentially damped smooth mouse-wheel zoom state
        double dampedZoomRemaining = 1.0;
        double dampedZoomFocalDx = 0.0;
        double dampedZoomFocalDy = 0.0;
        bool dampedZoomActive = false;

        // End-of-gesture status-bar flush & viewport auto-fit triggers
        bool pendingGestureEndFlush = false;
        bool pendingAutoFit = false;

        // Wake & lifecycle flags
        bool renderDirty = true;
        bool stopRequested = false;

        // Render -> UI readback cache (authoritative viewport/tool/cursor metadata)
        double uiZoom = 1.0;
        double uiPanX = 0.0;
        double uiPanY = 0.0;
        double uiRotationDeg = 0.0;
        uint32_t uiCanvasWidth = 1024;
        uint32_t uiCanvasHeight = 1024;
        bool uiShowRulers = true;
        bool uiMirrorPreview = false;
        bool uiHasViewport = false;
        std::wstring uiActiveTool = L"pen";
        std::wstring uiCursorKind = L"brush";
        bool uiBrushResizing = false;
        bool uiTextPreviewActive = false;
        uint64_t uiTextSessionSeq = 0;
        uint64_t uiTextCaretRev = 0;
        std::wstring uiTextHoverCursor = L"ibeam";
        bool uiTextVertical = false;
        bool uiTextHasCaret = false;
        double uiTextCaretX0 = 0.0;
        double uiTextCaretY0 = 0.0;
        double uiTextCaretX1 = 0.0;
        double uiTextCaretY1 = 0.0;
        double uiTextPreviewBounds[4] = {0.0, 0.0, 0.0, 0.0};
    };

    // -------------------------------------------------------------------------
    // UI-Thread-Owned XAML Objects & Synchronization Handles
    // -------------------------------------------------------------------------
    controls::ContentControl host;
    controls::SwapChainPanel panel;
    controls::Border hitLayer{nullptr};
    controls::Canvas imeCanvas;
    controls::TextBox imeProxy;
    dispatching::DispatcherQueue dispatcherQueue{nullptr};
    std::weak_ptr<CanvasSurfaceState> selfWeak;

    SRWLOCK sharedLock{};
    CONDITION_VARIABLE wakeCv{};
    HANDLE stopEvent = nullptr;
    HANDLE inkEvent = nullptr; // Auto-reset. Only the render thread touches the D2D bitmap.
    std::thread renderThread;
    SharedInputState shared{};
    std::atomic<bool> uiDisposed{false};
    bool retired = false; // UI thread only. A retired scope cannot reload the host.
    std::atomic<uint64_t> swapChainGeneration{0};
    winrt::com_ptr<IDXGISwapChain1> pendingChain; // guarded by sharedLock
    std::atomic<uint64_t> pendingChainGeneration{0};

    // UI-thread local state (never touched by render thread).
    bool awaitingFirstMove = false;
    double uiCachedPanelWidth = 0.0;
    double uiCachedPanelHeight = 0.0;
    int64_t lastPropRevision = -1;
    double lastPropZoom = -1.0;
    double lastPropRot = -9999.0;
    double lastPropDarkBrightness = -1.0;
    bool uiIsDark = true;
    bool uiSystemDynamicColor = false;
    bool uiTouchDrawingEnabled = true;
    bool uiBlockUiTouchWhileDrawing = true;
    bool uiPenHoverActive = false;
    bool uiStylusPressureEnabled = true;
    double uiGuardCooldownUntilMs = 0.0;
    bool uiTouchHookRegistered = false;
    DWORD uiTouchHookThreadId = 0;
#if BERN_WINUI
    static constexpr int kCursorShapeHidden = -2;
    int lastAppliedCursorShape = -1;
    winrt::Microsoft::UI::Input::InputCursor hiddenInputCursor{nullptr};
#endif
    uint64_t uiHiddenCursorProbeToken = 0;
    DWORD uiHiddenCursorProbeThreadId = 0;
    bool uiCursorHidden = false;
    bool uiModalOpen = false;
    bool uiHoverValid = false;
    double uiHoverViewX = 0.0;
    double uiHoverViewY = 0.0;
    double uiCursorCanvasX = 0.0;
    double uiCursorCanvasY = 0.0;
    bool lastHoverInTextBounds = false;
    std::wstring lastTextHoverCursor = L"ibeam";
    bool imeComposing = false;
    bool suppressImeProxyEvents = false;
    std::string lastSentPreeditUtf8;
    bool uiLastTextSessionActive = false;
    uint64_t uiLastTextSessionSeq = 0;
    double lastImeProxyLeft = -10000.0;
    double lastImeProxyTop = -10000.0;
    double lastImeProxyHeight = -1.0;
    double lastLeftClickMs = 0.0;
    double lastLeftClickViewX = 0.0;
    double lastLeftClickViewY = 0.0;
    uint32_t leftClickCount = 0;
    bool pointerDown = false;
    void* wintab = nullptr;
    bool wintabStroke = false;
    uint64_t wintabUpTime = 0;
    double wintabStartX = 0.0, wintabStartY = 0.0;
    bool middlePanning = false;
    bool toolPanning = false;
    bool toolRotating = false;
    bool spacePressed = false;
    uint32_t activePointerId = 0;
    uint32_t activePointerDev = kDevMouse;
    uint32_t activePointerDeviceType = kDevMouse;
    double lastPanX = 0.0;
    double lastPanY = 0.0;
    double rotateStartDeg = 0.0;
    double rotateTrackedDeg = 0.0;
    double rotateDragAccumRad = 0.0;
    uint64_t lastStrokeTs = 0;
    double lastStrokeViewX = 0.0;
    double lastStrokeViewY = 0.0;
    double lastStrokePressure = 1.0;
    bool hasLastStrokePt = false;
    bool hasLastContactCanvasPos = false;
    double lastContactCanvasX = 0.0;
    double lastContactCanvasY = 0.0;
    double lastDispatchTsMs = 0.0;
    double lastDispatchNowMs = 0.0;

    // Bern UI action callbacks for touch undo/redo (UI thread only; actions do not own state).
    std::function<void()> onUndoAction;
    std::function<void()> onRedoAction;

    // Pure finger touch (`kDevTouch`) multi-touch & single-finger double-tap undo state (UI thread only).
    struct ActiveTouchPoint {
        uint32_t pointerId = 0;
        double startX = 0.0;
        double startY = 0.0;
        double curX = 0.0;
        double curY = 0.0;
        double downMs = 0.0;
    };
    std::vector<ActiveTouchPoint> activeTouches;
    bool multiTouchActive = false;
    bool multiTouchCanceled = false;
    bool multiTouchTapEligible = false;
    bool multiTouchTransformLocked = false;
    bool multiTouchEverReleasedFinger = false;
    double multiTouchStartMs = 0.0;
    uint32_t multiTouchMaxCount = 0;
    double multiTouchMaxTravel = 0.0;
    double multiTouchInitCx = 0.0;
    double multiTouchInitCy = 0.0;
    double multiTouchInitDist = 0.0;
    double multiTouchInitAngle = 0.0;
    bool pinchHasPrev = false;
    double pinchPrevCx = 0.0;
    double pinchPrevCy = 0.0;
    double pinchPrevDist = 0.0;
    double pinchPrevAngle = 0.0;
    double lastMultiTouchTransformEndMs = -1e9;

    bool singleTouchTracking = false;
    uint32_t singleTouchPointerId = 0;
    double singleTouchStartMs = 0.0;
    double singleTouchStartX = 0.0;
    double singleTouchStartY = 0.0;
    double singleTouchMaxTravel = 0.0;
    bool singleTouchEligible = false;
    bool singleTouchDispatchedStroke = false;
    bool singleTouchTouchDrawingAtDown = false;
    std::wstring singleTouchToolAtDown;
    uint64_t singleTouchPixelRevBefore = 0;
    uint64_t singleTouchOverlayRevBefore = 0;
    bool singleTouchPairedWithTap1 = false;

    bool hasLastSingleTouchTap = false;
    double lastSingleTouchTapUpMs = 0.0;
    double lastSingleTouchTapDownX = 0.0;
    double lastSingleTouchTapDownY = 0.0;
    bool tap1CommittedUndo = false;

    // Window-level key & outer-UI touch hooks (UI thread only, unregistered in Unloaded).
    winrt::weak_ref<xaml::UIElement> keyRootWeak;
    winrt::event_token previewKeyDownToken{};
    winrt::event_token previewKeyUpToken{};
    winrt::Windows::Foundation::IInspectable rootPointerPressedHandler{nullptr};

    // -------------------------------------------------------------------------
    // Render-Thread-Exclusively-Owned GPU Resources & Render State
    // -------------------------------------------------------------------------
    winrt::com_ptr<ID3D11Device> d3dDevice;
    winrt::com_ptr<IDXGIFactory2> dxgiFactory;
    winrt::com_ptr<ID2D1Factory1> d2dFactory;
    winrt::com_ptr<ID2D1Device> d2dDevice;
    winrt::com_ptr<ID2D1DeviceContext> d2dContext;
    winrt::com_ptr<IDWriteFactory> dwriteFactory;
    winrt::com_ptr<IDWriteTextFormat> rulerTextFormat;
    winrt::com_ptr<IDWriteTextFormat> cornerTextFormat;
    winrt::com_ptr<IDXGISwapChain1> swapChain;
    HANDLE waitableObject = nullptr;
    UINT swapChainFlags = 0;
    D2D1_ALPHA_MODE swapChainAlphaMode = D2D1_ALPHA_MODE_PREMULTIPLIED;
    winrt::com_ptr<ID2D1Bitmap1> backBufferBitmap;
    winrt::com_ptr<ID2D1Bitmap1> canvasBitmap;
    winrt::com_ptr<ID2D1Bitmap1> rulerGlyphAtlas;
    winrt::com_ptr<ID2D1BitmapBrush> checkerBrush;
    winrt::com_ptr<ID2D1SolidColorBrush> solidBrush;

    // Cached fixed-screen-width stroke styles & selection geometries (0 per-frame allocations).
    winrt::com_ptr<ID2D1StrokeStyle1> selectionSolidStroke;
    std::array<winrt::com_ptr<ID2D1StrokeStyle1>, kMarchingDashSlots> selectionDashStrokes{};
    winrt::com_ptr<ID2D1StrokeStyle> selectionPreviewDashStroke;
    winrt::com_ptr<ID2D1StrokeStyle> textPreviewDashStroke;
    winrt::com_ptr<ID2D1StrokeStyle> textBoxDashStroke;
    winrt::com_ptr<ID2D1StrokeStyle> textPointDashStroke;
    winrt::com_ptr<ID2D1StrokeStyle> curveCtrlDashStroke;
    winrt::com_ptr<ID2D1StrokeStyle> vectorPenDashStroke;
    winrt::com_ptr<ID2D1StrokeStyle> symmetryDashStroke;
    winrt::com_ptr<ID2D1StrokeStyle> plaidCellHaloDashStroke;
    winrt::com_ptr<ID2D1StrokeStyle> roundSolidStroke;
    winrt::com_ptr<ID2D1PathGeometry> cachedSelectionGeometry;
    bool selectionGeometriesDirty = true;

    // Glyph atlas metadata (physical-pixel-snapped DIP advances & source rects).
    GlyphAtlasKey glyphAtlasKey{};
    bool glyphAtlasValid = false;
    std::array<float, kAtlasGlyphCount> glyphAdvance{};
    std::array<float, kAtlasGlyphCount> glyphCellX{};
    std::array<float, kAtlasGlyphCount> glyphBoxW{};
    std::array<float, kAtlasGlyphCount> glyphBoxHVert{};
    float glyphRow1Bottom = kAtlasCellH * 2.0f;
    float glyphLineH = 14.0f;
    float glyphLineWVert = 14.0f;
    D2D1_RECT_F cornerPxSrc{};
    D2D1_RECT_F perfFpsLabelSrc{};
    float perfFpsLabelW = 18.0f;

    UINT chainWidth = 0;
    UINT chainHeight = 0;
    float lastScaleX = 1.0f;
    float lastScaleY = 1.0f;
    bool swapChainTransformDirty = true;
    uint32_t bitmapWidth = 0;
    uint32_t bitmapHeight = 0;

    std::vector<uint8_t> dirtyBuffer;
    std::vector<uint8_t> jsonBuffer;
    uint64_t lastPixelRev = 0;
    uint64_t lastViewportRev = 0;
    uint64_t lastOverlayRev = 0;
    bool hasSyncedOverlay = false;
    bool triedInitialPixelPull = false;
    bool autoFitted = false;
    uint32_t lastAutoFitW = 0;
    uint32_t lastAutoFitH = 0;
    double lastReportedViewportW = -1.0;
    double lastReportedViewportH = -1.0;
    double lastReportedViewportRuler = -1.0;

    // Render-thread authoritative viewport & display state.
    bool hasViewportData = false;
    double zoom = 1.0;
    double panX = 0.0;
    double panY = 0.0;
    double rotationDeg = 0.0;
    uint32_t canvasWidth = 1024;
    uint32_t canvasHeight = 1024;
    bool showRulers = true;
    bool showPixelGrid = false;
    bool overlayPixelGrid = false;
    bool monochromePreview = false;
    bool mirrorPreview = false;
    int64_t canvasFilterMode = 0;
    bool bridgeIsSpraying = false;
    bool perfOverlayEnabled = false;
    bool renderIsDark = true;
    CanvasChrome renderChrome = CanvasChrome::Neutral(true);

    // Render-thread snapshot of hover/interaction state for current frame.
    bool frameHoverValid = false;
    double frameHoverViewX = 0.0;
    double frameHoverViewY = 0.0;
    bool frameNavOverlayHidden = false;

    // Render-thread cached overlay geometry (updated ONLY when `overlay_rev` changes).
    std::wstring activeTool = L"pen";
    std::wstring cursorKind = L"brush";
    bool perspectiveVisible = false;
    std::vector<PerspLine> perspectiveLines;
    std::vector<Pt2> perspectiveHandles;
    bool symmetryVisible = false;
    bool symmetryHasAxis = false;
    double symmetryAxisX = 0.0;
    double symmetryAxisY = 0.0;
    std::vector<SymmetryLine> symmetryLines;
    std::vector<std::vector<Pt2>> selectionPolygons;
    float selectionFillAlpha = 0.0f;
    SelectionPreview selectionPreview;
    ShapePreview shapePreview;
    PerspectivePenPreview perspectivePenPreview;
    BucketPlaidDragPreview bucketPlaidDragPreview;
    std::vector<std::array<double, 6>> cropPrimitives;
    bool freeTransformActive = false;
    std::array<Pt2, 4> freeTransformCorners{};
    std::vector<FtHandle> freeTransformHandles;
    std::vector<Pt2> curvePoints;
    CurvePenState curvePen;
    VectorPenState vectorPen;
    TextPreview textPreview;
    TextHover textHover;
    struct Scene3dGizmoState {
        bool active = false;
        std::wstring mode;
        std::wstring activeAxis;
        Pt2 center{};
        Pt2 axisX{};
        Pt2 axisY{};
        Pt2 axisZ{};
    };
    Scene3dGizmoState scene3dGizmo;
    bool lastCaretBlinkActive = false;
    uint64_t lastCaretBlinkSessionSeq = 0;
    uint64_t lastCaretBlinkRev = 0;
    double caretBlinkAnchorMs = 0.0;
    float currentCaretAlpha = 1.0f;
    float lastRenderedCaretAlpha = 1.0f;
    bool overlayCursorVisible = false;
    bool brushResizing = false;
    double cursorCanvasX = 0.0;
    double cursorCanvasY = 0.0;
    double cursorDiameter = 8.0;
    double marchingPhase = 0.0;
    bool hasMarchingAnts = false;

    // XAML updates the sample. The GPU overlay only reads it on a real paint.
    winrt::event_token frameToken{};
    std::atomic<uint32_t> displayedFpsX10{0};

    static constexpr uint32_t kPtrDown = 0;
    static constexpr uint32_t kPtrMove = 1;
    static constexpr uint32_t kPtrUp = 2;
    static constexpr uint32_t kPtrCancel = 3;
    static constexpr uint32_t kPtrHover = 4;

    static constexpr uint32_t kDevMouse = 0;
    static constexpr uint32_t kDevStylus = 1;
    static constexpr uint32_t kDevTouch = 2;
    static constexpr uint32_t kDevStylusEraser = 3;

    static constexpr uint32_t kModShift = 1;
    static constexpr uint32_t kModAlt = 2;
    static constexpr uint32_t kModCtrl = 4;
    static constexpr uint32_t kModMeta = 8;
    static constexpr uint32_t kModSpace = 16;
    static constexpr uint32_t kModSecondary = 32;

    static constexpr uint32_t kGesturePinchPanRotate = 0;
    static constexpr uint32_t kGestureTwoFingerTapUndo = 1;
    static constexpr uint32_t kGestureThreeFingerTapRedo = 4;

    static constexpr double kMultiTouchTapMaxMs = 260.0;
    static constexpr double kMultiTouchTapMaxStaggerMs = 140.0;
    static constexpr double kMultiTouchTapMaxTravelDip = 14.0;
    static constexpr double kMultiTouchTapMaxCentroidDip = 12.0;
    static constexpr double kMultiTouchTapMaxSpanDeltaDip = 10.0;
    static constexpr double kMultiTouchTapMaxScaleDelta = 0.06;
    static constexpr double kMultiTouchTapMinScaleSpanDip = 20.0;
    static constexpr double kMultiTouchTapMaxRotationRad = 0.087266; // ~5 deg
    static constexpr double kPostMultiTouchTransformCooldownMs = 180.0;
    static constexpr double kSingleTapMaxMs = 260.0;
    static constexpr double kSingleTapMaxTravelDip = 20.0;
    static constexpr double kSingleDoubleTapGapMaxMs = 320.0;
    static constexpr double kSingleDoubleTapDistMaxDip = 44.0;

    static constexpr double kUiTouchGuardCooldownMs = 220.0;
    static constexpr UINT kWmPointerUpdate = 0x0245u;
    static constexpr UINT kWmPointerDown = 0x0246u;
    static constexpr UINT kWmPointerUp = 0x0247u;
    static constexpr UINT kWmPointerActivate = 0x024Bu;
    static constexpr UINT kWmPointerCaptureChanged = 0x024Cu;
    static constexpr DWORD kPtTouch = 2u;

    CanvasSurfaceState() {
        InitializeSRWLock(&sharedLock);
        InitializeConditionVariable(&wakeCv);
        stopEvent = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        inkEvent = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    }

    ~CanvasSurfaceState() {
        UnregisterHiddenCursorProbe();
        if (uiCursorHidden) {
            uiCursorHidden = false;
            ::SetCursor(::LoadCursorW(nullptr, IDC_ARROW));
        }
        misarin_wintab_detach(wintab);
        if (uiTouchHookRegistered && ::GetCurrentThreadId() == uiTouchHookThreadId) {
            UnregisterUiTouchHook();
        }
        StopRenderThread(false);
        if (inkEvent) CloseHandle(inkEvent);
        if (stopEvent) {
            CloseHandle(stopEvent);
            stopEvent = nullptr;
        }
    }

    static LARGE_INTEGER QpcFreq() {
        static LARGE_INTEGER freq = [] {
            LARGE_INTEGER f{};
            QueryPerformanceFrequency(&f);
            return f;
        }();
        return freq;
    }

    static double NowMs() {
        LARGE_INTEGER freq = QpcFreq();
        LARGE_INTEGER counter{};
        QueryPerformanceCounter(&counter);
        return freq.QuadPart > 0
            ? (static_cast<double>(counter.QuadPart) * 1000.0) / static_cast<double>(freq.QuadPart)
            : 0.0;
    }

    static uint32_t FloatBits(float v) {
        if (v == 0.0f) v = 0.0f;
        uint32_t bits = 0;
        static_assert(sizeof(bits) == sizeof(v), "float must be 32-bit");
        std::memcpy(&bits, &v, sizeof(bits));
        return bits;
    }

    static uint64_t PackDpiScaleBits(float sx, float sy) {
        return (static_cast<uint64_t>(FloatBits(sx)) << 32) | static_cast<uint64_t>(FloatBits(sy));
    }

    static int ResolveCanvasFilterTier(
        int64_t mode,
        double effectiveScale,
        uint32_t cw,
        uint32_t ch,
        double rotationDeg
    ) {
        if (mode == 2) {
            return 0;
        }
        double rotRem = std::fmod(std::fmod(rotationDeg, 90.0) + 90.0, 90.0);
        bool isOrthogonal = (rotRem < 0.05 || rotRem > 89.95);
        bool isExactOneToOne = isOrthogonal && (std::fabs(effectiveScale - 1.0) < 0.01);
        if (mode == 0 && (std::max)(cw, ch) <= 512u) {
            return 0;
        }
        if (effectiveScale >= 2.0) {
            return 0;
        }
        if (isExactOneToOne) {
            return 0;
        }
        if (effectiveScale < 1.0) {
            return 2;
        }
        return 1;
    }

    // -------------------------------------------------------------------------
    // Thread Lifecycle & Cross-Thread Coordination
    // -------------------------------------------------------------------------

    void WakeRenderThread() {
        {
            SrwGuard g(sharedLock);
            shared.renderDirty = true;
        }
        WakeAllConditionVariable(&wakeCv);
    }

    void StartRenderThread() {
        if (renderThread.joinable()) {
            WakeRenderThread();
            return;
        }
        dispatching::DispatcherQueue q{nullptr};
#if BERN_WINUI
        q = panel.DispatcherQueue();
#endif
        if (!q) {
            q = dispatching::DispatcherQueue::GetForCurrentThread();
        }
        {
            SrwGuard g(sharedLock);
            dispatcherQueue = q;
            shared.stopRequested = false;
            shared.renderDirty = true;
        }
        if (stopEvent) {
            ResetEvent(stopEvent);
        }
        if (inkEvent) ResetEvent(inkEvent);
        awaitingFirstMove = false;
        uiDisposed.store(false, std::memory_order_release);
        // Raw `this` is lifetime-safe because `StopRenderThread()` joins `renderThread`
        // before `~CanvasSurfaceState()` destroys any member, avoiding shared_ptr cycles.
        renderThread = std::thread([this]() {
            this->RenderThreadMain();
        });
    }

    void StopRenderThread(bool detachPanelFromUiThread) {
        uiDisposed.store(true, std::memory_order_release);
        swapChainGeneration.fetch_add(1, std::memory_order_acq_rel);
        if (stopEvent) {
            SetEvent(stopEvent);
        }
        {
            SrwGuard g(sharedLock);
            shared.stopRequested = true;
            shared.renderDirty = true;
        }
        WakeAllConditionVariable(&wakeCv);
        if (renderThread.joinable()) {
            renderThread.join();
        }
        pendingChainGeneration.store(0, std::memory_order_release);
        pendingChain = nullptr;
        if (detachPanelFromUiThread && panel) {
            if (auto native = panel.try_as<CanvasSwapChainPanelNative>()) {
                native->SetSwapChain(nullptr);
            }
        }
    }

    // The first DispatcherQueue turn can arrive *after* XAML has committed its
    // initial layout. Loaded/Rendering can take the same handoff earlier. No UI
    // thread waits for the GPU, and only the newest generation may attach.
    void AttachPendingChainOnUi() {
        if (!pendingChainGeneration.load(std::memory_order_acquire) ||
            uiDisposed.load(std::memory_order_acquire)) return;
        winrt::com_ptr<IDXGISwapChain1> sc;
        uint64_t gen;
        {
            SrwGuard g(sharedLock);
            gen = pendingChainGeneration.exchange(0, std::memory_order_acq_rel);
            sc = std::move(pendingChain);
        }
        if (gen != swapChainGeneration.load(std::memory_order_acquire)) return;
        if (auto native = panel.try_as<CanvasSwapChainPanelNative>()) {
            native->SetSwapChain(sc ? sc.get() : nullptr);
            if (sc) WakeRenderThread();
        }
    }

    void EnqueueSetSwapChainOnUi(winrt::com_ptr<IDXGISwapChain1> sc, uint64_t gen) {
        dispatching::DispatcherQueue q{nullptr};
        {
            SrwGuard g(sharedLock);
            q = dispatcherQueue;
            pendingChain = std::move(sc);
            pendingChainGeneration.store(gen, std::memory_order_release);
        }
        if (q) {
            q.TryEnqueue([weak = selfWeak]() {
                if (auto s = weak.lock()) s->AttachPendingChainOnUi();
            });
        }
    }

    void EnqueueCursorUpdateOnUi() {
        dispatching::DispatcherQueue q{nullptr};
        {
            SrwGuard g(sharedLock);
            q = dispatcherQueue;
        }
        if (!q) return;
        auto weak = selfWeak;
        q.TryEnqueue([weak]() {
            auto s = weak.lock();
            if (!s || s->uiDisposed.load(std::memory_order_acquire)) return;
            s->UpdateCursor();
        });
    }

    void EnqueueTextImeSyncOnUi(bool allowFocus) {
        dispatching::DispatcherQueue q{nullptr};
        {
            SrwGuard g(sharedLock);
            q = dispatcherQueue;
        }
        if (!q) return;
        auto weak = selfWeak;
        q.TryEnqueue([weak, allowFocus]() {
            auto s = weak.lock();
            if (!s || s->uiDisposed.load(std::memory_order_acquire)) return;
            s->SyncTextImeFocusAndPositionOnUi(allowFocus);
        });
    }

    // -------------------------------------------------------------------------
    // UI-Thread Helpers (Zero D3D/D2D, Zero JSON)
    // -------------------------------------------------------------------------

    uint32_t CurrentModifiers() const {
        uint32_t m = 0;
        if ((GetKeyState(VK_SHIFT) & 0x8000) != 0) m |= kModShift;
        if ((GetKeyState(VK_MENU) & 0x8000) != 0) m |= kModAlt;
        if ((GetKeyState(VK_CONTROL) & 0x8000) != 0) m |= kModCtrl;
        if ((GetKeyState(VK_LWIN) & 0x8000) != 0 || (GetKeyState(VK_RWIN) & 0x8000) != 0) m |= kModMeta;
        if (spacePressed || (GetKeyState(VK_SPACE) & 0x8000) != 0) m |= kModSpace;
        return m;
    }

    static bool HasCommandModifiersHeld() {
        return (GetKeyState(VK_CONTROL) & 0x8000) != 0 ||
               (GetKeyState(VK_MENU) & 0x8000) != 0 ||
               (GetKeyState(VK_LWIN) & 0x8000) != 0 ||
               (GetKeyState(VK_RWIN) & 0x8000) != 0;
    }

    bool HasOpenPopupOrDialog() const {
        auto xr = host.XamlRoot();
        if (!xr) return false;
        auto popups = media::VisualTreeHelper::GetOpenPopupsForXamlRoot(xr);
        if (!popups) return false;
        for (auto const& popup : popups) {
            if (!popup || !popup.IsOpen()) continue;
            auto child = popup.Child();
            if (!child) continue;
            if (child.try_as<controls::ToolTip>()) continue;
            if (child.IsHitTestVisible()) return true;
        }
        return false;
    }

    bool IsImeProxyNode(winrt::Windows::Foundation::IInspectable const& obj) const {
        if (!obj || !imeProxy) return false;
        auto el = obj.try_as<xaml::DependencyObject>();
        auto proxyEl = imeProxy.try_as<xaml::DependencyObject>();
        if (!el || !proxyEl) return false;
        if (el == proxyEl) return true;
        for (auto node = media::VisualTreeHelper::GetParent(el); node;
             node = media::VisualTreeHelper::GetParent(node)) {
            if (node == proxyEl) return true;
        }
        return false;
    }

    bool IsImeProxyFocused() const {
        auto xr = host.XamlRoot();
        if (!xr) return false;
        auto focused = xaml::Input::FocusManager::GetFocusedElement(xr);
        return IsImeProxyNode(focused);
    }

    bool IsExternalTextControlFocused() const {
        auto xr = host.XamlRoot();
        if (!xr) return false;
        auto focused = xaml::Input::FocusManager::GetFocusedElement(xr);
        if (!focused || IsImeProxyNode(focused)) return false;
        auto isEditableNode = [&](winrt::Windows::Foundation::IInspectable const& obj) -> bool {
            if (!obj || IsImeProxyNode(obj)) return false;
            if (obj.try_as<controls::TextBox>() ||
                obj.try_as<controls::PasswordBox>() ||
                obj.try_as<controls::RichEditBox>() ||
                obj.try_as<controls::AutoSuggestBox>()) {
                return true;
            }
            if (auto cb = obj.try_as<controls::ComboBox>()) {
                if (cb.IsEditable()) return true;
            }
            return false;
        };
        if (isEditableNode(focused)) return true;
        for (auto node = focused.try_as<xaml::DependencyObject>(); node;
             node = media::VisualTreeHelper::GetParent(node)) {
            if (isEditableNode(node)) return true;
        }
        return false;
    }

    bool IsTextInputFocused() const {
        if (misarin_bridge_text_is_editing() != 0) {
            return true;
        }
        return IsExternalTextControlFocused();
    }

    void RefreshPanelMetricsOnUi(bool requestAutoFit) {
        double w = panel.ActualWidth();
        double h = panel.ActualHeight();
        float sx = (std::max)(0.5f, panel.CompositionScaleX());
        float sy = (std::max)(0.5f, panel.CompositionScaleY());
        if (w > 0.0) uiCachedPanelWidth = w;
        if (h > 0.0) uiCachedPanelHeight = h;
        {
            SrwGuard g(sharedLock);
            if (w > 0.0) shared.panelWidth = w;
            if (h > 0.0) shared.panelHeight = h;
            shared.scaleX = sx;
            shared.scaleY = sy;
            if (requestAutoFit) shared.pendingAutoFit = true;
            shared.renderDirty = true;
        }
        WakeAllConditionVariable(&wakeCv);
    }

    // Ultra-fast zero-JSON viewport snapshot read for UI-thread input coordinate mapping.
    void SyncUiViewportFromBridgeFast() {
        MisarinBridgeViewport vp{};
        if (misarin_bridge_read_viewport(&vp) != 0) {
            SrwGuard g(sharedLock);
            shared.uiZoom = (std::max)(0.05, vp.zoom);
            shared.uiPanX = vp.pan_x;
            shared.uiPanY = vp.pan_y;
            shared.uiRotationDeg = vp.rotation_deg;
            if (vp.canvas_w >= 1) shared.uiCanvasWidth = vp.canvas_w;
            if (vp.canvas_h >= 1) shared.uiCanvasHeight = vp.canvas_h;
            shared.uiShowRulers = (vp.flags & kFlagShowRulers) != 0;
            shared.uiMirrorPreview = (vp.flags & kFlagMirrorPreview) != 0;
            shared.uiHasViewport = true;
        }
    }

    double UiEffectiveRulerSize() {
        SrwGuard g(sharedLock);
        return shared.uiShowRulers ? kRulerSize : 0.0;
    }

    bool IsPointInPaintAreaUi(double x, double y) {
        double r = UiEffectiveRulerSize();
        double w = uiCachedPanelWidth > 0.0 ? uiCachedPanelWidth : panel.ActualWidth();
        double h = uiCachedPanelHeight > 0.0 ? uiCachedPanelHeight : panel.ActualHeight();
        if (w > 0.0 && h > 0.0) {
            return x >= r && y >= r && x < w && y < h;
        }
        return x >= r && y >= r;
    }

    bool IsHoveringActiveTextBoundsUi() {
        bool active = false;
        double bounds[4]{};
        {
            SrwGuard g(sharedLock);
            active = shared.uiTextPreviewActive;
            for (int i = 0; i < 4; ++i) bounds[i] = shared.uiTextPreviewBounds[i];
        }
        if (!active || !uiHoverValid) return false;
        double minX = (std::min)(bounds[0], bounds[2]);
        double maxX = (std::max)(bounds[0], bounds[2]);
        double minY = (std::min)(bounds[1], bounds[3]);
        double maxY = (std::max)(bounds[1], bounds[3]);
        return uiCursorCanvasX >= minX && uiCursorCanvasX <= maxX &&
               uiCursorCanvasY >= minY && uiCursorCanvasY <= maxY;
    }

#if BERN_WINUI
    winrt::Microsoft::UI::Input::InputCursor EnsureHiddenInputCursor() {
        if (!hiddenInputCursor) {
            hiddenInputCursor = ::bern::winui::B::BernCreateHiddenInputCursor();
        }
        return hiddenInputCursor;
    }

    void ApplyWinUiCursor(winrt::Microsoft::UI::Input::InputCursor const& cursor) {
        if (hitLayer) {
            hitLayer.as<xaml::IUIElementProtected>().ProtectedCursor(cursor);
        }
        if (panel) {
            panel.as<xaml::IUIElementProtected>().ProtectedCursor(cursor);
        }
    }

    static LPCWSTR Win32CursorForInputShape(winrt::Microsoft::UI::Input::InputSystemCursorShape shape) {
        using Shape = winrt::Microsoft::UI::Input::InputSystemCursorShape;
        switch (shape) {
            case Shape::Hand: return IDC_HAND;
            case Shape::SizeAll: return IDC_SIZEALL;
            case Shape::SizeWestEast: return IDC_SIZEWE;
            case Shape::SizeNorthSouth: return IDC_SIZENS;
            case Shape::SizeNorthwestSoutheast: return IDC_SIZENWSE;
            case Shape::SizeNortheastSouthwest: return IDC_SIZENESW;
            case Shape::IBeam: return IDC_IBEAM;
            default: return IDC_ARROW;
        }
    }
#endif

    void UnregisterHiddenCursorProbe() {
        if (uiHiddenCursorProbeToken != 0 && uiHiddenCursorProbeThreadId == ::GetCurrentThreadId()) {
            bern::BernUnregisterHiddenCursorProbe(uiHiddenCursorProbeToken);
            uiHiddenCursorProbeToken = 0;
            uiHiddenCursorProbeThreadId = 0;
        }
    }

    bool ShouldHideCursorForSetCursor(HWND targetHwnd) {
        if (uiDisposed.load(std::memory_order_acquire) || !uiCursorHidden || uiModalOpen || HasOpenPopupOrDialog()) {
            return false;
        }
        HWND root = targetHwnd ? ::GetAncestor(targetHwnd, GA_ROOT) : nullptr;
        HWND primary = WindowManager::PrimaryHwnd();
        if (primary && root && root != primary) {
            return false;
        }
        bool isResizing = false;
        {
            SrwGuard g(sharedLock);
            isResizing = shared.uiBrushResizing;
        }
        if (pointerDown || isResizing) {
            return true;
        }
        if (!root || !panel || !host || host.Visibility() != xaml::Visibility::Visible) {
            return false;
        }
        try {
            auto xr = panel.XamlRoot();
            if (!xr || xr.RasterizationScale() <= 0.0) return false;
            auto rootEl = xr.Content().try_as<xaml::UIElement>();
            if (!rootEl) return false;
            POINT pt{};
            if (!::GetCursorPos(&pt)) return false;
            POINT clientPt = pt;
            if (!::ScreenToClient(root, &clientPt)) return false;
            double scale = xr.RasterizationScale();
            winrt::Windows::Foundation::Point dip{
                static_cast<float>(static_cast<double>(clientPt.x) / scale),
                static_cast<float>(static_cast<double>(clientPt.y) / scale)
            };
            auto local = rootEl.TransformToVisual(panel).TransformPoint(dip);
            if (!IsPointInPaintAreaUi(local.X, local.Y)) {
                return false;
            }
            auto hits = media::VisualTreeHelper::FindElementsInHostCoordinates(dip, rootEl, false);
            if (hits) {
                auto first = hits.First();
                if (first && first.HasCurrent() && !IsElementInsideHost(first.Current())) {
                    return false;
                }
            }
            return true;
        } catch (winrt::hresult_error const&) {
            return false;
        }
    }

    void SyncHiddenCursorProbe(bool active) {
        if (active) {
            if (uiHiddenCursorProbeToken == 0) {
                auto weak = selfWeak;
                uiHiddenCursorProbeThreadId = ::GetCurrentThreadId();
                uiHiddenCursorProbeToken = bern::BernRegisterHiddenCursorProbe(
                    WindowManager::PrimaryHwnd(),
                    [weak](HWND targetHwnd) {
                        if (auto s = weak.lock()) {
                            return s->ShouldHideCursorForSetCursor(targetHwnd);
                        }
                        return false;
                    }
                );
            }
        } else {
            UnregisterHiddenCursorProbe();
        }
    }

    void UpdateCursor() {
        bool occluded = uiModalOpen || HasOpenPopupOrDialog();
        if (occluded) {
            bool wasHidden = uiCursorHidden;
            uiHoverValid = false;
            uiCursorHidden = false;
            SyncHiddenCursorProbe(false);
            {
                SrwGuard g(sharedLock);
                shared.hoverValid = false;
            }
#if BERN_WINUI
            auto arrowShape = winrt::Microsoft::UI::Input::InputSystemCursorShape::Arrow;
            int arrowVal = static_cast<int>(arrowShape);
            if (lastAppliedCursorShape != arrowVal || wasHidden) {
                lastAppliedCursorShape = arrowVal;
                ApplyWinUiCursor(winrt::Microsoft::UI::Input::InputSystemCursor::Create(arrowShape));
                ::SetCursor(::LoadCursorW(nullptr, IDC_ARROW));
            }
#else
            ::SetCursor(::LoadCursorW(nullptr, IDC_ARROW));
#endif
            return;
        }

        std::wstring curKind;
        bool textActive = false;
        std::wstring textHoverCur;
        bool isResizing = false;
        {
            SrwGuard g(sharedLock);
            curKind = shared.uiCursorKind;
            textActive = shared.uiTextPreviewActive;
            textHoverCur = shared.uiTextHoverCursor;
            isResizing = shared.uiBrushResizing;
        }
        bool inTextBounds = IsHoveringActiveTextBoundsUi();
        lastHoverInTextBounds = inTextBounds;
        lastTextHoverCursor = textHoverCur;
        bool selfDrawnTool = (curKind == L"brush" || curKind == L"crosshair" ||
                              curKind == L"eyedropper" || curKind == L"bucket" ||
                              curKind == L"wand");
        bool hideSystemCursor = !spacePressed && !middlePanning && !toolPanning &&
                                !toolRotating && !multiTouchActive && !textActive && selfDrawnTool &&
                                (uiHoverValid || pointerDown || isResizing);
        bool wasHiddenBefore = uiCursorHidden;
        uiCursorHidden = hideSystemCursor;
        SyncHiddenCursorProbe(hideSystemCursor);
#if BERN_WINUI
        if (hideSystemCursor) {
            if (lastAppliedCursorShape != kCursorShapeHidden) {
                lastAppliedCursorShape = kCursorShapeHidden;
                ApplyWinUiCursor(EnsureHiddenInputCursor());
            }
            bern::BernApplyNativeHiddenCursor();
            return;
        }
        auto shape = winrt::Microsoft::UI::Input::InputSystemCursorShape::Arrow;
        if (spacePressed || middlePanning || toolPanning || curKind == L"hand") {
            shape = winrt::Microsoft::UI::Input::InputSystemCursorShape::Hand;
        } else if (toolRotating || curKind == L"rotate") {
            shape = winrt::Microsoft::UI::Input::InputSystemCursorShape::SizeAll;
        } else if (textActive) {
            if (textHoverCur == L"move") {
                shape = winrt::Microsoft::UI::Input::InputSystemCursorShape::SizeAll;
            } else if (textHoverCur == L"resize_ew") {
                shape = winrt::Microsoft::UI::Input::InputSystemCursorShape::SizeWestEast;
            } else if (textHoverCur == L"resize_ns") {
                shape = winrt::Microsoft::UI::Input::InputSystemCursorShape::SizeNorthSouth;
            } else if (textHoverCur == L"resize_nwse") {
                shape = winrt::Microsoft::UI::Input::InputSystemCursorShape::SizeNorthwestSoutheast;
            } else if (textHoverCur == L"resize_nesw") {
                shape = winrt::Microsoft::UI::Input::InputSystemCursorShape::SizeNortheastSouthwest;
            } else if (textHoverCur == L"rotate") {
                shape = winrt::Microsoft::UI::Input::InputSystemCursorShape::Hand;
            } else {
                shape = winrt::Microsoft::UI::Input::InputSystemCursorShape::IBeam;
            }
        } else if (curKind == L"text") {
            shape = inTextBounds
                ? winrt::Microsoft::UI::Input::InputSystemCursorShape::SizeAll
                : winrt::Microsoft::UI::Input::InputSystemCursorShape::IBeam;
        }
        int shapeVal = static_cast<int>(shape);
        bool wasHidden = wasHiddenBefore || (lastAppliedCursorShape == kCursorShapeHidden);
        if (shapeVal != lastAppliedCursorShape || wasHidden) {
            lastAppliedCursorShape = shapeVal;
            ApplyWinUiCursor(winrt::Microsoft::UI::Input::InputSystemCursor::Create(shape));
            if (wasHidden) {
                ::SetCursor(::LoadCursorW(nullptr, Win32CursorForInputShape(shape)));
            }
        }
#else
        if (hideSystemCursor) {
            bern::BernApplyNativeHiddenCursor();
            return;
        }
        LPCWSTR cur = IDC_ARROW;
        if (spacePressed || middlePanning || toolPanning || curKind == L"hand") {
            cur = IDC_HAND;
        } else if (toolRotating || curKind == L"rotate") {
            cur = IDC_SIZEALL;
        } else if (textActive) {
            if (textHoverCur == L"move") {
                cur = IDC_SIZEALL;
            } else if (textHoverCur == L"resize_ew") {
                cur = IDC_SIZEWE;
            } else if (textHoverCur == L"resize_ns") {
                cur = IDC_SIZENS;
            } else if (textHoverCur == L"resize_nwse") {
                cur = IDC_SIZENWSE;
            } else if (textHoverCur == L"resize_nesw") {
                cur = IDC_SIZENESW;
            } else if (textHoverCur == L"rotate") {
                cur = IDC_HAND;
            } else {
                cur = IDC_IBEAM;
            }
        } else if (curKind == L"text") {
            cur = inTextBounds ? IDC_SIZEALL : IDC_IBEAM;
        }
        ::SetCursor(::LoadCursorW(nullptr, cur));
#endif
    }

    static void ComputeViewToCanvas(
        double vx,
        double vy,
        double vw,
        double vh,
        double rulerInset,
        double vpZoom,
        double vpPanX,
        double vpPanY,
        double vpRotDeg,
        uint32_t vpCanvasW,
        uint32_t vpCanvasH,
        bool vpMirror,
        double& cxOut,
        double& cyOut
    ) {
        double paintW = (std::max)(1.0, vw - rulerInset);
        double paintH = (std::max)(1.0, vh - rulerInset);
        double cx = rulerInset + paintW * 0.5 + vpPanX;
        double cy = rulerInset + paintH * 0.5 + vpPanY;
        double dx = vx - cx;
        double dy = vy - cy;
        double rad = -vpRotDeg * kPi / 180.0;
        double cosR = std::cos(rad);
        double sinR = std::sin(rad);
        double invZ = 1.0 / (std::max)(0.05, vpZoom);
        double rx = (dx * cosR - dy * sinR) * invZ;
        double ry = (dx * sinR + dy * cosR) * invZ;
        cxOut = rx + static_cast<double>(vpCanvasW) * 0.5;
        cyOut = ry + static_cast<double>(vpCanvasH) * 0.5;
        if (vpMirror) {
            cxOut = static_cast<double>(vpCanvasW) - cxOut;
        }
    }

    void UiViewToCanvas(double vx, double vy, double& cxOut, double& cyOut) {
        double vw = uiCachedPanelWidth;
        double vh = uiCachedPanelHeight;
        if (vw < 1.0 || vh < 1.0) {
            vw = panel.ActualWidth();
            vh = panel.ActualHeight();
            if (vw > 0.0) uiCachedPanelWidth = vw;
            if (vh > 0.0) uiCachedPanelHeight = vh;
        }
        double z, px, py, rot, r;
        uint32_t cw, ch;
        bool mir;
        {
            SrwGuard g(sharedLock);
            z = shared.uiZoom;
            px = shared.uiPanX;
            py = shared.uiPanY;
            rot = shared.uiRotationDeg;
            cw = shared.uiCanvasWidth;
            ch = shared.uiCanvasHeight;
            mir = shared.uiMirrorPreview;
            r = shared.uiShowRulers ? kRulerSize : 0.0;
        }
        ComputeViewToCanvas(vx, vy, vw, vh, r, z, px, py, rot, cw, ch, mir, cxOut, cyOut);
    }

    void UiCanvasToView(double px, double py, double& vxOut, double& vyOut) {
        double vw = uiCachedPanelWidth;
        double vh = uiCachedPanelHeight;
        if (vw < 1.0 || vh < 1.0) {
            vw = panel.ActualWidth();
            vh = panel.ActualHeight();
            if (vw > 0.0) uiCachedPanelWidth = vw;
            if (vh > 0.0) uiCachedPanelHeight = vh;
        }
        double z, pxPan, pyPan, rot, r;
        uint32_t cw, ch;
        bool mir;
        {
            SrwGuard g(sharedLock);
            z = shared.uiZoom;
            pxPan = shared.uiPanX;
            pyPan = shared.uiPanY;
            rot = shared.uiRotationDeg;
            cw = shared.uiCanvasWidth;
            ch = shared.uiCanvasHeight;
            mir = shared.uiMirrorPreview;
            r = shared.uiShowRulers ? kRulerSize : 0.0;
        }
        double paintW = (std::max)(1.0, vw - r);
        double paintH = (std::max)(1.0, vh - r);
        double lx = mir ? (static_cast<double>(cw) - px) : px;
        double ox = (lx - static_cast<double>(cw) * 0.5) * z;
        double oy = (py - static_cast<double>(ch) * 0.5) * z;
        double rad = rot * kPi / 180.0;
        double cosR = std::cos(rad);
        double sinR = std::sin(rad);
        vxOut = r + paintW * 0.5 + pxPan + (ox * cosR - oy * sinR);
        vyOut = r + paintH * 0.5 + pyPan + (ox * sinR + oy * cosR);
    }

    // -------------------------------------------------------------------------
    // UI-Thread In-Canvas Text Input, IME Proxy, Clipboard & Keyboard Shortcuts
    // -------------------------------------------------------------------------

    static std::string NormalizeLineEndingsToLf(std::string const& raw) {
        std::string out;
        out.reserve(raw.size());
        for (size_t i = 0; i < raw.size(); ++i) {
            char c = raw[i];
            if (c == '\r') {
                if (i + 1 < raw.size() && raw[i + 1] == '\n') {
                    ++i;
                }
                out.push_back('\n');
            } else {
                out.push_back(c);
            }
        }
        return out;
    }

    void ClearImeProxyBufferUi() {
        if (!imeProxy) return;
        suppressImeProxyEvents = true;
        if (!imeProxy.Text().empty()) {
            imeProxy.Text(L"");
        }
        suppressImeProxyEvents = false;
    }

    void UpdateImeProxyPositionOnUi() {
        if (!imeProxy) return;
        double vw = uiCachedPanelWidth;
        double vh = uiCachedPanelHeight;
        if (vw < 1.0 || vh < 1.0) {
            vw = panel.ActualWidth();
            vh = panel.ActualHeight();
            if (vw > 0.0) uiCachedPanelWidth = vw;
            if (vh > 0.0) uiCachedPanelHeight = vh;
        }
        if (vw < 1.0 || vh < 1.0) return;

        float x0 = 0.0f, y0 = 0.0f, x1 = 0.0f, y1 = 0.0f;
        uint32_t selLoc = 0, selLen = 0, markedLoc = 0, markedLen = 0;
        bool hasCaret = misarin_bridge_text_get_ime_state(
            &x0, &y0, &x1, &y1, &selLoc, &selLen, &markedLoc, &markedLen
        ) != 0;
        double cx0 = static_cast<double>(x0);
        double cy0 = static_cast<double>(y0);
        double cx1 = static_cast<double>(x1);
        double cy1 = static_cast<double>(y1);
        if (!hasCaret) {
            SrwGuard g(sharedLock);
            if (!shared.uiTextHasCaret) return;
            cx0 = shared.uiTextCaretX0;
            cy0 = shared.uiTextCaretY0;
            cx1 = shared.uiTextCaretX1;
            cy1 = shared.uiTextCaretY1;
        }

        double vx0 = 0.0, vy0 = 0.0, vx1 = 0.0, vy1 = 0.0;
        UiCanvasToView(cx0, cy0, vx0, vy0);
        UiCanvasToView(cx1, cy1, vx1, vy1);

        double caretH = std::hypot(vx1 - vx0, vy1 - vy0);
        double boxH = (std::clamp)(caretH, 14.0, 64.0);
        double left = (std::clamp)((std::min)(vx0, vx1), 0.0, (std::max)(0.0, vw - 4.0));
        double top = (std::clamp)((std::min)(vy0, vy1), 0.0, (std::max)(0.0, vh - boxH));

        if (std::fabs(left - lastImeProxyLeft) > 0.5) {
            controls::Canvas::SetLeft(imeProxy, left);
            lastImeProxyLeft = left;
        }
        if (std::fabs(top - lastImeProxyTop) > 0.5) {
            controls::Canvas::SetTop(imeProxy, top);
            lastImeProxyTop = top;
        }
        if (std::fabs(boxH - lastImeProxyHeight) > 0.5) {
            imeProxy.Height(boxH);
            lastImeProxyHeight = boxH;
        }
    }

    void SyncTextImeFocusAndPositionOnUi(bool forceFocusCanvas) {
        if (!imeProxy || uiDisposed.load(std::memory_order_acquire)) return;
        bool editing = misarin_bridge_text_is_editing() != 0;
        uint64_t sessionSeq = 0;
        {
            SrwGuard g(sharedLock);
            sessionSeq = shared.uiTextSessionSeq;
        }

        if (editing) {
            bool newlyActivated = !uiLastTextSessionActive ||
                                  (sessionSeq != 0 && sessionSeq != uiLastTextSessionSeq);
            uiLastTextSessionActive = true;
            uiLastTextSessionSeq = sessionSeq;

            if (spacePressed) {
                spacePressed = false;
                UpdateCursor();
                SyncNavOverlayHiddenToShared(false);
            }

            bool wasCollapsed = (imeProxy.Visibility() != xaml::Visibility::Visible);
            if (wasCollapsed) {
                imeProxy.Visibility(xaml::Visibility::Visible);
            }
            UpdateImeProxyPositionOnUi();

            bool shouldFocus = !HasOpenPopupOrDialog() &&
                               (forceFocusCanvas || (newlyActivated && !IsExternalTextControlFocused()));
            if (shouldFocus && !IsImeProxyFocused()) {
                bool focusedNow = imeProxy.Focus(xaml::FocusState::Programmatic);
                if (!focusedNow || wasCollapsed) {
                    dispatching::DispatcherQueue q{nullptr};
                    {
                        SrwGuard g(sharedLock);
                        q = dispatcherQueue;
                    }
                    if (q) {
                        auto weak = selfWeak;
                        q.TryEnqueue([weak, forceFocusCanvas]() {
                            auto s = weak.lock();
                            if (!s || s->uiDisposed.load(std::memory_order_acquire)) return;
                            if (misarin_bridge_text_is_editing() == 0) return;
                            if (s->HasOpenPopupOrDialog()) return;
                            if (!forceFocusCanvas && s->IsExternalTextControlFocused()) return;
                            if (s->imeProxy && s->imeProxy.Visibility() == xaml::Visibility::Visible) {
                                s->UpdateImeProxyPositionOnUi();
                                if (!s->IsImeProxyFocused()) {
                                    s->imeProxy.Focus(xaml::FocusState::Programmatic);
                                }
                            }
                        });
                    }
                }
            }
        } else {
            bool wasActive = uiLastTextSessionActive;
            uiLastTextSessionActive = false;
            uiLastTextSessionSeq = 0;
            imeComposing = false;
            lastSentPreeditUtf8.clear();
            ClearImeProxyBufferUi();
            bool proxyHadFocus = IsImeProxyFocused();
            if (imeProxy.Visibility() != xaml::Visibility::Collapsed) {
                imeProxy.Visibility(xaml::Visibility::Collapsed);
            }
            if ((proxyHadFocus || wasActive) && !HasOpenPopupOrDialog() && !IsExternalTextControlFocused()) {
                host.Focus(xaml::FocusState::Programmatic);
            }
        }
    }

    void SyncImeProxyPreedit(int32_t compStart, int32_t compLen) {
        if (!imeProxy || misarin_bridge_text_is_editing() == 0) return;
        winrt::hstring rawText = imeProxy.Text();
        std::wstring wide(rawText.c_str(), rawText.size());

        size_t totalLen = wide.size();
        size_t startIdx = 0;
        size_t subLen = totalLen;
        if (compStart >= 0 && compLen >= 0 &&
            static_cast<size_t>(compStart) <= totalLen &&
            static_cast<size_t>(compStart + compLen) <= totalLen &&
            compLen > 0) {
            startIdx = static_cast<size_t>(compStart);
            subLen = static_cast<size_t>(compLen);
        }

        std::wstring compWide = wide.substr(startIdx, subLen);
        std::string utf8 = NormalizeLineEndingsToLf(winrt::to_string(winrt::hstring(compWide)));
        if (utf8.empty()) {
            if (!lastSentPreeditUtf8.empty()) {
                lastSentPreeditUtf8.clear();
                misarin_bridge_text_clear_preedit();
                WakeRenderThread();
            }
            return;
        }

        int32_t rawSelStart = imeProxy.SelectionStart();
        int32_t rawSelLen = imeProxy.SelectionLength();
        uint32_t selStartUtf16 = 0;
        if (rawSelStart > static_cast<int32_t>(startIdx)) {
            selStartUtf16 = static_cast<uint32_t>((std::min)(
                static_cast<size_t>(rawSelStart) - startIdx,
                compWide.size()
            ));
        }
        uint32_t selLenUtf16 = rawSelLen > 0
            ? static_cast<uint32_t>((std::min)(
                static_cast<size_t>(rawSelLen),
                compWide.size() - selStartUtf16
            ))
            : 0u;

        lastSentPreeditUtf8 = utf8;
        if (misarin_bridge_text_set_preedit(
                reinterpret_cast<uint8_t const*>(utf8.data()),
                utf8.size(),
                selStartUtf16,
                selLenUtf16) != 0) {
            WakeRenderThread();
            UpdateImeProxyPositionOnUi();
        }
    }

    void CommitImeProxyBuffer(bool clearPreeditWhenEmpty) {
        if (!imeProxy || misarin_bridge_text_is_editing() == 0) {
            ClearImeProxyBufferUi();
            lastSentPreeditUtf8.clear();
            return;
        }
        winrt::hstring rawText = imeProxy.Text();
        ClearImeProxyBufferUi();
        lastSentPreeditUtf8.clear();

        if (rawText.empty()) {
            if (clearPreeditWhenEmpty && misarin_bridge_text_clear_preedit() != 0) {
                WakeRenderThread();
                UpdateImeProxyPositionOnUi();
            }
            return;
        }

        std::string utf8 = NormalizeLineEndingsToLf(winrt::to_string(rawText));
        if (utf8.empty()) {
            if (clearPreeditWhenEmpty && misarin_bridge_text_clear_preedit() != 0) {
                WakeRenderThread();
            }
            return;
        }

        if (misarin_bridge_text_insert(
                reinterpret_cast<uint8_t const*>(utf8.data()),
                utf8.size()) != 0) {
            WakeRenderThread();
            UpdateImeProxyPositionOnUi();
        }
    }

    bool CopySelectionToClipboard(bool cut) {
        int32_t probe = misarin_bridge_text_copy_selection(nullptr, 0, 0);
        if (probe >= 0) {
            return false;
        }
        size_t required = static_cast<size_t>(-probe);
        std::string buf(required, '\0');
        int32_t written = misarin_bridge_text_copy_selection(
            reinterpret_cast<uint8_t*>(buf.data()),
            buf.size(),
            cut ? 1 : 0
        );
        if (written <= 0) {
            return false;
        }
        buf.resize(static_cast<size_t>(written));
        try {
            winrt::Windows::ApplicationModel::DataTransfer::DataPackage pkg;
            pkg.SetText(winrt::to_hstring(buf));
            winrt::Windows::ApplicationModel::DataTransfer::Clipboard::SetContent(pkg);
            winrt::Windows::ApplicationModel::DataTransfer::Clipboard::Flush();
        } catch (...) {
        }
        if (cut) {
            WakeRenderThread();
            UpdateImeProxyPositionOnUi();
        }
        return true;
    }

    static winrt::fire_and_forget PasteFromClipboardAsync(std::weak_ptr<CanvasSurfaceState> weak) {
        winrt::hstring pasted;
        try {
            auto content = winrt::Windows::ApplicationModel::DataTransfer::Clipboard::GetContent();
            if (!content || !content.Contains(
                    winrt::Windows::ApplicationModel::DataTransfer::StandardDataFormats::Text())) {
                co_return;
            }
            pasted = co_await content.GetTextAsync();
        } catch (...) {
            co_return;
        }
        auto s = weak.lock();
        if (!s || s->uiDisposed.load(std::memory_order_acquire)) co_return;
        if (pasted.empty() || misarin_bridge_text_is_editing() == 0) co_return;
        std::string utf8 = NormalizeLineEndingsToLf(winrt::to_string(pasted));
        if (utf8.empty()) co_return;
        if (misarin_bridge_text_insert(
                reinterpret_cast<uint8_t const*>(utf8.data()),
                utf8.size()) != 0) {
            s->WakeRenderThread();
            s->EnqueueTextImeSyncOnUi(false);
        }
    }

    void DispatchTextKeyActionOnUi(uint32_t actionCode, uint32_t modifiers) {
        int32_t changed = misarin_bridge_text_key_action(actionCode, modifiers);
        if (changed != 0) {
            WakeRenderThread();
        }
        SyncTextImeFocusAndPositionOnUi(false);
        UpdateCursor();
    }

    bool HandleTextPreviewKeyDown(xaml::Input::KeyRoutedEventArgs const& e) {
        if (misarin_bridge_text_is_editing() == 0) {
            return false;
        }
        if (imeComposing) {
            return false;
        }
        auto key = e.Key();
        int vk = static_cast<int>(key);
        if (vk == VK_PROCESSKEY) {
            return false;
        }

        bool shift = (GetKeyState(VK_SHIFT) & 0x8000) != 0;
        bool alt = (GetKeyState(VK_MENU) & 0x8000) != 0;
        bool ctrl = (GetKeyState(VK_CONTROL) & 0x8000) != 0;
        bool meta = (GetKeyState(VK_LWIN) & 0x8000) != 0 || (GetKeyState(VK_RWIN) & 0x8000) != 0;

        uint32_t mods = 0;
        if (shift) mods |= kModShift;
        if (alt) mods |= kModAlt;
        if (ctrl) mods |= kModCtrl;
        if (meta) mods |= kModMeta;

        using VK = winrt::Windows::System::VirtualKey;

        // Alt+Ctrl+Arrows: letter spacing (Left/Right) & line height (Up/Down)
        if (alt && ctrl && !meta) {
            if (key == VK::Left) {
                DispatchTextKeyActionOnUi(TEXT_ACTION_DECREASE_LETTER_SPACING, mods);
                return true;
            }
            if (key == VK::Right) {
                DispatchTextKeyActionOnUi(TEXT_ACTION_INCREASE_LETTER_SPACING, mods);
                return true;
            }
            if (key == VK::Up) {
                DispatchTextKeyActionOnUi(TEXT_ACTION_DECREASE_LINE_HEIGHT, mods);
                return true;
            }
            if (key == VK::Down) {
                DispatchTextKeyActionOnUi(TEXT_ACTION_INCREASE_LINE_HEIGHT, mods);
                return true;
            }
        }

        // Ctrl shortcuts (clipboard, undo/redo, commit, select all, typography styles, font size)
        if (ctrl && !alt && !meta) {
            if (key == VK::Enter) {
                DispatchTextKeyActionOnUi(TEXT_ACTION_COMMIT, 0);
                return true;
            }
            if (shift) {
                if (key == VK::Z) {
                    DispatchTextKeyActionOnUi(TEXT_ACTION_REDO, 0);
                    return true;
                }
                if (vk == VK_OEM_COMMA) {
                    DispatchTextKeyActionOnUi(TEXT_ACTION_DECREASE_FONT_SIZE, 0);
                    return true;
                }
                if (vk == VK_OEM_PERIOD) {
                    DispatchTextKeyActionOnUi(TEXT_ACTION_INCREASE_FONT_SIZE, 0);
                    return true;
                }
                if (key == VK::X) {
                    DispatchTextKeyActionOnUi(TEXT_ACTION_TOGGLE_STRIKETHROUGH, 0);
                    return true;
                }
            } else {
                switch (key) {
                case VK::A:
                    DispatchTextKeyActionOnUi(TEXT_ACTION_SELECT_ALL, 0);
                    return true;
                case VK::C:
                    CopySelectionToClipboard(false);
                    return true;
                case VK::X:
                    CopySelectionToClipboard(true);
                    return true;
                case VK::V:
                    PasteFromClipboardAsync(shared_from_this());
                    return true;
                case VK::Z:
                    DispatchTextKeyActionOnUi(TEXT_ACTION_UNDO, 0);
                    return true;
                case VK::Y:
                    DispatchTextKeyActionOnUi(TEXT_ACTION_REDO, 0);
                    return true;
                case VK::B:
                    DispatchTextKeyActionOnUi(TEXT_ACTION_TOGGLE_BOLD, 0);
                    return true;
                case VK::I:
                    DispatchTextKeyActionOnUi(TEXT_ACTION_TOGGLE_ITALIC, 0);
                    return true;
                case VK::U:
                    DispatchTextKeyActionOnUi(TEXT_ACTION_TOGGLE_UNDERLINE, 0);
                    return true;
                default:
                    break;
                }
            }
        }

        // Navigation & editing keys
        if (!alt && !meta) {
            switch (key) {
            case VK::Left:
                DispatchTextKeyActionOnUi(TEXT_ACTION_LEFT, mods);
                return true;
            case VK::Right:
                DispatchTextKeyActionOnUi(TEXT_ACTION_RIGHT, mods);
                return true;
            case VK::Up:
                DispatchTextKeyActionOnUi(TEXT_ACTION_UP, mods);
                return true;
            case VK::Down:
                DispatchTextKeyActionOnUi(TEXT_ACTION_DOWN, mods);
                return true;
            case VK::Home:
                DispatchTextKeyActionOnUi(ctrl ? TEXT_ACTION_DOC_START : TEXT_ACTION_HOME, mods);
                return true;
            case VK::End:
                DispatchTextKeyActionOnUi(ctrl ? TEXT_ACTION_DOC_END : TEXT_ACTION_END, mods);
                return true;
            case VK::Back:
                DispatchTextKeyActionOnUi(TEXT_ACTION_BACKSPACE, mods);
                return true;
            case VK::Delete:
                DispatchTextKeyActionOnUi(TEXT_ACTION_DELETE, mods);
                return true;
            case VK::Enter:
                if (e.KeyStatus().IsExtendedKey && !shift) {
                    DispatchTextKeyActionOnUi(TEXT_ACTION_COMMIT, 0);
                } else {
                    DispatchTextKeyActionOnUi(TEXT_ACTION_NEWLINE, mods);
                }
                return true;
            case VK::Tab:
                if (!ctrl) {
                    DispatchTextKeyActionOnUi(TEXT_ACTION_TAB, mods);
                    return true;
                }
                break;
            case VK::Escape:
                DispatchTextKeyActionOnUi(TEXT_ACTION_CANCEL, 0);
                return true;
            default:
                break;
            }
        }

        return false;
    }

    // -------------------------------------------------------------------------
    // Render-Thread Coordinate Helpers
    // -------------------------------------------------------------------------

    double RenderRulerSize() const {
        return showRulers ? kRulerSize : 0.0;
    }

    void RenderViewToCanvas(double vx, double vy, double vw, double vh, double& cxOut, double& cyOut) const {
        ComputeViewToCanvas(
            vx, vy, vw, vh, RenderRulerSize(),
            zoom, panX, panY, rotationDeg, canvasWidth, canvasHeight, mirrorPreview,
            cxOut, cyOut
        );
    }

    D2D1_POINT_2F CanvasToView(double px, double py, double vw, double vh) const {
        double r = RenderRulerSize();
        double paintW = (std::max)(1.0, vw - r);
        double paintH = (std::max)(1.0, vh - r);
        double lx = mirrorPreview ? (static_cast<double>(canvasWidth) - px) : px;
        double ox = (lx - static_cast<double>(canvasWidth) * 0.5) * zoom;
        double oy = (py - static_cast<double>(canvasHeight) * 0.5) * zoom;
        double rad = rotationDeg * kPi / 180.0;
        double cosR = std::cos(rad);
        double sinR = std::sin(rad);
        float vx = static_cast<float>(r + paintW * 0.5 + panX + (ox * cosR - oy * sinR));
        float vy = static_cast<float>(r + paintH * 0.5 + panY + (ox * sinR + oy * cosR));
        return D2D1::Point2F(vx, vy);
    }

    void ReportCanvasViewportIfNeededRenderThread(double vw, double vh) {
        if (!std::isfinite(vw) || !std::isfinite(vh) || vw < 1.0 || vh < 1.0) return;
        double r = RenderRulerSize();
        if (std::fabs(vw - lastReportedViewportW) > 1e-3 ||
            std::fabs(vh - lastReportedViewportH) > 1e-3 ||
            std::fabs(r - lastReportedViewportRuler) > 1e-3)
        {
            lastReportedViewportW = vw;
            lastReportedViewportH = vh;
            lastReportedViewportRuler = r;
            misarin_bridge_set_canvas_viewport(vw, vh, r);
        }
    }

    bool MaybeAutoFitViewportRenderThread(double vw, double vh) {
        ReportCanvasViewportIfNeededRenderThread(vw, vh);
        double r = RenderRulerSize();
        double paintW = vw - r;
        double paintH = vh - r;
        if (paintW <= 64.0 || paintH <= 64.0) return false;
        if (autoFitted && lastAutoFitW == canvasWidth && lastAutoFitH == canvasHeight) {
            return false;
        }
        autoFitted = true;
        lastAutoFitW = canvasWidth;
        lastAutoFitH = canvasHeight;
        return misarin_bridge_fit_view(paintW, paintH) != 0;
    }

    // -------------------------------------------------------------------------
    // Direct3D 11 / DXGI SwapChain2 (240Hz WaitableObject) / Direct2D 1.1 Setup
    // Executed EXCLUSIVELY on the dedicated render thread.
    // -------------------------------------------------------------------------

    void ReleaseGpuResourcesRenderThread(bool detachPanelAsync) {
        if (d2dContext) {
            d2dContext->SetTarget(nullptr);
        }
        backBufferBitmap = nullptr;
        rulerGlyphAtlas = nullptr;
        glyphAtlasValid = false;
        glyphAtlasKey = GlyphAtlasKey{};
        solidBrush = nullptr;
        checkerBrush = nullptr;
        canvasBitmap = nullptr;
        cachedSelectionGeometry = nullptr;
        selectionGeometriesDirty = true;
        selectionSolidStroke = nullptr;
        for (auto& s : selectionDashStrokes) s = nullptr;
        selectionPreviewDashStroke = nullptr;
        textPreviewDashStroke = nullptr;
        textBoxDashStroke = nullptr;
        textPointDashStroke = nullptr;
        curveCtrlDashStroke = nullptr;
        vectorPenDashStroke = nullptr;
        symmetryDashStroke = nullptr;
        plaidCellHaloDashStroke = nullptr;
        roundSolidStroke = nullptr;

        if (waitableObject) {
            CloseHandle(waitableObject);
            waitableObject = nullptr;
        }
        if (swapChain) {
            swapChain = nullptr;
            uint64_t gen = swapChainGeneration.fetch_add(1, std::memory_order_acq_rel) + 1;
            if (detachPanelAsync && !uiDisposed.load(std::memory_order_acquire)) {
                EnqueueSetSwapChainOnUi(nullptr, gen);
            }
        }
        d2dContext = nullptr;
        d2dDevice = nullptr;
        d2dFactory = nullptr;
        dxgiFactory = nullptr;
        d3dDevice = nullptr;
        swapChainFlags = 0;
        swapChainAlphaMode = D2D1_ALPHA_MODE_PREMULTIPLIED;
        chainWidth = 0;
        chainHeight = 0;
        swapChainTransformDirty = true;
        bitmapWidth = 0;
        bitmapHeight = 0;
        lastPixelRev = 0;
        triedInitialPixelPull = false;
    }

    bool EnsureGpuDeviceRenderThread() {
        if (d3dDevice && d2dContext && dxgiFactory && d2dFactory && solidBrush && checkerBrush) {
            return true;
        }

        if (!dwriteFactory) {
            DWriteCreateFactory(
                DWRITE_FACTORY_TYPE_SHARED,
                __uuidof(IDWriteFactory),
                reinterpret_cast<IUnknown**>(dwriteFactory.put())
            );
            if (dwriteFactory) {
                dwriteFactory->CreateTextFormat(
                    L"Consolas", nullptr, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL, 9.0f, L"en-us", rulerTextFormat.put() // bern-ignore-l10n
                );
                dwriteFactory->CreateTextFormat(
                    L"Consolas", nullptr, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL, 8.5f, L"en-us", cornerTextFormat.put() // bern-ignore-l10n
                );
            }
        }

        UINT flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        bool usedWarp = false;
        HRESULT hr = E_FAIL;
#if BERN_WINUI && BERN_FIRST_FRAME
        d3dDevice = InitialCanvasDevice::Instance().Take();
        if (d3dDevice) hr = d3dDevice->GetDeviceRemovedReason();
#endif
        if (FAILED(hr)) {
            d3dDevice = nullptr;
            hr = D3D11CreateDevice(
                nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, flags,
                nullptr, 0, D3D11_SDK_VERSION, d3dDevice.put(), nullptr, nullptr
            );
        }
        if (FAILED(hr)) {
            d3dDevice = nullptr;
            usedWarp = true;
            hr = D3D11CreateDevice(
                nullptr, D3D_DRIVER_TYPE_WARP, nullptr, flags,
                nullptr, 0, D3D11_SDK_VERSION, d3dDevice.put(), nullptr, nullptr
            );
        }
        if (FAILED(hr) || !d3dDevice) {
            ReleaseGpuResourcesRenderThread(true);
            return false;
        }

        // Enable D3D11 multithread protection as a safety net alongside D2D1_FACTORY_TYPE_MULTI_THREADED.
        if (auto mt = d3dDevice.try_as<IMisarinD3D11Multithread>()) {
            mt->SetMultithreadProtected(TRUE);
        }

        auto dxgiDevice = d3dDevice.try_as<IDXGIDevice>();
        if (!dxgiDevice) {
            ReleaseGpuResourcesRenderThread(true);
            return false;
        }
        winrt::com_ptr<IDXGIAdapter> adapter;
        if (FAILED(dxgiDevice->GetAdapter(adapter.put())) ||
            FAILED(adapter->GetParent(IID_PPV_ARGS(dxgiFactory.put())))) {
            ReleaseGpuResourcesRenderThread(true);
            return false;
        }

        D2D1_FACTORY_OPTIONS opts{};
        if (FAILED(D2D1CreateFactory(
                D2D1_FACTORY_TYPE_MULTI_THREADED,
                __uuidof(ID2D1Factory1),
                &opts,
                d2dFactory.put_void()))) {
            ReleaseGpuResourcesRenderThread(true);
            return false;
        }
        if (FAILED(d2dFactory->CreateDevice(dxgiDevice.get(), d2dDevice.put())) ||
            FAILED(d2dDevice->CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE, d2dContext.put()))) {
            ReleaseGpuResourcesRenderThread(true);
            return false;
        }

        if (FAILED(d2dContext->CreateSolidColorBrush(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f), solidBrush.put()))) {
            ReleaseGpuResourcesRenderThread(true);
            return false;
        }

        // Build 16x16 GPU checkerboard bitmap brush (two 8x8 tiles, premultiplied BGRA8).
        uint8_t checkerPixels[16 * 16 * 4];
        for (int y = 0; y < 16; ++y) {
            for (int x = 0; x < 16; ++x) {
                bool alt = (((x / 8) ^ (y / 8)) & 1) != 0;
                uint8_t b = alt ? 217u : 245u;
                uint8_t g = alt ? 209u : 242u;
                uint8_t r = alt ? 209u : 242u;
                size_t off = (static_cast<size_t>(y) * 16 + static_cast<size_t>(x)) * 4;
                checkerPixels[off + 0] = b;
                checkerPixels[off + 1] = g;
                checkerPixels[off + 2] = r;
                checkerPixels[off + 3] = 255u;
            }
        }
        auto cbProps = D2D1::BitmapProperties1(
            D2D1_BITMAP_OPTIONS_NONE,
            D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)
        );
        winrt::com_ptr<ID2D1Bitmap1> checkerBmp;
        if (FAILED(d2dContext->CreateBitmap(D2D1::SizeU(16, 16), checkerPixels, 16 * 4, cbProps, checkerBmp.put()))) {
            ReleaseGpuResourcesRenderThread(true);
            return false;
        }
        auto brushProps = D2D1::BitmapBrushProperties(
            D2D1_EXTEND_MODE_WRAP,
            D2D1_EXTEND_MODE_WRAP,
            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR
        );
        if (FAILED(d2dContext->CreateBitmapBrush(checkerBmp.get(), brushProps, checkerBrush.put()))) {
            ReleaseGpuResourcesRenderThread(true);
            return false;
        }

        // Pre-create fixed-screen-width stroke styles for cached selection geometries (zero per-frame allocs).
        auto solidFixedProps = D2D1::StrokeStyleProperties1(
            D2D1_CAP_STYLE_FLAT,
            D2D1_CAP_STYLE_FLAT,
            D2D1_CAP_STYLE_FLAT,
            D2D1_LINE_JOIN_MITER,
            10.0f,
            D2D1_DASH_STYLE_SOLID,
            0.0f,
            D2D1_STROKE_TRANSFORM_TYPE_FIXED
        );
        d2dFactory->CreateStrokeStyle(&solidFixedProps, nullptr, 0, selectionSolidStroke.put());

        float marchingDashes[2] = {5.0f, 5.0f};
        for (size_t i = 0; i < kMarchingDashSlots; ++i) {
            float offset = static_cast<float>(i) * (10.0f / static_cast<float>(kMarchingDashSlots));
            auto dashFixedProps = D2D1::StrokeStyleProperties1(
                D2D1_CAP_STYLE_FLAT,
                D2D1_CAP_STYLE_FLAT,
                D2D1_CAP_STYLE_FLAT,
                D2D1_LINE_JOIN_MITER,
                10.0f,
                D2D1_DASH_STYLE_CUSTOM,
                offset,
                D2D1_STROKE_TRANSFORM_TYPE_FIXED
            );
            d2dFactory->CreateStrokeStyle(&dashFixedProps, marchingDashes, 2, selectionDashStrokes[i].put());
        }

        float prevDashes[2] = {5.0f, 4.0f};
        d2dFactory->CreateStrokeStyle(
            D2D1::StrokeStyleProperties(
                D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT,
                D2D1_LINE_JOIN_ROUND, 10.0f, D2D1_DASH_STYLE_CUSTOM, 0.0f
            ),
            prevDashes, 2, selectionPreviewDashStroke.put()
        );
        d2dFactory->CreateStrokeStyle(
            D2D1::StrokeStyleProperties(
                D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT,
                D2D1_LINE_JOIN_MITER, 10.0f, D2D1_DASH_STYLE_CUSTOM, 0.0f
            ),
            prevDashes, 2, textPreviewDashStroke.put()
        );
        float textBoxDashes[2] = {6.0f, 3.0f};
        d2dFactory->CreateStrokeStyle(
            D2D1::StrokeStyleProperties(
                D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT,
                D2D1_LINE_JOIN_MITER, 10.0f, D2D1_DASH_STYLE_CUSTOM, 0.0f
            ),
            textBoxDashes, 2, textBoxDashStroke.put()
        );
        float textPointDashes[2] = {4.0f, 4.0f};
        d2dFactory->CreateStrokeStyle(
            D2D1::StrokeStyleProperties(
                D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT,
                D2D1_LINE_JOIN_MITER, 10.0f, D2D1_DASH_STYLE_CUSTOM, 0.0f
            ),
            textPointDashes, 2, textPointDashStroke.put()
        );
        float ctrlDashes[2] = {4.0f, 3.0f};
        d2dFactory->CreateStrokeStyle(
            D2D1::StrokeStyleProperties(
                D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT,
                D2D1_LINE_JOIN_MITER, 10.0f, D2D1_DASH_STYLE_CUSTOM, 0.0f
            ),
            ctrlDashes, 2, curveCtrlDashStroke.put()
        );
        float vpDashes[2] = {5.0f / 1.3f, 4.0f / 1.3f};
        d2dFactory->CreateStrokeStyle(
            D2D1::StrokeStyleProperties(
                D2D1_CAP_STYLE_ROUND, D2D1_CAP_STYLE_ROUND, D2D1_CAP_STYLE_ROUND,
                D2D1_LINE_JOIN_ROUND, 10.0f, D2D1_DASH_STYLE_CUSTOM, 0.0f
            ),
            vpDashes, 2, vectorPenDashStroke.put()
        );
        float symDashes[2] = {6.0f / 1.4f, 4.0f / 1.4f};
        d2dFactory->CreateStrokeStyle(
            D2D1::StrokeStyleProperties(
                D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT,
                D2D1_LINE_JOIN_MITER, 10.0f, D2D1_DASH_STYLE_CUSTOM, 0.0f
            ),
            symDashes, 2, symmetryDashStroke.put()
        );
        float plaidHaloDashes[2] = {2.0f, 2.0f};
        d2dFactory->CreateStrokeStyle(
            D2D1::StrokeStyleProperties(
                D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_FLAT,
                D2D1_LINE_JOIN_MITER, 10.0f, D2D1_DASH_STYLE_CUSTOM, 0.0f
            ),
            plaidHaloDashes, 2, plaidCellHaloDashStroke.put()
        );
        d2dFactory->CreateStrokeStyle(
            D2D1::StrokeStyleProperties(
                D2D1_CAP_STYLE_ROUND, D2D1_CAP_STYLE_ROUND, D2D1_CAP_STYLE_ROUND,
                D2D1_LINE_JOIN_ROUND, 10.0f, D2D1_DASH_STYLE_SOLID, 0.0f
            ),
            nullptr, 0, roundSolidStroke.put()
        );

        selectionGeometriesDirty = true;
        misarin_bridge_invalidate_present();
        lastPixelRev = 0;
        {
            char const* platform = "Windows";
            char const* backend = usedWarp
                ? "Direct3D 11 (WARP) \xC2\xB7 Direct2D 1.1"
                : "Direct3D 11 (Hardware) \xC2\xB7 Direct2D 1.1";
            misarin_bridge_set_render_backend(
                reinterpret_cast<uint8_t const*>(platform),
                std::strlen(platform),
                reinterpret_cast<uint8_t const*>(backend),
                std::strlen(backend)
            );
        }
        return true;
    }

    bool EnsureBackBufferBitmapRenderThread() {
        if (backBufferBitmap) return true;
        if (!swapChain || !d2dContext) return false;
        winrt::com_ptr<IDXGISurface> backBuffer;
        if (FAILED(swapChain->GetBuffer(0, IID_PPV_ARGS(backBuffer.put())))) {
            return false;
        }
        auto createWithAlpha = [&](D2D1_ALPHA_MODE alphaMode) -> bool {
            auto targetProps = D2D1::BitmapProperties1(
                D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode)
            );
            return SUCCEEDED(d2dContext->CreateBitmapFromDxgiSurface(
                backBuffer.get(), &targetProps, backBufferBitmap.put()));
        };
        if (createWithAlpha(swapChainAlphaMode)) {
            return true;
        }
        if (swapChainAlphaMode != D2D1_ALPHA_MODE_PREMULTIPLIED) {
            backBufferBitmap = nullptr;
            if (createWithAlpha(D2D1_ALPHA_MODE_PREMULTIPLIED)) {
                return true;
            }
        }
        backBufferBitmap = nullptr;
        return false;
    }

    bool EnsureSwapChainRenderThread(double vw, double vh, float scaleX, float scaleY) {
        if (vw < 1.0 || vh < 1.0) return false;
        scaleX = (std::max)(0.5f, scaleX);
        scaleY = (std::max)(0.5f, scaleY);
        UINT pw = static_cast<UINT>((std::max)(1L, std::lround(vw * scaleX)));
        UINT ph = static_cast<UINT>((std::max)(1L, std::lround(vh * scaleY)));

        if (!swapChain) {
            DXGI_SWAP_CHAIN_DESC1 desc{};
            desc.Width = pw;
            desc.Height = ph;
            desc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
            desc.SampleDesc.Count = 1;
            desc.SampleDesc.Quality = 0;
            desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
            desc.BufferCount = 3;
            desc.Scaling = DXGI_SCALING_STRETCH;
            desc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;

            auto tryCreate = [&](DXGI_ALPHA_MODE dxgiAlpha, D2D1_ALPHA_MODE d2dAlpha, UINT scFlags) -> bool {
                desc.AlphaMode = dxgiAlpha;
                desc.Flags = scFlags;
                swapChain = nullptr;
                if (FAILED(dxgiFactory->CreateSwapChainForComposition(
                        d3dDevice.get(), &desc, nullptr, swapChain.put()))) {
                    swapChain = nullptr;
                    return false;
                }
                swapChainAlphaMode = d2dAlpha;
                swapChainFlags = scFlags;
                return true;
            };

            // Lowest-latency 240Hz configuration: BufferCount=3, FLIP_DISCARD, WAITABLE_OBJECT, ALPHA_MODE_IGNORE.
            if (!tryCreate(DXGI_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_IGNORE, DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT) &&
                !tryCreate(DXGI_ALPHA_MODE_PREMULTIPLIED, D2D1_ALPHA_MODE_PREMULTIPLIED, DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT) &&
                !tryCreate(DXGI_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_IGNORE, 0) &&
                !tryCreate(DXGI_ALPHA_MODE_PREMULTIPLIED, D2D1_ALPHA_MODE_PREMULTIPLIED, 0)) {
                return false;
            }

            if (waitableObject) {
                CloseHandle(waitableObject);
                waitableObject = nullptr;
            }
            if (auto chain2 = swapChain.try_as<IDXGISwapChain2>()) {
                if ((swapChainFlags & DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT) != 0) {
                    chain2->SetMaximumFrameLatency(1);
                    waitableObject = chain2->GetFrameLatencyWaitableObject();
                }
            }

            chainWidth = pw;
            chainHeight = ph;
            lastScaleX = scaleX;
            lastScaleY = scaleY;
            swapChainTransformDirty = true;
            backBufferBitmap = nullptr;
            if (!EnsureBackBufferBitmapRenderThread()) {
                ReleaseGpuResourcesRenderThread(true);
                return false;
            }

            // Attach the new SwapChain once on the UI thread via DispatcherQueue (non-blocking, deadlock-free).
            uint64_t gen = swapChainGeneration.fetch_add(1, std::memory_order_acq_rel) + 1;
            EnqueueSetSwapChainOnUi(swapChain, gen);
        } else if (pw != chainWidth || ph != chainHeight) {
            // Release all D2D references to the back buffer BEFORE ResizeBuffers.
            d2dContext->SetTarget(nullptr);
            backBufferBitmap = nullptr;
            // Must preserve `swapChainFlags` (DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT) on ResizeBuffers!
            HRESULT hr = swapChain->ResizeBuffers(0, pw, ph, DXGI_FORMAT_UNKNOWN, swapChainFlags);
            if (FAILED(hr)) {
                ReleaseGpuResourcesRenderThread(true);
                return false;
            }
            chainWidth = pw;
            chainHeight = ph;
            lastScaleX = scaleX;
            lastScaleY = scaleY;
            swapChainTransformDirty = true;
            if (!EnsureBackBufferBitmapRenderThread()) {
                ReleaseGpuResourcesRenderThread(true);
                return false;
            }
        } else {
            if (std::fabs(scaleX - lastScaleX) > 1e-4f || std::fabs(scaleY - lastScaleY) > 1e-4f) {
                lastScaleX = scaleX;
                lastScaleY = scaleY;
                swapChainTransformDirty = true;
            }
            if (!backBufferBitmap && !EnsureBackBufferBitmapRenderThread()) {
                ReleaseGpuResourcesRenderThread(true);
                return false;
            }
        }

        if (swapChainTransformDirty) {
            if (auto chain2 = swapChain.try_as<IDXGISwapChain2>()) {
                DXGI_MATRIX_3X2_F inv{1.0f / scaleX, 0.0f, 0.0f, 1.0f / scaleY, 0.0f, 0.0f};
                chain2->SetMatrixTransform(&inv);
            }
            swapChainTransformDirty = false;
        }
        return true;
    }

    // -------------------------------------------------------------------------
    // Incremental Dirty-Rectangle GPU Texture Upload (0 bytes on pan/zoom/hover)
    // -------------------------------------------------------------------------

    void SyncCanvasPixelsIfDirty() {
        if (!d2dContext) return;
        uint64_t pixRev = misarin_bridge_pixel_revision();
        if (canvasBitmap && pixRev == lastPixelRev) {
            return;
        }
        if (!canvasBitmap) {
            misarin_bridge_invalidate_present();
        }

        uint32_t outW = 0, outH = 0, rx = 0, ry = 0, rw = 0, rh = 0;
        uint64_t outPixRev = pixRev;
        int32_t status = dirtyBuffer.empty()
            ? misarin_bridge_pull_dirty_bgra_premul(
                  nullptr, 0, &outW, &outH, &rx, &ry, &rw, &rh, &outPixRev)
            : misarin_bridge_pull_dirty_bgra_premul(
                  dirtyBuffer.data(), dirtyBuffer.size(), &outW, &outH, &rx, &ry, &rw, &rh, &outPixRev);
        if (status < 0) {
            size_t required = static_cast<size_t>(-status);
            dirtyBuffer.resize(required);
            status = misarin_bridge_pull_dirty_bgra_premul(
                dirtyBuffer.data(), dirtyBuffer.size(), &outW, &outH, &rx, &ry, &rw, &rh, &outPixRev);
        }

        if (status == 0) {
            lastPixelRev = outPixRev;
            triedInitialPixelPull = true;
            return;
        }
        if (status < 0 || outW == 0 || outH == 0 || rw == 0 || rh == 0) {
            triedInitialPixelPull = true;
            return;
        }

        canvasWidth = outW;
        canvasHeight = outH;

        bool sizeChanged = (!canvasBitmap || bitmapWidth != outW || bitmapHeight != outH);
        if (sizeChanged && status == 1) {
            misarin_bridge_invalidate_present();
            status = misarin_bridge_pull_dirty_bgra_premul(
                dirtyBuffer.data(), dirtyBuffer.size(), &outW, &outH, &rx, &ry, &rw, &rh, &outPixRev);
            if (status < 0) {
                dirtyBuffer.resize(static_cast<size_t>(-status));
                status = misarin_bridge_pull_dirty_bgra_premul(
                    dirtyBuffer.data(), dirtyBuffer.size(), &outW, &outH, &rx, &ry, &rw, &rh, &outPixRev);
            }
            if (status <= 0 || outW == 0 || outH == 0) return;
        }

        if (!canvasBitmap || bitmapWidth != outW || bitmapHeight != outH) {
            auto props = D2D1::BitmapProperties1(
                D2D1_BITMAP_OPTIONS_NONE,
                D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)
            );
            winrt::com_ptr<ID2D1Bitmap1> created;
            if (SUCCEEDED(d2dContext->CreateBitmap(
                    D2D1::SizeU(outW, outH),
                    dirtyBuffer.data(),
                    outW * 4,
                    props,
                    created.put()))) {
                canvasBitmap = created;
                bitmapWidth = outW;
                bitmapHeight = outH;
                lastPixelRev = outPixRev;
                triedInitialPixelPull = true;
            }
        } else if (status == 2) {
            D2D1_RECT_U dstRect{0, 0, outW, outH};
            if (SUCCEEDED(canvasBitmap->CopyFromMemory(&dstRect, dirtyBuffer.data(), outW * 4))) {
                lastPixelRev = outPixRev;
            }
        } else if (status == 1) {
            D2D1_RECT_U dstRect{rx, ry, rx + rw, ry + rh};
            if (SUCCEEDED(canvasBitmap->CopyFromMemory(&dstRect, dirtyBuffer.data(), rw * 4))) {
                lastPixelRev = outPixRev;
            }
        }
    }

    // -------------------------------------------------------------------------
    // Zero-JSON Viewport Fast Path + `overlay_rev`-Gated Overlay JSON Sync
    // -------------------------------------------------------------------------

    void PublishViewportAndToolToUi(bool publishOverlayMeta) {
        SrwGuard g(sharedLock);
        shared.uiZoom = zoom;
        shared.uiPanX = panX;
        shared.uiPanY = panY;
        shared.uiRotationDeg = rotationDeg;
        shared.uiCanvasWidth = canvasWidth;
        shared.uiCanvasHeight = canvasHeight;
        shared.uiShowRulers = showRulers;
        shared.uiMirrorPreview = mirrorPreview;
        shared.uiHasViewport = hasViewportData;
        if (publishOverlayMeta) {
            shared.uiActiveTool = activeTool;
            shared.uiCursorKind = cursorKind;
            shared.uiBrushResizing = brushResizing;
            shared.uiTextPreviewActive = textPreview.active;
            shared.uiTextSessionSeq = textPreview.sessionSeq;
            shared.uiTextCaretRev = textPreview.caretRev;
            shared.uiTextHoverCursor = textPreview.hoverCursor;
            shared.uiTextVertical = textPreview.vertical;
            shared.uiTextHasCaret = textPreview.hasCaret;
            shared.uiTextCaretX0 = textPreview.caret.p0.x;
            shared.uiTextCaretY0 = textPreview.caret.p0.y;
            shared.uiTextCaretX1 = textPreview.caret.p1.x;
            shared.uiTextCaretY1 = textPreview.caret.p1.y;
            for (int i = 0; i < 4; ++i) {
                shared.uiTextPreviewBounds[i] = textPreview.bounds[i];
            }
        }
    }

    void SyncViewportFastRenderThread() {
        MisarinBridgeViewport vp{};
        if (misarin_bridge_read_viewport(&vp) != 0) {
            bool vpChanged = (vp.viewport_rev != lastViewportRev);
            zoom = (std::max)(0.05, vp.zoom);
            panX = vp.pan_x;
            panY = vp.pan_y;
            rotationDeg = vp.rotation_deg;
            if (vp.canvas_w >= 1) canvasWidth = vp.canvas_w;
            if (vp.canvas_h >= 1) canvasHeight = vp.canvas_h;
            showRulers = (vp.flags & kFlagShowRulers) != 0;
            overlayPixelGrid = (vp.flags & kFlagShowPixelGrid) != 0;
            mirrorPreview = (vp.flags & kFlagMirrorPreview) != 0;
            monochromePreview = (vp.flags & kFlagBlackWhitePreview) != 0;
            bridgeIsSpraying = (vp.flags & kFlagIsSpraying) != 0;
            perfOverlayEnabled = (vp.flags & kFlagPerfOverlay) != 0;
            hasViewportData = true;
            lastViewportRev = vp.viewport_rev;
            PublishViewportAndToolToUi(false);

            // ONLY fetch and parse `overlay_json` when `overlay_rev` actually changed!
            // Continuous pan / zoom / rotate NEVER advances `overlay_rev` -> 0 JSON parsing!
            if (!hasSyncedOverlay || vp.overlay_rev != lastOverlayRev) {
                SyncOverlayIfDirtyRenderThread(false, vp.overlay_rev);
            } else if (vpChanged && textPreview.active) {
                EnqueueTextImeSyncOnUi(false);
            }
        } else {
            uint64_t ovRev = misarin_bridge_overlay_revision();
            if (!hasSyncedOverlay || ovRev != lastOverlayRev) {
                SyncOverlayIfDirtyRenderThread(false, ovRev);
            }
        }
    }

    static bool TryGetObject(
        winrt::Windows::Data::Json::JsonObject const& obj,
        winrt::hstring const& key,
        winrt::Windows::Data::Json::JsonObject& out
    ) {
        if (!obj.HasKey(key)) return false;
        auto val = obj.Lookup(key);
        if (!val || val.ValueType() != winrt::Windows::Data::Json::JsonValueType::Object) {
            return false;
        }
        out = val.GetObject();
        return out != nullptr;
    }

    static bool TryGetArray(
        winrt::Windows::Data::Json::JsonObject const& obj,
        winrt::hstring const& key,
        winrt::Windows::Data::Json::JsonArray& out
    ) {
        if (!obj.HasKey(key)) return false;
        auto val = obj.Lookup(key);
        if (!val || val.ValueType() != winrt::Windows::Data::Json::JsonValueType::Array) {
            return false;
        }
        out = val.GetArray();
        return out != nullptr;
    }

    static std::wstring GetStringOr(
        winrt::Windows::Data::Json::JsonObject const& obj,
        winrt::hstring const& key,
        std::wstring const& fallback
    ) {
        if (!obj.HasKey(key)) return fallback;
        auto val = obj.Lookup(key);
        if (!val || val.ValueType() != winrt::Windows::Data::Json::JsonValueType::String) {
            return fallback;
        }
        return std::wstring(val.GetString());
    }

    static double GetNumberOr(
        winrt::Windows::Data::Json::JsonObject const& obj,
        winrt::hstring const& key,
        double fallback
    ) {
        if (!obj.HasKey(key)) return fallback;
        auto val = obj.Lookup(key);
        if (!val || val.ValueType() != winrt::Windows::Data::Json::JsonValueType::Number) {
            return fallback;
        }
        return val.GetNumber();
    }

    static bool GetBoolOr(
        winrt::Windows::Data::Json::JsonObject const& obj,
        winrt::hstring const& key,
        bool fallback
    ) {
        if (!obj.HasKey(key)) return fallback;
        auto val = obj.Lookup(key);
        if (!val || val.ValueType() != winrt::Windows::Data::Json::JsonValueType::Boolean) {
            return fallback;
        }
        return val.GetBoolean();
    }

    static uint64_t GetUInt64Or(
        winrt::Windows::Data::Json::JsonObject const& obj,
        winrt::hstring const& key,
        uint64_t fallback
    ) {
        if (!obj.HasKey(key)) return fallback;
        auto val = obj.Lookup(key);
        if (!val || val.ValueType() != winrt::Windows::Data::Json::JsonValueType::Number) {
            return fallback;
        }
        double n = val.GetNumber();
        return n >= 0.0 ? static_cast<uint64_t>(n) : fallback;
    }

    static bool TryReadPt2FromValue(
        winrt::Windows::Data::Json::IJsonValue const& val,
        Pt2& out
    ) {
        if (!val || val.ValueType() != winrt::Windows::Data::Json::JsonValueType::Array) {
            return false;
        }
        auto arr = val.GetArray();
        if (!arr || arr.Size() < 2) return false;
        auto v0 = arr.GetAt(0);
        auto v1 = arr.GetAt(1);
        if (!v0 || !v1 ||
            v0.ValueType() != winrt::Windows::Data::Json::JsonValueType::Number ||
            v1.ValueType() != winrt::Windows::Data::Json::JsonValueType::Number) {
            return false;
        }
        out.x = v0.GetNumber();
        out.y = v1.GetNumber();
        return true;
    }

    static bool TryReadCorners4(
        winrt::Windows::Data::Json::JsonObject const& obj,
        winrt::hstring const& key,
        std::array<Pt2, 4>& out
    ) {
        winrt::Windows::Data::Json::JsonArray arr{nullptr};
        if (!TryGetArray(obj, key, arr) || arr.Size() != 4) return false;
        for (uint32_t i = 0; i < 4; ++i) {
            if (!TryReadPt2FromValue(arr.GetAt(i), out[i])) {
                return false;
            }
        }
        return true;
    }

    static bool TryGetPt2(
        winrt::Windows::Data::Json::JsonObject const& obj,
        winrt::hstring const& key,
        Pt2& out
    ) {
        winrt::Windows::Data::Json::JsonArray arr{nullptr};
        if (!TryGetArray(obj, key, arr) || arr.Size() < 2) return false;
        out.x = arr.GetNumberAt(0);
        out.y = arr.GetNumberAt(1);
        return true;
    }

    static void ReadPt2List(
        winrt::Windows::Data::Json::JsonObject const& obj,
        winrt::hstring const& key,
        std::vector<Pt2>& out
    ) {
        out.clear();
        winrt::Windows::Data::Json::JsonArray arr{nullptr};
        if (!TryGetArray(obj, key, arr)) return;
        out.reserve(arr.Size());
        for (uint32_t i = 0; i < arr.Size(); ++i) {
            auto item = arr.GetAt(i);
            if (!item || item.ValueType() != winrt::Windows::Data::Json::JsonValueType::Array) continue;
            auto pair = item.GetArray();
            if (pair.Size() < 2) continue;
            out.push_back(Pt2{pair.GetNumberAt(0), pair.GetNumberAt(1)});
        }
    }

    void SyncOverlayIfDirtyRenderThread(bool force, uint64_t ovRev) {
        if (!force && hasSyncedOverlay && ovRev == lastOverlayRev) {
            return;
        }
        int32_t needed = jsonBuffer.empty()
            ? misarin_bridge_overlay_json(nullptr, 0)
            : misarin_bridge_overlay_json(jsonBuffer.data(), jsonBuffer.size());
        if (needed < 0) {
            jsonBuffer.resize(static_cast<size_t>(-needed));
            needed = misarin_bridge_overlay_json(jsonBuffer.data(), jsonBuffer.size());
        }
        if (needed <= 0) {
            hasSyncedOverlay = true;
            lastOverlayRev = ovRev;
            return;
        }

        std::string utf8(reinterpret_cast<char const*>(jsonBuffer.data()), static_cast<size_t>(needed));
        winrt::Windows::Data::Json::JsonObject obj{nullptr};
        if (!winrt::Windows::Data::Json::JsonObject::TryParse(winrt::to_hstring(utf8), obj) || !obj) {
            hasSyncedOverlay = true;
            lastOverlayRev = ovRev;
            return;
        }

        if (obj.HasKey(L"canvas_width")) {
            double cw = obj.GetNamedNumber(L"canvas_width", static_cast<double>(canvasWidth));
            if (cw >= 1.0) canvasWidth = static_cast<uint32_t>(cw);
        }
        if (obj.HasKey(L"canvas_height")) {
            double ch = obj.GetNamedNumber(L"canvas_height", static_cast<double>(canvasHeight));
            if (ch >= 1.0) canvasHeight = static_cast<uint32_t>(ch);
        }

        std::wstring prevCursorKind = cursorKind;
        bool prevBrushResizing = brushResizing;
        bool prevTextActive = textPreview.active;
        uint64_t prevTextSessionSeq = textPreview.sessionSeq;
        uint64_t prevTextCaretRev = textPreview.caretRev;
        std::wstring prevTextHoverCursor = textPreview.hoverCursor;
        activeTool = GetStringOr(obj, L"active_tool", activeTool);
        cursorKind = GetStringOr(obj, L"cursor_kind", cursorKind);

        if (!hasViewportData) {
            winrt::Windows::Data::Json::JsonObject v{nullptr};
            if (TryGetObject(obj, L"view", v)) {
                zoom = (std::max)(0.05, v.GetNamedNumber(L"zoom", zoom));
                panX = v.GetNamedNumber(L"pan_x", panX);
                panY = v.GetNamedNumber(L"pan_y", panY);
                rotationDeg = v.GetNamedNumber(L"rotation_deg", rotationDeg);
                overlayPixelGrid = v.GetNamedBoolean(L"pixel_grid_visible", overlayPixelGrid);
                mirrorPreview = v.GetNamedBoolean(L"mirror_preview", mirrorPreview);
                monochromePreview = v.GetNamedBoolean(L"black_white_preview", monochromePreview);
                hasViewportData = true;
            }
        }

        // Perspective lines & handles
        perspectiveLines.clear();
        perspectiveHandles.clear();
        perspectiveVisible = false;
        winrt::Windows::Data::Json::JsonObject persp{nullptr};
        if (TryGetObject(obj, L"perspective", persp)) {
            perspectiveVisible = persp.GetNamedBoolean(L"visible", false);
            if (perspectiveVisible) {
                winrt::Windows::Data::Json::JsonArray lines{nullptr};
                if (TryGetArray(persp, L"lines", lines)) {
                    perspectiveLines.reserve(lines.Size());
                    for (uint32_t i = 0; i < lines.Size(); ++i) {
                        auto l = lines.GetObjectAt(i);
                        perspectiveLines.push_back(PerspLine{
                            l.GetNamedNumber(L"x0", 0.0),
                            l.GetNamedNumber(L"y0", 0.0),
                            l.GetNamedNumber(L"x1", 0.0),
                            l.GetNamedNumber(L"y1", 0.0),
                            l.GetNamedBoolean(L"is_horizon", false)
                        });
                    }
                }
                winrt::Windows::Data::Json::JsonArray handles{nullptr};
                if (TryGetArray(persp, L"handles", handles)) {
                    perspectiveHandles.reserve(handles.Size());
                    for (uint32_t i = 0; i < handles.Size(); ++i) {
                        auto h = handles.GetObjectAt(i);
                        perspectiveHandles.push_back(Pt2{
                            h.GetNamedNumber(L"x", 0.0),
                            h.GetNamedNumber(L"y", 0.0)
                        });
                    }
                }
            }
        }

        // Symmetry guide lines & axis center
        symmetryLines.clear();
        symmetryVisible = false;
        symmetryHasAxis = false;
        symmetryAxisX = 0.0;
        symmetryAxisY = 0.0;
        winrt::Windows::Data::Json::JsonObject sym{nullptr};
        if (TryGetObject(obj, L"symmetry", sym)) {
            symmetryVisible = sym.GetNamedBoolean(L"visible", false);
            if (symmetryVisible) {
                if (sym.HasKey(L"axisX") && sym.HasKey(L"axisY")) {
                    double ax = sym.GetNamedNumber(L"axisX", 0.0);
                    double ay = sym.GetNamedNumber(L"axisY", 0.0);
                    if (std::isfinite(ax) && std::isfinite(ay)) {
                        symmetryAxisX = ax;
                        symmetryAxisY = ay;
                        symmetryHasAxis = true;
                    }
                }
                winrt::Windows::Data::Json::JsonArray lines{nullptr};
                if (TryGetArray(sym, L"lines", lines)) {
                    symmetryLines.reserve(lines.Size());
                    for (uint32_t i = 0; i < lines.Size(); ++i) {
                        auto l = lines.GetObjectAt(i);
                        symmetryLines.push_back(SymmetryLine{
                            l.GetNamedNumber(L"x0", 0.0),
                            l.GetNamedNumber(L"y0", 0.0),
                            l.GetNamedNumber(L"x1", 0.0),
                            l.GetNamedNumber(L"y1", 0.0)
                        });
                    }
                }
            }
        }

        // Selection polygons (committed marching ants) -> rebuild cached canvas-space D2D geometry once.
        selectionPolygons.clear();
        selectionFillAlpha = 0.0f;
        if (obj.HasKey(L"selection_fill_alpha")) {
            auto alphaVal = obj.Lookup(L"selection_fill_alpha");
            if (alphaVal && alphaVal.ValueType() == winrt::Windows::Data::Json::JsonValueType::Number) {
                double rawAlpha = alphaVal.GetNumber();
                if (std::isfinite(rawAlpha)) {
                    selectionFillAlpha = static_cast<float>((std::min)(1.0, (std::max)(0.0, rawAlpha)));
                }
            }
        }
        hasMarchingAnts = false;
        winrt::Windows::Data::Json::JsonArray polys{nullptr};
        if (TryGetArray(obj, L"selection_polygons", polys)) {
            selectionPolygons.reserve(polys.Size());
            for (uint32_t pi = 0; pi < polys.Size(); ++pi) {
                auto poly = polys.GetArrayAt(pi);
                if (poly.Size() < 2) continue;
                std::vector<Pt2> pts;
                pts.reserve(poly.Size());
                for (uint32_t vi = 0; vi < poly.Size(); ++vi) {
                    auto pair = poly.GetArrayAt(vi);
                    if (pair.Size() < 2) continue;
                    pts.push_back(Pt2{pair.GetNumberAt(0), pair.GetNumberAt(1)});
                }
                if (pts.size() >= 2) {
                    hasMarchingAnts = true;
                    selectionPolygons.push_back(std::move(pts));
                }
            }
        }
        selectionGeometriesDirty = true;

        // Live selection preview
        selectionPreview = SelectionPreview{};
        winrt::Windows::Data::Json::JsonObject spObj{nullptr};
        if (TryGetObject(obj, L"selection_preview", spObj)) {
            selectionPreview.active = true;
            selectionPreview.shape = GetStringOr(spObj, L"shape", L"rectangle");
            selectionPreview.additive = spObj.GetNamedBoolean(L"additive", true);
            selectionPreview.subtract = spObj.GetNamedBoolean(L"subtract", false);
            selectionPreview.fill = spObj.GetNamedBoolean(L"fill", true);
            selectionPreview.closed = spObj.GetNamedBoolean(L"closed", false);
            winrt::Windows::Data::Json::JsonArray bArr{nullptr};
            if (TryGetArray(spObj, L"bounds", bArr) && bArr.Size() >= 4) {
                for (uint32_t i = 0; i < 4; ++i) {
                    selectionPreview.bounds[i] = bArr.GetNumberAt(i);
                }
            }
            ReadPt2List(spObj, L"points", selectionPreview.points);
            selectionPreview.hasHover = TryGetPt2(spObj, L"hover", selectionPreview.hover);
            if (selectionPreview.shape == L"lasso") {
                hasMarchingAnts = true;
            }
        }

        // Live shape preview
        shapePreview = ShapePreview{};
        winrt::Windows::Data::Json::JsonObject shpObj{nullptr};
        if (TryGetObject(obj, L"shape_preview", shpObj)) {
            shapePreview.active = true;
            shapePreview.variant = GetStringOr(shpObj, L"variant", L"rectangle");
            shapePreview.filled = shpObj.GetNamedBoolean(L"filled", false);
            shapePreview.strokeWidth = (std::max)(1.0, shpObj.GetNamedNumber(L"stroke_width", 2.0));
            shapePreview.colorArgb = static_cast<uint32_t>(shpObj.GetNamedNumber(L"color_argb", 4278190080.0));
            TryGetPt2(shpObj, L"start", shapePreview.start);
            TryGetPt2(shpObj, L"end", shapePreview.end);
            ReadPt2List(shpObj, L"points", shapePreview.points);
        }

        // Perspective pen live alignment preview
        perspectivePenPreview = PerspectivePenPreview{};
        winrt::Windows::Data::Json::JsonObject ppObj{nullptr};
        if (TryGetObject(obj, L"perspective_pen_preview", ppObj)) {
            perspectivePenPreview.active = true;
            TryGetPt2(ppObj, L"anchor", perspectivePenPreview.anchor);
            TryGetPt2(ppObj, L"target", perspectivePenPreview.target);
            TryGetPt2(ppObj, L"snapped", perspectivePenPreview.snapped);
            perspectivePenPreview.valid = ppObj.GetNamedBoolean(L"valid", false);
        }

        // Bucket Plaid interactive drag preview guide (Plan B)
        bucketPlaidDragPreview = BucketPlaidDragPreview{};
        winrt::Windows::Data::Json::JsonObject bpObj{nullptr};
        if (TryGetObject(obj, L"bucket_plaid_drag_preview", bpObj) &&
            bpObj.HasKey(L"origin_x") && bpObj.HasKey(L"origin_y")) {
            auto oxVal = bpObj.Lookup(L"origin_x");
            auto oyVal = bpObj.Lookup(L"origin_y");
            if (oxVal && oyVal &&
                oxVal.ValueType() == winrt::Windows::Data::Json::JsonValueType::Number &&
                oyVal.ValueType() == winrt::Windows::Data::Json::JsonValueType::Number) {
                double ox = oxVal.GetNumber();
                double oy = oyVal.GetNumber();
                if (std::isfinite(ox) && std::isfinite(oy)) {
                    bucketPlaidDragPreview.active = true;
                    bucketPlaidDragPreview.origin = Pt2{ox, oy};
                    bucketPlaidDragPreview.current = Pt2{
                        GetNumberOr(bpObj, L"current_x", ox),
                        GetNumberOr(bpObj, L"current_y", oy)
                    };
                    bucketPlaidDragPreview.angleDeg = GetNumberOr(bpObj, L"angle_deg", 0.0);
                    bucketPlaidDragPreview.tileSize = (std::max)(1.0, GetNumberOr(bpObj, L"tile_size", 64.0));
                    bucketPlaidDragPreview.dragged = GetBoolOr(bpObj, L"dragged", false);
                    bucketPlaidDragPreview.scaleUnlocked = GetBoolOr(bpObj, L"scale_unlocked", false);
                }
            }
        }

        cropPrimitives.clear();
        winrt::Windows::Data::Json::JsonArray cropRows{nullptr};
        if (TryGetArray(obj, L"crop", cropRows)) {
            for (uint32_t i = 0; i < cropRows.Size(); ++i) {
                auto a = cropRows.GetArrayAt(i);
                if (a.Size() == 6) {
                    cropPrimitives.push_back({a.GetNumberAt(0), a.GetNumberAt(1), a.GetNumberAt(2),
                        a.GetNumberAt(3), a.GetNumberAt(4), a.GetNumberAt(5)});
                }
            }
        }

        // Free transform quad & handles
        freeTransformActive = false;
        freeTransformHandles.clear();
        winrt::Windows::Data::Json::JsonObject ft{nullptr};
        if (TryGetObject(obj, L"free_transform", ft)) {
            if (ft.GetNamedBoolean(L"active", false)) {
                winrt::Windows::Data::Json::JsonArray corners{nullptr};
                if (TryGetArray(ft, L"corners", corners) && corners.Size() == 4) {
                    freeTransformActive = true;
                    for (uint32_t i = 0; i < 4; ++i) {
                        auto c = corners.GetArrayAt(i);
                        freeTransformCorners[i] = Pt2{c.GetNumberAt(0), c.GetNumberAt(1)};
                    }
                }
                winrt::Windows::Data::Json::JsonArray handles{nullptr};
                if (TryGetArray(ft, L"handles", handles)) {
                    freeTransformHandles.reserve(handles.Size());
                    for (uint32_t i = 0; i < handles.Size(); ++i) {
                        auto h = handles.GetObjectAt(i);
                        auto kind = h.GetNamedString(L"kind", L"");
                        freeTransformHandles.push_back(FtHandle{
                            h.GetNamedNumber(L"x", 0.0),
                            h.GetNamedNumber(L"y", 0.0),
                            kind == L"Rotation"
                        });
                    }
                }
            }
        }

        // 3D Layer Canvas Gizmo overlay
        scene3dGizmo = Scene3dGizmoState{};
        winrt::Windows::Data::Json::JsonObject gzObj{nullptr};
        if (TryGetObject(obj, L"scene3d_gizmo", gzObj) && GetBoolOr(gzObj, L"active", false)) {
            winrt::Windows::Data::Json::JsonObject axesObj{nullptr};
            if (TryGetPt2(gzObj, L"center", scene3dGizmo.center) &&
                TryGetObject(gzObj, L"axes", axesObj) &&
                TryGetPt2(axesObj, L"x", scene3dGizmo.axisX) &&
                TryGetPt2(axesObj, L"y", scene3dGizmo.axisY) &&
                TryGetPt2(axesObj, L"z", scene3dGizmo.axisZ)) {
                scene3dGizmo.active = true;
                scene3dGizmo.mode = GetStringOr(gzObj, L"mode", L"rotate");
                scene3dGizmo.activeAxis = GetStringOr(gzObj, L"active_axis", L"");
            }
        }

        // Curve pen committed points
        curvePoints.clear();
        winrt::Windows::Data::Json::JsonArray cpts{nullptr};
        if (TryGetArray(obj, L"curve_points", cpts)) {
            curvePoints.reserve(cpts.Size());
            for (uint32_t i = 0; i < cpts.Size(); ++i) {
                auto pt = cpts.GetObjectAt(i);
                curvePoints.push_back(Pt2{
                    pt.GetNamedNumber(L"x", 0.0),
                    pt.GetNamedNumber(L"y", 0.0)
                });
            }
        }

        // Interactive curve pen preview & handles
        curvePen = CurvePenState{};
        winrt::Windows::Data::Json::JsonObject cpObj{nullptr};
        if (TryGetObject(obj, L"curve_pen", cpObj)) {
            curvePen.active = cpObj.GetNamedBoolean(L"active", false);
            curvePen.placing = cpObj.GetNamedBoolean(L"placing", false);
            curvePen.hasAnchor = TryGetPt2(cpObj, L"anchor", curvePen.anchor);
            curvePen.hasEnd = TryGetPt2(cpObj, L"end", curvePen.end);
            curvePen.hasControl = TryGetPt2(cpObj, L"control", curvePen.control);
            ReadPt2List(cpObj, L"preview_points", curvePen.previewPoints);
        }

        // Photoshop-style vector pen path, handles & hover feedback
        vectorPen = VectorPenState{};
        winrt::Windows::Data::Json::JsonObject vpObj{nullptr};
        if (TryGetObject(obj, L"vector_pen", vpObj)) {
            vectorPen.active = GetBoolOr(vpObj, L"active", false);
            vectorPen.closed = GetBoolOr(vpObj, L"closed", false);
            if (vpObj.HasKey(L"selected")) {
                auto selVal = vpObj.Lookup(L"selected");
                if (selVal && selVal.ValueType() == winrt::Windows::Data::Json::JsonValueType::Number) {
                    vectorPen.selected = static_cast<int32_t>(selVal.GetNumber());
                }
            }
            winrt::Windows::Data::Json::JsonArray ancArr{nullptr};
            if (TryGetArray(vpObj, L"anchors", ancArr)) {
                vectorPen.anchors.reserve(ancArr.Size());
                for (uint32_t i = 0; i < ancArr.Size(); ++i) {
                    auto item = ancArr.GetAt(i);
                    if (!item || item.ValueType() != winrt::Windows::Data::Json::JsonValueType::Object) {
                        continue;
                    }
                    auto aObj = item.GetObject();
                    VectorPenAnchor anc{};
                    if (!TryGetPt2(aObj, L"pos", anc.pos)) {
                        continue;
                    }
                    anc.hasIn = TryGetPt2(aObj, L"in", anc.handleIn);
                    anc.hasOut = TryGetPt2(aObj, L"out", anc.handleOut);
                    anc.selected = GetBoolOr(aObj, L"selected", false);
                    vectorPen.anchors.push_back(anc);
                }
            }
            ReadPt2List(vpObj, L"curve_points", vectorPen.curvePoints);
            ReadPt2List(vpObj, L"rubber_points", vectorPen.rubberPoints);
            vectorPen.hoverKind = GetStringOr(vpObj, L"hover_kind", L"none");
            vectorPen.hasHoverPoint = TryGetPt2(vpObj, L"hover_point", vectorPen.hoverPoint);
        }

        // Text hover highlight bounds / rotated corners
        textHover = TextHover{};
        winrt::Windows::Data::Json::JsonObject thObj{nullptr};
        if (TryGetObject(obj, L"text_hover", thObj)) {
            winrt::Windows::Data::Json::JsonArray bArr{nullptr};
            if (TryGetArray(thObj, L"bounds", bArr) && bArr.Size() >= 4) {
                textHover.active = true;
                for (uint32_t i = 0; i < 4; ++i) {
                    textHover.bounds[i] = bArr.GetNumberAt(i);
                }
            }
            if (TryReadCorners4(thObj, L"corners", textHover.corners)) {
                textHover.hasCorners = true;
                textHover.active = true;
            }
        }

        // Text tool full Photoshop-grade overlay state
        textPreview = TextPreview{};
        winrt::Windows::Data::Json::JsonObject tpObj{nullptr};
        if (TryGetObject(obj, L"text_preview", tpObj)) {
            textPreview.active = GetBoolOr(tpObj, L"active", false);
            textPreview.sessionSeq = GetUInt64Or(tpObj, L"session_seq", 0);
            TryGetPt2(tpObj, L"origin", textPreview.origin);
            winrt::Windows::Data::Json::JsonArray bArr{nullptr};
            if (TryGetArray(tpObj, L"bounds", bArr) && bArr.Size() >= 4) {
                textPreview.hasBounds = true;
                for (uint32_t i = 0; i < 4; ++i) {
                    textPreview.bounds[i] = bArr.GetNumberAt(i);
                }
            }
            textPreview.hasCorners = TryReadCorners4(tpObj, L"corners", textPreview.corners);

            winrt::Windows::Data::Json::JsonArray caretArr{nullptr};
            if (TryGetArray(tpObj, L"caret", caretArr) && caretArr.Size() >= 2) {
                Pt2 c0{}, c1{};
                if (TryReadPt2FromValue(caretArr.GetAt(0), c0) &&
                    TryReadPt2FromValue(caretArr.GetAt(1), c1)) {
                    textPreview.hasCaret = true;
                    textPreview.caret = TextSegment{c0, c1};
                }
            }

            winrt::Windows::Data::Json::JsonArray sqArr{nullptr};
            if (TryGetArray(tpObj, L"selection_quads", sqArr)) {
                textPreview.selectionQuads.reserve(sqArr.Size());
                for (uint32_t i = 0; i < sqArr.Size(); ++i) {
                    auto qVal = sqArr.GetAt(i);
                    if (!qVal || qVal.ValueType() != winrt::Windows::Data::Json::JsonValueType::Array) continue;
                    auto qArr = qVal.GetArray();
                    if (!qArr || qArr.Size() != 4) continue;
                    TextQuad quad{};
                    bool ok = true;
                    for (uint32_t k = 0; k < 4; ++k) {
                        if (!TryReadPt2FromValue(qArr.GetAt(k), quad.pts[k])) {
                            ok = false;
                            break;
                        }
                    }
                    if (ok) {
                        textPreview.selectionQuads.push_back(quad);
                    }
                }
            }

            winrt::Windows::Data::Json::JsonArray ulArr{nullptr};
            if (TryGetArray(tpObj, L"preedit_underlines", ulArr)) {
                textPreview.preeditUnderlines.reserve(ulArr.Size());
                for (uint32_t i = 0; i < ulArr.Size(); ++i) {
                    auto sVal = ulArr.GetAt(i);
                    if (!sVal || sVal.ValueType() != winrt::Windows::Data::Json::JsonValueType::Array) continue;
                    auto sArr = sVal.GetArray();
                    if (!sArr || sArr.Size() < 2) continue;
                    Pt2 u0{}, u1{};
                    if (TryReadPt2FromValue(sArr.GetAt(0), u0) &&
                        TryReadPt2FromValue(sArr.GetAt(1), u1)) {
                        textPreview.preeditUnderlines.push_back(TextSegment{u0, u1});
                    }
                }
            }

            winrt::Windows::Data::Json::JsonArray hArr{nullptr};
            if (TryGetArray(tpObj, L"handles", hArr)) {
                textPreview.handles.reserve(hArr.Size());
                for (uint32_t i = 0; i < hArr.Size(); ++i) {
                    auto hVal = hArr.GetAt(i);
                    if (!hVal || hVal.ValueType() != winrt::Windows::Data::Json::JsonValueType::Object) continue;
                    auto hObj = hVal.GetObject();
                    Pt2 hp{};
                    if (TryGetPt2(hObj, L"pos", hp)) {
                        textPreview.handles.push_back(TextHandle{
                            GetStringOr(hObj, L"kind", L""),
                            hp
                        });
                    }
                }
            }

            textPreview.hoverCursor = GetStringOr(tpObj, L"hover_cursor", L"ibeam");
            textPreview.isBoxMode = GetBoolOr(tpObj, L"is_box_mode", false);
            textPreview.rotationDeg = GetNumberOr(tpObj, L"rotation_deg", 0.0);
            textPreview.hasPreedit = GetBoolOr(tpObj, L"has_preedit", false);
            textPreview.hasSelection = GetBoolOr(tpObj, L"has_selection", false);

            winrt::Windows::Data::Json::JsonArray cbArr{nullptr};
            if (TryGetArray(tpObj, L"creating_box", cbArr) && cbArr.Size() >= 4) {
                textPreview.hasCreatingBox = true;
                for (uint32_t i = 0; i < 4; ++i) {
                    textPreview.creatingBox[i] = cbArr.GetNumberAt(i);
                }
            }
            textPreview.caretRev = GetUInt64Or(tpObj, L"caret_rev", 0);
            textPreview.vertical = GetBoolOr(tpObj, L"vertical", false);
        }

        // Reset caret blink phase to solid-on whenever text editing activates or caret_rev advances.
        if (textPreview.active) {
            if (!lastCaretBlinkActive ||
                textPreview.sessionSeq != lastCaretBlinkSessionSeq ||
                textPreview.caretRev != lastCaretBlinkRev) {
                lastCaretBlinkActive = true;
                lastCaretBlinkSessionSeq = textPreview.sessionSeq;
                lastCaretBlinkRev = textPreview.caretRev;
                caretBlinkAnchorMs = NowMs();
            }
        } else {
            lastCaretBlinkActive = false;
            lastCaretBlinkSessionSeq = 0;
            lastCaretBlinkRev = 0;
        }

        // Brush cursor metadata
        winrt::Windows::Data::Json::JsonObject cur{nullptr};
        if (TryGetObject(obj, L"cursor", cur)) {
            brushResizing = cur.GetNamedBoolean(L"resizing", false);
            overlayCursorVisible = cur.GetNamedBoolean(L"visible", false);
            cursorCanvasX = cur.GetNamedNumber(L"x", cursorCanvasX);
            cursorCanvasY = cur.GetNamedNumber(L"y", cursorCanvasY);
            double parsedDiam = cur.GetNamedNumber(L"diameter", cursorDiameter);
            if (std::isfinite(parsedDiam) && parsedDiam > 0.0) {
                cursorDiameter = parsedDiam;
            }
            if (cursorKind.empty()) {
                cursorKind = GetStringOr(cur, L"kind", L"brush");
            }
        }

        PublishViewportAndToolToUi(true);
        if (cursorKind != prevCursorKind ||
            brushResizing != prevBrushResizing ||
            textPreview.active != prevTextActive ||
            textPreview.hoverCursor != prevTextHoverCursor) {
            EnqueueCursorUpdateOnUi();
        }
        bool textSessionChanged = (textPreview.active != prevTextActive) ||
                                  (textPreview.sessionSeq != prevTextSessionSeq);
        if (textSessionChanged || (textPreview.active && textPreview.caretRev != prevTextCaretRev)) {
            EnqueueTextImeSyncOnUi(textSessionChanged && textPreview.active);
        }

        hasSyncedOverlay = true;
        lastOverlayRev = ovRev;
    }

    void RebuildSelectionGeometriesIfNeeded() {
        if (!selectionGeometriesDirty || !d2dFactory) return;
        cachedSelectionGeometry = nullptr;
        if (!selectionPolygons.empty()) {
            winrt::com_ptr<ID2D1PathGeometry> geo;
            winrt::com_ptr<ID2D1GeometrySink> sink;
            if (SUCCEEDED(d2dFactory->CreatePathGeometry(geo.put())) &&
                SUCCEEDED(geo->Open(sink.put()))) {
                sink->SetFillMode(D2D1_FILL_MODE_ALTERNATE);
                bool hasAny = false;
                for (auto const& poly : selectionPolygons) {
                    if (poly.size() < 2) continue;
                    sink->BeginFigure(
                        D2D1::Point2F(static_cast<float>(poly[0].x), static_cast<float>(poly[0].y)),
                        D2D1_FIGURE_BEGIN_FILLED
                    );
                    for (size_t i = 1; i < poly.size(); ++i) {
                        sink->AddLine(D2D1::Point2F(static_cast<float>(poly[i].x), static_cast<float>(poly[i].y)));
                    }
                    sink->EndFigure(D2D1_FIGURE_END_CLOSED);
                    hasAny = true;
                }
                if (hasAny && SUCCEEDED(sink->Close())) {
                    cachedSelectionGeometry = std::move(geo);
                }
            }
        }
        selectionGeometriesDirty = false;
    }

    // -------------------------------------------------------------------------
    // Single-Pass GPU Glyph-Atlas Rulers (< 0.05ms per frame, 0 SetTarget / DrawTextLayout)
    // -------------------------------------------------------------------------

    static double SelectRulerStep(double z) {
        static constexpr double kSteps[] = {
            1, 2, 5, 10, 20, 25, 50, 100, 200, 400, 500, 800, 1000, 2000, 4000, 8000
        };
        double safeZ = (std::max)(0.05, z);
        for (double s : kSteps) {
            if (s * safeZ >= 72.0) return s;
        }
        return 8000.0;
    }

    struct RulerPaletteColors {
        D2D1_COLOR_F bgCol;
        D2D1_COLOR_F borderCol;
        D2D1_COLOR_F majorCol;
        D2D1_COLOR_F minorCol;
        D2D1_COLOR_F textCol;
    };

    RulerPaletteColors ResolveRulerPaletteColors(CanvasChrome const& chrome) const {
        RulerPaletteColors pal{};
        pal.bgCol = CanvasChrome::ToColor(chrome.rulerBg);
        pal.borderCol = CanvasChrome::ToColor(chrome.rulerBorder);
        pal.majorCol = CanvasChrome::ToColor(chrome.rulerMajor);
        pal.minorCol = CanvasChrome::ToColor(chrome.rulerMinor);
        pal.textCol = CanvasChrome::ToColor(chrome.rulerText);
        return pal;
    }

    static int GlyphIndexForChar(char ch) {
        if (ch >= '0' && ch <= '9') return ch - '0';
        if (ch == '-') return 10;
        if (ch == '.') return 11;
        return -1;
    }

    // Formats a signed 64-bit integer into a stack buffer with ZERO heap allocations.
    static int FormatIntToStack(int64_t val, char (&buf)[24]) {
        char tmp[24];
        int len = 0;
        bool neg = val < 0;
        uint64_t uval = neg
            ? (static_cast<uint64_t>(-(val + 1)) + 1u)
            : static_cast<uint64_t>(val);
        do {
            tmp[len++] = static_cast<char>('0' + (uval % 10u));
            uval /= 10u;
        } while (uval > 0 && len < 22);
        int out = 0;
        if (neg) buf[out++] = '-';
        while (len > 0) buf[out++] = tmp[--len];
        return out;
    }

    static float SnapToPhysicalPixel(float dip, float scale) {
        return std::round(dip * scale) / scale;
    }

    static float CeilToPhysicalPixel(float dip, float scale) {
        return std::ceil(dip * scale) / scale;
    }

    // Pre-bakes a tiny 256x64 DIP GPU glyph atlas ONLY when DPI, theme, or ruler brightness changes.
    // Every atlas cell & source rect is aligned to exact physical pixels so 1:1 GPU blits stay
    // razor-sharp at every Windows DPI scale (100%/125%/150%/175%/200%+) without texel-boundary artifacts.
    // Row 0 (y=0..16):  horizontal '0'..'9', '-', '.'
    // Row 1 (y=16..32): pre-rotated -90° vertical '0'..'9', '-', '.'
    // Row 2 (y=32..50): "px" corner badge + "FPS" perf label
    bool EnsureRulerGlyphAtlas(CanvasChrome const& chrome) {
        if (!d2dContext || !dwriteFactory || !rulerTextFormat || !cornerTextFormat || !solidBrush) {
            return false;
        }
        GlyphAtlasKey key{};
        key.dpiScaleBits = PackDpiScaleBits(lastScaleX, lastScaleY);
        key.isDark = renderIsDark;
        key.chrome = chrome;

        if (rulerGlyphAtlas && glyphAtlasValid && glyphAtlasKey == key) {
            return true;
        }

        UINT pixW = (std::max)(1u, static_cast<UINT>(std::ceil(kAtlasDipW * lastScaleX)));
        UINT pixH = (std::max)(1u, static_cast<UINT>(std::ceil(kAtlasDipH * lastScaleY)));

        bool needRecreate = !rulerGlyphAtlas || !glyphAtlasValid ||
                            glyphAtlasKey.dpiScaleBits != key.dpiScaleBits;
        if (needRecreate) {
            rulerGlyphAtlas = nullptr;
            auto atlasProps = D2D1::BitmapProperties1(
                D2D1_BITMAP_OPTIONS_TARGET,
                D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED),
                96.0f * lastScaleX,
                96.0f * lastScaleY
            );
            if (FAILED(d2dContext->CreateBitmap(
                    D2D1::SizeU(pixW, pixH),
                    nullptr,
                    0,
                    atlasProps,
                    rulerGlyphAtlas.put()))) {
                rulerGlyphAtlas = nullptr;
                glyphAtlasValid = false;
                return false;
            }
        }

        auto pal = ResolveRulerPaletteColors(chrome);
        static constexpr wchar_t kGlyphChars[kAtlasGlyphCount] = {
            L'0', L'1', L'2', L'3', L'4', L'5', L'6', L'7', L'8', L'9', L'-', L'.'
        };

        glyphRow1Bottom = SnapToPhysicalPixel(kAtlasCellH * 2.0f, lastScaleY);
        glyphLineH = (std::min)(kAtlasCellH, CeilToPhysicalPixel(14.0f, lastScaleY));
        glyphLineWVert = (std::min)(kAtlasCellW, CeilToPhysicalPixel(14.0f, lastScaleX));

        d2dContext->SetTarget(rulerGlyphAtlas.get());
        d2dContext->SetDpi(96.0f * lastScaleX, 96.0f * lastScaleY);
        d2dContext->SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        d2dContext->BeginDraw();
        d2dContext->SetTransform(D2D1::Matrix3x2F::Identity());
        d2dContext->Clear(D2D1::ColorF(0.0f, 0.0f, 0.0f, 0.0f));
        solidBrush->SetColor(pal.textCol);

        for (size_t i = 0; i < kAtlasGlyphCount; ++i) {
            wchar_t ch = kGlyphChars[i];
            float cellX = SnapToPhysicalPixel(static_cast<float>(i) * kAtlasCellW, lastScaleX);
            glyphCellX[i] = cellX;

            winrt::com_ptr<IDWriteTextLayout> layout;
            if (FAILED(dwriteFactory->CreateTextLayout(&ch, 1, rulerTextFormat.get(), kAtlasCellW, kAtlasCellH, layout.put()))) {
                glyphAdvance[i] = 5.0f;
                glyphBoxW[i] = CeilToPhysicalPixel(7.0f, lastScaleX);
                glyphBoxHVert[i] = CeilToPhysicalPixel(7.0f, lastScaleY);
                continue;
            }
            DWRITE_TEXT_METRICS metrics{};
            float adv = 5.0f;
            if (SUCCEEDED(layout->GetMetrics(&metrics))) {
                adv = (std::clamp)(metrics.widthIncludingTrailingWhitespace, 3.0f, 12.0f);
            }
            glyphAdvance[i] = adv;
            glyphBoxW[i] = (std::min)(kAtlasCellW, CeilToPhysicalPixel(adv + 1.5f, lastScaleX));
            glyphBoxHVert[i] = (std::min)(kAtlasCellH, CeilToPhysicalPixel(adv + 1.5f, lastScaleY));

            // Row 0: horizontal glyph
            d2dContext->SetTransform(D2D1::Matrix3x2F::Identity());
            d2dContext->DrawTextLayout(D2D1::Point2F(cellX, 0.0f), layout.get(), solidBrush.get());

            // Row 1: pre-rotated -90° vertical glyph (local (0,0) anchored at (cellX, glyphRow1Bottom))
            // Under Rotation(-90) * Translation(cellX, glyphRow1Bottom): (lx, ly) -> (cellX + ly, glyphRow1Bottom - lx).
            d2dContext->SetTransform(
                D2D1::Matrix3x2F::Rotation(-90.0f, D2D1::Point2F(0.0f, 0.0f)) *
                D2D1::Matrix3x2F::Translation(cellX, glyphRow1Bottom)
            );
            d2dContext->DrawTextLayout(D2D1::Point2F(0.0f, 0.0f), layout.get(), solidBrush.get());
        }

        // Row 2: "px" corner label + "FPS" perf badge label
        d2dContext->SetTransform(D2D1::Matrix3x2F::Identity());
        {
            float row2Top = glyphRow1Bottom;
            float cornerW = SnapToPhysicalPixel(static_cast<float>(kRulerSize), lastScaleX);
            float cornerH = SnapToPhysicalPixel(static_cast<float>(kRulerSize), lastScaleY);
            winrt::com_ptr<IDWriteTextLayout> pxLayout;
            wchar_t const pxStr[] = L"px"; // bern-ignore-l10n
            if (SUCCEEDED(dwriteFactory->CreateTextLayout(pxStr, 2, cornerTextFormat.get(), 18.0f, 16.0f, pxLayout.put()))) {
                d2dContext->DrawTextLayout(D2D1::Point2F(2.5f, row2Top + 2.5f), pxLayout.get(), solidBrush.get());
            }
            cornerPxSrc = D2D1::RectF(0.0f, row2Top, cornerW, row2Top + cornerH);

            float fpsCellX = SnapToPhysicalPixel(24.0f, lastScaleX);
            winrt::com_ptr<IDWriteTextLayout> fpsLayout;
            wchar_t const fpsStr[] = L"FPS"; // bern-ignore-l10n
            if (SUCCEEDED(dwriteFactory->CreateTextLayout(fpsStr, 3, cornerTextFormat.get(), 40.0f, 16.0f, fpsLayout.put()))) {
                DWRITE_TEXT_METRICS fm{};
                if (SUCCEEDED(fpsLayout->GetMetrics(&fm))) {
                    perfFpsLabelW = (std::min)(36.0f, CeilToPhysicalPixel(fm.widthIncludingTrailingWhitespace + 2.0f, lastScaleX));
                }
                d2dContext->DrawTextLayout(D2D1::Point2F(fpsCellX, row2Top), fpsLayout.get(), solidBrush.get());
            }
            perfFpsLabelSrc = D2D1::RectF(fpsCellX, row2Top, fpsCellX + perfFpsLabelW, row2Top + glyphLineH);
        }

        HRESULT hr = d2dContext->EndDraw();
        d2dContext->SetTarget(nullptr);
        if (FAILED(hr)) {
            if (hr == D2DERR_RECREATE_TARGET) {
                ReleaseGpuResourcesRenderThread(true);
            } else {
                rulerGlyphAtlas = nullptr;
                glyphAtlasValid = false;
            }
            return false;
        }

        glyphAtlasKey = key;
        glyphAtlasValid = true;
        return true;
    }

    void DrawAtlasDigitsHorizontal(char const* buf, int len, float startX, float startY) {
        if (!rulerGlyphAtlas || !glyphAtlasValid) return;
        float cx = SnapToPhysicalPixel(startX, lastScaleX);
        float cy = SnapToPhysicalPixel(startY, lastScaleY);
        for (int k = 0; k < len; ++k) {
            int g = GlyphIndexForChar(buf[k]);
            if (g < 0) continue;
            float cellX = glyphCellX[g];
            float w = glyphBoxW[g];
            float drawX = SnapToPhysicalPixel(cx, lastScaleX);
            D2D1_RECT_F src = D2D1::RectF(cellX, 0.0f, cellX + w, glyphLineH);
            D2D1_RECT_F dst = D2D1::RectF(drawX, cy, drawX + w, cy + glyphLineH);
            d2dContext->DrawBitmap(
                rulerGlyphAtlas.get(),
                &dst,
                1.0f,
                D2D1_INTERPOLATION_MODE_LINEAR,
                &src,
                nullptr
            );
            cx += glyphAdvance[g];
        }
    }

    void DrawAtlasDigitsVerticalUp(char const* buf, int len, float startX, float startBottomY) {
        if (!rulerGlyphAtlas || !glyphAtlasValid) return;
        float x = SnapToPhysicalPixel(startX, lastScaleX);
        float curY = SnapToPhysicalPixel(startBottomY, lastScaleY);
        for (int k = 0; k < len; ++k) {
            int g = GlyphIndexForChar(buf[k]);
            if (g < 0) continue;
            float cellX = glyphCellX[g];
            float boxH = glyphBoxHVert[g]; // rotated advance along vertical axis
            float drawY = SnapToPhysicalPixel(curY, lastScaleY);
            D2D1_RECT_F src = D2D1::RectF(cellX, glyphRow1Bottom - boxH, cellX + glyphLineWVert, glyphRow1Bottom);
            D2D1_RECT_F dst = D2D1::RectF(x, drawY - boxH, x + glyphLineWVert, drawY);
            d2dContext->DrawBitmap(
                rulerGlyphAtlas.get(),
                &dst,
                1.0f,
                D2D1_INTERPOLATION_MODE_LINEAR,
                &src,
                nullptr
            );
            curY -= glyphAdvance[g];
        }
    }

    void DrawRulersSinglePass(double vw, double vh, CanvasChrome const& chrome) {
        if (!showRulers || vw <= kRulerSize || vh <= kRulerSize) return;
        float r = static_cast<float>(kRulerSize);
        float fw = static_cast<float>(vw);
        float fh = static_cast<float>(vh);
        double paintW = vw - kRulerSize;
        double paintH = vh - kRulerSize;
        double z = (std::max)(0.05, zoom);
        double step = SelectRulerStep(z);
        int subCount = (step >= 4.0) ? ((static_cast<int>(step) % 4 == 0) ? 4 : 5) : 1;
        double subStep = step / static_cast<double>(subCount);
        auto pal = ResolveRulerPaletteColors(chrome);

        d2dContext->SetTransform(D2D1::Matrix3x2F::Identity());

        // 1. Background strips (top, left, corner)
        solidBrush->SetColor(pal.bgCol);
        d2dContext->FillRectangle(D2D1::RectF(0.0f, 0.0f, fw, r), solidBrush.get());
        d2dContext->FillRectangle(D2D1::RectF(0.0f, r, r, fh), solidBrush.get());

        // 2. Top ruler ticks & zero-allocation glyph-atlas labels
        double originX = kRulerSize + paintW * 0.5 + panX - static_cast<double>(canvasWidth) * 0.5 * z;
        d2dContext->PushAxisAlignedClip(D2D1::RectF(r, 0.0f, fw, r), D2D1_ANTIALIAS_MODE_ALIASED);
        {
            double minCX = (kRulerSize - originX) / z;
            double maxCX = (vw - originX) / z;
            double startX = std::floor(minCX / step) * step - step;
            double endX = std::ceil(maxCX / step) * step + step;

            // Minor ticks pass (single brush color)
            if (subCount > 1) {
                solidBrush->SetColor(pal.minorCol);
                for (double cxVal = startX; cxVal <= endX; cxVal += step) {
                    for (int s = 1; s < subCount; ++s) {
                        double tc = cxVal + static_cast<double>(s) * subStep;
                        float sx = static_cast<float>(std::round(originX + tc * z)) + 0.5f;
                        if (sx < r || sx > fw) continue;
                        float tickH = (subCount == 4 && s == 2) ? 5.0f : 3.0f;
                        d2dContext->DrawLine(D2D1::Point2F(sx, r - tickH), D2D1::Point2F(sx, r), solidBrush.get(), 1.0f);
                    }
                }
            }
            // Major ticks + GPU atlas digit blits (zero DrawTextLayout, zero std::to_wstring)
            solidBrush->SetColor(pal.majorCol);
            char numBuf[24];
            for (double cxVal = startX; cxVal <= endX; cxVal += step) {
                float sx = static_cast<float>(std::round(originX + cxVal * z)) + 0.5f;
                if (sx < r || sx > fw) continue;
                d2dContext->DrawLine(D2D1::Point2F(sx, r - 7.0f), D2D1::Point2F(sx, r), solidBrush.get(), 1.0f);
                if (sx + 20.0f < fw) {
                    double displayVal = mirrorPreview ? (static_cast<double>(canvasWidth) - cxVal) : cxVal;
                    int len = FormatIntToStack(static_cast<int64_t>(std::llround(displayVal)), numBuf);
                    DrawAtlasDigitsHorizontal(numBuf, len, sx + 2.5f, 1.0f);
                }
            }
        }
        d2dContext->PopAxisAlignedClip();

        // 3. Left ruler ticks & pre-rotated -90° GPU atlas vertical digits (zero SetTransform!)
        double originY = kRulerSize + paintH * 0.5 + panY - static_cast<double>(canvasHeight) * 0.5 * z;
        d2dContext->PushAxisAlignedClip(D2D1::RectF(0.0f, r, r, fh), D2D1_ANTIALIAS_MODE_ALIASED);
        {
            double minCY = (kRulerSize - originY) / z;
            double maxCY = (vh - originY) / z;
            double startY = std::floor(minCY / step) * step - step;
            double endY = std::ceil(maxCY / step) * step + step;

            if (subCount > 1) {
                solidBrush->SetColor(pal.minorCol);
                for (double cyVal = startY; cyVal <= endY; cyVal += step) {
                    for (int s = 1; s < subCount; ++s) {
                        double tc = cyVal + static_cast<double>(s) * subStep;
                        float sy = static_cast<float>(std::round(originY + tc * z)) + 0.5f;
                        if (sy < r || sy > fh) continue;
                        float tickW = (subCount == 4 && s == 2) ? 5.0f : 3.0f;
                        d2dContext->DrawLine(D2D1::Point2F(r - tickW, sy), D2D1::Point2F(r, sy), solidBrush.get(), 1.0f);
                    }
                }
            }
            solidBrush->SetColor(pal.majorCol);
            char numBuf[24];
            for (double cyVal = startY; cyVal <= endY; cyVal += step) {
                float sy = static_cast<float>(std::round(originY + cyVal * z)) + 0.5f;
                if (sy < r || sy > fh) continue;
                d2dContext->DrawLine(D2D1::Point2F(r - 7.0f, sy), D2D1::Point2F(r, sy), solidBrush.get(), 1.0f);
                if (sy > r + 18.0f) {
                    int len = FormatIntToStack(static_cast<int64_t>(std::llround(cyVal)), numBuf);
                    DrawAtlasDigitsVerticalUp(numBuf, len, 1.5f, sy - 2.5f);
                }
            }
        }
        d2dContext->PopAxisAlignedClip();

        // 4. Crisp divider lines + "px" corner badge
        solidBrush->SetColor(pal.borderCol);
        d2dContext->DrawLine(D2D1::Point2F(0.0f, r - 0.5f), D2D1::Point2F(fw, r - 0.5f), solidBrush.get(), 1.0f);
        d2dContext->DrawLine(D2D1::Point2F(r - 0.5f, 0.0f), D2D1::Point2F(r - 0.5f, fh), solidBrush.get(), 1.0f);

        if (rulerGlyphAtlas && glyphAtlasValid) {
            float cornerW = cornerPxSrc.right - cornerPxSrc.left;
            float cornerH = cornerPxSrc.bottom - cornerPxSrc.top;
            D2D1_RECT_F cornerDst = D2D1::RectF(0.0f, 0.0f, cornerW, cornerH);
            d2dContext->DrawBitmap(
                rulerGlyphAtlas.get(),
                &cornerDst,
                1.0f,
                D2D1_INTERPOLATION_MODE_LINEAR,
                &cornerPxSrc,
                nullptr
            );
        }

        // 5. 1px live hover coordinate hairlines
        if (frameHoverValid) {
            D2D1_COLOR_F curCol = renderIsDark
                ? D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.95f)
                : D2D1::ColorF(17.0f / 255.0f, 17.0f / 255.0f, 21.0f / 255.0f, 0.92f);
            solidBrush->SetColor(curCol);
            if (frameHoverViewX >= kRulerSize && frameHoverViewX <= vw) {
                float hx = static_cast<float>(std::round(frameHoverViewX)) + 0.5f;
                d2dContext->DrawLine(D2D1::Point2F(hx, 0.0f), D2D1::Point2F(hx, r), solidBrush.get(), 1.0f);
            }
            if (frameHoverViewY >= kRulerSize && frameHoverViewY <= vh) {
                float hy = static_cast<float>(std::round(frameHoverViewY)) + 0.5f;
                d2dContext->DrawLine(D2D1::Point2F(0.0f, hy), D2D1::Point2F(r, hy), solidBrush.get(), 1.0f);
            }
        }
    }

    // Optional lightweight GPU glyph-atlas FPS badge in top-right when `perf_overlay_enabled` is set.
    void DrawPerfOverlayBadge(double vw, double vh) {
        if (!perfOverlayEnabled || !rulerGlyphAtlas || !glyphAtlasValid) return;
        float r = static_cast<float>(RenderRulerSize());
        if (vw < r + 90.0 || vh < r + 30.0) return;

        char numBuf[24];
        const auto fps = displayedFpsX10.load(std::memory_order_relaxed);
        if (!fps) return;
        uint32_t fpsInt = fps / 10u;
        uint32_t fpsFrac = fps % 10u;
        int len = FormatIntToStack(static_cast<int64_t>(fpsInt), numBuf);
        if (len + 2 < 24) {
            numBuf[len++] = '.';
            numBuf[len++] = static_cast<char>('0' + fpsFrac);
        }

        float digitsW = 0.0f;
        for (int k = 0; k < len; ++k) {
            int g = GlyphIndexForChar(numBuf[k]);
            if (g >= 0) digitsW += glyphAdvance[g];
        }
        float padX = 7.0f;
        float gap = 3.0f;
        float pillW = padX * 2.0f + digitsW + gap + perfFpsLabelW;
        float pillH = 20.0f;
        float x0 = static_cast<float>(vw) - pillW - 8.0f;
        float y0 = r + 8.0f;
        D2D1_ROUNDED_RECT rr = D2D1::RoundedRect(D2D1::RectF(x0, y0, x0 + pillW, y0 + pillH), 4.0f, 4.0f);

        d2dContext->SetTransform(D2D1::Matrix3x2F::Identity());
        solidBrush->SetColor(
            renderIsDark
                ? D2D1::ColorF(0.08f, 0.08f, 0.10f, 0.78f)
                : D2D1::ColorF(0.95f, 0.95f, 0.97f, 0.86f)
        );
        d2dContext->FillRoundedRectangle(rr, solidBrush.get());
        solidBrush->SetColor(
            renderIsDark
                ? D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.14f)
                : D2D1::ColorF(0.0f, 0.0f, 0.0f, 0.12f)
        );
        d2dContext->DrawRoundedRectangle(rr, solidBrush.get(), 1.0f);

        DrawAtlasDigitsHorizontal(numBuf, len, x0 + padX, y0 + 3.0f);
        float lblX = SnapToPhysicalPixel(x0 + padX + digitsW + gap, lastScaleX);
        float lblY = SnapToPhysicalPixel(y0 + 3.5f, lastScaleY);
        D2D1_RECT_F lblDst = D2D1::RectF(
            lblX,
            lblY,
            lblX + perfFpsLabelW,
            lblY + glyphLineH
        );
        d2dContext->DrawBitmap(
            rulerGlyphAtlas.get(),
            &lblDst,
            1.0f,
            D2D1_INTERPOLATION_MODE_LINEAR,
            &perfFpsLabelSrc,
            nullptr
        );
    }

    // -------------------------------------------------------------------------
    // Direct2D Overlays (Reused Selection PathGeometry + Fixed-Width Marching Ants)
    // -------------------------------------------------------------------------

    void DrawOverlays(double vw, double vh, D2D1::Matrix3x2F const& overlayWorld) {
        // 1. Perspective guide lines & VP handles
        if (perspectiveVisible) {
            for (auto const& l : perspectiveLines) {
                auto p0 = CanvasToView(l.x0, l.y0, vw, vh);
                auto p1 = CanvasToView(l.x1, l.y1, vw, vh);
                solidBrush->SetColor(
                    l.isHorizon
                        ? D2D1::ColorF(1.0f, 174.0f / 255.0f, 56.0f / 255.0f, 0.86f)
                        : D2D1::ColorF(66.0f / 255.0f, 200.0f / 255.0f, 1.0f, 0.48f)
                );
                d2dContext->DrawLine(p0, p1, solidBrush.get(), l.isHorizon ? 1.5f : 1.0f);
            }
            for (auto const& h : perspectiveHandles) {
                auto p = CanvasToView(h.x, h.y, vw, vh);
                auto ell = D2D1::Ellipse(p, 7.0f, 7.0f);
                solidBrush->SetColor(D2D1::ColorF(36.0f / 255.0f, 168.0f / 255.0f, 1.0f, 0.92f));
                d2dContext->FillEllipse(ell, solidBrush.get());
                solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                d2dContext->DrawEllipse(ell, solidBrush.get(), 1.5f);
            }
        }

        // 1b. Symmetry axis guide lines & center reticle
        if (symmetryVisible && !symmetryLines.empty()) {
            solidBrush->SetColor(D2D1::ColorF(56.0f / 255.0f, 189.0f / 255.0f, 248.0f / 255.0f, 0.78f));
            for (auto const& l : symmetryLines) {
                auto p0 = CanvasToView(l.x0, l.y0, vw, vh);
                auto p1 = CanvasToView(l.x1, l.y1, vw, vh);
                d2dContext->DrawLine(p0, p1, solidBrush.get(), 1.4f, symmetryDashStroke.get());
            }
            if (symmetryHasAxis) {
                auto c = CanvasToView(symmetryAxisX, symmetryAxisY, vw, vh);
                auto ring = D2D1::Ellipse(c, 5.0f, 5.0f);
                solidBrush->SetColor(D2D1::ColorF(0.04f, 0.06f, 0.09f, 0.35f));
                d2dContext->DrawEllipse(ring, solidBrush.get(), 2.6f);
                solidBrush->SetColor(D2D1::ColorF(56.0f / 255.0f, 189.0f / 255.0f, 248.0f / 255.0f, 0.92f));
                d2dContext->DrawEllipse(ring, solidBrush.get(), 1.5f);
                d2dContext->DrawLine(
                    D2D1::Point2F(c.x - 3.0f, c.y),
                    D2D1::Point2F(c.x + 3.0f, c.y),
                    solidBrush.get(),
                    1.25f
                );
                d2dContext->DrawLine(
                    D2D1::Point2F(c.x, c.y - 3.0f),
                    D2D1::Point2F(c.x, c.y + 3.0f),
                    solidBrush.get(),
                    1.25f
                );
            }
        }

        // 2. Selection marching ants polygons (reused canvas-space PathGeometry + FIXED stroke styles)
        if (!selectionPolygons.empty()) {
            RebuildSelectionGeometriesIfNeeded();
            if (cachedSelectionGeometry && selectionSolidStroke) {
                double wrapped = std::fmod(marchingPhase, 10.0);
                if (wrapped < 0.0) wrapped += 10.0;
                size_t slot = static_cast<size_t>(wrapped * (static_cast<double>(kMarchingDashSlots) / 10.0)) % kMarchingDashSlots;
                ID2D1StrokeStyle* dashStyle = selectionDashStrokes[slot].get();

                d2dContext->SetTransform(overlayWorld);
                if (selectionFillAlpha > 0.0f) {
                    solidBrush->SetColor(D2D1::ColorF(
                        138.0f / 255.0f,
                        43.0f / 255.0f,
                        226.0f / 255.0f,
                        selectionFillAlpha
                    ));
                    d2dContext->FillGeometry(cachedSelectionGeometry.get(), solidBrush.get());
                }
                solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.96f));
                d2dContext->DrawGeometry(cachedSelectionGeometry.get(), solidBrush.get(), 1.25f, selectionSolidStroke.get());
                solidBrush->SetColor(D2D1::ColorF(16.0f / 255.0f, 16.0f / 255.0f, 20.0f / 255.0f, 0.96f));
                d2dContext->DrawGeometry(cachedSelectionGeometry.get(), solidBrush.get(), 1.25f, dashStyle);
                d2dContext->SetTransform(D2D1::Matrix3x2F::Identity());
            }
        }

        // 2b. Live selection preview
        if (selectionPreview.active) {
            ID2D1StrokeStyle* dashStyle = selectionPreviewDashStroke.get();
            auto const& pts = selectionPreview.points;
            if (selectionPreview.shape == L"lasso") {
                if (selectionPreview.fill && pts.size() >= 3) {
                    winrt::com_ptr<ID2D1PathGeometry> fillGeo;
                    winrt::com_ptr<ID2D1GeometrySink> sink;
                    if (SUCCEEDED(d2dFactory->CreatePathGeometry(fillGeo.put())) &&
                        SUCCEEDED(fillGeo->Open(sink.put()))) {
                        sink->BeginFigure(CanvasToView(pts[0].x, pts[0].y, vw, vh), D2D1_FIGURE_BEGIN_FILLED);
                        for (size_t i = 1; i < pts.size(); ++i) {
                            sink->AddLine(CanvasToView(pts[i].x, pts[i].y, vw, vh));
                        }
                        sink->EndFigure(D2D1_FIGURE_END_CLOSED);
                        if (SUCCEEDED(sink->Close())) {
                            if (selectionPreview.subtract) {
                                solidBrush->SetColor(D2D1::ColorF(235.0f / 255.0f, 68.0f / 255.0f, 90.0f / 255.0f, 72.0f / 255.0f));
                            } else {
                                solidBrush->SetColor(D2D1::ColorF(138.0f / 255.0f, 43.0f / 255.0f, 226.0f / 255.0f, 85.0f / 255.0f));
                            }
                            d2dContext->FillGeometry(fillGeo.get(), solidBrush.get());
                        }
                    }
                }
                if (pts.size() >= 2) {
                    winrt::com_ptr<ID2D1PathGeometry> lineGeo;
                    winrt::com_ptr<ID2D1GeometrySink> sink;
                    if (SUCCEEDED(d2dFactory->CreatePathGeometry(lineGeo.put())) &&
                        SUCCEEDED(lineGeo->Open(sink.put()))) {
                        sink->BeginFigure(CanvasToView(pts[0].x, pts[0].y, vw, vh), D2D1_FIGURE_BEGIN_HOLLOW);
                        for (size_t i = 1; i < pts.size(); ++i) {
                            sink->AddLine(CanvasToView(pts[i].x, pts[i].y, vw, vh));
                        }
                        sink->EndFigure(selectionPreview.closed ? D2D1_FIGURE_END_CLOSED : D2D1_FIGURE_END_OPEN);
                        if (SUCCEEDED(sink->Close())) {
                            double wrapped = std::fmod(marchingPhase, 10.0);
                            if (wrapped < 0.0) wrapped += 10.0;
                            size_t slot = static_cast<size_t>(wrapped * (static_cast<double>(kMarchingDashSlots) / 10.0)) % kMarchingDashSlots;
                            ID2D1StrokeStyle* antDash = selectionDashStrokes[slot] ? selectionDashStrokes[slot].get() : dashStyle;
                            float const strokeW = selectionPreview.subtract ? 1.35f : 1.25f;
                            solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.96f));
                            d2dContext->DrawGeometry(lineGeo.get(), solidBrush.get(), strokeW);
                            if (selectionPreview.subtract) {
                                solidBrush->SetColor(D2D1::ColorF(235.0f / 255.0f, 68.0f / 255.0f, 90.0f / 255.0f, 0.98f));
                            } else {
                                solidBrush->SetColor(D2D1::ColorF(16.0f / 255.0f, 16.0f / 255.0f, 20.0f / 255.0f, 0.96f));
                            }
                            d2dContext->DrawGeometry(lineGeo.get(), solidBrush.get(), strokeW, antDash);
                        }
                    }
                }
            } else if (selectionPreview.shape == L"polygon") {
                size_t committedCount = pts.size();
                if (selectionPreview.hasHover && committedCount >= 2) {
                    auto const& back = pts.back();
                    if (std::fabs(back.x - selectionPreview.hover.x) < 1e-3 &&
                        std::fabs(back.y - selectionPreview.hover.y) < 1e-3) {
                        committedCount = pts.size() - 1;
                    }
                }
                if (selectionPreview.fill && pts.size() >= 3) {
                    winrt::com_ptr<ID2D1PathGeometry> fillGeo;
                    winrt::com_ptr<ID2D1GeometrySink> sink;
                    if (SUCCEEDED(d2dFactory->CreatePathGeometry(fillGeo.put())) &&
                        SUCCEEDED(fillGeo->Open(sink.put()))) {
                        sink->BeginFigure(CanvasToView(pts[0].x, pts[0].y, vw, vh), D2D1_FIGURE_BEGIN_FILLED);
                        for (size_t i = 1; i < pts.size(); ++i) {
                            sink->AddLine(CanvasToView(pts[i].x, pts[i].y, vw, vh));
                        }
                        sink->EndFigure(D2D1_FIGURE_END_CLOSED);
                        if (SUCCEEDED(sink->Close())) {
                            solidBrush->SetColor(D2D1::ColorF(138.0f / 255.0f, 43.0f / 255.0f, 226.0f / 255.0f, 85.0f / 255.0f));
                            d2dContext->FillGeometry(fillGeo.get(), solidBrush.get());
                        }
                    }
                }
                if (committedCount >= 2) {
                    winrt::com_ptr<ID2D1PathGeometry> lineGeo;
                    winrt::com_ptr<ID2D1GeometrySink> sink;
                    if (SUCCEEDED(d2dFactory->CreatePathGeometry(lineGeo.put())) &&
                        SUCCEEDED(lineGeo->Open(sink.put()))) {
                        sink->BeginFigure(CanvasToView(pts[0].x, pts[0].y, vw, vh), D2D1_FIGURE_BEGIN_HOLLOW);
                        for (size_t i = 1; i < committedCount; ++i) {
                            sink->AddLine(CanvasToView(pts[i].x, pts[i].y, vw, vh));
                        }
                        sink->EndFigure(selectionPreview.closed ? D2D1_FIGURE_END_CLOSED : D2D1_FIGURE_END_OPEN);
                        if (SUCCEEDED(sink->Close())) {
                            solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.90f));
                            d2dContext->DrawGeometry(lineGeo.get(), solidBrush.get(), 1.5f);
                            solidBrush->SetColor(D2D1::ColorF(138.0f / 255.0f, 43.0f / 255.0f, 226.0f / 255.0f, 0.98f));
                            d2dContext->DrawGeometry(lineGeo.get(), solidBrush.get(), 1.5f, dashStyle);
                        }
                    }
                }
                if (selectionPreview.hasHover && committedCount >= 1) {
                    auto pFrom = CanvasToView(pts[committedCount - 1].x, pts[committedCount - 1].y, vw, vh);
                    auto pHover = CanvasToView(selectionPreview.hover.x, selectionPreview.hover.y, vw, vh);
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.85f));
                    d2dContext->DrawLine(pFrom, pHover, solidBrush.get(), 1.25f);
                    solidBrush->SetColor(D2D1::ColorF(172.0f / 255.0f, 108.0f / 255.0f, 242.0f / 255.0f, 0.96f));
                    d2dContext->DrawLine(pFrom, pHover, solidBrush.get(), 1.25f, dashStyle);
                }
                for (size_t i = 0; i < committedCount; ++i) {
                    auto p = CanvasToView(pts[i].x, pts[i].y, vw, vh);
                    auto ell = D2D1::Ellipse(p, i == 0 ? 4.0f : 3.0f, i == 0 ? 4.0f : 3.0f);
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                    d2dContext->FillEllipse(ell, solidBrush.get());
                    solidBrush->SetColor(D2D1::ColorF(138.0f / 255.0f, 43.0f / 255.0f, 226.0f / 255.0f, 1.0f));
                    d2dContext->DrawEllipse(ell, solidBrush.get(), 1.5f);
                }
            } else {
                std::vector<Pt2> polyPts = pts;
                if (polyPts.size() < 3) {
                    double x0 = selectionPreview.bounds[0];
                    double y0 = selectionPreview.bounds[1];
                    double x1 = selectionPreview.bounds[2];
                    double y1 = selectionPreview.bounds[3];
                    polyPts = {Pt2{x0, y0}, Pt2{x1, y0}, Pt2{x1, y1}, Pt2{x0, y1}};
                }
                winrt::com_ptr<ID2D1PathGeometry> geo;
                winrt::com_ptr<ID2D1GeometrySink> sink;
                if (SUCCEEDED(d2dFactory->CreatePathGeometry(geo.put())) &&
                    SUCCEEDED(geo->Open(sink.put()))) {
                    sink->BeginFigure(CanvasToView(polyPts[0].x, polyPts[0].y, vw, vh), D2D1_FIGURE_BEGIN_FILLED);
                    for (size_t i = 1; i < polyPts.size(); ++i) {
                        sink->AddLine(CanvasToView(polyPts[i].x, polyPts[i].y, vw, vh));
                    }
                    sink->EndFigure(D2D1_FIGURE_END_CLOSED);
                    if (SUCCEEDED(sink->Close())) {
                        if (selectionPreview.fill) {
                            solidBrush->SetColor(D2D1::ColorF(138.0f / 255.0f, 43.0f / 255.0f, 226.0f / 255.0f, 85.0f / 255.0f));
                            d2dContext->FillGeometry(geo.get(), solidBrush.get());
                        }
                        solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.90f));
                        d2dContext->DrawGeometry(geo.get(), solidBrush.get(), 1.5f);
                        solidBrush->SetColor(D2D1::ColorF(138.0f / 255.0f, 43.0f / 255.0f, 226.0f / 255.0f, 0.98f));
                        d2dContext->DrawGeometry(geo.get(), solidBrush.get(), 1.5f, dashStyle);
                    }
                }
            }
        }

        // 2c. Live shape preview
        if (shapePreview.active) {
            float a = static_cast<float>((shapePreview.colorArgb >> 24) & 0xFFu) / 255.0f;
            float rCol = static_cast<float>((shapePreview.colorArgb >> 16) & 0xFFu) / 255.0f;
            float gCol = static_cast<float>((shapePreview.colorArgb >> 8) & 0xFFu) / 255.0f;
            float bCol = static_cast<float>(shapePreview.colorArgb & 0xFFu) / 255.0f;
            float strokeW = static_cast<float>((std::max)(1.0, shapePreview.strokeWidth * zoom));
            bool isLine = (shapePreview.variant == L"line");
            ID2D1StrokeStyle* roundStyle = roundSolidStroke.get();

            auto const& pts = shapePreview.points;
            if (pts.size() >= 2) {
                winrt::com_ptr<ID2D1PathGeometry> geo;
                winrt::com_ptr<ID2D1GeometrySink> sink;
                if (SUCCEEDED(d2dFactory->CreatePathGeometry(geo.put())) &&
                    SUCCEEDED(geo->Open(sink.put()))) {
                    sink->BeginFigure(
                        CanvasToView(pts[0].x, pts[0].y, vw, vh),
                        (!isLine && shapePreview.filled) ? D2D1_FIGURE_BEGIN_FILLED : D2D1_FIGURE_BEGIN_HOLLOW
                    );
                    for (size_t i = 1; i < pts.size(); ++i) {
                        sink->AddLine(CanvasToView(pts[i].x, pts[i].y, vw, vh));
                    }
                    sink->EndFigure(isLine ? D2D1_FIGURE_END_OPEN : D2D1_FIGURE_END_CLOSED);
                    if (SUCCEEDED(sink->Close())) {
                        if (!isLine && shapePreview.filled) {
                            solidBrush->SetColor(D2D1::ColorF(rCol, gCol, bCol, (std::max)(0.25f, a * 0.78f)));
                            d2dContext->FillGeometry(geo.get(), solidBrush.get());
                            solidBrush->SetColor(D2D1::ColorF(rCol, gCol, bCol, (std::max)(0.6f, a)));
                            d2dContext->DrawGeometry(geo.get(), solidBrush.get(), 1.25f, roundStyle);
                        } else {
                            solidBrush->SetColor(D2D1::ColorF(rCol, gCol, bCol, (std::max)(0.55f, a * 0.90f)));
                            d2dContext->DrawGeometry(geo.get(), solidBrush.get(), strokeW, roundStyle);
                        }
                    }
                }
            } else if (isLine) {
                auto p0 = CanvasToView(shapePreview.start.x, shapePreview.start.y, vw, vh);
                auto p1 = CanvasToView(shapePreview.end.x, shapePreview.end.y, vw, vh);
                solidBrush->SetColor(D2D1::ColorF(rCol, gCol, bCol, (std::max)(0.55f, a * 0.90f)));
                d2dContext->DrawLine(p0, p1, solidBrush.get(), strokeW, roundStyle);
            }
        }

        for (auto const& item : cropPrimitives) {
            auto a = CanvasToView(item[0], item[1], vw, vh);
            auto b = CanvasToView(item[2], item[3], vw, vh);
            const float v = item[5] < 0 ? 0.0f : 1.0f;
            solidBrush->SetColor(D2D1::ColorF(v, v, v, static_cast<float>(std::abs(item[5]))));
            if (item[4] == 0) {
                d2dContext->FillRectangle(D2D1::RectF(a.x, a.y, b.x, b.y), solidBrush.get());
            } else {
                d2dContext->DrawLine(a, b, solidBrush.get(), static_cast<float>(item[4]));
            }
        }

        // 3. Free transform quad + 10 handles
        if (freeTransformActive) {
            D2D1_POINT_2F vc[4];
            for (int i = 0; i < 4; ++i) {
                vc[i] = CanvasToView(freeTransformCorners[i].x, freeTransformCorners[i].y, vw, vh);
            }
            solidBrush->SetColor(D2D1::ColorF(240.0f / 255.0f, 240.0f / 255.0f, 244.0f / 255.0f, 0.96f));
            for (int i = 0; i < 4; ++i) {
                d2dContext->DrawLine(vc[i], vc[(i + 1) % 4], solidBrush.get(), 1.5f);
            }
            D2D1_POINT_2F topMid{
                (vc[0].x + vc[1].x) * 0.5f,
                (vc[0].y + vc[1].y) * 0.5f
            };
            for (auto const& h : freeTransformHandles) {
                auto p = CanvasToView(h.x, h.y, vw, vh);
                if (h.isRotation) {
                    solidBrush->SetColor(D2D1::ColorF(42.0f / 255.0f, 134.0f / 255.0f, 250.0f / 255.0f, 0.95f));
                    d2dContext->DrawLine(topMid, p, solidBrush.get(), 1.25f);
                    auto ell = D2D1::Ellipse(p, 5.0f, 5.0f);
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                    d2dContext->FillEllipse(ell, solidBrush.get());
                    solidBrush->SetColor(D2D1::ColorF(42.0f / 255.0f, 134.0f / 255.0f, 250.0f / 255.0f, 1.0f));
                    d2dContext->DrawEllipse(ell, solidBrush.get(), 1.5f);
                } else {
                    auto rect = D2D1::RectF(p.x - 4.5f, p.y - 4.5f, p.x + 4.5f, p.y + 4.5f);
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                    d2dContext->FillRectangle(rect, solidBrush.get());
                    solidBrush->SetColor(D2D1::ColorF(42.0f / 255.0f, 134.0f / 255.0f, 250.0f / 255.0f, 1.0f));
                    d2dContext->DrawRectangle(rect, solidBrush.get(), 1.5f);
                }
            }
        }

        // 3a. 3D Layer Gizmo (X=#FF4D5A, Y=#38D97A, Z=#4DA3FF)
        if (scene3dGizmo.active) {
            auto cPt = CanvasToView(scene3dGizmo.center.x, scene3dGizmo.center.y, vw, vh);
            auto xPt = CanvasToView(scene3dGizmo.axisX.x, scene3dGizmo.axisX.y, vw, vh);
            auto yPt = CanvasToView(scene3dGizmo.axisY.x, scene3dGizmo.axisY.y, vw, vh);
            auto zPt = CanvasToView(scene3dGizmo.axisZ.x, scene3dGizmo.axisZ.y, vw, vh);

            bool isScale = (scene3dGizmo.mode == L"scale");
            bool isTranslate = (scene3dGizmo.mode == L"translate");
            bool isRotate = !isScale && !isTranslate;
            ID2D1StrokeStyle* gizmoStroke = roundSolidStroke.get();

            if (isRotate) {
                float rx = std::hypot(xPt.x - cPt.x, xPt.y - cPt.y);
                float ry = std::hypot(yPt.x - cPt.x, yPt.y - cPt.y);
                float rz = std::hypot(zPt.x - cPt.x, zPt.y - cPt.y);
                float ringR = (std::max)(24.0f, (std::max)(rx, (std::max)(ry, rz)));
                auto ringEll = D2D1::Ellipse(cPt, ringR, ringR);
                solidBrush->SetColor(D2D1::ColorF(0.04f, 0.04f, 0.06f, 0.45f));
                d2dContext->DrawEllipse(ringEll, solidBrush.get(), 2.8f);
                solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.35f));
                d2dContext->DrawEllipse(ringEll, solidBrush.get(), 1.25f);
            }

            struct GizmoAxisDraw {
                const wchar_t* key;
                D2D1_POINT_2F endPt;
                D2D1_COLOR_F color;
            };
            GizmoAxisDraw axes[3] = {
                { L"x", xPt, D2D1::ColorF(1.0f, 77.0f / 255.0f, 90.0f / 255.0f, 1.0f) },
                { L"y", yPt, D2D1::ColorF(56.0f / 255.0f, 217.0f / 255.0f, 122.0f / 255.0f, 1.0f) },
                { L"z", zPt, D2D1::ColorF(77.0f / 255.0f, 163.0f / 255.0f, 1.0f, 1.0f) },
            };

            for (int i = 0; i < 3; ++i) {
                bool isActive = (scene3dGizmo.activeAxis == axes[i].key);
                D2D1_POINT_2F ep = axes[i].endPt;
                float lineW = isActive ? 3.8f : 2.2f;
                D2D1_COLOR_F col = axes[i].color;
                col.a = isActive ? 1.0f : 0.90f;

                // Crisp dark halo + colored axis shaft
                solidBrush->SetColor(D2D1::ColorF(0.04f, 0.04f, 0.06f, 0.72f));
                d2dContext->DrawLine(cPt, ep, solidBrush.get(), lineW + 2.0f, gizmoStroke);
                solidBrush->SetColor(col);
                d2dContext->DrawLine(cPt, ep, solidBrush.get(), lineW, gizmoStroke);

                float dx = ep.x - cPt.x;
                float dy = ep.y - cPt.y;
                float len = std::hypot(dx, dy);
                float ux = len > 1e-3f ? (dx / len) : 1.0f;
                float uy = len > 1e-3f ? (dy / len) : 0.0f;
                float nx = -uy;
                float ny = ux;

                if (isScale) {
                    float hs = isActive ? 6.0f : 4.5f;
                    auto box = D2D1::RectF(ep.x - hs, ep.y - hs, ep.x + hs, ep.y + hs);
                    solidBrush->SetColor(col);
                    d2dContext->FillRectangle(box, solidBrush.get());
                    solidBrush->SetColor(isActive ? D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f) : D2D1::ColorF(0.05f, 0.05f, 0.08f, 0.95f));
                    d2dContext->DrawRectangle(box, solidBrush.get(), 1.4f);
                } else if (isTranslate) {
                    float ahLen = isActive ? 13.0f : 10.5f;
                    float ahHalfW = isActive ? 5.8f : 4.6f;
                    D2D1_POINT_2F tip{ ep.x + ux * (ahLen * 0.45f), ep.y + uy * (ahLen * 0.45f) };
                    D2D1_POINT_2F baseL{ ep.x - ux * (ahLen * 0.55f) + nx * ahHalfW, ep.y - uy * (ahLen * 0.55f) + ny * ahHalfW };
                    D2D1_POINT_2F baseR{ ep.x - ux * (ahLen * 0.55f) - nx * ahHalfW, ep.y - uy * (ahLen * 0.55f) - ny * ahHalfW };
                    winrt::com_ptr<ID2D1PathGeometry> tri;
                    winrt::com_ptr<ID2D1GeometrySink> sink;
                    if (d2dFactory &&
                        SUCCEEDED(d2dFactory->CreatePathGeometry(tri.put())) &&
                        SUCCEEDED(tri->Open(sink.put()))) {
                        sink->BeginFigure(tip, D2D1_FIGURE_BEGIN_FILLED);
                        sink->AddLine(baseL);
                        sink->AddLine(baseR);
                        sink->EndFigure(D2D1_FIGURE_END_CLOSED);
                        if (SUCCEEDED(sink->Close())) {
                            solidBrush->SetColor(col);
                            d2dContext->FillGeometry(tri.get(), solidBrush.get());
                            solidBrush->SetColor(isActive ? D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f) : D2D1::ColorF(0.05f, 0.05f, 0.08f, 0.90f));
                            d2dContext->DrawGeometry(tri.get(), solidBrush.get(), 1.25f, gizmoStroke);
                        }
                    }
                } else {
                    // Rotate ring handle
                    float hr = isActive ? 6.8f : 5.2f;
                    auto handleEll = D2D1::Ellipse(ep, hr, hr);
                    solidBrush->SetColor(D2D1::ColorF(0.06f, 0.06f, 0.09f, 0.85f));
                    d2dContext->FillEllipse(handleEll, solidBrush.get());
                    solidBrush->SetColor(col);
                    d2dContext->DrawEllipse(handleEll, solidBrush.get(), isActive ? 2.8f : 2.1f);
                    auto innerDot = D2D1::Ellipse(ep, isActive ? 2.4f : 1.8f, isActive ? 2.4f : 1.8f);
                    solidBrush->SetColor(isActive ? D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f) : col);
                    d2dContext->FillEllipse(innerDot, solidBrush.get());
                }
            }

            // White origin ring
            auto originOuter = D2D1::Ellipse(cPt, 5.5f, 5.5f);
            solidBrush->SetColor(D2D1::ColorF(0.05f, 0.05f, 0.08f, 0.82f));
            d2dContext->FillEllipse(originOuter, solidBrush.get());
            solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.98f));
            d2dContext->DrawEllipse(originOuter, solidBrush.get(), 2.0f);
            auto originDot = D2D1::Ellipse(cPt, 1.8f, 1.8f);
            d2dContext->FillEllipse(originDot, solidBrush.get());
        }

        // 3b. Perspective pen 2-click alignment preview
        if (perspectivePenPreview.active) {
            auto pAnchor = CanvasToView(perspectivePenPreview.anchor.x, perspectivePenPreview.anchor.y, vw, vh);
            auto pEnd = CanvasToView(perspectivePenPreview.snapped.x, perspectivePenPreview.snapped.y, vw, vh);
            D2D1_COLOR_F lineCol = perspectivePenPreview.valid
                ? D2D1::ColorF(52.0f / 255.0f, 211.0f / 255.0f, 153.0f / 255.0f, 0.96f)
                : D2D1::ColorF(248.0f / 255.0f, 113.0f / 255.0f, 113.0f / 255.0f, 0.96f);
            solidBrush->SetColor(D2D1::ColorF(0.0f, 0.0f, 0.0f, 0.55f));
            d2dContext->DrawLine(pAnchor, pEnd, solidBrush.get(), 3.2f);
            solidBrush->SetColor(lineCol);
            d2dContext->DrawLine(pAnchor, pEnd, solidBrush.get(), 1.75f);

            auto anchorEll = D2D1::Ellipse(pAnchor, 5.5f, 5.5f);
            solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.96f));
            d2dContext->FillEllipse(anchorEll, solidBrush.get());
            solidBrush->SetColor(lineCol);
            d2dContext->DrawEllipse(anchorEll, solidBrush.get(), 2.0f);

            auto endEll = D2D1::Ellipse(pEnd, 3.5f, 3.5f);
            solidBrush->SetColor(lineCol);
            d2dContext->FillEllipse(endEll, solidBrush.get());
            solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.95f));
            d2dContext->DrawEllipse(endEll, solidBrush.get(), 1.2f);
        }

        // 3c. Bucket Plaid interactive drag preview guide (Plan B)
        if (bucketPlaidDragPreview.active) {
            auto pOrigin = CanvasToView(bucketPlaidDragPreview.origin.x, bucketPlaidDragPreview.origin.y, vw, vh);
            auto pCurr = CanvasToView(bucketPlaidDragPreview.current.x, bucketPlaidDragPreview.current.y, vw, vh);
            D2D1_COLOR_F darkHalo = D2D1::ColorF(0.04f, 0.04f, 0.06f, 0.78f);
            D2D1_COLOR_F accent = D2D1::ColorF(0.24f, 0.68f, 1.0f, 0.96f);
            D2D1_COLOR_F crispWhite = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.96f);
            ID2D1StrokeStyle* roundStyle = roundSolidStroke.get();

            if (bucketPlaidDragPreview.dragged) {
                double rad = bucketPlaidDragPreview.angleDeg * kPi / 180.0;
                double ux = std::cos(rad);
                double uy = std::sin(rad);
                double vx = -uy;
                double vy = ux;
                double tile = (std::max)(4.0, bucketPlaidDragPreview.tileSize);
                auto pU = CanvasToView(
                    bucketPlaidDragPreview.origin.x + ux * tile,
                    bucketPlaidDragPreview.origin.y + uy * tile,
                    vw, vh
                );
                auto pV = CanvasToView(
                    bucketPlaidDragPreview.origin.x + vx * tile,
                    bucketPlaidDragPreview.origin.y + vy * tile,
                    vw, vh
                );
                auto pUV = CanvasToView(
                    bucketPlaidDragPreview.origin.x + (ux + vx) * tile,
                    bucketPlaidDragPreview.origin.y + (uy + vy) * tile,
                    vw, vh
                );

                // Subtle dashed opposite edges to frame one exact repeat cell.
                if (d2dFactory) {
                    winrt::com_ptr<ID2D1PathGeometry> cellGeo;
                    winrt::com_ptr<ID2D1GeometrySink> sink;
                    if (SUCCEEDED(d2dFactory->CreatePathGeometry(cellGeo.put())) &&
                        SUCCEEDED(cellGeo->Open(sink.put()))) {
                        sink->BeginFigure(pU, D2D1_FIGURE_BEGIN_HOLLOW);
                        sink->AddLine(pUV);
                        sink->AddLine(pV);
                        sink->EndFigure(D2D1_FIGURE_END_OPEN);
                        if (SUCCEEDED(sink->Close())) {
                            solidBrush->SetColor(D2D1::ColorF(0.04f, 0.04f, 0.06f, 0.42f));
                            d2dContext->DrawGeometry(cellGeo.get(), solidBrush.get(), 2.0f, plaidCellHaloDashStroke.get());
                            solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.62f));
                            d2dContext->DrawGeometry(cellGeo.get(), solidBrush.get(), 1.0f, textPointDashStroke.get());
                        }
                    }
                }

                // Primary warp/weft unit period bars from origin.
                D2D1_POINT_2F axisEnds[2] = { pU, pV };
                for (int i = 0; i < 2; ++i) {
                    solidBrush->SetColor(D2D1::ColorF(0.04f, 0.04f, 0.06f, 0.62f));
                    d2dContext->DrawLine(pOrigin, axisEnds[i], solidBrush.get(), 2.6f, roundStyle);
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.88f));
                    d2dContext->DrawLine(pOrigin, axisEnds[i], solidBrush.get(), 1.3f, roundStyle);
                }

                // Direction guide line from origin to current cursor.
                solidBrush->SetColor(D2D1::ColorF(0.04f, 0.04f, 0.06f, 0.68f));
                d2dContext->DrawLine(pOrigin, pCurr, solidBrush.get(), 3.0f, roundStyle);
                solidBrush->SetColor(accent);
                d2dContext->DrawLine(pOrigin, pCurr, solidBrush.get(), 1.6f, roundStyle);

                // Endpoint indicator: solid accent dot when tile scaling is unlocked, hollow white ring when locked.
                if (bucketPlaidDragPreview.scaleUnlocked) {
                    auto haloEll = D2D1::Ellipse(pCurr, 6.2f, 6.2f);
                    solidBrush->SetColor(darkHalo);
                    d2dContext->DrawEllipse(haloEll, solidBrush.get(), 2.0f);
                    auto dotEll = D2D1::Ellipse(pCurr, 5.0f, 5.0f);
                    solidBrush->SetColor(accent);
                    d2dContext->FillEllipse(dotEll, solidBrush.get());
                    solidBrush->SetColor(crispWhite);
                    d2dContext->DrawEllipse(dotEll, solidBrush.get(), 1.4f);
                } else {
                    auto ringEll = D2D1::Ellipse(pCurr, 5.2f, 5.2f);
                    solidBrush->SetColor(darkHalo);
                    d2dContext->DrawEllipse(ringEll, solidBrush.get(), 2.6f);
                    solidBrush->SetColor(crispWhite);
                    d2dContext->DrawEllipse(ringEll, solidBrush.get(), 1.5f);
                }
            }

            // Origin dual-contrast anchor ring (visible on both dark and light artwork).
            auto originRing = D2D1::Ellipse(pOrigin, 6.0f, 6.0f);
            solidBrush->SetColor(darkHalo);
            d2dContext->DrawEllipse(originRing, solidBrush.get(), 2.8f);
            solidBrush->SetColor(crispWhite);
            d2dContext->DrawEllipse(originRing, solidBrush.get(), 1.5f);
            auto originDot = D2D1::Ellipse(pOrigin, 2.0f, 2.0f);
            solidBrush->SetColor(accent);
            d2dContext->FillEllipse(originDot, solidBrush.get());
        }

        // 4. Curve pen committed points + smooth interactive preview
        if (!curvePoints.empty()) {
            if (curvePoints.size() >= 2) {
                solidBrush->SetColor(D2D1::ColorF(250.0f / 255.0f, 122.0f / 255.0f, 46.0f / 255.0f, 0.92f));
                for (size_t i = 0; i + 1 < curvePoints.size(); ++i) {
                    auto p0 = CanvasToView(curvePoints[i].x, curvePoints[i].y, vw, vh);
                    auto p1 = CanvasToView(curvePoints[i + 1].x, curvePoints[i + 1].y, vw, vh);
                    d2dContext->DrawLine(p0, p1, solidBrush.get(), 1.5f);
                }
            }
            for (auto const& pt : curvePoints) {
                auto p = CanvasToView(pt.x, pt.y, vw, vh);
                auto ell = D2D1::Ellipse(p, 4.0f, 4.0f);
                solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                d2dContext->FillEllipse(ell, solidBrush.get());
                solidBrush->SetColor(D2D1::ColorF(250.0f / 255.0f, 122.0f / 255.0f, 46.0f / 255.0f, 1.0f));
                d2dContext->DrawEllipse(ell, solidBrush.get(), 1.5f);
            }
        }
        if (curvePen.active) {
            if (curvePen.previewPoints.size() >= 2) {
                winrt::com_ptr<ID2D1PathGeometry> geo;
                winrt::com_ptr<ID2D1GeometrySink> sink;
                if (SUCCEEDED(d2dFactory->CreatePathGeometry(geo.put())) &&
                    SUCCEEDED(geo->Open(sink.put()))) {
                    sink->BeginFigure(
                        CanvasToView(curvePen.previewPoints[0].x, curvePen.previewPoints[0].y, vw, vh),
                        D2D1_FIGURE_BEGIN_HOLLOW
                    );
                    for (size_t i = 1; i < curvePen.previewPoints.size(); ++i) {
                        sink->AddLine(CanvasToView(curvePen.previewPoints[i].x, curvePen.previewPoints[i].y, vw, vh));
                    }
                    sink->EndFigure(D2D1_FIGURE_END_OPEN);
                    if (SUCCEEDED(sink->Close())) {
                        solidBrush->SetColor(D2D1::ColorF(0.0f, 0.0f, 0.0f, 0.60f));
                        d2dContext->DrawGeometry(geo.get(), solidBrush.get(), 3.2f);
                        solidBrush->SetColor(D2D1::ColorF(250.0f / 255.0f, 122.0f / 255.0f, 46.0f / 255.0f, 0.98f));
                        d2dContext->DrawGeometry(geo.get(), solidBrush.get(), 1.75f);
                    }
                }
            }
            if (curvePen.hasControl) {
                auto pCtrl = CanvasToView(curvePen.control.x, curvePen.control.y, vw, vh);
                solidBrush->SetColor(D2D1::ColorF(56.0f / 255.0f, 189.0f / 255.0f, 248.0f / 255.0f, 0.88f));
                if (curvePen.hasAnchor) {
                    auto pAnc = CanvasToView(curvePen.anchor.x, curvePen.anchor.y, vw, vh);
                    d2dContext->DrawLine(pAnc, pCtrl, solidBrush.get(), 1.1f, curveCtrlDashStroke.get());
                }
                if (curvePen.hasEnd) {
                    auto pEnd = CanvasToView(curvePen.end.x, curvePen.end.y, vw, vh);
                    d2dContext->DrawLine(pEnd, pCtrl, solidBrush.get(), 1.1f, curveCtrlDashStroke.get());
                }
                auto ctrlRect = D2D1::RectF(pCtrl.x - 3.5f, pCtrl.y - 3.5f, pCtrl.x + 3.5f, pCtrl.y + 3.5f);
                solidBrush->SetColor(D2D1::ColorF(56.0f / 255.0f, 189.0f / 255.0f, 248.0f / 255.0f, 1.0f));
                d2dContext->FillRectangle(ctrlRect, solidBrush.get());
                solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                d2dContext->DrawRectangle(ctrlRect, solidBrush.get(), 1.2f);
            }
            auto drawCurveNode = [&](Pt2 const& pt, float rNode) {
                auto p = CanvasToView(pt.x, pt.y, vw, vh);
                auto ell = D2D1::Ellipse(p, rNode, rNode);
                solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                d2dContext->FillEllipse(ell, solidBrush.get());
                solidBrush->SetColor(D2D1::ColorF(250.0f / 255.0f, 122.0f / 255.0f, 46.0f / 255.0f, 1.0f));
                d2dContext->DrawEllipse(ell, solidBrush.get(), 1.6f);
            };
            if (curvePen.hasAnchor) drawCurveNode(curvePen.anchor, 4.5f);
            if (curvePen.hasEnd) drawCurveNode(curvePen.end, 4.5f);
        }

        // 3i. Photoshop-style vector pen path, Bezier handles, anchors & hover feedback
        if (vectorPen.active) {
            constexpr float kPsBlueR = 30.0f / 255.0f;
            constexpr float kPsBlueG = 136.0f / 255.0f;
            constexpr float kPsBlueB = 229.0f / 255.0f;

            // 1. Main path curve (contrast halo + PS blue solid stroke)
            if (vectorPen.curvePoints.size() >= 2) {
                winrt::com_ptr<ID2D1PathGeometry> geo;
                winrt::com_ptr<ID2D1GeometrySink> sink;
                if (SUCCEEDED(d2dFactory->CreatePathGeometry(geo.put())) &&
                    SUCCEEDED(geo->Open(sink.put()))) {
                    sink->BeginFigure(
                        CanvasToView(vectorPen.curvePoints[0].x, vectorPen.curvePoints[0].y, vw, vh),
                        D2D1_FIGURE_BEGIN_HOLLOW
                    );
                    for (size_t i = 1; i < vectorPen.curvePoints.size(); ++i) {
                        sink->AddLine(CanvasToView(vectorPen.curvePoints[i].x, vectorPen.curvePoints[i].y, vw, vh));
                    }
                    sink->EndFigure(D2D1_FIGURE_END_OPEN);
                    if (SUCCEEDED(sink->Close())) {
                        solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.55f));
                        d2dContext->DrawGeometry(geo.get(), solidBrush.get(), 2.6f, roundSolidStroke.get());
                        solidBrush->SetColor(D2D1::ColorF(kPsBlueR, kPsBlueG, kPsBlueB, 1.0f));
                        d2dContext->DrawGeometry(geo.get(), solidBrush.get(), 1.5f, roundSolidStroke.get());
                    }
                }
            }

            // 2. Rubber-band live preview curve (dashed PS blue)
            if (vectorPen.rubberPoints.size() >= 2) {
                winrt::com_ptr<ID2D1PathGeometry> geo;
                winrt::com_ptr<ID2D1GeometrySink> sink;
                if (SUCCEEDED(d2dFactory->CreatePathGeometry(geo.put())) &&
                    SUCCEEDED(geo->Open(sink.put()))) {
                    sink->BeginFigure(
                        CanvasToView(vectorPen.rubberPoints[0].x, vectorPen.rubberPoints[0].y, vw, vh),
                        D2D1_FIGURE_BEGIN_HOLLOW
                    );
                    for (size_t i = 1; i < vectorPen.rubberPoints.size(); ++i) {
                        sink->AddLine(CanvasToView(vectorPen.rubberPoints[i].x, vectorPen.rubberPoints[i].y, vw, vh));
                    }
                    sink->EndFigure(D2D1_FIGURE_END_OPEN);
                    if (SUCCEEDED(sink->Close())) {
                        solidBrush->SetColor(D2D1::ColorF(kPsBlueR, kPsBlueG, kPsBlueB, 0.78f));
                        d2dContext->DrawGeometry(geo.get(), solidBrush.get(), 1.3f, vectorPenDashStroke.get());
                    }
                }
            }

            // 3. Control handles (lines + circular white/blue knobs)
            auto drawVpHandle = [&](D2D1_POINT_2F pAnc, D2D1_POINT_2F pHandle) {
                solidBrush->SetColor(D2D1::ColorF(kPsBlueR, kPsBlueG, kPsBlueB, 0.85f));
                d2dContext->DrawLine(pAnc, pHandle, solidBrush.get(), 1.0f);
                auto ell = D2D1::Ellipse(pHandle, 3.2f, 3.2f);
                solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                d2dContext->FillEllipse(ell, solidBrush.get());
                solidBrush->SetColor(D2D1::ColorF(kPsBlueR, kPsBlueG, kPsBlueB, 1.0f));
                d2dContext->DrawEllipse(ell, solidBrush.get(), 1.3f);
            };
            for (auto const& anc : vectorPen.anchors) {
                auto pAnc = CanvasToView(anc.pos.x, anc.pos.y, vw, vh);
                if (anc.hasIn) {
                    drawVpHandle(pAnc, CanvasToView(anc.handleIn.x, anc.handleIn.y, vw, vh));
                }
                if (anc.hasOut) {
                    drawVpHandle(pAnc, CanvasToView(anc.handleOut.x, anc.handleOut.y, vw, vh));
                }
            }

            // 4. Anchor squares (drawn above control handles)
            for (auto const& anc : vectorPen.anchors) {
                auto pAnc = CanvasToView(anc.pos.x, anc.pos.y, vw, vh);
                auto box = D2D1::RectF(pAnc.x - 3.0f, pAnc.y - 3.0f, pAnc.x + 3.0f, pAnc.y + 3.0f);
                if (anc.selected) {
                    solidBrush->SetColor(D2D1::ColorF(kPsBlueR, kPsBlueG, kPsBlueB, 1.0f));
                    d2dContext->FillRectangle(box, solidBrush.get());
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                    d2dContext->DrawRectangle(box, solidBrush.get(), 1.2f);
                } else {
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                    d2dContext->FillRectangle(box, solidBrush.get());
                    solidBrush->SetColor(D2D1::ColorF(kPsBlueR, kPsBlueG, kPsBlueB, 1.0f));
                    d2dContext->DrawRectangle(box, solidBrush.get(), 1.4f);
                }
            }

            // 5. Hover interaction feedback
            if (vectorPen.hasHoverPoint && !vectorPen.hoverKind.empty() && vectorPen.hoverKind != L"none") {
                auto hp = CanvasToView(vectorPen.hoverPoint.x, vectorPen.hoverPoint.y, vw, vh);
                if (vectorPen.hoverKind == L"close") {
                    auto ell = D2D1::Ellipse(hp, 7.5f, 7.5f);
                    solidBrush->SetColor(D2D1::ColorF(kPsBlueR, kPsBlueG, kPsBlueB, 1.0f));
                    d2dContext->DrawEllipse(ell, solidBrush.get(), 1.8f);
                } else if (vectorPen.hoverKind == L"add") {
                    auto ell = D2D1::Ellipse(hp, 4.5f, 4.5f);
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                    d2dContext->FillEllipse(ell, solidBrush.get());
                    solidBrush->SetColor(D2D1::ColorF(kPsBlueR, kPsBlueG, kPsBlueB, 1.0f));
                    d2dContext->DrawEllipse(ell, solidBrush.get(), 1.3f);
                    constexpr float kArm = 2.2f;
                    d2dContext->DrawLine(
                        D2D1::Point2F(hp.x - kArm, hp.y),
                        D2D1::Point2F(hp.x + kArm, hp.y),
                        solidBrush.get(), 1.2f, roundSolidStroke.get()
                    );
                    d2dContext->DrawLine(
                        D2D1::Point2F(hp.x, hp.y - kArm),
                        D2D1::Point2F(hp.x, hp.y + kArm),
                        solidBrush.get(), 1.2f, roundSolidStroke.get()
                    );
                } else if (vectorPen.hoverKind == L"delete") {
                    auto ell = D2D1::Ellipse(hp, 7.0f, 7.0f);
                    solidBrush->SetColor(D2D1::ColorF(229.0f / 255.0f, 57.0f / 255.0f, 53.0f / 255.0f, 1.0f));
                    d2dContext->DrawEllipse(ell, solidBrush.get(), 1.8f);
                } else if (vectorPen.hoverKind == L"convert") {
                    auto ell = D2D1::Ellipse(hp, 7.0f, 7.0f);
                    solidBrush->SetColor(D2D1::ColorF(251.0f / 255.0f, 140.0f / 255.0f, 0.0f / 255.0f, 1.0f));
                    d2dContext->DrawEllipse(ell, solidBrush.get(), 1.8f);
                } else if (vectorPen.hoverKind == L"select") {
                    auto ell = D2D1::Ellipse(hp, 6.5f, 6.5f);
                    solidBrush->SetColor(D2D1::ColorF(kPsBlueR, kPsBlueG, kPsBlueB, 0.28f));
                    d2dContext->FillEllipse(ell, solidBrush.get());
                    solidBrush->SetColor(D2D1::ColorF(kPsBlueR, kPsBlueG, kPsBlueB, 0.85f));
                    d2dContext->DrawEllipse(ell, solidBrush.get(), 1.2f);
                }
            }
        }

        // 4a. Text hover highlight border (prefer rotated 4 corners, fallback to bounds)
        if (textHover.active) {
            D2D1_POINT_2F hc[4];
            if (textHover.hasCorners) {
                for (int i = 0; i < 4; ++i) {
                    hc[i] = CanvasToView(textHover.corners[i].x, textHover.corners[i].y, vw, vh);
                }
            } else {
                hc[0] = CanvasToView(textHover.bounds[0], textHover.bounds[1], vw, vh);
                hc[1] = CanvasToView(textHover.bounds[2], textHover.bounds[1], vw, vh);
                hc[2] = CanvasToView(textHover.bounds[2], textHover.bounds[3], vw, vh);
                hc[3] = CanvasToView(textHover.bounds[0], textHover.bounds[3], vw, vh);
            }
            winrt::com_ptr<ID2D1PathGeometry> hGeo;
            winrt::com_ptr<ID2D1GeometrySink> hSink;
            if (SUCCEEDED(d2dFactory->CreatePathGeometry(hGeo.put())) &&
                SUCCEEDED(hGeo->Open(hSink.put()))) {
                hSink->BeginFigure(hc[0], D2D1_FIGURE_BEGIN_HOLLOW);
                hSink->AddLine(hc[1]);
                hSink->AddLine(hc[2]);
                hSink->AddLine(hc[3]);
                hSink->EndFigure(D2D1_FIGURE_END_CLOSED);
                if (SUCCEEDED(hSink->Close())) {
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.72f));
                    d2dContext->DrawGeometry(hGeo.get(), solidBrush.get(), 2.2f);
                    solidBrush->SetColor(D2D1::ColorF(56.0f / 255.0f, 189.0f / 255.0f, 248.0f / 255.0f, 0.96f));
                    d2dContext->DrawGeometry(hGeo.get(), solidBrush.get(), 1.0f);
                }
            }
        }

        // 4b. Active text session overlay (Photoshop-grade box, selection quads, IME underlines, 8+1 handles, blinking caret)
        if (textPreview.active) {
            // 1. Live rubber-band creation box when dragging to create an area text box
            if (textPreview.hasCreatingBox) {
                D2D1_POINT_2F cPts[4] = {
                    CanvasToView(textPreview.creatingBox[0], textPreview.creatingBox[1], vw, vh),
                    CanvasToView(textPreview.creatingBox[2], textPreview.creatingBox[1], vw, vh),
                    CanvasToView(textPreview.creatingBox[2], textPreview.creatingBox[3], vw, vh),
                    CanvasToView(textPreview.creatingBox[0], textPreview.creatingBox[3], vw, vh)
                };
                winrt::com_ptr<ID2D1PathGeometry> cGeo;
                winrt::com_ptr<ID2D1GeometrySink> cSink;
                if (SUCCEEDED(d2dFactory->CreatePathGeometry(cGeo.put())) &&
                    SUCCEEDED(cGeo->Open(cSink.put()))) {
                    cSink->BeginFigure(cPts[0], D2D1_FIGURE_BEGIN_FILLED);
                    cSink->AddLine(cPts[1]);
                    cSink->AddLine(cPts[2]);
                    cSink->AddLine(cPts[3]);
                    cSink->EndFigure(D2D1_FIGURE_END_CLOSED);
                    if (SUCCEEDED(cSink->Close())) {
                        solidBrush->SetColor(D2D1::ColorF(59.0f / 255.0f, 130.0f / 255.0f, 246.0f / 255.0f, 0.10f));
                        d2dContext->FillGeometry(cGeo.get(), solidBrush.get());
                        solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.88f));
                        d2dContext->DrawGeometry(cGeo.get(), solidBrush.get(), 2.0f);
                        solidBrush->SetColor(D2D1::ColorF(37.0f / 255.0f, 99.0f / 255.0f, 235.0f / 255.0f, 0.98f));
                        d2dContext->DrawGeometry(cGeo.get(), solidBrush.get(), 1.25f, textPreviewDashStroke.get());
                    }
                }
            }

            // Resolve 4 view-space corners (prefer rotated `corners`, fallback to `bounds`)
            bool haveViewCorners = textPreview.hasCorners || textPreview.hasBounds;
            D2D1_POINT_2F viewCorners[4]{};
            if (textPreview.hasCorners) {
                for (int i = 0; i < 4; ++i) {
                    viewCorners[i] = CanvasToView(textPreview.corners[i].x, textPreview.corners[i].y, vw, vh);
                }
            } else if (textPreview.hasBounds) {
                viewCorners[0] = CanvasToView(textPreview.bounds[0], textPreview.bounds[1], vw, vh);
                viewCorners[1] = CanvasToView(textPreview.bounds[2], textPreview.bounds[1], vw, vh);
                viewCorners[2] = CanvasToView(textPreview.bounds[2], textPreview.bounds[3], vw, vh);
                viewCorners[3] = CanvasToView(textPreview.bounds[0], textPreview.bounds[3], vw, vh);
            }

            if (haveViewCorners) {
                // 2. Rotated-aware translucent selection quads
                if (!textPreview.selectionQuads.empty()) {
                    solidBrush->SetColor(D2D1::ColorF(37.0f / 255.0f, 99.0f / 255.0f, 235.0f / 255.0f, 0.28f));
                    for (auto const& q : textPreview.selectionQuads) {
                        winrt::com_ptr<ID2D1PathGeometry> sGeo;
                        winrt::com_ptr<ID2D1GeometrySink> sSink;
                        if (SUCCEEDED(d2dFactory->CreatePathGeometry(sGeo.put())) &&
                            SUCCEEDED(sGeo->Open(sSink.put()))) {
                            sSink->BeginFigure(CanvasToView(q.pts[0].x, q.pts[0].y, vw, vh), D2D1_FIGURE_BEGIN_FILLED);
                            sSink->AddLine(CanvasToView(q.pts[1].x, q.pts[1].y, vw, vh));
                            sSink->AddLine(CanvasToView(q.pts[2].x, q.pts[2].y, vw, vh));
                            sSink->AddLine(CanvasToView(q.pts[3].x, q.pts[3].y, vw, vh));
                            sSink->EndFigure(D2D1_FIGURE_END_CLOSED);
                            if (SUCCEEDED(sSink->Close())) {
                                d2dContext->FillGeometry(sGeo.get(), solidBrush.get());
                            }
                        }
                    }
                }

                // 3. Text box boundary frame (subtle fill + white under-stroke + crisp dashed accent)
                winrt::com_ptr<ID2D1PathGeometry> geo;
                winrt::com_ptr<ID2D1GeometrySink> sink;
                if (SUCCEEDED(d2dFactory->CreatePathGeometry(geo.put())) &&
                    SUCCEEDED(geo->Open(sink.put()))) {
                    sink->BeginFigure(viewCorners[0], D2D1_FIGURE_BEGIN_FILLED);
                    sink->AddLine(viewCorners[1]);
                    sink->AddLine(viewCorners[2]);
                    sink->AddLine(viewCorners[3]);
                    sink->EndFigure(D2D1_FIGURE_END_CLOSED);
                    if (SUCCEEDED(sink->Close())) {
                        if (textPreview.isBoxMode) {
                            solidBrush->SetColor(D2D1::ColorF(59.0f / 255.0f, 130.0f / 255.0f, 246.0f / 255.0f, 0.03f));
                            d2dContext->FillGeometry(geo.get(), solidBrush.get());
                        }
                        solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, textPreview.isBoxMode ? 0.88f : 0.80f));
                        d2dContext->DrawGeometry(geo.get(), solidBrush.get(), textPreview.isBoxMode ? 2.0f : 1.6f);
                        if (textPreview.isBoxMode) {
                            solidBrush->SetColor(D2D1::ColorF(37.0f / 255.0f, 99.0f / 255.0f, 235.0f / 255.0f, 0.96f));
                            d2dContext->DrawGeometry(geo.get(), solidBrush.get(), 1.2f, textBoxDashStroke.get());
                        } else {
                            solidBrush->SetColor(D2D1::ColorF(59.0f / 255.0f, 130.0f / 255.0f, 246.0f / 255.0f, 0.88f));
                            d2dContext->DrawGeometry(geo.get(), solidBrush.get(), 1.0f, textPointDashStroke.get());
                        }
                    }
                }

                // 4. IME preedit underlines (white halo + 2.0 DIP crisp accent line)
                if (!textPreview.preeditUnderlines.empty()) {
                    ID2D1StrokeStyle* roundStyle = roundSolidStroke.get();
                    for (auto const& seg : textPreview.preeditUnderlines) {
                        auto u0 = CanvasToView(seg.p0.x, seg.p0.y, vw, vh);
                        auto u1 = CanvasToView(seg.p1.x, seg.p1.y, vw, vh);
                        solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.86f));
                        d2dContext->DrawLine(u0, u1, solidBrush.get(), 3.2f, roundStyle);
                        solidBrush->SetColor(D2D1::ColorF(37.0f / 255.0f, 99.0f / 255.0f, 235.0f / 255.0f, 0.98f));
                        d2dContext->DrawLine(u0, u1, solidBrush.get(), 2.0f, roundStyle);
                    }
                }

                // 5. 8+1 vector transform handles (8 square scale handles + stalked circular rotation handle)
                if (!textPreview.handles.empty()) {
                    D2D1_POINT_2F topMid{
                        (viewCorners[0].x + viewCorners[1].x) * 0.5f,
                        (viewCorners[0].y + viewCorners[1].y) * 0.5f
                    };
                    for (auto const& h : textPreview.handles) {
                        if (h.kind == L"rotate") {
                            auto rp = CanvasToView(h.pos.x, h.pos.y, vw, vh);
                            solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.84f));
                            d2dContext->DrawLine(topMid, rp, solidBrush.get(), 2.4f);
                            solidBrush->SetColor(D2D1::ColorF(37.0f / 255.0f, 99.0f / 255.0f, 235.0f / 255.0f, 0.94f));
                            d2dContext->DrawLine(topMid, rp, solidBrush.get(), 1.1f);
                            break;
                        }
                    }
                    for (auto const& h : textPreview.handles) {
                        auto hp = CanvasToView(h.pos.x, h.pos.y, vw, vh);
                        if (h.kind == L"rotate") {
                            auto circle = D2D1::Ellipse(hp, 4.5f, 4.5f);
                            solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                            d2dContext->FillEllipse(circle, solidBrush.get());
                            solidBrush->SetColor(D2D1::ColorF(37.0f / 255.0f, 99.0f / 255.0f, 235.0f / 255.0f, 1.0f));
                            d2dContext->DrawEllipse(circle, solidBrush.get(), 1.4f);

                            auto dot = D2D1::Ellipse(hp, 1.4f, 1.4f);
                            d2dContext->FillEllipse(dot, solidBrush.get());
                        } else {
                            auto rect = D2D1::RectF(hp.x - 3.5f, hp.y - 3.5f, hp.x + 3.5f, hp.y + 3.5f);
                            solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                            d2dContext->FillRectangle(rect, solidBrush.get());
                            solidBrush->SetColor(D2D1::ColorF(37.0f / 255.0f, 99.0f / 255.0f, 235.0f / 255.0f, 1.0f));
                            d2dContext->DrawRectangle(rect, solidBrush.get(), 1.3f);
                        }
                    }
                } else {
                    for (int i = 0; i < 4; ++i) {
                        auto rect = D2D1::RectF(
                            viewCorners[i].x - 3.5f,
                            viewCorners[i].y - 3.5f,
                            viewCorners[i].x + 3.5f,
                            viewCorners[i].y + 3.5f
                        );
                        solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                        d2dContext->FillRectangle(rect, solidBrush.get());
                        solidBrush->SetColor(D2D1::ColorF(37.0f / 255.0f, 99.0f / 255.0f, 235.0f / 255.0f, 1.0f));
                        d2dContext->DrawRectangle(rect, solidBrush.get(), 1.3f);
                    }
                }

                // 6. High-contrast dual-layer smooth blinking vector caret
                if ((!textPreview.hasSelection || textPreview.hasPreedit) &&
                    textPreview.hasCaret &&
                    currentCaretAlpha > 0.01f) {
                    auto p0 = CanvasToView(textPreview.caret.p0.x, textPreview.caret.p0.y, vw, vh);
                    auto p1 = CanvasToView(textPreview.caret.p1.x, textPreview.caret.p1.y, vw, vh);
                    ID2D1StrokeStyle* roundStyle = roundSolidStroke.get();
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.90f * currentCaretAlpha));
                    d2dContext->DrawLine(p0, p1, solidBrush.get(), 3.2f, roundStyle);
                    solidBrush->SetColor(D2D1::ColorF(24.0f / 255.0f, 92.0f / 255.0f, 232.0f / 255.0f, 1.0f * currentCaretAlpha));
                    d2dContext->DrawLine(p0, p1, solidBrush.get(), 1.8f, roundStyle);
                }
            }
        }

        // 5. Tool-aware cursor overlay
        if (frameHoverValid && !frameNavOverlayHidden) {
            D2D1_POINT_2F center = D2D1::Point2F(static_cast<float>(frameHoverViewX), static_cast<float>(frameHoverViewY));
            if (brushResizing) center = CanvasToView(cursorCanvasX, cursorCanvasY, vw, vh);
            if (cursorKind == L"brush") {
                float liveDiam = misarin_bridge_live_brush_cursor_diameter();
                double effDiam = (std::isfinite(liveDiam) && liveDiam > 0.0f)
                    ? static_cast<double>(liveDiam)
                    : cursorDiameter;
                double screenDiam = (std::isfinite(effDiam) && effDiam > 0.0)
                    ? (effDiam * zoom)
                    : 1.0;
                float radius = static_cast<float>((std::max)(0.5, screenDiam * 0.5));
                float outerRadius = radius + 1.0f;
                float innerRadius = (std::max)(radius - 1.0f, 0.0f);
                solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                d2dContext->DrawEllipse(D2D1::Ellipse(center, outerRadius, outerRadius), solidBrush.get(), 1.0f);
                solidBrush->SetColor(D2D1::ColorF(0.0f, 0.0f, 0.0f, 1.0f));
                d2dContext->DrawEllipse(D2D1::Ellipse(center, radius, radius), solidBrush.get(), 1.0f);
                if (innerRadius > 0.0f) {
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                    d2dContext->DrawEllipse(D2D1::Ellipse(center, innerRadius, innerRadius), solidBrush.get(), 1.0f);
                } else {
                    solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f));
                    d2dContext->FillRectangle(
                        D2D1::RectF(center.x - 0.5f, center.y - 0.5f, center.x + 0.5f, center.y + 0.5f),
                        solidBrush.get()
                    );
                }
            } else if (cursorKind == L"crosshair" || cursorKind == L"eyedropper" ||
                       cursorKind == L"bucket" || cursorKind == L"wand") {
                constexpr float kGap = 3.0f;
                constexpr float kArm = 10.0f;
                auto drawCross = [&](D2D1_COLOR_F const& col, float width) {
                    solidBrush->SetColor(col);
                    d2dContext->DrawLine(D2D1::Point2F(center.x - kArm, center.y), D2D1::Point2F(center.x - kGap, center.y), solidBrush.get(), width);
                    d2dContext->DrawLine(D2D1::Point2F(center.x + kGap, center.y), D2D1::Point2F(center.x + kArm, center.y), solidBrush.get(), width);
                    d2dContext->DrawLine(D2D1::Point2F(center.x, center.y - kArm), D2D1::Point2F(center.x, center.y - kGap), solidBrush.get(), width);
                    d2dContext->DrawLine(D2D1::Point2F(center.x, center.y + kGap), D2D1::Point2F(center.x, center.y + kArm), solidBrush.get(), width);
                };
                drawCross(D2D1::ColorF(0.0f, 0.0f, 0.0f, 0.78f), 2.5f);
                drawCross(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.96f), 1.1f);
                auto dot = D2D1::Ellipse(center, 1.25f, 1.25f);
                solidBrush->SetColor(D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.96f));
                d2dContext->FillEllipse(dot, solidBrush.get());
            }
        }
    }

    // -------------------------------------------------------------------------
    // Single-Pass Hardware Frame Render + 240Hz VBlank Present + Perf Telemetry
    // -------------------------------------------------------------------------

    static constexpr double kCaretBlinkHalfMs = 530.0;
    static constexpr double kCaretBlinkPeriodMs = 1060.0;
    static constexpr double kCaretBlinkFadeMs = 70.0;

    float ComputeCaretBlinkAlpha(double nowMs, bool& inTransitionOut) const {
        inTransitionOut = false;
        if (!textPreview.active || !textPreview.hasCaret ||
            (textPreview.hasSelection && !textPreview.hasPreedit)) {
            return 0.0f;
        }
        double elapsed = (std::max)(0.0, nowMs - caretBlinkAnchorMs);
        double phase = std::fmod(elapsed, kCaretBlinkPeriodMs);
        double fadeStartOff = kCaretBlinkHalfMs - kCaretBlinkFadeMs;
        double fadeStartOn = kCaretBlinkPeriodMs - kCaretBlinkFadeMs;
        if (phase < fadeStartOff) {
            return 1.0f;
        }
        if (phase < kCaretBlinkHalfMs) {
            inTransitionOut = true;
            double t = (phase - fadeStartOff) / kCaretBlinkFadeMs;
            double smooth = t * t * (3.0 - 2.0 * t);
            return static_cast<float>(1.0 - smooth);
        }
        if (phase < fadeStartOn) {
            return 0.0f;
        }
        inTransitionOut = true;
        double t = (phase - fadeStartOn) / kCaretBlinkFadeMs;
        double smooth = t * t * (3.0 - 2.0 * t);
        return static_cast<float>(smooth);
    }

    enum class FrameResult {
        Presented,
        Occluded,
        SkippedOrLost
    };

    FrameResult RenderFrameRenderThread(double vw, double vh, float scaleX, float scaleY) {
        if (vw < 1.0 || vh < 1.0) return FrameResult::SkippedOrLost;
        if (!EnsureGpuDeviceRenderThread()) return FrameResult::SkippedOrLost;
        if (!EnsureSwapChainRenderThread(vw, vh, scaleX, scaleY)) return FrameResult::SkippedOrLost;

        SyncViewportFastRenderThread();
        ReportCanvasViewportIfNeededRenderThread(vw, vh);
        SyncCanvasPixelsIfDirty();

        bool caretTrans = false;
        currentCaretAlpha = ComputeCaretBlinkAlpha(NowMs(), caretTrans);
        lastRenderedCaretAlpha = currentCaretAlpha;


        // Pre-bake tiny 256x64 glyph atlas ONLY when DPI / theme / ruler colors changed (no-op 99.99% of frames).
        if (showRulers || perfOverlayEnabled) {
            EnsureRulerGlyphAtlas(renderChrome);
        }
        if (!d2dContext || !swapChain || !backBufferBitmap) {
            return FrameResult::SkippedOrLost;
        }

        // Single BeginDraw / EndDraw pass directly on the SwapChain back buffer!
        d2dContext->SetTarget(backBufferBitmap.get());
        d2dContext->SetDpi(96.0f * lastScaleX, 96.0f * lastScaleY);
        d2dContext->BeginDraw();

        // 1. Darkroom backdrop
        d2dContext->SetTransform(D2D1::Matrix3x2F::Identity());
        d2dContext->Clear(CanvasChrome::ToColor(renderChrome.backdrop));

        float r = static_cast<float>(RenderRulerSize());
        float fw = static_cast<float>(vw);
        float fh = static_cast<float>(vh);
        float paintW = (std::max)(1.0f, fw - r);
        float paintH = (std::max)(1.0f, fh - r);
        float cw = static_cast<float>((std::max)(1u, canvasWidth));
        float ch = static_cast<float>((std::max)(1u, canvasHeight));
        float z = static_cast<float>((std::max)(0.05, zoom));

        // 2. Paintable area (clipped right/below rulers)
        d2dContext->PushAxisAlignedClip(D2D1::RectF(r, r, fw, fh), D2D1_ANTIALIAS_MODE_ALIASED);

        auto canvasWorld =
            D2D1::Matrix3x2F::Translation(-cw * 0.5f, -ch * 0.5f) *
            D2D1::Matrix3x2F::Scale(z, z) *
            D2D1::Matrix3x2F::Rotation(static_cast<float>(rotationDeg)) *
            D2D1::Matrix3x2F::Translation(
                r + paintW * 0.5f + static_cast<float>(panX),
                r + paintH * 0.5f + static_cast<float>(panY)
            );
        auto overlayWorld =
            D2D1::Matrix3x2F::Translation(-cw * 0.5f, -ch * 0.5f) *
            D2D1::Matrix3x2F::Scale(mirrorPreview ? -z : z, z) *
            D2D1::Matrix3x2F::Rotation(static_cast<float>(rotationDeg)) *
            D2D1::Matrix3x2F::Translation(
                r + paintW * 0.5f + static_cast<float>(panX),
                r + paintH * 0.5f + static_cast<float>(panY)
            );
        d2dContext->SetTransform(canvasWorld);

        D2D1_RECT_F canvasRect = D2D1::RectF(0.0f, 0.0f, cw, ch);

        if (checkerBrush) {
            float tileScale = (std::max)(0.5f, static_cast<float>(std::ceil(12.0 / z)) / 8.0f);
            checkerBrush->SetTransform(D2D1::Matrix3x2F::Scale(tileScale, tileScale));
            d2dContext->FillRectangle(canvasRect, checkerBrush.get());
        }

        if (canvasBitmap) {
            // Smart / Smooth / Nearest canvas viewport scaling filter.
            double effectiveScale = (std::max)(0.05, zoom) * (std::max)(1.0, static_cast<double>(lastScaleX));
            int filterTier = ResolveCanvasFilterTier(
                canvasFilterMode,
                effectiveScale,
                (std::max)(1u, canvasWidth),
                (std::max)(1u, canvasHeight),
                rotationDeg
            );
            D2D1_INTERPOLATION_MODE interpolationMode = D2D1_INTERPOLATION_MODE_LINEAR;
            if (filterTier == 0) {
                interpolationMode = D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR;
            } else if (filterTier == 2) {
                interpolationMode = D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC;
            }
            d2dContext->DrawBitmap(
                canvasBitmap.get(),
                &canvasRect,
                1.0f,
                interpolationMode,
                nullptr,
                nullptr
            );
        }

        // Pixel grid when enabled and zoomed >= 4.0x (culled to visible viewport bounds)
        if ((showPixelGrid || overlayPixelGrid) && zoom >= 4.0) {
            double c0x = 0.0, c0y = 0.0, c1x = 0.0, c1y = 0.0, c2x = 0.0, c2y = 0.0, c3x = 0.0, c3y = 0.0;
            RenderViewToCanvas(r, r, vw, vh, c0x, c0y);
            RenderViewToCanvas(vw, r, vw, vh, c1x, c1y);
            RenderViewToCanvas(r, vh, vw, vh, c2x, c2y);
            RenderViewToCanvas(vw, vh, vw, vh, c3x, c3y);
            int32_t minGx = (std::max)(1, static_cast<int32_t>(std::floor((std::min)({c0x, c1x, c2x, c3x}))));
            int32_t maxGx = (std::min)(
                static_cast<int32_t>(canvasWidth) - 1,
                static_cast<int32_t>(std::ceil((std::max)({c0x, c1x, c2x, c3x})))
            );
            int32_t minGy = (std::max)(1, static_cast<int32_t>(std::floor((std::min)({c0y, c1y, c2y, c3y}))));
            int32_t maxGy = (std::min)(
                static_cast<int32_t>(canvasHeight) - 1,
                static_cast<int32_t>(std::ceil((std::max)({c0y, c1y, c2y, c3y})))
            );
            float gridW = 1.0f / z;
            solidBrush->SetColor(D2D1::ColorF(128.0f / 255.0f, 128.0f / 255.0f, 140.0f / 255.0f, 0.34f));
            for (int32_t gx = minGx; gx <= maxGx; ++gx) {
                float fx = static_cast<float>(gx);
                d2dContext->DrawLine(D2D1::Point2F(fx, 0.0f), D2D1::Point2F(fx, ch), solidBrush.get(), gridW);
            }
            for (int32_t gy = minGy; gy <= maxGy; ++gy) {
                float fy = static_cast<float>(gy);
                d2dContext->DrawLine(D2D1::Point2F(0.0f, fy), D2D1::Point2F(cw, fy), solidBrush.get(), gridW);
            }
        }

        // Crisp 1px canvas outline border
        solidBrush->SetColor(CanvasChrome::ToColor(renderChrome.paperBorder));
        d2dContext->DrawRectangle(canvasRect, solidBrush.get(), 1.0f / z);

        // 3. View-space & cached canvas-space vector overlays (clipped to paint area)
        d2dContext->SetTransform(D2D1::Matrix3x2F::Identity());
        DrawOverlays(vw, vh, overlayWorld);
        d2dContext->PopAxisAlignedClip();

        // 4. Single-pass GPU glyph-atlas rulers + live hover hairlines
        DrawRulersSinglePass(vw, vh, renderChrome);

        // 5. Optional lightweight GPU glyph-atlas FPS badge when perf overlay is enabled
        DrawPerfOverlayBadge(vw, vh);

        HRESULT endHr = d2dContext->EndDraw();
        if (endHr == D2DERR_RECREATE_TARGET) {
            ReleaseGpuResourcesRenderThread(true);
            return FrameResult::SkippedOrLost;
        }

        // VBlank-locked tear-free 240Hz Present (paced by `waitableObject`).
        HRESULT presHr = swapChain->Present(1, 0);
        if (presHr == DXGI_STATUS_OCCLUDED) {
            return FrameResult::Occluded;
        }
        if (presHr == DXGI_ERROR_DEVICE_REMOVED || presHr == DXGI_ERROR_DEVICE_RESET) {
            ReleaseGpuResourcesRenderThread(true);
            return FrameResult::SkippedOrLost;
        }
        return FrameResult::Presented;
    }

    void RenderThreadMain() {
        ComApartmentGuard comGuard;
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
#if defined(THREAD_POWER_THROTTLING_EXECUTION_SPEED)
        // Request high QoS only for the thread serving ink. This keeps the
        // existing DXGI pacing and idle sleep, without raising process priority.
        THREAD_POWER_THROTTLING_STATE qos{};
        qos.Version = THREAD_POWER_THROTTLING_CURRENT_VERSION;
        qos.ControlMask = THREAD_POWER_THROTTLING_EXECUTION_SPEED;
        qos.StateMask = 0;
        SetThreadInformation(GetCurrentThread(), ThreadPowerThrottling, &qos, sizeof(qos));
#endif

        // D3D/D2D setup needs no panel dimensions. Do it while XAML is
        // measuring the workspace, then sleep until SizeChanged supplies them.
        EnsureGpuDeviceRenderThread();
        double lastActiveStepMs = 0.0;

        for (;;) {
            // Lock-free atomic revision checks for external Rust state changes (Undo/Redo/filters/etc.)
            uint64_t vpRev = misarin_bridge_viewport_revision();
            uint64_t pixRev = misarin_bridge_pixel_revision();
            uint64_t ovRev = misarin_bridge_overlay_revision();

            bool externalDirty =
                (vpRev != lastViewportRev) ||
                (pixRev != lastPixelRev) ||
                (ovRev != lastOverlayRev) ||
                !hasSyncedOverlay ||
                (!canvasBitmap && !triedInitialPixelPull);

            bool caretInTransition = false;
            float probeCaretAlpha = ComputeCaretBlinkAlpha(NowMs(), caretInTransition);
            bool caretBlinkDirty =
                textPreview.active &&
                textPreview.hasCaret &&
                (!textPreview.hasSelection || textPreview.hasPreedit) &&
                (caretInTransition || std::fabs(probeCaretAlpha - lastRenderedCaretAlpha) > 0.005f);

            bool shouldRender = false;
            {
                SrwGuard g(sharedLock);
                if (shared.stopRequested) {
                    break;
                }
                bool hasSize = (shared.panelWidth >= 1.0 && shared.panelHeight >= 1.0);
                bool inputPending =
                    shared.renderDirty ||
                    shared.propDirty ||
                    shared.pendingAutoFit ||
                    shared.dampedZoomActive ||
                    shared.pendingGestureEndFlush ||
                    std::fabs(shared.pendingPanDx) > 1e-6 ||
                    std::fabs(shared.pendingPanDy) > 1e-6 ||
                    std::fabs(shared.pendingRotateRad) > 1e-6 ||
                    std::fabs(shared.pendingImmediateZoom - 1.0) > 1e-6;
                bool continuousActive =
                    hasMarchingAnts ||
                    caretBlinkDirty ||
                    (shared.pointerDown && (shared.isSpraying || bridgeIsSpraying || activeTool == L"spray" || activeTool == L"scatter"));
                bool sizeOrScaleDirty =
                    hasSize && (
                        !swapChain ||
                        static_cast<UINT>((std::max)(1L, std::lround(shared.panelWidth * shared.scaleX))) != chainWidth ||
                        static_cast<UINT>((std::max)(1L, std::lround(shared.panelHeight * shared.scaleY))) != chainHeight ||
                        std::fabs(shared.scaleX - lastScaleX) > 1e-4f ||
                        std::fabs(shared.scaleY - lastScaleY) > 1e-4f
                    );

                shouldRender = hasSize && (externalDirty || inputPending || continuousActive || sizeOrScaleDirty);
                if (!shouldRender) {
                    lastActiveStepMs = 0.0;
                    // True idle sleep (16ms wakeup catches external Rust commands at < 0.1% CPU;
                    // any UI input wakes instantly via `WakeAllConditionVariable`).
                    SleepConditionVariableSRW(&wakeCv, &sharedLock, 16, 0);
                    continue;
                }
            }

            // 1. Pace presentation with DXGI. While a previous frame is in
            // flight, a down or first move can already rasterize and upload
            // the dirty brush pixels. Do not acquire a back buffer early.
            if (waitableObject) {
                if (stopEvent) {
                    HANDLE handles[] = {stopEvent, inkEvent ? inkEvent : waitableObject, waitableObject};
                    DWORD waitRes;
                    do {
                        waitRes = WaitForMultipleObjectsEx(inkEvent ? 3 : 2, handles, FALSE, 100, TRUE);
                        if (inkEvent && waitRes == WAIT_OBJECT_0 + 1) SyncCanvasPixelsIfDirty();
                    } while (inkEvent && waitRes == WAIT_OBJECT_0 + 1);
                    if (waitRes == WAIT_OBJECT_0) break;
                } else {
                    WaitForSingleObjectEx(waitableObject, 100, TRUE);
                }
            }

            double nowMs = NowMs();
            double dt = (lastActiveStepMs > 0.0)
                ? (std::clamp)((nowMs - lastActiveStepMs) * 0.001, 0.001, 0.050)
                : (1.0 / 240.0);
            lastActiveStepMs = nowMs;

            // 2. Drain & coalesce pending input under a nanosecond-short lock.
            double vw = 0.0, vh = 0.0;
            float sx = 1.0f, sy = 1.0f;
            double panDx = 0.0, panDy = 0.0, rotRad = 0.0;
            double immZoom = 1.0, immFx = 0.0, immFy = 0.0;
            double dampedStep = 1.0, dampedFx = 0.0, dampedFy = 0.0;
            bool doAutoFit = false;
            bool doEndFlush = false;
            bool runSpray = false;
            double sprayBaseTsMs = 0.0, sprayBaseNowMs = 0.0;
            bool stillDamping = false;

            {
                SrwGuard g(sharedLock);
                if (shared.stopRequested) {
                    break;
                }
                vw = shared.panelWidth;
                vh = shared.panelHeight;
                sx = shared.scaleX;
                sy = shared.scaleY;

                renderIsDark = shared.isDark;
                renderChrome = shared.chrome;
                showPixelGrid = shared.propShowPixelGrid;
                canvasFilterMode = shared.propCanvasFilterMode;
                if (!hasViewportData) {
                    monochromePreview = shared.propMonochromePreview;
                    mirrorPreview = shared.propMirrorPreview;
                    canvasWidth = shared.propCanvasWidth;
                    canvasHeight = shared.propCanvasHeight;
                    zoom = shared.propZoom;
                    rotationDeg = shared.propRotationDeg;
                }

                frameHoverValid = shared.hoverValid;
                frameHoverViewX = shared.hoverViewX;
                frameHoverViewY = shared.hoverViewY;
                frameNavOverlayHidden = shared.navOverlayHidden;

                panDx = shared.pendingPanDx;
                panDy = shared.pendingPanDy;
                rotRad = shared.pendingRotateRad;
                shared.pendingPanDx = 0.0;
                shared.pendingPanDy = 0.0;
                shared.pendingRotateRad = 0.0;

                immZoom = shared.pendingImmediateZoom;
                immFx = shared.immediateZoomFocalDx;
                immFy = shared.immediateZoomFocalDy;
                shared.pendingImmediateZoom = 1.0;

                if (shared.dampedZoomActive) {
                    double rem = shared.dampedZoomRemaining;
                    dampedFx = shared.dampedZoomFocalDx;
                    dampedFy = shared.dampedZoomFocalDy;
                    if (std::fabs(rem - 1.0) < 0.001) {
                        dampedStep = rem;
                        shared.dampedZoomRemaining = 1.0;
                        shared.dampedZoomActive = false;
                        shared.pendingGestureEndFlush = true;
                    } else {
                        // Exponential damping: tau = 45ms -> silky continuous 240Hz wheel zoom!
                        double alpha = 1.0 - std::exp(-dt / 0.045);
                        dampedStep = std::pow(rem, alpha);
                        double nextRem = rem / dampedStep;
                        if (std::fabs(nextRem - 1.0) < 0.001) {
                            dampedStep = rem;
                            shared.dampedZoomRemaining = 1.0;
                            shared.dampedZoomActive = false;
                            shared.pendingGestureEndFlush = true;
                        } else {
                            shared.dampedZoomRemaining = nextRem;
                        }
                    }
                    stillDamping = shared.dampedZoomActive;
                }

                doAutoFit = shared.pendingAutoFit;
                shared.pendingAutoFit = false;
                doEndFlush = shared.pendingGestureEndFlush && !stillDamping;
                if (doEndFlush) {
                    shared.pendingGestureEndFlush = false;
                }

                runSpray = shared.pointerDown && (shared.isSpraying || bridgeIsSpraying || activeTool == L"spray" || activeTool == L"scatter");
                sprayBaseTsMs = shared.lastDispatchTsMs;
                sprayBaseNowMs = shared.lastDispatchNowMs;

                shared.renderDirty = false;
                shared.propDirty = false;
            }

            // 3. Dispatch coalesced gestures & continuous ticks to Rust Core (0 JSON!).
            if (doAutoFit) {
                MaybeAutoFitViewportRenderThread(vw, vh);
            }
            if (std::fabs(panDx) > 1e-6 || std::fabs(panDy) > 1e-6 || std::fabs(rotRad) > 1e-6) {
                misarin_bridge_gesture_at(kGesturePinchPanRotate, 1.0, rotRad, panDx, panDy, 0.0, 0.0);
            }
            if (std::fabs(immZoom - 1.0) > 1e-6) {
                misarin_bridge_gesture_at(kGesturePinchPanRotate, immZoom, 0.0, 0.0, 0.0, immFx, immFy);
            }
            if (std::fabs(dampedStep - 1.0) > 1e-6) {
                misarin_bridge_gesture_at(kGesturePinchPanRotate, dampedStep, 0.0, 0.0, 0.0, dampedFx, dampedFy);
            }
            if (doEndFlush) {
                // Zero-delta end flush so status bar updates final zoom/pan/rotation readout.
                misarin_bridge_gesture_at(kGesturePinchPanRotate, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            }
            if (runSpray) {
                double sprayTsMs = sprayBaseTsMs + (std::max)(0.0, NowMs() - sprayBaseNowMs);
                misarin_bridge_spray_tick(sprayTsMs);
            }
            if (hasMarchingAnts) {
                // Time-based phase (~21 DIP/sec) so marching ants animate smoothly at 60/120/240Hz.
                marchingPhase = std::fmod(marchingPhase + dt * 21.0, 10.0);
            }

            // 4. Single-pass hardware render + VBlank Present.
            FrameResult res = RenderFrameRenderThread(vw, vh, sx, sy);
            if (res != FrameResult::Presented) {
                // Back off while occluded, resizing or recovering the device.
                if (stopEvent) {
                    if (WaitForSingleObjectEx(stopEvent, 16, TRUE) == WAIT_OBJECT_0) break;
                } else {
                    Sleep(16);
                }
            }
        }

        // Cleanly release all D3D11/D2D1/DXGI resources and close `waitableObject` on render thread exit.
        ReleaseGpuResourcesRenderThread(false);
    }

    // -------------------------------------------------------------------------
    // UI-Thread Pointer Dispatch (coalesced GetIntermediatePoints draining)
    // -------------------------------------------------------------------------

    uint32_t ResolveBaseDeviceType(xaml::Input::PointerRoutedEventArgs const& e) const {
#if BERN_WINUI
        auto dt = e.Pointer().PointerDeviceType();
        if (dt == winrt::Microsoft::UI::Input::PointerDeviceType::Pen) {
            return kDevStylus;
        }
        if (dt == winrt::Microsoft::UI::Input::PointerDeviceType::Touch) {
            return kDevTouch;
        }
        return kDevMouse;
#else
        auto dt = e.Pointer().PointerDeviceType();
        if (dt == winrt::Windows::Devices::Input::PointerDeviceType::Pen) {
            return kDevStylus;
        }
        if (dt == winrt::Windows::Devices::Input::PointerDeviceType::Touch) {
            return kDevTouch;
        }
        return kDevMouse;
#endif
    }

    template <typename TPoint>
    void DispatchSinglePoint(
        uint32_t kind,
        TPoint const& pt,
        uint32_t baseModifiers,
        uint32_t baseDev
    ) {
        if (baseDev == kDevTouch && !uiTouchDrawingEnabled) {
            return;
        }
        auto pprops = pt.Properties();
        uint32_t dev = (baseDev == kDevStylus && pprops.IsEraser()) ? kDevStylusEraser : baseDev;

        auto pos = pt.Position();
        uint64_t rawTs = pt.Timestamp();
        if (kind == kPtrMove && rawTs > 0 && rawTs < lastStrokeTs) {
            return;
        }

        double pressure = 1.0;
        if (dev == kDevStylus || dev == kDevStylusEraser) {
            pressure = uiStylusPressureEnabled
                ? (std::clamp)(static_cast<double>(pprops.Pressure()), 0.0, 1.0)
                : 1.0;
        }
        // A stationary pen can go from zero to full pressure within one
        // driver tick. Only discard a repeated point at the same pressure.
        if (kind == kPtrMove && hasLastStrokePt && rawTs == lastStrokeTs &&
            pressure == lastStrokePressure &&
            std::fabs(static_cast<double>(pos.X) - lastStrokeViewX) < 1e-4 &&
            std::fabs(static_cast<double>(pos.Y) - lastStrokeViewY) < 1e-4) {
            return;
        }

        double tiltX = (std::clamp)(static_cast<double>(pprops.XTilt()) / 90.0, -1.0, 1.0);
        double tiltY = (std::clamp)(static_cast<double>(pprops.YTilt()) / 90.0, -1.0, 1.0);
        double barrelRot = 0.0;
        if (dev == kDevStylus || dev == kDevStylusEraser) {
            double rawTwist = static_cast<double>(pprops.Twist());
            if (std::isfinite(rawTwist)) {
                barrelRot = rawTwist;
            }
        }
        uint32_t mods = baseModifiers;
        if (pprops.IsRightButtonPressed()) {
            mods |= kModAlt | kModSecondary;
        }
        DispatchSample(kind, pos, pressure, tiltX, tiltY, barrelRot, dev, mods, rawTs);
    }

    void DispatchSample(
        uint32_t kind, winrt::Windows::Foundation::Point pos, double pressure, double tiltX,
        double tiltY, double barrelRot, uint32_t dev, uint32_t mods, uint64_t rawTs
    ) {
        if (kind == kPtrDown || kind == kPtrMove) {
            if (rawTs > 0) {
                lastStrokeTs = rawTs;
            }
            lastStrokeViewX = pos.X;
            lastStrokeViewY = pos.Y;
            lastStrokePressure = pressure;
            hasLastStrokePt = true;
        } else if (kind == kPtrUp || kind == kPtrCancel) {
            lastStrokeTs = 0;
            lastStrokePressure = 1.0;
            hasLastStrokePt = false;
        }

        bool prevHoverValid = uiHoverValid;
        double prevHoverX = uiHoverViewX;
        double prevHoverY = uiHoverViewY;
        uiHoverValid = (kind == kPtrCancel) ? false : IsPointInPaintAreaUi(pos.X, pos.Y);
        uiHoverViewX = pos.X;
        uiHoverViewY = pos.Y;
        bool hoverMoved = (uiHoverValid != prevHoverValid) ||
            (uiHoverValid && (std::fabs(uiHoverViewX - prevHoverX) >= 0.25 ||
                              std::fabs(uiHoverViewY - prevHoverY) >= 0.25));

        double cx = 0.0, cy = 0.0;
        UiViewToCanvas(pos.X, pos.Y, cx, cy);
        uiCursorCanvasX = cx;
        uiCursorCanvasY = cy;
        if (kind == kPtrDown) {
            activePointerDeviceType = dev;
        }
        if (kind == kPtrDown || kind == kPtrMove) {
            lastContactCanvasX = cx;
            lastContactCanvasY = cy;
            hasLastContactCanvasPos = true;
            if (kind == kPtrMove) {
                activePointerDeviceType = dev;
            }
        } else if (kind == kPtrUp || kind == kPtrCancel) {
            hasLastContactCanvasPos = false;
        }

        double nowMs = NowMs();
        double tsMs = rawTs > 0 ? (static_cast<double>(rawTs) / 1000.0) : nowMs;
        if (kind == kPtrDown || kind == kPtrMove) {
            lastDispatchTsMs = tsMs;
            lastDispatchNowMs = nowMs;
        }

        float prevLiveDiam = misarin_bridge_live_brush_cursor_diameter();
        int32_t changed = misarin_bridge_pointer_event_ext(
            kind, cx, cy, pressure, tiltX, tiltY, barrelRot, dev, mods, tsMs
        );
        float nextLiveDiam = misarin_bridge_live_brush_cursor_diameter();
        const bool firstMove = kind == kPtrMove && awaitingFirstMove && changed != 0;
        if (kind == kPtrDown) {
            awaitingFirstMove = changed != 0 && misarin_bridge_is_freehand_stroke_active() != 0;
        } else if (firstMove || kind == kPtrUp || kind == kPtrCancel) {
            awaitingFirstMove = false;
        }
        if (inkEvent && (firstMove || (kind == kPtrDown && awaitingFirstMove))) {
            SetEvent(inkEvent);
        }
        bool wakeNeeded = (changed != 0 || (kind == kPtrHover && hoverMoved) || nextLiveDiam != prevLiveDiam);
        {
            SrwGuard g(sharedLock);
            shared.hoverValid = uiHoverValid;
            shared.hoverViewX = uiHoverViewX;
            shared.hoverViewY = uiHoverViewY;
            shared.lastDispatchTsMs = lastDispatchTsMs;
            shared.lastDispatchNowMs = lastDispatchNowMs;
            if (wakeNeeded) {
                shared.renderDirty = true;
            }
        }
        if (wakeNeeded) {
            WakeAllConditionVariable(&wakeCv);
        }
    }

    template <typename TPoint>
    void DispatchSinglePoint(uint32_t kind, xaml::Input::PointerRoutedEventArgs const& e, TPoint const& pt) {
        DispatchSinglePoint(kind, pt, CurrentModifiers(), ResolveBaseDeviceType(e));
    }

    // WinTab reports screen pixels. Convert relative to the XAML content
    // window, then use its live transform (including the title bar and DPI).
    bool TabletPosition(double x, double y, bool hitTest, winrt::Windows::Foundation::Point& pos) {
        HWND hwnd = WindowManager::PrimaryHwnd();
        if (!hwnd || !panel || !host || host.Visibility() != xaml::Visibility::Visible) return false;
        auto xr = panel.XamlRoot();
        if (!xr || xr.RasterizationScale() <= 0) return false;
        auto root = xr.Content().try_as<xaml::UIElement>();
        if (!root) return false;
        if (hitTest) {
            POINT point{std::lround(x), std::lround(y)};
            if (::GetAncestor(::WindowFromPoint(point), GA_ROOT) != hwnd || HasOpenPopupOrDialog())
                return false;
        }
        POINT origin{};
        if (!::ClientToScreen(hwnd, &origin)) return false;
        double scale = xr.RasterizationScale();
        winrt::Windows::Foundation::Point dip{
            static_cast<float>((x - origin.x) / scale), static_cast<float>((y - origin.y) / scale)};
        pos = root.TransformToVisual(panel).TransformPoint(dip);
        if (!hitTest) return true;
        if (!IsPointInPaintAreaUi(pos.X, pos.Y)) return false;
        // Avoid strokes under floating palettes and in-canvas toolbars.
        auto hits = media::VisualTreeHelper::FindElementsInHostCoordinates(dip, root, false);
        if (!hits) return false;
        auto first = hits.First();
        return first && first.HasCurrent() && IsElementInsideHost(first.Current());
    }

    void EndWintab() {
        wintabStroke = pointerDown = false;
        uiPenHoverActive = false;
        RefreshUiTouchGuardCooldown();
        {
            SrwGuard g(sharedLock);
            shared.pointerDown = false;
            shared.isSpraying = false;
        }
    }

    static bool IsPenMessage() {
        INPUT_MESSAGE_SOURCE source{};
        if (::GetCurrentInputMessageSource(&source) && source.deviceType == IMDT_PEN)
            return true;
        // MI_WP_SIGNATURE, with the touch flag clear, identifies mouse
        // messages promoted from a pen on older Windows tablet drivers.
        return (::GetMessageExtraInfo() & 0xffffff80u) == 0xff515700u;
    }

    void InterruptWintab() {
        if (!wintabStroke) return;
        bool commit = hasLastContactCanvasPos && misarin_bridge_is_freehand_stroke_active() != 0;
        EndWintab();
        lastStrokeTs = 0;
        hasLastStrokePt = hasLastContactCanvasPos = uiHoverValid = false;
        misarin_bridge_pointer_event(commit ? kPtrUp : kPtrCancel, lastContactCanvasX,
            lastContactCanvasY, 0, 0, 0, activePointerDeviceType, 0, NowMs());
        {
            SrwGuard g(sharedLock);
            shared.hoverValid = false;
        }
        WakeRenderThread();
    }

    static bool OnWintab(void* data, uint32_t kind, double x, double y, double pressure,
                         double tiltX, double tiltY, double twist, uint64_t time, bool eraser) noexcept {
        auto state = static_cast<CanvasSurfaceState*>(data)->selfWeak.lock();
        if (!state || state->uiDisposed.load(std::memory_order_acquire)) return false;
        try {
            if (kind == kPtrCancel) {
                state->InterruptWintab();
                state->UpdateCursor();
                return true;
            }
            if (kind != kPtrDown && !state->wintabStroke) return false;
            winrt::Windows::Foundation::Point pos{};
            if (!state->TabletPosition(x, y, kind == kPtrDown, pos)) {
                state->InterruptWintab();
                return false;
            }
            if (kind == kPtrDown) {
                state->ClearSingleTouchTapState(true);
                if (state->pointerDown || state->middlePanning || state->toolPanning ||
                    state->toolRotating || state->multiTouchActive || state->spacePressed ||
                    misarin_bridge_text_is_editing())
                    return false;
                {
                    SrwGuard g(state->sharedLock);
                    auto const& tool = state->shared.uiActiveTool;
                    if (tool == L"hand" || tool == L"rotate" || tool == L"text") return false;
                    state->shared.pointerDown = true;
                    state->shared.isSpraying = (tool == L"spray" || tool == L"scatter");
                }
                state->pointerDown = state->wintabStroke = state->uiPenHoverActive = true;
                state->wintabUpTime = 0;
                state->activePointerId = UINT32_MAX;
                state->activePointerDev = kDevStylus;
                state->lastStrokeTs = 0;
                state->hasLastStrokePt = state->hasLastContactCanvasPos = false;
                state->wintabStartX = pos.X;
                state->wintabStartY = pos.Y;
                state->SyncUiViewportFromBridgeFast();
                if (!state->IsTextInputFocused())
                    state->host.Focus(xaml::FocusState::Programmatic);
            }
            if (kind == kPtrUp) {
                state->wintabUpTime = time;
                state->EndWintab();
            }
            state->DispatchSample(kind, pos, state->uiStylusPressureEnabled ? pressure : 1.0,
                (std::clamp)(tiltX / 90.0, -1.0, 1.0), (std::clamp)(tiltY / 90.0, -1.0, 1.0),
                twist, eraser ? kDevStylusEraser : kDevStylus, state->CurrentModifiers(), time * 1000);
            if (kind != kPtrMove) state->UpdateCursor();
            return true;
        } catch (...) {
            // XAML can be torn down during deactivation. Never unwind through a WndProc.
            state->InterruptWintab();
            return false;
        }
    }

    void HandlePointerMoveCoalesced(xaml::Input::PointerRoutedEventArgs const& e) {
        uint32_t baseDev = ResolveBaseDeviceType(e);
        if (baseDev == kDevTouch && !uiTouchDrawingEnabled) {
            return;
        }
        uint32_t batchModifiers = CurrentModifiers();
        auto curPt = e.GetCurrentPoint(panel);

        // 3D 图层相机旋转/平移/缩放拖拽期间跳过高密拆点，仅派发当前最新采样点，避免 UI 线程事件堆积。
        if (misarin_bridge_is_scene3d_camera_dragging() != 0) {
            DispatchSinglePoint(kPtrMove, curPt, batchModifiers, baseDev);
            return;
        }

        // Determine chronological traversal order for GetIntermediatePoints(panel):
        // WinUI 3 normally returns index 0 = newest, index n-1 = oldest (reverseOrder = true).
        // When timestamps tie (t0 == tn), compare endpoints against GetCurrentPoint(panel)
        // to locate the newest point, defaulting to WinUI 3's convention on exact ties.
        auto determineReverseOrder = [](auto const& pts, uint32_t n, auto const& currentPt) -> bool {
            if (n < 2u) {
                return false;
            }
            auto firstPt = pts.GetAt(0);
            auto lastPt = pts.GetAt(n - 1u);
            uint64_t t0 = firstPt.Timestamp();
            uint64_t tn = lastPt.Timestamp();
            if (t0 > tn) {
                return true;
            }
            if (t0 < tn) {
                return false;
            }
            auto curPos = currentPt.Position();
            auto p0 = firstPt.Position();
            auto pn = lastPt.Position();
            double d0x = static_cast<double>(p0.X) - static_cast<double>(curPos.X);
            double d0y = static_cast<double>(p0.Y) - static_cast<double>(curPos.Y);
            double dnx = static_cast<double>(pn.X) - static_cast<double>(curPos.X);
            double dny = static_cast<double>(pn.Y) - static_cast<double>(curPos.Y);
            double d0 = d0x * d0x + d0y * d0y;
            double dn = dnx * dnx + dny * dny;
            if (dn + 1e-6 < d0) {
                return false;
            }
            return true;
        };

        // Mouse: match macOS AppKit / Flutter Windows — dispatch GetCurrentPoint(panel) directly
        // to avoid feeding 500–1000Hz integer-pixel staircases into the stroke engine. Only during
        // fast flicks (> 6.0 DIP from last dispatched point) sample intermediate points at equal
        // arc-length spacing (>= 3.0 DIP) so high-speed arcs stay smooth without chord-cutting.
        if (baseDev == kDevMouse) {
            static constexpr double kMouseFastFlickThresholdDip = 6.0;
            static constexpr double kMouseFastFlickThresholdSq =
                kMouseFastFlickThresholdDip * kMouseFastFlickThresholdDip;
            static constexpr double kMouseArcStepDip = 3.0;
            static constexpr double kMouseArcStepSq = kMouseArcStepDip * kMouseArcStepDip;
            static constexpr double kMouseMinEndGapSq = (0.5 * kMouseArcStepDip) * (0.5 * kMouseArcStepDip);

            bool fastFlick = false;
            if (hasLastStrokePt) {
                auto curPos = curPt.Position();
                double cdx = static_cast<double>(curPos.X) - lastStrokeViewX;
                double cdy = static_cast<double>(curPos.Y) - lastStrokeViewY;
                fastFlick = (cdx * cdx + cdy * cdy) > kMouseFastFlickThresholdSq;
            }
            if (!fastFlick) {
                DispatchSinglePoint(kPtrMove, curPt, batchModifiers, baseDev);
                return;
            }

            auto pts = e.GetIntermediatePoints(panel);
            if (!pts || pts.Size() <= 1u) {
                DispatchSinglePoint(kPtrMove, curPt, batchModifiers, baseDev);
                return;
            }

            uint32_t n = pts.Size();
            bool reverseOrder = determineReverseOrder(pts, n, curPt);
            uint32_t finalIdx = reverseOrder ? 0u : (n - 1u);
            auto finalPt = pts.GetAt(finalIdx);
            auto endPos = finalPt.Position();

            double prevX = lastStrokeViewX;
            double prevY = lastStrokeViewY;
            double accumArc = 0.0;

            for (uint32_t step = 0; step + 1u < n; ++step) {
                uint32_t idx = reverseOrder ? (n - 1u - step) : step;
                auto candPt = pts.GetAt(idx);
                auto cPos = candPt.Position();
                double cx = static_cast<double>(cPos.X);
                double cy = static_cast<double>(cPos.Y);
                double segDx = cx - prevX;
                double segDy = cy - prevY;
                accumArc += std::sqrt(segDx * segDx + segDy * segDy);
                prevX = cx;
                prevY = cy;

                if (accumArc < kMouseArcStepDip) {
                    continue;
                }
                double anchorDx = cx - lastStrokeViewX;
                double anchorDy = cy - lastStrokeViewY;
                if ((anchorDx * anchorDx + anchorDy * anchorDy) < kMouseArcStepSq) {
                    continue;
                }
                double endDx = static_cast<double>(endPos.X) - cx;
                double endDy = static_cast<double>(endPos.Y) - cy;
                if ((endDx * endDx + endDy * endDy) < kMouseMinEndGapSq) {
                    continue;
                }
                double beforeX = lastStrokeViewX;
                double beforeY = lastStrokeViewY;
                DispatchSinglePoint(kPtrMove, candPt, batchModifiers, baseDev);
                if (lastStrokeViewX != beforeX || lastStrokeViewY != beforeY) {
                    accumArc = 0.0;
                }
            }
            DispatchSinglePoint(kPtrMove, finalPt, batchModifiers, baseDev);
            return;
        }

        // Stylus (and touch when enabled): retain high-frequency coalesced pressure samples,
        // cap oversized batches via uniform striding before traversal (no mid-batch timeout
        // chord jump), and use a tiny isotropic duplicate filter (< 0.25 DIP & < 0.01 pressure).
        auto pts = e.GetIntermediatePoints(panel);
        if (pts && pts.Size() > 0u) {
            uint32_t n = pts.Size();
            bool reverseOrder = determineReverseOrder(pts, n, curPt);

            static constexpr uint32_t kMaxBatchSamples = 32u;
            static constexpr double kMinStylusStepSqDip = 0.25 * 0.25;
            static constexpr double kMinStylusPressureDelta = 0.01;

            uint32_t sampleCount = (n > kMaxBatchSamples) ? kMaxBatchSamples : n;
            for (uint32_t s = 0; s < sampleCount; ++s) {
                bool isLast = (s + 1u == sampleCount);
                uint32_t step = isLast
                    ? (n - 1u)
                    : ((sampleCount == n)
                        ? s
                        : static_cast<uint32_t>(
                            (static_cast<uint64_t>(s) * static_cast<uint64_t>(n - 1u)) /
                            static_cast<uint64_t>(sampleCount - 1u)
                        ));
                uint32_t idx = reverseOrder ? (n - 1u - step) : step;
                auto candPt = pts.GetAt(idx);
                if (!isLast && hasLastStrokePt) {
                    auto cPos = candPt.Position();
                    double dx = static_cast<double>(cPos.X) - lastStrokeViewX;
                    double dy = static_cast<double>(cPos.Y) - lastStrokeViewY;
                    if ((dx * dx + dy * dy) < kMinStylusStepSqDip) {
                        double candPressure = 1.0;
                        if (baseDev == kDevStylus && uiStylusPressureEnabled) {
                            candPressure = (std::clamp)(static_cast<double>(candPt.Properties().Pressure()), 0.0, 1.0);
                        }
                        // Even a single low-pressure packet between two zeros
                        // can be the only contact reported for a light tap.
                        if ((candPressure > 0.0) == (lastStrokePressure > 0.0) &&
                            std::fabs(candPressure - lastStrokePressure) < kMinStylusPressureDelta) {
                            continue;
                        }
                    }
                }
                DispatchSinglePoint(kPtrMove, candPt, batchModifiers, baseDev);
            }
        } else {
            DispatchSinglePoint(kPtrMove, curPt, batchModifiers, baseDev);
        }
    }

    // -------------------------------------------------------------------------
    // Window-Level PreviewKeyDown Spacebar Pan & Outer-UI Touch Guard (UI thread only)
    // -------------------------------------------------------------------------

    bool IsUiTouchGuardActiveNow() const {
        return uiBlockUiTouchWhileDrawing &&
            (pointerDown || middlePanning || toolPanning || toolRotating ||
             uiPenHoverActive || NowMs() < uiGuardCooldownUntilMs);
    }

    void RefreshUiTouchGuardCooldown() {
        uiGuardCooldownUntilMs = NowMs() + kUiTouchGuardCooldownMs;
    }

    bool IsElementInsideHost(winrt::Windows::Foundation::IInspectable const& obj) const {
        if (!obj || !host) return false;
        auto el = obj.try_as<xaml::DependencyObject>();
        auto hostEl = host.try_as<xaml::DependencyObject>();
        if (!el || !hostEl) return false;
        if (el == hostEl) return true;
        for (auto node = media::VisualTreeHelper::GetParent(el); node;
             node = media::VisualTreeHelper::GetParent(node)) {
            if (node == hostEl) return true;
        }
        return false;
    }

    bool IsScreenPointOnOuterUi(HWND msgHwnd, int screenX, int screenY) const {
        if (uiDisposed.load(std::memory_order_acquire)) return false;
        if (!IsUiTouchGuardActiveNow()) return false;
        try {
            if (!host || host.Visibility() != xaml::Visibility::Visible) return false;
            auto xr = host.XamlRoot();
            if (!xr) return false;
            auto rootEl = xr.Content().try_as<xaml::UIElement>();
            if (!rootEl) return false;

            HWND rootHwnd = msgHwnd ? ::GetAncestor(msgHwnd, GA_ROOT) : nullptr;
            if (!rootHwnd) {
                HWND ptHwnd = ::WindowFromPoint(POINT{screenX, screenY});
                if (ptHwnd) {
                    rootHwnd = ::GetAncestor(ptHwnd, GA_ROOT);
                }
            }
            if (!rootHwnd) {
                rootHwnd = ::GetActiveWindow();
            }

            double scale = xr.RasterizationScale();
            POINT clientPt{screenX, screenY};
            bool hasRootClient = (rootHwnd != nullptr && ::ScreenToClient(rootHwnd, &clientPt) != FALSE);
            if (hasRootClient && scale > 0.0) {
                float dipX = static_cast<float>(static_cast<double>(clientPt.x) / scale);
                float dipY = static_cast<float>(static_cast<double>(clientPt.y) / scale);
                winrt::Windows::Foundation::Point dipPt{dipX, dipY};

                // 1) Open popups (menus, flyouts, dropdowns) live outside xr.Content().
                auto popups = media::VisualTreeHelper::GetOpenPopupsForXamlRoot(xr);
                if (popups) {
                    for (auto const& popup : popups) {
                        auto child = popup.Child();
                        if (!child) continue;
                        auto popupHits = media::VisualTreeHelper::FindElementsInHostCoordinates(dipPt, child, false);
                        if (popupHits) {
                            auto it = popupHits.First();
                            if (it && it.HasCurrent() && !IsElementInsideHost(it.Current())) {
                                return true;
                            }
                        }
                    }
                }

                // 2) Main XAML tree: topmost hit element decides whether touch lands on
                //    outer UI (toolbar, sidebar, layer panel, floating HUD) vs canvas host.
                auto hits = media::VisualTreeHelper::FindElementsInHostCoordinates(dipPt, rootEl, false);
                if (hits) {
                    auto it = hits.First();
                    if (it && it.HasCurrent()) {
                        return !IsElementInsideHost(it.Current());
                    }
                }

                // 3) Empty-hit fallback: check host's bounding rect in root DIP space.
                auto xform = host.TransformToVisual(rootEl);
                auto topLeft = xform.TransformPoint(winrt::Windows::Foundation::Point{0.0f, 0.0f});
                double hw = host.ActualWidth();
                double hh = host.ActualHeight();
                if (hw > 0.0 && hh > 0.0) {
                    bool insideHost =
                        dipX >= topLeft.X && dipX <= (topLeft.X + static_cast<float>(hw)) &&
                        dipY >= topLeft.Y && dipY <= (topLeft.Y + static_cast<float>(hh));
                    return !insideHost;
                }
            } else if (hasRootClient) {
                double fallbackScale = (scale > 0.0) ? scale : 1.0;
                float dipX = static_cast<float>(static_cast<double>(clientPt.x) / fallbackScale);
                float dipY = static_cast<float>(static_cast<double>(clientPt.y) / fallbackScale);
                auto xform = host.TransformToVisual(rootEl);
                auto topLeft = xform.TransformPoint(winrt::Windows::Foundation::Point{0.0f, 0.0f});
                double hw = host.ActualWidth();
                double hh = host.ActualHeight();
                if (hw > 0.0 && hh > 0.0) {
                    bool insideHost =
                        dipX >= topLeft.X && dipX <= (topLeft.X + static_cast<float>(hw)) &&
                        dipY >= topLeft.Y && dipY <= (topLeft.Y + static_cast<float>(hh));
                    return !insideHost;
                }
            }
        } catch (winrt::hresult_error const&) {
        }
        return false;
    }

    using GetPointerTypeFn = BOOL (WINAPI*)(UINT32, DWORD*);

    static GetPointerTypeFn ResolveGetPointerType() {
        static GetPointerTypeFn fn = []() -> GetPointerTypeFn {
            HMODULE user32 = ::GetModuleHandleW(L"user32.dll");
            if (!user32) return nullptr;
            return reinterpret_cast<GetPointerTypeFn>(::GetProcAddress(user32, "GetPointerType"));
        }();
        return fn;
    }

    struct UiTouchHookThreadState {
        HHOOK hook = nullptr;
        std::vector<CanvasSurfaceState*> activeStates;
        std::vector<uint32_t> blockedTouchPointerIds;
    };

    static UiTouchHookThreadState& GetUiTouchHookThreadState() {
        thread_local UiTouchHookThreadState ts;
        return ts;
    }

    static LRESULT CALLBACK UiTouchGetMessageHookProc(int code, WPARAM wParam, LPARAM lParam) {
        auto& ts = GetUiTouchHookThreadState();
        if (code == HC_ACTION && wParam == PM_REMOVE && lParam != 0) {
            MSG* msg = reinterpret_cast<MSG*>(lParam);
            UINT m = msg->message;
            if (m == kWmPointerUpdate ||
                m == kWmPointerDown ||
                m == kWmPointerUp ||
                m == kWmPointerActivate ||
                m == kWmPointerCaptureChanged) {
                uint32_t pointerId = static_cast<uint32_t>(LOWORD(msg->wParam));
                auto getPointerType = ResolveGetPointerType();
                auto blockedIt = std::find(
                    ts.blockedTouchPointerIds.begin(),
                    ts.blockedTouchPointerIds.end(),
                    pointerId
                );
                if (blockedIt != ts.blockedTouchPointerIds.end()) {
                    DWORD ptType = kPtTouch;
                    bool knownNonTouch = (getPointerType != nullptr &&
                                          getPointerType(pointerId, &ptType) != FALSE &&
                                          ptType != kPtTouch);
                    if (knownNonTouch) {
                        ts.blockedTouchPointerIds.erase(blockedIt);
                    } else {
                        msg->message = WM_NULL;
                        if (m == kWmPointerUp || m == kWmPointerCaptureChanged) {
                            ts.blockedTouchPointerIds.erase(blockedIt);
                        }
                    }
                } else if ((m == kWmPointerDown || m == kWmPointerActivate) && getPointerType != nullptr) {
                    DWORD ptType = 0;
                    if (getPointerType(pointerId, &ptType) != FALSE && ptType == kPtTouch) {
                        int screenX = (m == kWmPointerActivate)
                            ? static_cast<int>(msg->pt.x)
                            : static_cast<int>(static_cast<short>(LOWORD(msg->lParam)));
                        int screenY = (m == kWmPointerActivate)
                            ? static_cast<int>(msg->pt.y)
                            : static_cast<int>(static_cast<short>(HIWORD(msg->lParam)));
                        bool shouldBlock = false;
                        std::vector<CanvasSurfaceState*> snapshot = ts.activeStates;
                        for (CanvasSurfaceState* st : snapshot) {
                            if (st && st->IsScreenPointOnOuterUi(msg->hwnd, screenX, screenY)) {
                                shouldBlock = true;
                                break;
                            }
                        }
                        if (shouldBlock) {
                            ts.blockedTouchPointerIds.push_back(pointerId);
                            msg->message = WM_NULL;
                        }
                    }
                }
            }
        }
        return ::CallNextHookEx(ts.hook, code, wParam, lParam);
    }

    void RegisterUiTouchHook() {
        auto& ts = GetUiTouchHookThreadState();
        if (std::find(ts.activeStates.begin(), ts.activeStates.end(), this) == ts.activeStates.end()) {
            ts.activeStates.push_back(this);
        }
        if (!ts.hook) {
            ts.hook = ::SetWindowsHookExW(
                WH_GETMESSAGE,
                &CanvasSurfaceState::UiTouchGetMessageHookProc,
                nullptr,
                ::GetCurrentThreadId()
            );
        }
        uiTouchHookRegistered = true;
        uiTouchHookThreadId = ::GetCurrentThreadId();
    }

    void UnregisterUiTouchHook() {
        if (!uiTouchHookRegistered) return;
        uiTouchHookRegistered = false;
        auto& ts = GetUiTouchHookThreadState();
        auto it = std::find(ts.activeStates.begin(), ts.activeStates.end(), this);
        if (it != ts.activeStates.end()) {
            ts.activeStates.erase(it);
        }
        if (ts.activeStates.empty()) {
            if (ts.hook) {
                ::UnhookWindowsHookEx(ts.hook);
                ts.hook = nullptr;
            }
            ts.blockedTouchPointerIds.clear();
        }
    }

    // -------------------------------------------------------------------------
    // Pure Finger Touch (`kDevTouch`) Multi-Touch & Single-Finger Double-Tap Undo
    // -------------------------------------------------------------------------

    static bool IsSingleTouchDoubleTapSkippedTool(std::wstring const& tool) {
        return tool == L"text" ||
               tool == L"curve_pen" ||
               tool == L"vector_pen" ||
               tool == L"perspective_pen" ||
               tool == L"selection";
    }

    static bool IsImmediateCommitTouchTool(std::wstring const& tool) {
        return tool == L"bucket" || tool == L"magic_wand";
    }

    static bool IsOverlayRevisionTouchTool(std::wstring const& tool) {
        return tool == L"selection_pen" || tool == L"magic_wand";
    }

    static bool IsNonUndoTouchTool(std::wstring const& tool) {
        return tool == L"hand" || tool == L"rotate" || tool == L"eyedropper";
    }

    ActiveTouchPoint* FindActiveTouch(uint32_t pointerId) {
        for (auto& tp : activeTouches) {
            if (tp.pointerId == pointerId) {
                return &tp;
            }
        }
        return nullptr;
    }

    bool RemoveActiveTouch(uint32_t pointerId) {
        for (auto it = activeTouches.begin(); it != activeTouches.end(); ++it) {
            if (it->pointerId == pointerId) {
                activeTouches.erase(it);
                return true;
            }
        }
        return false;
    }

    void ClearSingleTouchTapState(bool clearLastTap) {
        singleTouchTracking = false;
        singleTouchPointerId = 0;
        singleTouchStartMs = 0.0;
        singleTouchStartX = 0.0;
        singleTouchStartY = 0.0;
        singleTouchMaxTravel = 0.0;
        singleTouchEligible = false;
        singleTouchDispatchedStroke = false;
        singleTouchTouchDrawingAtDown = false;
        singleTouchToolAtDown.clear();
        singleTouchPixelRevBefore = 0;
        singleTouchOverlayRevBefore = 0;
        singleTouchPairedWithTap1 = false;
        if (clearLastTap) {
            hasLastSingleTouchTap = false;
            lastSingleTouchTapUpMs = 0.0;
            lastSingleTouchTapDownX = 0.0;
            lastSingleTouchTapDownY = 0.0;
            tap1CommittedUndo = false;
        }
    }

    void ResetMultiTouchState() {
        activeTouches.clear();
        multiTouchActive = false;
        multiTouchCanceled = false;
        multiTouchTapEligible = false;
        multiTouchTransformLocked = false;
        multiTouchEverReleasedFinger = false;
        multiTouchStartMs = 0.0;
        multiTouchMaxCount = 0;
        multiTouchMaxTravel = 0.0;
        multiTouchInitCx = 0.0;
        multiTouchInitCy = 0.0;
        multiTouchInitDist = 0.0;
        multiTouchInitAngle = 0.0;
        pinchHasPrev = false;
        pinchPrevCx = 0.0;
        pinchPrevCy = 0.0;
        pinchPrevDist = 0.0;
        pinchPrevAngle = 0.0;
    }

    void ResetAllTouchGestureState(bool flushIfMultiTouch) {
        bool wasMultiTouch = multiTouchActive;
        ResetMultiTouchState();
        ClearSingleTouchTapState(true);
        if (flushIfMultiTouch && wasMultiTouch) {
            misarin_bridge_gesture_at(kGesturePinchPanRotate, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            WakeRenderThread();
        }
    }

    void ReanchorPinchFromActiveTouches() {
        if (activeTouches.size() == 2) {
            auto const& p0 = activeTouches[0];
            auto const& p1 = activeTouches[1];
            pinchPrevCx = (p0.curX + p1.curX) * 0.5;
            pinchPrevCy = (p0.curY + p1.curY) * 0.5;
            pinchPrevDist = (std::max)(1.0, std::hypot(p1.curX - p0.curX, p1.curY - p0.curY));
            pinchPrevAngle = std::atan2(p1.curY - p0.curY, p1.curX - p0.curX);
            pinchHasPrev = true;
        } else {
            pinchHasPrev = false;
        }
    }

    void CancelInFlightTouchPointerForMultiTouch() {
        bool canceledSomething = false;
        if (pointerDown && activePointerDev == kDevTouch) {
            pointerDown = false;
            awaitingFirstMove = false;
            lastStrokeTs = 0;
            lastStrokePressure = 1.0;
            hasLastStrokePt = false;
            hasLastContactCanvasPos = false;
            activePointerId = 0;
            activePointerDev = kDevMouse;
            activePointerDeviceType = kDevMouse;
            {
                SrwGuard g(sharedLock);
                shared.pointerDown = false;
                shared.isSpraying = false;
                shared.hoverValid = false;
            }
            misarin_bridge_pointer_event(
                kPtrCancel, 0.0, 0.0, 0.0, 0.0, 0.0, kDevTouch, 0, NowMs()
            );
            canceledSomething = true;
        }
        if ((middlePanning || toolPanning || toolRotating) && activePointerDev == kDevTouch) {
            middlePanning = false;
            toolPanning = false;
            toolRotating = false;
            activePointerId = 0;
            activePointerDev = kDevMouse;
            canceledSomething = true;
        }
        if (canceledSomething) {
            uiHoverValid = false;
            RefreshUiTouchGuardCooldown();
            WakeRenderThread();
        }
    }

    void TriggerTouchUndo() {
        if (uiDisposed.load(std::memory_order_acquire)) return;
        if (onUndoAction) {
            auto cb = onUndoAction;
            cb();
        } else {
            misarin_bridge_gesture(kGestureTwoFingerTapUndo, 1.0, 0.0, 0.0, 0.0);
        }
        WakeRenderThread();
    }

    void TriggerTouchRedo() {
        if (uiDisposed.load(std::memory_order_acquire)) return;
        if (onRedoAction) {
            auto cb = onRedoAction;
            cb();
        } else {
            misarin_bridge_gesture(kGestureThreeFingerTapRedo, 1.0, 0.0, 0.0, 0.0);
        }
        WakeRenderThread();
    }

    void FinishMultiTouchGesture(double nowMs) {
        bool canceled = multiTouchCanceled;
        bool tapEligible = multiTouchTapEligible;
        bool transformLocked = multiTouchTransformLocked;
        double elapsed = nowMs - multiTouchStartMs;
        uint32_t maxCount = multiTouchMaxCount;
        double maxTravel = multiTouchMaxTravel;

        multiTouchActive = false;
        multiTouchCanceled = false;
        multiTouchTapEligible = false;
        multiTouchTransformLocked = false;
        multiTouchEverReleasedFinger = false;
        multiTouchStartMs = 0.0;
        multiTouchMaxCount = 0;
        multiTouchMaxTravel = 0.0;
        multiTouchInitCx = 0.0;
        multiTouchInitCy = 0.0;
        multiTouchInitDist = 0.0;
        multiTouchInitAngle = 0.0;
        pinchHasPrev = false;
        pinchPrevCx = 0.0;
        pinchPrevCy = 0.0;
        pinchPrevDist = 0.0;
        pinchPrevAngle = 0.0;

        RefreshUiTouchGuardCooldown();
        SyncNavOverlayHiddenToShared(false);

        if (!canceled && !transformLocked && tapEligible &&
            elapsed >= 0.0 && elapsed <= kMultiTouchTapMaxMs &&
            maxTravel <= kMultiTouchTapMaxTravelDip) {
            if (maxCount == 2u) {
                TriggerTouchUndo();
            } else if (maxCount >= 3u) {
                TriggerTouchRedo();
            }
        } else {
            if (transformLocked) {
                lastMultiTouchTransformEndMs = nowMs;
            }
            misarin_bridge_gesture_at(kGesturePinchPanRotate, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            WakeRenderThread();
        }
        UpdateCursor();
    }

    void SyncNavOverlayHiddenToShared(bool requestEndFlush) {
        {
            SrwGuard g(sharedLock);
            shared.navOverlayHidden =
                (spacePressed || middlePanning || toolPanning || toolRotating || multiTouchActive);
            if (requestEndFlush) {
                shared.pendingGestureEndFlush = true;
            }
            shared.renderDirty = true;
        }
        WakeAllConditionVariable(&wakeCv);
    }

    void AttachWindowKeyHooks() {
        DetachWindowKeyHooks();
        RegisterUiTouchHook();
        auto xr = host.XamlRoot();
        if (!xr) return;
        auto rootEl = xr.Content().try_as<xaml::UIElement>();
        if (!rootEl) return;
        keyRootWeak = winrt::make_weak(rootEl);

        std::weak_ptr<CanvasSurfaceState> weak = shared_from_this();
        previewKeyDownToken = rootEl.PreviewKeyDown(
            [weak](auto const&, xaml::Input::KeyRoutedEventArgs const& e) {
                auto s = weak.lock();
                if (!s || s->uiDisposed.load(std::memory_order_acquire)) return;
                if (e.Key() != winrt::Windows::System::VirtualKey::Space) return;
                if (HasCommandModifiersHeld()) return;
                if (s->HasOpenPopupOrDialog() || s->IsTextInputFocused()) return;
                if (!s->spacePressed) {
                    s->spacePressed = true;
                    s->UpdateCursor();
                    s->SyncNavOverlayHiddenToShared(false);
                }
                e.Handled(true);
            }
        );
        previewKeyUpToken = rootEl.PreviewKeyUp(
            [weak](auto const&, xaml::Input::KeyRoutedEventArgs const& e) {
                auto s = weak.lock();
                if (!s || s->uiDisposed.load(std::memory_order_acquire)) return;
                if (e.Key() != winrt::Windows::System::VirtualKey::Space) return;
                if (s->spacePressed || s->middlePanning) {
                    bool wasPanning = s->middlePanning;
                    s->spacePressed = false;
                    s->middlePanning = false;
                    s->UpdateCursor();
                    s->SyncNavOverlayHiddenToShared(wasPanning);
                    e.Handled(true);
                }
            }
        );
        // Layer 2 fallback: cancel direct manipulations / pointer captures if any Touch
        // PointerPressed still reaches a non-canvas UIElement via CoreInput while guarding.
        auto touchGuardHandler = xaml::Input::PointerEventHandler(
            [weak](winrt::Windows::Foundation::IInspectable const&, xaml::Input::PointerRoutedEventArgs const& e) {
                auto s = weak.lock();
                if (!s || s->uiDisposed.load(std::memory_order_acquire)) return;
                if (!s->IsUiTouchGuardActiveNow()) return;
                if (s->ResolveBaseDeviceType(e) != CanvasSurfaceState::kDevTouch) return;
                auto src = e.OriginalSource();
                if (s->IsElementInsideHost(src)) return;
                try {
                    for (auto node = src.try_as<xaml::DependencyObject>(); node;
                         node = media::VisualTreeHelper::GetParent(node)) {
                        if (auto uiEl = node.try_as<xaml::UIElement>()) {
                            uiEl.CancelDirectManipulations();
                            uiEl.ReleasePointerCaptures();
                        }
                    }
                } catch (winrt::hresult_error const&) {
                }
                e.Handled(true);
            }
        );
        rootPointerPressedHandler = winrt::box_value(touchGuardHandler);
        rootEl.AddHandler(xaml::UIElement::PointerPressedEvent(), rootPointerPressedHandler, true);
    }

    void DetachWindowKeyHooks() {
        UnregisterUiTouchHook();
        if (auto rootEl = keyRootWeak.get()) {
            if (previewKeyDownToken.value) {
                rootEl.PreviewKeyDown(previewKeyDownToken);
            }
            if (previewKeyUpToken.value) {
                rootEl.PreviewKeyUp(previewKeyUpToken);
            }
            if (rootPointerPressedHandler) {
                rootEl.RemoveHandler(xaml::UIElement::PointerPressedEvent(), rootPointerPressedHandler);
            }
        }
        previewKeyDownToken = {};
        previewKeyUpToken = {};
        rootPointerPressedHandler = nullptr;
        keyRootWeak = nullptr;
    }

    void DetachAllOnUnloaded() {
        misarin_wintab_detach(wintab);
        wintab = nullptr;
        wintabStroke = false;
        bool wasPointerDown = pointerDown;
        uint32_t devType = activePointerDeviceType;
        bool shouldCommitFreehand =
            wasPointerDown &&
            misarin_bridge_is_freehand_stroke_active() != 0 &&
            hasLastContactCanvasPos;
        double endX = lastContactCanvasX;
        double endY = lastContactCanvasY;
        bool wasCursorHidden = uiCursorHidden
#if BERN_WINUI
            || lastAppliedCursorShape == kCursorShapeHidden
#endif
            ;
        spacePressed = false;
        middlePanning = false;
        toolPanning = false;
        toolRotating = false;
        pointerDown = false;
        lastStrokeTs = 0;
        lastStrokePressure = 1.0;
        hasLastStrokePt = false;
        hasLastContactCanvasPos = false;
        uiPenHoverActive = false;
        uiGuardCooldownUntilMs = 0.0;
        activePointerDev = kDevMouse;
        activePointerDeviceType = kDevMouse;
        uiHoverValid = false;
        uiCursorHidden = false;
        ResetAllTouchGestureState(false);
        UnregisterHiddenCursorProbe();
        {
            SrwGuard g(sharedLock);
            shared.pointerDown = false;
            shared.isSpraying = false;
            shared.hoverValid = false;
        }
        if (wasPointerDown) {
            if (shouldCommitFreehand) {
                misarin_bridge_pointer_event(
                    kPtrUp, endX, endY, 0.0, 0.0, 0.0, devType, 0, NowMs()
                );
            } else {
                misarin_bridge_pointer_event(
                    kPtrCancel, 0.0, 0.0, 0.0, 0.0, 0.0, devType, 0, NowMs()
                );
            }
        }
        if (wasCursorHidden) {
#if BERN_WINUI
            lastAppliedCursorShape = static_cast<int>(winrt::Microsoft::UI::Input::InputSystemCursorShape::Arrow);
            ApplyWinUiCursor(
                winrt::Microsoft::UI::Input::InputSystemCursor::Create(
                    winrt::Microsoft::UI::Input::InputSystemCursorShape::Arrow
                )
            );
#endif
            ::SetCursor(::LoadCursorW(nullptr, IDC_ARROW));
        }
#if BERN_WINUI
        hiddenInputCursor = nullptr;
#endif
        imeComposing = false;
        uiLastTextSessionActive = false;
        uiLastTextSessionSeq = 0;
        lastSentPreeditUtf8.clear();
        ClearImeProxyBufferUi();
        if (imeProxy) {
            imeProxy.Visibility(xaml::Visibility::Collapsed);
        }
        if (frameToken.value) {
            media::CompositionTarget::Rendering(frameToken);
            frameToken = {};
        }
        misarin_bridge_reset_frame_clock();
        DetachWindowKeyHooks();
        StopRenderThread(true);
    }
};

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const& theme) {
    auto state = std::make_shared<CanvasSurfaceState>();
    state->selfWeak = state;
    state->onUndoAction = actions.undo;
    state->onRedoAction = actions.redo;

    state->host.IsTabStop(true);
    state->host.UseSystemFocusVisuals(false);
    state->host.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->host.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->host.HorizontalContentAlignment(xaml::HorizontalAlignment::Stretch);
    state->host.VerticalContentAlignment(xaml::VerticalAlignment::Stretch);

    state->panel.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->panel.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    // WinUI 3 forbids setting Background directly on SwapChainPanel (throws E_INVALIDARG).
    // A full-bleed transparent child Border guarantees 100% hit-test delivery.
    state->hitLayer = controls::Border();
    state->hitLayer.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->hitLayer.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->hitLayer.Background(media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));
    state->panel.Children().Append(state->hitLayer);

    // Hidden 2x20 transparent TextBox proxy inside a pass-through Canvas overlay.
    // Anchored dynamically to the live canvas caret DIP position so native Windows IME
    // (Microsoft Pinyin / Japanese / Korean / Emoji picker) candidate windows track
    // the canvas caret accurately while staying completely invisible and non-hit-testable.
    state->imeCanvas.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->imeCanvas.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->imeCanvas.Background(nullptr);

    state->imeProxy.Width(2.0);
    state->imeProxy.Height(20.0);
    state->imeProxy.MinWidth(0.0);
    state->imeProxy.MinHeight(0.0);
    state->imeProxy.Padding(xaml::Thickness{0.0, 0.0, 0.0, 0.0});
    state->imeProxy.BorderThickness(xaml::Thickness{0.0, 0.0, 0.0, 0.0});
    state->imeProxy.Opacity(0.0);
    state->imeProxy.IsHitTestVisible(false);
    state->imeProxy.IsTabStop(true);
    state->imeProxy.UseSystemFocusVisuals(false);
    state->imeProxy.AcceptsReturn(true);
    state->imeProxy.IsSpellCheckEnabled(false);
    state->imeProxy.IsTextPredictionEnabled(false);
    state->imeProxy.Visibility(xaml::Visibility::Collapsed);
    controls::Canvas::SetLeft(state->imeProxy, 0.0);
    controls::Canvas::SetTop(state->imeProxy, 0.0);
    state->imeCanvas.Children().Append(state->imeProxy);
    state->panel.Children().Append(state->imeCanvas);

    state->imeProxy.PreviewKeyDown([state](auto const&, xaml::Input::KeyRoutedEventArgs const& e) {
        if (state->HandleTextPreviewKeyDown(e)) {
            e.Handled(true);
        }
    });

    state->imeProxy.TextCompositionStarted([state](auto const&, auto const&) {
        if (state->suppressImeProxyEvents || misarin_bridge_text_is_editing() == 0) return;
        state->imeComposing = true;
    });

    state->imeProxy.TextCompositionChanged([state](auto const&, auto const& e) {
        if (state->suppressImeProxyEvents || misarin_bridge_text_is_editing() == 0) return;
        state->imeComposing = true;
        state->SyncImeProxyPreedit(e.StartIndex(), e.Length());
    });

    state->imeProxy.TextCompositionEnded([state](auto const&, auto const&) {
        if (state->suppressImeProxyEvents) return;
        state->imeComposing = false;
        state->CommitImeProxyBuffer(true);
    });

    state->imeProxy.TextChanged([state](auto const&, auto const&) {
        if (state->suppressImeProxyEvents) return;
        if (misarin_bridge_text_is_editing() == 0) {
            state->imeComposing = false;
            state->ClearImeProxyBufferUi();
            return;
        }
        if (state->imeComposing) {
            state->SyncImeProxyPreedit(-1, -1);
        } else {
            state->CommitImeProxyBuffer(false);
        }
    });

    state->imeProxy.Paste([state](auto const&, auto const& e) {
        e.Handled(true);
        if (misarin_bridge_text_is_editing() != 0) {
            CanvasSurfaceState::PasteFromClipboardAsync(state);
        }
    });

    state->imeProxy.LostFocus([state](auto const&, auto const&) {
        if (state->imeComposing || !state->lastSentPreeditUtf8.empty()) {
            state->imeComposing = false;
            state->lastSentPreeditUtf8.clear();
            state->ClearImeProxyBufferUi();
            if (misarin_bridge_text_is_editing() != 0 && misarin_bridge_text_clear_preedit() != 0) {
                state->WakeRenderThread();
            }
        }
    });

    state->host.Content(state->panel);

    // UI thread never touches D3D/D2D or Present: only updates shared scalars & wakes render thread!
    state->panel.SizeChanged([state](auto const&, xaml::SizeChangedEventArgs const& e) {
        auto sz = e.NewSize();
        state->uiCachedPanelWidth = static_cast<double>(sz.Width);
        state->uiCachedPanelHeight = static_cast<double>(sz.Height);
        float sx = (std::max)(0.5f, state->panel.CompositionScaleX());
        float sy = (std::max)(0.5f, state->panel.CompositionScaleY());
        {
            CanvasSurfaceState::SrwGuard g(state->sharedLock);
            state->shared.panelWidth = static_cast<double>(sz.Width);
            state->shared.panelHeight = static_cast<double>(sz.Height);
            state->shared.scaleX = sx;
            state->shared.scaleY = sy;
            state->shared.pendingAutoFit = true;
            state->shared.renderDirty = true;
        }
        WakeAllConditionVariable(&state->wakeCv);
    });

    state->panel.CompositionScaleChanged([state](auto const&, auto const&) {
        state->RefreshPanelMetricsOnUi(false);
    });

#if BERN_WINUI && BERN_FIRST_FRAME
    // A pane discarded between Loading and Loaded may never get Unloaded.
    if (Reactive::current) {
        Reactive::OnImmediateCleanup([weak = state->selfWeak] {
            if (auto canvas = weak.lock()) {
                canvas->retired = true;
                if (canvas->renderThread.joinable()) canvas->StopRenderThread(false);
            }
        });
    }
#endif
    state->host.Loading([state](auto const&, auto const&) {
        if (!state->retired) state->StartRenderThread();
    });

    state->host.Loaded([state](auto const&, auto const&) {
        if (state->retired) return;
        state->RefreshPanelMetricsOnUi(true);
        state->AttachPendingChainOnUi();
        state->AttachWindowKeyHooks();
        if (!state->wintab) {
            state->wintab = misarin_wintab_attach(
                WindowManager::PrimaryHwnd(), state.get(), &CanvasSurfaceState::OnWintab);
        }
        if (!state->frameToken.value) {
            misarin_bridge_reset_frame_clock();
            state->frameToken = media::CompositionTarget::Rendering(
                [weak = state->selfWeak](auto&&, auto&&) {
                    if (auto self = weak.lock()) {
                        if (self->host.Visibility() != xaml::Visibility::Visible) {
                            misarin_bridge_reset_frame_clock();
                            return;
                        }
                        self->AttachPendingChainOnUi();
                        auto fps = misarin_bridge_frame_tick(CanvasSurfaceState::NowMs());
                        self->displayedFpsX10.store(fps, std::memory_order_relaxed);
                    }
                });
        }
        state->StartRenderThread();
        if (misarin_bridge_text_is_editing() != 0) {
            state->SyncTextImeFocusAndPositionOnUi(true);
        } else if (!state->HasOpenPopupOrDialog() && !state->IsTextInputFocused()) {
            state->host.Focus(xaml::FocusState::Programmatic);
        }
        state->WakeRenderThread();
    });

    state->host.Unloaded([state](auto const&, auto const&) {
        state->DetachAllOnUnloaded();
    });

    state->host.LostFocus([state](auto const&, auto const&) {
        bool wasPointerDown = state->pointerDown;
        bool wasCursorHidden = state->uiCursorHidden;
        uint32_t devType = state->activePointerDeviceType;
        bool shouldCommitFreehand =
            wasPointerDown &&
            misarin_bridge_is_freehand_stroke_active() != 0 &&
            state->hasLastContactCanvasPos;
        double endX = state->lastContactCanvasX;
        double endY = state->lastContactCanvasY;
        bool hadActiveState = state->spacePressed || state->middlePanning ||
                              state->toolPanning || state->toolRotating ||
                              state->multiTouchActive || !state->activeTouches.empty() ||
                              state->uiHoverValid || wasPointerDown || wasCursorHidden;
        state->spacePressed = false;
        state->middlePanning = false;
        state->toolPanning = false;
        state->toolRotating = false;
        state->uiHoverValid = false;
        state->pointerDown = false;
        state->uiCursorHidden = false;
        state->ResetAllTouchGestureState(true);
        state->UnregisterHiddenCursorProbe();
        state->hasLastContactCanvasPos = false;
        {
            CanvasSurfaceState::SrwGuard g(state->sharedLock);
            state->shared.hoverValid = false;
            state->shared.pointerDown = false;
            state->shared.isSpraying = false;
        }
        if (wasPointerDown) {
            if (shouldCommitFreehand) {
                misarin_bridge_pointer_event(
                    CanvasSurfaceState::kPtrUp, endX, endY, 0.0, 0.0, 0.0, devType, 0, CanvasSurfaceState::NowMs()
                );
            } else {
                misarin_bridge_pointer_event(
                    CanvasSurfaceState::kPtrCancel, 0.0, 0.0, 0.0, 0.0, 0.0, devType, 0, CanvasSurfaceState::NowMs()
                );
            }
        }
        if (hadActiveState) {
            state->SyncNavOverlayHiddenToShared(false);
            state->UpdateCursor();
            if (wasCursorHidden) {
                ::SetCursor(::LoadCursorW(nullptr, IDC_ARROW));
            }
        }
    });

    state->panel.PointerEntered([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->uiModalOpen || state->HasOpenPopupOrDialog()) {
            state->uiHoverValid = false;
            state->UpdateCursor();
            return;
        }
        if (state->ResolveBaseDeviceType(e) == CanvasSurfaceState::kDevStylus) {
            state->uiPenHoverActive = true;
        }
        auto pos = e.GetCurrentPoint(state->panel).Position();
        state->uiHoverValid = state->IsPointInPaintAreaUi(pos.X, pos.Y);
        state->uiHoverViewX = pos.X;
        state->uiHoverViewY = pos.Y;
        state->UpdateCursor();
    });

    state->panel.PointerPressed([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        uint32_t baseDev = state->ResolveBaseDeviceType(e);
        if (state->wintab && baseDev != CanvasSurfaceState::kDevTouch) {
            // The driver queue can already hold pressure even when Windows
            // delivers WM_POINTERDOWN before the corresponding WT_PACKET.
            auto previousUp = state->wintabUpTime;
            misarin_wintab_drain(state->wintab);
            auto pt = e.GetCurrentPoint(state->panel);
            auto pos = pt.Position();
            // A complete tap may already have arrived. Don't discard a real
            // mouse click just because it landed near the preceding pen tap.
            bool pen = baseDev == CanvasSurfaceState::kDevStylus ||
                CanvasSurfaceState::IsPenMessage() || state->wintabUpTime != previousUp;
            bool duplicateTap = pen && state->wintabUpTime &&
                ::GetTickCount64() - state->wintabUpTime < 32 &&
                !pt.Properties().IsRightButtonPressed() && !pt.Properties().IsMiddleButtonPressed() &&
                std::fabs(pos.X - state->wintabStartX) < 6.0 &&
                std::fabs(pos.Y - state->wintabStartY) < 6.0;
            if (state->wintabStroke || duplicateTap) {
                state->wintabUpTime = 0;
                e.Handled(true);
                return;
            }
        }
        if (baseDev == CanvasSurfaceState::kDevStylus) {
            state->uiPenHoverActive = true;
        }
        if (baseDev != CanvasSurfaceState::kDevTouch) {
            state->ClearSingleTouchTapState(true);
        }

        std::wstring activeToolSnapshot;
        double currentRotDeg = 0.0;
        {
            CanvasSurfaceState::SrwGuard g(state->sharedLock);
            activeToolSnapshot = state->shared.uiActiveTool;
            currentRotDeg = state->shared.uiRotationDeg;
        }

        // Guard against stray palm/finger touch hijacking activePointerId / CapturePointer
        // while stylus/mouse is active or while stylus is hovering.
        if (baseDev == CanvasSurfaceState::kDevTouch) {
            bool hasActiveNonTouch =
                (state->pointerDown || state->middlePanning || state->toolPanning || state->toolRotating) &&
                state->activePointerDev != CanvasSurfaceState::kDevTouch;
            bool blockedByPenHover = state->uiBlockUiTouchWhileDrawing && state->uiPenHoverActive;
            if (hasActiveNonTouch || blockedByPenHover) {
                e.Handled(true);
                return;
            }
        }

        if (!state->HasOpenPopupOrDialog() && !state->IsTextInputFocused()) {
            state->host.Focus(xaml::FocusState::Programmatic);
        }
        auto pt = e.GetCurrentPoint(state->panel);
        auto pos = pt.Position();

        // Ultra-fast 72-byte POD viewport sync (0 JSON!) before mapping input coordinates.
        state->SyncUiViewportFromBridgeFast();
        double r = state->UiEffectiveRulerSize();
        bool inPaintArea = (pos.X >= r && pos.Y >= r);

        if (baseDev == CanvasSurfaceState::kDevTouch) {
            if (!inPaintArea && state->activeTouches.empty() && !state->multiTouchActive) {
                state->ClearSingleTouchTapState(true);
                return;
            }

            uint32_t pid = e.Pointer().PointerId();
            double nowMs = CanvasSurfaceState::NowMs();
            if (auto* existing = state->FindActiveTouch(pid)) {
                existing->startX = pos.X;
                existing->startY = pos.Y;
                existing->curX = pos.X;
                existing->curY = pos.Y;
            } else {
                state->activeTouches.push_back(CanvasSurfaceState::ActiveTouchPoint{
                    pid,
                    static_cast<double>(pos.X),
                    static_cast<double>(pos.Y),
                    static_cast<double>(pos.X),
                    static_cast<double>(pos.Y),
                    nowMs
                });
            }

            // 2+ fingers down -> cancel any in-flight single-finger stroke, enter multi-touch
            // pinch/pan/rotate + 2-finger tap undo / 3-finger tap redo mode.
            if (state->activeTouches.size() >= 2 || state->multiTouchActive) {
                state->panel.CapturePointer(e.Pointer());
                uint32_t curCount = static_cast<uint32_t>(state->activeTouches.size());
                if (!state->multiTouchActive) {
                    state->CancelInFlightTouchPointerForMultiTouch();
                    state->ClearSingleTouchTapState(true);
                    state->multiTouchActive = true;
                    state->multiTouchCanceled = false;
                    state->multiTouchEverReleasedFinger = false;
                    double earliestDown = nowMs;
                    state->multiTouchMaxTravel = 0.0;
                    for (auto const& tp : state->activeTouches) {
                        if (tp.downMs > 0.0 && tp.downMs < earliestDown) {
                            earliestDown = tp.downMs;
                        }
                        double travel = std::hypot(tp.curX - tp.startX, tp.curY - tp.startY);
                        if (travel > state->multiTouchMaxTravel) {
                            state->multiTouchMaxTravel = travel;
                        }
                    }
                    state->multiTouchStartMs = earliestDown;
                    state->multiTouchMaxCount = curCount;
                    double staggerMs = nowMs - earliestDown;
                    state->multiTouchTapEligible =
                        staggerMs >= 0.0 &&
                        staggerMs <= CanvasSurfaceState::kMultiTouchTapMaxStaggerMs &&
                        state->multiTouchMaxTravel <= CanvasSurfaceState::kMultiTouchTapMaxTravelDip;
                    state->multiTouchTransformLocked = !state->multiTouchTapEligible;
                    state->ReanchorPinchFromActiveTouches();
                    if (state->pinchHasPrev) {
                        state->multiTouchInitCx = state->pinchPrevCx;
                        state->multiTouchInitCy = state->pinchPrevCy;
                        state->multiTouchInitDist = state->pinchPrevDist;
                        state->multiTouchInitAngle = state->pinchPrevAngle;
                    }
                    state->SyncNavOverlayHiddenToShared(false);
                } else {
                    if (state->multiTouchEverReleasedFinger) {
                        state->multiTouchTapEligible = false;
                        state->multiTouchTransformLocked = true;
                    } else if ((nowMs - state->multiTouchStartMs) >
                               CanvasSurfaceState::kMultiTouchTapMaxStaggerMs) {
                        state->multiTouchTapEligible = false;
                    }
                    if (curCount > state->multiTouchMaxCount) {
                        state->multiTouchMaxCount = curCount;
                    }
                    state->ReanchorPinchFromActiveTouches();
                    if (!state->multiTouchTransformLocked && state->pinchHasPrev &&
                        state->multiTouchInitDist <= 0.0) {
                        state->multiTouchInitCx = state->pinchPrevCx;
                        state->multiTouchInitCy = state->pinchPrevCy;
                        state->multiTouchInitDist = state->pinchPrevDist;
                        state->multiTouchInitAngle = state->pinchPrevAngle;
                    }
                }
                state->UpdateCursor();
                e.Handled(true);
                return;
            }

            // Single finger touch down: track for single-finger double-tap undo (even when
            // touch drawing is off so finger double-tap undo & 2nd-finger upgrade both work).
            bool textEditing = (misarin_bridge_text_is_editing() != 0);
            bool inPostTransformCooldown =
                (nowMs - state->lastMultiTouchTransformEndMs) <
                CanvasSurfaceState::kPostMultiTouchTransformCooldownMs;
            bool eligible = inPaintArea && !textEditing && !state->spacePressed && !inPostTransformCooldown;
            if (eligible && state->uiTouchDrawingEnabled &&
                CanvasSurfaceState::IsSingleTouchDoubleTapSkippedTool(activeToolSnapshot)) {
                eligible = false;
            }

            bool paired = false;
            if (eligible && state->hasLastSingleTouchTap) {
                double gapMs = nowMs - state->lastSingleTouchTapUpMs;
                double distDip = std::hypot(
                    static_cast<double>(pos.X) - state->lastSingleTouchTapDownX,
                    static_cast<double>(pos.Y) - state->lastSingleTouchTapDownY
                );
                if (gapMs >= 0.0 && gapMs <= CanvasSurfaceState::kSingleDoubleTapGapMaxMs &&
                    distDip <= CanvasSurfaceState::kSingleDoubleTapDistMaxDip) {
                    paired = true;
                } else {
                    state->hasLastSingleTouchTap = false;
                    state->tap1CommittedUndo = false;
                }
            } else if (!eligible) {
                state->hasLastSingleTouchTap = false;
                state->tap1CommittedUndo = false;
            }

            state->singleTouchTracking = true;
            state->singleTouchPointerId = pid;
            state->singleTouchStartMs = nowMs;
            state->singleTouchStartX = pos.X;
            state->singleTouchStartY = pos.Y;
            state->singleTouchMaxTravel = 0.0;
            state->singleTouchEligible = eligible;
            state->singleTouchDispatchedStroke = false;
            state->singleTouchTouchDrawingAtDown = state->uiTouchDrawingEnabled;
            state->singleTouchToolAtDown = activeToolSnapshot;
            state->singleTouchPairedWithTap1 = paired;
            state->singleTouchPixelRevBefore = misarin_bridge_pixel_revision();
            state->singleTouchOverlayRevBefore = misarin_bridge_overlay_revision();

            // When touch drawing is disabled (except hand/rotate tools), do not start drawing,
            // but capture the pointer so single-finger double-tap undo and 2nd-finger multi-touch work.
            if (!state->uiTouchDrawingEnabled && !state->spacePressed &&
                activeToolSnapshot != L"hand" && activeToolSnapshot != L"rotate") {
                state->panel.CapturePointer(e.Pointer());
                e.Handled(true);
                return;
            }
        } else if (!inPaintArea) {
            return;
        }

        auto pprops = pt.Properties();
        if (pprops.IsMiddleButtonPressed() || state->spacePressed) {
            state->middlePanning = true;
            state->activePointerId = e.Pointer().PointerId();
            state->activePointerDev = baseDev;
            state->lastPanX = pos.X;
            state->lastPanY = pos.Y;
            state->panel.CapturePointer(e.Pointer());
            state->UpdateCursor();
            state->SyncNavOverlayHiddenToShared(false);
            e.Handled(true);
            return;
        }
        if (!pprops.IsRightButtonPressed() && activeToolSnapshot == L"hand") {
            state->toolPanning = true;
            state->activePointerId = e.Pointer().PointerId();
            state->activePointerDev = baseDev;
            state->lastPanX = pos.X;
            state->lastPanY = pos.Y;
            state->panel.CapturePointer(e.Pointer());
            state->UpdateCursor();
            state->SyncNavOverlayHiddenToShared(false);
            e.Handled(true);
            return;
        }
        if (!pprops.IsRightButtonPressed() && activeToolSnapshot == L"rotate") {
            state->toolRotating = true;
            state->activePointerId = e.Pointer().PointerId();
            state->activePointerDev = baseDev;
            state->lastPanX = pos.X;
            state->lastPanY = pos.Y;
            state->rotateStartDeg = currentRotDeg;
            state->rotateTrackedDeg = currentRotDeg;
            state->rotateDragAccumRad = 0.0;
            state->panel.CapturePointer(e.Pointer());
            state->UpdateCursor();
            state->SyncNavOverlayHiddenToShared(false);
            e.Handled(true);
            return;
        }

        state->lastStrokeTs = 0;
        state->hasLastStrokePt = false;
        state->hasLastContactCanvasPos = false;

        // Multi-click detection (double-click = word, triple-click = line/column, quad-click = select all)
        // during active canvas text editing.
        if (pprops.IsLeftButtonPressed() && !pprops.IsRightButtonPressed() && !pprops.IsMiddleButtonPressed()) {
            double clickNowMs = CanvasSurfaceState::NowMs();
            UINT sysDblMs = GetDoubleClickTime();
            double dblWindowMs = sysDblMs > 0 ? static_cast<double>(sysDblMs) : 500.0;
            bool sameSpot =
                std::fabs(static_cast<double>(pos.X) - state->lastLeftClickViewX) <= 6.0 &&
                std::fabs(static_cast<double>(pos.Y) - state->lastLeftClickViewY) <= 6.0;
            if (state->leftClickCount > 0 &&
                (clickNowMs - state->lastLeftClickMs) <= dblWindowMs &&
                sameSpot) {
                state->leftClickCount = (state->leftClickCount >= 4u) ? 4u : (state->leftClickCount + 1u);
            } else {
                state->leftClickCount = 1u;
            }
            state->lastLeftClickMs = clickNowMs;
            state->lastLeftClickViewX = pos.X;
            state->lastLeftClickViewY = pos.Y;

            if (misarin_bridge_text_is_editing() != 0 && state->leftClickCount >= 2u) {
                double cx = 0.0, cy = 0.0;
                state->UiViewToCanvas(pos.X, pos.Y, cx, cy);
                uint32_t mods = state->CurrentModifiers();
                if (misarin_bridge_text_pointer_click(cx, cy, state->leftClickCount, mods) != 0) {
                    state->WakeRenderThread();
                }
                state->SyncTextImeFocusAndPositionOnUi(true);
                state->UpdateCursor();
                e.Handled(true);
                return;
            }
        } else {
            state->leftClickCount = 0;
        }

        state->pointerDown = true;
        state->activePointerId = e.Pointer().PointerId();
        state->activePointerDev = baseDev;
        state->activePointerDeviceType =
            (baseDev == CanvasSurfaceState::kDevStylus && pprops.IsEraser())
                ? CanvasSurfaceState::kDevStylusEraser
                : baseDev;
        state->hasLastContactCanvasPos = false;
        {
            CanvasSurfaceState::SrwGuard g(state->sharedLock);
            state->shared.pointerDown = true;
            state->shared.isSpraying = (activeToolSnapshot == L"spray" || activeToolSnapshot == L"scatter");
        }
        state->panel.CapturePointer(e.Pointer());
        if (baseDev == CanvasSurfaceState::kDevTouch &&
            state->singleTouchTracking &&
            state->singleTouchPointerId == e.Pointer().PointerId()) {
            state->singleTouchDispatchedStroke = true;
        }
        state->DispatchSinglePoint(CanvasSurfaceState::kPtrDown, e, pt);
        if (misarin_bridge_text_is_editing() != 0) {
            state->SyncTextImeFocusAndPositionOnUi(true);
        }
        state->UpdateCursor();
        e.Handled(true);
    });

    state->panel.PointerMoved([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->wintabStroke) {
            e.Handled(true);
            return;
        }
        uint32_t baseDev = state->ResolveBaseDeviceType(e);
        if (baseDev == CanvasSurfaceState::kDevStylus) {
            state->uiPenHoverActive = true;
        }
        auto pt = e.GetCurrentPoint(state->panel);
        if (baseDev == CanvasSurfaceState::kDevTouch) {
            uint32_t pid = e.Pointer().PointerId();
            if (auto* tp = state->FindActiveTouch(pid)) {
                auto pos = pt.Position();
                tp->curX = pos.X;
                tp->curY = pos.Y;
                double fingerTravel = std::hypot(tp->curX - tp->startX, tp->curY - tp->startY);
                if (state->multiTouchActive) {
                    if (fingerTravel > state->multiTouchMaxTravel) {
                        state->multiTouchMaxTravel = fingerTravel;
                    }
                    if (state->multiTouchMaxTravel > CanvasSurfaceState::kMultiTouchTapMaxTravelDip) {
                        state->multiTouchTapEligible = false;
                    }
                    if (state->activeTouches.size() == 2) {
                        auto const& p0 = state->activeTouches[0];
                        auto const& p1 = state->activeTouches[1];
                        double cx = (p0.curX + p1.curX) * 0.5;
                        double cy = (p0.curY + p1.curY) * 0.5;
                        double dist = (std::max)(1.0, std::hypot(p1.curX - p0.curX, p1.curY - p0.curY));
                        double angle = std::atan2(p1.curY - p0.curY, p1.curX - p0.curX);

                        if (!state->pinchHasPrev) {
                            state->pinchPrevCx = cx;
                            state->pinchPrevCy = cy;
                            state->pinchPrevDist = dist;
                            state->pinchPrevAngle = angle;
                            state->pinchHasPrev = true;
                            if (state->multiTouchInitDist <= 0.0) {
                                state->multiTouchInitCx = cx;
                                state->multiTouchInitCy = cy;
                                state->multiTouchInitDist = dist;
                                state->multiTouchInitAngle = angle;
                            }
                        } else {
                            if (!state->multiTouchTransformLocked) {
                                double centroidDist = std::hypot(
                                    cx - state->multiTouchInitCx,
                                    cy - state->multiTouchInitCy
                                );
                                double spanDelta = std::fabs(dist - state->multiTouchInitDist);
                                double scaleRatio =
                                    state->multiTouchInitDist >= CanvasSurfaceState::kMultiTouchTapMinScaleSpanDip
                                        ? (std::max)(
                                              dist / state->multiTouchInitDist,
                                              state->multiTouchInitDist / (std::max)(1.0, dist)
                                          )
                                        : 1.0;
                                double rotDelta = angle - state->multiTouchInitAngle;
                                while (rotDelta > CanvasSurfaceState::kPi) rotDelta -= 2.0 * CanvasSurfaceState::kPi;
                                while (rotDelta < -CanvasSurfaceState::kPi) rotDelta += 2.0 * CanvasSurfaceState::kPi;
                                double elapsed = CanvasSurfaceState::NowMs() - state->multiTouchStartMs;
                                if (!state->multiTouchTapEligible ||
                                    state->multiTouchMaxTravel > CanvasSurfaceState::kMultiTouchTapMaxTravelDip ||
                                    centroidDist > CanvasSurfaceState::kMultiTouchTapMaxCentroidDip ||
                                    spanDelta > CanvasSurfaceState::kMultiTouchTapMaxSpanDeltaDip ||
                                    scaleRatio > (1.0 + CanvasSurfaceState::kMultiTouchTapMaxScaleDelta) ||
                                    std::fabs(rotDelta) > CanvasSurfaceState::kMultiTouchTapMaxRotationRad ||
                                    elapsed > CanvasSurfaceState::kMultiTouchTapMaxMs) {
                                    state->multiTouchTransformLocked = true;
                                    state->multiTouchTapEligible = false;
                                }
                            }
                            if (state->multiTouchTransformLocked) {
                                double panDx = cx - state->pinchPrevCx;
                                double panDy = cy - state->pinchPrevCy;
                                double scale = (std::clamp)(
                                    dist / (std::max)(1.0, state->pinchPrevDist), 0.25, 4.0
                                );
                                double dAngle = angle - state->pinchPrevAngle;
                                while (dAngle > CanvasSurfaceState::kPi) dAngle -= 2.0 * CanvasSurfaceState::kPi;
                                while (dAngle < -CanvasSurfaceState::kPi) dAngle += 2.0 * CanvasSurfaceState::kPi;

                                state->pinchPrevCx = cx;
                                state->pinchPrevCy = cy;
                                state->pinchPrevDist = dist;
                                state->pinchPrevAngle = angle;

                                double vw = state->uiCachedPanelWidth;
                                double vh = state->uiCachedPanelHeight;
                                if (vw < 1.0 || vh < 1.0) {
                                    vw = state->panel.ActualWidth();
                                    vh = state->panel.ActualHeight();
                                    if (vw > 0.0) state->uiCachedPanelWidth = vw;
                                    if (vh > 0.0) state->uiCachedPanelHeight = vh;
                                }
                                double r = state->UiEffectiveRulerSize();
                                double paintW = (std::max)(1.0, vw - r);
                                double paintH = (std::max)(1.0, vh - r);
                                double focalDx = cx - (r + paintW * 0.5);
                                double focalDy = cy - (r + paintH * 0.5);

                                if (std::fabs(scale - 1.0) > 1e-4 || std::fabs(dAngle) > 1e-4 ||
                                    std::fabs(panDx) > 1e-4 || std::fabs(panDy) > 1e-4) {
                                    misarin_bridge_gesture_at(
                                        CanvasSurfaceState::kGesturePinchPanRotate,
                                        scale, dAngle, panDx, panDy, focalDx, focalDy
                                    );
                                    state->WakeRenderThread();
                                }
                            }
                        }
                    }
                    e.Handled(true);
                    return;
                }
                if (state->singleTouchTracking && state->singleTouchPointerId == pid) {
                    if (fingerTravel > state->singleTouchMaxTravel) {
                        state->singleTouchMaxTravel = fingerTravel;
                    }
                }
                if (!state->pointerDown && !state->middlePanning &&
                    !state->toolPanning && !state->toolRotating) {
                    e.Handled(true);
                    return;
                }
            } else if (state->multiTouchActive) {
                e.Handled(true);
                return;
            }
        }
        if ((state->middlePanning || state->toolPanning) && e.Pointer().PointerId() == state->activePointerId) {
            // Zero-JSON, zero-Core-Mutex panning: only accumulate delta and wake 240Hz render thread!
            auto pos = pt.Position();
            double dx = pos.X - state->lastPanX;
            double dy = pos.Y - state->lastPanY;
            state->lastPanX = pos.X;
            state->lastPanY = pos.Y;
            state->uiHoverValid = state->IsPointInPaintAreaUi(pos.X, pos.Y);
            state->uiHoverViewX = pos.X;
            state->uiHoverViewY = pos.Y;
            if (std::fabs(dx) > 1e-6 || std::fabs(dy) > 1e-6) {
                {
                    CanvasSurfaceState::SrwGuard g(state->sharedLock);
                    state->shared.hoverValid = state->uiHoverValid;
                    state->shared.hoverViewX = pos.X;
                    state->shared.hoverViewY = pos.Y;
                    state->shared.pendingPanDx += dx;
                    state->shared.pendingPanDy += dy;
                    state->shared.renderDirty = true;
                }
                WakeAllConditionVariable(&state->wakeCv);
            }
#if !BERN_WINUI
            state->UpdateCursor();
#endif
            e.Handled(true);
            return;
        }
        if (state->toolRotating && e.Pointer().PointerId() == state->activePointerId) {
            // Zero-JSON frame-batched rotation drag (with Shift 15° snap).
            auto pos = pt.Position();
            double dx = pos.X - state->lastPanX;
            state->lastPanX = pos.X;
            state->lastPanY = pos.Y;
            state->uiHoverValid = state->IsPointInPaintAreaUi(pos.X, pos.Y);
            state->uiHoverViewX = pos.X;
            state->uiHoverViewY = pos.Y;
            double dRad = dx * 0.005;
            state->rotateDragAccumRad += dRad;
            bool shiftHeld = (state->CurrentModifiers() & CanvasSurfaceState::kModShift) != 0;
            double stepRad = 0.0;
            if (shiftHeld) {
                double rawDeg = state->rotateStartDeg + state->rotateDragAccumRad * (180.0 / CanvasSurfaceState::kPi);
                double snappedDeg = std::round(rawDeg / 15.0) * 15.0;
                double deltaDeg = std::fmod(snappedDeg - state->rotateTrackedDeg, 360.0);
                if (deltaDeg > 180.0) deltaDeg -= 360.0;
                if (deltaDeg < -180.0) deltaDeg += 360.0;
                if (std::fabs(deltaDeg) > 1e-4) {
                    stepRad = deltaDeg * (CanvasSurfaceState::kPi / 180.0);
                    state->rotateTrackedDeg = snappedDeg;
                }
            } else if (std::fabs(dRad) > 1e-6) {
                stepRad = dRad;
                state->rotateTrackedDeg += dRad * (180.0 / CanvasSurfaceState::kPi);
            }
            if (std::fabs(stepRad) > 1e-6) {
                {
                    CanvasSurfaceState::SrwGuard g(state->sharedLock);
                    state->shared.hoverValid = state->uiHoverValid;
                    state->shared.hoverViewX = pos.X;
                    state->shared.hoverViewY = pos.Y;
                    state->shared.pendingRotateRad += stepRad;
                    state->shared.renderDirty = true;
                }
                WakeAllConditionVariable(&state->wakeCv);
            }
#if !BERN_WINUI
            state->UpdateCursor();
#endif
            e.Handled(true);
            return;
        }
        if (state->pointerDown && e.Pointer().PointerId() == state->activePointerId) {
            state->HandlePointerMoveCoalesced(e);
            if (state->uiCursorHidden) {
                bern::BernApplyNativeHiddenCursor();
            }
#if !BERN_WINUI
            else {
                state->UpdateCursor();
            }
#endif
            e.Handled(true);
        } else {
            if (state->uiModalOpen || state->HasOpenPopupOrDialog()) {
                state->uiHoverValid = false;
                state->UpdateCursor();
                return;
            }
            if (baseDev == CanvasSurfaceState::kDevTouch &&
                (state->IsUiTouchGuardActiveNow() || state->pointerDown ||
                 state->middlePanning || state->toolPanning || state->toolRotating)) {
                return;
            }
            bool prevHoverValid = state->uiHoverValid;
            state->DispatchSinglePoint(CanvasSurfaceState::kPtrHover, e, pt);
            std::wstring curKind;
            bool textActive = false;
            std::wstring textHoverCur;
            {
                CanvasSurfaceState::SrwGuard g(state->sharedLock);
                curKind = state->shared.uiCursorKind;
                textActive = state->shared.uiTextPreviewActive;
                textHoverCur = state->shared.uiTextHoverCursor;
            }
            if (state->uiHoverValid != prevHoverValid ||
                (textActive && textHoverCur != state->lastTextHoverCursor) ||
                (curKind == L"text" &&
                 state->IsHoveringActiveTextBoundsUi() != state->lastHoverInTextBounds)) {
                state->UpdateCursor();
            } else if (state->uiCursorHidden) {
                bern::BernApplyNativeHiddenCursor();
            }
#if !BERN_WINUI
            else {
                state->UpdateCursor();
            }
#endif
        }
    });

    state->panel.PointerReleased([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->wintabStroke) {
            e.Handled(true);
            return;
        }
        uint32_t baseDev = state->ResolveBaseDeviceType(e);
        if (baseDev == CanvasSurfaceState::kDevTouch) {
            uint32_t pid = e.Pointer().PointerId();
            auto pt = e.GetCurrentPoint(state->panel);
            auto pos = pt.Position();
            double nowMs = CanvasSurfaceState::NowMs();

            double fingerTravel = 0.0;
            bool wasInActiveTouches = false;
            if (auto* tp = state->FindActiveTouch(pid)) {
                wasInActiveTouches = true;
                fingerTravel = std::hypot(
                    static_cast<double>(pos.X) - tp->startX,
                    static_cast<double>(pos.Y) - tp->startY
                );
            }

            if (state->multiTouchActive) {
                if (wasInActiveTouches) {
                    if (fingerTravel > state->multiTouchMaxTravel) {
                        state->multiTouchMaxTravel = fingerTravel;
                    }
                    if (state->multiTouchMaxTravel > CanvasSurfaceState::kMultiTouchTapMaxTravelDip) {
                        state->multiTouchTapEligible = false;
                    }
                    state->RemoveActiveTouch(pid);
                }
                state->panel.ReleasePointerCapture(e.Pointer());
                if (state->activeTouches.empty()) {
                    state->FinishMultiTouchGesture(nowMs);
                } else {
                    state->multiTouchEverReleasedFinger = true;
                    state->ReanchorPinchFromActiveTouches();
                }
                e.Handled(true);
                return;
            }

            if (wasInActiveTouches) {
                if (state->singleTouchTracking && state->singleTouchPointerId == pid &&
                    fingerTravel > state->singleTouchMaxTravel) {
                    state->singleTouchMaxTravel = fingerTravel;
                }
                state->RemoveActiveTouch(pid);

                bool isTrackedSingle =
                    (state->singleTouchTracking && state->singleTouchPointerId == pid);
                double elapsedMs = isTrackedSingle ? (nowMs - state->singleTouchStartMs) : 999999.0;
                bool isSingleTap =
                    isTrackedSingle &&
                    state->singleTouchEligible &&
                    misarin_bridge_text_is_editing() == 0 &&
                    elapsedMs >= 0.0 &&
                    elapsedMs <= CanvasSurfaceState::kSingleTapMaxMs &&
                    state->singleTouchMaxTravel <= CanvasSurfaceState::kSingleTapMaxTravelDip;
                bool isDoubleTapUndo = isSingleTap && state->singleTouchPairedWithTap1;

                if (isDoubleTapUndo) {
                    bool hadTap1Undo = state->tap1CommittedUndo;
                    bool wasTouchDrawing = state->singleTouchTouchDrawingAtDown;
                    bool dispatchedStroke = state->singleTouchDispatchedStroke;
                    std::wstring toolAtDown = state->singleTouchToolAtDown;
                    uint64_t pixelRevBefore = state->singleTouchPixelRevBefore;
                    uint64_t overlayRevBefore = state->singleTouchOverlayRevBefore;
                    state->ClearSingleTouchTapState(true);

                    if ((state->middlePanning || state->toolPanning || state->toolRotating) &&
                        pid == state->activePointerId) {
                        state->middlePanning = false;
                        state->toolPanning = false;
                        state->toolRotating = false;
                        state->RefreshUiTouchGuardCooldown();
                        state->panel.ReleasePointerCapture(e.Pointer());
                        state->SyncNavOverlayHiddenToShared(false);
                    } else if (state->pointerDown && pid == state->activePointerId) {
                        state->pointerDown = false;
                        state->awaitingFirstMove = false;
                        state->lastStrokeTs = 0;
                        state->lastStrokePressure = 1.0;
                        state->hasLastStrokePt = false;
                        state->hasLastContactCanvasPos = false;
                        state->uiHoverValid = false;
                        state->RefreshUiTouchGuardCooldown();
                        {
                            CanvasSurfaceState::SrwGuard g(state->sharedLock);
                            state->shared.pointerDown = false;
                            state->shared.isSpraying = false;
                            state->shared.hoverValid = false;
                        }
                        state->panel.ReleasePointerCapture(e.Pointer());
                        // Roll back tap 2's in-flight stroke in place via kPtrCancel instead of kPtrUp.
                        misarin_bridge_pointer_event(
                            CanvasSurfaceState::kPtrCancel, 0.0, 0.0, 0.0, 0.0, 0.0,
                            CanvasSurfaceState::kDevTouch, 0, nowMs
                        );
                    } else {
                        state->RefreshUiTouchGuardCooldown();
                        state->panel.ReleasePointerCapture(e.Pointer());
                    }

                    // Roll back immediate-commit tools (bucket/magic_wand) if tap 2 already mutated state.
                    if (wasTouchDrawing && dispatchedStroke &&
                        CanvasSurfaceState::IsImmediateCommitTouchTool(toolAtDown)) {
                        bool tap2Changed = CanvasSurfaceState::IsOverlayRevisionTouchTool(toolAtDown)
                            ? (misarin_bridge_overlay_revision() != overlayRevBefore)
                            : (misarin_bridge_pixel_revision() != pixelRevBefore);
                        if (tap2Changed) {
                            misarin_bridge_gesture(
                                CanvasSurfaceState::kGestureTwoFingerTapUndo, 1.0, 0.0, 0.0, 0.0
                            );
                        }
                    }

                    // Roll back tap 1's accidental mark if tap 1 committed an undo step.
                    if (hadTap1Undo) {
                        misarin_bridge_gesture(
                            CanvasSurfaceState::kGestureTwoFingerTapUndo, 1.0, 0.0, 0.0, 0.0
                        );
                    }

                    // Perform the real user undo through Bern UI action and redraw.
                    state->TriggerTouchUndo();
                    state->UpdateCursor();
                    e.Handled(true);
                    return;
                }

                // Normal single-finger release (either Tap 1 or a normal stroke/pan/rotate).
                if ((state->middlePanning || state->toolPanning) && pid == state->activePointerId) {
                    state->uiHoverValid = state->IsPointInPaintAreaUi(pos.X, pos.Y);
                    state->middlePanning = false;
                    state->toolPanning = false;
                    state->RefreshUiTouchGuardCooldown();
                    state->panel.ReleasePointerCapture(e.Pointer());
                    state->UpdateCursor();
                    state->SyncNavOverlayHiddenToShared(true);
                } else if (state->toolRotating && pid == state->activePointerId) {
                    state->uiHoverValid = state->IsPointInPaintAreaUi(pos.X, pos.Y);
                    state->toolRotating = false;
                    state->RefreshUiTouchGuardCooldown();
                    state->panel.ReleasePointerCapture(e.Pointer());
                    state->UpdateCursor();
                    state->SyncNavOverlayHiddenToShared(true);
                } else if (state->pointerDown && pid == state->activePointerId) {
                    state->pointerDown = false;
                    state->hasLastContactCanvasPos = false;
                    state->RefreshUiTouchGuardCooldown();
                    {
                        CanvasSurfaceState::SrwGuard g(state->sharedLock);
                        state->shared.pointerDown = false;
                        state->shared.isSpraying = false;
                    }
                    state->panel.ReleasePointerCapture(e.Pointer());
                    state->DispatchSinglePoint(CanvasSurfaceState::kPtrUp, e, pt);
                    if (misarin_bridge_text_is_editing() != 0) {
                        state->SyncTextImeFocusAndPositionOnUi(true);
                    } else if (state->uiLastTextSessionActive) {
                        state->SyncTextImeFocusAndPositionOnUi(false);
                    }
                    state->UpdateCursor();
                } else {
                    state->RefreshUiTouchGuardCooldown();
                    state->panel.ReleasePointerCapture(e.Pointer());
                }

                if (isSingleTap) {
                    bool committedUndo = false;
                    if (state->singleTouchTouchDrawingAtDown &&
                        state->singleTouchDispatchedStroke &&
                        !CanvasSurfaceState::IsNonUndoTouchTool(state->singleTouchToolAtDown)) {
                        if (CanvasSurfaceState::IsOverlayRevisionTouchTool(state->singleTouchToolAtDown)) {
                            committedUndo =
                                (misarin_bridge_overlay_revision() != state->singleTouchOverlayRevBefore);
                        } else {
                            committedUndo =
                                (misarin_bridge_pixel_revision() != state->singleTouchPixelRevBefore);
                        }
                    }
                    state->hasLastSingleTouchTap = true;
                    state->lastSingleTouchTapUpMs = nowMs;
                    state->lastSingleTouchTapDownX = state->singleTouchStartX;
                    state->lastSingleTouchTapDownY = state->singleTouchStartY;
                    state->tap1CommittedUndo = committedUndo;
                    state->ClearSingleTouchTapState(false);
                } else {
                    state->ClearSingleTouchTapState(true);
                }
                e.Handled(true);
                return;
            }
        }
        if ((state->middlePanning || state->toolPanning) && e.Pointer().PointerId() == state->activePointerId) {
            auto pos = e.GetCurrentPoint(state->panel).Position();
            state->uiHoverValid = state->IsPointInPaintAreaUi(pos.X, pos.Y);
            state->middlePanning = false;
            state->toolPanning = false;
            state->RefreshUiTouchGuardCooldown();
            state->panel.ReleasePointerCapture(e.Pointer());
            state->UpdateCursor();
            state->SyncNavOverlayHiddenToShared(true);
            e.Handled(true);
            return;
        }
        if (state->toolRotating && e.Pointer().PointerId() == state->activePointerId) {
            auto pos = e.GetCurrentPoint(state->panel).Position();
            state->uiHoverValid = state->IsPointInPaintAreaUi(pos.X, pos.Y);
            state->toolRotating = false;
            state->RefreshUiTouchGuardCooldown();
            state->panel.ReleasePointerCapture(e.Pointer());
            state->UpdateCursor();
            state->SyncNavOverlayHiddenToShared(true);
            e.Handled(true);
            return;
        }
        if (state->pointerDown && e.Pointer().PointerId() == state->activePointerId) {
            state->pointerDown = false;
            state->hasLastContactCanvasPos = false;
            state->RefreshUiTouchGuardCooldown();
            {
                CanvasSurfaceState::SrwGuard g(state->sharedLock);
                state->shared.pointerDown = false;
                state->shared.isSpraying = false;
            }
            state->panel.ReleasePointerCapture(e.Pointer());
            state->DispatchSinglePoint(CanvasSurfaceState::kPtrUp, e, e.GetCurrentPoint(state->panel));
            if (misarin_bridge_text_is_editing() != 0) {
                state->SyncTextImeFocusAndPositionOnUi(true);
            } else if (state->uiLastTextSessionActive) {
                state->SyncTextImeFocusAndPositionOnUi(false);
            }
            state->UpdateCursor();
            e.Handled(true);
        }
    });

    state->panel.PointerCanceled([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->wintabStroke) {
            e.Handled(true);
            return;
        }
        uint32_t baseDev = state->ResolveBaseDeviceType(e);
        if (baseDev == CanvasSurfaceState::kDevStylus && state->uiPenHoverActive) {
            state->uiPenHoverActive = false;
            state->RefreshUiTouchGuardCooldown();
        }
        if (baseDev == CanvasSurfaceState::kDevTouch) {
            uint32_t pid = e.Pointer().PointerId();
            if (state->RemoveActiveTouch(pid)) {
                if (state->multiTouchActive) {
                    state->multiTouchCanceled = true;
                    state->multiTouchTapEligible = false;
                    if (state->activeTouches.empty()) {
                        state->FinishMultiTouchGesture(CanvasSurfaceState::NowMs());
                    } else {
                        state->multiTouchEverReleasedFinger = true;
                        state->ReanchorPinchFromActiveTouches();
                    }
                    return;
                }
                state->ClearSingleTouchTapState(true);
            }
        }
        bool wasNav = state->middlePanning || state->toolPanning || state->toolRotating;
        bool wasActive = wasNav || state->pointerDown;
        if (wasActive && e.Pointer().PointerId() != state->activePointerId) {
            return;
        }
        if (wasActive) {
            state->RefreshUiTouchGuardCooldown();
        }
        state->middlePanning = false;
        state->toolPanning = false;
        state->toolRotating = false;
        state->uiHoverValid = false;
        if (wasNav) {
            state->SyncNavOverlayHiddenToShared(true);
        }
        if (state->pointerDown) {
            uint32_t devType = state->activePointerDeviceType;
            bool shouldCommitFreehand =
                baseDev != CanvasSurfaceState::kDevTouch &&
                devType != CanvasSurfaceState::kDevTouch &&
                misarin_bridge_is_freehand_stroke_active() != 0 &&
                state->hasLastContactCanvasPos;
            double endX = state->lastContactCanvasX;
            double endY = state->lastContactCanvasY;
            state->pointerDown = false;
            state->lastStrokeTs = 0;
            state->lastStrokePressure = 1.0;
            state->hasLastStrokePt = false;
            state->hasLastContactCanvasPos = false;
            {
                CanvasSurfaceState::SrwGuard g(state->sharedLock);
                state->shared.pointerDown = false;
                state->shared.isSpraying = false;
                state->shared.hoverValid = false;
            }
            if (shouldCommitFreehand) {
                misarin_bridge_pointer_event(
                    CanvasSurfaceState::kPtrUp, endX, endY, 0.0, 0.0, 0.0,
                    devType, 0, CanvasSurfaceState::NowMs()
                );
                state->WakeRenderThread();
            } else {
                state->DispatchSinglePoint(CanvasSurfaceState::kPtrCancel, e, e.GetCurrentPoint(state->panel));
            }
        } else {
            CanvasSurfaceState::SrwGuard g(state->sharedLock);
            state->shared.hoverValid = false;
        }
        state->UpdateCursor();
    });

    state->panel.PointerCaptureLost([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->wintabStroke) {
            e.Handled(true);
            return;
        }
        if (state->ResolveBaseDeviceType(e) == CanvasSurfaceState::kDevTouch) {
            uint32_t pid = e.Pointer().PointerId();
            if (state->RemoveActiveTouch(pid)) {
                if (state->multiTouchActive) {
                    state->multiTouchCanceled = true;
                    state->multiTouchTapEligible = false;
                    if (state->activeTouches.empty()) {
                        state->FinishMultiTouchGesture(CanvasSurfaceState::NowMs());
                    } else {
                        state->multiTouchEverReleasedFinger = true;
                        state->ReanchorPinchFromActiveTouches();
                    }
                    return;
                }
                state->ClearSingleTouchTapState(true);
            }
        }
        bool wasNav = state->middlePanning || state->toolPanning || state->toolRotating;
        bool wasActive = wasNav || state->pointerDown;
        if (wasActive && e.Pointer().PointerId() != state->activePointerId) {
            return;
        }
        if (wasActive) {
            state->RefreshUiTouchGuardCooldown();
        }
        state->middlePanning = false;
        state->toolPanning = false;
        state->toolRotating = false;
        if (wasNav) {
            state->SyncNavOverlayHiddenToShared(true);
        }
        if (state->pointerDown) {
            uint32_t devType = state->activePointerDeviceType;
            bool shouldCommitFreehand =
                devType != CanvasSurfaceState::kDevTouch &&
                misarin_bridge_is_freehand_stroke_active() != 0 &&
                state->hasLastContactCanvasPos;
            double endX = state->lastContactCanvasX;
            double endY = state->lastContactCanvasY;
            state->pointerDown = false;
            state->lastStrokeTs = 0;
            state->lastStrokePressure = 1.0;
            state->hasLastStrokePt = false;
            state->hasLastContactCanvasPos = false;
            {
                CanvasSurfaceState::SrwGuard g(state->sharedLock);
                state->shared.pointerDown = false;
                state->shared.isSpraying = false;
            }
            if (shouldCommitFreehand) {
                misarin_bridge_pointer_event(
                    CanvasSurfaceState::kPtrUp, endX, endY, 0.0, 0.0, 0.0,
                    devType, 0, CanvasSurfaceState::NowMs()
                );
            } else {
                misarin_bridge_pointer_event(
                    CanvasSurfaceState::kPtrCancel, 0.0, 0.0, 0.0, 0.0, 0.0,
                    devType, 0, CanvasSurfaceState::NowMs()
                );
            }
            state->WakeRenderThread();
        }
        if (wasActive) {
            state->uiHoverValid = false;
            state->UpdateCursor();
        }
    });

    state->panel.PointerExited([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->ResolveBaseDeviceType(e) == CanvasSurfaceState::kDevStylus && state->uiPenHoverActive) {
            state->uiPenHoverActive = false;
            state->RefreshUiTouchGuardCooldown();
        }
        bool wasHoverValid = state->uiHoverValid;
        state->uiHoverValid = false;
        {
            CanvasSurfaceState::SrwGuard g(state->sharedLock);
            state->shared.hoverValid = false;
            if (wasHoverValid) state->shared.renderDirty = true;
        }
        state->UpdateCursor();
        if (!state->pointerDown && !state->middlePanning && !state->toolPanning &&
            !state->toolRotating && !state->multiTouchActive && state->activeTouches.empty()) {
            int32_t changed = misarin_bridge_pointer_event(
                CanvasSurfaceState::kPtrCancel, 0, 0, 0, 0, 0,
                CanvasSurfaceState::kDevMouse, 0, CanvasSurfaceState::NowMs()
            );
            if (wasHoverValid || changed != 0) {
                state->WakeRenderThread();
            }
        } else if (wasHoverValid) {
            WakeAllConditionVariable(&state->wakeCv);
        }
    });

    // Exponentially damped smooth mouse-wheel zoom + horizontal wheel pan + 1:1 precision touchpad!
    state->panel.PointerWheelChanged([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        auto pt = e.GetCurrentPoint(state->panel);
        auto pprops = pt.Properties();
        int32_t delta = pprops.MouseWheelDelta();
        if (delta == 0) return;

        // Horizontal wheel / touchpad horizontal scroll -> smooth horizontal pan
        if (pprops.IsHorizontalMouseWheel()) {
            double panDx = -static_cast<double>(delta) * 0.5;
            {
                CanvasSurfaceState::SrwGuard g(state->sharedLock);
                state->shared.pendingPanDx += panDx;
                state->shared.renderDirty = true;
            }
            WakeAllConditionVariable(&state->wakeCv);
            e.Handled(true);
            return;
        }

        auto pos = pt.Position();
        double vw = state->uiCachedPanelWidth;
        double vh = state->uiCachedPanelHeight;
        if (vw < 1.0 || vh < 1.0) {
            vw = state->panel.ActualWidth();
            vh = state->panel.ActualHeight();
            if (vw > 0.0) state->uiCachedPanelWidth = vw;
            if (vh > 0.0) state->uiCachedPanelHeight = vh;
        }
        double r = state->UiEffectiveRulerSize();
        double paintW = (std::max)(1.0, vw - r);
        double paintH = (std::max)(1.0, vh - r);
        double focalDx = pos.X - (r + paintW * 0.5);
        double focalDy = pos.Y - (r + paintH * 0.5);
        double factor = std::pow(1.12, static_cast<double>(delta) / 120.0);

        int32_t absDelta = (delta < 0) ? -delta : delta;
        if (absDelta >= 60) {
            // Discrete mouse wheel notch -> exponentially damped smooth 240Hz animation.
            {
                CanvasSurfaceState::SrwGuard g(state->sharedLock);
                state->shared.dampedZoomRemaining = (std::clamp)(
                    state->shared.dampedZoomRemaining * factor,
                    0.01,
                    100.0
                );
                state->shared.dampedZoomFocalDx = focalDx;
                state->shared.dampedZoomFocalDy = focalDy;
                state->shared.dampedZoomActive = true;
                state->shared.renderDirty = true;
            }
        } else {
            // Precision touchpad fine micro-delta -> zero-latency 1:1 immediate zoom.
            {
                CanvasSurfaceState::SrwGuard g(state->sharedLock);
                state->shared.pendingImmediateZoom = (std::clamp)(
                    state->shared.pendingImmediateZoom * factor,
                    0.05,
                    20.0
                );
                state->shared.immediateZoomFocalDx = focalDx;
                state->shared.immediateZoomFocalDy = focalDy;
                state->shared.renderDirty = true;
            }
        }
        WakeAllConditionVariable(&state->wakeCv);
        e.Handled(true);
    });

    // Keyboard shortcuts on the focusable host (Ctrl+Z, Ctrl+Shift+Z, Ctrl+Y, Ctrl+0),
    // with canvas text-editing fallback so Ctrl+Z/Ctrl+Y/Enter/Esc never leak to document-level undo/redo.
    state->host.KeyDown([state, actions](auto const&, xaml::Input::KeyRoutedEventArgs const& e) {
        if (misarin_bridge_text_is_editing() != 0 && !state->IsExternalTextControlFocused()) {
            if (state->HandleTextPreviewKeyDown(e)) {
                e.Handled(true);
                return;
            }
            if ((GetKeyState(VK_CONTROL) & 0x8000) != 0 &&
                (e.Key() == winrt::Windows::System::VirtualKey::Z ||
                 e.Key() == winrt::Windows::System::VirtualKey::Y)) {
                e.Handled(true);
                return;
            }
        }
        bool ctrl = (GetKeyState(VK_CONTROL) & 0x8000) != 0;
        bool shift = (GetKeyState(VK_SHIFT) & 0x8000) != 0;
        bool alt = (GetKeyState(VK_MENU) & 0x8000) != 0;
        if (ctrl && !alt) {
            auto key = e.Key();
            if (key == winrt::Windows::System::VirtualKey::Z) {
                state->ClearSingleTouchTapState(true);
                if (shift) {
                    if (actions.redo) actions.redo();
                } else {
                    if (actions.undo) actions.undo();
                }
                e.Handled(true);
            } else if (key == winrt::Windows::System::VirtualKey::Y && !shift) {
                state->ClearSingleTouchTapState(true);
                if (actions.redo) actions.redo();
                e.Handled(true);
            } else if (key == winrt::Windows::System::VirtualKey::Number0) {
                if (actions.reset_view) actions.reset_view();
                e.Handled(true);
            }
        }
    });

    state->host.ActualThemeChanged([state, theme](xaml::FrameworkElement const& el, auto const&) {
        auto act = el.ActualTheme();
        bool dark = (act == xaml::ElementTheme::Default)
            ? theme.is_dark()
            : (act == xaml::ElementTheme::Dark);
        state->uiIsDark = dark;
        CanvasSurfaceState::CanvasChrome chrome = state->uiSystemDynamicColor
            ? CanvasSurfaceState::CanvasChrome::FromTheme(theme, dark)
            : CanvasSurfaceState::CanvasChrome::Neutral(dark);
        {
            CanvasSurfaceState::SrwGuard g(state->sharedLock);
            state->shared.isDark = dark;
            state->shared.chrome = chrome;
            state->shared.propDirty = true;
            state->shared.renderDirty = true;
        }
        WakeAllConditionVariable(&state->wakeCv);
    });

    Reactive::Run([state, props, theme]() mutable {
        B::SetTooltipsEnabled(props.show_tooltips());
        bool visualChanged = (state->lastPropRevision == -1);
        bool themeDark = theme.is_dark();
        auto act = state->host.ActualTheme();
        bool dark = (act == xaml::ElementTheme::Default)
            ? themeDark
            : (act == xaml::ElementTheme::Dark);
        if (dark != state->uiIsDark) {
            state->uiIsDark = dark;
            visualChanged = true;
        }

        int64_t cw = props.canvas_width();
        int64_t ch = props.canvas_height();
        double pz = (std::max)(0.05, props.zoom());
        double pr = props.rotation_deg();
        bool pg = props.show_pixel_grid();
        bool mono = props.monochrome_preview();
        bool mir = props.mirror_preview();
        int64_t filterMode = props.canvas_filter_mode();
        state->uiTouchDrawingEnabled = props.touch_drawing_enabled();
        state->uiBlockUiTouchWhileDrawing = props.block_ui_touch_while_drawing();
        state->uiStylusPressureEnabled = props.stylus_pressure_enabled();
        bool nextModalOpen = props.modal_open();
        if (nextModalOpen != state->uiModalOpen) {
            state->uiModalOpen = nextModalOpen;
            if (nextModalOpen) {
                state->uiHoverValid = false;
                state->spacePressed = false;
                state->middlePanning = false;
                state->toolPanning = false;
                state->toolRotating = false;
                state->ResetAllTouchGestureState(true);
                {
                    CanvasSurfaceState::SrwGuard g(state->sharedLock);
                    state->shared.hoverValid = false;
                }
                state->SyncNavOverlayHiddenToShared(false);
                visualChanged = true;
            }
            state->UpdateCursor();
        }
        double db = props.dark_brightness();
        if (std::fabs(db - state->lastPropDarkBrightness) > 1e-6) {
            state->lastPropDarkBrightness = db;
            visualChanged = true;
        }
        bool dynamicColor = props.system_dynamic_color();
        state->uiSystemDynamicColor = dynamicColor;
        CanvasSurfaceState::CanvasChrome chrome = dynamicColor
            ? CanvasSurfaceState::CanvasChrome::FromTheme(theme, dark)
            : CanvasSurfaceState::CanvasChrome::Neutral(dark);

        int64_t rev = props.revision();
        if (rev != state->lastPropRevision) {
            state->lastPropRevision = rev;
            visualChanged = true;
        }

        {
            CanvasSurfaceState::SrwGuard g(state->sharedLock);
            state->shared.isDark = dark;
            if (chrome != state->shared.chrome) {
                state->shared.chrome = chrome;
                visualChanged = true;
            }
            if (cw > 0 && static_cast<uint32_t>(cw) != state->shared.propCanvasWidth) {
                state->shared.propCanvasWidth = static_cast<uint32_t>(cw);
                state->shared.pendingAutoFit = true;
                visualChanged = true;
            }
            if (ch > 0 && static_cast<uint32_t>(ch) != state->shared.propCanvasHeight) {
                state->shared.propCanvasHeight = static_cast<uint32_t>(ch);
                state->shared.pendingAutoFit = true;
                visualChanged = true;
            }
            if (!state->shared.uiHasViewport && std::fabs(pz - state->lastPropZoom) > 1e-6) {
                state->lastPropZoom = pz;
                state->shared.propZoom = pz;
                visualChanged = true;
            }
            if (!state->shared.uiHasViewport && std::fabs(pr - state->lastPropRot) > 1e-6) {
                state->lastPropRot = pr;
                state->shared.propRotationDeg = pr;
                visualChanged = true;
            }
            if (pg != state->shared.propShowPixelGrid) {
                state->shared.propShowPixelGrid = pg;
                visualChanged = true;
            }
            if (mono != state->shared.propMonochromePreview) {
                state->shared.propMonochromePreview = mono;
                visualChanged = true;
            }
            if (mir != state->shared.propMirrorPreview) {
                state->shared.propMirrorPreview = mir;
                visualChanged = true;
            }
            if (filterMode != state->shared.propCanvasFilterMode) {
                state->shared.propCanvasFilterMode = filterMode;
                visualChanged = true;
            }
            if (visualChanged) {
                state->shared.propDirty = true;
                state->shared.renderDirty = true;
            }
        }
        if (visualChanged) {
            WakeAllConditionVariable(&state->wakeCv);
        }
    });

    return state->host;
}
