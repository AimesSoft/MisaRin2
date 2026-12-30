// Co-located WinUI 3 (`BERN_WINUI == 1`) / XAML Islands (`BERN_WINUI == 0`) native
// Interactive 3D Viewport (`id: viewport_3d`).
//
// Features:
// - Uses `Image` + `WriteableBitmap` (native Premultiplied BGRA8) wrapped in a `Grid`
//   instead of `SwapChainPanel`, avoiding airspace/Z-order bleed over floating cards and
//   dialogs while keeping 320x320 pixel blits under 0.1ms and remaining fully compatible
//   with `PrintWindow` / window screenshots.
// - Lightweight 60Hz `DispatcherTimer` polls `misarin_bridge_viewport3d_revision` and only
//   copies pixels + calls `Invalidate()` when the published revision actually advances.
// - Native left-drag orbit (`0.45 deg/dip`), mouse wheel zoom, double-tap camera reset,
//   and DPI-aware `SizeChanged` resize notifications.
// - Optional 2x3 six-view translucent corner badges aligned to the fitted viewport rect
//   in exact `bedrock_renderer.rs` order: 正 / 底 / 背 / 左 / 顶 / 右.
//
// Compiled inside `namespace bern::winui::native_viewport_3d` (and `bern::islands::native_viewport_3d`);
// do NOT add `#include <...>` directives here.

extern "C" {
uint64_t misarin_bridge_viewport3d_revision(
    uint8_t const* id_ptr,
    size_t id_len
);
int32_t misarin_bridge_viewport3d_copy_bgra_premul(
    uint8_t const* id_ptr,
    size_t id_len,
    uint8_t* out_ptr,
    size_t out_cap,
    uint32_t* out_w,
    uint32_t* out_h
);
int32_t misarin_bridge_viewport3d_orbit(
    uint8_t const* id_ptr,
    size_t id_len,
    double dyaw_deg,
    double dpitch_deg
);
int32_t misarin_bridge_viewport3d_pan(
    uint8_t const* id_ptr,
    size_t id_len,
    double dx_norm,
    double dy_norm
);
int32_t misarin_bridge_viewport3d_roll(
    uint8_t const* id_ptr,
    size_t id_len,
    double droll_deg
);
int32_t misarin_bridge_viewport3d_zoom(
    uint8_t const* id_ptr,
    size_t id_len,
    double factor
);
int32_t misarin_bridge_viewport3d_reset(
    uint8_t const* id_ptr,
    size_t id_len
);
int32_t misarin_bridge_viewport3d_resize(
    uint8_t const* id_ptr,
    size_t id_len,
    uint32_t width,
    uint32_t height
);
int32_t misarin_bridge_viewport3d_pointer(
    uint8_t const* id_ptr,
    size_t id_len,
    uint32_t phase,
    double u,
    double v,
    uint32_t button,
    uint32_t modifiers
);
}

struct Viewport3dState : std::enable_shared_from_this<Viewport3dState> {
    static constexpr double kOrbitDegPerDip = 0.45;

    controls::Grid root;
    controls::Image viewImage;
    controls::Grid sixViewGrid;
    media::RectangleGeometry rootClip;
    xaml::DispatcherTimer liveTimer{nullptr};
    winrt::weak_ref<xaml::XamlRoot> xamlRootWeak{nullptr};
    winrt::event_token xamlRootChangedToken{};
    double lastRasterScale = 0.0;

    media::Imaging::WriteableBitmap bitmap{nullptr};
    int32_t bmpW = 0;
    int32_t bmpH = 0;
    uint32_t srcW = 0;
    uint32_t srcH = 0;
    std::vector<uint8_t> bgraScratch;

    std::string viewportId;
    uint64_t fetchedBridgeRev = 0;
    int64_t lastPropRev = -1;
    bool sixView = false;
    bool isDark = true;

    double viewW = 0.0;
    double viewH = 0.0;
    uint32_t lastNotifiedW = 0;
    uint32_t lastNotifiedH = 0;

    struct TouchPoint {
        uint32_t id = 0;
        double x = 0.0;
        double y = 0.0;
    };

    bool isDragging = false;
    bool isPanning = false;
    bool isRolling = false;
    bool pointerCaptured = false;
    uint32_t activePointerId = 0;
    double lastPtrX = 0.0;
    double lastPtrY = 0.0;
    double lastPtrU = 0.5;
    double lastPtrV = 0.5;
    double lastRollAngleRad = 0.0;

    std::vector<TouchPoint> activeTouches;
    bool multiTouchActive = false;
    double prevTouchCx = 0.0;
    double prevTouchCy = 0.0;
    double prevTouchDist = 0.0;
    double prevTouchAngle = 0.0;

    static double WrapAngleRad(double delta) {
        constexpr double kPi = 3.14159265358979323846;
        while (delta > kPi) delta -= 2.0 * kPi;
        while (delta < -kPi) delta += 2.0 * kPi;
        return delta;
    }

    void UpsertTouch(uint32_t id, double x, double y) {
        for (auto& tp : activeTouches) {
            if (tp.id == id) {
                tp.x = x;
                tp.y = y;
                return;
            }
        }
        activeTouches.push_back(TouchPoint{id, x, y});
    }

    void RemoveTouch(uint32_t id) {
        for (auto it = activeTouches.begin(); it != activeTouches.end(); ++it) {
            if (it->id == id) {
                activeTouches.erase(it);
                return;
            }
        }
    }

    void SeedMultiTouchState() {
        if (activeTouches.size() < 2) {
            multiTouchActive = false;
            return;
        }
        auto const& a = activeTouches[0];
        auto const& b = activeTouches[1];
        prevTouchCx = (a.x + b.x) * 0.5;
        prevTouchCy = (a.y + b.y) * 0.5;
        prevTouchDist = std::hypot(b.x - a.x, b.y - a.y);
        prevTouchAngle = std::atan2(b.y - a.y, b.x - a.x);
        multiTouchActive = true;
    }

    static uint32_t CurrentModifiers() {
        uint32_t mask = 0u;
        if ((GetKeyState(VK_SHIFT) & 0x8000) != 0) mask |= 1u;
        if ((GetKeyState(VK_CONTROL) & 0x8000) != 0) mask |= 2u;
        if ((GetKeyState(VK_MENU) & 0x8000) != 0) mask |= 4u;
        if ((GetKeyState(VK_LWIN) & 0x8000) != 0 || (GetKeyState(VK_RWIN) & 0x8000) != 0) mask |= 8u;
        return mask;
    }

    void ComputeDrawSize(double& outW, double& outH) const {
        double vw = viewW > 1.0 ? viewW : (std::max)(1.0, root.ActualWidth());
        double vh = viewH > 1.0 ? viewH : (std::max)(1.0, root.ActualHeight());
        if (srcW > 0 && srcH > 0) {
            double fw = static_cast<double>(srcW);
            double fh = static_cast<double>(srcH);
            double scale = (std::min)(vw / fw, vh / fh);
            outW = (std::max)(1.0, fw * scale);
            outH = (std::max)(1.0, fh * scale);
        } else {
            outW = vw;
            outH = vh;
        }
    }

    void ComputeNormalizedUV(double x, double y, double& outU, double& outV) const {
        double vw = viewW > 1.0 ? viewW : (std::max)(1.0, root.ActualWidth());
        double vh = viewH > 1.0 ? viewH : (std::max)(1.0, root.ActualHeight());
        double dx = 0.0;
        double dy = 0.0;
        double dw = vw;
        double dh = vh;
        if (srcW > 0 && srcH > 0) {
            double fw = static_cast<double>(srcW);
            double fh = static_cast<double>(srcH);
            double scale = (std::min)(vw / fw, vh / fh);
            dw = (std::max)(1.0, fw * scale);
            dh = (std::max)(1.0, fh * scale);
            dx = (vw - dw) * 0.5;
            dy = (vh - dh) * 0.5;
        }
        outU = (std::clamp)((x - dx) / dw, 0.0, 1.0);
        outV = (std::clamp)((y - dy) / dh, 0.0, 1.0);
    }

    uint8_t const* IdPtr() const {
        return viewportId.empty() ? nullptr : reinterpret_cast<uint8_t const*>(viewportId.data());
    }

    size_t IdLen() const {
        return viewportId.size();
    }

    uint64_t BridgeRevision() const {
        if (viewportId.empty()) return 0;
        return misarin_bridge_viewport3d_revision(IdPtr(), IdLen());
    }

    bool ComputePhysicalSize(int32_t& outW, int32_t& outH) const {
        auto xr = root.XamlRoot();
        if (!xr || viewW <= 1.0 || viewH <= 1.0) {
            return false;
        }
        double rawScale = xr.RasterizationScale();
        if (!std::isfinite(rawScale) || rawScale <= 0.0) {
            rawScale = 1.0;
        }
        outW = (std::clamp)(static_cast<int32_t>(std::lround(viewW * rawScale)), 64, 1600);
        outH = (std::clamp)(static_cast<int32_t>(std::lround(viewH * rawScale)), 64, 1600);
        return true;
    }

    void AttachXamlRootHook() {
        DetachXamlRootHook();
        auto xr = root.XamlRoot();
        if (!xr) return;
        xamlRootWeak = winrt::make_weak(xr);
        double s = xr.RasterizationScale();
        lastRasterScale = (std::isfinite(s) && s > 0.0) ? s : 1.0;
        std::weak_ptr<Viewport3dState> weak = shared_from_this();
        xamlRootChangedToken = xr.Changed([weak](auto const&, auto const&) {
            auto st = weak.lock();
            if (!st) return;
            auto curXr = st->root.XamlRoot();
            if (!curXr) return;
            double curScale = curXr.RasterizationScale();
            if (!std::isfinite(curScale) || curScale <= 0.0) {
                curScale = 1.0;
            }
            if (std::fabs(curScale - st->lastRasterScale) > 1e-4) {
                st->lastRasterScale = curScale;
                st->NotifyResize();
                st->BlitSourceToBitmap(false);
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

    void UpdateSixViewLayout() {
        sixViewGrid.Visibility(sixView ? xaml::Visibility::Visible : xaml::Visibility::Collapsed);
        if (!sixView) {
            return;
        }
        if (srcW > 0 && srcH > 0 && viewW > 1.0 && viewH > 1.0) {
            double iw = static_cast<double>(srcW);
            double ih = static_cast<double>(srcH);
            double scale = (std::min)(viewW / iw, viewH / ih);
            double fitW = (std::max)(1.0, iw * scale);
            double fitH = (std::max)(1.0, ih * scale);
            sixViewGrid.HorizontalAlignment(xaml::HorizontalAlignment::Center);
            sixViewGrid.VerticalAlignment(xaml::VerticalAlignment::Center);
            sixViewGrid.Width(fitW);
            sixViewGrid.Height(fitH);
        } else {
            sixViewGrid.Width(std::nan(""));
            sixViewGrid.Height(std::nan(""));
            sixViewGrid.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
            sixViewGrid.VerticalAlignment(xaml::VerticalAlignment::Stretch);
        }
    }

    bool BlitSourceToBitmap(bool forceRedraw) {
        if (srcW == 0 || srcH == 0) {
            return false;
        }
        size_t srcBytes = static_cast<size_t>(srcW) * static_cast<size_t>(srcH) * 4u;
        if (bgraScratch.size() < srcBytes) {
            return false;
        }

        int32_t physW = 0;
        int32_t physH = 0;
        if (!ComputePhysicalSize(physW, physH)) {
            return false;
        }

        bool sizeChanged = (!bitmap || bmpW != physW || bmpH != physH);
        if (!forceRedraw && !sizeChanged) {
            return false;
        }
        if (sizeChanged) {
            bitmap = media::Imaging::WriteableBitmap(physW, physH);
            bmpW = physW;
            bmpH = physH;
            viewImage.Source(bitmap);
        }

        auto pixelBuf = bitmap.PixelBuffer();
        uint8_t* dst = pixelBuf.data();
        size_t dstBytes = static_cast<size_t>(physW) * static_cast<size_t>(physH) * 4u;
        if (!dst || pixelBuf.Length() < dstBytes) {
            return false;
        }

        if (static_cast<int32_t>(srcW) == physW && static_cast<int32_t>(srcH) == physH) {
            // 1:1 exact physical pixel match: zero-overhead direct copy.
            std::memcpy(dst, bgraScratch.data(), dstBytes);
        } else {
            // Non-1:1 source frame (e.g., 16:9 offline bake or transient resize frame):
            // CPU strict nearest-neighbor aspect-fit centered blit onto exact physical bitmap
            // so XAML Image never performs bilinear resampling.
            uint32_t const* srcPixels = reinterpret_cast<uint32_t const*>(bgraScratch.data());
            uint32_t* dstPixels = reinterpret_cast<uint32_t*>(dst);
            // #141418 in Premultiplied BGRA8 little-endian: [B=0x18, G=0x14, R=0x14, A=0xFF]
            constexpr uint32_t kBgBgra = 0xFF141418u;
            size_t totalPx = static_cast<size_t>(physW) * static_cast<size_t>(physH);
            for (size_t i = 0; i < totalPx; ++i) {
                dstPixels[i] = kBgBgra;
            }

            double scale = (std::min)(
                static_cast<double>(physW) / static_cast<double>(srcW),
                static_cast<double>(physH) / static_cast<double>(srcH)
            );
            int32_t dstW = (std::clamp)(static_cast<int32_t>(std::lround(static_cast<double>(srcW) * scale)), 1, physW);
            int32_t dstH = (std::clamp)(static_cast<int32_t>(std::lround(static_cast<double>(srcH) * scale)), 1, physH);
            int32_t offX = (physW - dstW) / 2;
            int32_t offY = (physH - dstH) / 2;

            uint64_t denomH = static_cast<uint64_t>(dstH) * 2u;
            uint64_t denomW = static_cast<uint64_t>(dstW) * 2u;
            for (int32_t dy = 0; dy < dstH; ++dy) {
                uint32_t sy = static_cast<uint32_t>(
                    ((static_cast<uint64_t>(dy) * 2u + 1u) * static_cast<uint64_t>(srcH)) / denomH
                );
                if (sy >= srcH) sy = srcH - 1u;
                uint32_t const* srcRow = srcPixels + static_cast<size_t>(sy) * static_cast<size_t>(srcW);
                uint32_t* dstRow = dstPixels
                    + static_cast<size_t>(offY + dy) * static_cast<size_t>(physW)
                    + static_cast<size_t>(offX);
                for (int32_t dx = 0; dx < dstW; ++dx) {
                    uint32_t sx = static_cast<uint32_t>(
                        ((static_cast<uint64_t>(dx) * 2u + 1u) * static_cast<uint64_t>(srcW)) / denomW
                    );
                    if (sx >= srcW) sx = srcW - 1u;
                    dstRow[dx] = srcRow[sx];
                }
            }
        }

        bitmap.Invalidate();
        return true;
    }

    bool PollAndBlit(bool force) {
        if (viewportId.empty()) {
            if (bitmap || srcW > 0 || srcH > 0) {
                bitmap = nullptr;
                bmpW = 0;
                bmpH = 0;
                srcW = 0;
                srcH = 0;
                viewImage.Source(nullptr);
                UpdateSixViewLayout();
            }
            fetchedBridgeRev = 0;
            return false;
        }

        uint64_t curRev = BridgeRevision();
        if (!force && curRev == fetchedBridgeRev) {
            if (curRev == 0) {
                return false;
            }
            if (srcW > 0 && srcH > 0) {
                return BlitSourceToBitmap(false);
            }
        }

        uint32_t w = 0;
        uint32_t h = 0;
        int32_t res = misarin_bridge_viewport3d_copy_bgra_premul(
            IdPtr(),
            IdLen(),
            bgraScratch.empty() ? nullptr : bgraScratch.data(),
            bgraScratch.size(),
            &w,
            &h
        );
        if (res < 0) {
            size_t required = static_cast<size_t>(-res);
            if (required > 0) {
                bgraScratch.resize(required);
                res = misarin_bridge_viewport3d_copy_bgra_premul(
                    IdPtr(),
                    IdLen(),
                    bgraScratch.data(),
                    bgraScratch.size(),
                    &w,
                    &h
                );
            }
        }

        if (res > 0 && w > 0 && h > 0) {
            size_t byteCount = static_cast<size_t>(w) * static_cast<size_t>(h) * 4u;
            if (bgraScratch.size() >= byteCount) {
                bool srcSizeChanged = (srcW != w || srcH != h);
                srcW = w;
                srcH = h;
                fetchedBridgeRev = curRev;
                if (srcSizeChanged) {
                    UpdateSixViewLayout();
                }
                BlitSourceToBitmap(true);
                return true;
            }
        }

        fetchedBridgeRev = curRev;
        return false;
    }

    void NotifyResize() {
        int32_t physW = 0;
        int32_t physH = 0;
        if (viewportId.empty() || !ComputePhysicalSize(physW, physH)) {
            return;
        }
        uint32_t pw = static_cast<uint32_t>(physW);
        uint32_t ph = static_cast<uint32_t>(physH);
        if (pw == lastNotifiedW && ph == lastNotifiedH) {
            return;
        }
        lastNotifiedW = pw;
        lastNotifiedH = ph;
        if (misarin_bridge_viewport3d_resize(IdPtr(), IdLen(), pw, ph) != 0) {
            PollAndBlit(false);
        }
    }
};

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const& theme) {
    auto state = std::make_shared<Viewport3dState>();

    state->root.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->root.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->root.UseLayoutRounding(true);
    // Opaque neutral surround also guarantees reliable pointer hit-testing across WinUI 3 & Islands.
    state->root.Background(media::SolidColorBrush(winrt::Windows::UI::Color{255, 0x1E, 0x1F, 0x23}));
    state->root.Clip(state->rootClip);

    state->viewImage.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->viewImage.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->viewImage.UseLayoutRounding(true);
    state->viewImage.Stretch(media::Stretch::Fill);
    state->viewImage.IsHitTestVisible(false);

    // 2x3 six-view overlay badges aligned to `bedrock_renderer.rs` row-major cell order:
    // row 0: [正, 底], row 1: [背, 左], row 2: [顶, 右]
    state->sixViewGrid.IsHitTestVisible(false);
    state->sixViewGrid.Visibility(xaml::Visibility::Collapsed);
    for (int c = 0; c < 2; ++c) {
        controls::ColumnDefinition colDef;
        colDef.Width(xaml::GridLength{1.0, xaml::GridUnitType::Star});
        state->sixViewGrid.ColumnDefinitions().Append(colDef);
    }
    for (int r = 0; r < 3; ++r) {
        controls::RowDefinition rowDef;
        rowDef.Height(xaml::GridLength{1.0, xaml::GridUnitType::Star});
        state->sixViewGrid.RowDefinitions().Append(rowDef);
    }

    static wchar_t const* const kSixViewLabels[6] = {
        L"\u6B63", // 正 (Front)
        L"\u5E95", // 底 (Bottom)
        L"\u80CC", // 背 (Back)
        L"\u5DE6", // 左 (Left)
        L"\u9876", // 顶 (Top)
        L"\u53F3", // 右 (Right)
    };
    auto badgeBg = media::SolidColorBrush(winrt::Windows::UI::Color{184, 18, 20, 26});
    auto badgeBorder = media::SolidColorBrush(winrt::Windows::UI::Color{44, 255, 255, 255});
    auto badgeFg = media::SolidColorBrush(winrt::Windows::UI::Color{242, 255, 255, 255});

    for (int idx = 0; idx < 6; ++idx) {
        controls::Border pill;
        pill.Background(badgeBg);
        pill.BorderBrush(badgeBorder);
        pill.BorderThickness(xaml::Thickness{1.0, 1.0, 1.0, 1.0});
        pill.CornerRadius(xaml::CornerRadius{4.0, 4.0, 4.0, 4.0});
        pill.Padding(xaml::Thickness{5.0, 1.0, 5.0, 1.0});
        pill.Margin(xaml::Thickness{5.0, 5.0, 0.0, 0.0});
        pill.HorizontalAlignment(xaml::HorizontalAlignment::Left);
        pill.VerticalAlignment(xaml::VerticalAlignment::Top);
        pill.IsHitTestVisible(false);

        controls::TextBlock txt;
        txt.Text(winrt::hstring(kSixViewLabels[idx]));
        txt.FontSize(10.5);
        txt.FontWeight(winrt::Windows::UI::Text::FontWeight{600});
        txt.Foreground(badgeFg);
        txt.IsHitTestVisible(false);
        pill.Child(txt);

        controls::Grid::SetColumn(pill, idx % 2);
        controls::Grid::SetRow(pill, idx / 2);
        state->sixViewGrid.Children().Append(pill);
    }

    state->root.Children().Append(state->viewImage);
    state->root.Children().Append(state->sixViewGrid);

    state->root.SizeChanged([state](auto const&, xaml::SizeChangedEventArgs const& e) {
        auto sz = e.NewSize();
        if (sz.Width > 1.0 && sz.Height > 1.0) {
            state->viewW = static_cast<double>(sz.Width);
            state->viewH = static_cast<double>(sz.Height);
            state->rootClip.Rect(winrt::Windows::Foundation::Rect{
                0.0f,
                0.0f,
                static_cast<float>(sz.Width),
                static_cast<float>(sz.Height)
            });
            state->UpdateSixViewLayout();
            state->NotifyResize();
            state->BlitSourceToBitmap(false);
        }
    });

    // 60Hz revision poller: single bridge lookup when idle, zero-cost when unchanged.
    state->liveTimer = xaml::DispatcherTimer();
    state->liveTimer.Interval(std::chrono::milliseconds(16));
    std::weak_ptr<Viewport3dState> weakState = state;
    state->liveTimer.Tick([weakState](auto const&, auto const&) {
        auto st = weakState.lock();
        if (!st || st->viewportId.empty()) {
            return;
        }
        st->PollAndBlit(false);
    });
    state->root.Loaded([weakState](auto const&, auto const&) {
        if (auto st = weakState.lock()) {
            if (st->viewW <= 1.0 || st->viewH <= 1.0) {
                double aw = st->root.ActualWidth();
                double ah = st->root.ActualHeight();
                if (aw > 1.0 && ah > 1.0) {
                    st->viewW = aw;
                    st->viewH = ah;
                    st->rootClip.Rect(winrt::Windows::Foundation::Rect{
                        0.0f,
                        0.0f,
                        static_cast<float>(aw),
                        static_cast<float>(ah)
                    });
                    st->UpdateSixViewLayout();
                }
            }
            st->AttachXamlRootHook();
            st->NotifyResize();
            st->PollAndBlit(false);
            st->BlitSourceToBitmap(false);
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

    state->root.PointerPressed([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        auto pt = e.GetCurrentPoint(state->root);
        auto pos = pt.Position();
        double x = static_cast<double>(pos.X);
        double y = static_cast<double>(pos.Y);
        uint32_t pid = e.Pointer().PointerId();

        auto const ptrDeviceType = e.Pointer().PointerDeviceType();
        if (ptrDeviceType == decltype(ptrDeviceType)::Touch) {
            state->UpsertTouch(pid, x, y);
            state->root.CapturePointer(e.Pointer());
            if (state->activeTouches.size() >= 2) {
                if (state->pointerCaptured && !state->viewportId.empty()) {
                    misarin_bridge_viewport3d_pointer(
                        state->IdPtr(), state->IdLen(), 3u, state->lastPtrU, state->lastPtrV, 0u, 0u
                    );
                }
                state->pointerCaptured = false;
                state->isDragging = false;
                state->isPanning = false;
                state->isRolling = false;
                state->SeedMultiTouchState();
                e.Handled(true);
                return;
            }
        }

        auto ptProps = pt.Properties();
        bool isLeft = ptProps.IsLeftButtonPressed();
        bool isRight = ptProps.IsRightButtonPressed();
        bool isMiddle = ptProps.IsMiddleButtonPressed();
        uint32_t mods = Viewport3dState::CurrentModifiers();
        bool isRollTrigger = !state->sixView && isLeft && (mods & 4u) != 0;
        bool isPanTrigger = !state->sixView && (isRight || isMiddle || (isLeft && (mods & 1u) != 0));
        if (!isRollTrigger && !isPanTrigger && !isLeft) {
            return;
        }
        if (isRollTrigger) {
            state->pointerCaptured = false;
            state->isDragging = false;
            state->isPanning = false;
            state->isRolling = true;
            state->activePointerId = pid;
            double cx = (state->viewW > 1.0 ? state->viewW : (std::max)(1.0, state->root.ActualWidth())) * 0.5;
            double cy = (state->viewH > 1.0 ? state->viewH : (std::max)(1.0, state->root.ActualHeight())) * 0.5;
            state->lastRollAngleRad = std::atan2(y - cy, x - cx);
            state->root.CapturePointer(e.Pointer());
            e.Handled(true);
            return;
        }
        if (isPanTrigger) {
            state->pointerCaptured = false;
            state->isDragging = false;
            state->isRolling = false;
            state->isPanning = true;
            state->activePointerId = pid;
            state->lastPtrX = x;
            state->lastPtrY = y;
            state->root.CapturePointer(e.Pointer());
            e.Handled(true);
            return;
        }
        double u = 0.5;
        double v = 0.5;
        state->ComputeNormalizedUV(x, y, u, v);

        if (!state->sixView && !state->viewportId.empty()) {
            if (misarin_bridge_viewport3d_pointer(
                    state->IdPtr(),
                    state->IdLen(),
                    0u,
                    u,
                    v,
                    0u,
                    mods
                ) != 0) {
                state->activePointerId = pid;
                state->pointerCaptured = true;
                state->isDragging = false;
                state->isPanning = false;
                state->isRolling = false;
                state->lastPtrX = x;
                state->lastPtrY = y;
                state->lastPtrU = u;
                state->lastPtrV = v;
                state->root.CapturePointer(e.Pointer());
                state->PollAndBlit(false);
                e.Handled(true);
                return;
            }
        }

        state->pointerCaptured = false;
        state->isPanning = false;
        state->isRolling = false;
        state->activePointerId = pid;
        state->isDragging = true;
        state->lastPtrX = x;
        state->lastPtrY = y;
        state->root.CapturePointer(e.Pointer());
        e.Handled(true);
    });

    state->root.PointerMoved([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        uint32_t pid = e.Pointer().PointerId();
        auto const ptrDeviceType = e.Pointer().PointerDeviceType();
        if (ptrDeviceType == decltype(ptrDeviceType)::Touch
            && state->multiTouchActive) {
            auto pos = e.GetCurrentPoint(state->root).Position();
            state->UpsertTouch(pid, static_cast<double>(pos.X), static_cast<double>(pos.Y));
            if (state->activeTouches.size() >= 2 && !state->viewportId.empty()) {
                auto const& a = state->activeTouches[0];
                auto const& b = state->activeTouches[1];
                double cx = (a.x + b.x) * 0.5;
                double cy = (a.y + b.y) * 0.5;
                double dist = std::hypot(b.x - a.x, b.y - a.y);
                double angle = std::atan2(b.y - a.y, b.x - a.x);
                double dx = cx - state->prevTouchCx;
                double dy = cy - state->prevTouchCy;
                double dAngleRad = Viewport3dState::WrapAngleRad(angle - state->prevTouchAngle);
                double factor = (state->prevTouchDist > 4.0 && dist > 4.0) ? (dist / state->prevTouchDist) : 1.0;
                state->prevTouchCx = cx;
                state->prevTouchCy = cy;
                state->prevTouchDist = dist;
                state->prevTouchAngle = angle;

                bool changed = false;
                if (std::fabs(factor - 1.0) > 1e-4) {
                    changed |= (misarin_bridge_viewport3d_zoom(state->IdPtr(), state->IdLen(), factor) != 0);
                }
                if (!state->sixView && (std::fabs(dx) > 1e-4 || std::fabs(dy) > 1e-4)) {
                    double dw = 1.0;
                    double dh = 1.0;
                    state->ComputeDrawSize(dw, dh);
                    changed |= (misarin_bridge_viewport3d_pan(state->IdPtr(), state->IdLen(), dx / dw, dy / dh) != 0);
                }
                if (!state->sixView && std::fabs(dAngleRad) > 1e-4) {
                    constexpr double kRadToDeg = 57.29577951308232;
                    changed |= (misarin_bridge_viewport3d_roll(state->IdPtr(), state->IdLen(), dAngleRad * kRadToDeg) != 0);
                }
                if (changed) {
                    state->PollAndBlit(false);
                }
            }
            e.Handled(true);
            return;
        }
        if (state->isRolling && pid == state->activePointerId) {
            auto pos = e.GetCurrentPoint(state->root).Position();
            double cx = (state->viewW > 1.0 ? state->viewW : (std::max)(1.0, state->root.ActualWidth())) * 0.5;
            double cy = (state->viewH > 1.0 ? state->viewH : (std::max)(1.0, state->root.ActualHeight())) * 0.5;
            double angle = std::atan2(static_cast<double>(pos.Y) - cy, static_cast<double>(pos.X) - cx);
            double dAngleRad = Viewport3dState::WrapAngleRad(angle - state->lastRollAngleRad);
            state->lastRollAngleRad = angle;
            if (!state->sixView && !state->viewportId.empty() && std::fabs(dAngleRad) > 1e-5) {
                constexpr double kRadToDeg = 57.29577951308232;
                if (misarin_bridge_viewport3d_roll(state->IdPtr(), state->IdLen(), dAngleRad * kRadToDeg) != 0) {
                    state->PollAndBlit(false);
                }
            }
            e.Handled(true);
            return;
        }
        if (state->isPanning && pid == state->activePointerId) {
            auto pos = e.GetCurrentPoint(state->root).Position();
            double dx = static_cast<double>(pos.X) - state->lastPtrX;
            double dy = static_cast<double>(pos.Y) - state->lastPtrY;
            state->lastPtrX = static_cast<double>(pos.X);
            state->lastPtrY = static_cast<double>(pos.Y);
            if (!state->sixView && !state->viewportId.empty() && (std::fabs(dx) > 1e-6 || std::fabs(dy) > 1e-6)) {
                double dw = 1.0;
                double dh = 1.0;
                state->ComputeDrawSize(dw, dh);
                if (misarin_bridge_viewport3d_pan(
                        state->IdPtr(),
                        state->IdLen(),
                        dx / dw,
                        dy / dh
                    ) != 0) {
                    state->PollAndBlit(false);
                }
            }
            e.Handled(true);
            return;
        }
        if (state->pointerCaptured && e.Pointer().PointerId() == state->activePointerId) {
            auto pos = e.GetCurrentPoint(state->root).Position();
            double x = static_cast<double>(pos.X);
            double y = static_cast<double>(pos.Y);
            double u = 0.5;
            double v = 0.5;
            state->ComputeNormalizedUV(x, y, u, v);
            state->lastPtrX = x;
            state->lastPtrY = y;
            state->lastPtrU = u;
            state->lastPtrV = v;
            uint32_t mods = Viewport3dState::CurrentModifiers();
            if (!state->viewportId.empty()) {
                if (misarin_bridge_viewport3d_pointer(
                        state->IdPtr(),
                        state->IdLen(),
                        1u,
                        u,
                        v,
                        0u,
                        mods
                    ) != 0) {
                    state->PollAndBlit(false);
                }
            }
            e.Handled(true);
            return;
        }
        if (!state->isDragging || e.Pointer().PointerId() != state->activePointerId) {
            return;
        }
        auto pos = e.GetCurrentPoint(state->root).Position();
        double dx = static_cast<double>(pos.X) - state->lastPtrX;
        double dy = static_cast<double>(pos.Y) - state->lastPtrY;
        state->lastPtrX = static_cast<double>(pos.X);
        state->lastPtrY = static_cast<double>(pos.Y);
        if (!state->viewportId.empty() && (std::fabs(dx) > 1e-6 || std::fabs(dy) > 1e-6)) {
            if (misarin_bridge_viewport3d_orbit(
                    state->IdPtr(),
                    state->IdLen(),
                    dx * Viewport3dState::kOrbitDegPerDip,
                    dy * Viewport3dState::kOrbitDegPerDip
                ) != 0) {
                state->PollAndBlit(false);
            }
        }
        e.Handled(true);
    });

    state->root.PointerReleased([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        uint32_t pid = e.Pointer().PointerId();
        auto const ptrDeviceType = e.Pointer().PointerDeviceType();
        if (ptrDeviceType == decltype(ptrDeviceType)::Touch) {
            state->RemoveTouch(pid);
            if (state->multiTouchActive) {
                if (state->activeTouches.size() < 2) {
                    state->multiTouchActive = false;
                } else {
                    state->SeedMultiTouchState();
                }
                state->root.ReleasePointerCapture(e.Pointer());
                e.Handled(true);
                return;
            }
        }
        if (state->isRolling && pid == state->activePointerId) {
            state->isRolling = false;
            state->root.ReleasePointerCapture(e.Pointer());
            e.Handled(true);
            return;
        }
        if (state->isPanning && pid == state->activePointerId) {
            state->isPanning = false;
            state->root.ReleasePointerCapture(e.Pointer());
            e.Handled(true);
            return;
        }
        if (state->pointerCaptured && e.Pointer().PointerId() == state->activePointerId) {
            auto pos = e.GetCurrentPoint(state->root).Position();
            double u = 0.5;
            double v = 0.5;
            state->ComputeNormalizedUV(static_cast<double>(pos.X), static_cast<double>(pos.Y), u, v);
            state->lastPtrU = u;
            state->lastPtrV = v;
            uint32_t mods = Viewport3dState::CurrentModifiers();
            state->pointerCaptured = false;
            if (!state->viewportId.empty()) {
                if (misarin_bridge_viewport3d_pointer(
                        state->IdPtr(),
                        state->IdLen(),
                        2u,
                        u,
                        v,
                        0u,
                        mods
                    ) != 0) {
                    state->PollAndBlit(false);
                }
            }
            state->root.ReleasePointerCapture(e.Pointer());
            e.Handled(true);
            return;
        }
        if (!state->isDragging || e.Pointer().PointerId() != state->activePointerId) {
            return;
        }
        state->isDragging = false;
        state->root.ReleasePointerCapture(e.Pointer());
        e.Handled(true);
    });

    state->root.PointerCanceled([state](auto const&, xaml::Input::PointerRoutedEventArgs const&) {
        if (state->pointerCaptured) {
            state->pointerCaptured = false;
            if (!state->viewportId.empty()) {
                if (misarin_bridge_viewport3d_pointer(
                        state->IdPtr(),
                        state->IdLen(),
                        3u,
                        state->lastPtrU,
                        state->lastPtrV,
                        0u,
                        0u
                    ) != 0) {
                    state->PollAndBlit(false);
                }
            }
        }
        state->isDragging = false;
        state->isPanning = false;
        state->isRolling = false;
        state->activeTouches.clear();
        state->multiTouchActive = false;
    });

    state->root.PointerCaptureLost([state](auto const&, xaml::Input::PointerRoutedEventArgs const&) {
        if (state->pointerCaptured) {
            state->pointerCaptured = false;
            if (!state->viewportId.empty()) {
                if (misarin_bridge_viewport3d_pointer(
                        state->IdPtr(),
                        state->IdLen(),
                        3u,
                        state->lastPtrU,
                        state->lastPtrV,
                        0u,
                        0u
                    ) != 0) {
                    state->PollAndBlit(false);
                }
            }
        }
        state->isDragging = false;
        state->isPanning = false;
        state->isRolling = false;
        state->activeTouches.clear();
        state->multiTouchActive = false;
    });

    state->root.PointerWheelChanged([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->viewportId.empty()) {
            return;
        }
        auto pt = e.GetCurrentPoint(state->root);
        int32_t delta = pt.Properties().MouseWheelDelta();
        if (delta == 0) {
            return;
        }
        double steps = (std::clamp)(static_cast<double>(delta) / 120.0, -6.0, 6.0);
        double factor = std::pow(1.12, steps);
        if (misarin_bridge_viewport3d_zoom(state->IdPtr(), state->IdLen(), factor) != 0) {
            state->PollAndBlit(false);
        }
        e.Handled(true);
    });

    state->root.DoubleTapped([state, actions](auto const&, xaml::Input::DoubleTappedRoutedEventArgs const& e) {
        if (state->pointerCaptured) {
            state->pointerCaptured = false;
            if (!state->viewportId.empty()) {
                if (misarin_bridge_viewport3d_pointer(
                        state->IdPtr(),
                        state->IdLen(),
                        3u,
                        state->lastPtrU,
                        state->lastPtrV,
                        0u,
                        0u
                    ) != 0) {
                    state->PollAndBlit(false);
                }
            }
            e.Handled(true);
            return;
        }
        state->isDragging = false;
        if (!state->viewportId.empty()) {
            if (misarin_bridge_viewport3d_reset(state->IdPtr(), state->IdLen()) != 0) {
                state->PollAndBlit(false);
            }
        }
        if (actions.reset_camera) {
            actions.reset_camera();
        }
        e.Handled(true);
    });

    Reactive::Run([state, props, theme]() mutable {
        bool dark = theme.is_dark();
        state->isDark = dark;

        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        std::string nextId = winrt::to_string(props.viewport_id());
        int64_t nextPropRev = props.revision();
        bool nextSixView = props.six_view();

        bool idChanged = (nextId != state->viewportId);
        bool propRevChanged = (nextPropRev != state->lastPropRev);
        bool sixChanged = (nextSixView != state->sixView);

        if (idChanged) {
            state->viewportId = std::move(nextId);
            state->fetchedBridgeRev = 0;
            state->srcW = 0;
            state->srcH = 0;
            state->lastNotifiedW = 0;
            state->lastNotifiedH = 0;
        }
        state->lastPropRev = nextPropRev;
        state->sixView = nextSixView;

        state->root.Background(media::SolidColorBrush(
            dark
                ? winrt::Windows::UI::Color{255, 0x1E, 0x1F, 0x23}
                : winrt::Windows::UI::Color{255, 0xE8, 0xEA, 0xEE}
        ));

        if (sixChanged || idChanged) {
            state->UpdateSixViewLayout();
        }
        if (idChanged) {
            state->NotifyResize();
        }
        state->PollAndBlit(idChanged || propRevChanged);
    });

    return state->root;
}
