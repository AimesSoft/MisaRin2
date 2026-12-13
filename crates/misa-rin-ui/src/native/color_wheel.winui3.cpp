// Co-located WinUI 3 (`BERN_WINUI == 1`) / XAML Islands (`BERN_WINUI == 0`) native
// professional HSV color wheel + inscribed SV square (`id: color_wheel`).
// Compiled inside `namespace native_color_wheel` (within `bern::winui` and `bern::islands`),
// so `xaml::*`, `controls::*`, `media::*`, `Reactive::Run`, `Props`, `Actions`, and `Theme` are in scope.

extern "C" {
int32_t misarin_bridge_set_hsv(double h, double s, double v);
}

struct ColorWheelState : std::enable_shared_from_this<ColorWheelState> {
    static constexpr double kViewHeight = 184.0;
    static constexpr int32_t kBitmapSize = 360; // 2x crisp oversampling for 180 DIP square

    enum class DragTarget { None, HueRing, SvSquare };

    controls::Grid root;
    controls::Grid wheelBox;
    controls::Image wheelImage;
    controls::Canvas cursorCanvas;
    xaml::Shapes::Ellipse hueCursorOuter;
    xaml::Shapes::Ellipse hueCursorInner;
    xaml::Shapes::Ellipse svCursorOuter;
    xaml::Shapes::Ellipse svCursorInner;
    media::Imaging::WriteableBitmap bitmap{nullptr};

    double hue = 346.0;
    double saturation = 0.67;
    double value = 0.91;
    bool isDark = true;
    double lastRenderedHue = -999.0;
    bool lastRenderedDark = true;
    bool ringRendered = false;
    double displaySide = 160.0;

    DragTarget dragTarget = DragTarget::None;
    uint32_t activePointerId = 0;

    static void HsvToRgb(double hDeg, double s, double v, double& rOut, double& gOut, double& bOut) {
        double h = std::fmod(hDeg, 360.0);
        if (h < 0.0) h += 360.0;
        double sc = (std::clamp)(s, 0.0, 1.0);
        double vc = (std::clamp)(v, 0.0, 1.0);
        double c = vc * sc;
        double x = c * (1.0 - std::fabs(std::fmod(h / 60.0, 2.0) - 1.0));
        double m = vc - c;
        double r1 = 0.0, g1 = 0.0, b1 = 0.0;
        if (h < 60.0) { r1 = c; g1 = x; }
        else if (h < 120.0) { r1 = x; g1 = c; }
        else if (h < 180.0) { g1 = c; b1 = x; }
        else if (h < 240.0) { g1 = x; b1 = c; }
        else if (h < 300.0) { r1 = x; b1 = c; }
        else { r1 = c; b1 = x; }
        rOut = r1 + m;
        gOut = g1 + m;
        bOut = b1 + m;
    }

    struct Geometry {
        double cx;
        double cy;
        double outerR;
        double innerR;
        double ringW;
        double svLeft;
        double svTop;
        double svSide;
    };

    static Geometry ComputeGeometry(double side) {
        double diam = (std::max)(84.0, (std::min)(168.0, side - 12.0));
        double outerR = diam * 0.5;
        double ringW = (std::max)(12.0, (std::min)(18.0, diam * (18.0 / 168.0)));
        double innerR = (std::max)(24.0, outerR - ringW);
        double halfSv = std::floor((std::max)(16.0, innerR - 5.0) * 0.70710678);
        double cx = side * 0.5;
        double cy = side * 0.5;
        return Geometry{cx, cy, outerR, innerR, ringW, cx - halfSv, cy - halfSv, halfSv * 2.0};
    }

    void RenderWheelBitmap(bool fullRedraw) {
        if (!bitmap) {
            bitmap = media::Imaging::WriteableBitmap(kBitmapSize, kBitmapSize);
            wheelImage.Source(bitmap);
            fullRedraw = true;
        }
        auto buf = bitmap.PixelBuffer();
        uint8_t* dst = buf.data();
        if (!dst || buf.Length() < static_cast<uint32_t>(kBitmapSize * kBitmapSize * 4)) return;

        constexpr double kLogical = 180.0;
        constexpr double kScale = static_cast<double>(kBitmapSize) / kLogical;
        auto g = ComputeGeometry(kLogical);
        double cxPx = g.cx * kScale;
        double cyPx = g.cy * kScale;
        double outerPx = g.outerR * kScale;
        double innerPx = g.innerR * kScale;
        double svL = g.svLeft * kScale;
        double svT = g.svTop * kScale;
        double svR = (g.svLeft + g.svSide) * kScale;
        double svB = (g.svTop + g.svSide) * kScale;
        double svSidePx = g.svSide * kScale;

        double hr = 1.0, hg = 0.0, hb = 0.0;
        HsvToRgb(hue, 1.0, 1.0, hr, hg, hb);

        if (fullRedraw || !ringRendered || lastRenderedDark != isDark) {
            for (int32_t y = 0; y < kBitmapSize; ++y) {
                double dy = (static_cast<double>(y) + 0.5) - cyPx;
                for (int32_t x = 0; x < kBitmapSize; ++x) {
                    double dx = (static_cast<double>(x) + 0.5) - cxPx;
                    double dist = std::hypot(dx, dy);
                    double pr = 0.0, pg = 0.0, pb = 0.0, pa = 0.0;

                    if (dist >= innerPx - 1.5 && dist <= outerPx + 1.5) {
                        double outerCov = (std::clamp)(outerPx + 0.5 - dist, 0.0, 1.0);
                        double innerCov = (std::clamp)(dist - (innerPx - 0.5), 0.0, 1.0);
                        double a = outerCov * innerCov;
                        if (a > 0.0) {
                            double deg = std::atan2(dy, dx) * 180.0 / 3.14159265358979323846;
                            if (deg < 0.0) deg += 360.0;
                            double rr = 0.0, gg = 0.0, bb = 0.0;
                            HsvToRgb(deg, 1.0, 1.0, rr, gg, bb);
                            pr = rr * 255.0 * a;
                            pg = gg * 255.0 * a;
                            pb = bb * 255.0 * a;
                            pa = 255.0 * a;
                        }
                    }

                    size_t off = (static_cast<size_t>(y) * kBitmapSize + static_cast<size_t>(x)) * 4;
                    dst[off + 0] = static_cast<uint8_t>((std::clamp)(pb, 0.0, 255.0));
                    dst[off + 1] = static_cast<uint8_t>((std::clamp)(pg, 0.0, 255.0));
                    dst[off + 2] = static_cast<uint8_t>((std::clamp)(pr, 0.0, 255.0));
                    dst[off + 3] = static_cast<uint8_t>((std::clamp)(pa, 0.0, 255.0));
                }
            }
            ringRendered = true;
            lastRenderedDark = isDark;
        }

        // Update inscribed SV square pixels for current Hue
        int32_t x0 = (std::max)(0, static_cast<int32_t>(std::floor(svL)));
        int32_t y0 = (std::max)(0, static_cast<int32_t>(std::floor(svT)));
        int32_t x1 = (std::min)(kBitmapSize - 1, static_cast<int32_t>(std::ceil(svR)));
        int32_t y1 = (std::min)(kBitmapSize - 1, static_cast<int32_t>(std::ceil(svB)));

        for (int32_t y = y0; y <= y1; ++y) {
            double vNorm = 1.0 - (std::clamp)((static_cast<double>(y) + 0.5 - svT) / svSidePx, 0.0, 1.0);
            for (int32_t x = x0; x <= x1; ++x) {
                bool onBorder = (x == x0 || x == x1 || y == y0 || y == y1);
                double pr = 0.0, pg = 0.0, pb = 0.0;
                if (onBorder) {
                    pr = 64.0;
                    pg = 64.0;
                    pb = 72.0;
                } else {
                    double sNorm = (std::clamp)((static_cast<double>(x) + 0.5 - svL) / svSidePx, 0.0, 1.0);
                    pr = ((1.0 - sNorm) + sNorm * hr) * vNorm * 255.0;
                    pg = ((1.0 - sNorm) + sNorm * hg) * vNorm * 255.0;
                    pb = ((1.0 - sNorm) + sNorm * hb) * vNorm * 255.0;
                }
                size_t off = (static_cast<size_t>(y) * kBitmapSize + static_cast<size_t>(x)) * 4;
                dst[off + 0] = static_cast<uint8_t>((std::clamp)(pb, 0.0, 255.0));
                dst[off + 1] = static_cast<uint8_t>((std::clamp)(pg, 0.0, 255.0));
                dst[off + 2] = static_cast<uint8_t>((std::clamp)(pr, 0.0, 255.0));
                dst[off + 3] = 255;
            }
        }
        lastRenderedHue = hue;
        bitmap.Invalidate();
    }

    void UpdateDisplaySize(double availableWidth) {
        if (!std::isfinite(availableWidth) || availableWidth <= 1.0) return;
        double next = (std::clamp)(availableWidth, 120.0, 180.0);
        if (std::fabs(next - displaySide) <= 0.5) return;
        displaySide = next;
        wheelBox.Width(displaySide);
        wheelBox.Height(displaySide);
        wheelImage.Width(displaySide);
        wheelImage.Height(displaySide);
        cursorCanvas.Width(displaySide);
        cursorCanvas.Height(displaySide);
        UpdateCursors();
    }

    void UpdateCursors() {
        constexpr double kLogical = 180.0;
        double scale = displaySide / kLogical;
        auto g = ComputeGeometry(kLogical);

        double hueRad = hue * 3.14159265358979323846 / 180.0;
        double rMid = (g.innerR + g.outerR) * 0.5;
        double hx = (g.cx + std::cos(hueRad) * rMid) * scale;
        double hy = (g.cy + std::sin(hueRad) * rMid) * scale;

        double hr = 1.0, hg = 0.0, hb = 0.0;
        HsvToRgb(hue, 1.0, 1.0, hr, hg, hb);
        hueCursorInner.Fill(media::SolidColorBrush(winrt::Windows::UI::Color{
            255,
            static_cast<uint8_t>(std::lround(hr * 255.0)),
            static_cast<uint8_t>(std::lround(hg * 255.0)),
            static_cast<uint8_t>(std::lround(hb * 255.0))
        }));
        controls::Canvas::SetLeft(hueCursorOuter, hx - 8.5);
        controls::Canvas::SetTop(hueCursorOuter, hy - 8.5);
        controls::Canvas::SetLeft(hueCursorInner, hx - 7.0);
        controls::Canvas::SetTop(hueCursorInner, hy - 7.0);

        double sx = (g.svLeft + saturation * g.svSide) * scale;
        double sy = (g.svTop + (1.0 - value) * g.svSide) * scale;
        double cr = 0.0, cg = 0.0, cb = 0.0;
        HsvToRgb(hue, saturation, value, cr, cg, cb);
        svCursorInner.Fill(media::SolidColorBrush(winrt::Windows::UI::Color{
            255,
            static_cast<uint8_t>(std::lround(cr * 255.0)),
            static_cast<uint8_t>(std::lround(cg * 255.0)),
            static_cast<uint8_t>(std::lround(cb * 255.0))
        }));
        controls::Canvas::SetLeft(svCursorOuter, sx - 7.0);
        controls::Canvas::SetTop(svCursorOuter, sy - 7.0);
        controls::Canvas::SetLeft(svCursorInner, sx - 5.5);
        controls::Canvas::SetTop(svCursorInner, sy - 5.5);
    }

    void ApplyPointer(double px, double py, bool isDown) {
        constexpr double kLogical = 180.0;
        double invScale = kLogical / (std::max)(1.0, displaySide);
        px *= invScale;
        py *= invScale;
        auto g = ComputeGeometry(kLogical);
        if (isDown) {
            if (px >= g.svLeft - 4.0 && px <= g.svLeft + g.svSide + 4.0 &&
                py >= g.svTop - 4.0 && py <= g.svTop + g.svSide + 4.0) {
                dragTarget = DragTarget::SvSquare;
            } else {
                double dist = std::hypot(px - g.cx, py - g.cy);
                if (dist >= g.innerR - 6.0 && dist <= g.outerR + 10.0) {
                    dragTarget = DragTarget::HueRing;
                } else {
                    dragTarget = DragTarget::None;
                    return;
                }
            }
        }
        if (dragTarget == DragTarget::HueRing) {
            double deg = std::atan2(py - g.cy, px - g.cx) * 180.0 / 3.14159265358979323846;
            if (deg < 0.0) deg += 360.0;
            hue = deg;
            RenderWheelBitmap(false);
            UpdateCursors();
            misarin_bridge_set_hsv(hue, saturation, value);
        } else if (dragTarget == DragTarget::SvSquare) {
            saturation = (std::clamp)((px - g.svLeft) / (std::max)(1.0, g.svSide), 0.0, 1.0);
            value = 1.0 - (std::clamp)((py - g.svTop) / (std::max)(1.0, g.svSide), 0.0, 1.0);
            UpdateCursors();
            misarin_bridge_set_hsv(hue, saturation, value);
        }
    }
};

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const& theme) {
    auto state = std::make_shared<ColorWheelState>();

    state->root.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->root.Height(ColorWheelState::kViewHeight);
    state->root.Background(media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));

    state->wheelBox.Width(state->displaySide);
    state->wheelBox.Height(state->displaySide);
    state->wheelBox.HorizontalAlignment(xaml::HorizontalAlignment::Center);
    state->wheelBox.VerticalAlignment(xaml::VerticalAlignment::Center);
    // Transparent brush is mandatory in WinUI 3 / XAML Islands so Grid receives hit-testing.
    state->wheelBox.Background(media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));

    state->wheelImage.Width(state->displaySide);
    state->wheelImage.Height(state->displaySide);
    state->wheelImage.Stretch(media::Stretch::Fill);
    state->wheelImage.IsHitTestVisible(false);

    auto darkHalo = media::SolidColorBrush(winrt::Windows::UI::Color{216, 12, 12, 16});
    auto whiteStroke = media::SolidColorBrush(winrt::Windows::UI::Color{250, 255, 255, 255});

    state->hueCursorOuter.Width(17.0);
    state->hueCursorOuter.Height(17.0);
    state->hueCursorOuter.Stroke(darkHalo);
    state->hueCursorOuter.StrokeThickness(1.8);

    state->hueCursorInner.Width(14.0);
    state->hueCursorInner.Height(14.0);
    state->hueCursorInner.Stroke(whiteStroke);
    state->hueCursorInner.StrokeThickness(1.6);

    state->svCursorOuter.Width(14.0);
    state->svCursorOuter.Height(14.0);
    state->svCursorOuter.Stroke(darkHalo);
    state->svCursorOuter.StrokeThickness(1.8);

    state->svCursorInner.Width(11.0);
    state->svCursorInner.Height(11.0);
    state->svCursorInner.Stroke(whiteStroke);
    state->svCursorInner.StrokeThickness(1.6);

    state->cursorCanvas.Width(state->displaySide);
    state->cursorCanvas.Height(state->displaySide);
    state->cursorCanvas.IsHitTestVisible(false);
    state->cursorCanvas.Children().Append(state->hueCursorOuter);
    state->cursorCanvas.Children().Append(state->hueCursorInner);
    state->cursorCanvas.Children().Append(state->svCursorOuter);
    state->cursorCanvas.Children().Append(state->svCursorInner);

    state->wheelBox.Children().Append(state->wheelImage);
    state->wheelBox.Children().Append(state->cursorCanvas);
    state->root.Children().Append(state->wheelBox);

    std::weak_ptr<ColorWheelState> weakState = state;
    state->root.SizeChanged([weakState](auto const& sender, auto const&) {
        if (auto s = weakState.lock()) {
            auto fe = sender.template as<xaml::FrameworkElement>();
            s->UpdateDisplaySize(fe.ActualWidth());
        }
    });

    state->wheelBox.PointerPressed([state, actions](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        auto pt = e.GetCurrentPoint(state->wheelBox);
        if (pt.Properties().IsRightButtonPressed()) {
            if (actions.swap_colors) actions.swap_colors();
            e.Handled(true);
            return;
        }
        state->activePointerId = e.Pointer().PointerId();
        state->wheelBox.CapturePointer(e.Pointer());
        auto pos = pt.Position();
        state->ApplyPointer(pos.X, pos.Y, true);
        e.Handled(true);
    });

    state->wheelBox.PointerMoved([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->dragTarget == ColorWheelState::DragTarget::None ||
            e.Pointer().PointerId() != state->activePointerId) {
            return;
        }
        auto pos = e.GetCurrentPoint(state->wheelBox).Position();
        state->ApplyPointer(pos.X, pos.Y, false);
        e.Handled(true);
    });

    state->wheelBox.PointerReleased([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (e.Pointer().PointerId() == state->activePointerId) {
            state->dragTarget = ColorWheelState::DragTarget::None;
            state->wheelBox.ReleasePointerCapture(e.Pointer());
            e.Handled(true);
        }
    });

    state->wheelBox.PointerCanceled([state](auto const&, xaml::Input::PointerRoutedEventArgs const&) {
        state->dragTarget = ColorWheelState::DragTarget::None;
        state->UpdateCursors();
    });

    state->wheelBox.PointerCaptureLost([state](auto const&, xaml::Input::PointerRoutedEventArgs const&) {
        state->dragTarget = ColorWheelState::DragTarget::None;
        state->UpdateCursors();
    });

    Reactive::Run([state, props, theme]() mutable {
        bool dark = theme.is_dark();
        bool darkChanged = (dark != state->isDark);
        state->isDark = dark;
        state->root.Background(media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));
        // Always read all reactive props unconditionally so Bern Effect never drops subscriptions
        // when triggered mid-drag by `misarin_bridge_set_hsv`.
        double h = props.hue();
        double s = (std::clamp)(props.saturation(), 0.0, 1.0);
        double v = (std::clamp)(props.value(), 0.0, 1.0);
        (void)props.primary_rgb();
        (void)props.secondary_rgb();
        (void)props.dark_brightness();
        if (state->dragTarget == ColorWheelState::DragTarget::None) {
            bool hueChanged = std::fabs(h - state->lastRenderedHue) > 0.05;
            state->hue = h;
            state->saturation = s;
            state->value = v;
            if (darkChanged || !state->ringRendered || hueChanged) {
                state->RenderWheelBitmap(darkChanged || !state->ringRendered);
            }
            state->UpdateCursors();
        } else if (darkChanged) {
            state->RenderWheelBitmap(true);
            state->UpdateCursors();
        }
    });

    return state->root;
}
