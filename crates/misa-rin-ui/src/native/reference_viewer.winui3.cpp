// Co-located WinUI 3 (`BERN_WINUI == 1`) / XAML Islands (`BERN_WINUI == 0`) native
// Reference Image Viewer (`id: reference_viewer`).
//
// Features:
// - Zero-copy cached RGBA pixel fetch via `misarin_bridge_ref_rgba` (re-fetched ONLY when
//   `card_id` or `misarin_bridge_ref_revision()` / `props.revision` changes).
// - Checkerboard transparency backdrop, centered aspect-fit layout, strict nearest-neighbor
//   sampling at all zoom levels with HiDPI physical-pixel WriteableBitmap alignment.
// - Independent zoom (`0.35x` - `8.0x`) with cursor-anchored mouse wheel zoom & left-drag pan.
// - Pixel-accurate eyedropper when `eyedropper_active` is true OR `Alt` (`VK_MENU`) is held:
//   locks pan/zoom, shows dual-contrast crosshair + live sampled color ring, calls
//   `misarin_bridge_ref_eyedrop(..., commit=0)` during drag and `commit=1` on release.
//
// Compiled inside `namespace bern::winui::native_*` (and `bern::islands::native_*`);
// do NOT add `#include <...>` directives here.

extern "C" {
uint64_t misarin_bridge_ref_revision();
int32_t misarin_bridge_ref_rgba(
    uint8_t const* card_id_ptr,
    size_t card_id_len,
    uint8_t* out_buf,
    size_t buf_len,
    uint32_t* out_w,
    uint32_t* out_h,
    uint64_t* out_rev
);
int32_t misarin_bridge_ref_view_update(
    uint8_t const* card_id_ptr,
    size_t card_id_len,
    double zoom,
    double pan_x,
    double pan_y
);
uint32_t misarin_bridge_ref_eyedrop(
    uint8_t const* card_id_ptr,
    size_t card_id_len,
    double u,
    double v,
    int32_t commit
);
}

struct ReferenceViewerState : std::enable_shared_from_this<ReferenceViewerState> {
    static constexpr double kMinZoom = 0.35;
    static constexpr double kMaxZoom = 8.0;

    enum class DragMode { None, Pan, Eyedrop };

    controls::Grid root;
    controls::Image viewImage;
    controls::Canvas overlayCanvas;
    media::RectangleGeometry rootClip;
    media::RectangleGeometry overlayClip;
    xaml::DispatcherTimer liveTimer{nullptr};
    winrt::weak_ref<xaml::XamlRoot> xamlRootWeak{nullptr};
    winrt::event_token xamlRootChangedToken{};
    double lastRasterScale = 1.0;

    // Crosshair & eyedropper preview ring shapes (zero-allocation 120Hz overlay updates)
    xaml::Shapes::Line crossHOuter;
    xaml::Shapes::Line crossVOuter;
    xaml::Shapes::Line crossHInner;
    xaml::Shapes::Line crossVInner;
    xaml::Shapes::Ellipse previewRingOuter;
    xaml::Shapes::Ellipse previewRingColor;
    xaml::Shapes::Ellipse previewRingInner;

    media::Imaging::WriteableBitmap bitmap{nullptr};
    int32_t bmpW = 0;
    int32_t bmpH = 0;

    // Cached source RGBA image (fetched only on card_id or revision change)
    std::string cardId;
    uint64_t fetchedBridgeRev = 0;
    int64_t lastPropRev = -1;
    uint32_t srcW = 0;
    uint32_t srcH = 0;
    std::vector<uint8_t> srcRgba;

    // Viewport state (logical DIPs)
    double viewW = 320.0;
    double viewH = 300.0;
    double zoom = 1.0;
    double panX = 0.0;
    double panY = 0.0;
    bool isDark = true;
    double darkBrightness = 0.50;
    bool eyedropperProp = false;

    // Interaction state
    DragMode dragMode = DragMode::None;
    uint32_t activePointerId = 0;
    double lastPtrX = 0.0;
    double lastPtrY = 0.0;
    bool hoverActive = false;
    double hoverX = 0.0;
    double hoverY = 0.0;
    uint32_t sampledArgb = 0;
    bool hasSampledColor = false;

    struct DrawRect {
        double x = 0.0;
        double y = 0.0;
        double w = 0.0;
        double h = 0.0;
        double effScale = 1.0;
        bool valid = false;
    };

    static bool IsAltDown() {
        return (::GetKeyState(VK_MENU) & 0x8000) != 0;
    }

    bool IsEyedropperActive() const {
        return eyedropperProp || IsAltDown();
    }

    DrawRect ComputeDrawRect() const {
        DrawRect r;
        if (srcW == 0 || srcH == 0 || viewW <= 1.0 || viewH <= 1.0) {
            return r;
        }
        double iw = static_cast<double>(srcW);
        double ih = static_cast<double>(srcH);
        double baseScale = (std::min)(viewW / iw, viewH / ih);
        double eff = baseScale * zoom;
        r.w = iw * eff;
        r.h = ih * eff;
        r.x = (viewW - r.w) * 0.5 + panX;
        r.y = (viewH - r.h) * 0.5 + panY;
        r.effScale = eff;
        r.valid = (r.w > 0.5 && r.h > 0.5);
        return r;
    }

    bool LocalToUv(double px, double py, double& uOut, double& vOut, bool clampToImage) const {
        auto dr = ComputeDrawRect();
        if (!dr.valid) return false;
        double u = (px - dr.x) / dr.w;
        double v = (py - dr.y) / dr.h;
        if (!clampToImage && (u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0)) {
            return false;
        }
        uOut = (std::clamp)(u, 0.0, 1.0);
        vOut = (std::clamp)(v, 0.0, 1.0);
        return true;
    }

    uint32_t SampleLocalArgb(double u, double v) const {
        if (srcW == 0 || srcH == 0 || srcRgba.size() < static_cast<size_t>(srcW) * srcH * 4) {
            return 0;
        }
        uint32_t sx = (std::min)(srcW - 1, static_cast<uint32_t>(std::floor((std::clamp)(u, 0.0, 1.0) * srcW)));
        uint32_t sy = (std::min)(srcH - 1, static_cast<uint32_t>(std::floor((std::clamp)(v, 0.0, 1.0) * srcH)));
        size_t off = (static_cast<size_t>(sy) * srcW + sx) * 4;
        return (0xFFu << 24)
            | (static_cast<uint32_t>(srcRgba[off + 0]) << 16)
            | (static_cast<uint32_t>(srcRgba[off + 1]) << 8)
            | static_cast<uint32_t>(srcRgba[off + 2]);
    }

    bool RefreshSourcePixelsIfNeeded(bool force) {
        uint64_t curBridgeRev = misarin_bridge_ref_revision();
        if (!force && curBridgeRev == fetchedBridgeRev && srcW > 0 && srcH > 0) {
            return false;
        }
        uint32_t w = 0, h = 0;
        uint64_t rev = 0;
        uint8_t const* idPtr = cardId.empty() ? nullptr : reinterpret_cast<uint8_t const*>(cardId.data());
        size_t idLen = cardId.size();

        int32_t res = misarin_bridge_ref_rgba(
            idPtr, idLen,
            srcRgba.empty() ? nullptr : srcRgba.data(),
            srcRgba.size(),
            &w, &h, &rev
        );
        if (res < 0) {
            size_t required = static_cast<size_t>(-res);
            srcRgba.resize(required);
            res = misarin_bridge_ref_rgba(
                idPtr, idLen,
                srcRgba.data(),
                srcRgba.size(),
                &w, &h, &rev
            );
        }
        if (res > 0 && w > 0 && h > 0) {
            srcW = w;
            srcH = h;
            fetchedBridgeRev = rev;
            return true;
        }
        srcW = 0;
        srcH = 0;
        srcRgba.clear();
        fetchedBridgeRev = curBridgeRev;
        return true;
    }

    double RasterScale() const {
        double s = root.XamlRoot() ? root.XamlRoot().RasterizationScale() : 1.0;
        return (std::isfinite(s) && s > 0.0) ? s : 1.0;
    }

    void AttachXamlRootHook() {
        DetachXamlRootHook();
        auto xr = root.XamlRoot();
        if (!xr) return;
        xamlRootWeak = winrt::make_weak(xr);
        lastRasterScale = RasterScale();
        std::weak_ptr<ReferenceViewerState> weak = shared_from_this();
        xamlRootChangedToken = xr.Changed([weak](auto const&, auto const&) {
            auto st = weak.lock();
            if (!st) return;
            double curScale = st->RasterScale();
            if (std::fabs(curScale - st->lastRasterScale) > 1e-4) {
                st->lastRasterScale = curScale;
                st->RenderViewportBitmap();
                st->UpdateOverlay();
            }
        });
    }

    void DetachXamlRootHook() {
        if (xamlRootChangedToken.value != 0) {
            if (auto xr = xamlRootWeak.get()) {
                xr.Changed(xamlRootChangedToken);
            }
            xamlRootChangedToken = {};
        }
        xamlRootWeak = nullptr;
    }

    void RenderViewportBitmap() {
        double scale = RasterScale();
        lastRasterScale = scale;
        int32_t targetW = (std::clamp)(static_cast<int32_t>(std::lround(viewW * scale)), 1, 4096);
        int32_t targetH = (std::clamp)(static_cast<int32_t>(std::lround(viewH * scale)), 1, 4096);
        if (!bitmap || bmpW != targetW || bmpH != targetH) {
            bitmap = media::Imaging::WriteableBitmap(targetW, targetH);
            bmpW = targetW;
            bmpH = targetH;
            viewImage.Source(bitmap);
        }

        auto buf = bitmap.PixelBuffer();
        uint8_t* dst = buf.data();
        if (!dst || buf.Length() < static_cast<uint32_t>(targetW * targetH * 4)) {
            return;
        }

        // Neutral darkroom / light surround background synced with darkBrightness
        double clampedB = (std::clamp)(std::isfinite(darkBrightness) ? darkBrightness : 0.50, 0.0, 1.0);
        uint8_t darkBgC = static_cast<uint8_t>(std::lround(20.0 + clampedB * 40.0));
        uint8_t bgC = isDark ? darkBgC : 0xEA;
        // Checkerboard colors behind transparent reference regions
        uint8_t chkA = isDark ? 0x30 : 0xD8;
        uint8_t chkB = isDark ? 0x26 : 0xEC;

        // Fill surround quickly
        for (int32_t i = 0; i < targetW * targetH; ++i) {
            size_t off = static_cast<size_t>(i) * 4;
            dst[off + 0] = bgC;
            dst[off + 1] = bgC;
            dst[off + 2] = bgC;
            dst[off + 3] = 255;
        }

        auto dr = ComputeDrawRect();
        if (!dr.valid || srcRgba.size() < static_cast<size_t>(srcW) * srcH * 4) {
            bitmap.Invalidate();
            return;
        }

        double sxScale = static_cast<double>(targetW) / (std::max)(1.0, viewW);
        double syScale = static_cast<double>(targetH) / (std::max)(1.0, viewH);
        double dx0 = dr.x * sxScale;
        double dy0 = dr.y * syScale;
        double dw = dr.w * sxScale;
        double dh = dr.h * syScale;

        int32_t xStart = (std::max)(0, static_cast<int32_t>(std::floor(dx0)));
        int32_t yStart = (std::max)(0, static_cast<int32_t>(std::floor(dy0)));
        int32_t xEnd = (std::min)(targetW, static_cast<int32_t>(std::ceil(dx0 + dw)));
        int32_t yEnd = (std::min)(targetH, static_cast<int32_t>(std::ceil(dy0 + dh)));

        double invDw = 1.0 / (std::max)(1e-9, dw);
        double invDh = 1.0 / (std::max)(1e-9, dh);
        uint32_t maxSx = srcW - 1;
        uint32_t maxSy = srcH - 1;
        int32_t tilePx = (std::max)(1, static_cast<int32_t>(std::lround(8.0 * scale)));

        for (int32_t py = yStart; py < yEnd; ++py) {
            double v = ((static_cast<double>(py) + 0.5) - dy0) * invDh;
            if (v < 0.0 || v >= 1.0) continue;
            uint32_t sy0 = static_cast<uint32_t>((std::clamp)(static_cast<int32_t>(std::floor(v * srcH)), 0, static_cast<int32_t>(maxSy)));

            size_t rowOff = static_cast<size_t>(py) * targetW * 4;
            int32_t chkRow = (py / tilePx) & 1;

            for (int32_t px = xStart; px < xEnd; ++px) {
                double u = ((static_cast<double>(px) + 0.5) - dx0) * invDw;
                if (u < 0.0 || u >= 1.0) continue;

                // Strict nearest-neighbor sampling at all zoom levels
                uint32_t sx0 = static_cast<uint32_t>((std::clamp)(static_cast<int32_t>(std::floor(u * srcW)), 0, static_cast<int32_t>(maxSx)));
                size_t sOff = (static_cast<size_t>(sy0) * srcW + sx0) * 4;
                uint8_t sr = srcRgba[sOff + 0];
                uint8_t sg = srcRgba[sOff + 1];
                uint8_t sb = srcRgba[sOff + 2];
                uint8_t sa = srcRgba[sOff + 3];

                uint8_t chk = (((px / tilePx) & 1) ^ chkRow) ? chkA : chkB;
                uint8_t outR, outG, outB;
                if (sa == 255) {
                    outR = sr;
                    outG = sg;
                    outB = sb;
                } else if (sa == 0) {
                    outR = chk;
                    outG = chk;
                    outB = chk;
                } else {
                    uint32_t a = sa;
                    uint32_t invA = 255 - a;
                    outR = static_cast<uint8_t>((sr * a + chk * invA) / 255);
                    outG = static_cast<uint8_t>((sg * a + chk * invA) / 255);
                    outB = static_cast<uint8_t>((sb * a + chk * invA) / 255);
                }

                size_t dOff = rowOff + static_cast<size_t>(px) * 4;
                dst[dOff + 0] = outB;
                dst[dOff + 1] = outG;
                dst[dOff + 2] = outR;
                dst[dOff + 3] = 255;
            }
        }

        bitmap.Invalidate();
    }

    void UpdateOverlay() {
        bool show = hoverActive && IsEyedropperActive() && srcW > 0 && srcH > 0;
        auto vis = show ? xaml::Visibility::Visible : xaml::Visibility::Collapsed;
        crossHOuter.Visibility(vis);
        crossVOuter.Visibility(vis);
        crossHInner.Visibility(vis);
        crossVInner.Visibility(vis);

        if (!show) {
            previewRingOuter.Visibility(xaml::Visibility::Collapsed);
            previewRingColor.Visibility(xaml::Visibility::Collapsed);
            previewRingInner.Visibility(xaml::Visibility::Collapsed);
            return;
        }

        double x = hoverX;
        double y = hoverY;
        constexpr double kArm = 9.0;

        crossHOuter.X1(x - kArm); crossHOuter.Y1(y); crossHOuter.X2(x + kArm); crossHOuter.Y2(y);
        crossVOuter.X1(x); crossVOuter.Y1(y - kArm); crossVOuter.X2(x); crossVOuter.Y2(y + kArm);
        crossHInner.X1(x - kArm); crossHInner.Y1(y); crossHInner.X2(x + kArm); crossHInner.Y2(y);
        crossVInner.X1(x); crossVInner.Y1(y - kArm); crossVInner.X2(x); crossVInner.Y2(y + kArm);

        double u = 0.0, v = 0.0;
        bool inside = LocalToUv(x, y, u, v, dragMode == DragMode::Eyedrop);
        if (inside) {
            uint32_t col = (dragMode == DragMode::Eyedrop && hasSampledColor)
                ? sampledArgb
                : SampleLocalArgb(u, v);
            if (col != 0) {
                uint8_t r = static_cast<uint8_t>((col >> 16) & 0xFF);
                uint8_t g = static_cast<uint8_t>((col >> 8) & 0xFF);
                uint8_t b = static_cast<uint8_t>(col & 0xFF);
                previewRingColor.Stroke(media::SolidColorBrush(winrt::Windows::UI::Color{255, r, g, b}));
                constexpr double kOuter = 38.0;
                constexpr double kMid = 34.0;
                constexpr double kInner = 26.0;
                controls::Canvas::SetLeft(previewRingOuter, x - kOuter * 0.5);
                controls::Canvas::SetTop(previewRingOuter, y - kOuter * 0.5);
                controls::Canvas::SetLeft(previewRingColor, x - kMid * 0.5);
                controls::Canvas::SetTop(previewRingColor, y - kMid * 0.5);
                controls::Canvas::SetLeft(previewRingInner, x - kInner * 0.5);
                controls::Canvas::SetTop(previewRingInner, y - kInner * 0.5);
                previewRingOuter.Visibility(xaml::Visibility::Visible);
                previewRingColor.Visibility(xaml::Visibility::Visible);
                previewRingInner.Visibility(xaml::Visibility::Visible);
                return;
            }
        }
        previewRingOuter.Visibility(xaml::Visibility::Collapsed);
        previewRingColor.Visibility(xaml::Visibility::Collapsed);
        previewRingInner.Visibility(xaml::Visibility::Collapsed);
    }

    void SyncViewToBridge() {
        uint8_t const* idPtr = cardId.empty() ? nullptr : reinterpret_cast<uint8_t const*>(cardId.data());
        misarin_bridge_ref_view_update(idPtr, cardId.size(), zoom, panX, panY);
    }

    void PerformEyedrop(double px, double py, bool commit, bool clampToImage) {
        double u = 0.0, v = 0.0;
        if (!LocalToUv(px, py, u, v, clampToImage)) {
            return;
        }
        uint8_t const* idPtr = cardId.empty() ? nullptr : reinterpret_cast<uint8_t const*>(cardId.data());
        uint32_t argb = misarin_bridge_ref_eyedrop(idPtr, cardId.size(), u, v, commit ? 1 : 0);
        if (argb != 0) {
            sampledArgb = argb;
            hasSampledColor = true;
        }
    }
};

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const& theme) {
    (void)actions;
    auto state = std::make_shared<ReferenceViewerState>();

    state->root.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->root.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->root.UseLayoutRounding(true);
    // Transparent brush ensures hit-testing works in both WinUI 3 and XAML Islands.
    state->root.Background(media::SolidColorBrush(winrt::Windows::UI::Color{255, 0x28, 0x28, 0x28}));
    state->root.Clip(state->rootClip);

    state->viewImage.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->viewImage.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->viewImage.UseLayoutRounding(true);
    state->viewImage.Stretch(media::Stretch::Fill);
    state->viewImage.IsHitTestVisible(false);

    auto darkStroke = media::SolidColorBrush(winrt::Windows::UI::Color{224, 10, 10, 14});
    auto whiteStroke = media::SolidColorBrush(winrt::Windows::UI::Color{245, 255, 255, 255});

    state->crossHOuter.Stroke(darkStroke);
    state->crossHOuter.StrokeThickness(3.0);
    state->crossHOuter.Visibility(xaml::Visibility::Collapsed);

    state->crossVOuter.Stroke(darkStroke);
    state->crossVOuter.StrokeThickness(3.0);
    state->crossVOuter.Visibility(xaml::Visibility::Collapsed);

    state->crossHInner.Stroke(whiteStroke);
    state->crossHInner.StrokeThickness(1.2);
    state->crossHInner.Visibility(xaml::Visibility::Collapsed);

    state->crossVInner.Stroke(whiteStroke);
    state->crossVInner.StrokeThickness(1.2);
    state->crossVInner.Visibility(xaml::Visibility::Collapsed);

    state->previewRingOuter.Width(38.0);
    state->previewRingOuter.Height(38.0);
    state->previewRingOuter.Stroke(darkStroke);
    state->previewRingOuter.StrokeThickness(2.0);
    state->previewRingOuter.Visibility(xaml::Visibility::Collapsed);

    state->previewRingColor.Width(34.0);
    state->previewRingColor.Height(34.0);
    state->previewRingColor.StrokeThickness(5.0);
    state->previewRingColor.Visibility(xaml::Visibility::Collapsed);

    state->previewRingInner.Width(26.0);
    state->previewRingInner.Height(26.0);
    state->previewRingInner.Stroke(whiteStroke);
    state->previewRingInner.StrokeThickness(1.2);
    state->previewRingInner.Visibility(xaml::Visibility::Collapsed);

    state->overlayCanvas.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->overlayCanvas.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->overlayCanvas.IsHitTestVisible(false);
    state->overlayCanvas.Clip(state->overlayClip);
    state->overlayCanvas.Children().Append(state->previewRingOuter);
    state->overlayCanvas.Children().Append(state->previewRingColor);
    state->overlayCanvas.Children().Append(state->previewRingInner);
    state->overlayCanvas.Children().Append(state->crossHOuter);
    state->overlayCanvas.Children().Append(state->crossVOuter);
    state->overlayCanvas.Children().Append(state->crossHInner);
    state->overlayCanvas.Children().Append(state->crossVInner);

    state->root.Children().Append(state->viewImage);
    state->root.Children().Append(state->overlayCanvas);

    state->root.SizeChanged([state](auto const&, xaml::SizeChangedEventArgs const& e) {
        auto sz = e.NewSize();
        if (sz.Width > 1.0 && sz.Height > 1.0) {
            state->viewW = sz.Width;
            state->viewH = sz.Height;
            winrt::Windows::Foundation::Rect clipRect{
                0.0f,
                0.0f,
                static_cast<float>(sz.Width),
                static_cast<float>(sz.Height)
            };
            state->rootClip.Rect(clipRect);
            state->overlayClip.Rect(clipRect);
            state->RenderViewportBitmap();
            state->UpdateOverlay();
        }
    });

    // Lightweight 30Hz revision poller for live canvas-linked reference cards (atomic read only when idle).
    state->liveTimer = xaml::DispatcherTimer();
    state->liveTimer.Interval(std::chrono::milliseconds(33));
    std::weak_ptr<ReferenceViewerState> weakState = state;
    state->liveTimer.Tick([weakState](auto const&, auto const&) {
        auto st = weakState.lock();
        if (!st || st->cardId.empty()) {
            return;
        }
        uint64_t curRev = misarin_bridge_ref_revision();
        if (curRev != st->fetchedBridgeRev && st->RefreshSourcePixelsIfNeeded(false)) {
            st->RenderViewportBitmap();
            st->UpdateOverlay();
        }
    });
    state->root.Loaded([weakState](auto const&, auto const&) {
        if (auto st = weakState.lock()) {
            st->AttachXamlRootHook();
            st->RenderViewportBitmap();
            st->UpdateOverlay();
            if (st->liveTimer) {
                st->liveTimer.Start();
            }
        }
    });
    state->root.Unloaded([weakState](auto const&, auto const&) {
        if (auto st = weakState.lock()) {
            st->DetachXamlRootHook();
            if (st->liveTimer) {
                st->liveTimer.Stop();
            }
        }
    });

    state->root.PointerWheelChanged([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->IsEyedropperActive() || state->dragMode == ReferenceViewerState::DragMode::Eyedrop) {
            e.Handled(true);
            return;
        }
        auto pt = e.GetCurrentPoint(state->root);
        int32_t delta = pt.Properties().MouseWheelDelta();
        if (delta == 0) return;
        double steps = (std::clamp)(static_cast<double>(delta) / 120.0, -6.0, 6.0);
        double factor = std::pow(1.12, steps);
        double oldZoom = state->zoom;
        double newZoom = (std::clamp)(oldZoom * factor, ReferenceViewerState::kMinZoom, ReferenceViewerState::kMaxZoom);
        if (std::fabs(newZoom - oldZoom) > 1e-6) {
            double ratio = newZoom / oldZoom;
            double cx = state->viewW * 0.5;
            double cy = state->viewH * 0.5;
            auto pos = pt.Position();
            state->panX = (pos.X - cx) - ((pos.X - cx) - state->panX) * ratio;
            state->panY = (pos.Y - cy) - ((pos.Y - cy) - state->panY) * ratio;
            state->zoom = newZoom;
            state->RenderViewportBitmap();
            state->SyncViewToBridge();
        }
        e.Handled(true);
    });

    state->root.PointerPressed([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        auto pt = e.GetCurrentPoint(state->root);
        if (!pt.Properties().IsLeftButtonPressed()) {
            return;
        }
        auto pos = pt.Position();
        state->activePointerId = e.Pointer().PointerId();
        state->root.CapturePointer(e.Pointer());
        state->hoverActive = true;
        state->hoverX = pos.X;
        state->hoverY = pos.Y;
        state->lastPtrX = pos.X;
        state->lastPtrY = pos.Y;

        if (state->IsEyedropperActive()) {
            double u = 0.0, v = 0.0;
            if (state->LocalToUv(pos.X, pos.Y, u, v, false)) {
                state->dragMode = ReferenceViewerState::DragMode::Eyedrop;
                state->PerformEyedrop(pos.X, pos.Y, false, false);
            } else {
                state->dragMode = ReferenceViewerState::DragMode::None;
            }
            state->UpdateOverlay();
        } else {
            state->dragMode = ReferenceViewerState::DragMode::Pan;
        }
        e.Handled(true);
    });

    state->root.PointerMoved([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        auto pos = e.GetCurrentPoint(state->root).Position();
        state->hoverActive = true;
        state->hoverX = pos.X;
        state->hoverY = pos.Y;

        if (state->dragMode == ReferenceViewerState::DragMode::Eyedrop &&
            e.Pointer().PointerId() == state->activePointerId) {
            state->PerformEyedrop(pos.X, pos.Y, false, true);
            state->UpdateOverlay();
            e.Handled(true);
            return;
        }
        if (state->dragMode == ReferenceViewerState::DragMode::Pan &&
            e.Pointer().PointerId() == state->activePointerId) {
            if (state->IsEyedropperActive()) {
                state->UpdateOverlay();
                e.Handled(true);
                return;
            }
            double dx = pos.X - state->lastPtrX;
            double dy = pos.Y - state->lastPtrY;
            state->lastPtrX = pos.X;
            state->lastPtrY = pos.Y;
            state->panX += dx;
            state->panY += dy;
            state->RenderViewportBitmap();
            state->SyncViewToBridge();
            e.Handled(true);
            return;
        }
        state->UpdateOverlay();
    });

    state->root.PointerReleased([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (e.Pointer().PointerId() != state->activePointerId) {
            return;
        }
        auto pos = e.GetCurrentPoint(state->root).Position();
        state->hoverX = pos.X;
        state->hoverY = pos.Y;
        if (state->dragMode == ReferenceViewerState::DragMode::Eyedrop) {
            state->PerformEyedrop(pos.X, pos.Y, true, true);
        } else if (state->dragMode == ReferenceViewerState::DragMode::Pan) {
            state->SyncViewToBridge();
        }
        state->dragMode = ReferenceViewerState::DragMode::None;
        state->root.ReleasePointerCapture(e.Pointer());
        state->UpdateOverlay();
        e.Handled(true);
    });

    state->root.PointerExited([state](auto const&, xaml::Input::PointerRoutedEventArgs const&) {
        if (state->dragMode == ReferenceViewerState::DragMode::None) {
            state->hoverActive = false;
            state->UpdateOverlay();
        }
    });

    state->root.PointerCanceled([state](auto const&, xaml::Input::PointerRoutedEventArgs const&) {
        state->dragMode = ReferenceViewerState::DragMode::None;
        state->UpdateOverlay();
    });

    state->root.PointerCaptureLost([state](auto const&, xaml::Input::PointerRoutedEventArgs const&) {
        state->dragMode = ReferenceViewerState::DragMode::None;
        state->UpdateOverlay();
    });

    Reactive::Run([state, props, theme]() mutable {
        bool dark = theme.is_dark();
        bool darkChanged = (dark != state->isDark);
        state->isDark = dark;

        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        std::string nextCardId = winrt::to_string(props.card_id());
        double nextZoom = (std::clamp)(props.zoom(), ReferenceViewerState::kMinZoom, ReferenceViewerState::kMaxZoom);
        double nextPanX = props.pan_x();
        double nextPanY = props.pan_y();
        int64_t nextPropRev = props.revision();
        (void)props.img_width();
        (void)props.img_height();
        bool nextEye = props.eyedropper_active();
        double rawDb = props.dark_brightness();
        double nextDb = (std::clamp)(std::isfinite(rawDb) ? rawDb : 0.50, 0.0, 1.0);
        bool brightnessChanged = std::fabs(nextDb - state->darkBrightness) > 1e-4;
        state->darkBrightness = nextDb;

        bool cardChanged = (nextCardId != state->cardId);
        bool propRevChanged = (nextPropRev != state->lastPropRev);
        state->cardId = std::move(nextCardId);
        state->eyedropperProp = nextEye;

        bool needRedraw = darkChanged || brightnessChanged || cardChanged;
        if (state->RefreshSourcePixelsIfNeeded(cardChanged)) {
            needRedraw = true;
        }

        if (state->dragMode == ReferenceViewerState::DragMode::None && (cardChanged || propRevChanged)) {
            state->zoom = nextZoom;
            state->panX = nextPanX;
            state->panY = nextPanY;
            state->lastPropRev = nextPropRev;
            needRedraw = true;
        } else if (propRevChanged) {
            state->lastPropRev = nextPropRev;
        }

        uint8_t darkBgC = static_cast<uint8_t>(std::lround(20.0 + nextDb * 40.0));
        uint8_t bgC = dark ? darkBgC : 0xEA;
        state->root.Background(media::SolidColorBrush(winrt::Windows::UI::Color{255, bgC, bgC, bgC}));

        if (needRedraw) {
            state->RenderViewportBitmap();
        }
        state->UpdateOverlay();
    });

    return state->root;
}
