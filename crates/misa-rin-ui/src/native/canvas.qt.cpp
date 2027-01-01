// Co-located Qt 6 Quick GPU-first (`QQuickItem` + Qt 6 RHI Scene Graph `QSGNode`)
// high-refresh painting canvas surface (`id: canvas_surface`) with seamless
// automatic CPU `QPainter` fallback, featuring:
//   1. GPU-first Scene Graph pipeline (auto-selects Linux OpenGL / Vulkan RHI via
//      `QSGRendererInterface`) with 512x512 bordered incremental GPU tile textures
//      (zero seams, O(dirty tiles) upload), lazy incremental CPU-backed polyphase
//      mipmap overview for zoom-out (`effective_scale < 1.0`), GPU world transform
//      matrix, tiled GPU checkerboard, GPU drop shadow, GPU pixel grid & border,
//      and 1-draw-call GPU brush/crosshair cursor (`QSGVertexColorMaterial`).
//   2. Display VSync (`QQuickWindow::frameSwapped`) high-refresh pacing (120/144/
//      240Hz capable, breaking the 60Hz `QTimer` ceiling) + immediate low-latency
//      input-driven redraws and idle low-power heartbeat.
//   3. Zero-overhead on-demand vector overlay (`CanvasOverlayItem`, hidden when
//      no active vector overlay is present) + independent 18px top/left ruler
//      strips (`CanvasTopRulerItem` / `CanvasLeftRulerItem`) modeled after GTK.
//   4. Seamless automatic CPU `QPainter` fallback (`CanvasCpuFallbackItem`) when
//      Qt Quick runs on a software renderer, `MISARIN_QT_CANVAS_SOFTWARE=1` is set,
//      or GPU texture upload fails, with accurate `misarin_bridge_set_render_backend`
//      telemetry.
//   5. Full Qt 6 `QTabletEvent` stylus pressure/tilt/barrel-rotation/eraser input,
//      mouse/hover/wheel/touch input, Spacebar window-level grab pan, and native
//      Qt 6 `inputMethodEvent`/`inputMethodQuery` IME composition + candidate box.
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
float misarin_bridge_live_brush_cursor_diameter();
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
int32_t misarin_bridge_is_freehand_stroke_active();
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

// -----------------------------------------------------------------------------
// Lazy Incremental CPU-Backed Mipmap Pyramid (Even 2x2 Box / Odd 3-Tap Polyphase)
// Preserves premultiplied BGRA8 invariant (B, G, R <= A), matching GTK gl_renderer.
// -----------------------------------------------------------------------------

class CanvasMipPyramid {
public:
    static constexpr int kMaxMipLevels = 4;

    void Reset(uint32_t baseW, uint32_t baseH) {
        m_baseW = baseW;
        m_baseH = baseH;
        m_levels.clear();
        m_pendingDirty.clear();
        m_gpuDirty.clear();
        uint32_t w = baseW;
        uint32_t h = baseH;
        for (int i = 0; i < kMaxMipLevels; ++i) {
            if (w < 64u && h < 64u) break;
            uint32_t nw = std::max(1u, w / 2u);
            uint32_t nh = std::max(1u, h / 2u);
            if (nw == w && nh == h) break;
            m_levels.emplace_back(static_cast<int>(nw), static_cast<int>(nh),
                                  QImage::Format_ARGB32_Premultiplied);
            m_pendingDirty.emplace_back(0, 0, static_cast<int>(nw), static_cast<int>(nh));
            m_gpuDirty.push_back(1u);
            w = nw;
            h = nh;
        }
    }

    void MarkDirtyBaseRect(uint32_t rx, uint32_t ry, uint32_t rw, uint32_t rh) {
        if (m_levels.empty() || rw == 0u || rh == 0u) return;
        int sx0 = static_cast<int>(rx);
        int sy0 = static_cast<int>(ry);
        int sx1 = static_cast<int>(rx + rw);
        int sy1 = static_cast<int>(ry + rh);
        uint32_t curSrcW = m_baseW;
        uint32_t curSrcH = m_baseH;
        for (size_t i = 0; i < m_levels.size(); ++i) {
            int dw = m_levels[i].width();
            int dh = m_levels[i].height();
            int dx0 = std::max(0, (sx0 / 2) - 1);
            int dy0 = std::max(0, (sy0 / 2) - 1);
            int dx1 = std::min(dw, ((sx1 + 1) / 2) + 2);
            int dy1 = std::min(dh, ((sy1 + 1) / 2) + 2);
            QRect rect(dx0, dy0, std::max(0, dx1 - dx0), std::max(0, dy1 - dy0));
            if (!rect.isEmpty()) {
                m_pendingDirty[i] = m_pendingDirty[i].isEmpty()
                    ? rect
                    : m_pendingDirty[i].united(rect);
                m_gpuDirty[i] = 1u;
            }
            sx0 = dx0;
            sy0 = dy0;
            sx1 = dx1;
            sy1 = dy1;
            curSrcW = static_cast<uint32_t>(dw);
            curSrcH = static_cast<uint32_t>(dh);
            (void)curSrcW;
            (void)curSrcH;
        }
    }

    int LevelCount() const { return static_cast<int>(m_levels.size()); }

    // 1-based level selection for zoom-out (effectiveScale < 1.0). Returns 0 if no mip needed.
    int SelectLevelForScale(double effectiveScale) const {
        if (m_levels.empty() || effectiveScale >= 0.995) return 0;
        double ratio = 1.0 / std::max(0.01, effectiveScale);
        int lvl = static_cast<int>(std::floor(std::log2(ratio)));
        if (lvl < 1) lvl = 1;
        if (lvl > static_cast<int>(m_levels.size())) lvl = static_cast<int>(m_levels.size());
        return lvl;
    }

    // Lazily materialize dirty subrects up to 1-based `targetLevel`.
    QImage const* EnsureLevel(QImage const& base, int targetLevel) {
        if (targetLevel < 1 || targetLevel > static_cast<int>(m_levels.size())) return nullptr;
        if (base.isNull() ||
            static_cast<uint32_t>(base.width()) != m_baseW ||
            static_cast<uint32_t>(base.height()) != m_baseH) {
            return nullptr;
        }
        for (int i = 0; i < targetLevel; ++i) {
            QRect dirty = m_pendingDirty[static_cast<size_t>(i)];
            if (dirty.isEmpty()) continue;
            QImage const& src = (i == 0) ? base : m_levels[static_cast<size_t>(i - 1)];
            QImage& dst = m_levels[static_cast<size_t>(i)];
            DownsampleSubrect(src, dst, dirty);
            m_pendingDirty[static_cast<size_t>(i)] = QRect();
        }
        return &m_levels[static_cast<size_t>(targetLevel - 1)];
    }

    bool IsGpuDirty(int targetLevel) const {
        if (targetLevel < 1 || targetLevel > static_cast<int>(m_gpuDirty.size())) return false;
        return m_gpuDirty[static_cast<size_t>(targetLevel - 1)] != 0u;
    }

    void ClearGpuDirty(int targetLevel) {
        if (targetLevel < 1 || targetLevel > static_cast<int>(m_gpuDirty.size())) return;
        m_gpuDirty[static_cast<size_t>(targetLevel - 1)] = 0u;
    }

    void MarkAllGpuDirty() {
        for (auto& d : m_gpuDirty) d = 1u;
    }

private:
    static void DownsampleSubrect(QImage const& src, QImage& dst, QRect const& dirty) {
        int const sw = src.width();
        int const sh = src.height();
        int const dw = dst.width();
        int const dh = dst.height();
        if (sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0) return;

        int const x0 = std::clamp(dirty.left(), 0, dw);
        int const y0 = std::clamp(dirty.top(), 0, dh);
        int const x1 = std::clamp(dirty.right() + 1, x0, dw);
        int const y1 = std::clamp(dirty.bottom() + 1, y0, dh);
        if (x0 >= x1 || y0 >= y1) return;

        bool const oddX = (sw & 1) != 0 && sw > 1;
        bool const oddY = (sh & 1) != 0 && sh > 1;
        uint32_t const denX = oddX ? static_cast<uint32_t>(sw) : 2u;
        uint32_t const denY = oddY ? static_cast<uint32_t>(sh) : 2u;
        uint32_t const denom = denX * denY;
        uint32_t const halfDenom = denom / 2u;

        for (int dy = y0; dy < y1; ++dy) {
            int sy0 = dy * 2;
            int sy1 = std::min(sy0 + 1, sh - 1);
            int sy2 = std::min(sy0 + 2, sh - 1);
            uint32_t wy0 = oddY ? static_cast<uint32_t>(dh - dy) : 1u;
            uint32_t wy1 = oddY ? static_cast<uint32_t>(dh) : 1u;
            uint32_t wy2 = oddY ? static_cast<uint32_t>(dy + 1) : 0u;

            uint8_t const* r0 = src.constScanLine(sy0);
            uint8_t const* r1 = src.constScanLine(sy1);
            uint8_t const* r2 = (wy2 > 0u) ? src.constScanLine(sy2) : r1;
            uint8_t* dstRow = dst.scanLine(dy);

            for (int dx = x0; dx < x1; ++dx) {
                int sx0 = dx * 2;
                int sx1 = std::min(sx0 + 1, sw - 1);
                int sx2 = std::min(sx0 + 2, sw - 1);
                uint32_t wx0 = oddX ? static_cast<uint32_t>(dw - dx) : 1u;
                uint32_t wx1 = oddX ? static_cast<uint32_t>(dw) : 1u;
                uint32_t wx2 = oddX ? static_cast<uint32_t>(dx + 1) : 0u;

                uint32_t accB = 0, accG = 0, accR = 0, accA = 0;
                auto accumRow = [&](uint8_t const* row, uint32_t wy) {
                    if (wy == 0u) return;
                    uint8_t const* p0 = row + static_cast<size_t>(sx0) * 4u;
                    uint8_t const* p1 = row + static_cast<size_t>(sx1) * 4u;
                    uint32_t w0 = wx0 * wy;
                    uint32_t w1 = wx1 * wy;
                    accB += static_cast<uint32_t>(p0[0]) * w0 + static_cast<uint32_t>(p1[0]) * w1;
                    accG += static_cast<uint32_t>(p0[1]) * w0 + static_cast<uint32_t>(p1[1]) * w1;
                    accR += static_cast<uint32_t>(p0[2]) * w0 + static_cast<uint32_t>(p1[2]) * w1;
                    accA += static_cast<uint32_t>(p0[3]) * w0 + static_cast<uint32_t>(p1[3]) * w1;
                    if (wx2 > 0u) {
                        uint8_t const* p2 = row + static_cast<size_t>(sx2) * 4u;
                        uint32_t w2 = wx2 * wy;
                        accB += static_cast<uint32_t>(p2[0]) * w2;
                        accG += static_cast<uint32_t>(p2[1]) * w2;
                        accR += static_cast<uint32_t>(p2[2]) * w2;
                        accA += static_cast<uint32_t>(p2[3]) * w2;
                    }
                };

                accumRow(r0, wy0);
                accumRow(r1, wy1);
                accumRow(r2, wy2);

                uint8_t a = static_cast<uint8_t>(std::min(255u, (accA + halfDenom) / denom));
                uint8_t b = static_cast<uint8_t>(std::min(static_cast<uint32_t>(a), (accB + halfDenom) / denom));
                uint8_t g = static_cast<uint8_t>(std::min(static_cast<uint32_t>(a), (accG + halfDenom) / denom));
                uint8_t r = static_cast<uint8_t>(std::min(static_cast<uint32_t>(a), (accR + halfDenom) / denom));
                uint8_t* out = dstRow + static_cast<size_t>(dx) * 4u;
                out[0] = b;
                out[1] = g;
                out[2] = r;
                out[3] = a;
            }
        }
    }

    uint32_t m_baseW = 0;
    uint32_t m_baseH = 0;
    std::vector<QImage> m_levels;
    std::vector<QRect> m_pendingDirty;
    std::vector<uint8_t> m_gpuDirty;
};

// Lightweight child QQuickPaintedItem layers (all input passes through to CanvasSurfaceItem).
class CanvasOverlayItem final : public QQuickPaintedItem {
public:
    explicit CanvasOverlayItem(CanvasSurfaceItem* owner);
    void DetachOwner() { m_owner = nullptr; }
    void paint(QPainter* painter) override;
private:
    CanvasSurfaceItem* m_owner = nullptr;
};

class CanvasTopRulerItem final : public QQuickPaintedItem {
public:
    explicit CanvasTopRulerItem(CanvasSurfaceItem* owner);
    void DetachOwner() { m_owner = nullptr; }
    void paint(QPainter* painter) override;
private:
    CanvasSurfaceItem* m_owner = nullptr;
};

class CanvasLeftRulerItem final : public QQuickPaintedItem {
public:
    explicit CanvasLeftRulerItem(CanvasSurfaceItem* owner);
    void DetachOwner() { m_owner = nullptr; }
    void paint(QPainter* painter) override;
private:
    CanvasSurfaceItem* m_owner = nullptr;
};

class CanvasCpuFallbackItem final : public QQuickPaintedItem {
public:
    explicit CanvasCpuFallbackItem(CanvasSurfaceItem* owner);
    void DetachOwner() { m_owner = nullptr; }
    void paint(QPainter* painter) override;
private:
    CanvasSurfaceItem* m_owner = nullptr;
};

// Qt 6 RHI Scene Graph tree owned by CanvasSurfaceItem::updatePaintNode.
class CanvasRootSgNode final : public QSGNode {
public:
    CanvasRootSgNode() {
        bgNode = new QSGSimpleRectNode();
        appendChildNode(bgNode);

        clipNode = new QSGClipNode();
        clipNode->setIsRectangular(true);
        appendChildNode(clipNode);

        worldNode = new QSGTransformNode();
        clipNode->appendChildNode(worldNode);

        for (int i = 0; i < 3; ++i) {
            shadowNodes[i] = new QSGSimpleRectNode();
            worldNode->appendChildNode(shadowNodes[i]);
        }

        checkerNode = new QSGSimpleTextureNode();
        checkerNode->setOwnsTexture(true);
        checkerNode->setFlag(QSGNode::OwnedByParent, false);

        tilesContainer = std::make_unique<QSGNode>();
        tilesContainer->setFlag(QSGNode::OwnedByParent, false);

        mipOverviewNode = std::make_unique<QSGSimpleTextureNode>();
        mipOverviewNode->setOwnsTexture(true);
        mipOverviewNode->setFlag(QSGNode::OwnedByParent, false);

        gridNode = new QSGGeometryNode();
        auto* gridGeom = new QSGGeometry(QSGGeometry::defaultAttributes_Point2D(), 0);
        gridGeom->setDrawingMode(QSGGeometry::DrawLines);
        gridGeom->setLineWidth(1.0f);
        gridNode->setGeometry(gridGeom);
        gridNode->setFlag(QSGNode::OwnsGeometry, true);
        gridMat = new QSGFlatColorMaterial();
        gridNode->setMaterial(gridMat);
        gridNode->setFlag(QSGNode::OwnsMaterial, true);
        worldNode->appendChildNode(gridNode);

        for (int i = 0; i < 4; ++i) {
            borderNodes[i] = new QSGSimpleRectNode();
            worldNode->appendChildNode(borderNodes[i]);
        }

        cursorNode = new QSGGeometryNode();
        auto* curGeom = new QSGGeometry(QSGGeometry::defaultAttributes_ColoredPoint2D(), 0);
        curGeom->setDrawingMode(QSGGeometry::DrawLines);
        curGeom->setLineWidth(1.0f);
        cursorNode->setGeometry(curGeom);
        cursorNode->setFlag(QSGNode::OwnsGeometry, true);
        auto* curMat = new QSGVertexColorMaterial();
        cursorNode->setMaterial(curMat);
        cursorNode->setFlag(QSGNode::OwnsMaterial, true);
        clipNode->appendChildNode(cursorNode);
    }

    ~CanvasRootSgNode() override {
        DetachNode(checkerNode);
        DetachNode(tilesContainer.get());
        DetachNode(mipOverviewNode.get());
        if (tilesContainer) {
            tilesContainer->removeAllChildNodes();
        }
        delete checkerNode;
        checkerNode = nullptr;
        tiles.clear();
    }

    static void DetachNode(QSGNode* n) {
        if (n && n->parent()) {
            n->parent()->removeChildNode(n);
        }
    }

    void EnsureCheckerAttached() {
        if (checkerNode && !checkerNode->parent()) {
            worldNode->insertChildNodeAfter(checkerNode, shadowNodes[2]);
        }
    }

    void ActivateTilesMode() {
        DetachNode(mipOverviewNode.get());
        if (tilesContainer && !tilesContainer->parent()) {
            worldNode->insertChildNodeBefore(tilesContainer.get(), gridNode);
        }
    }

    void ActivateMipMode() {
        DetachNode(tilesContainer.get());
        if (mipOverviewNode && !mipOverviewNode->parent()) {
            worldNode->insertChildNodeBefore(mipOverviewNode.get(), gridNode);
        }
    }

    void ClearImageNodes() {
        DetachNode(tilesContainer.get());
        DetachNode(mipOverviewNode.get());
    }

    void RebuildTileGrid(uint32_t cw, uint32_t ch, uint32_t tileSize) {
        if (tileGridW == cw && tileGridH == ch && !tiles.empty()) return;
        tilesContainer->removeAllChildNodes();
        tiles.clear();
        tileGridW = cw;
        tileGridH = ch;
        tileCols = (cw + tileSize - 1u) / tileSize;
        tileRows = (ch + tileSize - 1u) / tileSize;
        tiles.resize(static_cast<size_t>(tileCols) * static_cast<size_t>(tileRows));
    }

    QSGSimpleRectNode* bgNode = nullptr;
    QSGClipNode* clipNode = nullptr;
    QSGTransformNode* worldNode = nullptr;
    QSGSimpleRectNode* shadowNodes[3] = {nullptr, nullptr, nullptr};
    QSGSimpleTextureNode* checkerNode = nullptr;
    bool checkerUploaded = false;

    std::unique_ptr<QSGNode> tilesContainer;
    std::vector<std::unique_ptr<QSGSimpleTextureNode>> tiles;
    uint32_t tileGridW = 0;
    uint32_t tileGridH = 0;
    uint32_t tileCols = 0;
    uint32_t tileRows = 0;

    std::unique_ptr<QSGSimpleTextureNode> mipOverviewNode;
    int uploadedMipLevel = 0;
    uint32_t uploadedMipBaseW = 0;
    uint32_t uploadedMipBaseH = 0;

    QSGGeometryNode* gridNode = nullptr;
    QSGFlatColorMaterial* gridMat = nullptr;
    QSGSimpleRectNode* borderNodes[4] = {nullptr, nullptr, nullptr, nullptr};
    QSGGeometryNode* cursorNode = nullptr;
    int reportedGraphicsApi = -1;
};

struct CanvasChrome {
    QColor backdrop;
    QColor paperBorder;
    QColor rulerBg;
    QColor rulerBorder;
    QColor rulerMajor;
    QColor rulerMinor;
    QColor rulerText;

    bool operator==(CanvasChrome const& other) const {
        return backdrop == other.backdrop &&
            paperBorder == other.paperBorder &&
            rulerBg == other.rulerBg &&
            rulerBorder == other.rulerBorder &&
            rulerMajor == other.rulerMajor &&
            rulerMinor == other.rulerMinor &&
            rulerText == other.rulerText;
    }
    bool operator!=(CanvasChrome const& other) const { return !(*this == other); }

    static QColor mix(QColor const& a, QColor const& b, double t) {
        double clampedT = std::clamp(t, 0.0, 1.0);
        auto channel = [clampedT](int x, int y) {
            return static_cast<int>(std::lround(x + (y - x) * clampedT));
        };
        return QColor(
            std::clamp(channel(a.red(), b.red()), 0, 255),
            std::clamp(channel(a.green(), b.green()), 0, 255),
            std::clamp(channel(a.blue(), b.blue()), 0, 255),
            255
        );
    }

    static QColor over(QColor const& fg, QColor const& bg) {
        if (!fg.isValid()) return bg;
        double alpha = std::clamp(static_cast<double>(fg.alphaF()), 0.0, 1.0);
        return mix(bg, fg, alpha);
    }

    static CanvasChrome FromTheme(Theme const& theme) {
        CanvasChrome c;
        bool dark = theme.is_dark();
        QColor baseBg = dark ? QColor(0x1E, 0x1F, 0x25, 255) : QColor(0xF7, 0xF7, 0xFA, 255);
        QColor canvasSurface = over(theme.role("surface.canvas"), baseBg);
        QColor panel = over(theme.role("surface.panel"), canvasSurface);
        QColor accent = over(theme.role("accent"), panel);
        QColor border = over(theme.role("control.border"), panel);
        QColor textPrimary = over(theme.role("text.primary"), panel);
        c.backdrop = mix(panel, accent, dark ? 0.06 : 0.05);
        c.rulerBg = mix(panel, textPrimary, dark ? 0.12 : 0.07);
        c.rulerText = over(theme.role("text.secondary"), c.rulerBg);
        c.paperBorder = mix(border, c.rulerText, 0.15);
        c.rulerBorder = c.paperBorder;
        c.rulerMajor = mix(c.rulerBg, c.rulerText, 0.55);
        c.rulerMinor = mix(c.rulerBg, c.paperBorder, 0.82);
        return c;
    }

    static CanvasChrome Neutral(bool dark) {
        CanvasChrome c;
        if (dark) {
            int canvas = static_cast<int>(misarin_bridge_dark_canvas_bg_rgb() & 0xFFu);
            int ruler = static_cast<int>(misarin_bridge_dark_ruler_bg_rgb() & 0xFFu);
            auto gray = [](int v) { return QColor(v, v, v, 255); };
            c.backdrop = gray(canvas);
            c.paperBorder = gray(std::min(255, canvas + 46));
            c.rulerBg = gray(ruler);
            c.rulerBorder = gray(std::min(255, ruler + 36));
            c.rulerMajor = gray(std::min(255, ruler + 64));
            c.rulerMinor = gray(std::min(255, ruler + 30));
            c.rulerText = gray(std::min(255, ruler + 128));
        } else {
            c.backdrop = QColor(236, 236, 239, 255);
            c.paperBorder = QColor(188, 188, 198, 255);
            c.rulerBg = QColor(229, 229, 233, 255);
            c.rulerBorder = QColor(188, 188, 198, 255);
            c.rulerMajor = QColor(142, 142, 152, 255);
            c.rulerMinor = QColor(184, 184, 194, 255);
            c.rulerText = QColor(82, 82, 92, 255);
        }
        return c;
    }
};

class SpaceKeyFilter final : public QObject {
public:
    explicit SpaceKeyFilter(CanvasSurfaceItem* owner, QObject* parent = nullptr)
        : QObject(parent), m_owner(owner) {}

    bool eventFilter(QObject* watched, QEvent* event) override;

private:
    CanvasSurfaceItem* m_owner = nullptr;
};

class CanvasSurfaceItem final : public QQuickItem {
public:
    static constexpr double kRulerSize = 18.0;
    static constexpr double kPi = 3.14159265358979323846;
    static constexpr uint32_t kTileSize = 512u;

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

    static constexpr double kMultiFingerTapMaxMs = 260.0;
    static constexpr double kMultiFingerTapMaxStaggerMs = 140.0;
    static constexpr double kMultiFingerTapMaxTravelPx = 14.0;
    static constexpr double kMultiFingerTapMaxCentroidPx = 12.0;
    static constexpr double kMultiFingerTapMaxSpanDeltaPx = 10.0;
    static constexpr double kMultiFingerTapMaxScaleDelta = 0.06;
    static constexpr double kMultiFingerTapMinScaleSpanPx = 20.0;
    static constexpr double kMultiFingerTapMaxRotationRad = 0.087266; // ~5 deg
    static constexpr double kPostMultiTouchTransformCooldownMs = 180.0;
    static constexpr double kSingleTapMaxMs = 260.0;
    static constexpr double kSingleTapMaxTravelPx = 20.0;
    static constexpr double kDoubleTapGapMaxMs = 320.0;
    static constexpr double kDoubleTapMaxDistPx = 44.0;

    struct TouchStartPoint {
        int id = -1;
        double x = 0.0;
        double y = 0.0;
    };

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
    struct BucketPlaidDragPreview {
        bool active = false;
        Pt2 origin{};
        Pt2 current{};
        double angleDeg = 0.0;
        double tileSize = 64.0;
        bool dragged = false;
        bool scaleUnlocked = false;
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
        : QQuickItem(parent), m_actions(std::move(actions)) {
        setFlag(QQuickItem::ItemHasContents, true);
        setAntialiasing(true);
        setAcceptedMouseButtons(Qt::AllButtons);
        setAcceptHoverEvents(true);
        setAcceptTouchEvents(true);
        setFocus(true);
        setActiveFocusOnTab(true);

        m_clock.start();
        BuildCheckerTile();

        m_forceSoftwareEnv = (qEnvironmentVariable("MISARIN_QT_CANVAS_SOFTWARE") == QStringLiteral("1"));

        // Child layers (all input transparent, passing events straight to this item)
        m_cpuFallbackItem = new CanvasCpuFallbackItem(this);
        m_cpuFallbackItem->setZ(0.5);
        m_cpuFallbackItem->setVisible(false);

        m_overlayItem = new CanvasOverlayItem(this);
        m_overlayItem->setZ(1.0);
        m_overlayItem->setVisible(false);

        m_topRulerItem = new CanvasTopRulerItem(this);
        m_topRulerItem->setZ(2.0);
        m_topRulerItem->setVisible(false);

        m_leftRulerItem = new CanvasLeftRulerItem(this);
        m_leftRulerItem->setZ(2.0);
        m_leftRulerItem->setVisible(false);

        if (m_forceSoftwareEnv) {
            EnterCpuFallback(QStringLiteral("MISARIN_QT_CANVAS_SOFTWARE=1"));
        } else {
            ReportRenderBackend(QStringLiteral("Qt6 RHI"));
        }

        misarin_bridge_invalidate_present();
        misarin_bridge_reset_frame_clock();

        m_spaceFilter = new SpaceKeyFilter(this, this);

        // Low-frequency idle heartbeat for external engine state mutations;
        // active strokes, gestures and animations run locked to display VSync
        // via QQuickWindow::frameSwapped + immediate input redraws.
        m_timer = new QTimer(this);
        m_timer->setTimerType(Qt::PreciseTimer);
        m_timer->setInterval(33);
        QObject::connect(m_timer, &QTimer::timeout, this, [this]() { OnTick(false); });
        m_timer->start();
    }

    ~CanvasSurfaceItem() override {
        m_hoverValid = false;
        setKeepMouseGrab(false);
        if (m_lastCursorShape != Qt::ArrowCursor) {
            m_lastCursorShape = Qt::ArrowCursor;
            setCursor(QCursor(Qt::ArrowCursor));
        }
        if (m_timer) {
            m_timer->stop();
        }
        DetachWindowFilter();
        if (m_cpuFallbackItem) m_cpuFallbackItem->DetachOwner();
        if (m_overlayItem) m_overlayItem->DetachOwner();
        if (m_topRulerItem) m_topRulerItem->DetachOwner();
        if (m_leftRulerItem) m_leftRulerItem->DetachOwner();
        misarin_bridge_reset_frame_clock();
    }

    void SyncProps(
        bool dark,
        CanvasChrome const& chrome,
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
        bool blockUiTouchWhileDrawing,
        double darkBrightness,
        int64_t filterMode,
        bool modalOpen
    ) {
        bool dirty = (m_lastPropRevision == -1);
        if (dark != m_isDark) {
            m_isDark = dark;
            dirty = true;
        }
        if (chrome != m_chrome) {
            m_chrome = chrome;
            dirty = true;
        }
        if (touchDraw != m_touchDrawingEnabled) {
            m_touchDrawingEnabled = touchDraw;
            ClearSingleTapState(true);
        }
        m_stylusPressureEnabled = stylusPressure;
        m_blockUiTouchWhileDrawing = blockUiTouchWhileDrawing;
        if (modalOpen != m_modalOpen) {
            m_modalOpen = modalOpen;
            if (m_modalOpen) {
                ClearSingleTapState(true);
                m_hoverValid = false;
                m_spacePressed = false;
                m_middlePanning = false;
                if (!m_pointerDown && !m_tabletActive) {
                    setKeepMouseGrab(false);
                }
                dirty = true;
            }
            UpdateCursor();
        }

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
            RequestFrame();
        }
    }

    void ArmUiTouchGuardCooldown() {
        m_uiTouchGuardCooldownUntilMs = QDateTime::currentMSecsSinceEpoch() + 220;
    }

    bool IsUiTouchGuardActiveNow() const {
        if (!m_blockUiTouchWhileDrawing) return false;
        if ((m_tabletActive && !m_tabletCancelled) || m_touchStrokeActive ||
            (m_pointerDown && !m_tabletCancelled) ||
            m_middlePanning || m_toolPanning || m_toolRotating ||
            m_tabletProximity) {
            return true;
        }
        return QDateTime::currentMSecsSinceEpoch() < m_uiTouchGuardCooldownUntilMs;
    }

    bool IsOwnChildLayer(QQuickItem const* item) const {
        return item != nullptr &&
               (item == m_cpuFallbackItem || item == m_overlayItem ||
                item == m_topRulerItem || item == m_leftRulerItem);
    }

    QQuickItem const* FindTopInteractiveItemAt(QQuickItem const* item, QPointF const& scenePos) const {
        if (!item || !item->isVisible() || !item->isEnabled() || item->opacity() <= 0.0) {
            return nullptr;
        }
        QPointF localPos = item->mapFromScene(scenePos);
        bool inside = item->contains(localPos);
        if (item->clip() && !inside) {
            return nullptr;
        }
        QList<QQuickItem*> const children = item->childItems();
        if (!children.isEmpty()) {
            struct OrderedChild {
                qreal z;
                int index;
                QQuickItem const* item;
            };
            std::vector<OrderedChild> ordered;
            ordered.reserve(static_cast<size_t>(children.size()));
            for (int i = 0; i < children.size(); ++i) {
                QQuickItem const* c = children[i];
                if (c) ordered.push_back({c->z(), i, c});
            }
            std::stable_sort(ordered.begin(), ordered.end(), [](OrderedChild const& a, OrderedChild const& b) {
                if (a.z != b.z) return a.z < b.z;
                return a.index < b.index;
            });
            for (auto it = ordered.rbegin(); it != ordered.rend(); ++it) {
                if (it->z < 0.0) continue;
                if (QQuickItem const* hit = FindTopInteractiveItemAt(it->item, scenePos)) {
                    return hit;
                }
            }
            if (inside) {
                if (item == this) return this;
                if (!IsOwnChildLayer(item) &&
                    (item->acceptTouchEvents() || item->acceptedMouseButtons() != Qt::NoButton)) {
                    return item;
                }
            }
            for (auto it = ordered.rbegin(); it != ordered.rend(); ++it) {
                if (it->z >= 0.0) continue;
                if (QQuickItem const* hit = FindTopInteractiveItemAt(it->item, scenePos)) {
                    return hit;
                }
            }
            return nullptr;
        }
        if (inside) {
            if (item == this) return this;
            if (!IsOwnChildLayer(item) &&
                (item->acceptTouchEvents() || item->acceptedMouseButtons() != Qt::NoButton)) {
                return item;
            }
        }
        return nullptr;
    }

    bool IsScenePointOnCanvas(QPointF const& scenePos) const {
        if (!isVisible() || !isEnabled() || width() <= 0.0 || height() <= 0.0) {
            return false;
        }
        if (!contains(mapFromScene(scenePos))) {
            return false;
        }
        QQuickWindow* win = m_filteredWindow ? m_filteredWindow.data() : window();
        if (win && win->contentItem()) {
            QQuickItem const* hit = FindTopInteractiveItemAt(win->contentItem(), scenePos);
            return hit == this;
        }
        return true;
    }

    bool IsTouchEventOutsideCanvas(QObject* watched, QTouchEvent const* te) const {
        if (!te) return watched != this;
        auto const& pts = te->points();
        if (pts.isEmpty()) return watched != this;
        bool checkedPressed = false;
        for (auto const& pt : pts) {
            if (pt.state() == QEventPoint::State::Pressed) {
                checkedPressed = true;
                if (!IsScenePointOnCanvas(pt.scenePosition())) {
                    return true;
                }
            }
        }
        if (!checkedPressed) {
            for (auto const& pt : pts) {
                if (!IsScenePointOnCanvas(pt.scenePosition())) {
                    return true;
                }
            }
        }
        return false;
    }

    bool HandleWindowFilterEvent(QObject* watched, QEvent* ev) {
        if (!ev) return false;
        if (ev->type() == QEvent::WindowDeactivate) {
            m_outerTouchGestureBlocked = false;
            m_suppressSynthMouseUntilMs = 0;
            m_tabletProximity = false;
            ClearSingleTapState(true);
            if (m_tabletCancelled) {
                CommitInterruptedFreehandStroke(kDevStylus);
            }
            if (m_spacePressed || m_middlePanning) {
                bool wasPanning = m_middlePanning;
                m_spacePressed = false;
                m_middlePanning = false;
                if (!m_pointerDown && !m_tabletActive) {
                    setKeepMouseGrab(false);
                }
                if (wasPanning) m_pendingGestureEndFlush = true;
                UpdateCursor();
                m_renderDirty = true;
                RequestFrame();
            }
            return false;
        }
        if (ev->type() == QEvent::TabletEnterProximity) {
            m_tabletProximity = true;
            return false;
        }
        if (ev->type() == QEvent::TabletLeaveProximity) {
            HandleTabletLeaveProximity();
            return false;
        }
        if (ev->type() == QEvent::TouchUpdate ||
            ev->type() == QEvent::TouchEnd ||
            ev->type() == QEvent::TouchCancel) {
            if (m_outerTouchGestureBlocked) {
                if (ev->type() == QEvent::TouchEnd || ev->type() == QEvent::TouchCancel) {
                    m_outerTouchGestureBlocked = false;
                    m_suppressSynthMouseUntilMs = QDateTime::currentMSecsSinceEpoch() + 450;
                }
                ev->accept();
                return true;
            }
        }
        if (ev->type() == QEvent::MouseButtonPress ||
            ev->type() == QEvent::MouseMove ||
            ev->type() == QEvent::MouseButtonRelease ||
            ev->type() == QEvent::MouseButtonDblClick) {
            auto* me = static_cast<QMouseEvent*>(ev);
            if (me->source() != Qt::MouseEventNotSynthesized &&
                (m_outerTouchGestureBlocked ||
                 QDateTime::currentMSecsSinceEpoch() < m_suppressSynthMouseUntilMs)) {
                ev->accept();
                return true;
            }
        }
        if (!isVisible() || !isEnabled()) return false;
        if (ev->type() == QEvent::TouchBegin) {
            auto* te = static_cast<QTouchEvent*>(ev);
            if (IsUiTouchGuardActiveNow() && IsTouchEventOutsideCanvas(watched, te)) {
                m_outerTouchGestureBlocked = true;
                m_suppressSynthMouseUntilMs = QDateTime::currentMSecsSinceEpoch() + 450;
                ev->accept();
                return true;
            }
            return false;
        }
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
                RequestFrame();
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
                if (wasPanning && !m_pointerDown && !m_tabletActive) {
                    setKeepMouseGrab(false);
                }
                if (wasPanning) m_pendingGestureEndFlush = true;
                UpdateCursor();
                m_renderDirty = true;
                RequestFrame();
                return true;
            }
        }
        return false;
    }

    // Request a frame on the GUI thread: polishes shared state right before the
    // Qt Quick Scene Graph sync point, then schedules GPU updatePaintNode or CPU fallback.
    void RequestFrame() {
        polish();
        if (m_cpuFallbackActive) {
            if (m_cpuFallbackItem) {
                m_cpuFallbackItem->update();
            }
        } else {
            QQuickItem::update();
        }
    }

    void ReportRenderBackend(QString const& backendLabel) {
        if (backendLabel == m_reportedBackendLabel) return;
        m_reportedBackendLabel = backendLabel;
        static char const kPlatform[] = "Linux";
        std::string utf8 = bern::Utf8(backendLabel);
        misarin_bridge_set_render_backend(
            reinterpret_cast<uint8_t const*>(kPlatform), 5,
            reinterpret_cast<uint8_t const*>(utf8.data()), utf8.size()
        );
    }

    static bool ClassifyGraphicsApi(QSGRendererInterface::GraphicsApi api, QString& outLabel) {
        switch (api) {
        case QSGRendererInterface::OpenGL:
            outLabel = QStringLiteral("Qt6 RHI (OpenGL)");
            return true;
        case QSGRendererInterface::Vulkan:
            outLabel = QStringLiteral("Qt6 RHI (Vulkan)");
            return true;
        case QSGRendererInterface::Metal:
            outLabel = QStringLiteral("Qt6 RHI (Metal)");
            return true;
        case QSGRendererInterface::Direct3D11:
            outLabel = QStringLiteral("Qt6 RHI (Direct3D 11)");
            return true;
#if QT_VERSION >= QT_VERSION_CHECK(6, 6, 0)
        case QSGRendererInterface::Direct3D12:
            outLabel = QStringLiteral("Qt6 RHI (Direct3D 12)");
            return true;
#endif
        case QSGRendererInterface::Software:
            outLabel = QStringLiteral("Qt6 Software renderer");
            return false;
        default:
            outLabel = QStringLiteral("Unsupported Qt6 GraphicsApi");
            return false;
        }
    }

    void EnterCpuFallback(QString const& reason) {
        if (!m_cpuFallbackActive) {
            m_cpuFallbackActive = true;
            m_fallbackReason = reason;
            if (m_overlayItem) m_overlayItem->setVisible(false);
            if (m_topRulerItem) m_topRulerItem->setVisible(false);
            if (m_leftRulerItem) m_leftRulerItem->setVisible(false);
            if (m_cpuFallbackItem) {
                m_cpuFallbackItem->setPosition(QPointF(0.0, 0.0));
                m_cpuFallbackItem->setSize(QSizeF(width(), height()));
                m_cpuFallbackItem->setVisible(true);
            }
            ReportRenderBackend(QStringLiteral("Qt6 QPainter (GPU fallback: ") + reason + QStringLiteral(")"));
            misarin_bridge_invalidate_present();
            m_renderDirty = true;
            QQuickItem::update(); // allow updatePaintNode to release SG GPU nodes cleanly
            RequestFrame();
        }
    }

    bool HasActiveCpuOverlay() const {
        if (m_perspectiveVisible && (!m_perspectiveLines.empty() || !m_perspectiveHandles.empty())) return true;
        if (m_symmetryVisible && !m_symmetryLines.empty()) return true;
        if (!m_cachedSelectionPath.isEmpty()) return true;
        if (m_selectionPreview.active) return true;
        if (m_shapePreview.active) return true;
        if (m_freeTransformActive || !m_crop.empty()) return true;
        if (m_perspectivePenPreview.active) return true;
        if (m_bucketPlaidDragPreview.active) return true;
        if (!m_curvePoints.empty() || m_curvePen.active) return true;
        if (m_vectorPen.active) return true;
        if (m_textHover.active || m_textPreview.active) return true;
        if (m_perfOverlayEnabled && m_displayedFpsX10 > 0) return true;
        return false;
    }

    void SyncChildLayerGeometries() {
        double const vw = width();
        double const vh = height();
        if (m_cpuFallbackItem) {
            m_cpuFallbackItem->setPosition(QPointF(0.0, 0.0));
            m_cpuFallbackItem->setSize(QSizeF(std::max(0.0, vw), std::max(0.0, vh)));
        }
        if (m_overlayItem) {
            m_overlayItem->setPosition(QPointF(0.0, 0.0));
            m_overlayItem->setSize(QSizeF(std::max(0.0, vw), std::max(0.0, vh)));
        }
        if (m_topRulerItem) {
            m_topRulerItem->setPosition(QPointF(0.0, 0.0));
            m_topRulerItem->setSize(QSizeF(std::max(0.0, vw), std::min(kRulerSize, std::max(0.0, vh))));
        }
        if (m_leftRulerItem) {
            m_leftRulerItem->setPosition(QPointF(0.0, kRulerSize));
            m_leftRulerItem->setSize(QSizeF(std::min(kRulerSize, std::max(0.0, vw)),
                                            std::max(0.0, vh - kRulerSize)));
        }
    }

    void SyncRulerLayersIfDirty(double vw, double vh, CanvasChrome const& chrome) {
        if (m_cpuFallbackActive) return;
        bool show = m_showRulers && vw > kRulerSize && vh > kRulerSize;
        if (!show) {
            if (m_topRulerItem && m_topRulerItem->isVisible()) m_topRulerItem->setVisible(false);
            if (m_leftRulerItem && m_leftRulerItem->isVisible()) m_leftRulerItem->setVisible(false);
            return;
        }
        int hoverXRounded = m_hoverValid ? static_cast<int>(std::llround(m_hoverViewX)) : -999999;
        int hoverYRounded = m_hoverValid ? static_cast<int>(std::llround(m_hoverViewY)) : -999999;

        bool commonChanged =
            (std::fabs(vw - m_lastRulerVw) >= 0.5) ||
            (std::fabs(vh - m_lastRulerVh) >= 0.5) ||
            (std::fabs(m_zoom - m_lastRulerZoom) > 1e-6) ||
            (m_canvasWidth != m_lastRulerCw) ||
            (m_canvasHeight != m_lastRulerCh) ||
            (m_isDark != m_lastRulerDark) ||
            (chrome != m_lastRulerChrome);

        bool topDirty = commonChanged ||
            (m_mirrorPreview != m_lastRulerMirror) ||
            (std::fabs(m_panX - m_lastRulerPanX) > 1e-4) ||
            (hoverXRounded != m_lastRulerHoverX) ||
            (m_topRulerItem && !m_topRulerItem->isVisible());

        bool leftDirty = commonChanged ||
            (std::fabs(m_panY - m_lastRulerPanY) > 1e-4) ||
            (hoverYRounded != m_lastRulerHoverY) ||
            (m_leftRulerItem && !m_leftRulerItem->isVisible());

        if (topDirty && m_topRulerItem) {
            m_topRulerItem->setVisible(true);
            m_topRulerItem->update();
        }
        if (leftDirty && m_leftRulerItem) {
            m_leftRulerItem->setVisible(true);
            m_leftRulerItem->update();
        }

        if (topDirty || leftDirty) {
            m_lastRulerVw = vw;
            m_lastRulerVh = vh;
            m_lastRulerZoom = m_zoom;
            m_lastRulerPanX = m_panX;
            m_lastRulerPanY = m_panY;
            m_lastRulerCw = m_canvasWidth;
            m_lastRulerCh = m_canvasHeight;
            m_lastRulerDark = m_isDark;
            m_lastRulerMirror = m_mirrorPreview;
            m_lastRulerChrome = chrome;
            m_lastRulerHoverX = hoverXRounded;
            m_lastRulerHoverY = hoverYRounded;
        }
    }

    void SyncOverlayLayerIfDirty(double vw, double vh) {
        if (m_cpuFallbackActive || !m_overlayItem) return;
        bool active = HasActiveCpuOverlay();
        if (!active) {
            if (m_overlayItem->isVisible()) {
                m_overlayItem->setVisible(false);
            }
            return;
        }
        bool wasHidden = !m_overlayItem->isVisible();
        if (wasHidden) {
            m_overlayItem->setVisible(true);
        }
        bool dirty = wasHidden ||
            (std::fabs(vw - m_lastOvVw) >= 0.5) ||
            (std::fabs(vh - m_lastOvVh) >= 0.5) ||
            (std::fabs(m_zoom - m_lastOvZoom) > 1e-6) ||
            (std::fabs(m_panX - m_lastOvPanX) > 1e-4) ||
            (std::fabs(m_panY - m_lastOvPanY) > 1e-4) ||
            (std::fabs(m_rotationDeg - m_lastOvRot) > 1e-4) ||
            (m_mirrorPreview != m_lastOvMirror) ||
            (m_isDark != m_lastOvDark) ||
            (m_lastOverlayRev != m_lastOvRev) ||
            (std::fabs(m_marchingPhase - m_lastOvMarchingPhase) > 1e-3) ||
            (std::fabs(m_currentCaretAlpha - m_lastOvCaretAlpha) > 0.005f) ||
            (m_perfOverlayEnabled != m_lastOvPerfEnabled) ||
            (m_perfOverlayEnabled && m_displayedFpsX10 != m_lastOvFpsX10);
        if (dirty) {
            m_lastOvVw = vw;
            m_lastOvVh = vh;
            m_lastOvZoom = m_zoom;
            m_lastOvPanX = m_panX;
            m_lastOvPanY = m_panY;
            m_lastOvRot = m_rotationDeg;
            m_lastOvMirror = m_mirrorPreview;
            m_lastOvDark = m_isDark;
            m_lastOvRev = m_lastOverlayRev;
            m_lastOvMarchingPhase = m_marchingPhase;
            m_lastOvCaretAlpha = m_currentCaretAlpha;
            m_lastOvPerfEnabled = m_perfOverlayEnabled;
            m_lastOvFpsX10 = m_displayedFpsX10;
            m_overlayItem->update();
        }
    }

    void updatePolish() override {
        double const vw = width();
        double const vh = height();
        if (vw < 1.0 || vh < 1.0) return;

        double nowMs = NowMs();
        m_displayedFpsX10 = misarin_bridge_frame_tick(nowMs);

        SyncViewportFast();
        ReportCanvasViewportIfNeeded(vw, vh);
        SyncCanvasPixelsIfDirty();

        bool caretTrans = false;
        m_currentCaretAlpha = ComputeCaretBlinkAlpha(nowMs, caretTrans);
        m_lastRenderedCaretAlpha = m_currentCaretAlpha;

        // Materialize lazy mipmap level on GUI thread only when zoom-out actually needs it
        double dpr = window() ? std::max(1.0, window()->effectiveDevicePixelRatio()) : 1.0;
        double effectiveScale = std::max(0.05, m_zoom) * dpr;
        int filterTier = ResolveCanvasFilterTier(
            m_canvasFilterMode,
            effectiveScale,
            std::max(1u, m_canvasWidth),
            std::max(1u, m_canvasHeight),
            m_rotationDeg
        );
        m_activeFilterTier = filterTier;
        m_activeMipLevel = 0;
        if (filterTier == 2 && !m_canvasImage.isNull()) {
            int lvl = m_mipPyramid.SelectLevelForScale(effectiveScale);
            if (lvl > 0 && m_mipPyramid.EnsureLevel(m_canvasImage, lvl) != nullptr) {
                m_activeMipLevel = lvl;
            }
        }

        if (m_cpuFallbackActive) {
            if (m_cpuFallbackItem) {
                if (!m_cpuFallbackItem->isVisible()) m_cpuFallbackItem->setVisible(true);
                m_cpuFallbackItem->update();
            }
        } else {
            SyncRulerLayersIfDirty(vw, vh, m_chrome);
            SyncOverlayLayerIfDirty(vw, vh);
        }
    }

    static inline void PushColoredLine(
        std::vector<QSGGeometry::ColoredPoint2D>& verts,
        float x0, float y0, float x1, float y1,
        uint8_t r, uint8_t g, uint8_t b, uint8_t a
    ) {
        uint8_t pr = static_cast<uint8_t>((static_cast<uint32_t>(r) * a + 127u) / 255u);
        uint8_t pg = static_cast<uint8_t>((static_cast<uint32_t>(g) * a + 127u) / 255u);
        uint8_t pb = static_cast<uint8_t>((static_cast<uint32_t>(b) * a + 127u) / 255u);
        QSGGeometry::ColoredPoint2D p0{}, p1{};
        p0.set(x0, y0, pr, pg, pb, a);
        p1.set(x1, y1, pr, pg, pb, a);
        verts.push_back(p0);
        verts.push_back(p1);
    }

    static void AppendRingLines(
        std::vector<QSGGeometry::ColoredPoint2D>& verts,
        double cx, double cy, double radius,
        uint8_t r, uint8_t g, uint8_t b, uint8_t a
    ) {
        if (radius <= 0.1) return;
        int segs = std::clamp(static_cast<int>(std::ceil(radius * 0.75)), 24, 96);
        double step = (2.0 * kPi) / static_cast<double>(segs);
        double prevX = cx + radius;
        double prevY = cy;
        for (int i = 1; i <= segs; ++i) {
            double ang = static_cast<double>(i) * step;
            double nx = cx + radius * std::cos(ang);
            double ny = cy + radius * std::sin(ang);
            PushColoredLine(verts,
                            static_cast<float>(prevX), static_cast<float>(prevY),
                            static_cast<float>(nx), static_cast<float>(ny),
                            r, g, b, a);
            prevX = nx;
            prevY = ny;
        }
    }

    QSGNode* updatePaintNode(QSGNode* oldNode, UpdatePaintNodeData*) override {
        auto triggerFallbackAsync = [this](QString const& reason) {
            QPointer<CanvasSurfaceItem> weak(this);
            QMetaObject::invokeMethod(
                this,
                [weak, reason]() {
                    if (weak) weak->EnterCpuFallback(reason);
                },
                Qt::QueuedConnection
            );
        };

        if (m_cpuFallbackActive || m_forceSoftwareEnv) {
            delete oldNode;
            return nullptr;
        }

        QQuickWindow* win = window();
        if (!win || width() < 1.0 || height() < 1.0) {
            delete oldNode;
            return nullptr;
        }

        QSGRendererInterface* rif = win->rendererInterface();
        QSGRendererInterface::GraphicsApi api = rif ? rif->graphicsApi() : QSGRendererInterface::Unknown;
        QString apiLabel;
        if (!ClassifyGraphicsApi(api, apiLabel)) {
            triggerFallbackAsync(apiLabel);
            delete oldNode;
            return nullptr;
        }
        auto* root = static_cast<CanvasRootSgNode*>(oldNode);
        if (!root) {
            root = new CanvasRootSgNode();
            // Fresh scene graph context: force re-upload of checker, tiles & mip
            MarkAllTilesDirty();
            m_mipPyramid.MarkAllGpuDirty();
        }

        if (root->reportedGraphicsApi != static_cast<int>(api)) {
            root->reportedGraphicsApi = static_cast<int>(api);
            QPointer<CanvasSurfaceItem> weak(this);
            QMetaObject::invokeMethod(
                this,
                [weak, apiLabel]() {
                    if (weak && !weak->m_cpuFallbackActive) {
                        weak->ReportRenderBackend(apiLabel);
                    }
                },
                Qt::QueuedConnection
            );
        }

        double const vw = width();
        double const vh = height();
        double const r = EffectiveRulerSize();
        double const paintW = std::max(1.0, vw - r);
        double const paintH = std::max(1.0, vh - r);
        double const cw = static_cast<double>(std::max(1u, m_canvasWidth));
        double const ch = static_cast<double>(std::max(1u, m_canvasHeight));
        double const z = std::max(0.05, m_zoom);

        // 1. Backdrop rect
        QColor backdrop = m_chrome.backdrop;
        root->bgNode->setRect(0.0, 0.0, vw, vh);
        root->bgNode->setColor(backdrop);

        // 2. Paintable area clip (hardware scissor rect)
        root->clipNode->setClipRect(QRectF(r, r, paintW, paintH));

        // 3. Canvas world transform (pure GPU matrix)
        double const centerX = r + paintW * 0.5 + m_panX;
        double const centerY = r + paintH * 0.5 + m_panY;
        QMatrix4x4 worldMat;
        worldMat.translate(static_cast<float>(centerX), static_cast<float>(centerY));
        worldMat.rotate(static_cast<float>(m_rotationDeg), 0.0f, 0.0f, 1.0f);
        worldMat.scale(static_cast<float>(z), static_cast<float>(z));
        worldMat.translate(static_cast<float>(-cw * 0.5), static_cast<float>(-ch * 0.5));
        root->worldNode->setMatrix(worldMat);

        // 4. 3-layer soft drop shadow
        {
            double invZ = 1.0 / z;
            double dy = 2.0 * invZ;
            int shAlphaBase = m_isDark ? 26 : 16;
            for (int idx = 0; idx < 3; ++idx) {
                int layer = 3 - idx;
                double spread = static_cast<double>(layer * layer) * 1.4 * invZ;
                root->shadowNodes[idx]->setRect(QRectF(-spread, -spread + dy, cw + spread * 2.0, ch + spread * 2.0));
                root->shadowNodes[idx]->setColor(QColor(0, 0, 0, shAlphaBase / layer));
            }
        }

        // 5. GPU repeating checkerboard texture (uploaded once, 0 CPU redraw)
        if (!root->checkerUploaded && !m_checkerTile.isNull()) {
            QSGTexture* checkerTex = win->createTextureFromImage(
                m_checkerTile,
                QQuickWindow::TextureHasAlphaChannel
            );
            if (!checkerTex) {
                triggerFallbackAsync(QStringLiteral("checker texture creation failed"));
                delete root;
                return nullptr;
            }
            checkerTex->setHorizontalWrapMode(QSGTexture::Repeat);
            checkerTex->setVerticalWrapMode(QSGTexture::Repeat);
            checkerTex->setFiltering(QSGTexture::Nearest);
            root->checkerNode->setTexture(checkerTex);
            root->checkerUploaded = true;
            root->EnsureCheckerAttached();
        }
        if (root->checkerUploaded) {
            double tileScale = std::max(0.5, std::ceil(12.0 / z) / 8.0);
            root->checkerNode->setRect(QRectF(0.0, 0.0, cw, ch));
            root->checkerNode->setSourceRect(QRectF(0.0, 0.0, cw / tileScale, ch / tileScale));
        }

        // 6. Canvas composite pixels:
        //    - Zoom-out (`activeMipLevel > 0`): single downsampled polyphase mip texture
        //    - Normal / zoom-in: 512x512 bordered incremental GPU tile textures (zero seams)
        if (!m_canvasImage.isNull()) {
            uint32_t const imgW = static_cast<uint32_t>(m_canvasImage.width());
            uint32_t const imgH = static_cast<uint32_t>(m_canvasImage.height());
            QSGTexture::Filtering sgFilter = (m_activeFilterTier == 0)
                ? QSGTexture::Nearest
                : QSGTexture::Linear;

            if (m_activeMipLevel > 0) {
                QImage const* mipImg = m_mipPyramid.EnsureLevel(m_canvasImage, m_activeMipLevel);
                if (mipImg && !mipImg->isNull()) {
                    bool needUpload = (root->uploadedMipLevel != m_activeMipLevel) ||
                                      (root->uploadedMipBaseW != imgW) ||
                                      (root->uploadedMipBaseH != imgH) ||
                                      m_mipPyramid.IsGpuDirty(m_activeMipLevel) ||
                                      (root->mipOverviewNode->texture() == nullptr);
                    if (needUpload) {
                        QSGTexture* mipTex = win->createTextureFromImage(
                            *mipImg,
                            QQuickWindow::TextureHasAlphaChannel
                        );
                        if (!mipTex) {
                            triggerFallbackAsync(QStringLiteral("mip texture creation failed"));
                            delete root;
                            return nullptr;
                        }
                        mipTex->setHorizontalWrapMode(QSGTexture::ClampToEdge);
                        mipTex->setVerticalWrapMode(QSGTexture::ClampToEdge);
                        root->mipOverviewNode->setTexture(mipTex);
                        root->uploadedMipLevel = m_activeMipLevel;
                        root->uploadedMipBaseW = imgW;
                        root->uploadedMipBaseH = imgH;
                        m_mipPyramid.ClearGpuDirty(m_activeMipLevel);
                    }
                    root->mipOverviewNode->setFiltering(QSGTexture::Linear);
                    root->mipOverviewNode->setRect(QRectF(0.0, 0.0, cw, ch));
                    root->mipOverviewNode->setSourceRect(QRectF(0.0, 0.0, mipImg->width(), mipImg->height()));
                    root->ActivateMipMode();
                } else {
                    root->ClearImageNodes();
                }
            } else {
                root->RebuildTileGrid(imgW, imgH, kTileSize);
                if (m_tileDirty.size() != root->tiles.size()) {
                    m_tileDirty.assign(root->tiles.size(), 1u);
                }

                for (uint32_t ty = 0; ty < root->tileRows; ++ty) {
                    uint32_t const y0 = ty * kTileSize;
                    uint32_t const innerH = std::min(kTileSize, imgH - y0);
                    uint32_t const padT = (y0 > 0u) ? 1u : 0u;
                    uint32_t const padB = (y0 + innerH < imgH) ? 1u : 0u;
                    uint32_t const srcY = y0 - padT;
                    uint32_t const uploadH = innerH + padT + padB;

                    for (uint32_t tx = 0; tx < root->tileCols; ++tx) {
                        size_t const idx = static_cast<size_t>(ty) * static_cast<size_t>(root->tileCols) + static_cast<size_t>(tx);
                        uint32_t const x0 = tx * kTileSize;
                        uint32_t const innerW = std::min(kTileSize, imgW - x0);
                        uint32_t const padL = (x0 > 0u) ? 1u : 0u;
                        uint32_t const padR = (x0 + innerW < imgW) ? 1u : 0u;
                        uint32_t const srcX = x0 - padL;
                        uint32_t const uploadW = innerW + padL + padR;

                        auto& tilePtr = root->tiles[idx];
                        bool needUpload = (!tilePtr || !tilePtr->texture() || m_tileDirty[idx] != 0u);
                        if (needUpload) {
                            QImage tileImg(static_cast<int>(uploadW), static_cast<int>(uploadH),
                                           QImage::Format_ARGB32_Premultiplied);
                            if (tileImg.isNull()) {
                                triggerFallbackAsync(QStringLiteral("tile QImage allocation failed"));
                                delete root;
                                return nullptr;
                            }
                            size_t const rowBytes = static_cast<size_t>(uploadW) * 4u;
                            for (uint32_t row = 0; row < uploadH; ++row) {
                                uint8_t const* srcRow = m_canvasImage.constScanLine(static_cast<int>(srcY + row)) +
                                                        static_cast<size_t>(srcX) * 4u;
                                std::memcpy(tileImg.scanLine(static_cast<int>(row)), srcRow, rowBytes);
                            }
                            QSGTexture* tex = win->createTextureFromImage(
                                tileImg,
                                QQuickWindow::TextureHasAlphaChannel
                            );
                            if (!tex) {
                                triggerFallbackAsync(QStringLiteral("tile GPU texture creation failed"));
                                delete root;
                                return nullptr;
                            }
                            tex->setHorizontalWrapMode(QSGTexture::ClampToEdge);
                            tex->setVerticalWrapMode(QSGTexture::ClampToEdge);

                            if (!tilePtr) {
                                tilePtr = std::make_unique<QSGSimpleTextureNode>();
                                tilePtr->setOwnsTexture(true);
                                tilePtr->setFlag(QSGNode::OwnedByParent, false);
                                root->tilesContainer->appendChildNode(tilePtr.get());
                            }
                            tilePtr->setTexture(tex);
                            tilePtr->setRect(QRectF(static_cast<double>(x0), static_cast<double>(y0),
                                                    static_cast<double>(innerW), static_cast<double>(innerH)));
                            tilePtr->setSourceRect(QRectF(static_cast<double>(padL), static_cast<double>(padT),
                                                          static_cast<double>(innerW), static_cast<double>(innerH)));
                            m_tileDirty[idx] = 0u;
                        }
                        if (tilePtr) {
                            tilePtr->setFiltering(sgFilter);
                        }
                    }
                }
                root->ActivateTilesMode();
            }
        } else {
            root->ClearImageNodes();
        }

        // 7. GPU pixel grid when zoomed >= 4.0x (single draw call, viewport culled)
        {
            QSGGeometry* g = root->gridNode->geometry();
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

                int32_t countX = (maxGx >= minGx) ? (maxGx - minGx + 1) : 0;
                int32_t countY = (maxGy >= minGy) ? (maxGy - minGy + 1) : 0;
                int totalVerts = (countX + countY) * 2;
                g->allocate(totalVerts);
                auto* v = g->vertexDataAsPoint2D();
                int vi = 0;
                for (int32_t gx = minGx; gx <= maxGx; ++gx) {
                    float fx = static_cast<float>(gx);
                    v[vi++].set(fx, 0.0f);
                    v[vi++].set(fx, static_cast<float>(ch));
                }
                for (int32_t gy = minGy; gy <= maxGy; ++gy) {
                    float fy = static_cast<float>(gy);
                    v[vi++].set(0.0f, fy);
                    v[vi++].set(static_cast<float>(cw), fy);
                }
                root->gridMat->setColor(QColor(128, 128, 140, 87));
                root->gridNode->markDirty(QSGNode::DirtyGeometry | QSGNode::DirtyMaterial);
            } else if (g->vertexCount() != 0) {
                g->allocate(0);
                root->gridNode->markDirty(QSGNode::DirtyGeometry);
            }
        }

        // 8. Crisp 1px canvas outline border (4 thin rects in canvas world space)
        {
            QColor frameCol = m_chrome.paperBorder;
            double t = 1.0 / z;
            root->borderNodes[0]->setRect(QRectF(0.0, 0.0, cw, t));
            root->borderNodes[1]->setRect(QRectF(0.0, ch - t, cw, t));
            root->borderNodes[2]->setRect(QRectF(0.0, t, t, std::max(0.0, ch - 2.0 * t)));
            root->borderNodes[3]->setRect(QRectF(cw - t, t, t, std::max(0.0, ch - 2.0 * t)));
            for (int i = 0; i < 4; ++i) {
                root->borderNodes[i]->setColor(frameCol);
            }
        }

        // 9. GPU brush / crosshair cursor (screen space, 1 draw call, 0 QPainter on hover!)
        {
            QSGGeometry* cg = root->cursorNode->geometry();
            m_cursorVertsScratch.clear();
            if (m_hoverValid && !IsNavOverlayHidden()) {
                QPointF center(m_hoverViewX, m_hoverViewY);
                if (m_brushResizing) {
                    center = CanvasToView(m_overlayCursorCanvasX, m_overlayCursorCanvasY, vw, vh);
                }
                if (m_cursorKind == QStringLiteral("brush")) {
                    float liveDiam = misarin_bridge_live_brush_cursor_diameter();
                    double effDiam = (std::isfinite(liveDiam) && liveDiam > 0.0f)
                        ? static_cast<double>(liveDiam)
                        : m_cursorDiameter;
                    double screenDiam = (std::isfinite(effDiam) && effDiam > 0.0)
                        ? (effDiam * z) : 1.0;
                    double radius = std::max(0.5, screenDiam * 0.5);
                    double outerR = radius + 1.0;
                    double innerR = std::max(radius - 1.0, 0.0);
                    AppendRingLines(m_cursorVertsScratch, center.x(), center.y(), outerR, 255, 255, 255, 255);
                    AppendRingLines(m_cursorVertsScratch, center.x(), center.y(), radius, 0, 0, 0, 255);
                    if (innerR > 0.0) {
                        AppendRingLines(m_cursorVertsScratch, center.x(), center.y(), innerR, 255, 255, 255, 255);
                    } else {
                        float cx = static_cast<float>(center.x());
                        float cy = static_cast<float>(center.y());
                        PushColoredLine(m_cursorVertsScratch, cx - 1.0f, cy, cx + 1.0f, cy, 255, 255, 255, 255);
                        PushColoredLine(m_cursorVertsScratch, cx, cy - 1.0f, cx, cy + 1.0f, 255, 255, 255, 255);
                    }
                } else if (m_cursorKind == QStringLiteral("crosshair") ||
                           m_cursorKind == QStringLiteral("eyedropper") ||
                           m_cursorKind == QStringLiteral("bucket") ||
                           m_cursorKind == QStringLiteral("wand")) {
                    constexpr float kGap = 3.0f;
                    constexpr float kArm = 10.0f;
                    float cx = static_cast<float>(center.x());
                    float cy = static_cast<float>(center.y());
                    auto pushArms = [&](float offset, uint8_t cr, uint8_t cg_, uint8_t cb, uint8_t ca) {
                        PushColoredLine(m_cursorVertsScratch, cx - kArm, cy + offset, cx - kGap, cy + offset, cr, cg_, cb, ca);
                        PushColoredLine(m_cursorVertsScratch, cx + kGap, cy + offset, cx + kArm, cy + offset, cr, cg_, cb, ca);
                        PushColoredLine(m_cursorVertsScratch, cx + offset, cy - kArm, cx + offset, cy - kGap, cr, cg_, cb, ca);
                        PushColoredLine(m_cursorVertsScratch, cx + offset, cy + kGap, cx + offset, cy + kArm, cr, cg_, cb, ca);
                    };
                    pushArms(-1.0f, 0, 0, 0, 199);
                    pushArms(1.0f, 0, 0, 0, 199);
                    pushArms(0.0f, 255, 255, 255, 245);
                    PushColoredLine(m_cursorVertsScratch, cx - 1.2f, cy, cx + 1.2f, cy, 255, 255, 255, 245);
                    PushColoredLine(m_cursorVertsScratch, cx, cy - 1.2f, cx, cy + 1.2f, 255, 255, 255, 245);
                }
            }
            if (!m_cursorVertsScratch.empty()) {
                cg->allocate(static_cast<int>(m_cursorVertsScratch.size()));
                std::memcpy(cg->vertexDataAsColoredPoint2D(),
                            m_cursorVertsScratch.data(),
                            m_cursorVertsScratch.size() * sizeof(QSGGeometry::ColoredPoint2D));
                root->cursorNode->markDirty(QSGNode::DirtyGeometry);
            } else if (cg->vertexCount() != 0) {
                cg->allocate(0);
                root->cursorNode->markDirty(QSGNode::DirtyGeometry);
            }
        }

        return root;
    }

    // Called by CanvasOverlayItem::paint (only visible when active vector overlays exist)
    void PaintOverlayOnly(QPainter* painter) {
        if (!painter || m_cpuFallbackActive) return;
        double const vw = width();
        double const vh = height();
        if (vw < 1.0 || vh < 1.0) return;

        double r = EffectiveRulerSize();
        double paintW = std::max(1.0, vw - r);
        double paintH = std::max(1.0, vh - r);
        double cw = static_cast<double>(std::max(1u, m_canvasWidth));
        double ch = static_cast<double>(std::max(1u, m_canvasHeight));
        double z = std::max(0.05, m_zoom);
        double centerX = r + paintW * 0.5 + m_panX;
        double centerY = r + paintH * 0.5 + m_panY;

        QTransform overlayWorld;
        overlayWorld.translate(centerX, centerY);
        overlayWorld.rotate(m_rotationDeg);
        overlayWorld.scale(m_mirrorPreview ? -z : z, z);
        overlayWorld.translate(-cw * 0.5, -ch * 0.5);

        painter->save();
        painter->setClipRect(QRectF(r, r, paintW, paintH));
        painter->setRenderHint(QPainter::Antialiasing, true);
        DrawOverlays(painter, vw, vh, overlayWorld, false);
        painter->restore();

        DrawPerfOverlayBadge(painter, vw, vh);
    }

    // Called by CanvasTopRulerItem::paint (18px strip only)
    void PaintTopRuler(QPainter* p) const {
        if (!p || !m_showRulers) return;
        double const vw = width();
        double const vh = height();
        if (vw <= kRulerSize || vh <= kRulerSize) return;
        double r = kRulerSize;
        double paintW = vw - r;
        double z = std::max(0.05, m_zoom);
        double step = SelectRulerStep(z);
        int subCount = (step >= 4.0) ? ((static_cast<int>(step) % 4 == 0) ? 4 : 5) : 1;
        double subStep = step / static_cast<double>(subCount);

        QColor bgCol = m_chrome.rulerBg;
        QColor borderCol = m_chrome.rulerBorder;
        QColor majorCol = m_chrome.rulerMajor;
        QColor minorCol = m_chrome.rulerMinor;
        QColor textCol = m_chrome.rulerText;

        QFont rulerFont(QStringLiteral("monospace"));
        rulerFont.setStyleHint(QFont::Monospace);
        rulerFont.setPixelSize(9);

        p->fillRect(QRectF(0.0, 0.0, vw, r), bgCol);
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

        p->setRenderHint(QPainter::Antialiasing, false);
        p->setPen(QPen(borderCol, 1.0));
        p->drawLine(QPointF(0.0, r - 0.5), QPointF(vw, r - 0.5));
        p->drawLine(QPointF(r - 0.5, 0.0), QPointF(r - 0.5, r));

        QFont cornerFont = rulerFont;
        cornerFont.setPixelSize(8);
        p->setFont(cornerFont);
        p->setPen(textCol);
        p->drawText(QRectF(0.0, 0.0, r, r), Qt::AlignCenter, QStringLiteral("px"));

        if (m_hoverValid && m_hoverViewX >= r && m_hoverViewX <= vw) {
            QColor curCol = m_isDark ? QColor(255, 255, 255, 242) : QColor(17, 17, 21, 235);
            p->setPen(QPen(curCol, 1.0));
            double hx = std::round(m_hoverViewX) + 0.5;
            p->drawLine(QPointF(hx, 0.0), QPointF(hx, r));
        }
    }

    // Called by CanvasLeftRulerItem::paint (18px strip starting at y = kRulerSize)
    void PaintLeftRuler(QPainter* p) const {
        if (!p || !m_showRulers) return;
        double const vw = width();
        double const vh = height();
        if (vw <= kRulerSize || vh <= kRulerSize) return;
        double r = kRulerSize;
        double paintH = vh - r;
        double z = std::max(0.05, m_zoom);
        double step = SelectRulerStep(z);
        int subCount = (step >= 4.0) ? ((static_cast<int>(step) % 4 == 0) ? 4 : 5) : 1;
        double subStep = step / static_cast<double>(subCount);

        QColor bgCol = m_chrome.rulerBg;
        QColor borderCol = m_chrome.rulerBorder;
        QColor majorCol = m_chrome.rulerMajor;
        QColor minorCol = m_chrome.rulerMinor;
        QColor textCol = m_chrome.rulerText;

        QFont rulerFont(QStringLiteral("monospace"));
        rulerFont.setStyleHint(QFont::Monospace);
        rulerFont.setPixelSize(9);

        p->fillRect(QRectF(0.0, 0.0, r, paintH), bgCol);
        {
            p->save();
            p->setClipRect(QRectF(0.0, 0.0, r, paintH));
            p->setRenderHint(QPainter::Antialiasing, false);
            p->setFont(rulerFont);
            double originY = paintH * 0.5 + m_panY - static_cast<double>(m_canvasHeight) * 0.5 * z;
            double startY = std::floor(((-originY) / z) / step) * step - step;
            double endY = std::ceil(((paintH - originY) / z) / step) * step + step;

            if (subCount > 1) {
                p->setPen(QPen(minorCol, 1.0));
                for (double cyVal = startY; cyVal <= endY; cyVal += step) {
                    for (int s = 1; s < subCount; ++s) {
                        double sy = std::round(originY + (cyVal + static_cast<double>(s) * subStep) * z) + 0.5;
                        if (sy < 0.0 || sy > paintH) continue;
                        double tickW = (subCount == 4 && s == 2) ? 5.0 : 3.0;
                        p->drawLine(QPointF(r - tickW, sy), QPointF(r, sy));
                    }
                }
            }
            for (double cyVal = startY; cyVal <= endY; cyVal += step) {
                double sy = std::round(originY + cyVal * z) + 0.5;
                if (sy < 0.0 || sy > paintH) continue;
                p->setPen(QPen(majorCol, 1.0));
                p->drawLine(QPointF(r - 7.0, sy), QPointF(r, sy));
                if (sy > 18.0) {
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

        p->setRenderHint(QPainter::Antialiasing, false);
        p->setPen(QPen(borderCol, 1.0));
        p->drawLine(QPointF(r - 0.5, 0.0), QPointF(r - 0.5, paintH));

        if (m_hoverValid && m_hoverViewY >= r && m_hoverViewY <= vh) {
            QColor curCol = m_isDark ? QColor(255, 255, 255, 242) : QColor(17, 17, 21, 235);
            p->setPen(QPen(curCol, 1.0));
            double hy = std::round(m_hoverViewY - r) + 0.5;
            p->drawLine(QPointF(0.0, hy), QPointF(r, hy));
        }
    }

    // Complete CPU QPainter fallback path (only active when GPU RHI is unavailable or failed)
    void PaintCpuFallback(QPainter* painter) {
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

        double r = EffectiveRulerSize();
        double paintW = std::max(1.0, vw - r);
        double paintH = std::max(1.0, vh - r);
        double cw = static_cast<double>(std::max(1u, m_canvasWidth));
        double ch = static_cast<double>(std::max(1u, m_canvasHeight));
        double z = std::max(0.05, m_zoom);
        double dpr = window() ? std::max(1.0, window()->effectiveDevicePixelRatio()) : 1.0;

        // 1. Darkroom / light surround backdrop
        QColor backdrop = m_chrome.backdrop;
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

        // Canvas composite image with Smart / Smooth / Nearest filter tier (+ polyphase mipmap on zoom-out)
        if (!m_canvasImage.isNull()) {
            double effectiveScale = z * dpr;
            int filterTier = ResolveCanvasFilterTier(
                m_canvasFilterMode,
                effectiveScale,
                std::max(1u, m_canvasWidth),
                std::max(1u, m_canvasHeight),
                m_rotationDeg
            );
            QImage const* drawSrc = &m_canvasImage;
            if (filterTier == 2) {
                int lvl = m_mipPyramid.SelectLevelForScale(effectiveScale);
                if (lvl > 0) {
                    if (QImage const* mip = m_mipPyramid.EnsureLevel(m_canvasImage, lvl)) {
                        drawSrc = mip;
                    }
                }
            }
            painter->setRenderHint(QPainter::SmoothPixmapTransform, filterTier != 0);
            painter->drawImage(canvasRect, *drawSrc);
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
            QColor frameCol = m_chrome.paperBorder;
            painter->setRenderHint(QPainter::Antialiasing, std::fabs(std::fmod(m_rotationDeg, 90.0)) > 0.05);
            painter->setPen(QPen(frameCol, 1.0 / z));
            painter->setBrush(Qt::NoBrush);
            painter->drawRect(canvasRect);
        }

        painter->restore(); // leave canvasWorld

        // 3. Vector overlays (clipped to paintable area)
        painter->setRenderHint(QPainter::Antialiasing, true);
        DrawOverlays(painter, vw, vh, overlayWorld, true);

        painter->restore(); // leave paintable clip

        // 4. Rulers + live hover hairlines
        DrawRulers(painter, vw, vh);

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
            return QQuickItem::inputMethodQuery(query);
        }
    }

protected:
    void itemChange(ItemChange change, ItemChangeData const& value) override {
        QQuickItem::itemChange(change, value);
        if (change == ItemSceneChange) {
            AttachWindowFilter(value.window);
            if (!value.window) {
                m_hoverValid = false;
                m_spacePressed = false;
                m_middlePanning = false;
                setKeepMouseGrab(false);
                UpdateCursor();
                misarin_bridge_reset_frame_clock();
            } else {
                SyncChildLayerGeometries();
                m_pendingAutoFit = true;
                m_renderDirty = true;
                RequestFrame();
            }
        } else if (change == ItemVisibleHasChanged) {
            if (!value.boolValue) {
                misarin_bridge_reset_frame_clock();
                m_outerTouchGestureBlocked = false;
                m_suppressSynthMouseUntilMs = 0;
                m_tabletProximity = false;
                m_hoverValid = false;
                ClearSingleTapState(true);
                m_touchStartPoints.clear();
                if (m_tabletCancelled) {
                    CommitInterruptedFreehandStroke(kDevStylus);
                }
                if (m_spacePressed || m_middlePanning) {
                    m_spacePressed = false;
                    m_middlePanning = false;
                }
                if (!m_pointerDown && !m_tabletActive) {
                    setKeepMouseGrab(false);
                }
                UpdateCursor();
            } else {
                SyncChildLayerGeometries();
                misarin_bridge_reset_frame_clock();
                m_renderDirty = true;
                RequestFrame();
            }
        }
    }

    void geometryChange(QRectF const& newGeometry, QRectF const& oldGeometry) override {
        QQuickItem::geometryChange(newGeometry, oldGeometry);
        if (std::fabs(newGeometry.width() - oldGeometry.width()) >= 0.5 ||
            std::fabs(newGeometry.height() - oldGeometry.height()) >= 0.5) {
            SyncChildLayerGeometries();
            m_pendingAutoFit = true;
            m_renderDirty = true;
            RequestFrame();
        }
    }

    void focusOutEvent(QFocusEvent* event) override {
        QQuickItem::focusOutEvent(event);
        bool hadHover = m_hoverValid;
        bool hadSpace = m_spacePressed || m_middlePanning;
        m_hoverValid = false;
        m_spacePressed = false;
        m_middlePanning = false;
        ClearSingleTapState(true);
        if (m_tabletCancelled) {
            CommitInterruptedFreehandStroke(kDevStylus);
        }
        if (!m_pointerDown && !m_tabletActive) {
            setKeepMouseGrab(false);
        }
        UpdateCursor();
        if (hadHover || hadSpace) {
            m_renderDirty = true;
            RequestFrame();
        }
        if (m_imeComposing) {
            m_imeComposing = false;
            if (misarin_bridge_text_is_editing() != 0 && misarin_bridge_text_clear_preedit() != 0) {
                m_renderDirty = true;
                RequestFrame();
            }
        }
    }

    bool event(QEvent* ev) override {
        if (!ev) return QQuickItem::event(ev);
        switch (ev->type()) {
        case QEvent::TabletEnterProximity:
            m_tabletProximity = true;
            ev->accept();
            return true;
        case QEvent::TabletLeaveProximity:
            HandleTabletLeaveProximity();
            ArmUiTouchGuardCooldown();
            ev->accept();
            return true;
        case QEvent::TabletPress:
            m_tabletProximity = true;
            HandleTabletEvent(static_cast<QTabletEvent*>(ev), kPtrDown);
            ev->accept();
            return true;
        case QEvent::TabletMove: {
            m_tabletProximity = true;
            auto* tev = static_cast<QTabletEvent*>(ev);
            if (m_tabletActive && m_tabletCancelled) {
                if (tev->pressure() > 0.0 || tev->buttons() != Qt::NoButton) {
                    if (misarin_bridge_is_freehand_stroke_active() != 0) {
                        m_tabletCancelled = false;
                        m_pointerDown = true;
                        m_isSpraying = (m_activeTool == QStringLiteral("spray") || m_activeTool == QStringLiteral("scatter"));
                        setKeepMouseGrab(true);
                        HandleTabletEvent(tev, kPtrMove);
                    } else {
                        m_tabletActive = false;
                        m_tabletCancelled = false;
                        m_pointerDown = false;
                        m_isSpraying = false;
                        m_hasLastStrokeCanvasPos = false;
                        setKeepMouseGrab(false);
                        HandleTabletEvent(tev, kPtrHover);
                    }
                } else {
                    CommitInterruptedFreehandStroke(kDevStylus);
                    HandleTabletEvent(tev, kPtrHover);
                }
            } else {
                HandleTabletEvent(tev, m_tabletActive ? kPtrMove : kPtrHover);
            }
            ev->accept();
            return true;
        }
        case QEvent::TabletRelease:
            HandleTabletEvent(static_cast<QTabletEvent*>(ev), kPtrUp);
            ev->accept();
            return true;
        default:
            break;
        }
        return QQuickItem::event(ev);
    }

    void hoverEnterEvent(QHoverEvent* event) override {
        if (!event) return;
        if (m_modalOpen) {
            m_hoverValid = false;
            UpdateCursor();
            return;
        }
        HandleHoverMove(event->position(), event->modifiers(), event->timestamp());
    }

    void hoverMoveEvent(QHoverEvent* event) override {
        if (!event) return;
        if (m_modalOpen) {
            if (m_hoverValid) {
                m_hoverValid = false;
                m_renderDirty = true;
                RequestFrame();
            }
            UpdateCursor();
            return;
        }
        if (m_tabletActive || m_touchActive) return;
        HandleHoverMove(event->position(), event->modifiers(), event->timestamp());
    }

    void hoverLeaveEvent(QHoverEvent*) override {
        bool wasHoverValid = m_hoverValid;
        m_hoverValid = false;
        if (m_tabletProximity && !m_tabletActive) {
            m_tabletProximity = false;
            ArmUiTouchGuardCooldown();
        }
        if (!m_pointerDown && !m_middlePanning && !m_toolPanning && !m_toolRotating && !m_tabletActive) {
            setKeepMouseGrab(false);
            int32_t changed = misarin_bridge_pointer_event(
                kPtrCancel, 0.0, 0.0, 0.0, 0.0, 0.0, kDevMouse, 0, NowMs()
            );
            if (wasHoverValid || changed != 0) {
                m_renderDirty = true;
                RequestFrame();
            }
        } else if (wasHoverValid) {
            m_renderDirty = true;
            RequestFrame();
        }
        UpdateCursor();
    }

    void mousePressEvent(QMouseEvent* event) override {
        if (!event) return;
        if ((m_tabletActive || m_touchActive) && event->source() != Qt::MouseEventNotSynthesized) {
            event->accept();
            return;
        }
        if (event->source() == Qt::MouseEventNotSynthesized) {
            ClearSingleTapState(true);
            if (!m_tabletActive || m_tabletCancelled) {
                m_tabletProximity = false;
            }
        }
        HandleMousePress(event);
    }

    void mouseDoubleClickEvent(QMouseEvent* event) override {
        if (!event) return;
        if ((m_tabletActive || m_touchActive) && event->source() != Qt::MouseEventNotSynthesized) {
            event->accept();
            return;
        }
        if (event->source() == Qt::MouseEventNotSynthesized) {
            ClearSingleTapState(true);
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
                RequestFrame();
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
                RequestFrame();
            }
            event->accept();
            return;
        }

        if (m_pointerDown && !m_tabletCancelled) {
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
            setKeepMouseGrab(false);
            ArmUiTouchGuardCooldown();
            m_pendingGestureEndFlush = true;
            UpdateCursor();
            m_renderDirty = true;
            RequestFrame();
            event->accept();
            return;
        }
        if (m_toolRotating) {
            m_toolRotating = false;
            setKeepMouseGrab(false);
            ArmUiTouchGuardCooldown();
            m_pendingGestureEndFlush = true;
            UpdateCursor();
            m_renderDirty = true;
            RequestFrame();
            event->accept();
            return;
        }
        if (m_pointerDown && !m_tabletCancelled) {
            m_pointerDown = false;
            m_isSpraying = false;
            setKeepMouseGrab(false);
            ArmUiTouchGuardCooldown();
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
        bool wasDown = m_pointerDown;
        setKeepMouseGrab(false);
        m_middlePanning = false;
        m_toolPanning = false;
        m_toolRotating = false;
        if (wasNav) {
            m_pendingGestureEndFlush = true;
            m_renderDirty = true;
        }
        if (wasDown) {
            if (m_tabletCancelled) {
                // Keep suspended stylus stroke intact; tablet resume/convergence handles finalization.
            } else if (misarin_bridge_is_freehand_stroke_active() != 0) {
                CommitInterruptedFreehandStroke(m_tabletActive ? kDevStylus : kDevMouse);
            } else {
                uint32_t cancelDev = m_tabletActive ? kDevStylus : kDevMouse;
                m_tabletActive = false;
                CancelActivePointer(cancelDev);
            }
        }
        if (wasNav || wasDown) {
            ArmUiTouchGuardCooldown();
        }
        if (wasNav) {
            UpdateCursor();
            RequestFrame();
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
            ClearSingleTapState(true);
            m_pendingPanDx += static_cast<double>(pixelDelta.x());
            m_pendingPanDy += static_cast<double>(pixelDelta.y());
            if (event->phase() == Qt::ScrollEnd) {
                m_pendingGestureEndFlush = true;
            }
            m_renderDirty = true;
            RequestFrame();
            event->accept();
            return;
        }

        // Horizontal wheel or Shift + vertical wheel -> smooth horizontal pan
        if (!ctrl && ((angleDelta.x() != 0 && angleDelta.y() == 0) || (shift && angleDelta.y() != 0))) {
            ClearSingleTapState(true);
            int hDelta = (angleDelta.x() != 0) ? angleDelta.x() : angleDelta.y();
            m_pendingPanDx += static_cast<double>(hDelta) * 0.5;
            m_renderDirty = true;
            RequestFrame();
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

        ClearSingleTapState(true);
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
        RequestFrame();
        event->accept();
    }

    void touchEvent(QTouchEvent* event) override {
        if (!event) return;
        if (m_tabletCancelled) {
            CommitInterruptedFreehandStroke(kDevStylus);
        }
        if (m_blockUiTouchWhileDrawing && (m_tabletActive || m_tabletProximity)) {
            if (m_touchStrokeActive) {
                m_touchStrokeActive = false;
                CancelActivePointer(kDevTouch);
            }
            if (m_touchGestureActive) {
                if (m_touchTransformLocked) {
                    m_lastMultiTouchTransformEndMs = NowMs();
                }
                m_touchGestureActive = false;
                m_touchTapEligible = false;
                m_touchTransformLocked = false;
                m_touchEverReleasedFinger = false;
                m_touchPrevActiveCount = 0;
                m_pendingGestureEndFlush = true;
            }
            m_touchActive = false;
            m_touchMaxFingers = 0;
            m_touchStartPoints.clear();
            ClearSingleTapState(true);
            m_suppressSynthMouseUntilMs = QDateTime::currentMSecsSinceEpoch() + 450;
            event->accept();
            return;
        }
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
                ArmUiTouchGuardCooldown();
            }
            if (m_touchGestureActive) {
                if (m_touchTransformLocked) {
                    m_lastMultiTouchTransformEndMs = nowMs;
                }
                m_touchGestureActive = false;
                m_touchTapEligible = false;
                m_touchTransformLocked = false;
                m_touchEverReleasedFinger = false;
                m_touchPrevActiveCount = 0;
                m_pendingGestureEndFlush = true;
            }
            m_touchActive = false;
            m_touchMaxFingers = 0;
            m_touchStartPoints.clear();
            ClearSingleTapState(true);
            event->accept();
            return;
        }

        if (active.empty()) {
            RecordAndMeasureTouchTravel(pts);

            // All fingers lifted: check for quick 2-finger tap Undo / 3-finger tap Redo
            if (m_touchGestureActive) {
                ClearSingleTapState(true);
                double elapsed = nowMs - m_touchGestureStartMs;
                bool canTriggerTap =
                    !m_modalOpen &&
                    misarin_bridge_text_is_editing() == 0 &&
                    !m_touchTransformLocked &&
                    m_touchTapEligible &&
                    elapsed >= 0.0 &&
                    elapsed <= kMultiFingerTapMaxMs &&
                    m_touchMaxTravel <= kMultiFingerTapMaxTravelPx;
                bool wasTransformed = m_touchTransformLocked;
                m_touchGestureActive = false;
                m_touchTapEligible = false;
                m_touchTransformLocked = false;
                m_touchEverReleasedFinger = false;
                m_touchPrevActiveCount = 0;
                if (canTriggerTap) {
                    if (m_touchMaxFingers == 2) {
                        TriggerUndoAction();
                    } else if (m_touchMaxFingers >= 3) {
                        TriggerRedoAction();
                    }
                } else {
                    if (wasTransformed) {
                        m_lastMultiTouchTransformEndMs = nowMs;
                    }
                    m_pendingGestureEndFlush = true;
                }
                RequestFrame();
            } else {
                QPointF lp(m_singleTapDownX, m_singleTapDownY);
                bool hasReleasePos = false;
                if (!pts.isEmpty()) {
                    lp = pts.first().position();
                    hasReleasePos = true;
                    if (m_singleTapPointId >= 0) {
                        for (auto const& pt : pts) {
                            if (pt.id() == m_singleTapPointId) {
                                lp = pt.position();
                                break;
                            }
                        }
                    }
                }
                if (m_singleTapCandidate && hasReleasePos) {
                    double travel = std::hypot(lp.x() - m_singleTapDownX, lp.y() - m_singleTapDownY);
                    m_singleTapMaxTravel = std::max(m_singleTapMaxTravel, travel);
                }

                bool validQuickTap =
                    m_singleTapCandidate &&
                    m_touchMaxFingers == 1 &&
                    (nowMs - m_singleTapDownMs) <= kSingleTapMaxMs &&
                    m_singleTapMaxTravel <= kSingleTapMaxTravelPx &&
                    IsSingleTapUndoAllowedAt(m_singleTapDownX, m_singleTapDownY);

                if (validQuickTap && m_singleTapPaired) {
                    bool tap1Committed = m_singleTapPairedTap1Committed;
                    QString tap2Tool = m_singleTapTool;
                    uint64_t tap2StartPixelRev = m_singleTapStartPixelRev;
                    uint64_t tap2StartOverlayRev = m_singleTapStartOverlayRev;
                    ClearSingleTapState(true);

                    // 1. Roll back active tap-2 stroke in-place via POINTER_CANCEL instead of POINTER_UP
                    if (m_touchStrokeActive) {
                        m_touchStrokeActive = false;
                        CancelActivePointer(kDevTouch);
                        ArmUiTouchGuardCooldown();
                    }

                    // 2. Roll back instant-commit tool (bucket / magic_wand) if tap 2 mutated revision
                    if (m_touchDrawingEnabled && IsInstantCommitTouchTool(tap2Tool)) {
                        bool tap2InstantChanged = (tap2Tool == QStringLiteral("magic_wand"))
                            ? (misarin_bridge_overlay_revision() != tap2StartOverlayRev)
                            : (misarin_bridge_pixel_revision() != tap2StartPixelRev);
                        if (tap2InstantChanged) {
                            misarin_bridge_gesture(kGestureTwoFingerTapUndo, 1.0, 0.0, 0.0, 0.0);
                        }
                    }

                    // 3. Roll back tap 1 if tap 1 committed an undo entry
                    if (tap1Committed) {
                        misarin_bridge_gesture(kGestureTwoFingerTapUndo, 1.0, 0.0, 0.0, 0.0);
                    }

                    // 4. Perform real user Undo via Bern actions.undo (fallback to bridge gesture)
                    TriggerUndoAction();
                } else {
                    QString tapTool = m_singleTapTool;
                    double tapDownX = m_singleTapDownX;
                    double tapDownY = m_singleTapDownY;
                    uint64_t tapStartPixelRev = m_singleTapStartPixelRev;
                    uint64_t tapStartOverlayRev = m_singleTapStartOverlayRev;
                    bool wasPaired = m_singleTapPaired;

                    if (m_touchStrokeActive && hasReleasePos) {
                        m_touchStrokeActive = false;
                        m_pointerDown = false;
                        m_isSpraying = false;
                        ArmUiTouchGuardCooldown();
                        DispatchPointer(kPtrUp, lp.x(), lp.y(), 0.0, 0.0, 0.0, 0.0, kDevTouch,
                                        ConvertModifiers(event->modifiers(), Qt::NoButton), nowMs);
                    }

                    if (validQuickTap && !wasPaired) {
                        m_hasPrevSingleTap = true;
                        m_prevSingleTapUpMs = nowMs;
                        m_prevSingleTapDownX = tapDownX;
                        m_prevSingleTapDownY = tapDownY;
                        m_prevSingleTapCommittedUndo = DidTouchTapCommitUndo(
                            tapTool, tapStartPixelRev, tapStartOverlayRev
                        );
                        ClearSingleTapState(false);
                    } else {
                        ClearSingleTapState(true);
                    }
                }
            }
            m_touchActive = false;
            m_touchMaxFingers = 0;
            m_touchStartPoints.clear();
            event->accept();
            return;
        }

        bool wasTouchActive = m_touchActive;
        m_touchActive = true;
        int count = static_cast<int>(active.size());
        if (!wasTouchActive) {
            m_touchStartPoints.clear();
            m_touchGestureStartMs = nowMs;
            m_touchMaxTravel = 0.0;
        }
        RecordAndMeasureTouchTravel(pts);
        if (count > m_touchMaxFingers) m_touchMaxFingers = count;

        if (count >= 2) {
            // Transition out of single-finger stroke into multi-finger gesture
            bool rollbackInstantFinger1 = false;
            if (m_touchStrokeActive) {
                if (m_touchDrawingEnabled && m_singleTapCandidate && IsInstantCommitTouchTool(m_singleTapTool)) {
                    rollbackInstantFinger1 = (m_singleTapTool == QStringLiteral("magic_wand"))
                        ? (misarin_bridge_overlay_revision() != m_singleTapStartOverlayRev)
                        : (misarin_bridge_pixel_revision() != m_singleTapStartPixelRev);
                }
                m_touchStrokeActive = false;
                CancelActivePointer(kDevTouch);
                if (rollbackInstantFinger1) {
                    misarin_bridge_gesture(kGestureTwoFingerTapUndo, 1.0, 0.0, 0.0, 0.0);
                    m_renderDirty = true;
                    RequestFrame();
                }
                ArmUiTouchGuardCooldown();
            }
            ClearSingleTapState(true);

            if (m_touchMaxTravel > kMultiFingerTapMaxTravelPx) {
                m_touchTapEligible = false;
            }

            QPointF p0 = active[0].position();
            QPointF p1 = active[1].position();
            double cx = (p0.x() + p1.x()) * 0.5;
            double cy = (p0.y() + p1.y()) * 0.5;
            double dist = std::max(1.0, std::hypot(p1.x() - p0.x(), p1.y() - p0.y()));
            double angle = std::atan2(p1.y() - p0.y(), p1.x() - p0.x());

            if (!m_touchGestureActive) {
                m_touchGestureActive = true;
                m_touchEverReleasedFinger = false;
                double staggerMs = nowMs - m_touchGestureStartMs;
                m_touchTapEligible =
                    staggerMs >= 0.0 &&
                    staggerMs <= kMultiFingerTapMaxStaggerMs &&
                    m_touchMaxTravel <= kMultiFingerTapMaxTravelPx;
                m_touchTransformLocked = !m_touchTapEligible;
                m_touchInitCentroidX = cx;
                m_touchInitCentroidY = cy;
                m_touchInitDist = dist;
                m_touchInitAngle = angle;
                m_touchPrevCentroidX = cx;
                m_touchPrevCentroidY = cy;
                m_touchPrevDist = dist;
                m_touchPrevAngle = angle;
            } else {
                if (count > m_touchPrevActiveCount) {
                    if (m_touchEverReleasedFinger) {
                        m_touchTapEligible = false;
                        m_touchTransformLocked = true;
                    } else if ((nowMs - m_touchGestureStartMs) > kMultiFingerTapMaxStaggerMs) {
                        m_touchTapEligible = false;
                    }
                    m_touchPrevCentroidX = cx;
                    m_touchPrevCentroidY = cy;
                    m_touchPrevDist = dist;
                    m_touchPrevAngle = angle;
                } else if (count < m_touchPrevActiveCount) {
                    m_touchEverReleasedFinger = true;
                    m_touchPrevCentroidX = cx;
                    m_touchPrevCentroidY = cy;
                    m_touchPrevDist = dist;
                    m_touchPrevAngle = angle;
                }
                if (count == 2) {
                    if (!m_touchTransformLocked) {
                        double centroidDist = std::hypot(
                            cx - m_touchInitCentroidX,
                            cy - m_touchInitCentroidY
                        );
                        double spanDelta = std::fabs(dist - m_touchInitDist);
                        double scaleRatio = m_touchInitDist >= kMultiFingerTapMinScaleSpanPx
                            ? std::max(dist / m_touchInitDist, m_touchInitDist / std::max(1.0, dist))
                            : 1.0;
                        double rotDelta = angle - m_touchInitAngle;
                        while (rotDelta > kPi) rotDelta -= 2.0 * kPi;
                        while (rotDelta < -kPi) rotDelta += 2.0 * kPi;
                        double elapsed = nowMs - m_touchGestureStartMs;
                        if (!m_touchTapEligible ||
                            m_touchMaxTravel > kMultiFingerTapMaxTravelPx ||
                            centroidDist > kMultiFingerTapMaxCentroidPx ||
                            spanDelta > kMultiFingerTapMaxSpanDeltaPx ||
                            scaleRatio > (1.0 + kMultiFingerTapMaxScaleDelta) ||
                            std::fabs(rotDelta) > kMultiFingerTapMaxRotationRad ||
                            elapsed > kMultiFingerTapMaxMs) {
                            m_touchTransformLocked = true;
                            m_touchTapEligible = false;
                        }
                    }
                    if (m_touchTransformLocked) {
                        double panDx = cx - m_touchPrevCentroidX;
                        double panDy = cy - m_touchPrevCentroidY;
                        double scale = std::clamp(dist / std::max(1.0, m_touchPrevDist), 0.25, 4.0);
                        double dAngle = angle - m_touchPrevAngle;
                        while (dAngle > kPi) dAngle -= 2.0 * kPi;
                        while (dAngle < -kPi) dAngle += 2.0 * kPi;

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
                            RequestFrame();
                        }
                    }
                }
            }
            m_touchPrevActiveCount = count;
            event->accept();
            return;
        }

        if (m_touchGestureActive) {
            m_touchEverReleasedFinger = true;
            m_touchPrevActiveCount = count;
            if (m_touchMaxTravel > kMultiFingerTapMaxTravelPx) {
                m_touchTapEligible = false;
            }
            event->accept();
            return;
        }

        // Single finger touch (tracks double-tap undo even when touch drawing is disabled)
        if (!m_touchGestureActive && count == 1) {
            auto const& pt = active[0];
            QPointF p = pt.position();
            int ptId = pt.id();

            if (!wasTouchActive) {
                SyncViewportFast();
                bool inPostTransformCooldown =
                    (nowMs - m_lastMultiTouchTransformEndMs) < kPostMultiTouchTransformCooldownMs;
                if (!inPostTransformCooldown && IsSingleTapUndoAllowedAt(p.x(), p.y())) {
                    bool paired = false;
                    bool tap1Committed = false;
                    if (m_hasPrevSingleTap) {
                        double gapMs = nowMs - m_prevSingleTapUpMs;
                        double distPx = std::hypot(p.x() - m_prevSingleTapDownX, p.y() - m_prevSingleTapDownY);
                        if (gapMs >= 0.0 && gapMs <= kDoubleTapGapMaxMs && distPx <= kDoubleTapMaxDistPx) {
                            paired = true;
                            tap1Committed = m_prevSingleTapCommittedUndo;
                        }
                    }
                    if (!paired) {
                        m_hasPrevSingleTap = false;
                        m_prevSingleTapCommittedUndo = false;
                    }
                    m_singleTapCandidate = true;
                    m_singleTapPaired = paired;
                    m_singleTapPairedTap1Committed = tap1Committed;
                    m_singleTapPointId = ptId;
                    m_singleTapDownMs = nowMs;
                    m_singleTapDownX = p.x();
                    m_singleTapDownY = p.y();
                    m_singleTapMaxTravel = 0.0;
                    m_singleTapStartPixelRev = misarin_bridge_pixel_revision();
                    m_singleTapStartOverlayRev = misarin_bridge_overlay_revision();
                    m_singleTapTool = m_activeTool;
                } else {
                    ClearSingleTapState(true);
                }
            } else if (m_singleTapCandidate) {
                if (m_singleTapPointId != ptId) {
                    ClearSingleTapState(true);
                } else {
                    double travel = std::hypot(p.x() - m_singleTapDownX, p.y() - m_singleTapDownY);
                    m_singleTapMaxTravel = std::max(m_singleTapMaxTravel, travel);
                    if (m_singleTapMaxTravel > kSingleTapMaxTravelPx ||
                        (nowMs - m_singleTapDownMs) > kSingleTapMaxMs) {
                        ClearSingleTapState(true);
                    }
                }
            }

            if (m_touchDrawingEnabled) {
                double pressure = (pt.pressure() > 0.0) ? std::clamp(static_cast<double>(pt.pressure()), 0.01, 1.0) : 1.0;
                uint32_t mods = ConvertModifiers(event->modifiers(), Qt::NoButton);

                if (!m_touchStrokeActive) {
                    SyncViewportFast();
                    double r = EffectiveRulerSize();
                    if (p.x() >= r && p.y() >= r) {
                        m_touchStrokeActive = true;
                        m_pointerDown = true;
                        m_isSpraying = (m_activeTool == QStringLiteral("spray") || m_activeTool == QStringLiteral("scatter"));
                        DispatchPointer(kPtrDown, p.x(), p.y(), pressure, 0.0, 0.0, 0.0, kDevTouch, mods, nowMs);
                    }
                } else {
                    DispatchPointer(kPtrMove, p.x(), p.y(), pressure, 0.0, 0.0, 0.0, kDevTouch, mods, nowMs);
                }
            }
        }
        event->accept();
    }

    void keyPressEvent(QKeyEvent* event) override {
        if (!event) return;
        if (!event->isAutoRepeat()) {
            ClearSingleTapState(true);
        }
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
                RequestFrame();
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

        QQuickItem::keyPressEvent(event);
    }

    void keyReleaseEvent(QKeyEvent* event) override {
        if (!event) return;
        if (event->key() == Qt::Key_Space && !event->isAutoRepeat()) {
            if (m_spacePressed || m_middlePanning) {
                bool wasPanning = m_middlePanning;
                m_spacePressed = false;
                m_middlePanning = false;
                if (wasPanning && !m_pointerDown && !m_tabletActive) {
                    setKeepMouseGrab(false);
                }
                if (wasPanning) m_pendingGestureEndFlush = true;
                UpdateCursor();
                m_renderDirty = true;
                RequestFrame();
                event->accept();
                return;
            }
        }
        QQuickItem::keyReleaseEvent(event);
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
            RequestFrame();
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

    bool NeedsContinuousVsync() const {
        if (!isVisible() || width() < 1.0 || height() < 1.0) return false;
        if (m_renderDirty || m_pendingAutoFit || m_dampedZoomActive || m_pendingGestureEndFlush) return true;
        if (std::fabs(m_pendingPanDx) > 1e-6 || std::fabs(m_pendingPanDy) > 1e-6 ||
            std::fabs(m_pendingRotateRad) > 1e-6 || std::fabs(m_pendingImmediateZoom - 1.0) > 1e-6) {
            return true;
        }
        if ((m_pointerDown || m_tabletActive) && !m_tabletCancelled &&
            (m_isSpraying || m_bridgeIsSpraying || m_activeTool == QStringLiteral("spray") || m_activeTool == QStringLiteral("scatter"))) {
            return true;
        }
        if (m_hasMarchingAnts) return true;
        if (m_textPreview.active && m_textPreview.hasCaret &&
            (!m_textPreview.hasSelection || m_textPreview.hasPreedit)) {
            return true;
        }
        return false;
    }

    void AttachWindowFilter(QQuickWindow* win) {
        DetachWindowFilter();
        if (win && m_spaceFilter) {
            win->installEventFilter(m_spaceFilter);
            m_filteredWindow = win;
            // Drive active animations & continuous strokes at native display VSync
            // (120Hz / 144Hz / 240Hz capable, instead of capping at a 16ms QTimer).
            m_frameSwappedConn = QObject::connect(
                win,
                &QQuickWindow::frameSwapped,
                this,
                [this]() {
                    if (!m_vsyncTickQueued.exchange(true, std::memory_order_acq_rel)) {
                        QPointer<CanvasSurfaceItem> weak(this);
                        QMetaObject::invokeMethod(
                            this,
                            [weak]() {
                                if (!weak) return;
                                weak->m_vsyncTickQueued.store(false, std::memory_order_release);
                                if (weak->NeedsContinuousVsync()) {
                                    weak->OnTick(true);
                                }
                            },
                            Qt::QueuedConnection
                        );
                    }
                },
                Qt::DirectConnection
            );
        }
    }

    void DetachWindowFilter() {
        if (m_frameSwappedConn) {
            QObject::disconnect(m_frameSwappedConn);
            m_frameSwappedConn = {};
        }
        m_vsyncTickQueued.store(false, std::memory_order_release);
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

    void OnTick(bool fromVsync) {
        double nowMs = NowMs();
        if (!isVisible() || width() < 1.0 || height() < 1.0) {
            m_lastTickMs = 0.0;
            return;
        }

        // Feed frame clock for FPS HUD telemetry on VSync/active ticks
        if (fromVsync || m_perfOverlayEnabled) {
            m_displayedFpsX10 = misarin_bridge_frame_tick(nowMs);
        }

        double dt = (m_lastTickMs > 0.0)
            ? std::clamp((nowMs - m_lastTickMs) * 0.001, 0.0005, 0.050)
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
        if ((m_pointerDown || m_tabletActive) && !m_tabletCancelled &&
            (m_isSpraying || m_bridgeIsSpraying || m_activeTool == QStringLiteral("spray") || m_activeTool == QStringLiteral("scatter"))) {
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

        if (vpRev != m_lastViewportRev ||
            pixRev != m_lastPixelRev ||
            ovRev != m_lastOverlayRev ||
            !m_hasSyncedOverlay ||
            (m_canvasImage.isNull() && !m_triedInitialPixelPull)) {
            needPaint = true;
        }

        // Keep IME flag synced even if text editing toggled from UI buttons
        bool editingNow = misarin_bridge_text_is_editing() != 0;
        if (editingNow != m_lastTextEditingActive) {
            SyncTextImeState(editingNow);
            needPaint = true;
        }

        if (needPaint) {
            RequestFrame();
        }
    }

    // -------------------------------------------------------------------------
    // 512x512 Bordered Tile Dirty Tracking + Lazy Incremental Mipmap Sync
    // -------------------------------------------------------------------------

    void MarkAllTilesDirty() {
        if (m_canvasImage.isNull()) {
            m_tileDirty.clear();
            return;
        }
        uint32_t imgW = static_cast<uint32_t>(m_canvasImage.width());
        uint32_t imgH = static_cast<uint32_t>(m_canvasImage.height());
        uint32_t cols = (imgW + kTileSize - 1u) / kTileSize;
        uint32_t rows = (imgH + kTileSize - 1u) / kTileSize;
        m_tileDirty.assign(static_cast<size_t>(cols) * static_cast<size_t>(rows), 1u);
    }

    void MarkTilesDirtyForRect(uint32_t rx, uint32_t ry, uint32_t rw, uint32_t rh) {
        if (m_canvasImage.isNull() || rw == 0u || rh == 0u) return;
        uint32_t imgW = static_cast<uint32_t>(m_canvasImage.width());
        uint32_t imgH = static_cast<uint32_t>(m_canvasImage.height());
        uint32_t cols = (imgW + kTileSize - 1u) / kTileSize;
        uint32_t rows = (imgH + kTileSize - 1u) / kTileSize;
        if (m_tileDirty.size() != static_cast<size_t>(cols) * static_cast<size_t>(rows)) {
            m_tileDirty.assign(static_cast<size_t>(cols) * static_cast<size_t>(rows), 1u);
            return;
        }
        // Expand by 1px so adjacent tiles sharing the 1px anti-seam border stay in sync
        uint32_t ex0 = (rx > 0u) ? (rx - 1u) : 0u;
        uint32_t ey0 = (ry > 0u) ? (ry - 1u) : 0u;
        uint32_t ex1 = std::min(imgW, rx + rw + 1u);
        uint32_t ey1 = std::min(imgH, ry + rh + 1u);
        if (ex0 >= ex1 || ey0 >= ey1) return;

        uint32_t tx0 = ex0 / kTileSize;
        uint32_t ty0 = ey0 / kTileSize;
        uint32_t tx1 = (ex1 - 1u) / kTileSize;
        uint32_t ty1 = (ey1 - 1u) / kTileSize;
        for (uint32_t ty = ty0; ty <= ty1 && ty < rows; ++ty) {
            for (uint32_t tx = tx0; tx <= tx1 && tx < cols; ++tx) {
                m_tileDirty[static_cast<size_t>(ty) * static_cast<size_t>(cols) + static_cast<size_t>(tx)] = 1u;
            }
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
            m_mipPyramid.Reset(outW, outH);
            MarkAllTilesDirty();
        }
        if (m_canvasImage.isNull()) return;

        // Premultiplied BGRA8 in memory == QImage::Format_ARGB32_Premultiplied on little-endian!
        size_t const srcStride = static_cast<size_t>(rw) * 4u;
        size_t const dstStride = static_cast<size_t>(m_canvasImage.bytesPerLine());
        if (status == 2 && rx == 0 && ry == 0 && rw == outW && rh == outH && srcStride == dstStride) {
            std::memcpy(m_canvasImage.bits(), m_dirtyBuffer.data(), srcStride * static_cast<size_t>(outH));
            MarkAllTilesDirty();
            m_mipPyramid.MarkDirtyBaseRect(0u, 0u, outW, outH);
        } else {
            uint32_t maxRows = std::min(rh, outH > ry ? (outH - ry) : 0u);
            uint32_t maxCols = std::min(rw, outW > rx ? (outW - rx) : 0u);
            size_t copyBytes = static_cast<size_t>(maxCols) * 4u;
            for (uint32_t row = 0; row < maxRows; ++row) {
                uint8_t* dstRow = m_canvasImage.scanLine(static_cast<int>(ry + row)) + static_cast<size_t>(rx) * 4u;
                uint8_t const* srcRow = m_dirtyBuffer.data() + static_cast<size_t>(row) * srcStride;
                std::memcpy(dstRow, srcRow, copyBytes);
            }
            if (sizeChanged) {
                MarkAllTilesDirty();
                m_mipPyramid.MarkDirtyBaseRect(0u, 0u, outW, outH);
            } else {
                MarkTilesDirtyForRect(rx, ry, maxCols, maxRows);
                m_mipPyramid.MarkDirtyBaseRect(rx, ry, maxCols, maxRows);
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

        QString prevActiveTool = m_activeTool;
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
            m_selectionPreview.subtract = sp.value(QLatin1String("subtract")).toBool(false);
            m_selectionPreview.fill = sp.value(QLatin1String("fill")).toBool(true);
            m_selectionPreview.closed = sp.value(QLatin1String("closed")).toBool(false);
            if (auto bv = sp.value(QLatin1String("bounds")); bv.isArray()) {
                QJsonArray ba = bv.toArray();
                if (ba.size() >= 4) {
                    for (int i = 0; i < 4; ++i) m_selectionPreview.bounds[i] = ba[i].toDouble();
                }
            }
            ReadPt2List(sp, QLatin1String("points"), m_selectionPreview.points);
            m_selectionPreview.hasHover = TryGetPt2(sp, QLatin1String("hover"), m_selectionPreview.hover);
            if (m_selectionPreview.shape == QStringLiteral("lasso")) {
                m_hasMarchingAnts = true;
            }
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

        // Bucket Plaid interactive drag preview guide (Plan B)
        m_bucketPlaidDragPreview = BucketPlaidDragPreview{};
        if (auto bpv = obj.value(QLatin1String("bucket_plaid_drag_preview")); bpv.isObject()) {
            QJsonObject bp = bpv.toObject();
            auto oxVal = bp.value(QLatin1String("origin_x"));
            auto oyVal = bp.value(QLatin1String("origin_y"));
            if (oxVal.isDouble() && oyVal.isDouble()) {
                double ox = oxVal.toDouble();
                double oy = oyVal.toDouble();
                if (std::isfinite(ox) && std::isfinite(oy)) {
                    m_bucketPlaidDragPreview.active = true;
                    m_bucketPlaidDragPreview.origin = Pt2{ox, oy};
                    double cx = bp.value(QLatin1String("current_x")).toDouble(ox);
                    double cy = bp.value(QLatin1String("current_y")).toDouble(oy);
                    m_bucketPlaidDragPreview.current = Pt2{
                        std::isfinite(cx) ? cx : ox,
                        std::isfinite(cy) ? cy : oy
                    };
                    double ang = bp.value(QLatin1String("angle_deg")).toDouble(0.0);
                    m_bucketPlaidDragPreview.angleDeg = std::isfinite(ang) ? ang : 0.0;
                    double ts = bp.value(QLatin1String("tile_size")).toDouble(64.0);
                    m_bucketPlaidDragPreview.tileSize = std::max(1.0, std::isfinite(ts) ? ts : 64.0);
                    m_bucketPlaidDragPreview.dragged = bp.value(QLatin1String("dragged")).toBool(false);
                    m_bucketPlaidDragPreview.scaleUnlocked = bp.value(QLatin1String("scale_unlocked")).toBool(false);
                }
            }
        }

        // Free transform quad & handles
        m_crop.clear();
        const auto crop = obj.value(QLatin1String("crop")).toArray();
        for (const auto& item : crop) {
            const auto a = item.toArray();
            if (a.size() == 6) {
                m_crop.push_back({a[0].toDouble(), a[1].toDouble(), a[2].toDouble(),
                                  a[3].toDouble(), a[4].toDouble(), a[5].toDouble()});
            }
        }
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
            double parsedDiam = cur.value(QLatin1String("diameter")).toDouble(m_cursorDiameter);
            if (std::isfinite(parsedDiam) && parsedDiam > 0.0) {
                m_cursorDiameter = parsedDiam;
            }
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

        if (m_activeTool != prevActiveTool) {
            ClearSingleTapState(true);
        }
        if (m_tabletCancelled && m_activeTool != prevActiveTool) {
            CommitInterruptedFreehandStroke(kDevStylus);
        }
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

    void DrawOverlays(
        QPainter* p,
        double vw,
        double vh,
        QTransform const& overlayWorld,
        bool includeCursor = true
    ) const {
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
            if (m_selectionPreview.shape == QStringLiteral("lasso")) {
                if (m_selectionPreview.fill && pts.size() >= 3) {
                    QPolygonF fillPoly;
                    fillPoly.reserve(static_cast<qsizetype>(pts.size()));
                    for (auto const& pt : pts) fillPoly.append(CanvasToView(pt.x, pt.y, vw, vh));
                    p->setPen(Qt::NoPen);
                    p->setBrush(m_selectionPreview.subtract ? QColor(235, 68, 90, 72) : QColor(138, 43, 226, 85));
                    p->drawPolygon(fillPoly);
                }
                if (pts.size() >= 2) {
                    QPainterPath linePath;
                    linePath.moveTo(CanvasToView(pts[0].x, pts[0].y, vw, vh));
                    for (size_t i = 1; i < pts.size(); ++i) {
                        linePath.lineTo(CanvasToView(pts[i].x, pts[i].y, vw, vh));
                    }
                    if (m_selectionPreview.closed) linePath.closeSubpath();
                    double wrapped = std::fmod(m_marchingPhase, 10.0);
                    if (wrapped < 0.0) wrapped += 10.0;
                    double const strokeW = m_selectionPreview.subtract ? 1.35 : 1.25;
                    p->setBrush(Qt::NoBrush);
                    p->setPen(QPen(QColor(255, 255, 255, 245), strokeW));
                    p->drawPath(linePath);
                    QPen antPen(
                        m_selectionPreview.subtract ? QColor(235, 68, 90, 250) : QColor(16, 16, 20, 245),
                        strokeW
                    );
                    antPen.setDashPattern({5.0 / strokeW, 5.0 / strokeW});
                    antPen.setDashOffset(wrapped / strokeW);
                    p->setPen(antPen);
                    p->drawPath(linePath);
                }
            } else if (m_selectionPreview.shape == QStringLiteral("polygon")) {
                size_t committedCount = pts.size();
                if (m_selectionPreview.hasHover && committedCount >= 2) {
                    auto const& back = pts.back();
                    if (std::fabs(back.x - m_selectionPreview.hover.x) < 1e-3 &&
                        std::fabs(back.y - m_selectionPreview.hover.y) < 1e-3) {
                        committedCount = pts.size() - 1;
                    }
                }
                if (m_selectionPreview.fill && pts.size() >= 3) {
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
                p->setBrush(m_selectionPreview.fill ? QBrush(QColor(138, 43, 226, 85)) : Qt::NoBrush);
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
        for (auto const& item : m_crop) {
            const auto a = CanvasToView(item[0], item[1], vw, vh);
            const auto b = CanvasToView(item[2], item[3], vw, vh);
            QColor color(item[5] < 0 ? Qt::black : Qt::white);
            color.setAlphaF(std::abs(item[5]));
            if (item[4] == 0) {
                p->fillRect(QRectF(a, b).normalized(), color);
            } else {
                p->setPen(QPen(color, item[4], Qt::SolidLine, Qt::FlatCap));
                p->drawLine(a, b);
            }
        }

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

        // 3c. Bucket Plaid interactive drag preview guide (Plan B)
        if (m_bucketPlaidDragPreview.active) {
            QPointF pOrigin = CanvasToView(m_bucketPlaidDragPreview.origin.x, m_bucketPlaidDragPreview.origin.y, vw, vh);
            QPointF pCurr = CanvasToView(m_bucketPlaidDragPreview.current.x, m_bucketPlaidDragPreview.current.y, vw, vh);
            const QColor darkHalo(10, 10, 15, 199);
            const QColor accent(61, 173, 255, 245);
            const QColor crispWhite(255, 255, 255, 245);

            if (m_bucketPlaidDragPreview.dragged) {
                double rad = m_bucketPlaidDragPreview.angleDeg * kPi / 180.0;
                double ux = std::cos(rad);
                double uy = std::sin(rad);
                double vx = -uy;
                double vy = ux;
                double tile = std::max(4.0, m_bucketPlaidDragPreview.tileSize);
                QPointF pU = CanvasToView(
                    m_bucketPlaidDragPreview.origin.x + ux * tile,
                    m_bucketPlaidDragPreview.origin.y + uy * tile,
                    vw, vh
                );
                QPointF pV = CanvasToView(
                    m_bucketPlaidDragPreview.origin.x + vx * tile,
                    m_bucketPlaidDragPreview.origin.y + vy * tile,
                    vw, vh
                );
                QPointF pUV = CanvasToView(
                    m_bucketPlaidDragPreview.origin.x + (ux + vx) * tile,
                    m_bucketPlaidDragPreview.origin.y + (uy + vy) * tile,
                    vw, vh
                );

                // Subtle dashed opposite edges to frame one exact repeat cell.
                QPainterPath cellFar;
                cellFar.moveTo(pU);
                cellFar.lineTo(pUV);
                cellFar.lineTo(pV);
                p->setBrush(Qt::NoBrush);
                QPen cellHaloPen(QColor(10, 10, 15, 107), 2.0, Qt::CustomDashLine, Qt::FlatCap, Qt::MiterJoin);
                cellHaloPen.setDashPattern({4.0 / 2.0, 4.0 / 2.0});
                p->setPen(cellHaloPen);
                p->drawPath(cellFar);

                QPen cellCorePen(QColor(255, 255, 255, 158), 1.0, Qt::CustomDashLine, Qt::FlatCap, Qt::MiterJoin);
                cellCorePen.setDashPattern({4.0, 4.0});
                p->setPen(cellCorePen);
                p->drawPath(cellFar);

                // Primary warp/weft unit period bars from origin.
                QPen barHaloPen(QColor(10, 10, 15, 158), 2.6, Qt::SolidLine, Qt::RoundCap);
                QPen barCorePen(QColor(255, 255, 255, 224), 1.3, Qt::SolidLine, Qt::RoundCap);
                const QPointF axisEnds[2] = { pU, pV };
                for (int i = 0; i < 2; ++i) {
                    p->setPen(barHaloPen);
                    p->drawLine(pOrigin, axisEnds[i]);
                    p->setPen(barCorePen);
                    p->drawLine(pOrigin, axisEnds[i]);
                }

                // Direction guide line from origin to current cursor.
                p->setPen(QPen(QColor(10, 10, 15, 173), 3.0, Qt::SolidLine, Qt::RoundCap));
                p->drawLine(pOrigin, pCurr);
                p->setPen(QPen(accent, 1.6, Qt::SolidLine, Qt::RoundCap));
                p->drawLine(pOrigin, pCurr);

                // Endpoint indicator: solid accent dot when tile scaling is unlocked, hollow white ring when locked.
                if (m_bucketPlaidDragPreview.scaleUnlocked) {
                    p->setBrush(Qt::NoBrush);
                    p->setPen(QPen(darkHalo, 2.0));
                    p->drawEllipse(pCurr, 6.2, 6.2);
                    p->setBrush(accent);
                    p->setPen(QPen(crispWhite, 1.4));
                    p->drawEllipse(pCurr, 5.0, 5.0);
                } else {
                    p->setBrush(Qt::NoBrush);
                    p->setPen(QPen(darkHalo, 2.6));
                    p->drawEllipse(pCurr, 5.2, 5.2);
                    p->setPen(QPen(crispWhite, 1.5));
                    p->drawEllipse(pCurr, 5.2, 5.2);
                }
            }

            // Origin dual-contrast anchor ring (visible on both dark and light artwork).
            p->setBrush(Qt::NoBrush);
            p->setPen(QPen(darkHalo, 2.8));
            p->drawEllipse(pOrigin, 6.0, 6.0);
            p->setPen(QPen(crispWhite, 1.5));
            p->drawEllipse(pOrigin, 6.0, 6.0);
            p->setBrush(accent);
            p->setPen(Qt::NoPen);
            p->drawEllipse(pOrigin, 2.0, 2.0);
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

        // 6. Tool-aware cursor overlay (drawn in GPU Scene Graph on the primary GPU path;
        //    only drawn by QPainter here during CPU fallback)
        if (includeCursor && m_hoverValid && !IsNavOverlayHidden()) {
            QPointF center(m_hoverViewX, m_hoverViewY);
            if (m_brushResizing) {
                center = CanvasToView(m_overlayCursorCanvasX, m_overlayCursorCanvasY, vw, vh);
            }
            if (m_cursorKind == QStringLiteral("brush")) {
                float liveDiam = misarin_bridge_live_brush_cursor_diameter();
                double effDiam = (std::isfinite(liveDiam) && liveDiam > 0.0f)
                    ? static_cast<double>(liveDiam)
                    : m_cursorDiameter;
                double screenDiam = (std::isfinite(effDiam) && effDiam > 0.0)
                    ? (effDiam * z) : 1.0;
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

    void DrawRulers(QPainter* p, double vw, double vh) const {
        if (!m_showRulers || vw <= kRulerSize || vh <= kRulerSize) return;
        double r = kRulerSize;
        double paintW = vw - r;
        double paintH = vh - r;
        double z = std::max(0.05, m_zoom);
        double step = SelectRulerStep(z);
        int subCount = (step >= 4.0) ? ((static_cast<int>(step) % 4 == 0) ? 4 : 5) : 1;
        double subStep = step / static_cast<double>(subCount);

        QColor bgCol = m_chrome.rulerBg;
        QColor borderCol = m_chrome.rulerBorder;
        QColor majorCol = m_chrome.rulerMajor;
        QColor minorCol = m_chrome.rulerMinor;
        QColor textCol = m_chrome.rulerText;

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
            m_lastStrokeCanvasX = cx;
            m_lastStrokeCanvasY = cy;
            m_lastStrokeDev = devType;
            m_hasLastStrokeCanvasPos = true;
        } else if (kind == kPtrUp || kind == kPtrCancel) {
            m_hasLastStrokeCanvasPos = false;
        }

        float prevLiveDiam = misarin_bridge_live_brush_cursor_diameter();
        int32_t changed = misarin_bridge_pointer_event_ext(
            kind, cx, cy, pressure, tiltX, tiltY, barrelRotDeg, devType, mods, tsMs
        );
        float nextLiveDiam = misarin_bridge_live_brush_cursor_diameter();
        if (changed != 0 || (kind == kPtrHover && hoverMoved) || nextLiveDiam != prevLiveDiam) {
            m_renderDirty = true;
            RequestFrame();
        }
    }

    void CommitInterruptedFreehandStroke(uint32_t fallbackDev) {
        double cx = m_hasLastStrokeCanvasPos ? m_lastStrokeCanvasX : 0.0;
        double cy = m_hasLastStrokeCanvasPos ? m_lastStrokeCanvasY : 0.0;
        uint32_t devType = m_hasLastStrokeCanvasPos ? m_lastStrokeDev : fallbackDev;
        m_tabletActive = false;
        m_tabletCancelled = false;
        m_pointerDown = false;
        m_isSpraying = false;
        m_hasLastStrokeCanvasPos = false;
        setKeepMouseGrab(false);
        misarin_bridge_pointer_event(kPtrUp, cx, cy, 0.0, 0.0, 0.0, devType, 0, NowMs());
        ArmUiTouchGuardCooldown();
        UpdateCursor();
        m_renderDirty = true;
        RequestFrame();
    }

    void HandleTabletLeaveProximity() {
        bool hadProximity = m_tabletProximity;
        m_tabletProximity = false;
        if (m_tabletActive) {
            if (!m_middlePanning && !m_toolPanning && !m_toolRotating &&
                misarin_bridge_is_freehand_stroke_active() != 0) {
                m_tabletCancelled = true;
                m_isSpraying = false;
                ArmUiTouchGuardCooldown();
            } else {
                m_tabletActive = false;
                m_tabletCancelled = false;
                CancelActivePointer(kDevStylus);
                ArmUiTouchGuardCooldown();
            }
        } else if (hadProximity) {
            ArmUiTouchGuardCooldown();
        }
    }

    void CancelActivePointer(uint32_t devType) {
        m_pointerDown = false;
        m_isSpraying = false;
        m_tabletCancelled = false;
        m_hasLastStrokeCanvasPos = false;
        setKeepMouseGrab(false);
        misarin_bridge_pointer_event(kPtrCancel, 0.0, 0.0, 0.0, 0.0, 0.0, devType, 0, NowMs());
        m_renderDirty = true;
        RequestFrame();
    }

    void TriggerUndoAction() {
        if (m_actions.undo) {
            m_actions.undo();
        } else {
            misarin_bridge_gesture(kGestureTwoFingerTapUndo, 1.0, 0.0, 0.0, 0.0);
        }
        m_renderDirty = true;
        RequestFrame();
    }

    void TriggerRedoAction() {
        if (m_actions.redo) {
            m_actions.redo();
        } else {
            misarin_bridge_gesture(kGestureThreeFingerTapRedo, 1.0, 0.0, 0.0, 0.0);
        }
        m_renderDirty = true;
        RequestFrame();
    }

    void ClearSingleTapState(bool clearPrev) {
        m_singleTapCandidate = false;
        m_singleTapPaired = false;
        m_singleTapPairedTap1Committed = false;
        m_singleTapPointId = -1;
        m_singleTapMaxTravel = 0.0;
        m_singleTapTool.clear();
        if (clearPrev) {
            m_hasPrevSingleTap = false;
            m_prevSingleTapCommittedUndo = false;
        }
    }

    static bool IsSingleTapUndoSkippedTool(QString const& tool) {
        return tool == QStringLiteral("text") ||
               tool == QStringLiteral("curve_pen") ||
               tool == QStringLiteral("vector_pen") ||
               tool == QStringLiteral("perspective_pen") ||
               tool == QStringLiteral("selection");
    }

    static bool IsInstantCommitTouchTool(QString const& tool) {
        return tool == QStringLiteral("bucket") ||
               tool == QStringLiteral("magic_wand");
    }

    bool IsSingleTapUndoAllowedAt(double vx, double vy) const {
        if (m_modalOpen) return false;
        if (misarin_bridge_text_is_editing() != 0) return false;
        double r = EffectiveRulerSize();
        if (vx < r || vy < r) return false;
        if (m_touchDrawingEnabled && IsSingleTapUndoSkippedTool(m_activeTool)) {
            return false;
        }
        return true;
    }

    bool DidTouchTapCommitUndo(
        QString const& tool,
        uint64_t startPixelRev,
        uint64_t startOverlayRev
    ) const {
        if (!m_touchDrawingEnabled) return false;
        if (tool == QStringLiteral("hand") ||
            tool == QStringLiteral("rotate") ||
            tool == QStringLiteral("eyedropper")) {
            return false;
        }
        if (tool == QStringLiteral("selection_pen") ||
            tool == QStringLiteral("magic_wand")) {
            return misarin_bridge_overlay_revision() != startOverlayRev;
        }
        return misarin_bridge_pixel_revision() != startPixelRev;
    }

    void RecordAndMeasureTouchTravel(QList<QEventPoint> const& pts) {
        for (auto const& pt : pts) {
            int id = pt.id();
            QPointF pos = pt.position();
            bool found = false;
            for (auto const& sp : m_touchStartPoints) {
                if (sp.id == id) {
                    double travel = std::hypot(pos.x() - sp.x, pos.y() - sp.y);
                    m_touchMaxTravel = std::max(m_touchMaxTravel, travel);
                    found = true;
                    break;
                }
            }
            if (!found) {
                m_touchStartPoints.push_back(TouchStartPoint{id, pos.x(), pos.y()});
            }
        }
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
        if (m_tabletCancelled) {
            CommitInterruptedFreehandStroke(kDevStylus);
        }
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
            setKeepMouseGrab(true);
            UpdateCursor();
            m_renderDirty = true;
            RequestFrame();
            event->accept();
            return;
        }
        if (btn == Qt::LeftButton && m_activeTool == QStringLiteral("hand")) {
            m_toolPanning = true;
            m_lastPanX = pos.x();
            m_lastPanY = pos.y();
            setKeepMouseGrab(true);
            UpdateCursor();
            m_renderDirty = true;
            RequestFrame();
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
            setKeepMouseGrab(true);
            UpdateCursor();
            m_renderDirty = true;
            RequestFrame();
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
                    RequestFrame();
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
        m_isSpraying = (m_activeTool == QStringLiteral("spray") || m_activeTool == QStringLiteral("scatter"));
        setKeepMouseGrab(true);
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

        if (kind == kPtrDown && m_tabletActive && m_tabletCancelled) {
            if (misarin_bridge_is_freehand_stroke_active() == 0) {
                m_tabletActive = false;
                m_tabletCancelled = false;
                m_pointerDown = false;
                m_isSpraying = false;
                m_hasLastStrokeCanvasPos = false;
                setKeepMouseGrab(false);
            } else {
                m_tabletCancelled = false;
                m_pointerDown = true;
                m_isSpraying = (m_activeTool == QStringLiteral("spray") || m_activeTool == QStringLiteral("scatter"));
                setKeepMouseGrab(true);
                kind = kPtrMove;
            }
        }

        if (kind == kPtrDown) {
            ClearSingleTapState(true);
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
                setKeepMouseGrab(true);
                UpdateCursor();
                m_renderDirty = true;
                RequestFrame();
                return;
            }
            if (ev->button() != Qt::RightButton && m_activeTool == QStringLiteral("hand")) {
                m_tabletActive = true;
                m_toolPanning = true;
                m_lastPanX = vx;
                m_lastPanY = vy;
                setKeepMouseGrab(true);
                UpdateCursor();
                m_renderDirty = true;
                RequestFrame();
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
                setKeepMouseGrab(true);
                UpdateCursor();
                m_renderDirty = true;
                RequestFrame();
                return;
            }
            m_tabletActive = true;
            m_pointerDown = true;
            m_isSpraying = (m_activeTool == QStringLiteral("spray") || m_activeTool == QStringLiteral("scatter"));
            setKeepMouseGrab(true);
        } else if (kind == kPtrMove && (m_middlePanning || m_toolPanning)) {
            double dx = vx - m_lastPanX;
            double dy = vy - m_lastPanY;
            m_lastPanX = vx;
            m_lastPanY = vy;
            m_pendingPanDx += dx;
            m_pendingPanDy += dy;
            m_renderDirty = true;
            RequestFrame();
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
                RequestFrame();
            }
            return;
        } else if (kind == kPtrUp) {
            m_tabletActive = false;
            m_tabletCancelled = false;
            setKeepMouseGrab(false);
            ArmUiTouchGuardCooldown();
            if (m_middlePanning || m_toolPanning || m_toolRotating) {
                m_middlePanning = false;
                m_toolPanning = false;
                m_toolRotating = false;
                m_pendingGestureEndFlush = true;
                UpdateCursor();
                m_renderDirty = true;
                RequestFrame();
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
        if (m_modalOpen) {
            shape = Qt::ArrowCursor;
        } else if (m_middlePanning || m_toolPanning) {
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
            shape = (m_hoverValid && !m_modalOpen) ? Qt::BlankCursor : Qt::ArrowCursor;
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
            RequestFrame();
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
            RequestFrame();
            NotifyInputMethodUpdated();
            return true;
        }
        return false;
    }

    void DispatchTextKeyAction(uint32_t actionCode, uint32_t mods) {
        if (misarin_bridge_text_key_action(actionCode, mods) != 0) {
            m_renderDirty = true;
            RequestFrame();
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
                        RequestFrame();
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
    QMetaObject::Connection m_frameSwappedConn;
    std::atomic<bool> m_vsyncTickQueued{false};

    // GPU-first / CPU-fallback child layers & backend state
    CanvasOverlayItem* m_overlayItem = nullptr;
    CanvasTopRulerItem* m_topRulerItem = nullptr;
    CanvasLeftRulerItem* m_leftRulerItem = nullptr;
    CanvasCpuFallbackItem* m_cpuFallbackItem = nullptr;
    bool m_forceSoftwareEnv = false;
    bool m_cpuFallbackActive = false;
    QString m_fallbackReason;
    QString m_reportedBackendLabel;

    // GPU tile dirty mask, lazy polyphase mipmap pyramid & cursor vertex scratch
    std::vector<uint8_t> m_tileDirty;
    CanvasMipPyramid m_mipPyramid;
    int m_activeFilterTier = 1;
    int m_activeMipLevel = 0;
    std::vector<QSGGeometry::ColoredPoint2D> m_cursorVertsScratch;

    // Ruler dirty fingerprints (avoid repainting 18px strips unless changed)
    double m_lastRulerVw = -1.0;
    double m_lastRulerVh = -1.0;
    double m_lastRulerZoom = -1.0;
    double m_lastRulerPanX = 1e9;
    double m_lastRulerPanY = 1e9;
    uint32_t m_lastRulerCw = 0;
    uint32_t m_lastRulerCh = 0;
    bool m_lastRulerDark = true;
    bool m_lastRulerMirror = false;
    CanvasChrome m_lastRulerChrome;
    int m_lastRulerHoverX = -999999;
    int m_lastRulerHoverY = -999999;

    // Overlay dirty fingerprints (skip QPainter when static vector overlays didn't change)
    double m_lastOvVw = -1.0;
    double m_lastOvVh = -1.0;
    double m_lastOvZoom = -1.0;
    double m_lastOvPanX = 1e9;
    double m_lastOvPanY = 1e9;
    double m_lastOvRot = -9999.0;
    bool m_lastOvMirror = false;
    bool m_lastOvDark = true;
    uint64_t m_lastOvRev = 0;
    double m_lastOvMarchingPhase = -1.0;
    float m_lastOvCaretAlpha = -1.0f;
    bool m_lastOvPerfEnabled = false;
    uint32_t m_lastOvFpsX10 = 0;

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
    CanvasChrome m_chrome = CanvasChrome::Neutral(true);
    int64_t m_lastPropRevision = -1;
    double m_lastPropZoom = -1.0;
    double m_lastPropRot = -9999.0;
    double m_lastPropDarkBrightness = -1.0;
    uint32_t m_propCanvasWidth = 1024;
    uint32_t m_propCanvasHeight = 1024;
    bool m_propShowPixelGrid = false;
    bool m_touchDrawingEnabled = true;
    bool m_stylusPressureEnabled = true;
    bool m_blockUiTouchWhileDrawing = true;
    qint64 m_uiTouchGuardCooldownUntilMs = 0;
    bool m_outerTouchGestureBlocked = false;
    qint64 m_suppressSynthMouseUntilMs = 0;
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
    bool m_tabletCancelled = false;
    bool m_hasLastStrokeCanvasPos = false;
    double m_lastStrokeCanvasX = 0.0;
    double m_lastStrokeCanvasY = 0.0;
    uint32_t m_lastStrokeDev = kDevMouse;
    bool m_touchActive = false;
    bool m_touchStrokeActive = false;
    bool m_touchGestureActive = false;
    bool m_touchTapEligible = false;
    bool m_touchTransformLocked = false;
    bool m_touchEverReleasedFinger = false;
    int m_touchPrevActiveCount = 0;
    int m_touchMaxFingers = 0;
    double m_touchGestureStartMs = 0.0;
    double m_touchMaxTravel = 0.0;
    double m_touchInitCentroidX = 0.0;
    double m_touchInitCentroidY = 0.0;
    double m_touchInitDist = 1.0;
    double m_touchInitAngle = 0.0;
    double m_touchPrevCentroidX = 0.0;
    double m_touchPrevCentroidY = 0.0;
    double m_touchPrevDist = 1.0;
    double m_touchPrevAngle = 0.0;
    double m_lastMultiTouchTransformEndMs = -1e9;
    std::vector<TouchStartPoint> m_touchStartPoints;

    // Single-finger touch double-tap undo state (strictly touch-only)
    bool m_singleTapCandidate = false;
    bool m_singleTapPaired = false;
    bool m_singleTapPairedTap1Committed = false;
    int m_singleTapPointId = -1;
    double m_singleTapDownMs = 0.0;
    double m_singleTapDownX = 0.0;
    double m_singleTapDownY = 0.0;
    double m_singleTapMaxTravel = 0.0;
    uint64_t m_singleTapStartPixelRev = 0;
    uint64_t m_singleTapStartOverlayRev = 0;
    QString m_singleTapTool;
    bool m_hasPrevSingleTap = false;
    double m_prevSingleTapUpMs = 0.0;
    double m_prevSingleTapDownX = 0.0;
    double m_prevSingleTapDownY = 0.0;
    bool m_prevSingleTapCommittedUndo = false;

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
    bool m_modalOpen = false;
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
    BucketPlaidDragPreview m_bucketPlaidDragPreview;
    std::vector<std::array<double, 6>> m_crop;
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

inline CanvasOverlayItem::CanvasOverlayItem(CanvasSurfaceItem* owner)
    : QQuickPaintedItem(owner), m_owner(owner) {
    setAntialiasing(true);
    setOpaquePainting(false);
    setAcceptedMouseButtons(Qt::NoButton);
    setAcceptHoverEvents(false);
    setAcceptTouchEvents(false);
}

inline void CanvasOverlayItem::paint(QPainter* painter) {
    if (m_owner) m_owner->PaintOverlayOnly(painter);
}

inline CanvasTopRulerItem::CanvasTopRulerItem(CanvasSurfaceItem* owner)
    : QQuickPaintedItem(owner), m_owner(owner) {
    setAntialiasing(false);
    setOpaquePainting(true);
    setAcceptedMouseButtons(Qt::NoButton);
    setAcceptHoverEvents(false);
    setAcceptTouchEvents(false);
}

inline void CanvasTopRulerItem::paint(QPainter* painter) {
    if (m_owner) m_owner->PaintTopRuler(painter);
}

inline CanvasLeftRulerItem::CanvasLeftRulerItem(CanvasSurfaceItem* owner)
    : QQuickPaintedItem(owner), m_owner(owner) {
    setAntialiasing(false);
    setOpaquePainting(true);
    setAcceptedMouseButtons(Qt::NoButton);
    setAcceptHoverEvents(false);
    setAcceptTouchEvents(false);
}

inline void CanvasLeftRulerItem::paint(QPainter* painter) {
    if (m_owner) m_owner->PaintLeftRuler(painter);
}

inline CanvasCpuFallbackItem::CanvasCpuFallbackItem(CanvasSurfaceItem* owner)
    : QQuickPaintedItem(owner), m_owner(owner) {
    setAntialiasing(true);
    setOpaquePainting(true);
    setAcceptedMouseButtons(Qt::NoButton);
    setAcceptHoverEvents(false);
    setAcceptTouchEvents(false);
}

inline void CanvasCpuFallbackItem::paint(QPainter* painter) {
    if (m_owner) m_owner->PaintCpuFallback(painter);
}

inline bool SpaceKeyFilter::eventFilter(QObject* watched, QEvent* event) {
    return m_owner ? m_owner->HandleWindowFilterEvent(watched, event) : false;
}

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    auto* item = new CanvasSurfaceItem(actions);

    bern::Reactive::Run([weak = QPointer<CanvasSurfaceItem>(item), props, theme]() {
        if (!weak) return;
        bern::qt::B::SetBernTooltipsEnabled(props.show_tooltips());
        CanvasChrome chrome = props.system_dynamic_color()
            ? CanvasChrome::FromTheme(theme)
            : CanvasChrome::Neutral(theme.is_dark());
        weak->SyncProps(
            theme.is_dark(),
            chrome,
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
            props.block_ui_touch_while_drawing(),
            props.dark_brightness(),
            props.canvas_filter_mode(),
            props.modal_open()
        );
    });

    return item;
}
