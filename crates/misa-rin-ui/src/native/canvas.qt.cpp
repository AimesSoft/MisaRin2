// Co-located Qt 6 Quick (`QQuickPaintedItem`) native high-refresh painting canvas
// surface (`id: canvas_surface`) featuring:
//   1. Zero-copy incremental dirty-rectangle upload (`misarin_bridge_pull_dirty_bgra_premul`)
//      directly into `QImage::Format_ARGB32_Premultiplied` (1:1 little-endian BGRA8 premul).
//   2. Zero-JSON 72-byte POD viewport fast path (`misarin_bridge_read_viewport`),
//      exponentially damped smooth wheel zoom, precision touchpad pan/zoom, and
//      two-finger pinch/pan/rotate + multi-finger tap undo/redo gestures.
//   3. `overlay_rev`-gated `QJsonDocument` parsing + cached canvas-space selection
//      `QPainterPath` and complete vector overlays (rulers, pixel grid, perspective,
//      symmetry, marching ants, live selection/shape previews, free transform 10 handles,
//      curve pen, Photoshop-style vector pen, text box/selection/IME preedit/blinking caret,
//      tool-aware brush/crosshair cursor, optional FPS overlay badge).
//   4. Full Qt 6 `QTabletEvent` stylus pressure/tilt/barrel-rotation/eraser input,
//      mouse/hover/wheel/touch input, Spacebar window-level grab pan, and native Qt 6
//      `inputMethodEvent`/`inputMethodQuery` IME composition + candidate box tracking.
//
// Compiled inside `namespace bern::qt::native_canvas_surface`; do NOT add
// `#include <...>` directives or `Q_OBJECT` macros here.

struct MisarinBridgeViewport {
    double zoom;
    double pan_x;
    double pan_y;
    double rotation_deg;
    uint32_t canvas_w;
    uint32_t canvas_h;
    uint32_t flags; // bit 0: show_rulers, bit 1: show_pixel_grid, bit 2: mirror_preview, bit 3: black_white_preview, bit 4: has_active_overlay, bit 5: is_spraying, bit 6: perf_overlay_enabled
    uint32_t _pad;
    uint64_t viewport_rev;
    uint64_t overlay_rev;
    uint64_t pixel_rev;
};
static_assert(sizeof(MisarinBridgeViewport) == 72, "MisarinBridgeViewport ABI layout mismatch");

extern "C" {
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
uint64_t misarin_bridge_viewport_revision();
int32_t misarin_bridge_read_viewport(MisarinBridgeViewport* out_vp);
uint32_t misarin_bridge_frame_tick(double timestamp_ms);
void misarin_bridge_reset_frame_clock();
void misarin_bridge_set_render_backend(
    uint8_t const* platform_ptr,
    size_t platform_len,
    uint8_t const* backend_ptr,
    size_t backend_len
);
int32_t misarin_bridge_text_is_editing();
int32_t misarin_bridge_is_scene3d_camera_dragging();
int32_t misarin_bridge_text_insert(uint8_t const* utf8_ptr, size_t utf8_len);
int32_t misarin_bridge_text_set_preedit(
    uint8_t const* utf8_ptr,
    size_t utf8_len,
    uint32_t sel_start_utf16,
    uint32_t sel_len_utf16
);
int32_t misarin_bridge_text_clear_preedit();
int32_t misarin_bridge_text_key_action(uint32_t action_code, uint32_t modifiers);
int32_t misarin_bridge_text_pointer_click(
    double canvas_x,
    double canvas_y,
    uint32_t click_count,
    uint32_t modifiers
);
int32_t misarin_bridge_text_copy_selection(
    uint8_t* out_buf,
    size_t buf_len,
    int32_t cut
);
int32_t misarin_bridge_text_get_content_utf8(
    uint8_t* out_buf,
    size_t buf_len
);
int32_t misarin_bridge_text_set_selection_utf16(uint32_t loc, uint32_t len);
int32_t misarin_bridge_text_get_ime_state(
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

class CanvasSurfaceItem;

class SpaceKeyFilter final : public QObject {
public:
    explicit SpaceKeyFilter(CanvasSurfaceItem* owner, QObject* parent = nullptr)
        : QObject(parent), m_owner(owner) {}

    bool eventFilter(QObject* watched, QEvent* event) override;

private:
    CanvasSurfaceItem* m_owner = nullptr;
};

class CanvasSurfaceItem final : public QQuickPaintedItem {
public:
    static constexpr double kRulerSize = 18.0;
    static constexpr double kPi = 3.14159265358979323846;

    static constexpr uint32_t kFlagShowRulers        = 1u << 0;
    static constexpr uint32_t kFlagShowPixelGrid     = 1u << 1;
    static constexpr uint32_t kFlagMirrorPreview     = 1u << 2;
    static constexpr uint32_t kFlagBlackWhitePreview = 1u << 3;
    static constexpr uint32_t kFlagHasActiveOverlay  = 1u << 4;
    static constexpr uint32_t kFlagIsSpraying        = 1u << 5;
    static constexpr uint32_t kFlagPerfOverlay       = 1u << 6;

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

    static constexpr double kCaretBlinkHalfMs = 530.0;
    static constexpr double kCaretBlinkPeriodMs = 1060.0;
    static constexpr double kCaretBlinkFadeMs = 70.0;

    struct Pt2 {
        double x = 0.0;
        double y = 0.0;
    };
    struct PerspLine {
        double x0 = 0.0, y0 = 0.0, x1 = 0.0, y1 = 0.0;
        bool isHorizon = false;
    };
    struct SymmetryLine {
        double x0 = 0.0, y0 = 0.0, x1 = 0.0, y1 = 0.0;
    };
    struct FtHandle {
        double x = 0.0, y = 0.0;
        bool isRotation = false;
    };
    struct SelectionPreview {
        bool active = false;
        QString shape;
        bool additive = true;
        bool closed = false;
        double bounds[4] = {0.0, 0.0, 0.0, 0.0};
        std::vector<Pt2> points;
        bool hasHover = false;
        Pt2 hover{};
    };
    struct ShapePreview {
        bool active = false;
        QString variant;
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
        QString hoverKind = QStringLiteral("none");
        bool hasHoverPoint = false;
        Pt2 hoverPoint{};
    };
    struct TextHandle {
        QString kind;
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
        QString hoverCursor = QStringLiteral("ibeam");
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

    explicit CanvasSurfaceItem(Actions actions, QQuickItem* parent = nullptr)
        : QQuickPaintedItem(parent), m_actions(std::move(actions)) {
        setAntialiasing(true);
        setOpaquePainting(true);
        setAcceptedMouseButtons(Qt::AllButtons);
        setAcceptHoverEvents(true);
        setAcceptTouchEvents(true);
        setFocus(true);
        setActiveFocusOnTab(true);

        m_clock.start();
        BuildCheckerTile();

        static char const kPlatform[] = "Linux";
        static char const kBackend[] = "Qt6-QML";
        misarin_bridge_set_render_backend(
            reinterpret_cast<uint8_t const*>(kPlatform), 5,
            reinterpret_cast<uint8_t const*>(kBackend), 7
        );
        misarin_bridge_invalidate_present();
        misarin_bridge_reset_frame_clock();

        m_spaceFilter = new SpaceKeyFilter(this, this);

        m_timer = new QTimer(this);
        m_timer->setTimerType(Qt::PreciseTimer);
        m_timer->setInterval(16);
        QObject::connect(m_timer, &QTimer::timeout, this, [this]() { OnTick(); });
        m_timer->start();
    }

    ~CanvasSurfaceItem() override {
        if (m_timer) {
            m_timer->stop();
        }
        DetachWindowFilter();
        misarin_bridge_reset_frame_clock();
    }

    void SyncProps(
        bool dark,
        int64_t cw,
        int64_t ch,
        double pz,
        double pr,
        int64_t rev,
        bool showGrid,
        bool mono,
        bool mir,
        bool touchDraw,
        bool stylusPressure,
        double darkBrightness,
        int64_t filterMode
    ) {
        bool dirty = (m_lastPropRevision == -1);
        if (dark != m_isDark) {
            m_isDark = dark;
            dirty = true;
        }
        m_touchDrawingEnabled = touchDraw;
        m_stylusPressureEnabled = stylusPressure;

        if (std::fabs(darkBrightness - m_lastPropDarkBrightness) > 1e-6) {
            m_lastPropDarkBrightness = darkBrightness;
            dirty = true;
        }
        if (rev != m_lastPropRevision) {
            m_lastPropRevision = rev;
            dirty = true;
        }
        if (cw > 0 && static_cast<uint32_t>(cw) != m_propCanvasWidth) {
            m_propCanvasWidth = static_cast<uint32_t>(cw);
            if (!m_hasViewportData) m_canvasWidth = m_propCanvasWidth;
            m_pendingAutoFit = true;
            dirty = true;
        }
        if (ch > 0 && static_cast<uint32_t>(ch) != m_propCanvasHeight) {
            m_propCanvasHeight = static_cast<uint32_t>(ch);
            if (!m_hasViewportData) m_canvasHeight = m_propCanvasHeight;
            m_pendingAutoFit = true;
            dirty = true;
        }
        double clampedZoom = std::max(0.05, pz);
        if (!m_hasViewportData && std::fabs(clampedZoom - m_lastPropZoom) > 1e-6) {
            m_lastPropZoom = clampedZoom;
            m_zoom = clampedZoom;
            dirty = true;
        }
        if (!m_hasViewportData && std::fabs(pr - m_lastPropRot) > 1e-6) {
            m_lastPropRot = pr;
            m_rotationDeg = pr;
            dirty = true;
        }
        if (showGrid != m_propShowPixelGrid) {
            m_propShowPixelGrid = showGrid;
            dirty = true;
        }
        if (mono != m_monochromePreview && !m_hasViewportData) {
            m_monochromePreview = mono;
            dirty = true;
        }
        if (mir != m_mirrorPreview && !m_hasViewportData) {
            m_mirrorPreview = mir;
            dirty = true;
        }
        if (filterMode != m_canvasFilterMode) {
            m_canvasFilterMode = filterMode;
            dirty = true;
        }
        if (dirty) {
            m_renderDirty = true;
            update();
        }
    }

    bool HandleWindowFilterEvent(QEvent* ev) {
        if (!ev) return false;
        if (ev->type() == QEvent::WindowDeactivate) {
            if (m_spacePressed || m_middlePanning) {
                bool wasPanning = m_middlePanning;
                m_spacePressed = false;
                m_middlePanning = false;
                if (wasPanning) m_pendingGestureEndFlush = true;
                UpdateCursor();
                m_renderDirty = true;
                update();
            }
            return false;
        }
        if (!isVisible() || !isEnabled()) return false;
        if (ev->type() == QEvent::KeyPress) {
            auto* ke = static_cast<QKeyEvent*>(ev);
            if (ke->key() != Qt::Key_Space || ke->isAutoRepeat()) return false;
            if (ke->modifiers() & (Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier)) return false;
            if (misarin_bridge_text_is_editing() != 0) return false;
            if (IsExternalTextInputFocused()) return false;
            if (!m_spacePressed) {
                m_spacePressed = true;
                UpdateCursor();
                m_renderDirty = true;
                update();
            }
            return true;
        }
        if (ev->type() == QEvent::KeyRelease) {
            auto* ke = static_cast<QKeyEvent*>(ev);
            if (ke->key() != Qt::Key_Space || ke->isAutoRepeat()) return false;
            if (m_spacePressed || m_middlePanning) {
                bool wasPanning = m_middlePanning;
                m_spacePressed = false;
                m_middlePanning = false;
                if (wasPanning) m_pendingGestureEndFlush = true;
                UpdateCursor();
                m_renderDirty = true;
                update();
                return true;
            }
        }
        return false;
    }

    void paint(QPainter* painter) override {
        if (!painter) return;
        double const vw = width();
        double const vh = height();
        if (vw < 1.0 || vh < 1.0) return;

        SyncViewportFast();
        ReportCanvasViewportIfNeeded(vw, vh);
        SyncCanvasPixelsIfDirty();

        bool caretTrans = false;
        m_currentCaretAlpha = ComputeCaretBlinkAlpha(NowMs(), caretTrans);
        m_lastRenderedCaretAlpha = m_currentCaretAlpha;

        uint32_t darkCanvasRgb = misarin_bridge_dark_canvas_bg_rgb();
        uint32_t darkRulerRgb = misarin_bridge_dark_ruler_bg_rgb();
        m_lastDarkCanvasRgb = darkCanvasRgb;
        m_lastDarkRulerRgb = darkRulerRgb;

        double r = EffectiveRulerSize();
        double paintW = std::max(1.0, vw - r);
        double paintH = std::max(1.0, vh - r);
        double cw = static_cast<double>(std::max(1u, m_canvasWidth));
        double ch = static_cast<double>(std::max(1u, m_canvasHeight));
        double z = std::max(0.05, m_zoom);
        double dpr = window() ? std::max(1.0, window()->effectiveDevicePixelRatio()) : 1.0;

        // 1. Darkroom / light surround backdrop
        int canvasGray = static_cast<int>(darkCanvasRgb & 0xFFu);
        QColor backdrop = m_isDark
            ? QColor(canvasGray, canvasGray, canvasGray, 255)
            : QColor(236, 236, 239, 255);
        painter->fillRect(QRectF(0.0, 0.0, vw, vh), backdrop);

        // 2. Paintable area (clipped right/below rulers)
        painter->save();
        painter->setClipRect(QRectF(r, r, paintW, paintH));

        double centerX = r + paintW * 0.5 + m_panX;
        double centerY = r + paintH * 0.5 + m_panY;

        QTransform canvasWorld;
        canvasWorld.translate(centerX, centerY);
        canvasWorld.rotate(m_rotationDeg);
        canvasWorld.scale(z, z);
        canvasWorld.translate(-cw * 0.5, -ch * 0.5);

        QTransform overlayWorld;
        overlayWorld.translate(centerX, centerY);
        overlayWorld.rotate(m_rotationDeg);
        overlayWorld.scale(m_mirrorPreview ? -z : z, z);
        overlayWorld.translate(-cw * 0.5, -ch * 0.5);

        QRectF canvasRect(0.0, 0.0, cw, ch);

        painter->save();
        painter->setTransform(canvasWorld, true);

        // Subtle multi-layer canvas drop shadow
        {
            double invZ = 1.0 / z;
            double dy = 2.0 * invZ;
            int shAlphaBase = m_isDark ? 26 : 16;
            painter->setPen(Qt::NoPen);
            for (int layer = 3; layer >= 1; --layer) {
                double spread = static_cast<double>(layer * layer) * 1.4 * invZ;
                painter->setBrush(QColor(0, 0, 0, shAlphaBase / layer));
                painter->drawRect(canvasRect.adjusted(-spread, -spread + dy, spread, spread + dy));
            }
        }

        // Checkerboard transparency backdrop
        {
            double tileScale = std::max(0.5, std::ceil(12.0 / z) / 8.0);
            QBrush checkerBrush(m_checkerTile);
            checkerBrush.setTransform(QTransform::fromScale(tileScale, tileScale));
            painter->fillRect(canvasRect, checkerBrush);
        }

        // Canvas composite image with Smart / Smooth / Nearest filter tier
        if (!m_canvasImage.isNull()) {
            double effectiveScale = z * dpr;
            int filterTier = ResolveCanvasFilterTier(
                m_canvasFilterMode,
                effectiveScale,
                std::max(1u, m_canvasWidth),
                std::max(1u, m_canvasHeight),
                m_rotationDeg
            );
            painter->setRenderHint(QPainter::SmoothPixmapTransform, filterTier != 0);
            painter->drawImage(canvasRect, m_canvasImage);
        }

        // Pixel grid when enabled and zoomed >= 4.0x (culled to visible viewport bounds)
        if ((m_propShowPixelGrid || m_overlayPixelGrid) && z >= 4.0) {
            double c0x = 0.0, c0y = 0.0, c1x = 0.0, c1y = 0.0;
            double c2x = 0.0, c2y = 0.0, c3x = 0.0, c3y = 0.0;
            ViewToCanvas(r, r, vw, vh, c0x, c0y);
            ViewToCanvas(vw, r, vw, vh, c1x, c1y);
            ViewToCanvas(r, vh, vw, vh, c2x, c2y);
            ViewToCanvas(vw, vh, vw, vh, c3x, c3y);

            int32_t minGx = std::max(1, static_cast<int32_t>(std::floor(std::min({c0x, c1x, c2x, c3x}))));
            int32_t maxGx = std::min(static_cast<int32_t>(m_canvasWidth) - 1,
                                     static_cast<int32_t>(std::ceil(std::max({c0x, c1x, c2x, c3x}))));
            int32_t minGy = std::max(1, static_cast<int32_t>(std::floor(std::min({c0y, c1y, c2y, c3y}))));
            int32_t maxGy = std::min(static_cast<int32_t>(m_canvasHeight) - 1,
                                     static_cast<int32_t>(std::ceil(std::max({c0y, c1y, c2y, c3y}))));

            painter->setRenderHint(QPainter::Antialiasing, false);
            QPen gridPen(QColor(128, 128, 140, 87), 1.0 / z);
            painter->setPen(gridPen);
            for (int32_t gx = minGx; gx <= maxGx; ++gx) {
                double fx = static_cast<double>(gx);
                painter->drawLine(QPointF(fx, 0.0), QPointF(fx, ch));
            }
            for (int32_t gy = minGy; gy <= maxGy; ++gy) {
                double fy = static_cast<double>(gy);
                painter->drawLine(QPointF(0.0, fy), QPointF(cw, fy));
            }
        }

        // Crisp 1px canvas outline border
        {
            int frameG = std::min(255, canvasGray + 46);
            QColor frameCol = m_isDark
                ? QColor(frameG, frameG, frameG, 255)
                : QColor(188, 188, 198, 255);
            painter->setRenderHint(QPainter::Antialiasing, std::fabs(std::fmod(m_rotationDeg, 90.0)) > 0.05);
            painter->setPen(QPen(frameCol, 1.0 / z));
            painter->setBrush(Qt::NoBrush);
            painter->drawRect(canvasRect);
        }

        painter->restore(); // leave canvasWorld

        // 3. Vector overlays (clipped to paintable area)
        painter->setRenderHint(QPainter::Antialiasing, true);
        DrawOverlays(painter, vw, vh, overlayWorld);

        painter->restore(); // leave paintable clip

        // 4. Rulers + live hover hairlines
        DrawRulers(painter, vw, vh, darkRulerRgb);

        // 5. Optional lightweight FPS badge when perf overlay is enabled
        DrawPerfOverlayBadge(painter, vw, vh);
    }

    QVariant inputMethodQuery(Qt::InputMethodQuery query) const override {
        bool editing = misarin_bridge_text_is_editing() != 0;
        switch (query) {
        case Qt::ImEnabled:
            return QVariant(editing);
        case Qt::ImHints:
            return QVariant(static_cast<int>(Qt::ImhMultiLine | Qt::ImhNoPredictiveText));
        case Qt::ImCursorRectangle: {
            if (!editing) return QVariant(QRectF());
            QRectF rect = ComputeImeCursorRect();
            return QVariant(rect);
        }
        case Qt::ImSurroundingText: {
            if (!editing) return QVariant(QString());
            return QVariant(ReadBridgeTextContent());
        }
        case Qt::ImCursorPosition: {
            if (!editing) return QVariant(0);
            float x0 = 0, y0 = 0, x1 = 0, y1 = 0;
            uint32_t selLoc = 0, selLen = 0, mLoc = 0, mLen = 0;
            if (misarin_bridge_text_get_ime_state(&x0, &y0, &x1, &y1, &selLoc, &selLen, &mLoc, &mLen) != 0) {
                return QVariant(static_cast<int>(selLoc + selLen));
            }
            return QVariant(0);
        }
        case Qt::ImAnchorPosition: {
            if (!editing) return QVariant(0);
            float x0 = 0, y0 = 0, x1 = 0, y1 = 0;
            uint32_t selLoc = 0, selLen = 0, mLoc = 0, mLen = 0;
            if (misarin_bridge_text_get_ime_state(&x0, &y0, &x1, &y1, &selLoc, &selLen, &mLoc, &mLen) != 0) {
                return QVariant(static_cast<int>(selLoc));
            }
            return QVariant(0);
        }
        case Qt::ImCurrentSelection: {
            if (!editing) return QVariant(QString());
            float x0 = 0, y0 = 0, x1 = 0, y1 = 0;
            uint32_t selLoc = 0, selLen = 0, mLoc = 0, mLen = 0;
            if (misarin_bridge_text_get_ime_state(&x0, &y0, &x1, &y1, &selLoc, &selLen, &mLoc, &mLen) != 0 &&
                selLen > 0) {
                QString full = ReadBridgeTextContent();
                if (static_cast<qsizetype>(selLoc) <= full.size()) {
                    return QVariant(full.mid(static_cast<qsizetype>(selLoc), static_cast<qsizetype>(selLen)));
                }
            }
            return QVariant(QString());
        }
        default:
            return QQuickPaintedItem::inputMethodQuery(query);
        }
    }

protected:
    void itemChange(ItemChange change, ItemChangeData const& value) override {
        QQuickPaintedItem::itemChange(change, value);
        if (change == ItemSceneChange) {
            AttachWindowFilter(value.window);
            if (!value.window) {
                misarin_bridge_reset_frame_clock();
            } else {
                m_pendingAutoFit = true;
                m_renderDirty = true;
                update();
            }
        } else if (change == ItemVisibleHasChanged) {
            if (!value.boolValue) {
                misarin_bridge_reset_frame_clock();
                if (m_spacePressed) {
                    m_spacePressed = false;
                    m_middlePanning = false;
                    UpdateCursor();
                }
            } else {
                misarin_bridge_reset_frame_clock();
                m_renderDirty = true;
                update();
            }
        }
    }

    void geometryChange(QRectF const& newGeometry, QRectF const& oldGeometry) override {
        QQuickPaintedItem::geometryChange(newGeometry, oldGeometry);
        if (std::fabs(newGeometry.width() - oldGeometry.width()) >= 0.5 ||
            std::fabs(newGeometry.height() - oldGeometry.height()) >= 0.5) {
            m_pendingAutoFit = true;
            m_renderDirty = true;
            update();
        }
    }

    void focusOutEvent(QFocusEvent* event) override {
        QQuickPaintedItem::focusOutEvent(event);
        if (m_spacePressed) {
            m_spacePressed = false;
            m_middlePanning = false;
            UpdateCursor();
            m_renderDirty = true;
            update();
        }
        if (m_imeComposing) {
            m_imeComposing = false;
            if (misarin_bridge_text_is_editing() != 0 && misarin_bridge_text_clear_preedit() != 0) {
                m_renderDirty = true;
                update();
            }
        }
    }

    bool event(QEvent* ev) override {
        if (!ev) return QQuickPaintedItem::event(ev);
        switch (ev->type()) {
        case QEvent::TabletEnterProximity:
            m_tabletProximity = true;
            ev->accept();
            return true;
        case QEvent::TabletLeaveProximity:
            m_tabletProximity = false;
            if (m_tabletActive) {
                m_tabletActive = false;
                CancelActivePointer(kDevStylus);
            }
            ev->accept();
            return true;
        case QEvent::TabletPress:
            HandleTabletEvent(static_cast<QTabletEvent*>(ev), kPtrDown);
            ev->accept();
            return true;
        case QEvent::TabletMove:
            HandleTabletEvent(static_cast<QTabletEvent*>(ev), m_tabletActive ? kPtrMove : kPtrHover);
            ev->accept();
            return true;
        case QEvent::TabletRelease:
            HandleTabletEvent(static_cast<QTabletEvent*>(ev), kPtrUp);
            ev->accept();
            return true;
        default:
            break;
        }
        return QQuickPaintedItem::event(ev);
    }

    void hoverEnterEvent(QHoverEvent* event) override {
        if (!event) return;
        HandleHoverMove(event->position(), event->modifiers(), event->timestamp());
    }

    void hoverMoveEvent(QHoverEvent* event) override {
        if (!event) return;
        if (m_tabletActive || m_touchActive) return;
        HandleHoverMove(event->position(), event->modifiers(), event->timestamp());
    }

    void hoverLeaveEvent(QHoverEvent*) override {
        bool wasHoverValid = m_hoverValid;
        m_hoverValid = false;
        if (!m_pointerDown && !m_middlePanning && !m_toolPanning && !m_toolRotating && !m_tabletActive) {
            int32_t changed = misarin_bridge_pointer_event(
                kPtrCancel, 0.0, 0.0, 0.0, 0.0, 0.0, kDevMouse, 0, NowMs()
            );
            if (wasHoverValid || changed != 0) {
                m_renderDirty = true;
                update();
            }
        } else if (wasHoverValid) {
            m_renderDirty = true;
            update();
        }
    }

    void mousePressEvent(QMouseEvent* event) override {
        if (!event) return;
        if ((m_tabletActive || m_touchActive) && event->source() != Qt::MouseEventNotSynthesized) {
            event->accept();
            return;
        }
        HandleMousePress(event);
    }

    void mouseDoubleClickEvent(QMouseEvent* event) override {
        if (!event) return;
        if ((m_tabletActive || m_touchActive) && event->source() != Qt::MouseEventNotSynthesized) {
            event->accept();
            return;
        }
        HandleMousePress(event);
    }

    void mouseMoveEvent(QMouseEvent* event) override {
        if (!event) return;
        if ((m_tabletActive || m_touchActive) && event->source() != Qt::MouseEventNotSynthesized) {
            event->accept();
            return;
        }
        QPointF pos = event->position();
        double vx = pos.x();
        double vy = pos.y();

        if (m_middlePanning || m_toolPanning) {
            double dx = vx - m_lastPanX;
            double dy = vy - m_lastPanY;
            m_lastPanX = vx;
            m_lastPanY = vy;
            double r = EffectiveRulerSize();
            m_hoverValid = (vx >= r && vy >= r);
            m_hoverViewX = vx;
            m_hoverViewY = vy;
            if (std::fabs(dx) > 1e-6 || std::fabs(dy) > 1e-6) {
                m_pendingPanDx += dx;
                m_pendingPanDy += dy;
                m_renderDirty = true;
                update();
            }
            event->accept();
            return;
        }

        if (m_toolRotating) {
            double dx = vx - m_lastPanX;
            m_lastPanX = vx;
            m_lastPanY = vy;
            double r = EffectiveRulerSize();
            m_hoverValid = (vx >= r && vy >= r);
            m_hoverViewX = vx;
            m_hoverViewY = vy;
            double dRad = dx * 0.005;
            m_rotateDragAccumRad += dRad;
            bool shiftHeld = (event->modifiers() & Qt::ShiftModifier) != 0;
            double stepRad = 0.0;
            if (shiftHeld) {
                double rawDeg = m_rotateStartDeg + m_rotateDragAccumRad * (180.0 / kPi);
                double snappedDeg = std::round(rawDeg / 15.0) * 15.0;
                double deltaDeg = std::fmod(snappedDeg - m_rotateTrackedDeg, 360.0);
                if (deltaDeg > 180.0) deltaDeg -= 360.0;
                if (deltaDeg < -180.0) deltaDeg += 360.0;
                if (std::fabs(deltaDeg) > 1e-4) {
                    stepRad = deltaDeg * (kPi / 180.0);
                    m_rotateTrackedDeg = snappedDeg;
                }
            } else if (std::fabs(dRad) > 1e-6) {
                stepRad = dRad;
                m_rotateTrackedDeg += dRad * (180.0 / kPi);
            }
            if (std::fabs(stepRad) > 1e-6) {
                m_pendingRotateRad += stepRad;
                m_renderDirty = true;
                update();
            }
            event->accept();
            return;
        }

        if (m_pointerDown) {
            uint32_t mods = ConvertModifiers(event->modifiers(), event->buttons());
            DispatchPointer(kPtrMove, vx, vy, 1.0, 0.0, 0.0, 0.0, kDevMouse, mods, EventTimestampMs(event->timestamp()));
            event->accept();
            return;
        }

        HandleHoverMove(pos, event->modifiers(), event->timestamp());
        event->accept();
    }

    void mouseReleaseEvent(QMouseEvent* event) override {
        if (!event) return;
        if ((m_tabletActive || m_touchActive) && event->source() != Qt::MouseEventNotSynthesized) {
            event->accept();
            return;
        }
        if (m_middlePanning || m_toolPanning) {
            m_middlePanning = false;
            m_toolPanning = false;
            m_pendingGestureEndFlush = true;
            UpdateCursor();
            m_renderDirty = true;
            update();
            event->accept();
            return;
        }
        if (m_toolRotating) {
            m_toolRotating = false;
            m_pendingGestureEndFlush = true;
            UpdateCursor();
            m_renderDirty = true;
            update();
            event->accept();
            return;
        }
        if (m_pointerDown) {
            m_pointerDown = false;
            m_isSpraying = false;
            QPointF pos = event->position();
            uint32_t mods = ConvertModifiers(event->modifiers(), event->buttons());
            DispatchPointer(kPtrUp, pos.x(), pos.y(), 0.0, 0.0, 0.0, 0.0, kDevMouse, mods, EventTimestampMs(event->timestamp()));
            SyncTextImeState(misarin_bridge_text_is_editing() != 0);
            UpdateCursor();
            event->accept();
        }
    }

    void mouseUngrabEvent() override {
        bool wasNav = m_middlePanning || m_toolPanning || m_toolRotating;
        m_middlePanning = false;
        m_toolPanning = false;
        m_toolRotating = false;
        if (wasNav) {
            m_pendingGestureEndFlush = true;
            m_renderDirty = true;
        }
        if (m_pointerDown) {
            CancelActivePointer(kDevMouse);
        }
        if (wasNav) {
            UpdateCursor();
            update();
        }
    }

    void wheelEvent(QWheelEvent* event) override {
        if (!event) return;
        QPointF pos = event->position();
        QPoint pixelDelta = event->pixelDelta();
        QPoint angleDelta = event->angleDelta();
        Qt::KeyboardModifiers qmods = event->modifiers();
        bool ctrl = (qmods & Qt::ControlModifier) != 0;
        bool shift = (qmods & Qt::ShiftModifier) != 0;

        double vw = width();
        double vh = height();
        double r = EffectiveRulerSize();
        double paintW = std::max(1.0, vw - r);
        double paintH = std::max(1.0, vh - r);
        double focalDx = pos.x() - (r + paintW * 0.5);
        double focalDy = pos.y() - (r + paintH * 0.5);

        // Precision touchpad 2-finger pan (pixelDelta present, no Ctrl)
        if (!ctrl && !pixelDelta.isNull() && event->phase() != Qt::NoScrollPhase) {
            m_pendingPanDx += static_cast<double>(pixelDelta.x());
            m_pendingPanDy += static_cast<double>(pixelDelta.y());
            if (event->phase() == Qt::ScrollEnd) {
                m_pendingGestureEndFlush = true;
            }
            m_renderDirty = true;
            update();
            event->accept();
            return;
        }

        // Horizontal wheel or Shift + vertical wheel -> smooth horizontal pan
        if (!ctrl && ((angleDelta.x() != 0 && angleDelta.y() == 0) || (shift && angleDelta.y() != 0))) {
            int hDelta = (angleDelta.x() != 0) ? angleDelta.x() : angleDelta.y();
            m_pendingPanDx += static_cast<double>(hDelta) * 0.5;
            m_renderDirty = true;
            update();
            event->accept();
            return;
        }

        int vDelta = angleDelta.y();
        if (vDelta == 0 && !pixelDelta.isNull()) {
            vDelta = pixelDelta.y() * 3;
        }
        if (vDelta == 0) {
            event->ignore();
            return;
        }

        double factor = std::pow(1.12, static_cast<double>(vDelta) / 120.0);
        int absDelta = std::abs(vDelta);
        if (absDelta >= 60 && !ctrl) {
            // Discrete mouse wheel notch -> exponentially damped smooth animation
            m_dampedZoomRemaining = std::clamp(m_dampedZoomRemaining * factor, 0.01, 100.0);
            m_dampedZoomFocalDx = focalDx;
            m_dampedZoomFocalDy = focalDy;
            m_dampedZoomActive = true;
        } else {
            // Precision touchpad / Ctrl+scroll fine delta -> immediate 1:1 zoom
            m_pendingImmediateZoom = std::clamp(m_pendingImmediateZoom * factor, 0.05, 20.0);
            m_immediateZoomFocalDx = focalDx;
            m_immediateZoomFocalDy = focalDy;
        }
        m_renderDirty = true;
        update();
        event->accept();
    }

    void touchEvent(QTouchEvent* event) override {
        if (!event) return;
        auto const& pts = event->points();

        std::vector<QEventPoint> active;
        active.reserve(static_cast<size_t>(pts.size()));
        for (auto const& pt : pts) {
            if (pt.state() != QEventPoint::State::Released) {
                active.push_back(pt);
            }
        }

        double nowMs = NowMs();

        if (event->type() == QEvent::TouchCancel) {
            if (m_touchStrokeActive) {
                m_touchStrokeActive = false;
                CancelActivePointer(kDevTouch);
            }
            if (m_touchGestureActive) {
                m_touchGestureActive = false;
                m_pendingGestureEndFlush = true;
            }
            m_touchActive = false;
            m_touchMaxFingers = 0;
            event->accept();
            return;
        }

        if (active.empty()) {
            // All fingers lifted: check for quick 2-finger tap Undo / 3-finger tap Redo
            if (m_touchGestureActive) {
                double elapsed = nowMs - m_touchGestureStartMs;
                if (elapsed <= 300.0 && m_touchMaxTravel <= 18.0) {
                    if (m_touchMaxFingers == 2) {
                        misarin_bridge_gesture(kGestureTwoFingerTapUndo, 1.0, 0.0, 0.0, 0.0);
                        m_renderDirty = true;
                    } else if (m_touchMaxFingers == 3) {
                        misarin_bridge_gesture(kGestureThreeFingerTapRedo, 1.0, 0.0, 0.0, 0.0);
                        m_renderDirty = true;
                    }
                }
                m_touchGestureActive = false;
                m_pendingGestureEndFlush = true;
                update();
            } else if (m_touchStrokeActive && !pts.isEmpty()) {
                QPointF lp = pts.first().position();
                m_touchStrokeActive = false;
                m_pointerDown = false;
                m_isSpraying = false;
                DispatchPointer(kPtrUp, lp.x(), lp.y(), 0.0, 0.0, 0.0, 0.0, kDevTouch,
                                ConvertModifiers(event->modifiers(), Qt::NoButton), nowMs);
            }
            m_touchActive = false;
            m_touchMaxFingers = 0;
            event->accept();
            return;
        }

        m_touchActive = true;
        int count = static_cast<int>(active.size());
        if (count > m_touchMaxFingers) m_touchMaxFingers = count;

        if (count >= 2) {
            // Transition out of single-finger stroke into multi-finger gesture
            if (m_touchStrokeActive) {
                m_touchStrokeActive = false;
                CancelActivePointer(kDevTouch);
            }

            QPointF p0 = active[0].position();
            QPointF p1 = active[1].position();
            double cx = (p0.x() + p1.x()) * 0.5;
            double cy = (p0.y() + p1.y()) * 0.5;
            double dist = std::max(1.0, std::hypot(p1.x() - p0.x(), p1.y() - p0.y()));
            double angle = std::atan2(p1.y() - p0.y(), p1.x() - p0.x());

            if (!m_touchGestureActive) {
                m_touchGestureActive = true;
                m_touchGestureStartMs = nowMs;
                m_touchMaxTravel = 0.0;
                m_touchStartCentroidX = cx;
                m_touchStartCentroidY = cy;
                m_touchPrevCentroidX = cx;
                m_touchPrevCentroidY = cy;
                m_touchPrevDist = dist;
                m_touchPrevAngle = angle;
            } else if (count == 2) {
                double panDx = cx - m_touchPrevCentroidX;
                double panDy = cy - m_touchPrevCentroidY;
                double scale = std::clamp(dist / std::max(1.0, m_touchPrevDist), 0.25, 4.0);
                double dAngle = angle - m_touchPrevAngle;
                while (dAngle > kPi) dAngle -= 2.0 * kPi;
                while (dAngle < -kPi) dAngle += 2.0 * kPi;

                m_touchMaxTravel = std::max(m_touchMaxTravel,
                                            std::hypot(cx - m_touchStartCentroidX, cy - m_touchStartCentroidY));
                m_touchMaxTravel = std::max(m_touchMaxTravel, std::fabs(dist - m_touchPrevDist));

                m_touchPrevCentroidX = cx;
                m_touchPrevCentroidY = cy;
                m_touchPrevDist = dist;
                m_touchPrevAngle = angle;

                double vw = width();
                double vh = height();
                double r = EffectiveRulerSize();
                double paintW = std::max(1.0, vw - r);
                double paintH = std::max(1.0, vh - r);
                double focalDx = cx - (r + paintW * 0.5);
                double focalDy = cy - (r + paintH * 0.5);

                if (std::fabs(scale - 1.0) > 1e-4 || std::fabs(dAngle) > 1e-4 ||
                    std::fabs(panDx) > 1e-4 || std::fabs(panDy) > 1e-4) {
                    misarin_bridge_gesture_at(kGesturePinchPanRotate, scale, dAngle, panDx, panDy, focalDx, focalDy);
                    m_renderDirty = true;
                    update();
                }
            }
            event->accept();
            return;
        }

        // Single finger touch drawing (only if enabled and not finishing a multi-finger gesture)
        if (m_touchDrawingEnabled && !m_touchGestureActive && count == 1) {
            auto const& pt = active[0];
            QPointF p = pt.position();
            double pressure = (pt.pressure() > 0.0) ? std::clamp(static_cast<double>(pt.pressure()), 0.01, 1.0) : 1.0;
            uint32_t mods = ConvertModifiers(event->modifiers(), Qt::NoButton);

            if (!m_touchStrokeActive) {
                SyncViewportFast();
                double r = EffectiveRulerSize();
                if (p.x() >= r && p.y() >= r) {
                    m_touchStrokeActive = true;
                    m_pointerDown = true;
                    m_isSpraying = (m_activeTool == QStringLiteral("spray"));
                    DispatchPointer(kPtrDown, p.x(), p.y(), pressure, 0.0, 0.0, 0.0, kDevTouch, mods, nowMs);
                }
            } else {
                DispatchPointer(kPtrMove, p.x(), p.y(), pressure, 0.0, 0.0, 0.0, kDevTouch, mods, nowMs);
            }
        }
        event->accept();
    }

    void keyPressEvent(QKeyEvent* event) override {
        if (!event) return;
        int key = event->key();
        Qt::KeyboardModifiers qmods = event->modifiers();
        bool ctrl = (qmods & Qt::ControlModifier) != 0;
        bool shift = (qmods & Qt::ShiftModifier) != 0;
        bool alt = (qmods & Qt::AltModifier) != 0;
        bool meta = (qmods & Qt::MetaModifier) != 0;

        if (misarin_bridge_text_is_editing() != 0) {
            if (HandleTextKeyPress(event)) {
                event->accept();
                return;
            }
            // Prevent Ctrl+Z / Ctrl+Y from leaking to document-level undo/redo during text edit
            if (ctrl && (key == Qt::Key_Z || key == Qt::Key_Y)) {
                event->accept();
                return;
            }
        }

        if (key == Qt::Key_Space && !event->isAutoRepeat() && !ctrl && !alt && !meta) {
            if (!m_spacePressed) {
                m_spacePressed = true;
                UpdateCursor();
                m_renderDirty = true;
                update();
            }
            event->accept();
            return;
        }

        if (ctrl && !alt) {
            if (key == Qt::Key_Z) {
                if (shift) {
                    if (m_actions.redo) m_actions.redo();
                } else {
                    if (m_actions.undo) m_actions.undo();
                }
                event->accept();
                return;
            }
            if (key == Qt::Key_Y && !shift) {
                if (m_actions.redo) m_actions.redo();
                event->accept();
                return;
            }
            if (key == Qt::Key_0) {
                if (m_actions.reset_view) m_actions.reset_view();
                event->accept();
                return;
            }
        }

        QQuickPaintedItem::keyPressEvent(event);
    }

    void keyReleaseEvent(QKeyEvent* event) override {
        if (!event) return;
        if (event->key() == Qt::Key_Space && !event->isAutoRepeat()) {
            if (m_spacePressed || m_middlePanning) {
                bool wasPanning = m_middlePanning;
                m_spacePressed = false;
                m_middlePanning = false;
                if (wasPanning) m_pendingGestureEndFlush = true;
                UpdateCursor();
                m_renderDirty = true;
                update();
                event->accept();
                return;
            }
        }
        QQuickPaintedItem::keyReleaseEvent(event);
    }

    void inputMethodEvent(QInputMethodEvent* event) override {
        if (!event) return;
        if (misarin_bridge_text_is_editing() == 0) {
            m_imeComposing = false;
            event->ignore();
            return;
        }

        bool mutated = false;
        QString commitStr = event->commitString();
        QString preeditStr = event->preeditString();

        // Handle replacement length if requested by IME
        if (event->replacementLength() > 0) {
            float x0 = 0, y0 = 0, x1 = 0, y1 = 0;
            uint32_t selLoc = 0, selLen = 0, mLoc = 0, mLen = 0;
            if (misarin_bridge_text_get_ime_state(&x0, &y0, &x1, &y1, &selLoc, &selLen, &mLoc, &mLen) != 0) {
                int start = std::max(0, static_cast<int>(selLoc) + event->replacementStart());
                misarin_bridge_text_set_selection_utf16(
                    static_cast<uint32_t>(start),
                    static_cast<uint32_t>(event->replacementLength())
                );
                if (commitStr.isEmpty()) {
                    misarin_bridge_text_key_action(TEXT_ACTION_BACKSPACE, 0);
                    mutated = true;
                }
            }
        }

        if (!commitStr.isEmpty()) {
            m_imeComposing = false;
            std::string utf8 = NormalizeLineEndingsToLf(bern::Utf8(commitStr));
            if (!utf8.empty()) {
                if (misarin_bridge_text_insert(reinterpret_cast<uint8_t const*>(utf8.data()), utf8.size()) != 0) {
                    mutated = true;
                }
            }
        }

        if (!preeditStr.isEmpty()) {
            m_imeComposing = true;
            uint32_t selStart = static_cast<uint32_t>(preeditStr.size());
            uint32_t selLen = 0;
            for (auto const& attr : event->attributes()) {
                if (attr.type == QInputMethodEvent::Cursor) {
                    selStart = static_cast<uint32_t>(std::clamp(attr.start, 0, static_cast<int>(preeditStr.size())));
                    selLen = 0;
                } else if (attr.type == QInputMethodEvent::Selection) {
                    selStart = static_cast<uint32_t>(std::clamp(attr.start, 0, static_cast<int>(preeditStr.size())));
                    selLen = static_cast<uint32_t>(std::max(0, attr.length));
                }
            }
            std::string utf8 = NormalizeLineEndingsToLf(bern::Utf8(preeditStr));
            if (misarin_bridge_text_set_preedit(
                    reinterpret_cast<uint8_t const*>(utf8.data()), utf8.size(), selStart, selLen) != 0) {
                mutated = true;
            }
        } else if (m_imeComposing || commitStr.isEmpty()) {
            m_imeComposing = false;
            if (misarin_bridge_text_clear_preedit() != 0) {
                mutated = true;
            }
        }

        if (mutated) {
            m_renderDirty = true;
            update();
            NotifyInputMethodUpdated();
        }
        event->accept();
    }

private:
    double NowMs() const {
        return static_cast<double>(m_clock.nsecsElapsed()) * 1e-6;
    }

    double EventTimestampMs(quint64 rawTs) const {
        return rawTs > 0 ? static_cast<double>(rawTs) : NowMs();
    }

    double EffectiveRulerSize() const {
        return m_showRulers ? kRulerSize : 0.0;
    }

    bool IsNavOverlayHidden() const {
        return m_spacePressed || m_middlePanning || m_toolPanning || m_toolRotating;
    }

    bool IsExternalTextInputFocused() const {
        QQuickWindow* w = window();
        if (!w) return false;
        QQuickItem* focused = w->activeFocusItem();
        if (!focused || focused == this) return false;
        return (focused->flags() & QQuickItem::ItemAcceptsInputMethod) != 0;
    }

    void AttachWindowFilter(QQuickWindow* win) {
        DetachWindowFilter();
        if (win && m_spaceFilter) {
            win->installEventFilter(m_spaceFilter);
            m_filteredWindow = win;
        }
    }

    void DetachWindowFilter() {
        if (m_filteredWindow && m_spaceFilter) {
            m_filteredWindow->removeEventFilter(m_spaceFilter);
        }
        m_filteredWindow = nullptr;
    }

    void BuildCheckerTile() {
        m_checkerTile = QImage(16, 16, QImage::Format_ARGB32_Premultiplied);
        for (int y = 0; y < 16; ++y) {
            uint8_t* row = m_checkerTile.scanLine(y);
            for (int x = 0; x < 16; ++x) {
                bool alt = (((x / 8) ^ (y / 8)) & 1) != 0;
                uint8_t b = alt ? 217u : 245u;
                uint8_t g = alt ? 209u : 242u;
                uint8_t r = alt ? 209u : 242u;
                row[x * 4 + 0] = b;
                row[x * 4 + 1] = g;
                row[x * 4 + 2] = r;
                row[x * 4 + 3] = 255u;
            }
        }
    }

    static int ResolveCanvasFilterTier(
        int64_t mode,
        double effectiveScale,
        uint32_t cw,
        uint32_t ch,
        double rotationDeg
    ) {
        if (mode == 2) return 0;
        double rotRem = std::fmod(std::fmod(rotationDeg, 90.0) + 90.0, 90.0);
        bool isOrthogonal = (rotRem < 0.05 || rotRem > 89.95);
        bool isExactOneToOne = isOrthogonal && (std::fabs(effectiveScale - 1.0) < 0.01);
        if (mode == 0 && std::max(cw, ch) <= 512u) return 0;
        if (effectiveScale >= 2.0) return 0;
        if (isExactOneToOne) return 0;
        if (effectiveScale < 1.0) return 2;
        return 1;
    }

    static std::string NormalizeLineEndingsToLf(std::string const& raw) {
        std::string out;
        out.reserve(raw.size());
        for (size_t i = 0; i < raw.size(); ++i) {
            char c = raw[i];
            if (c == '\r') {
                if (i + 1 < raw.size() && raw[i + 1] == '\n') ++i;
                out.push_back('\n');
            } else {
                out.push_back(c);
            }
        }
        return out;
    }

    uint32_t ConvertModifiers(Qt::KeyboardModifiers qmods, Qt::MouseButtons buttons) const {
        uint32_t m = 0;
        if (qmods & Qt::ShiftModifier) m |= kModShift;
        if (qmods & Qt::AltModifier) m |= kModAlt;
        if (qmods & Qt::ControlModifier) m |= kModCtrl;
        if (qmods & Qt::MetaModifier) m |= kModMeta;
        if (m_spacePressed) m |= kModSpace;
        if (buttons & Qt::RightButton) m |= kModAlt | kModSecondary;
        return m;
    }

    void ViewToCanvas(double vx, double vy, double vw, double vh, double& cxOut, double& cyOut) const {
        double r = EffectiveRulerSize();
        double paintW = std::max(1.0, vw - r);
        double paintH = std::max(1.0, vh - r);
        double cx = r + paintW * 0.5 + m_panX;
        double cy = r + paintH * 0.5 + m_panY;
        double dx = vx - cx;
        double dy = vy - cy;
        double rad = -m_rotationDeg * kPi / 180.0;
        double cosR = std::cos(rad);
        double sinR = std::sin(rad);
        double invZ = 1.0 / std::max(0.05, m_zoom);
        double rx = (dx * cosR - dy * sinR) * invZ;
        double ry = (dx * sinR + dy * cosR) * invZ;
        cxOut = rx + static_cast<double>(m_canvasWidth) * 0.5;
        cyOut = ry + static_cast<double>(m_canvasHeight) * 0.5;
        if (m_mirrorPreview) {
            cxOut = static_cast<double>(m_canvasWidth) - cxOut;
        }
    }

    QPointF CanvasToView(double px, double py, double vw, double vh) const {
        double r = EffectiveRulerSize();
        double paintW = std::max(1.0, vw - r);
        double paintH = std::max(1.0, vh - r);
        double lx = m_mirrorPreview ? (static_cast<double>(m_canvasWidth) - px) : px;
        double ox = (lx - static_cast<double>(m_canvasWidth) * 0.5) * m_zoom;
        double oy = (py - static_cast<double>(m_canvasHeight) * 0.5) * m_zoom;
        double rad = m_rotationDeg * kPi / 180.0;
        double cosR = std::cos(rad);
        double sinR = std::sin(rad);
        return QPointF(
            r + paintW * 0.5 + m_panX + (ox * cosR - oy * sinR),
            r + paintH * 0.5 + m_panY + (ox * sinR + oy * cosR)
        );
    }

    void ReportCanvasViewportIfNeeded(double vw, double vh) {
        if (!std::isfinite(vw) || !std::isfinite(vh) || vw < 1.0 || vh < 1.0) return;
        double r = EffectiveRulerSize();
        if (std::fabs(vw - m_lastReportedViewportW) > 1e-3 ||
            std::fabs(vh - m_lastReportedViewportH) > 1e-3 ||
            std::fabs(r - m_lastReportedViewportRuler) > 1e-3) {
            m_lastReportedViewportW = vw;
            m_lastReportedViewportH = vh;
            m_lastReportedViewportRuler = r;
            misarin_bridge_set_canvas_viewport(vw, vh, r);
        }
    }

    bool MaybeAutoFitViewport(double vw, double vh) {
        ReportCanvasViewportIfNeeded(vw, vh);
        double r = EffectiveRulerSize();
        double paintW = vw - r;
        double paintH = vh - r;
        if (paintW <= 64.0 || paintH <= 64.0) return false;
        if (m_autoFitted && m_lastAutoFitW == m_canvasWidth && m_lastAutoFitH == m_canvasHeight) {
            return false;
        }
        m_autoFitted = true;
        m_lastAutoFitW = m_canvasWidth;
        m_lastAutoFitH = m_canvasHeight;
        return misarin_bridge_fit_view(paintW, paintH) != 0;
    }

    // -------------------------------------------------------------------------
    // 16ms Tick: Gestures, Damped Zoom, Spray, Marching Ants, Caret Blink, Sync
    // -------------------------------------------------------------------------

    void OnTick() {
        double nowMs = NowMs();
        if (!isVisible() || width() < 1.0 || height() < 1.0) {
            m_lastTickMs = 0.0;
            return;
        }

        // Feed frame clock for FPS HUD telemetry
        m_displayedFpsX10 = misarin_bridge_frame_tick(nowMs);

        double dt = (m_lastTickMs > 0.0)
            ? std::clamp((nowMs - m_lastTickMs) * 0.001, 0.001, 0.050)
            : (1.0 / 60.0);
        m_lastTickMs = nowMs;

        bool needPaint = m_renderDirty;
        m_renderDirty = false;

        // 1. Auto-fit viewport on open / canvas resize
        if (m_pendingAutoFit) {
            m_pendingAutoFit = false;
            if (MaybeAutoFitViewport(width(), height())) {
                needPaint = true;
            }
        }

        // 2. Coalesced pan / rotate / immediate zoom / damped smooth wheel zoom
        if (std::fabs(m_pendingPanDx) > 1e-6 || std::fabs(m_pendingPanDy) > 1e-6 ||
            std::fabs(m_pendingRotateRad) > 1e-6) {
            misarin_bridge_gesture_at(kGesturePinchPanRotate, 1.0, m_pendingRotateRad,
                                      m_pendingPanDx, m_pendingPanDy, 0.0, 0.0);
            m_pendingPanDx = 0.0;
            m_pendingPanDy = 0.0;
            m_pendingRotateRad = 0.0;
            needPaint = true;
        }
        if (std::fabs(m_pendingImmediateZoom - 1.0) > 1e-6) {
            misarin_bridge_gesture_at(kGesturePinchPanRotate, m_pendingImmediateZoom, 0.0,
                                      0.0, 0.0, m_immediateZoomFocalDx, m_immediateZoomFocalDy);
            m_pendingImmediateZoom = 1.0;
            needPaint = true;
        }
        if (m_dampedZoomActive) {
            double rem = m_dampedZoomRemaining;
            double step = 1.0;
            if (std::fabs(rem - 1.0) < 0.001) {
                step = rem;
                m_dampedZoomRemaining = 1.0;
                m_dampedZoomActive = false;
                m_pendingGestureEndFlush = true;
            } else {
                double alpha = 1.0 - std::exp(-dt / 0.045);
                step = std::pow(rem, alpha);
                double nextRem = rem / step;
                if (std::fabs(nextRem - 1.0) < 0.001) {
                    step = rem;
                    m_dampedZoomRemaining = 1.0;
                    m_dampedZoomActive = false;
                    m_pendingGestureEndFlush = true;
                } else {
                    m_dampedZoomRemaining = nextRem;
                }
            }
            if (std::fabs(step - 1.0) > 1e-6) {
                misarin_bridge_gesture_at(kGesturePinchPanRotate, step, 0.0, 0.0, 0.0,
                                          m_dampedZoomFocalDx, m_dampedZoomFocalDy);
            }
            needPaint = true;
        }
        if (m_pendingGestureEndFlush && !m_dampedZoomActive) {
            m_pendingGestureEndFlush = false;
            misarin_bridge_gesture_at(kGesturePinchPanRotate, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            needPaint = true;
        }

        // 3. Continuous spray emission while holding pointer stationary
        if ((m_pointerDown || m_tabletActive) &&
            (m_isSpraying || m_bridgeIsSpraying || m_activeTool == QStringLiteral("spray"))) {
            double sprayTsMs = m_lastDispatchTsMs + std::max(0.0, nowMs - m_lastDispatchNowMs);
            if (misarin_bridge_spray_tick(sprayTsMs) != 0) {
                needPaint = true;
            }
        }

        // 4. Marching ants animation (~21 DIP/sec)
        if (m_hasMarchingAnts) {
            m_marchingPhase = std::fmod(m_marchingPhase + dt * 21.0, 10.0);
            needPaint = true;
        }

        // 5. Smooth text caret blink
        if (m_textPreview.active && m_textPreview.hasCaret &&
            (!m_textPreview.hasSelection || m_textPreview.hasPreedit)) {
            bool inTrans = false;
            float probeAlpha = ComputeCaretBlinkAlpha(nowMs, inTrans);
            if (inTrans || std::fabs(probeAlpha - m_lastRenderedCaretAlpha) > 0.005f) {
                needPaint = true;
            }
        }

        // 6. Lock-free revision checks for external Rust state changes
        uint64_t vpRev = misarin_bridge_viewport_revision();
        uint64_t pixRev = misarin_bridge_pixel_revision();
        uint64_t ovRev = misarin_bridge_overlay_revision();
        uint32_t curCanvasRgb = misarin_bridge_dark_canvas_bg_rgb();
        uint32_t curRulerRgb = misarin_bridge_dark_ruler_bg_rgb();

        if (vpRev != m_lastViewportRev ||
            pixRev != m_lastPixelRev ||
            ovRev != m_lastOverlayRev ||
            !m_hasSyncedOverlay ||
            (m_canvasImage.isNull() && !m_triedInitialPixelPull) ||
            curCanvasRgb != m_lastDarkCanvasRgb ||
            curRulerRgb != m_lastDarkRulerRgb) {
            needPaint = true;
        }

        // Keep IME flag synced even if text editing toggled from UI buttons
        bool editingNow = misarin_bridge_text_is_editing() != 0;
        if (editingNow != m_lastTextEditingActive) {
            SyncTextImeState(editingNow);
            needPaint = true;
        }

        if (needPaint) {
            update();
        }
    }

    // -------------------------------------------------------------------------
    // Zero-Copy Dirty-Rect BGRA8 Premultiplied Pixel Sync -> QImage
    // -------------------------------------------------------------------------

    void SyncCanvasPixelsIfDirty() {
        uint64_t pixRev = misarin_bridge_pixel_revision();
        if (!m_canvasImage.isNull() && pixRev == m_lastPixelRev) {
            return;
        }
        if (m_canvasImage.isNull()) {
            misarin_bridge_invalidate_present();
        }

        uint32_t outW = 0, outH = 0, rx = 0, ry = 0, rw = 0, rh = 0;
        uint64_t outPixRev = pixRev;
        int32_t status = m_dirtyBuffer.empty()
            ? misarin_bridge_pull_dirty_bgra_premul(nullptr, 0, &outW, &outH, &rx, &ry, &rw, &rh, &outPixRev)
            : misarin_bridge_pull_dirty_bgra_premul(m_dirtyBuffer.data(), m_dirtyBuffer.size(),
                                                    &outW, &outH, &rx, &ry, &rw, &rh, &outPixRev);
        if (status < 0) {
            m_dirtyBuffer.resize(static_cast<size_t>(-status));
            status = misarin_bridge_pull_dirty_bgra_premul(
                m_dirtyBuffer.data(), m_dirtyBuffer.size(), &outW, &outH, &rx, &ry, &rw, &rh, &outPixRev);
        }

        if (status == 0) {
            m_lastPixelRev = outPixRev;
            m_triedInitialPixelPull = true;
            return;
        }
        if (status < 0 || outW == 0 || outH == 0 || rw == 0 || rh == 0) {
            m_triedInitialPixelPull = true;
            return;
        }

        m_canvasWidth = outW;
        m_canvasHeight = outH;

        bool sizeChanged = (m_canvasImage.isNull() ||
                            static_cast<uint32_t>(m_canvasImage.width()) != outW ||
                            static_cast<uint32_t>(m_canvasImage.height()) != outH);
        if (sizeChanged && status == 1) {
            misarin_bridge_invalidate_present();
            status = misarin_bridge_pull_dirty_bgra_premul(
                m_dirtyBuffer.data(), m_dirtyBuffer.size(), &outW, &outH, &rx, &ry, &rw, &rh, &outPixRev);
            if (status < 0) {
                m_dirtyBuffer.resize(static_cast<size_t>(-status));
                status = misarin_bridge_pull_dirty_bgra_premul(
                    m_dirtyBuffer.data(), m_dirtyBuffer.size(), &outW, &outH, &rx, &ry, &rw, &rh, &outPixRev);
            }
            if (status <= 0 || outW == 0 || outH == 0) return;
        }

        if (sizeChanged) {
            m_canvasImage = QImage(static_cast<int>(outW), static_cast<int>(outH),
                                   QImage::Format_ARGB32_Premultiplied);
        }
        if (m_canvasImage.isNull()) return;

        // Premultiplied BGRA8 in memory == QImage::Format_ARGB32_Premultiplied on little-endian!
        size_t const srcStride = static_cast<size_t>(rw) * 4u;
        size_t const dstStride = static_cast<size_t>(m_canvasImage.bytesPerLine());
        if (status == 2 && rx == 0 && ry == 0 && rw == outW && rh == outH && srcStride == dstStride) {
            std::memcpy(m_canvasImage.bits(), m_dirtyBuffer.data(), srcStride * static_cast<size_t>(outH));
        } else {
            uint32_t maxRows = std::min(rh, outH > ry ? (outH - ry) : 0u);
            uint32_t maxCols = std::min(rw, outW > rx ? (outW - rx) : 0u);
            size_t copyBytes = static_cast<size_t>(maxCols) * 4u;
            for (uint32_t row = 0; row < maxRows; ++row) {
                uint8_t* dstRow = m_canvasImage.scanLine(static_cast<int>(ry + row)) + static_cast<size_t>(rx) * 4u;
                uint8_t const* srcRow = m_dirtyBuffer.data() + static_cast<size_t>(row) * srcStride;
                std::memcpy(dstRow, srcRow, copyBytes);
            }
        }

        m_lastPixelRev = outPixRev;
        m_triedInitialPixelPull = true;
    }

    // -------------------------------------------------------------------------
    // Zero-JSON Viewport Sync + `overlay_rev`-Gated QJsonDocument Parsing
    // -------------------------------------------------------------------------

    void SyncViewportFast() {
        MisarinBridgeViewport vp{};
        if (misarin_bridge_read_viewport(&vp) != 0) {
            bool vpChanged = (vp.viewport_rev != m_lastViewportRev);
            m_zoom = std::max(0.05, vp.zoom);
            m_panX = vp.pan_x;
            m_panY = vp.pan_y;
            m_rotationDeg = vp.rotation_deg;
            if (vp.canvas_w >= 1) m_canvasWidth = vp.canvas_w;
            if (vp.canvas_h >= 1) m_canvasHeight = vp.canvas_h;
            m_showRulers = (vp.flags & kFlagShowRulers) != 0;
            m_overlayPixelGrid = (vp.flags & kFlagShowPixelGrid) != 0;
            m_mirrorPreview = (vp.flags & kFlagMirrorPreview) != 0;
            m_monochromePreview = (vp.flags & kFlagBlackWhitePreview) != 0;
            m_bridgeIsSpraying = (vp.flags & kFlagIsSpraying) != 0;
            m_perfOverlayEnabled = (vp.flags & kFlagPerfOverlay) != 0;
            m_hasViewportData = true;
            m_lastViewportRev = vp.viewport_rev;

            if (!m_hasSyncedOverlay || vp.overlay_rev != m_lastOverlayRev) {
                SyncOverlayIfDirty(false, vp.overlay_rev);
            } else if (vpChanged && m_textPreview.active) {
                NotifyInputMethodUpdated();
            }
        } else {
            uint64_t ovRev = misarin_bridge_overlay_revision();
            if (!m_hasSyncedOverlay || ovRev != m_lastOverlayRev) {
                SyncOverlayIfDirty(false, ovRev);
            }
        }
    }

    static bool TryReadPt2(QJsonValue const& v, Pt2& out) {
        if (!v.isArray()) return false;
        QJsonArray arr = v.toArray();
        if (arr.size() < 2 || !arr[0].isDouble() || !arr[1].isDouble()) return false;
        out.x = arr[0].toDouble();
        out.y = arr[1].toDouble();
        return true;
    }

    static bool TryGetPt2(QJsonObject const& obj, QLatin1String key, Pt2& out) {
        auto it = obj.constFind(key);
        if (it == obj.constEnd()) return false;
        return TryReadPt2(*it, out);
    }

    static bool TryReadCorners4(QJsonObject const& obj, QLatin1String key, std::array<Pt2, 4>& out) {
        auto it = obj.constFind(key);
        if (it == obj.constEnd() || !it->isArray()) return false;
        QJsonArray arr = it->toArray();
        if (arr.size() != 4) return false;
        for (int i = 0; i < 4; ++i) {
            if (!TryReadPt2(arr[i], out[static_cast<size_t>(i)])) return false;
        }
        return true;
    }

    static void ReadPt2List(QJsonObject const& obj, QLatin1String key, std::vector<Pt2>& out) {
        out.clear();
        auto it = obj.constFind(key);
        if (it == obj.constEnd() || !it->isArray()) return;
        QJsonArray arr = it->toArray();
        out.reserve(static_cast<size_t>(arr.size()));
        for (auto const& item : arr) {
            Pt2 p{};
            if (TryReadPt2(item, p)) out.push_back(p);
        }
    }

    void SyncOverlayIfDirty(bool force, uint64_t ovRev) {
        if (!force && m_hasSyncedOverlay && ovRev == m_lastOverlayRev) return;

        int32_t needed = m_jsonBuffer.empty()
            ? misarin_bridge_overlay_json(nullptr, 0)
            : misarin_bridge_overlay_json(m_jsonBuffer.data(), m_jsonBuffer.size());
        if (needed < 0) {
            m_jsonBuffer.resize(static_cast<size_t>(-needed));
            needed = misarin_bridge_overlay_json(m_jsonBuffer.data(), m_jsonBuffer.size());
        }
        if (needed <= 0) {
            m_hasSyncedOverlay = true;
            m_lastOverlayRev = ovRev;
            return;
        }

        QJsonParseError err{};
        QJsonDocument doc = QJsonDocument::fromJson(
            QByteArray::fromRawData(reinterpret_cast<char const*>(m_jsonBuffer.data()), needed), &err
        );
        if (err.error != QJsonParseError::NoError || !doc.isObject()) {
            m_hasSyncedOverlay = true;
            m_lastOverlayRev = ovRev;
            return;
        }
        QJsonObject obj = doc.object();

        if (auto v = obj.value(QLatin1String("canvas_width")); v.isDouble() && v.toDouble() >= 1.0) {
            m_canvasWidth = static_cast<uint32_t>(v.toDouble());
        }
        if (auto v = obj.value(QLatin1String("canvas_height")); v.isDouble() && v.toDouble() >= 1.0) {
            m_canvasHeight = static_cast<uint32_t>(v.toDouble());
        }

        QString prevCursorKind = m_cursorKind;
        bool prevTextActive = m_textPreview.active;
        uint64_t prevTextSessionSeq = m_textPreview.sessionSeq;
        uint64_t prevTextCaretRev = m_textPreview.caretRev;
        QString prevTextHoverCursor = m_textPreview.hoverCursor;

        if (auto v = obj.value(QLatin1String("active_tool")); v.isString()) {
            m_activeTool = v.toString();
        }
        if (auto v = obj.value(QLatin1String("cursor_kind")); v.isString()) {
            m_cursorKind = v.toString();
        }

        if (!m_hasViewportData) {
            if (auto vv = obj.value(QLatin1String("view")); vv.isObject()) {
                QJsonObject v = vv.toObject();
                m_zoom = std::max(0.05, v.value(QLatin1String("zoom")).toDouble(m_zoom));
                m_panX = v.value(QLatin1String("pan_x")).toDouble(m_panX);
                m_panY = v.value(QLatin1String("pan_y")).toDouble(m_panY);
                m_rotationDeg = v.value(QLatin1String("rotation_deg")).toDouble(m_rotationDeg);
                m_overlayPixelGrid = v.value(QLatin1String("pixel_grid_visible")).toBool(m_overlayPixelGrid);
                m_mirrorPreview = v.value(QLatin1String("mirror_preview")).toBool(m_mirrorPreview);
                m_monochromePreview = v.value(QLatin1String("black_white_preview")).toBool(m_monochromePreview);
                m_hasViewportData = true;
            }
        }

        // Perspective lines & handles
        m_perspectiveLines.clear();
        m_perspectiveHandles.clear();
        m_perspectiveVisible = false;
        if (auto pv = obj.value(QLatin1String("perspective")); pv.isObject()) {
            QJsonObject persp = pv.toObject();
            m_perspectiveVisible = persp.value(QLatin1String("visible")).toBool(false);
            if (m_perspectiveVisible) {
                if (auto lv = persp.value(QLatin1String("lines")); lv.isArray()) {
                    QJsonArray lines = lv.toArray();
                    m_perspectiveLines.reserve(static_cast<size_t>(lines.size()));
                    for (auto const& item : lines) {
                        QJsonObject l = item.toObject();
                        m_perspectiveLines.push_back(PerspLine{
                            l.value(QLatin1String("x0")).toDouble(0.0),
                            l.value(QLatin1String("y0")).toDouble(0.0),
                            l.value(QLatin1String("x1")).toDouble(0.0),
                            l.value(QLatin1String("y1")).toDouble(0.0),
                            l.value(QLatin1String("is_horizon")).toBool(false)
                        });
                    }
                }
                if (auto hv = persp.value(QLatin1String("handles")); hv.isArray()) {
                    QJsonArray handles = hv.toArray();
                    m_perspectiveHandles.reserve(static_cast<size_t>(handles.size()));
                    for (auto const& item : handles) {
                        QJsonObject h = item.toObject();
                        m_perspectiveHandles.push_back(Pt2{
                            h.value(QLatin1String("x")).toDouble(0.0),
                            h.value(QLatin1String("y")).toDouble(0.0)
                        });
                    }
                }
            }
        }

        // Symmetry guide lines & axis
        m_symmetryLines.clear();
        m_symmetryVisible = false;
        m_symmetryHasAxis = false;
        if (auto sv = obj.value(QLatin1String("symmetry")); sv.isObject()) {
            QJsonObject sym = sv.toObject();
            m_symmetryVisible = sym.value(QLatin1String("visible")).toBool(false);
            if (m_symmetryVisible) {
                auto axV = sym.value(QLatin1String("axisX"));
                auto ayV = sym.value(QLatin1String("axisY"));
                if (axV.isDouble() && ayV.isDouble()) {
                    double ax = axV.toDouble();
                    double ay = ayV.toDouble();
                    if (std::isfinite(ax) && std::isfinite(ay)) {
                        m_symmetryAxisX = ax;
                        m_symmetryAxisY = ay;
                        m_symmetryHasAxis = true;
                    }
                }
                if (auto lv = sym.value(QLatin1String("lines")); lv.isArray()) {
                    QJsonArray lines = lv.toArray();
                    m_symmetryLines.reserve(static_cast<size_t>(lines.size()));
                    for (auto const& item : lines) {
                        QJsonObject l = item.toObject();
                        m_symmetryLines.push_back(SymmetryLine{
                            l.value(QLatin1String("x0")).toDouble(0.0),
                            l.value(QLatin1String("y0")).toDouble(0.0),
                            l.value(QLatin1String("x1")).toDouble(0.0),
                            l.value(QLatin1String("y1")).toDouble(0.0)
                        });
                    }
                }
            }
        }

        // Selection polygons -> cached canvas-space QPainterPath
        m_selectionPolygons.clear();
        m_cachedSelectionPath = QPainterPath();
        m_cachedSelectionPath.setFillRule(Qt::OddEvenFill);
        m_selectionFillAlpha = 0.0f;
        if (auto av = obj.value(QLatin1String("selection_fill_alpha")); av.isDouble()) {
            double rawA = av.toDouble();
            if (std::isfinite(rawA)) {
                m_selectionFillAlpha = static_cast<float>(std::clamp(rawA, 0.0, 1.0));
            }
        }
        m_hasMarchingAnts = false;
        if (auto pv = obj.value(QLatin1String("selection_polygons")); pv.isArray()) {
            QJsonArray polys = pv.toArray();
            m_selectionPolygons.reserve(static_cast<size_t>(polys.size()));
            for (auto const& pVal : polys) {
                if (!pVal.isArray()) continue;
                QJsonArray poly = pVal.toArray();
                if (poly.size() < 2) continue;
                std::vector<Pt2> pts;
                pts.reserve(static_cast<size_t>(poly.size()));
                for (auto const& ptVal : poly) {
                    Pt2 pt{};
                    if (TryReadPt2(ptVal, pt)) pts.push_back(pt);
                }
                if (pts.size() >= 2) {
                    m_hasMarchingAnts = true;
                    m_cachedSelectionPath.moveTo(pts[0].x, pts[0].y);
                    for (size_t i = 1; i < pts.size(); ++i) {
                        m_cachedSelectionPath.lineTo(pts[i].x, pts[i].y);
                    }
                    m_cachedSelectionPath.closeSubpath();
                    m_selectionPolygons.push_back(std::move(pts));
                }
            }
        }

        // Live selection preview
        m_selectionPreview = SelectionPreview{};
        if (auto spv = obj.value(QLatin1String("selection_preview")); spv.isObject()) {
            QJsonObject sp = spv.toObject();
            m_selectionPreview.active = true;
            m_selectionPreview.shape = sp.value(QLatin1String("shape")).toString(QStringLiteral("rectangle"));
            m_selectionPreview.additive = sp.value(QLatin1String("additive")).toBool(true);
            m_selectionPreview.closed = sp.value(QLatin1String("closed")).toBool(false);
            if (auto bv = sp.value(QLatin1String("bounds")); bv.isArray()) {
                QJsonArray ba = bv.toArray();
                if (ba.size() >= 4) {
                    for (int i = 0; i < 4; ++i) m_selectionPreview.bounds[i] = ba[i].toDouble();
                }
            }
            ReadPt2List(sp, QLatin1String("points"), m_selectionPreview.points);
            m_selectionPreview.hasHover = TryGetPt2(sp, QLatin1String("hover"), m_selectionPreview.hover);
        }

        // Live shape preview
        m_shapePreview = ShapePreview{};
        if (auto shv = obj.value(QLatin1String("shape_preview")); shv.isObject()) {
            QJsonObject shp = shv.toObject();
            m_shapePreview.active = true;
            m_shapePreview.variant = shp.value(QLatin1String("variant")).toString(QStringLiteral("rectangle"));
            m_shapePreview.filled = shp.value(QLatin1String("filled")).toBool(false);
            m_shapePreview.strokeWidth = std::max(1.0, shp.value(QLatin1String("stroke_width")).toDouble(2.0));
            m_shapePreview.colorArgb = static_cast<uint32_t>(shp.value(QLatin1String("color_argb")).toDouble(4278190080.0));
            TryGetPt2(shp, QLatin1String("start"), m_shapePreview.start);
            TryGetPt2(shp, QLatin1String("end"), m_shapePreview.end);
            ReadPt2List(shp, QLatin1String("points"), m_shapePreview.points);
        }

        // Perspective pen preview
        m_perspectivePenPreview = PerspectivePenPreview{};
        if (auto ppv = obj.value(QLatin1String("perspective_pen_preview")); ppv.isObject()) {
            QJsonObject pp = ppv.toObject();
            m_perspectivePenPreview.active = true;
            TryGetPt2(pp, QLatin1String("anchor"), m_perspectivePenPreview.anchor);
            TryGetPt2(pp, QLatin1String("target"), m_perspectivePenPreview.target);
            TryGetPt2(pp, QLatin1String("snapped"), m_perspectivePenPreview.snapped);
            m_perspectivePenPreview.valid = pp.value(QLatin1String("valid")).toBool(false);
        }

        // Free transform quad & handles
        m_freeTransformActive = false;
        m_freeTransformHandles.clear();
        if (auto ftv = obj.value(QLatin1String("free_transform")); ftv.isObject()) {
            QJsonObject ft = ftv.toObject();
            if (ft.value(QLatin1String("active")).toBool(false)) {
                if (TryReadCorners4(ft, QLatin1String("corners"), m_freeTransformCorners)) {
                    m_freeTransformActive = true;
                }
                if (auto hv = ft.value(QLatin1String("handles")); hv.isArray()) {
                    QJsonArray ha = hv.toArray();
                    m_freeTransformHandles.reserve(static_cast<size_t>(ha.size()));
                    for (auto const& item : ha) {
                        QJsonObject h = item.toObject();
                        m_freeTransformHandles.push_back(FtHandle{
                            h.value(QLatin1String("x")).toDouble(0.0),
                            h.value(QLatin1String("y")).toDouble(0.0),
                            h.value(QLatin1String("kind")).toString() == QStringLiteral("Rotation")
                        });
                    }
                }
            }
        }

        // Curve pen committed points
        m_curvePoints.clear();
        if (auto cpv = obj.value(QLatin1String("curve_points")); cpv.isArray()) {
            QJsonArray ca = cpv.toArray();
            m_curvePoints.reserve(static_cast<size_t>(ca.size()));
            for (auto const& item : ca) {
                QJsonObject p = item.toObject();
                m_curvePoints.push_back(Pt2{
                    p.value(QLatin1String("x")).toDouble(0.0),
                    p.value(QLatin1String("y")).toDouble(0.0)
                });
            }
        }

        // Interactive curve pen state
        m_curvePen = CurvePenState{};
        if (auto cpv = obj.value(QLatin1String("curve_pen")); cpv.isObject()) {
            QJsonObject cp = cpv.toObject();
            m_curvePen.active = cp.value(QLatin1String("active")).toBool(false);
            m_curvePen.placing = cp.value(QLatin1String("placing")).toBool(false);
            m_curvePen.hasAnchor = TryGetPt2(cp, QLatin1String("anchor"), m_curvePen.anchor);
            m_curvePen.hasEnd = TryGetPt2(cp, QLatin1String("end"), m_curvePen.end);
            m_curvePen.hasControl = TryGetPt2(cp, QLatin1String("control"), m_curvePen.control);
            ReadPt2List(cp, QLatin1String("preview_points"), m_curvePen.previewPoints);
        }

        // Vector pen state
        m_vectorPen = VectorPenState{};
        if (auto vpv = obj.value(QLatin1String("vector_pen")); vpv.isObject()) {
            QJsonObject vp = vpv.toObject();
            m_vectorPen.active = vp.value(QLatin1String("active")).toBool(false);
            m_vectorPen.closed = vp.value(QLatin1String("closed")).toBool(false);
            if (auto sv = vp.value(QLatin1String("selected")); sv.isDouble()) {
                m_vectorPen.selected = static_cast<int32_t>(sv.toDouble());
            }
            if (auto av = vp.value(QLatin1String("anchors")); av.isArray()) {
                QJsonArray aa = av.toArray();
                m_vectorPen.anchors.reserve(static_cast<size_t>(aa.size()));
                for (auto const& item : aa) {
                    if (!item.isObject()) continue;
                    QJsonObject ao = item.toObject();
                    VectorPenAnchor anc{};
                    if (!TryGetPt2(ao, QLatin1String("pos"), anc.pos)) continue;
                    anc.hasIn = TryGetPt2(ao, QLatin1String("in"), anc.handleIn);
                    anc.hasOut = TryGetPt2(ao, QLatin1String("out"), anc.handleOut);
                    anc.selected = ao.value(QLatin1String("selected")).toBool(false);
                    m_vectorPen.anchors.push_back(anc);
                }
            }
            ReadPt2List(vp, QLatin1String("curve_points"), m_vectorPen.curvePoints);
            ReadPt2List(vp, QLatin1String("rubber_points"), m_vectorPen.rubberPoints);
            m_vectorPen.hoverKind = vp.value(QLatin1String("hover_kind")).toString(QStringLiteral("none"));
            m_vectorPen.hasHoverPoint = TryGetPt2(vp, QLatin1String("hover_point"), m_vectorPen.hoverPoint);
        }

        // Text hover highlight
        m_textHover = TextHover{};
        if (auto thv = obj.value(QLatin1String("text_hover")); thv.isObject()) {
            QJsonObject th = thv.toObject();
            if (auto bv = th.value(QLatin1String("bounds")); bv.isArray()) {
                QJsonArray ba = bv.toArray();
                if (ba.size() >= 4) {
                    m_textHover.active = true;
                    for (int i = 0; i < 4; ++i) m_textHover.bounds[i] = ba[i].toDouble();
                }
            }
            if (TryReadCorners4(th, QLatin1String("corners"), m_textHover.corners)) {
                m_textHover.hasCorners = true;
                m_textHover.active = true;
            }
        }

        // Active text preview overlay
        m_textPreview = TextPreview{};
        if (auto tpv = obj.value(QLatin1String("text_preview")); tpv.isObject()) {
            QJsonObject tp = tpv.toObject();
            m_textPreview.active = tp.value(QLatin1String("active")).toBool(false);
            m_textPreview.sessionSeq = static_cast<uint64_t>(std::max(0.0, tp.value(QLatin1String("session_seq")).toDouble(0.0)));
            TryGetPt2(tp, QLatin1String("origin"), m_textPreview.origin);
            if (auto bv = tp.value(QLatin1String("bounds")); bv.isArray()) {
                QJsonArray ba = bv.toArray();
                if (ba.size() >= 4) {
                    m_textPreview.hasBounds = true;
                    for (int i = 0; i < 4; ++i) m_textPreview.bounds[i] = ba[i].toDouble();
                }
            }
            m_textPreview.hasCorners = TryReadCorners4(tp, QLatin1String("corners"), m_textPreview.corners);
            if (auto cv = tp.value(QLatin1String("caret")); cv.isArray()) {
                QJsonArray ca = cv.toArray();
                Pt2 c0{}, c1{};
                if (ca.size() >= 2 && TryReadPt2(ca[0], c0) && TryReadPt2(ca[1], c1)) {
                    m_textPreview.hasCaret = true;
                    m_textPreview.caret = TextSegment{c0, c1};
                }
            }
            if (auto sqv = tp.value(QLatin1String("selection_quads")); sqv.isArray()) {
                QJsonArray sqa = sqv.toArray();
                m_textPreview.selectionQuads.reserve(static_cast<size_t>(sqa.size()));
                for (auto const& qv : sqa) {
                    if (!qv.isArray()) continue;
                    QJsonArray qa = qv.toArray();
                    if (qa.size() != 4) continue;
                    TextQuad q{};
                    bool ok = true;
                    for (int k = 0; k < 4; ++k) {
                        if (!TryReadPt2(qa[k], q.pts[static_cast<size_t>(k)])) { ok = false; break; }
                    }
                    if (ok) m_textPreview.selectionQuads.push_back(q);
                }
            }
            if (auto ulv = tp.value(QLatin1String("preedit_underlines")); ulv.isArray()) {
                QJsonArray ula = ulv.toArray();
                m_textPreview.preeditUnderlines.reserve(static_cast<size_t>(ula.size()));
                for (auto const& sv : ula) {
                    if (!sv.isArray()) continue;
                    QJsonArray sa = sv.toArray();
                    Pt2 u0{}, u1{};
                    if (sa.size() >= 2 && TryReadPt2(sa[0], u0) && TryReadPt2(sa[1], u1)) {
                        m_textPreview.preeditUnderlines.push_back(TextSegment{u0, u1});
                    }
                }
            }
            if (auto hv = tp.value(QLatin1String("handles")); hv.isArray()) {
                QJsonArray ha = hv.toArray();
                m_textPreview.handles.reserve(static_cast<size_t>(ha.size()));
                for (auto const& item : ha) {
                    if (!item.isObject()) continue;
                    QJsonObject ho = item.toObject();
                    Pt2 hp{};
                    if (TryGetPt2(ho, QLatin1String("pos"), hp)) {
                        m_textPreview.handles.push_back(TextHandle{
                            ho.value(QLatin1String("kind")).toString(), hp
                        });
                    }
                }
            }
            m_textPreview.hoverCursor = tp.value(QLatin1String("hover_cursor")).toString(QStringLiteral("ibeam"));
            m_textPreview.isBoxMode = tp.value(QLatin1String("is_box_mode")).toBool(false);
            m_textPreview.rotationDeg = tp.value(QLatin1String("rotation_deg")).toDouble(0.0);
            m_textPreview.hasPreedit = tp.value(QLatin1String("has_preedit")).toBool(false);
            m_textPreview.hasSelection = tp.value(QLatin1String("has_selection")).toBool(false);
            if (auto cbv = tp.value(QLatin1String("creating_box")); cbv.isArray()) {
                QJsonArray cba = cbv.toArray();
                if (cba.size() >= 4) {
                    m_textPreview.hasCreatingBox = true;
                    for (int i = 0; i < 4; ++i) m_textPreview.creatingBox[i] = cba[i].toDouble();
                }
            }
            m_textPreview.caretRev = static_cast<uint64_t>(std::max(0.0, tp.value(QLatin1String("caret_rev")).toDouble(0.0)));
            m_textPreview.vertical = tp.value(QLatin1String("vertical")).toBool(false);
        }

        // Caret blink anchor reset
        if (m_textPreview.active) {
            if (!m_lastCaretBlinkActive ||
                m_textPreview.sessionSeq != m_lastCaretBlinkSessionSeq ||
                m_textPreview.caretRev != m_lastCaretBlinkRev) {
                m_lastCaretBlinkActive = true;
                m_lastCaretBlinkSessionSeq = m_textPreview.sessionSeq;
                m_lastCaretBlinkRev = m_textPreview.caretRev;
                m_caretBlinkAnchorMs = NowMs();
            }
        } else {
            m_lastCaretBlinkActive = false;
            m_lastCaretBlinkSessionSeq = 0;
            m_lastCaretBlinkRev = 0;
        }

        // Cursor metadata
        if (auto cv = obj.value(QLatin1String("cursor")); cv.isObject()) {
            QJsonObject cur = cv.toObject();
            m_brushResizing = cur.value(QLatin1String("resizing")).toBool(false);
            m_overlayCursorVisible = cur.value(QLatin1String("visible")).toBool(false);
            m_overlayCursorCanvasX = cur.value(QLatin1String("x")).toDouble(m_overlayCursorCanvasX);
            m_overlayCursorCanvasY = cur.value(QLatin1String("y")).toDouble(m_overlayCursorCanvasY);
            m_cursorDiameter = std::max(0.5, cur.value(QLatin1String("diameter")).toDouble(m_cursorDiameter));
            if (m_cursorKind.isEmpty()) {
                m_cursorKind = cur.value(QLatin1String("kind")).toString(QStringLiteral("brush"));
            }
        }

        if (m_cursorKind != prevCursorKind ||
            m_textPreview.active != prevTextActive ||
            m_textPreview.hoverCursor != prevTextHoverCursor) {
            UpdateCursor();
        }
        bool textSessionChanged = (m_textPreview.active != prevTextActive) ||
                                  (m_textPreview.sessionSeq != prevTextSessionSeq);
        if (textSessionChanged || (m_textPreview.active && m_textPreview.caretRev != prevTextCaretRev)) {
            SyncTextImeState(m_textPreview.active && textSessionChanged);
        }

        m_hasSyncedOverlay = true;
        m_lastOverlayRev = ovRev;
    }

    // -------------------------------------------------------------------------
    // Overlays, Rulers & Perf Badge Drawing
    // -------------------------------------------------------------------------

    float ComputeCaretBlinkAlpha(double nowMs, bool& inTransitionOut) const {
        inTransitionOut = false;
        if (!m_textPreview.active || !m_textPreview.hasCaret ||
            (m_textPreview.hasSelection && !m_textPreview.hasPreedit)) {
            return 0.0f;
        }
        double elapsed = std::max(0.0, nowMs - m_caretBlinkAnchorMs);
        double phase = std::fmod(elapsed, kCaretBlinkPeriodMs);
        double fadeStartOff = kCaretBlinkHalfMs - kCaretBlinkFadeMs;
        double fadeStartOn = kCaretBlinkPeriodMs - kCaretBlinkFadeMs;
        if (phase < fadeStartOff) return 1.0f;
        if (phase < kCaretBlinkHalfMs) {
            inTransitionOut = true;
            double t = (phase - fadeStartOff) / kCaretBlinkFadeMs;
            double smooth = t * t * (3.0 - 2.0 * t);
            return static_cast<float>(1.0 - smooth);
        }
        if (phase < fadeStartOn) return 0.0f;
        inTransitionOut = true;
        double t = (phase - fadeStartOn) / kCaretBlinkFadeMs;
        double smooth = t * t * (3.0 - 2.0 * t);
        return static_cast<float>(smooth);
    }

    void DrawOverlays(QPainter* p, double vw, double vh, QTransform const& overlayWorld) const {
        double z = std::max(0.05, m_zoom);

        // 1. Perspective guide lines & vanishing point handles
        if (m_perspectiveVisible) {
            for (auto const& l : m_perspectiveLines) {
                QPointF p0 = CanvasToView(l.x0, l.y0, vw, vh);
                QPointF p1 = CanvasToView(l.x1, l.y1, vw, vh);
                QColor col = l.isHorizon ? QColor(255, 174, 56, 219) : QColor(66, 200, 255, 122);
                p->setPen(QPen(col, l.isHorizon ? 1.5 : 1.0));
                p->drawLine(p0, p1);
            }
            for (auto const& h : m_perspectiveHandles) {
                QPointF pt = CanvasToView(h.x, h.y, vw, vh);
                p->setBrush(QColor(36, 168, 255, 235));
                p->setPen(QPen(QColor(255, 255, 255, 255), 1.5));
                p->drawEllipse(pt, 7.0, 7.0);
            }
        }

        // 1b. Symmetry guide lines & axis reticle
        if (m_symmetryVisible && !m_symmetryLines.empty()) {
            QPen symPen(QColor(56, 189, 248, 199), 1.4);
            symPen.setDashPattern({6.0 / 1.4, 4.0 / 1.4});
            p->setPen(symPen);
            for (auto const& l : m_symmetryLines) {
                p->drawLine(CanvasToView(l.x0, l.y0, vw, vh), CanvasToView(l.x1, l.y1, vw, vh));
            }
            if (m_symmetryHasAxis) {
                QPointF c = CanvasToView(m_symmetryAxisX, m_symmetryAxisY, vw, vh);
                p->setBrush(Qt::NoBrush);
                p->setPen(QPen(QColor(10, 15, 23, 89), 2.6));
                p->drawEllipse(c, 5.0, 5.0);
                p->setPen(QPen(QColor(56, 189, 248, 235), 1.5));
                p->drawEllipse(c, 5.0, 5.0);
                p->setPen(QPen(QColor(56, 189, 248, 235), 1.25));
                p->drawLine(QPointF(c.x() - 3.0, c.y()), QPointF(c.x() + 3.0, c.y()));
                p->drawLine(QPointF(c.x(), c.y() - 3.0), QPointF(c.x(), c.y() + 3.0));
            }
        }

        // 2. Selection marching ants polygons (reused cached canvas-space QPainterPath)
        if (!m_selectionPolygons.empty() && !m_cachedSelectionPath.isEmpty()) {
            double wrapped = std::fmod(m_marchingPhase, 10.0);
            if (wrapped < 0.0) wrapped += 10.0;
            double penW = 1.25 / z;

            p->save();
            p->setTransform(overlayWorld, true);
            if (m_selectionFillAlpha > 0.0f) {
                QColor fillCol(138, 43, 226);
                fillCol.setAlphaF(m_selectionFillAlpha);
                p->fillPath(m_cachedSelectionPath, fillCol);
            }
            p->setBrush(Qt::NoBrush);
            p->setPen(QPen(QColor(255, 255, 255, 245), penW));
            p->drawPath(m_cachedSelectionPath);

            QPen antPen(QColor(16, 16, 20, 245), penW);
            antPen.setDashPattern({5.0 / 1.25, 5.0 / 1.25});
            antPen.setDashOffset(wrapped / 1.25);
            p->setPen(antPen);
            p->drawPath(m_cachedSelectionPath);
            p->restore();
        }

        // 2b. Live selection preview
        if (m_selectionPreview.active) {
            QPen violetDash(QColor(138, 43, 226, 250), 1.5);
            violetDash.setDashPattern({5.0 / 1.5, 4.0 / 1.5});
            violetDash.setJoinStyle(Qt::RoundJoin);

            auto const& pts = m_selectionPreview.points;
            if (m_selectionPreview.shape == QStringLiteral("polygon")) {
                size_t committedCount = pts.size();
                if (m_selectionPreview.hasHover && committedCount >= 2) {
                    auto const& back = pts.back();
                    if (std::fabs(back.x - m_selectionPreview.hover.x) < 1e-3 &&
                        std::fabs(back.y - m_selectionPreview.hover.y) < 1e-3) {
                        committedCount = pts.size() - 1;
                    }
                }
                if (pts.size() >= 3) {
                    QPolygonF fillPoly;
                    fillPoly.reserve(static_cast<qsizetype>(pts.size()));
                    for (auto const& pt : pts) fillPoly.append(CanvasToView(pt.x, pt.y, vw, vh));
                    p->setPen(Qt::NoPen);
                    p->setBrush(QColor(138, 43, 226, 85));
                    p->drawPolygon(fillPoly);
                }
                if (committedCount >= 2) {
                    QPainterPath linePath;
                    linePath.moveTo(CanvasToView(pts[0].x, pts[0].y, vw, vh));
                    for (size_t i = 1; i < committedCount; ++i) {
                        linePath.lineTo(CanvasToView(pts[i].x, pts[i].y, vw, vh));
                    }
                    if (m_selectionPreview.closed) linePath.closeSubpath();
                    p->setBrush(Qt::NoBrush);
                    p->setPen(QPen(QColor(255, 255, 255, 230), 1.5));
                    p->drawPath(linePath);
                    p->setPen(violetDash);
                    p->drawPath(linePath);
                }
                if (m_selectionPreview.hasHover && committedCount >= 1) {
                    QPointF pFrom = CanvasToView(pts[committedCount - 1].x, pts[committedCount - 1].y, vw, vh);
                    QPointF pHover = CanvasToView(m_selectionPreview.hover.x, m_selectionPreview.hover.y, vw, vh);
                    p->setPen(QPen(QColor(255, 255, 255, 217), 1.25));
                    p->drawLine(pFrom, pHover);
                    QPen hoverDash(QColor(172, 108, 242, 245), 1.25);
                    hoverDash.setDashPattern({5.0 / 1.25, 4.0 / 1.25});
                    p->setPen(hoverDash);
                    p->drawLine(pFrom, pHover);
                }
                for (size_t i = 0; i < committedCount; ++i) {
                    QPointF vp = CanvasToView(pts[i].x, pts[i].y, vw, vh);
                    double rad = (i == 0) ? 4.0 : 3.0;
                    p->setBrush(QColor(255, 255, 255, 255));
                    p->setPen(QPen(QColor(138, 43, 226, 255), 1.5));
                    p->drawEllipse(vp, rad, rad);
                }
            } else {
                std::vector<Pt2> polyPts = pts;
                if (polyPts.size() < 3) {
                    double x0 = m_selectionPreview.bounds[0];
                    double y0 = m_selectionPreview.bounds[1];
                    double x1 = m_selectionPreview.bounds[2];
                    double y1 = m_selectionPreview.bounds[3];
                    polyPts = {Pt2{x0, y0}, Pt2{x1, y0}, Pt2{x1, y1}, Pt2{x0, y1}};
                }
                QPolygonF qpoly;
                qpoly.reserve(static_cast<qsizetype>(polyPts.size()));
                for (auto const& pt : polyPts) qpoly.append(CanvasToView(pt.x, pt.y, vw, vh));
                p->setBrush(QColor(138, 43, 226, 85));
                p->setPen(QPen(QColor(255, 255, 255, 230), 1.5));
                p->drawPolygon(qpoly);
                p->setBrush(Qt::NoBrush);
                p->setPen(violetDash);
                p->drawPolygon(qpoly);
            }
        }

        // 2c. Live shape preview
        if (m_shapePreview.active) {
            int a = static_cast<int>((m_shapePreview.colorArgb >> 24) & 0xFFu);
            int rc = static_cast<int>((m_shapePreview.colorArgb >> 16) & 0xFFu);
            int gc = static_cast<int>((m_shapePreview.colorArgb >> 8) & 0xFFu);
            int bc = static_cast<int>(m_shapePreview.colorArgb & 0xFFu);
            double af = static_cast<double>(a) / 255.0;
            double strokeW = std::max(1.0, m_shapePreview.strokeWidth * z);
            bool isLine = (m_shapePreview.variant == QStringLiteral("line"));

            auto const& pts = m_shapePreview.points;
            if (pts.size() >= 2) {
                QPainterPath path;
                path.moveTo(CanvasToView(pts[0].x, pts[0].y, vw, vh));
                for (size_t i = 1; i < pts.size(); ++i) {
                    path.lineTo(CanvasToView(pts[i].x, pts[i].y, vw, vh));
                }
                if (!isLine) path.closeSubpath();

                if (!isLine && m_shapePreview.filled) {
                    QColor fc(rc, gc, bc);
                    fc.setAlphaF(std::max(0.25, af * 0.78));
                    p->fillPath(path, fc);
                    QColor sc(rc, gc, bc);
                    sc.setAlphaF(std::max(0.6, af));
                    p->setBrush(Qt::NoBrush);
                    p->setPen(QPen(sc, 1.25, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                    p->drawPath(path);
                } else {
                    QColor sc(rc, gc, bc);
                    sc.setAlphaF(std::max(0.55, af * 0.90));
                    p->setBrush(Qt::NoBrush);
                    p->setPen(QPen(sc, strokeW, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                    p->drawPath(path);
                }
            } else if (isLine) {
                QColor sc(rc, gc, bc);
                sc.setAlphaF(std::max(0.55, af * 0.90));
                p->setPen(QPen(sc, strokeW, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                p->drawLine(CanvasToView(m_shapePreview.start.x, m_shapePreview.start.y, vw, vh),
                            CanvasToView(m_shapePreview.end.x, m_shapePreview.end.y, vw, vh));
            }
        }

        // 3. Free transform quad + 10 handles
        if (m_freeTransformActive) {
            QPointF vc[4];
            for (int i = 0; i < 4; ++i) {
                vc[i] = CanvasToView(m_freeTransformCorners[static_cast<size_t>(i)].x,
                                     m_freeTransformCorners[static_cast<size_t>(i)].y, vw, vh);
            }
            p->setPen(QPen(QColor(240, 240, 244, 245), 1.5));
            for (int i = 0; i < 4; ++i) {
                p->drawLine(vc[i], vc[(i + 1) % 4]);
            }
            QPointF topMid((vc[0].x() + vc[1].x()) * 0.5, (vc[0].y() + vc[1].y()) * 0.5);
            for (auto const& h : m_freeTransformHandles) {
                QPointF hp = CanvasToView(h.x, h.y, vw, vh);
                if (h.isRotation) {
                    p->setPen(QPen(QColor(42, 134, 250, 242), 1.25));
                    p->drawLine(topMid, hp);
                    p->setBrush(QColor(255, 255, 255, 255));
                    p->setPen(QPen(QColor(42, 134, 250, 255), 1.5));
                    p->drawEllipse(hp, 5.0, 5.0);
                } else {
                    p->setBrush(QColor(255, 255, 255, 255));
                    p->setPen(QPen(QColor(42, 134, 250, 255), 1.5));
                    p->drawRect(QRectF(hp.x() - 4.5, hp.y() - 4.5, 9.0, 9.0));
                }
            }
        }

        // 3b. Perspective pen 2-click alignment preview
        if (m_perspectivePenPreview.active) {
            QPointF pAnchor = CanvasToView(m_perspectivePenPreview.anchor.x, m_perspectivePenPreview.anchor.y, vw, vh);
            QPointF pEnd = CanvasToView(m_perspectivePenPreview.snapped.x, m_perspectivePenPreview.snapped.y, vw, vh);
            QColor lineCol = m_perspectivePenPreview.valid ? QColor(52, 211, 153, 245) : QColor(248, 113, 113, 245);
            p->setPen(QPen(QColor(0, 0, 0, 140), 3.2));
            p->drawLine(pAnchor, pEnd);
            p->setPen(QPen(lineCol, 1.75));
            p->drawLine(pAnchor, pEnd);

            p->setBrush(QColor(255, 255, 255, 245));
            p->setPen(QPen(lineCol, 2.0));
            p->drawEllipse(pAnchor, 5.5, 5.5);

            p->setBrush(lineCol);
            p->setPen(QPen(QColor(255, 255, 255, 242), 1.2));
            p->drawEllipse(pEnd, 3.5, 3.5);
        }

        // 4. Curve pen committed points + interactive preview
        if (!m_curvePoints.empty()) {
            if (m_curvePoints.size() >= 2) {
                p->setPen(QPen(QColor(250, 122, 46, 235), 1.5));
                for (size_t i = 0; i + 1 < m_curvePoints.size(); ++i) {
                    p->drawLine(CanvasToView(m_curvePoints[i].x, m_curvePoints[i].y, vw, vh),
                                CanvasToView(m_curvePoints[i + 1].x, m_curvePoints[i + 1].y, vw, vh));
                }
            }
            for (auto const& pt : m_curvePoints) {
                QPointF vp = CanvasToView(pt.x, pt.y, vw, vh);
                p->setBrush(QColor(255, 255, 255, 255));
                p->setPen(QPen(QColor(250, 122, 46, 255), 1.5));
                p->drawEllipse(vp, 4.0, 4.0);
            }
        }
        if (m_curvePen.active) {
            if (m_curvePen.previewPoints.size() >= 2) {
                QPainterPath path;
                path.moveTo(CanvasToView(m_curvePen.previewPoints[0].x, m_curvePen.previewPoints[0].y, vw, vh));
                for (size_t i = 1; i < m_curvePen.previewPoints.size(); ++i) {
                    path.lineTo(CanvasToView(m_curvePen.previewPoints[i].x, m_curvePen.previewPoints[i].y, vw, vh));
                }
                p->setBrush(Qt::NoBrush);
                p->setPen(QPen(QColor(0, 0, 0, 153), 3.2, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                p->drawPath(path);
                p->setPen(QPen(QColor(250, 122, 46, 250), 1.75, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                p->drawPath(path);
            }
            if (m_curvePen.hasControl) {
                QPointF pCtrl = CanvasToView(m_curvePen.control.x, m_curvePen.control.y, vw, vh);
                QPen ctrlDash(QColor(56, 189, 248, 224), 1.1);
                ctrlDash.setDashPattern({4.0 / 1.1, 3.0 / 1.1});
                p->setPen(ctrlDash);
                if (m_curvePen.hasAnchor) p->drawLine(CanvasToView(m_curvePen.anchor.x, m_curvePen.anchor.y, vw, vh), pCtrl);
                if (m_curvePen.hasEnd) p->drawLine(CanvasToView(m_curvePen.end.x, m_curvePen.end.y, vw, vh), pCtrl);
                p->setBrush(QColor(56, 189, 248, 255));
                p->setPen(QPen(QColor(255, 255, 255, 255), 1.2));
                p->drawRect(QRectF(pCtrl.x() - 3.5, pCtrl.y() - 3.5, 7.0, 7.0));
            }
            auto drawCurveNode = [&](Pt2 const& pt, double rn) {
                QPointF vp = CanvasToView(pt.x, pt.y, vw, vh);
                p->setBrush(QColor(255, 255, 255, 255));
                p->setPen(QPen(QColor(250, 122, 46, 255), 1.6));
                p->drawEllipse(vp, rn, rn);
            };
            if (m_curvePen.hasAnchor) drawCurveNode(m_curvePen.anchor, 4.5);
            if (m_curvePen.hasEnd) drawCurveNode(m_curvePen.end, 4.5);
        }

        // 4b. Photoshop-style vector pen path, handles, anchors & hover feedback
        if (m_vectorPen.active) {
            QColor const psBlue(30, 136, 229, 255);
            if (m_vectorPen.curvePoints.size() >= 2) {
                QPainterPath path;
                path.moveTo(CanvasToView(m_vectorPen.curvePoints[0].x, m_vectorPen.curvePoints[0].y, vw, vh));
                for (size_t i = 1; i < m_vectorPen.curvePoints.size(); ++i) {
                    path.lineTo(CanvasToView(m_vectorPen.curvePoints[i].x, m_vectorPen.curvePoints[i].y, vw, vh));
                }
                p->setBrush(Qt::NoBrush);
                p->setPen(QPen(QColor(255, 255, 255, 140), 2.6, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                p->drawPath(path);
                p->setPen(QPen(psBlue, 1.5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                p->drawPath(path);
            }
            if (m_vectorPen.rubberPoints.size() >= 2) {
                QPainterPath path;
                path.moveTo(CanvasToView(m_vectorPen.rubberPoints[0].x, m_vectorPen.rubberPoints[0].y, vw, vh));
                for (size_t i = 1; i < m_vectorPen.rubberPoints.size(); ++i) {
                    path.lineTo(CanvasToView(m_vectorPen.rubberPoints[i].x, m_vectorPen.rubberPoints[i].y, vw, vh));
                }
                QPen rubPen(QColor(30, 136, 229, 199), 1.3, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
                rubPen.setDashPattern({5.0 / 1.3, 4.0 / 1.3});
                p->setBrush(Qt::NoBrush);
                p->setPen(rubPen);
                p->drawPath(path);
            }
            auto drawVpHandle = [&](QPointF pAnc, QPointF pHandle) {
                p->setPen(QPen(QColor(30, 136, 229, 217), 1.0));
                p->drawLine(pAnc, pHandle);
                p->setBrush(QColor(255, 255, 255, 255));
                p->setPen(QPen(psBlue, 1.3));
                p->drawEllipse(pHandle, 3.2, 3.2);
            };
            for (auto const& anc : m_vectorPen.anchors) {
                QPointF pAnc = CanvasToView(anc.pos.x, anc.pos.y, vw, vh);
                if (anc.hasIn) drawVpHandle(pAnc, CanvasToView(anc.handleIn.x, anc.handleIn.y, vw, vh));
                if (anc.hasOut) drawVpHandle(pAnc, CanvasToView(anc.handleOut.x, anc.handleOut.y, vw, vh));
            }
            for (auto const& anc : m_vectorPen.anchors) {
                QPointF pAnc = CanvasToView(anc.pos.x, anc.pos.y, vw, vh);
                QRectF box(pAnc.x() - 3.0, pAnc.y() - 3.0, 6.0, 6.0);
                if (anc.selected) {
                    p->setBrush(psBlue);
                    p->setPen(QPen(QColor(255, 255, 255, 255), 1.2));
                    p->drawRect(box);
                } else {
                    p->setBrush(QColor(255, 255, 255, 255));
                    p->setPen(QPen(psBlue, 1.4));
                    p->drawRect(box);
                }
            }
            if (m_vectorPen.hasHoverPoint && !m_vectorPen.hoverKind.isEmpty() &&
                m_vectorPen.hoverKind != QStringLiteral("none")) {
                QPointF hp = CanvasToView(m_vectorPen.hoverPoint.x, m_vectorPen.hoverPoint.y, vw, vh);
                if (m_vectorPen.hoverKind == QStringLiteral("close")) {
                    p->setBrush(Qt::NoBrush);
                    p->setPen(QPen(psBlue, 1.8));
                    p->drawEllipse(hp, 7.5, 7.5);
                } else if (m_vectorPen.hoverKind == QStringLiteral("add")) {
                    p->setBrush(QColor(255, 255, 255, 255));
                    p->setPen(QPen(psBlue, 1.3));
                    p->drawEllipse(hp, 4.5, 4.5);
                    p->setPen(QPen(psBlue, 1.2, Qt::SolidLine, Qt::RoundCap));
                    p->drawLine(QPointF(hp.x() - 2.2, hp.y()), QPointF(hp.x() + 2.2, hp.y()));
                    p->drawLine(QPointF(hp.x(), hp.y() - 2.2), QPointF(hp.x(), hp.y() + 2.2));
                } else if (m_vectorPen.hoverKind == QStringLiteral("delete")) {
                    p->setBrush(Qt::NoBrush);
                    p->setPen(QPen(QColor(229, 57, 53, 255), 1.8));
                    p->drawEllipse(hp, 7.0, 7.0);
                } else if (m_vectorPen.hoverKind == QStringLiteral("convert")) {
                    p->setBrush(Qt::NoBrush);
                    p->setPen(QPen(QColor(251, 140, 0, 255), 1.8));
                    p->drawEllipse(hp, 7.0, 7.0);
                } else if (m_vectorPen.hoverKind == QStringLiteral("select")) {
                    p->setBrush(QColor(30, 136, 229, 71));
                    p->setPen(QPen(QColor(30, 136, 229, 217), 1.2));
                    p->drawEllipse(hp, 6.5, 6.5);
                }
            }
        }

        // 5a. Text hover highlight border
        if (m_textHover.active) {
            QPolygonF hPoly;
            if (m_textHover.hasCorners) {
                for (int i = 0; i < 4; ++i) {
                    hPoly.append(CanvasToView(m_textHover.corners[static_cast<size_t>(i)].x,
                                              m_textHover.corners[static_cast<size_t>(i)].y, vw, vh));
                }
            } else {
                hPoly.append(CanvasToView(m_textHover.bounds[0], m_textHover.bounds[1], vw, vh));
                hPoly.append(CanvasToView(m_textHover.bounds[2], m_textHover.bounds[1], vw, vh));
                hPoly.append(CanvasToView(m_textHover.bounds[2], m_textHover.bounds[3], vw, vh));
                hPoly.append(CanvasToView(m_textHover.bounds[0], m_textHover.bounds[3], vw, vh));
            }
            p->setBrush(Qt::NoBrush);
            p->setPen(QPen(QColor(255, 255, 255, 184), 2.2));
            p->drawPolygon(hPoly);
            p->setPen(QPen(QColor(56, 189, 248, 245), 1.0));
            p->drawPolygon(hPoly);
        }

        // 5b. Active text session overlay (box, selection quads, IME underlines, 8+1 handles, blinking caret)
        if (m_textPreview.active) {
            if (m_textPreview.hasCreatingBox) {
                QPolygonF cPoly;
                cPoly.append(CanvasToView(m_textPreview.creatingBox[0], m_textPreview.creatingBox[1], vw, vh));
                cPoly.append(CanvasToView(m_textPreview.creatingBox[2], m_textPreview.creatingBox[1], vw, vh));
                cPoly.append(CanvasToView(m_textPreview.creatingBox[2], m_textPreview.creatingBox[3], vw, vh));
                cPoly.append(CanvasToView(m_textPreview.creatingBox[0], m_textPreview.creatingBox[3], vw, vh));
                p->setBrush(QColor(59, 130, 246, 26));
                p->setPen(QPen(QColor(255, 255, 255, 224), 2.0));
                p->drawPolygon(cPoly);
                QPen cDash(QColor(37, 99, 235, 250), 1.25);
                cDash.setDashPattern({5.0 / 1.25, 4.0 / 1.25});
                p->setBrush(Qt::NoBrush);
                p->setPen(cDash);
                p->drawPolygon(cPoly);
            }

            bool haveViewCorners = m_textPreview.hasCorners || m_textPreview.hasBounds;
            QPointF viewCorners[4];
            if (m_textPreview.hasCorners) {
                for (int i = 0; i < 4; ++i) {
                    viewCorners[i] = CanvasToView(m_textPreview.corners[static_cast<size_t>(i)].x,
                                                  m_textPreview.corners[static_cast<size_t>(i)].y, vw, vh);
                }
            } else if (m_textPreview.hasBounds) {
                viewCorners[0] = CanvasToView(m_textPreview.bounds[0], m_textPreview.bounds[1], vw, vh);
                viewCorners[1] = CanvasToView(m_textPreview.bounds[2], m_textPreview.bounds[1], vw, vh);
                viewCorners[2] = CanvasToView(m_textPreview.bounds[2], m_textPreview.bounds[3], vw, vh);
                viewCorners[3] = CanvasToView(m_textPreview.bounds[0], m_textPreview.bounds[3], vw, vh);
            }

            if (haveViewCorners) {
                // Selection quads
                if (!m_textPreview.selectionQuads.empty()) {
                    p->setPen(Qt::NoPen);
                    p->setBrush(QColor(37, 99, 235, 71));
                    for (auto const& q : m_textPreview.selectionQuads) {
                        QPolygonF sp;
                        for (int k = 0; k < 4; ++k) {
                            sp.append(CanvasToView(q.pts[static_cast<size_t>(k)].x,
                                                   q.pts[static_cast<size_t>(k)].y, vw, vh));
                        }
                        p->drawPolygon(sp);
                    }
                }

                // Text box boundary
                QPolygonF boxPoly;
                for (int i = 0; i < 4; ++i) boxPoly.append(viewCorners[i]);
                if (m_textPreview.isBoxMode) {
                    p->setPen(Qt::NoPen);
                    p->setBrush(QColor(59, 130, 246, 8));
                    p->drawPolygon(boxPoly);
                }
                p->setBrush(Qt::NoBrush);
                p->setPen(QPen(QColor(255, 255, 255, m_textPreview.isBoxMode ? 224 : 204),
                               m_textPreview.isBoxMode ? 2.0 : 1.6));
                p->drawPolygon(boxPoly);
                if (m_textPreview.isBoxMode) {
                    QPen boxDash(QColor(37, 99, 235, 245), 1.2);
                    boxDash.setDashPattern({6.0 / 1.2, 3.0 / 1.2});
                    p->setPen(boxDash);
                    p->drawPolygon(boxPoly);
                } else {
                    QPen ptDash(QColor(59, 130, 246, 224), 1.0);
                    ptDash.setDashPattern({4.0, 4.0});
                    p->setPen(ptDash);
                    p->drawPolygon(boxPoly);
                }

                // IME preedit underlines
                if (!m_textPreview.preeditUnderlines.empty()) {
                    for (auto const& seg : m_textPreview.preeditUnderlines) {
                        QPointF u0 = CanvasToView(seg.p0.x, seg.p0.y, vw, vh);
                        QPointF u1 = CanvasToView(seg.p1.x, seg.p1.y, vw, vh);
                        p->setPen(QPen(QColor(255, 255, 255, 219), 3.2, Qt::SolidLine, Qt::RoundCap));
                        p->drawLine(u0, u1);
                        p->setPen(QPen(QColor(37, 99, 235, 250), 2.0, Qt::SolidLine, Qt::RoundCap));
                        p->drawLine(u0, u1);
                    }
                }

                // 8+1 vector transform handles
                if (!m_textPreview.handles.empty()) {
                    QPointF topMid((viewCorners[0].x() + viewCorners[1].x()) * 0.5,
                                   (viewCorners[0].y() + viewCorners[1].y()) * 0.5);
                    for (auto const& h : m_textPreview.handles) {
                        if (h.kind == QStringLiteral("rotate")) {
                            QPointF rp = CanvasToView(h.pos.x, h.pos.y, vw, vh);
                            p->setPen(QPen(QColor(255, 255, 255, 214), 2.4));
                            p->drawLine(topMid, rp);
                            p->setPen(QPen(QColor(37, 99, 235, 240), 1.1));
                            p->drawLine(topMid, rp);
                            break;
                        }
                    }
                    for (auto const& h : m_textPreview.handles) {
                        QPointF hp = CanvasToView(h.pos.x, h.pos.y, vw, vh);
                        if (h.kind == QStringLiteral("rotate")) {
                            p->setBrush(QColor(255, 255, 255, 255));
                            p->setPen(QPen(QColor(37, 99, 235, 255), 1.4));
                            p->drawEllipse(hp, 4.5, 4.5);
                            p->setPen(Qt::NoPen);
                            p->setBrush(QColor(37, 99, 235, 255));
                            p->drawEllipse(hp, 1.4, 1.4);
                        } else {
                            p->setBrush(QColor(255, 255, 255, 255));
                            p->setPen(QPen(QColor(37, 99, 235, 255), 1.3));
                            p->drawRect(QRectF(hp.x() - 3.5, hp.y() - 3.5, 7.0, 7.0));
                        }
                    }
                } else {
                    for (int i = 0; i < 4; ++i) {
                        p->setBrush(QColor(255, 255, 255, 255));
                        p->setPen(QPen(QColor(37, 99, 235, 255), 1.3));
                        p->drawRect(QRectF(viewCorners[i].x() - 3.5, viewCorners[i].y() - 3.5, 7.0, 7.0));
                    }
                }

                // Dual-layer smooth blinking vector caret
                if ((!m_textPreview.hasSelection || m_textPreview.hasPreedit) &&
                    m_textPreview.hasCaret &&
                    m_currentCaretAlpha > 0.01f) {
                    QPointF c0 = CanvasToView(m_textPreview.caret.p0.x, m_textPreview.caret.p0.y, vw, vh);
                    QPointF c1 = CanvasToView(m_textPreview.caret.p1.x, m_textPreview.caret.p1.y, vw, vh);
                    QColor halo(255, 255, 255);
                    halo.setAlphaF(0.90 * m_currentCaretAlpha);
                    QColor core(24, 92, 232);
                    core.setAlphaF(m_currentCaretAlpha);
                    p->setPen(QPen(halo, 3.2, Qt::SolidLine, Qt::RoundCap));
                    p->drawLine(c0, c1);
                    p->setPen(QPen(core, 1.8, Qt::SolidLine, Qt::RoundCap));
                    p->drawLine(c0, c1);
                }
            }
        }

        // 6. Tool-aware cursor overlay
        if (m_hoverValid && !IsNavOverlayHidden()) {
            QPointF center(m_hoverViewX, m_hoverViewY);
            if (m_brushResizing) {
                center = CanvasToView(m_overlayCursorCanvasX, m_overlayCursorCanvasY, vw, vh);
            }
            if (m_cursorKind == QStringLiteral("brush")) {
                double screenDiam = (std::isfinite(m_cursorDiameter) && m_cursorDiameter > 0.0)
                    ? (m_cursorDiameter * z) : 1.0;
                double radius = std::max(0.5, screenDiam * 0.5);
                double outerR = radius + 1.0;
                double innerR = std::max(radius - 1.0, 0.0);
                p->setBrush(Qt::NoBrush);
                p->setPen(QPen(QColor(255, 255, 255, 255), 1.0));
                p->drawEllipse(center, outerR, outerR);
                p->setPen(QPen(QColor(0, 0, 0, 255), 1.0));
                p->drawEllipse(center, radius, radius);
                if (innerR > 0.0) {
                    p->setPen(QPen(QColor(255, 255, 255, 255), 1.0));
                    p->drawEllipse(center, innerR, innerR);
                } else {
                    p->fillRect(QRectF(center.x() - 0.5, center.y() - 0.5, 1.0, 1.0), QColor(255, 255, 255, 255));
                }
            } else if (m_cursorKind == QStringLiteral("crosshair") ||
                       m_cursorKind == QStringLiteral("eyedropper") ||
                       m_cursorKind == QStringLiteral("bucket") ||
                       m_cursorKind == QStringLiteral("wand")) {
                constexpr double kGap = 3.0;
                constexpr double kArm = 10.0;
                auto drawCross = [&](QColor const& col, double w) {
                    p->setPen(QPen(col, w));
                    p->drawLine(QPointF(center.x() - kArm, center.y()), QPointF(center.x() - kGap, center.y()));
                    p->drawLine(QPointF(center.x() + kGap, center.y()), QPointF(center.x() + kArm, center.y()));
                    p->drawLine(QPointF(center.x(), center.y() - kArm), QPointF(center.x(), center.y() - kGap));
                    p->drawLine(QPointF(center.x(), center.y() + kGap), QPointF(center.x(), center.y() + kArm));
                };
                drawCross(QColor(0, 0, 0, 199), 2.5);
                drawCross(QColor(255, 255, 255, 245), 1.1);
                p->setPen(Qt::NoPen);
                p->setBrush(QColor(255, 255, 255, 245));
                p->drawEllipse(center, 1.25, 1.25);
            }
        }
    }

    static double SelectRulerStep(double z) {
        static constexpr double kSteps[] = {
            1, 2, 5, 10, 20, 25, 50, 100, 200, 400, 500, 800, 1000, 2000, 4000, 8000
        };
        double safeZ = std::max(0.05, z);
        for (double s : kSteps) {
            if (s * safeZ >= 72.0) return s;
        }
        return 8000.0;
    }

    void DrawRulers(QPainter* p, double vw, double vh, uint32_t rulerRgb) const {
        if (!m_showRulers || vw <= kRulerSize || vh <= kRulerSize) return;
        double r = kRulerSize;
        double paintW = vw - r;
        double paintH = vh - r;
        double z = std::max(0.05, m_zoom);
        double step = SelectRulerStep(z);
        int subCount = (step >= 4.0) ? ((static_cast<int>(step) % 4 == 0) ? 4 : 5) : 1;
        double subStep = step / static_cast<double>(subCount);

        int rv = static_cast<int>(rulerRgb & 0xFFu);
        QColor bgCol = m_isDark ? QColor(rv, rv, rv, 255) : QColor(229, 229, 233, 255);
        QColor borderCol = m_isDark ? QColor(std::min(255, rv + 36), std::min(255, rv + 36), std::min(255, rv + 36), 255)
                                    : QColor(188, 188, 198, 255);
        QColor majorCol = m_isDark ? QColor(std::min(255, rv + 64), std::min(255, rv + 64), std::min(255, rv + 64), 255)
                                   : QColor(142, 142, 152, 255);
        QColor minorCol = m_isDark ? QColor(std::min(255, rv + 30), std::min(255, rv + 30), std::min(255, rv + 30), 255)
                                   : QColor(184, 184, 194, 255);
        QColor textCol = m_isDark ? QColor(std::min(255, rv + 128), std::min(255, rv + 128), std::min(255, rv + 128), 255)
                                  : QColor(82, 82, 92, 255);

        QFont rulerFont(QStringLiteral("monospace"));
        rulerFont.setStyleHint(QFont::Monospace);
        rulerFont.setPixelSize(9);

        // Background strips
        p->fillRect(QRectF(0.0, 0.0, vw, r), bgCol);
        p->fillRect(QRectF(0.0, r, r, vh - r), bgCol);

        // Top ruler
        {
            p->save();
            p->setClipRect(QRectF(r, 0.0, vw - r, r));
            p->setRenderHint(QPainter::Antialiasing, false);
            p->setFont(rulerFont);
            double originX = r + paintW * 0.5 + m_panX - static_cast<double>(m_canvasWidth) * 0.5 * z;
            double startX = std::floor(((r - originX) / z) / step) * step - step;
            double endX = std::ceil(((vw - originX) / z) / step) * step + step;

            if (subCount > 1) {
                p->setPen(QPen(minorCol, 1.0));
                for (double cxVal = startX; cxVal <= endX; cxVal += step) {
                    for (int s = 1; s < subCount; ++s) {
                        double sx = std::round(originX + (cxVal + static_cast<double>(s) * subStep) * z) + 0.5;
                        if (sx < r || sx > vw) continue;
                        double tickH = (subCount == 4 && s == 2) ? 5.0 : 3.0;
                        p->drawLine(QPointF(sx, r - tickH), QPointF(sx, r));
                    }
                }
            }
            for (double cxVal = startX; cxVal <= endX; cxVal += step) {
                double sx = std::round(originX + cxVal * z) + 0.5;
                if (sx < r || sx > vw) continue;
                p->setPen(QPen(majorCol, 1.0));
                p->drawLine(QPointF(sx, r - 7.0), QPointF(sx, r));
                if (sx + 20.0 < vw) {
                    double displayVal = m_mirrorPreview ? (static_cast<double>(m_canvasWidth) - cxVal) : cxVal;
                    p->setPen(textCol);
                    p->drawText(QRectF(sx + 2.5, 0.5, 48.0, 12.0), Qt::AlignLeft | Qt::AlignTop,
                                QString::number(static_cast<qlonglong>(std::llround(displayVal))));
                }
            }
            p->restore();
        }

        // Left ruler (-90 deg rotated vertical digits)
        {
            p->save();
            p->setClipRect(QRectF(0.0, r, r, vh - r));
            p->setRenderHint(QPainter::Antialiasing, false);
            p->setFont(rulerFont);
            double originY = r + paintH * 0.5 + m_panY - static_cast<double>(m_canvasHeight) * 0.5 * z;
            double startY = std::floor(((r - originY) / z) / step) * step - step;
            double endY = std::ceil(((vh - originY) / z) / step) * step + step;

            if (subCount > 1) {
                p->setPen(QPen(minorCol, 1.0));
                for (double cyVal = startY; cyVal <= endY; cyVal += step) {
                    for (int s = 1; s < subCount; ++s) {
                        double sy = std::round(originY + (cyVal + static_cast<double>(s) * subStep) * z) + 0.5;
                        if (sy < r || sy > vh) continue;
                        double tickW = (subCount == 4 && s == 2) ? 5.0 : 3.0;
                        p->drawLine(QPointF(r - tickW, sy), QPointF(r, sy));
                    }
                }
            }
            for (double cyVal = startY; cyVal <= endY; cyVal += step) {
                double sy = std::round(originY + cyVal * z) + 0.5;
                if (sy < r || sy > vh) continue;
                p->setPen(QPen(majorCol, 1.0));
                p->drawLine(QPointF(r - 7.0, sy), QPointF(r, sy));
                if (sy > r + 18.0) {
                    p->save();
                    p->translate(1.5, sy - 2.5);
                    p->rotate(-90.0);
                    p->setPen(textCol);
                    p->drawText(QRectF(0.0, 0.0, 48.0, 12.0), Qt::AlignLeft | Qt::AlignTop,
                                QString::number(static_cast<qlonglong>(std::llround(cyVal))));
                    p->restore();
                }
            }
            p->restore();
        }

        // Crisp dividers + "px" corner
        p->setRenderHint(QPainter::Antialiasing, false);
        p->setPen(QPen(borderCol, 1.0));
        p->drawLine(QPointF(0.0, r - 0.5), QPointF(vw, r - 0.5));
        p->drawLine(QPointF(r - 0.5, 0.0), QPointF(r - 0.5, vh));

        QFont cornerFont = rulerFont;
        cornerFont.setPixelSize(8);
        p->setFont(cornerFont);
        p->setPen(textCol);
        p->drawText(QRectF(0.0, 0.0, r, r), Qt::AlignCenter, QStringLiteral("px"));

        // 1px live hover hairlines on both rulers
        if (m_hoverValid) {
            QColor curCol = m_isDark ? QColor(255, 255, 255, 242) : QColor(17, 17, 21, 235);
            p->setPen(QPen(curCol, 1.0));
            if (m_hoverViewX >= r && m_hoverViewX <= vw) {
                double hx = std::round(m_hoverViewX) + 0.5;
                p->drawLine(QPointF(hx, 0.0), QPointF(hx, r));
            }
            if (m_hoverViewY >= r && m_hoverViewY <= vh) {
                double hy = std::round(m_hoverViewY) + 0.5;
                p->drawLine(QPointF(0.0, hy), QPointF(r, hy));
            }
        }
    }

    void DrawPerfOverlayBadge(QPainter* p, double vw, double vh) const {
        if (!m_perfOverlayEnabled || m_displayedFpsX10 == 0) return;
        double r = EffectiveRulerSize();
        if (vw < r + 90.0 || vh < r + 30.0) return;

        QString text = QString::number(static_cast<double>(m_displayedFpsX10) / 10.0, 'f', 1) + QStringLiteral(" FPS");
        QFont f(QStringLiteral("monospace"));
        f.setStyleHint(QFont::Monospace);
        f.setPixelSize(10);
        QFontMetricsF fm(f);
        double pillW = fm.horizontalAdvance(text) + 14.0;
        double pillH = 20.0;
        QRectF pill(vw - pillW - 8.0, r + 8.0, pillW, pillH);

        p->setRenderHint(QPainter::Antialiasing, true);
        p->setBrush(m_isDark ? QColor(20, 20, 26, 199) : QColor(242, 242, 247, 219));
        p->setPen(QPen(m_isDark ? QColor(255, 255, 255, 36) : QColor(0, 0, 0, 31), 1.0));
        p->drawRoundedRect(pill, 4.0, 4.0);

        p->setFont(f);
        p->setPen(m_isDark ? QColor(220, 220, 226, 255) : QColor(42, 42, 48, 255));
        p->drawText(pill, Qt::AlignCenter, text);
    }

    // -------------------------------------------------------------------------
    // Input Dispatch, Stylus Tablet, Cursor & Text IME Helpers
    // -------------------------------------------------------------------------

    void DispatchPointer(
        uint32_t kind,
        double vx,
        double vy,
        double pressure,
        double tiltX,
        double tiltY,
        double barrelRotDeg,
        uint32_t devType,
        uint32_t mods,
        double tsMs
    ) {
        double r = EffectiveRulerSize();
        bool prevHoverValid = m_hoverValid;
        double prevHoverX = m_hoverViewX;
        double prevHoverY = m_hoverViewY;
        m_hoverValid = (vx >= r && vy >= r);
        m_hoverViewX = vx;
        m_hoverViewY = vy;
        bool hoverMoved = (m_hoverValid != prevHoverValid) ||
            (m_hoverValid && (std::fabs(m_hoverViewX - prevHoverX) >= 0.25 ||
                              std::fabs(m_hoverViewY - prevHoverY) >= 0.25));

        double cx = 0.0, cy = 0.0;
        ViewToCanvas(vx, vy, width(), height(), cx, cy);
        m_cursorCanvasX = cx;
        m_cursorCanvasY = cy;

        double nowMs = NowMs();
        if (kind == kPtrDown || kind == kPtrMove) {
            m_lastDispatchTsMs = tsMs;
            m_lastDispatchNowMs = nowMs;
        }

        int32_t changed = misarin_bridge_pointer_event_ext(
            kind, cx, cy, pressure, tiltX, tiltY, barrelRotDeg, devType, mods, tsMs
        );
        if (changed != 0 || (kind == kPtrHover && hoverMoved)) {
            m_renderDirty = true;
            update();
        }
    }

    void CancelActivePointer(uint32_t devType) {
        m_pointerDown = false;
        m_isSpraying = false;
        misarin_bridge_pointer_event(kPtrCancel, 0.0, 0.0, 0.0, 0.0, 0.0, devType, 0, NowMs());
        m_renderDirty = true;
        update();
    }

    void HandleHoverMove(QPointF const& pos, Qt::KeyboardModifiers qmods, quint64 ts) {
        uint32_t mods = ConvertModifiers(qmods, Qt::NoButton);
        DispatchPointer(kPtrHover, pos.x(), pos.y(), 0.0, 0.0, 0.0, 0.0, kDevMouse, mods, EventTimestampMs(ts));
        if ((m_textPreview.active && m_textPreview.hoverCursor != m_lastTextHoverCursor) ||
            (m_cursorKind == QStringLiteral("text") && IsHoveringActiveTextBounds() != m_lastHoverInTextBounds)) {
            UpdateCursor();
        }
    }

    void HandleMousePress(QMouseEvent* event) {
        if (!IsExternalTextInputFocused()) {
            forceActiveFocus();
        }
        QPointF pos = event->position();
        SyncViewportFast();
        double r = EffectiveRulerSize();
        if (pos.x() < r || pos.y() < r) {
            return;
        }

        Qt::MouseButton btn = event->button();
        if (btn == Qt::MiddleButton || m_spacePressed) {
            m_middlePanning = true;
            m_lastPanX = pos.x();
            m_lastPanY = pos.y();
            UpdateCursor();
            m_renderDirty = true;
            update();
            event->accept();
            return;
        }
        if (btn == Qt::LeftButton && m_activeTool == QStringLiteral("hand")) {
            m_toolPanning = true;
            m_lastPanX = pos.x();
            m_lastPanY = pos.y();
            UpdateCursor();
            m_renderDirty = true;
            update();
            event->accept();
            return;
        }
        if (btn == Qt::LeftButton && m_activeTool == QStringLiteral("rotate")) {
            m_toolRotating = true;
            m_lastPanX = pos.x();
            m_lastPanY = pos.y();
            m_rotateStartDeg = m_rotationDeg;
            m_rotateTrackedDeg = m_rotationDeg;
            m_rotateDragAccumRad = 0.0;
            UpdateCursor();
            m_renderDirty = true;
            update();
            event->accept();
            return;
        }

        // Multi-click detection (double=word, triple=line, quad=all) during active text editing
        if (btn == Qt::LeftButton) {
            double clickNowMs = NowMs();
            double dblWindowMs = 450.0;
            if (auto* hints = QGuiApplication::styleHints()) {
                if (hints->mouseDoubleClickInterval() > 0) {
                    dblWindowMs = static_cast<double>(hints->mouseDoubleClickInterval());
                }
            }
            bool sameSpot = std::fabs(pos.x() - m_lastLeftClickViewX) <= 6.0 &&
                            std::fabs(pos.y() - m_lastLeftClickViewY) <= 6.0;
            if (m_leftClickCount > 0 && (clickNowMs - m_lastLeftClickMs) <= dblWindowMs && sameSpot) {
                m_leftClickCount = std::min(4u, m_leftClickCount + 1u);
            } else {
                m_leftClickCount = 1u;
            }
            m_lastLeftClickMs = clickNowMs;
            m_lastLeftClickViewX = pos.x();
            m_lastLeftClickViewY = pos.y();

            if (misarin_bridge_text_is_editing() != 0 && m_leftClickCount >= 2u) {
                double cx = 0.0, cy = 0.0;
                ViewToCanvas(pos.x(), pos.y(), width(), height(), cx, cy);
                uint32_t mods = ConvertModifiers(event->modifiers(), Qt::NoButton);
                if (misarin_bridge_text_pointer_click(cx, cy, m_leftClickCount, mods) != 0) {
                    m_renderDirty = true;
                    update();
                }
                SyncTextImeState(true);
                UpdateCursor();
                event->accept();
                return;
            }
        } else {
            m_leftClickCount = 0;
        }

        m_pointerDown = true;
        m_isSpraying = (m_activeTool == QStringLiteral("spray"));
        uint32_t mods = ConvertModifiers(event->modifiers(), event->buttons());
        if (btn == Qt::RightButton) mods |= kModAlt | kModSecondary;
        DispatchPointer(kPtrDown, pos.x(), pos.y(), 1.0, 0.0, 0.0, 0.0, kDevMouse, mods, EventTimestampMs(event->timestamp()));
        if (misarin_bridge_text_is_editing() != 0) {
            SyncTextImeState(true);
            UpdateCursor();
        }
        event->accept();
    }

    void HandleTabletEvent(QTabletEvent* ev, uint32_t kind) {
        QPointF pos = ev->position();
        double vx = pos.x();
        double vy = pos.y();
        double tsMs = EventTimestampMs(ev->timestamp());

        if (kind == kPtrDown) {
            if (!IsExternalTextInputFocused()) {
                forceActiveFocus();
            }
            SyncViewportFast();
            double r = EffectiveRulerSize();
            if (vx < r || vy < r) return;

            if (ev->button() == Qt::MiddleButton || m_spacePressed) {
                m_tabletActive = true;
                m_middlePanning = true;
                m_lastPanX = vx;
                m_lastPanY = vy;
                UpdateCursor();
                m_renderDirty = true;
                update();
                return;
            }
            if (ev->button() != Qt::RightButton && m_activeTool == QStringLiteral("hand")) {
                m_tabletActive = true;
                m_toolPanning = true;
                m_lastPanX = vx;
                m_lastPanY = vy;
                UpdateCursor();
                m_renderDirty = true;
                update();
                return;
            }
            if (ev->button() != Qt::RightButton && m_activeTool == QStringLiteral("rotate")) {
                m_tabletActive = true;
                m_toolRotating = true;
                m_lastPanX = vx;
                m_lastPanY = vy;
                m_rotateStartDeg = m_rotationDeg;
                m_rotateTrackedDeg = m_rotationDeg;
                m_rotateDragAccumRad = 0.0;
                UpdateCursor();
                m_renderDirty = true;
                update();
                return;
            }
            m_tabletActive = true;
            m_pointerDown = true;
            m_isSpraying = (m_activeTool == QStringLiteral("spray"));
        } else if (kind == kPtrMove && (m_middlePanning || m_toolPanning)) {
            double dx = vx - m_lastPanX;
            double dy = vy - m_lastPanY;
            m_lastPanX = vx;
            m_lastPanY = vy;
            m_pendingPanDx += dx;
            m_pendingPanDy += dy;
            m_renderDirty = true;
            update();
            return;
        } else if (kind == kPtrMove && m_toolRotating) {
            double dx = vx - m_lastPanX;
            m_lastPanX = vx;
            m_lastPanY = vy;
            double dRad = dx * 0.005;
            m_rotateDragAccumRad += dRad;
            bool shiftHeld = (ev->modifiers() & Qt::ShiftModifier) != 0;
            double stepRad = 0.0;
            if (shiftHeld) {
                double rawDeg = m_rotateStartDeg + m_rotateDragAccumRad * (180.0 / kPi);
                double snappedDeg = std::round(rawDeg / 15.0) * 15.0;
                double deltaDeg = std::fmod(snappedDeg - m_rotateTrackedDeg, 360.0);
                if (deltaDeg > 180.0) deltaDeg -= 360.0;
                if (deltaDeg < -180.0) deltaDeg += 360.0;
                if (std::fabs(deltaDeg) > 1e-4) {
                    stepRad = deltaDeg * (kPi / 180.0);
                    m_rotateTrackedDeg = snappedDeg;
                }
            } else if (std::fabs(dRad) > 1e-6) {
                stepRad = dRad;
                m_rotateTrackedDeg += dRad * (180.0 / kPi);
            }
            if (std::fabs(stepRad) > 1e-6) {
                m_pendingRotateRad += stepRad;
                m_renderDirty = true;
                update();
            }
            return;
        } else if (kind == kPtrUp) {
            m_tabletActive = false;
            if (m_middlePanning || m_toolPanning || m_toolRotating) {
                m_middlePanning = false;
                m_toolPanning = false;
                m_toolRotating = false;
                m_pendingGestureEndFlush = true;
                UpdateCursor();
                m_renderDirty = true;
                update();
                return;
            }
            m_pointerDown = false;
            m_isSpraying = false;
        }

        bool isEraser = (ev->pointingDevice() != nullptr &&
                         ev->pointingDevice()->pointerType() == QPointingDevice::PointerType::Eraser);
        uint32_t devType = isEraser ? kDevStylusEraser : kDevStylus;

        double pressure = 1.0;
        if (kind == kPtrUp) {
            pressure = 0.0;
        } else if (m_stylusPressureEnabled) {
            pressure = std::clamp(static_cast<double>(ev->pressure()), 0.0, 1.0);
        }

        double tiltX = std::clamp(static_cast<double>(ev->xTilt()) / 90.0, -1.0, 1.0);
        double tiltY = std::clamp(static_cast<double>(ev->yTilt()) / 90.0, -1.0, 1.0);
        double barrelRot = std::isfinite(static_cast<double>(ev->rotation()))
            ? static_cast<double>(ev->rotation()) : 0.0;

        uint32_t mods = ConvertModifiers(ev->modifiers(), ev->buttons());
        if (ev->button() == Qt::RightButton) mods |= kModAlt | kModSecondary;

        DispatchPointer(kind, vx, vy, pressure, tiltX, tiltY, barrelRot, devType, mods, tsMs);
        if (kind == kPtrDown || kind == kPtrUp) {
            SyncTextImeState(misarin_bridge_text_is_editing() != 0);
            UpdateCursor();
        }
    }

    bool IsHoveringActiveTextBounds() const {
        if (!m_textPreview.active || !m_hoverValid) return false;
        double minX = std::min(m_textPreview.bounds[0], m_textPreview.bounds[2]);
        double maxX = std::max(m_textPreview.bounds[0], m_textPreview.bounds[2]);
        double minY = std::min(m_textPreview.bounds[1], m_textPreview.bounds[3]);
        double maxY = std::max(m_textPreview.bounds[1], m_textPreview.bounds[3]);
        return m_cursorCanvasX >= minX && m_cursorCanvasX <= maxX &&
               m_cursorCanvasY >= minY && m_cursorCanvasY <= maxY;
    }

    void UpdateCursor() {
        bool inTextBounds = IsHoveringActiveTextBounds();
        m_lastHoverInTextBounds = inTextBounds;
        m_lastTextHoverCursor = m_textPreview.hoverCursor;

        Qt::CursorShape shape = Qt::ArrowCursor;
        if (m_middlePanning || m_toolPanning) {
            shape = Qt::ClosedHandCursor;
        } else if (m_spacePressed || m_cursorKind == QStringLiteral("hand")) {
            shape = Qt::OpenHandCursor;
        } else if (m_toolRotating || m_cursorKind == QStringLiteral("rotate")) {
            shape = Qt::SizeAllCursor;
        } else if (m_textPreview.active) {
            if (m_textPreview.hoverCursor == QStringLiteral("move")) shape = Qt::SizeAllCursor;
            else if (m_textPreview.hoverCursor == QStringLiteral("resize_ew")) shape = Qt::SizeHorCursor;
            else if (m_textPreview.hoverCursor == QStringLiteral("resize_ns")) shape = Qt::SizeVerCursor;
            else if (m_textPreview.hoverCursor == QStringLiteral("resize_nwse")) shape = Qt::SizeFDiagCursor;
            else if (m_textPreview.hoverCursor == QStringLiteral("resize_nesw")) shape = Qt::SizeBDiagCursor;
            else if (m_textPreview.hoverCursor == QStringLiteral("rotate")) shape = Qt::PointingHandCursor;
            else shape = Qt::IBeamCursor;
        } else if (m_cursorKind == QStringLiteral("text")) {
            shape = inTextBounds ? Qt::SizeAllCursor : Qt::IBeamCursor;
        } else if (m_cursorKind == QStringLiteral("crosshair") ||
                   m_cursorKind == QStringLiteral("eyedropper") ||
                   m_cursorKind == QStringLiteral("bucket") ||
                   m_cursorKind == QStringLiteral("wand")) {
            shape = Qt::CrossCursor;
        } else if (m_cursorKind == QStringLiteral("brush")) {
            shape = Qt::BlankCursor;
        }

        if (shape != m_lastCursorShape) {
            m_lastCursorShape = shape;
            setCursor(QCursor(shape));
        }
    }

    QRectF ComputeImeCursorRect() const {
        double vw = width();
        double vh = height();
        if (vw < 1.0 || vh < 1.0) return QRectF(0.0, 0.0, 2.0, 20.0);

        float x0 = 0.0f, y0 = 0.0f, x1 = 0.0f, y1 = 0.0f;
        uint32_t selLoc = 0, selLen = 0, mLoc = 0, mLen = 0;
        double cx0 = 0.0, cy0 = 0.0, cx1 = 0.0, cy1 = 0.0;
        if (misarin_bridge_text_get_ime_state(&x0, &y0, &x1, &y1, &selLoc, &selLen, &mLoc, &mLen) != 0) {
            cx0 = x0; cy0 = y0; cx1 = x1; cy1 = y1;
        } else if (m_textPreview.hasCaret) {
            cx0 = m_textPreview.caret.p0.x; cy0 = m_textPreview.caret.p0.y;
            cx1 = m_textPreview.caret.p1.x; cy1 = m_textPreview.caret.p1.y;
        } else {
            return QRectF(0.0, 0.0, 2.0, 20.0);
        }

        QPointF v0 = CanvasToView(cx0, cy0, vw, vh);
        QPointF v1 = CanvasToView(cx1, cy1, vw, vh);
        double caretH = std::hypot(v1.x() - v0.x(), v1.y() - v0.y());
        double boxH = std::clamp(caretH, 14.0, 64.0);
        double left = std::clamp(std::min(v0.x(), v1.x()), 0.0, std::max(0.0, vw - 4.0));
        double top = std::clamp(std::min(v0.y(), v1.y()), 0.0, std::max(0.0, vh - boxH));
        return QRectF(left, top, 2.0, boxH);
    }

    static QString ReadBridgeTextContent() {
        int32_t probe = misarin_bridge_text_get_content_utf8(nullptr, 0);
        if (probe >= 0) return QString();
        std::string buf(static_cast<size_t>(-probe), '\0');
        int32_t written = misarin_bridge_text_get_content_utf8(reinterpret_cast<uint8_t*>(buf.data()), buf.size());
        if (written <= 0) return QString();
        return QString::fromUtf8(buf.data(), written);
    }

    void NotifyInputMethodUpdated() const {
        if (auto* im = QGuiApplication::inputMethod()) {
            im->update(Qt::ImEnabled | Qt::ImCursorRectangle | Qt::ImSurroundingText |
                       Qt::ImCursorPosition | Qt::ImAnchorPosition | Qt::ImCurrentSelection);
        }
    }

    void SyncTextImeState(bool focusCanvas) {
        bool editing = misarin_bridge_text_is_editing() != 0;
        bool wasEditing = m_lastTextEditingActive;
        m_lastTextEditingActive = editing;

        setFlag(QQuickItem::ItemAcceptsInputMethod, editing);
        if (editing) {
            if (m_spacePressed) {
                m_spacePressed = false;
                UpdateCursor();
            }
            if ((focusCanvas || !wasEditing) && !IsExternalTextInputFocused()) {
                forceActiveFocus();
            }
            NotifyInputMethodUpdated();
        } else if (wasEditing) {
            m_imeComposing = false;
            if (auto* im = QGuiApplication::inputMethod()) {
                im->reset();
                im->update(Qt::ImEnabled);
            }
        }
    }

    bool CopySelectionToClipboard(bool cut) {
        int32_t probe = misarin_bridge_text_copy_selection(nullptr, 0, 0);
        if (probe >= 0) return false;
        std::string buf(static_cast<size_t>(-probe), '\0');
        int32_t written = misarin_bridge_text_copy_selection(
            reinterpret_cast<uint8_t*>(buf.data()), buf.size(), cut ? 1 : 0
        );
        if (written <= 0) return false;
        if (auto* cb = QGuiApplication::clipboard()) {
            cb->setText(QString::fromUtf8(buf.data(), written));
        }
        if (cut) {
            m_renderDirty = true;
            update();
            NotifyInputMethodUpdated();
        }
        return true;
    }

    bool PasteFromClipboard() {
        if (misarin_bridge_text_is_editing() == 0) return false;
        auto* cb = QGuiApplication::clipboard();
        if (!cb) return false;
        QString text = cb->text();
        if (text.isEmpty()) return false;
        std::string utf8 = NormalizeLineEndingsToLf(bern::Utf8(text));
        if (utf8.empty()) return false;
        if (misarin_bridge_text_insert(reinterpret_cast<uint8_t const*>(utf8.data()), utf8.size()) != 0) {
            m_renderDirty = true;
            update();
            NotifyInputMethodUpdated();
            return true;
        }
        return false;
    }

    void DispatchTextKeyAction(uint32_t actionCode, uint32_t mods) {
        if (misarin_bridge_text_key_action(actionCode, mods) != 0) {
            m_renderDirty = true;
            update();
        }
        SyncTextImeState(false);
        UpdateCursor();
    }

    bool HandleTextKeyPress(QKeyEvent* event) {
        if (m_imeComposing) return false;

        int key = event->key();
        Qt::KeyboardModifiers qmods = event->modifiers();
        bool shift = (qmods & Qt::ShiftModifier) != 0;
        bool alt = (qmods & Qt::AltModifier) != 0;
        bool ctrl = (qmods & Qt::ControlModifier) != 0;
        bool meta = (qmods & Qt::MetaModifier) != 0;
        uint32_t mods = ConvertModifiers(qmods, Qt::NoButton);

        // Alt+Ctrl+Arrows: letter spacing & line height
        if (alt && ctrl && !meta) {
            if (key == Qt::Key_Left) { DispatchTextKeyAction(TEXT_ACTION_DECREASE_LETTER_SPACING, mods); return true; }
            if (key == Qt::Key_Right) { DispatchTextKeyAction(TEXT_ACTION_INCREASE_LETTER_SPACING, mods); return true; }
            if (key == Qt::Key_Up) { DispatchTextKeyAction(TEXT_ACTION_DECREASE_LINE_HEIGHT, mods); return true; }
            if (key == Qt::Key_Down) { DispatchTextKeyAction(TEXT_ACTION_INCREASE_LINE_HEIGHT, mods); return true; }
        }

        // Ctrl shortcuts
        if (ctrl && !alt && !meta) {
            if (key == Qt::Key_Return || key == Qt::Key_Enter) {
                DispatchTextKeyAction(TEXT_ACTION_COMMIT, 0);
                return true;
            }
            if (shift) {
                if (key == Qt::Key_Z) { DispatchTextKeyAction(TEXT_ACTION_REDO, 0); return true; }
                if (key == Qt::Key_Less || key == Qt::Key_Comma) { DispatchTextKeyAction(TEXT_ACTION_DECREASE_FONT_SIZE, 0); return true; }
                if (key == Qt::Key_Greater || key == Qt::Key_Period) { DispatchTextKeyAction(TEXT_ACTION_INCREASE_FONT_SIZE, 0); return true; }
                if (key == Qt::Key_X) { DispatchTextKeyAction(TEXT_ACTION_TOGGLE_STRIKETHROUGH, 0); return true; }
            } else {
                switch (key) {
                case Qt::Key_A: DispatchTextKeyAction(TEXT_ACTION_SELECT_ALL, 0); return true;
                case Qt::Key_C: CopySelectionToClipboard(false); return true;
                case Qt::Key_X: CopySelectionToClipboard(true); return true;
                case Qt::Key_V: PasteFromClipboard(); return true;
                case Qt::Key_Z: DispatchTextKeyAction(TEXT_ACTION_UNDO, 0); return true;
                case Qt::Key_Y: DispatchTextKeyAction(TEXT_ACTION_REDO, 0); return true;
                case Qt::Key_B: DispatchTextKeyAction(TEXT_ACTION_TOGGLE_BOLD, 0); return true;
                case Qt::Key_I: DispatchTextKeyAction(TEXT_ACTION_TOGGLE_ITALIC, 0); return true;
                case Qt::Key_U: DispatchTextKeyAction(TEXT_ACTION_TOGGLE_UNDERLINE, 0); return true;
                default: break;
                }
            }
        }

        // Navigation & editing keys
        if (!alt && !meta) {
            switch (key) {
            case Qt::Key_Left:      DispatchTextKeyAction(TEXT_ACTION_LEFT, mods); return true;
            case Qt::Key_Right:     DispatchTextKeyAction(TEXT_ACTION_RIGHT, mods); return true;
            case Qt::Key_Up:        DispatchTextKeyAction(TEXT_ACTION_UP, mods); return true;
            case Qt::Key_Down:      DispatchTextKeyAction(TEXT_ACTION_DOWN, mods); return true;
            case Qt::Key_Home:      DispatchTextKeyAction(ctrl ? TEXT_ACTION_DOC_START : TEXT_ACTION_HOME, mods); return true;
            case Qt::Key_End:       DispatchTextKeyAction(ctrl ? TEXT_ACTION_DOC_END : TEXT_ACTION_END, mods); return true;
            case Qt::Key_Backspace: DispatchTextKeyAction(TEXT_ACTION_BACKSPACE, mods); return true;
            case Qt::Key_Delete:    DispatchTextKeyAction(TEXT_ACTION_DELETE, mods); return true;
            case Qt::Key_Enter:     DispatchTextKeyAction(!shift ? TEXT_ACTION_COMMIT : TEXT_ACTION_NEWLINE, mods); return true;
            case Qt::Key_Return:    DispatchTextKeyAction(TEXT_ACTION_NEWLINE, mods); return true;
            case Qt::Key_Tab:       if (!ctrl) { DispatchTextKeyAction(TEXT_ACTION_TAB, mods); return true; } break;
            case Qt::Key_Escape:    DispatchTextKeyAction(TEXT_ACTION_CANCEL, 0); return true;
            default: break;
            }
        }

        // Direct printable character input (when not using IME composition)
        if (!ctrl && !alt && !meta) {
            QString text = event->text();
            if (!text.isEmpty() && text[0].unicode() >= 0x20 && text[0].unicode() != 0x7F) {
                std::string utf8 = NormalizeLineEndingsToLf(bern::Utf8(text));
                if (!utf8.empty()) {
                    if (misarin_bridge_text_insert(reinterpret_cast<uint8_t const*>(utf8.data()), utf8.size()) != 0) {
                        m_renderDirty = true;
                        update();
                        NotifyInputMethodUpdated();
                    }
                    return true;
                }
            }
        }
        return false;
    }

    // Core & Qt ownership
    Actions m_actions;
    QElapsedTimer m_clock;
    QTimer* m_timer = nullptr;
    SpaceKeyFilter* m_spaceFilter = nullptr;
    QPointer<QQuickWindow> m_filteredWindow;

    // Canvas pixel & checkerboard buffers
    QImage m_canvasImage;
    QImage m_checkerTile;
    std::vector<uint8_t> m_dirtyBuffer;
    std::vector<uint8_t> m_jsonBuffer;

    // Revisions & sync state
    uint64_t m_lastPixelRev = 0;
    uint64_t m_lastViewportRev = 0;
    uint64_t m_lastOverlayRev = 0;
    bool m_hasSyncedOverlay = false;
    bool m_triedInitialPixelPull = false;
    bool m_autoFitted = false;
    bool m_pendingAutoFit = true;
    bool m_renderDirty = true;
    uint32_t m_lastAutoFitW = 0;
    uint32_t m_lastAutoFitH = 0;
    double m_lastReportedViewportW = -1.0;
    double m_lastReportedViewportH = -1.0;
    double m_lastReportedViewportRuler = -1.0;
    double m_lastTickMs = 0.0;
    uint32_t m_displayedFpsX10 = 0;

    // Reactive props & theme state
    bool m_isDark = true;
    int64_t m_lastPropRevision = -1;
    double m_lastPropZoom = -1.0;
    double m_lastPropRot = -9999.0;
    double m_lastPropDarkBrightness = -1.0;
    uint32_t m_propCanvasWidth = 1024;
    uint32_t m_propCanvasHeight = 1024;
    bool m_propShowPixelGrid = false;
    bool m_touchDrawingEnabled = true;
    bool m_stylusPressureEnabled = true;
    int64_t m_canvasFilterMode = 0;

    // Authoritative viewport & display flags
    bool m_hasViewportData = false;
    double m_zoom = 1.0;
    double m_panX = 0.0;
    double m_panY = 0.0;
    double m_rotationDeg = 0.0;
    uint32_t m_canvasWidth = 1024;
    uint32_t m_canvasHeight = 1024;
    bool m_showRulers = true;
    bool m_overlayPixelGrid = false;
    bool m_monochromePreview = false;
    bool m_mirrorPreview = false;
    bool m_bridgeIsSpraying = false;
    bool m_perfOverlayEnabled = false;
    uint32_t m_lastDarkCanvasRgb = 0x282828;
    uint32_t m_lastDarkRulerRgb = 0x323232;

    // Gestures & smooth damped wheel zoom
    double m_pendingPanDx = 0.0;
    double m_pendingPanDy = 0.0;
    double m_pendingRotateRad = 0.0;
    double m_pendingImmediateZoom = 1.0;
    double m_immediateZoomFocalDx = 0.0;
    double m_immediateZoomFocalDy = 0.0;
    double m_dampedZoomRemaining = 1.0;
    double m_dampedZoomFocalDx = 0.0;
    double m_dampedZoomFocalDy = 0.0;
    bool m_dampedZoomActive = false;
    bool m_pendingGestureEndFlush = false;

    // Pointer / tablet / touch / nav state
    bool m_hoverValid = false;
    double m_hoverViewX = 0.0;
    double m_hoverViewY = 0.0;
    double m_cursorCanvasX = 0.0;
    double m_cursorCanvasY = 0.0;
    bool m_pointerDown = false;
    bool m_isSpraying = false;
    bool m_middlePanning = false;
    bool m_toolPanning = false;
    bool m_toolRotating = false;
    bool m_spacePressed = false;
    bool m_tabletProximity = false;
    bool m_tabletActive = false;
    bool m_touchActive = false;
    bool m_touchStrokeActive = false;
    bool m_touchGestureActive = false;
    int m_touchMaxFingers = 0;
    double m_touchGestureStartMs = 0.0;
    double m_touchMaxTravel = 0.0;
    double m_touchStartCentroidX = 0.0;
    double m_touchStartCentroidY = 0.0;
    double m_touchPrevCentroidX = 0.0;
    double m_touchPrevCentroidY = 0.0;
    double m_touchPrevDist = 1.0;
    double m_touchPrevAngle = 0.0;

    double m_lastPanX = 0.0;
    double m_lastPanY = 0.0;
    double m_rotateStartDeg = 0.0;
    double m_rotateTrackedDeg = 0.0;
    double m_rotateDragAccumRad = 0.0;
    double m_lastDispatchTsMs = 0.0;
    double m_lastDispatchNowMs = 0.0;
    double m_lastLeftClickMs = 0.0;
    double m_lastLeftClickViewX = 0.0;
    double m_lastLeftClickViewY = 0.0;
    uint32_t m_leftClickCount = 0;

    // Cursor & IME state
    Qt::CursorShape m_lastCursorShape = Qt::ArrowCursor;
    bool m_lastHoverInTextBounds = false;
    QString m_lastTextHoverCursor = QStringLiteral("ibeam");
    bool m_lastTextEditingActive = false;
    bool m_imeComposing = false;

    // Cached overlay geometry
    QString m_activeTool = QStringLiteral("pen");
    QString m_cursorKind = QStringLiteral("brush");
    bool m_perspectiveVisible = false;
    std::vector<PerspLine> m_perspectiveLines;
    std::vector<Pt2> m_perspectiveHandles;
    bool m_symmetryVisible = false;
    bool m_symmetryHasAxis = false;
    double m_symmetryAxisX = 0.0;
    double m_symmetryAxisY = 0.0;
    std::vector<SymmetryLine> m_symmetryLines;
    std::vector<std::vector<Pt2>> m_selectionPolygons;
    QPainterPath m_cachedSelectionPath;
    float m_selectionFillAlpha = 0.0f;
    SelectionPreview m_selectionPreview;
    ShapePreview m_shapePreview;
    PerspectivePenPreview m_perspectivePenPreview;
    bool m_freeTransformActive = false;
    std::array<Pt2, 4> m_freeTransformCorners{};
    std::vector<FtHandle> m_freeTransformHandles;
    std::vector<Pt2> m_curvePoints;
    CurvePenState m_curvePen;
    VectorPenState m_vectorPen;
    TextPreview m_textPreview;
    TextHover m_textHover;
    bool m_lastCaretBlinkActive = false;
    uint64_t m_lastCaretBlinkSessionSeq = 0;
    uint64_t m_lastCaretBlinkRev = 0;
    double m_caretBlinkAnchorMs = 0.0;
    float m_currentCaretAlpha = 1.0f;
    float m_lastRenderedCaretAlpha = 1.0f;
    bool m_overlayCursorVisible = false;
    bool m_brushResizing = false;
    double m_overlayCursorCanvasX = 0.0;
    double m_overlayCursorCanvasY = 0.0;
    double m_cursorDiameter = 8.0;
    double m_marchingPhase = 0.0;
    bool m_hasMarchingAnts = false;
};

inline bool SpaceKeyFilter::eventFilter(QObject*, QEvent* event) {
    return m_owner ? m_owner->HandleWindowFilterEvent(event) : false;
}

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    auto* item = new CanvasSurfaceItem(actions);

    bern::Reactive::Run([weak = QPointer<CanvasSurfaceItem>(item), props, theme]() {
        if (!weak) return;
        weak->SyncProps(
            theme.is_dark(),
            props.canvas_width(),
            props.canvas_height(),
            props.zoom(),
            props.rotation_deg(),
            props.revision(),
            props.show_pixel_grid(),
            props.monochrome_preview(),
            props.mirror_preview(),
            props.touch_drawing_enabled(),
            props.stylus_pressure_enabled(),
            props.dark_brightness(),
            props.canvas_filter_mode()
        );
    });

    return item;
}
