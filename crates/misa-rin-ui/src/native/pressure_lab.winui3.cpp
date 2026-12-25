// Co-located WinUI 3 (`BERN_WINUI == 1`) / XAML Islands (`BERN_WINUI == 0`) native
// 50/50 Dual Pressure Curve + Live Stylus Test Pad (`id: pressure_lab`).
// Compiled inside `namespace bern::winui::native_pressure_lab`
// (and `bern::islands::native_pressure_lab`); do NOT add `#include <...>` directives here.

struct PressureLabPalette {
    winrt::Windows::UI::Color surfaceCanvas{255, 40, 40, 40};
    winrt::Windows::UI::Color surfacePanel{255, 50, 50, 50};
    winrt::Windows::UI::Color surfaceRaised{255, 58, 58, 58};
    winrt::Windows::UI::Color selectionBg{255, 78, 78, 78};
    winrt::Windows::UI::Color controlBorder{255, 86, 86, 86};
    winrt::Windows::UI::Color divider{255, 66, 66, 66};
    winrt::Windows::UI::Color accent{255, 234, 234, 234};
    winrt::Windows::UI::Color onAccent{255, 30, 30, 30};
    winrt::Windows::UI::Color textPrimary{255, 236, 236, 236};
    winrt::Windows::UI::Color textSecondary{255, 188, 188, 188};
    winrt::Windows::UI::Color textMuted{255, 126, 126, 126};

    bool operator==(PressureLabPalette const& o) const {
        return surfaceCanvas == o.surfaceCanvas && surfacePanel == o.surfacePanel &&
            surfaceRaised == o.surfaceRaised && selectionBg == o.selectionBg &&
            controlBorder == o.controlBorder && divider == o.divider &&
            accent == o.accent && onAccent == o.onAccent &&
            textPrimary == o.textPrimary && textSecondary == o.textSecondary &&
            textMuted == o.textMuted;
    }

    bool operator!=(PressureLabPalette const& o) const {
        return !(*this == o);
    }

    static uint32_t PackRgb(winrt::Windows::UI::Color const& c) {
        return (static_cast<uint32_t>(c.R) << 16) |
            (static_cast<uint32_t>(c.G) << 8) |
            static_cast<uint32_t>(c.B);
    }

    static winrt::Windows::UI::Color UnpackRgb(uint32_t rgb) {
        return winrt::Windows::UI::Color{
            255,
            static_cast<uint8_t>((rgb >> 16) & 0xFFu),
            static_cast<uint8_t>((rgb >> 8) & 0xFFu),
            static_cast<uint8_t>(rgb & 0xFFu)};
    }

    static uint32_t MixRgb(uint32_t a, uint32_t b, double t) {
        t = (std::clamp)(t, 0.0, 1.0);
        auto channel = [t](uint32_t x, uint32_t y) {
            double v = static_cast<double>(x) + (static_cast<double>(y) - static_cast<double>(x)) * t;
            return static_cast<uint32_t>((std::clamp)(std::lround(v), 0L, 255L));
        };
        return (channel((a >> 16) & 0xFFu, (b >> 16) & 0xFFu) << 16) |
            (channel((a >> 8) & 0xFFu, (b >> 8) & 0xFFu) << 8) |
            channel(a & 0xFFu, b & 0xFFu);
    }

    static uint32_t OverRgb(winrt::Windows::UI::Color const& fg, uint32_t bg) {
        double alpha = static_cast<double>(fg.A) / 255.0;
        return MixRgb(bg, PackRgb(fg), alpha);
    }

    static double Luminance(uint32_t rgb) {
        auto linear = [](uint32_t v) {
            double x = static_cast<double>(v) / 255.0;
            return x <= 0.04045 ? x / 12.92 : std::pow((x + 0.055) / 1.055, 2.4);
        };
        return 0.2126 * linear((rgb >> 16) & 0xFFu) +
            0.7152 * linear((rgb >> 8) & 0xFFu) +
            0.0722 * linear(rgb & 0xFFu);
    }

    static double Contrast(uint32_t a, uint32_t b) {
        double x = Luminance(a);
        double y = Luminance(b);
        return ((std::max)(x, y) + 0.05) / ((std::min)(x, y) + 0.05);
    }

    static PressureLabPalette FromTheme(Theme const& theme, bool dark) {
        uint32_t baseBg = dark ? 0x1E1F25u : 0xF7F7FAu;
        uint32_t surface = OverRgb(theme.role("surface.canvas"), baseBg);
        uint32_t panel = OverRgb(theme.role("surface.panel"), surface);
        uint32_t accent = OverRgb(theme.role("accent"), panel);
        uint32_t border = OverRgb(theme.role("control.border"), panel);
        uint32_t textPrimary = OverRgb(theme.role("text.primary"), panel);
        uint32_t textSecondary = OverRgb(theme.role("text.secondary"), panel);

        uint32_t raised = dark
            ? MixRgb(panel, textPrimary, 0.05)
            : MixRgb(panel, 0xFFFFFFu, 0.55);
        uint32_t selection = MixRgb(panel, accent, dark ? 0.17 : 0.08);
        uint32_t divider = MixRgb(surface, border, 0.55);
        uint32_t muted = MixRgb(textSecondary, surface, 0.35);
        uint32_t onDark = 0x1C1C1Eu;
        uint32_t onLight = 0xF8F8FAu;
        uint32_t onAccent = Contrast(accent, onDark) >= Contrast(accent, onLight) ? onDark : onLight;

        PressureLabPalette p;
        p.surfaceCanvas = UnpackRgb(surface);
        p.surfacePanel = UnpackRgb(panel);
        p.surfaceRaised = UnpackRgb(raised);
        p.selectionBg = UnpackRgb(selection);
        p.controlBorder = UnpackRgb(border);
        p.divider = UnpackRgb(divider);
        p.accent = UnpackRgb(accent);
        p.onAccent = UnpackRgb(onAccent);
        p.textPrimary = UnpackRgb(textPrimary);
        p.textSecondary = UnpackRgb(textSecondary);
        p.textMuted = UnpackRgb(muted);
        return p;
    }
};

struct PressureLabState : std::enable_shared_from_this<PressureLabState> {
    static constexpr double kTotalHeight = 266.0;
    static constexpr double kHeaderHeight = 30.0;
    static constexpr double kFooterHeight = 34.0;
    static constexpr double kStageHeight = 200.0;
    static constexpr double kGammaMin = 0.25;
    static constexpr double kGammaMax = 3.20;
    static constexpr double kPadL = 26.0;
    static constexpr double kPadR = 14.0;
    static constexpr double kPadT = 14.0;
    static constexpr double kPadB = 22.0;
    static constexpr double kPresets[4] = {0.65, 1.00, 1.55, 2.20};

    enum class Nib : int { Pencil = 0, Cel = 1, Ink = 2 };

    struct StrokePoint {
        double nx = 0.0;
        double ny = 0.0;
        double raw = 0.5;
        double tiltDeg = 0.0;
    };

    struct Stroke {
        Nib nib = Nib::Cel;
        bool isDemo = false;
        std::vector<StrokePoint> points;
    };

    // State
    bool pressureEnabled = true;
    bool simulatePressure = false;
    bool chromeInitialized = false;
    double gamma = 1.00;
    Nib selectedNib = Nib::Cel;
    PressureLabPalette pal;

    bool draggingCurve = false;
    bool hoveringCurve = false;
    uint32_t curvePointerId = 0;

    bool hasLiveTracking = false;
    double liveRaw = 0.0;
    double liveMapped = 0.0;

    std::vector<Stroke> strokes;
    int32_t activeStrokeIdx = -1;
    uint32_t paperPointerId = 0;
    double simSmoothPressure = 0.16;
    uint64_t strokeStartUs = 0;
    uint64_t lastPointUs = 0;
    double lastPaperX = 0.0;
    double lastPaperY = 0.0;
    double peakRaw = 0.0;
    double peakTiltDeg = 0.0;

    double lastTelRaw = 0.62;
    double lastTelTilt = 0.0;

    uint64_t lastGammaDispatchUs = 0;
    double lastDispatchedGamma = -1.0;

    // Localized texts
    winrt::hstring lblRawText = L"Raw";
    winrt::hstring lblMappedText = L"Mapped";
    winrt::hstring lblWidthText = L"Width";
    winrt::hstring lblTiltText = L"Tilt";

    // Actions
    std::function<void(double)> onSetGamma;
    std::function<void(winrt::hstring const&)> onDiagEntry;

    // UI Elements
    controls::Border outerBorder;
    controls::Grid mainGrid;
    controls::Grid leftPane;
    controls::Grid rightPane;
    controls::Border centerDivider;

    // Left chrome
    controls::Grid leftHeader;
    controls::Border leftHeaderLine;
    controls::TextBlock titleCurveText;
    controls::Border gammaBadge;
    controls::TextBlock gammaBadgeText;
    controls::Border resetBtn;
    controls::TextBlock resetBtnText;

    controls::Grid curveStage;
    controls::Image curveImage;
    controls::TextBlock tickY0, tickY5, tickY1, tickX0, tickX5, tickX1;
    media::Imaging::WriteableBitmap curveBmp{nullptr};
    int32_t curveBmpW = 0, curveBmpH = 0;
    double curveViewW = 300.0, curveViewH = kStageHeight;

    controls::Border leftFooterLine;
    controls::Grid presetGrid;
    controls::Border presetCells[4];
    controls::Border presetTopStripes[4];
    controls::TextBlock presetLabels[4];
    controls::TextBlock presetNums[4];
    controls::Border presetDividers[3];

    // Right chrome
    controls::Grid rightHeader;
    controls::Border rightHeaderLine;
    controls::Border nibGroupBorder;
    controls::Border nibCells[3];
    controls::TextBlock nibLabels[3];
    controls::Border nibDividers[2];
    controls::Border redrawBtn;
    controls::TextBlock redrawBtnText;
    controls::Border clearBtn;
    controls::TextBlock clearBtnText;

    controls::Grid paperStage;
    controls::Image paperImage;
    media::Imaging::WriteableBitmap paperBmp{nullptr};
    int32_t paperBmpW = 0, paperBmpH = 0;
    double paperViewW = 300.0, paperViewH = kStageHeight;

    controls::Border rightFooterLine;
    controls::Grid telemetryBar;
    controls::Border meterBorder;
    controls::Border meterRawBar;
    controls::Border meterMappedBar;
    controls::Border meterMidTick;
    controls::TextBlock telLeftText;
    controls::TextBlock telRightText;

    PressureLabState() {
        strokes.push_back(MakeDemoStroke(Nib::Cel));
    }

    static double Clamp(double v, double lo, double hi) {
        if (!std::isfinite(v)) return lo;
        return (std::clamp)(v, lo, hi);
    }

    static double SnapGamma(double v) {
        double c = Clamp(v, kGammaMin, kGammaMax);
        return std::round(c * 100.0) / 100.0;
    }

    static double MapPressure(double raw, double g, bool enabled) {
        double r = Clamp(raw, 0.0, 1.0);
        if (!enabled) return 1.0;
        return std::pow(r, Clamp(g, kGammaMin, kGammaMax));
    }

    static std::pair<double, double> NibRange(Nib nib) {
        switch (nib) {
            case Nib::Pencil: return {0.6, 6.2};
            case Nib::Ink:    return {0.6, 20.0};
            default:          return {0.6, 14.5};
        }
    }

    static double WidthFor(double mapped, Nib nib) {
        auto [lo, hi] = NibRange(nib);
        return lo + (hi - lo) * Clamp(mapped, 0.0, 1.0);
    }

    static std::string FmtFixed(double v, int decimals) {
        if (!std::isfinite(v)) v = 0.0;
        bool neg = v < 0.0;
        double av = std::fabs(v);
        int64_t scale = 1;
        for (int i = 0; i < decimals; ++i) scale *= 10;
        int64_t n = static_cast<int64_t>(std::llround(av * static_cast<double>(scale)));
        int64_t whole = n / scale;
        int64_t frac = n % scale;
        std::string s;
        if (neg && n > 0) s.push_back('-');
        s += std::to_string(whole);
        if (decimals > 0) {
            s.push_back('.');
            std::string fs = std::to_string(frac);
            while (static_cast<int>(fs.size()) < decimals) fs.insert(fs.begin(), '0');
            s += fs;
        }
        return s;
    }

    static Stroke MakeDemoStroke(Nib nib) {
        constexpr int N = 110;
        constexpr double kPi = 3.14159265358979323846;
        Stroke s;
        s.nib = nib;
        s.isDemo = true;
        s.points.reserve(N + 1);
        for (int i = 0; i <= N; ++i) {
            double t = static_cast<double>(i) / static_cast<double>(N);
            double nx = 0.10 + 0.80 * t;
            double ny = 0.53 - 0.25 * std::sin(t * kPi * 1.92) + 0.03 * std::cos(t * kPi * 3.0);
            double env = std::pow(std::sin(t * kPi), 1.35);
            double swell = 0.62 + 0.38 * std::sin(t * kPi * 2.15 - 0.25);
            double raw = Clamp(env * swell * 1.18, 0.015, 0.99);
            s.points.push_back(StrokePoint{nx, ny, raw, 0.0});
        }
        return s;
    }

    static void BlendPixelPremul(uint8_t* dst, int32_t w, int32_t h, int32_t x, int32_t y,
                                 double r, double g, double b, double a) {
        if (x < 0 || y < 0 || x >= w || y >= h || a <= 0.0) return;
        double sa = (std::clamp)(a, 0.0, 1.0);
        size_t off = (static_cast<size_t>(y) * static_cast<size_t>(w) + static_cast<size_t>(x)) * 4;
        double db = static_cast<double>(dst[off + 0]) / 255.0;
        double dg = static_cast<double>(dst[off + 1]) / 255.0;
        double dr = static_cast<double>(dst[off + 2]) / 255.0;
        double da = static_cast<double>(dst[off + 3]) / 255.0;
        double inv = 1.0 - sa;
        dst[off + 0] = static_cast<uint8_t>((std::clamp)(std::lround((b * sa + db * inv) * 255.0), 0L, 255L));
        dst[off + 1] = static_cast<uint8_t>((std::clamp)(std::lround((g * sa + dg * inv) * 255.0), 0L, 255L));
        dst[off + 2] = static_cast<uint8_t>((std::clamp)(std::lround((r * sa + dr * inv) * 255.0), 0L, 255L));
        dst[off + 3] = static_cast<uint8_t>((std::clamp)(std::lround((sa + da * inv) * 255.0), 0L, 255L));
    }

    static void FillSolid(uint8_t* dst, int32_t w, int32_t h, winrt::Windows::UI::Color c) {
        size_t count = static_cast<size_t>(w) * static_cast<size_t>(h);
        for (size_t i = 0; i < count; ++i) {
            size_t off = i * 4;
            dst[off + 0] = c.B;
            dst[off + 1] = c.G;
            dst[off + 2] = c.R;
            dst[off + 3] = 255;
        }
    }

    static void DrawSegmentAA(uint8_t* dst, int32_t w, int32_t h,
                              double x0, double y0, double x1, double y1,
                              double halfW, winrt::Windows::UI::Color col, double alpha) {
        double r = col.R / 255.0, g = col.G / 255.0, b = col.B / 255.0;
        double pad = halfW + 1.5;
        int32_t minX = (std::max)(0, static_cast<int32_t>(std::floor((std::min)(x0, x1) - pad)));
        int32_t maxX = (std::min)(w - 1, static_cast<int32_t>(std::ceil((std::max)(x0, x1) + pad)));
        int32_t minY = (std::max)(0, static_cast<int32_t>(std::floor((std::min)(y0, y1) - pad)));
        int32_t maxY = (std::min)(h - 1, static_cast<int32_t>(std::ceil((std::max)(y0, y1) + pad)));
        double vx = x1 - x0, vy = y1 - y0;
        double len2 = vx * vx + vy * vy;
        for (int32_t y = minY; y <= maxY; ++y) {
            double py = static_cast<double>(y) + 0.5;
            for (int32_t x = minX; x <= maxX; ++x) {
                double px = static_cast<double>(x) + 0.5;
                double t = len2 > 1e-9 ? (std::clamp)(((px - x0) * vx + (py - y0) * vy) / len2, 0.0, 1.0) : 0.0;
                double dist = std::hypot(px - (x0 + vx * t), py - (y0 + vy * t));
                double cov = (std::clamp)(halfW + 0.5 - dist, 0.0, 1.0);
                if (cov > 0.0) {
                    BlendPixelPremul(dst, w, h, x, y, r, g, b, alpha * cov);
                }
            }
        }
    }

    static void DrawDashedSegment(uint8_t* dst, int32_t w, int32_t h,
                                  double x0, double y0, double x1, double y1,
                                  double dashOn, double dashOff, double halfW,
                                  winrt::Windows::UI::Color col, double alpha) {
        double len = std::hypot(x1 - x0, y1 - y0);
        if (len < 1e-3) return;
        double period = dashOn + dashOff;
        for (double d0 = 0.0; d0 < len; d0 += period) {
            double d1 = (std::min)(len, d0 + dashOn);
            double t0 = d0 / len;
            double t1 = d1 / len;
            DrawSegmentAA(dst, w, h,
                          x0 + (x1 - x0) * t0, y0 + (y1 - y0) * t0,
                          x0 + (x1 - x0) * t1, y0 + (y1 - y0) * t1,
                          halfW, col, alpha);
        }
    }

    static void DrawDiscAA(uint8_t* dst, int32_t w, int32_t h,
                           double cx, double cy, double radius,
                           double r, double g, double b, double alpha) {
        int32_t minX = (std::max)(0, static_cast<int32_t>(std::floor(cx - radius - 1.5)));
        int32_t maxX = (std::min)(w - 1, static_cast<int32_t>(std::ceil(cx + radius + 1.5)));
        int32_t minY = (std::max)(0, static_cast<int32_t>(std::floor(cy - radius - 1.5)));
        int32_t maxY = (std::min)(h - 1, static_cast<int32_t>(std::ceil(cy + radius + 1.5)));
        for (int32_t y = minY; y <= maxY; ++y) {
            double dy = (static_cast<double>(y) + 0.5) - cy;
            for (int32_t x = minX; x <= maxX; ++x) {
                double dx = (static_cast<double>(x) + 0.5) - cx;
                double dist = std::hypot(dx, dy);
                double cov = (std::clamp)(radius + 0.5 - dist, 0.0, 1.0);
                if (cov > 0.0) {
                    BlendPixelPremul(dst, w, h, x, y, r, g, b, alpha * cov);
                }
            }
        }
    }

    static void DrawRingAA(uint8_t* dst, int32_t w, int32_t h,
                           double cx, double cy, double radius, double halfStroke,
                           winrt::Windows::UI::Color col, double alpha) {
        double r = col.R / 255.0, g = col.G / 255.0, b = col.B / 255.0;
        double outer = radius + halfStroke;
        int32_t minX = (std::max)(0, static_cast<int32_t>(std::floor(cx - outer - 1.5)));
        int32_t maxX = (std::min)(w - 1, static_cast<int32_t>(std::ceil(cx + outer + 1.5)));
        int32_t minY = (std::max)(0, static_cast<int32_t>(std::floor(cy - outer - 1.5)));
        int32_t maxY = (std::min)(h - 1, static_cast<int32_t>(std::ceil(cy + outer + 1.5)));
        for (int32_t y = minY; y <= maxY; ++y) {
            double dy = (static_cast<double>(y) + 0.5) - cy;
            for (int32_t x = minX; x <= maxX; ++x) {
                double dx = (static_cast<double>(x) + 0.5) - cx;
                double dist = std::fabs(std::hypot(dx, dy) - radius);
                double cov = (std::clamp)(halfStroke + 0.5 - dist, 0.0, 1.0);
                if (cov > 0.0) {
                    BlendPixelPremul(dst, w, h, x, y, r, g, b, alpha * cov);
                }
            }
        }
    }

    void ApplyChromeTheme() {
        auto bCanvas = media::SolidColorBrush(pal.surfaceCanvas);
        auto bPanel  = media::SolidColorBrush(pal.surfacePanel);
        auto bRaised = media::SolidColorBrush(pal.surfaceRaised);
        auto bSel    = media::SolidColorBrush(pal.selectionBg);
        auto bBorder = media::SolidColorBrush(pal.controlBorder);
        auto bDiv    = media::SolidColorBrush(pal.divider);
        auto bAcc    = media::SolidColorBrush(pal.accent);
        auto bOnAcc  = media::SolidColorBrush(pal.onAccent);
        auto bT1     = media::SolidColorBrush(pal.textPrimary);
        auto bT2     = media::SolidColorBrush(pal.textSecondary);
        auto bT3     = media::SolidColorBrush(pal.textMuted);

        outerBorder.Background(bCanvas);
        outerBorder.BorderBrush(bBorder);
        centerDivider.Background(bBorder);
        leftPane.Opacity(pressureEnabled ? 1.0 : 0.45);

        leftHeader.Background(bPanel);
        leftHeaderLine.Background(bBorder);
        titleCurveText.Foreground(bT1);
        gammaBadge.Background(bRaised);
        gammaBadge.BorderBrush(bBorder);
        gammaBadgeText.Foreground(bT1);
        resetBtnText.Foreground(bT2);

        leftFooterLine.Background(bBorder);
        presetGrid.Background(bPanel);
        for (int i = 0; i < 3; ++i) presetDividers[i].Background(bBorder);
        UpdatePresetHighlights();

        for (auto const& tk : {tickY0, tickY5, tickY1, tickX0, tickX5, tickX1}) {
            tk.Foreground(bT3);
        }

        rightHeader.Background(bPanel);
        rightHeaderLine.Background(bBorder);
        nibGroupBorder.Background(bCanvas);
        nibGroupBorder.BorderBrush(bBorder);
        for (int i = 0; i < 2; ++i) nibDividers[i].Background(bBorder);
        UpdateNibHighlights();

        redrawBtn.Background(bRaised);
        redrawBtn.BorderBrush(bBorder);
        redrawBtnText.Foreground(bT1);
        clearBtn.Background(bRaised);
        clearBtn.BorderBrush(bBorder);
        clearBtnText.Foreground(bT1);

        rightFooterLine.Background(bBorder);
        telemetryBar.Background(bPanel);
        meterBorder.Background(bCanvas);
        meterBorder.BorderBrush(bBorder);
        meterRawBar.Background(bT3);
        meterMappedBar.Background(bAcc);
        meterMidTick.Background(bDiv);
        telLeftText.Foreground(bT2);
        telRightText.Foreground(bT2);
    }

    void UpdatePresetHighlights() {
        gammaBadgeText.Text(winrt::to_hstring("γ " + FmtFixed(gamma, 2)));
        for (int i = 0; i < 4; ++i) {
            bool active = std::fabs(gamma - kPresets[i]) < 0.03;
            presetCells[i].Background(active
                ? media::SolidColorBrush(pal.selectionBg)
                : media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));
            presetTopStripes[i].Background(active
                ? media::SolidColorBrush(pal.accent)
                : media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));
            presetLabels[i].Foreground(media::SolidColorBrush(active ? pal.textPrimary : pal.textSecondary));
            presetNums[i].Foreground(media::SolidColorBrush(active ? pal.textPrimary : pal.textMuted));
        }
    }

    void UpdateNibHighlights() {
        for (int i = 0; i < 3; ++i) {
            bool active = static_cast<int>(selectedNib) == i;
            nibCells[i].Background(active
                ? media::SolidColorBrush(pal.accent)
                : media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));
            nibLabels[i].Foreground(media::SolidColorBrush(active ? pal.onAccent : pal.textSecondary));
        }
    }

    void UpdateTelemetry(double raw, double tiltDeg) {
        double r = Clamp(raw, 0.0, 1.0);
        double m = r > 0.0 ? MapPressure(r, gamma, pressureEnabled) : 0.0;
        double w = r > 0.0 ? WidthFor(m, selectedNib) : 0.0;
        lastTelRaw = r;
        lastTelTilt = std::isfinite(tiltDeg) ? tiltDeg : 0.0;

        meterRawBar.Width((std::max)(0.0, 32.0 * r));
        meterMappedBar.Width((std::max)(0.0, 32.0 * m));

        winrt::hstring leftStr = lblRawText + L" " + winrt::to_hstring(FmtFixed(r, 2))
            + L" → " + lblMappedText + L" " + winrt::to_hstring(FmtFixed(m, 2));
        winrt::hstring rightStr = lblWidthText + L" " + winrt::to_hstring(FmtFixed(w, 1) + "px")
            + L" · " + lblTiltText + L" " + winrt::to_hstring(std::to_string(static_cast<int>(std::lround(lastTelTilt))) + "°");
        telLeftText.Text(leftStr);
        telRightText.Text(rightStr);
    }

    void RenderCurve() {
        double wDip = (std::max)(80.0, curveViewW);
        double hDip = (std::max)(60.0, curveViewH);
        constexpr double kScale = 2.0;
        int32_t targetW = (std::clamp)(static_cast<int32_t>(std::lround(wDip * kScale)), 120, 1280);
        int32_t targetH = (std::clamp)(static_cast<int32_t>(std::lround(hDip * kScale)), 80, 960);

        if (!curveBmp || curveBmpW != targetW || curveBmpH != targetH) {
            curveBmpW = targetW;
            curveBmpH = targetH;
            curveBmp = media::Imaging::WriteableBitmap(curveBmpW, curveBmpH);
            curveImage.Source(curveBmp);
        }
        auto buf = curveBmp.PixelBuffer();
        uint8_t* dst = buf.data();
        if (!dst || buf.Length() < static_cast<uint32_t>(curveBmpW * curveBmpH * 4)) return;

        FillSolid(dst, curveBmpW, curveBmpH, pal.surfaceCanvas);

        double sx = static_cast<double>(curveBmpW) / wDip;
        double sy = static_cast<double>(curveBmpH) / hDip;
        double sc = (sx + sy) * 0.5;
        double pL = kPadL * sx;
        double pT = kPadT * sy;
        double pR = (wDip - kPadR) * sx;
        double pB = (hDip - kPadB) * sy;
        double pW = (std::max)(16.0, pR - pL);
        double pH = (std::max)(16.0, pB - pT);

        // 4x4 grid lines
        for (int step = 1; step <= 3; ++step) {
            double f = static_cast<double>(step) / 4.0;
            double gx = pL + f * pW;
            double gy = pT + f * pH;
            DrawSegmentAA(dst, curveBmpW, curveBmpH, gx, pT, gx, pB, 0.5 * sc, pal.divider, 1.0);
            DrawSegmentAA(dst, curveBmpW, curveBmpH, pL, gy, pR, gy, 0.5 * sc, pal.divider, 1.0);
        }
        // Plot frame
        DrawSegmentAA(dst, curveBmpW, curveBmpH, pL, pT, pR, pT, 0.5 * sc, pal.controlBorder, 1.0);
        DrawSegmentAA(dst, curveBmpW, curveBmpH, pL, pB, pR, pB, 0.5 * sc, pal.controlBorder, 1.0);
        DrawSegmentAA(dst, curveBmpW, curveBmpH, pL, pT, pL, pB, 0.5 * sc, pal.controlBorder, 1.0);
        DrawSegmentAA(dst, curveBmpW, curveBmpH, pR, pT, pR, pB, 0.5 * sc, pal.controlBorder, 1.0);

        // Diagonal y = x dashed line
        DrawDashedSegment(dst, curveBmpW, curveBmpH, pL, pB, pR, pT, 4.0 * sc, 4.0 * sc, 0.5 * sc, pal.textMuted, 0.65);

        // Subtle area fill beneath y = x^gamma
        double accR = pal.accent.R / 255.0, accG = pal.accent.G / 255.0, accB = pal.accent.B / 255.0;
        int32_t ix0 = (std::max)(0, static_cast<int32_t>(std::floor(pL)));
        int32_t ix1 = (std::min)(curveBmpW - 1, static_cast<int32_t>(std::ceil(pR)));
        int32_t iy0 = (std::max)(0, static_cast<int32_t>(std::floor(pT)));
        int32_t iy1 = (std::min)(curveBmpH - 1, static_cast<int32_t>(std::ceil(pB)));
        for (int32_t x = ix0; x <= ix1; ++x) {
            double nx = Clamp((static_cast<double>(x) + 0.5 - pL) / pW, 0.0, 1.0);
            double ny = std::pow(nx, gamma);
            double cy = pB - ny * pH;
            int32_t startY = (std::max)(iy0, static_cast<int32_t>(std::floor(cy)));
            for (int32_t y = startY; y <= iy1; ++y) {
                double cov = (std::clamp)((static_cast<double>(y) + 0.5) - cy + 0.5, 0.0, 1.0);
                if (cov > 0.0) {
                    BlendPixelPremul(dst, curveBmpW, curveBmpH, x, y, accR, accG, accB, 0.09 * cov);
                }
            }
        }

        // Anti-aliased 2px curve polyline
        constexpr int kSteps = 64;
        double prevX = pL, prevY = pB;
        for (int i = 1; i <= kSteps; ++i) {
            double nx = static_cast<double>(i) / static_cast<double>(kSteps);
            double ny = std::pow(nx, gamma);
            double cx = pL + nx * pW;
            double cy = pB - ny * pH;
            DrawSegmentAA(dst, curveBmpW, curveBmpH, prevX, prevY, cx, cy, 1.0 * sc, pal.accent, 1.0);
            prevX = cx;
            prevY = cy;
        }

        // Handle crosshair & hollow ring at x = 0.5
        double hx = pL + 0.5 * pW;
        double hy = pB - std::pow(0.5, gamma) * pH;
        DrawDashedSegment(dst, curveBmpW, curveBmpH, hx, pT, hx, pB, 2.0 * sc, 3.0 * sc, 0.5 * sc, pal.textMuted, 0.50);
        DrawDashedSegment(dst, curveBmpW, curveBmpH, pL, hy, pR, hy, 2.0 * sc, 3.0 * sc, 0.5 * sc, pal.textMuted, 0.50);
        if (draggingCurve || hoveringCurve) {
            DrawDiscAA(dst, curveBmpW, curveBmpH, hx, hy, (draggingCurve ? 11.0 : 9.5) * sc, accR, accG, accB, draggingCurve ? 0.18 : 0.11);
        }
        DrawDiscAA(dst, curveBmpW, curveBmpH, hx, hy, 6.5 * sc,
                   pal.surfaceCanvas.R / 255.0, pal.surfaceCanvas.G / 255.0, pal.surfaceCanvas.B / 255.0, 1.0);
        DrawRingAA(dst, curveBmpW, curveBmpH, hx, hy, 6.5 * sc, 1.0 * sc, pal.accent, 1.0);
        DrawDiscAA(dst, curveBmpW, curveBmpH, hx, hy, 2.2 * sc, accR, accG, accB, 1.0);

        // Live stylus tracking dot + projection hairlines
        if (hasLiveTracking) {
            double tx = pL + Clamp(liveRaw, 0.0, 1.0) * pW;
            double ty = pB - Clamp(liveMapped, 0.0, 1.0) * pH;
            DrawDashedSegment(dst, curveBmpW, curveBmpH, tx, ty, tx, pB, 3.0 * sc, 2.0 * sc, 0.5 * sc, pal.accent, 0.60);
            DrawDashedSegment(dst, curveBmpW, curveBmpH, pL, ty, tx, ty, 3.0 * sc, 2.0 * sc, 0.5 * sc, pal.accent, 0.60);
            DrawDiscAA(dst, curveBmpW, curveBmpH, tx, ty, 8.0 * sc, accR, accG, accB, 0.22);
            DrawDiscAA(dst, curveBmpW, curveBmpH, tx, ty, 3.5 * sc, accR, accG, accB, 1.0);
        }

        curveBmp.Invalidate();
    }

    void DrawStrokeSegmentToPaper(uint8_t* dst, int32_t w, int32_t h, double scale,
                                  StrokePoint const& p0, StrokePoint const& p1, Nib nib) const {
        double x0 = p0.nx * static_cast<double>(w);
        double y0 = p0.ny * static_cast<double>(h);
        double x1 = p1.nx * static_cast<double>(w);
        double y1 = p1.ny * static_cast<double>(h);
        double m0 = MapPressure(p0.raw, gamma, pressureEnabled);
        double m1 = MapPressure(p1.raw, gamma, pressureEnabled);
        double w0 = WidthFor(m0, nib) * scale;
        double w1 = WidthFor(m1, nib) * scale;
        double dx = x1 - x0, dy = y1 - y0;
        double dist = std::hypot(dx, dy);
        int steps = (std::max)(1, static_cast<int>(std::ceil(dist / (1.4 * scale))));
        for (int i = 0; i <= steps; ++i) {
            double t = static_cast<double>(i) / static_cast<double>(steps);
            double x = x0 + dx * t;
            double y = y0 + dy * t;
            double bw = w0 + (w1 - w0) * t;
            double m = m0 + (m1 - m0) * t;
            if (nib == Nib::Pencil) {
                double a = 0.20 + m * 0.72;
                DrawDiscAA(dst, w, h, x, y, bw * 0.5, 26.0 / 255.0, 26.0 / 255.0, 28.0 / 255.0, a);
                double rawG = std::sin((x / scale) * 12.9898 + (y / scale) * 78.233) * 43758.5453;
                double grain = rawG - std::trunc(rawG);
                if (std::fabs(grain) > 0.35) {
                    int32_t gx = static_cast<int32_t>(std::lround(x + grain * bw * 0.6));
                    int32_t gy = static_cast<int32_t>(std::lround(y - grain * bw * 0.5));
                    BlendPixelPremul(dst, w, h, gx, gy, 40.0 / 255.0, 40.0 / 255.0, 44.0 / 255.0, a * 0.45);
                }
            } else if (nib == Nib::Ink) {
                DrawDiscAA(dst, w, h, x, y, bw * 0.58, 12.0 / 255.0, 12.0 / 255.0, 14.0 / 255.0, 0.12);
                DrawDiscAA(dst, w, h, x, y, bw * 0.48, 13.0 / 255.0, 13.0 / 255.0, 15.0 / 255.0, 1.0);
            } else {
                DrawDiscAA(dst, w, h, x, y, bw * 0.5, 17.0 / 255.0, 17.0 / 255.0, 19.0 / 255.0, 1.0);
            }
        }
    }

    void RenderPaper() {
        double wDip = (std::max)(80.0, paperViewW);
        double hDip = (std::max)(60.0, paperViewH);
        constexpr double kScale = 2.0;
        int32_t targetW = (std::clamp)(static_cast<int32_t>(std::lround(wDip * kScale)), 120, 1280);
        int32_t targetH = (std::clamp)(static_cast<int32_t>(std::lround(hDip * kScale)), 80, 960);

        if (!paperBmp || paperBmpW != targetW || paperBmpH != targetH) {
            paperBmpW = targetW;
            paperBmpH = targetH;
            paperBmp = media::Imaging::WriteableBitmap(paperBmpW, paperBmpH);
            paperImage.Source(paperBmp);
        }
        auto buf = paperBmp.PixelBuffer();
        uint8_t* dst = buf.data();
        if (!dst || buf.Length() < static_cast<uint32_t>(paperBmpW * paperBmpH * 4)) return;

        // Pure crisp white paper surface
        FillSolid(dst, paperBmpW, paperBmpH, winrt::Windows::UI::Color{255, 255, 255, 255});

        double sc = (static_cast<double>(paperBmpW) / wDip + static_cast<double>(paperBmpH) / hDip) * 0.5;
        // Faint center crosshair
        winrt::Windows::UI::Color guideCol{255, 0, 0, 0};
        double midX = static_cast<double>(paperBmpW) * 0.5;
        double midY = static_cast<double>(paperBmpH) * 0.5;
        DrawSegmentAA(dst, paperBmpW, paperBmpH, 0.0, midY, static_cast<double>(paperBmpW), midY, 0.5 * sc, guideCol, 0.055);
        DrawSegmentAA(dst, paperBmpW, paperBmpH, midX, 0.0, midX, static_cast<double>(paperBmpH), 0.5 * sc, guideCol, 0.055);

        for (auto const& s : strokes) {
            if (s.points.empty()) continue;
            if (s.points.size() == 1) {
                DrawStrokeSegmentToPaper(dst, paperBmpW, paperBmpH, sc, s.points[0], s.points[0], s.nib);
            } else {
                for (size_t i = 1; i < s.points.size(); ++i) {
                    DrawStrokeSegmentToPaper(dst, paperBmpW, paperBmpH, sc, s.points[i - 1], s.points[i], s.nib);
                }
            }
        }
        paperBmp.Invalidate();
    }

    void SetGammaInteractive(double value, bool forceCommit, uint64_t nowUs) {
        double next = SnapGamma(value);
        if (std::fabs(next - gamma) > 1e-5) {
            gamma = next;
            UpdatePresetHighlights();
            UpdateTelemetry(lastTelRaw, lastTelTilt);
            RenderCurve();
            RenderPaper();
        }
        if (forceCommit || (std::fabs(next - lastDispatchedGamma) > 1e-5 && (nowUs < lastGammaDispatchUs || (nowUs - lastGammaDispatchUs) >= 25000ULL))) {
            lastDispatchedGamma = next;
            lastGammaDispatchUs = nowUs;
            if (onSetGamma) onSetGamma(next);
        }
    }

    double GammaFromCurvePoint(double x, double y) const {
        double pW = (std::max)(24.0, curveViewW - kPadL - kPadR);
        double pH = (std::max)(24.0, curveViewH - kPadT - kPadB);
        double nx = Clamp((x - kPadL) / pW, 0.12, 0.88);
        double ny = Clamp(1.0 - (y - kPadT) / pH, 0.03, 0.97);
        return SnapGamma(std::log(ny) / std::log(nx));
    }

    void EmitDiag(char const* kind, double x, double y, double raw, double mapped, double tiltDeg) const {
        if (!onDiagEntry) return;
        std::string msg = std::string("STYLUS ") + kind
            + " (" + FmtFixed(x, 1) + "," + FmtFixed(y, 1) + ") p="
            + FmtFixed(Clamp(raw, 0.0, 1.0), 2) + "->" + FmtFixed(Clamp(mapped, 0.0, 1.0), 2)
            + " tilt=" + std::to_string(static_cast<int>(std::lround(tiltDeg))) + "°";
        onDiagEntry(winrt::to_hstring(msg));
    }
};

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const& theme) {
    auto state = std::make_shared<PressureLabState>();
    state->onSetGamma = [actions](double g) {
        if (actions.set_curve_gamma) actions.set_curve_gamma(g);
    };
    state->onDiagEntry = [actions](winrt::hstring const& s) {
        if (actions.set_diag_entry) actions.set_diag_entry(s);
    };

    // Outer 2px sharp bordered container (height 266)
    state->outerBorder.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->outerBorder.Height(PressureLabState::kTotalHeight);
    state->outerBorder.CornerRadius(xaml::CornerRadius{2.0, 2.0, 2.0, 2.0});
    state->outerBorder.BorderThickness(xaml::Thickness{1.0, 1.0, 1.0, 1.0});

    // 50/50 split main grid: Col 0 = *, Col 1 = 1px, Col 2 = *
    {
        controls::ColumnDefinition c0, c1, c2;
        c0.Width(xaml::GridLength{1.0, xaml::GridUnitType::Star});
        c1.Width(xaml::GridLength{1.0, xaml::GridUnitType::Pixel});
        c2.Width(xaml::GridLength{1.0, xaml::GridUnitType::Star});
        state->mainGrid.ColumnDefinitions().Append(c0);
        state->mainGrid.ColumnDefinitions().Append(c1);
        state->mainGrid.ColumnDefinitions().Append(c2);
    }

    auto setupPaneRows = [](controls::Grid& g) {
        controls::RowDefinition r0, r1, r2, r3, r4;
        r0.Height(xaml::GridLength{PressureLabState::kHeaderHeight, xaml::GridUnitType::Pixel});
        r1.Height(xaml::GridLength{1.0, xaml::GridUnitType::Pixel});
        r2.Height(xaml::GridLength{1.0, xaml::GridUnitType::Star});
        r3.Height(xaml::GridLength{1.0, xaml::GridUnitType::Pixel});
        r4.Height(xaml::GridLength{PressureLabState::kFooterHeight, xaml::GridUnitType::Pixel});
        g.RowDefinitions().Append(r0);
        g.RowDefinitions().Append(r1);
        g.RowDefinitions().Append(r2);
        g.RowDefinitions().Append(r3);
        g.RowDefinitions().Append(r4);
    };
    setupPaneRows(state->leftPane);
    setupPaneRows(state->rightPane);

    controls::Grid::SetColumn(state->leftPane, 0);
    controls::Grid::SetColumn(state->centerDivider, 1);
    controls::Grid::SetColumn(state->rightPane, 2);
    state->mainGrid.Children().Append(state->leftPane);
    state->mainGrid.Children().Append(state->centerDivider);
    state->mainGrid.Children().Append(state->rightPane);
    state->outerBorder.Child(state->mainGrid);

    // --- LEFT HEADER ---
    {
        controls::ColumnDefinition c0, c1;
        c0.Width(xaml::GridLength{1.0, xaml::GridUnitType::Star});
        c1.Width(xaml::GridLength{0.0, xaml::GridUnitType::Auto});
        state->leftHeader.ColumnDefinitions().Append(c0);
        state->leftHeader.ColumnDefinitions().Append(c1);
        state->leftHeader.Padding(xaml::Thickness{9.0, 0.0, 7.0, 0.0});

        state->titleCurveText.FontSize(12.5);
        state->titleCurveText.VerticalAlignment(xaml::VerticalAlignment::Center);
        controls::Grid::SetColumn(state->titleCurveText, 0);
        state->leftHeader.Children().Append(state->titleCurveText);

        controls::StackPanel rightGrp;
        rightGrp.Orientation(controls::Orientation::Horizontal);
        rightGrp.Spacing(5.0);
        rightGrp.VerticalAlignment(xaml::VerticalAlignment::Center);

        state->gammaBadgeText.FontSize(11.5);
        state->gammaBadgeText.FontFamily(media::FontFamily(L"Consolas"));
        state->gammaBadgeText.VerticalAlignment(xaml::VerticalAlignment::Center);
        state->gammaBadge.CornerRadius(xaml::CornerRadius{2.0, 2.0, 2.0, 2.0});
        state->gammaBadge.BorderThickness(xaml::Thickness{1.0, 1.0, 1.0, 1.0});
        state->gammaBadge.Padding(xaml::Thickness{6.0, 1.0, 6.0, 1.0});
        state->gammaBadge.Height(20.0);
        state->gammaBadge.Child(state->gammaBadgeText);

        state->resetBtnText.Text(L"↺");
        state->resetBtnText.FontSize(13.0);
        state->resetBtnText.HorizontalAlignment(xaml::HorizontalAlignment::Center);
        state->resetBtnText.VerticalAlignment(xaml::VerticalAlignment::Center);
        state->resetBtn.Width(22.0);
        state->resetBtn.Height(22.0);
        state->resetBtn.CornerRadius(xaml::CornerRadius{2.0, 2.0, 2.0, 2.0});
        state->resetBtn.BorderThickness(xaml::Thickness{1.0, 1.0, 1.0, 1.0});
        state->resetBtn.Background(media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));
        state->resetBtn.Child(state->resetBtnText);
        state->resetBtn.PointerPressed([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
            state->SetGammaInteractive(1.00, true, e.GetCurrentPoint(state->resetBtn).Timestamp());
            e.Handled(true);
        });

        rightGrp.Children().Append(state->gammaBadge);
        rightGrp.Children().Append(state->resetBtn);
        controls::Grid::SetColumn(rightGrp, 1);
        state->leftHeader.Children().Append(rightGrp);
    }

    // --- LEFT CURVE STAGE ---
    state->curveStage.Background(media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));
    state->curveImage.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->curveImage.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->curveImage.Stretch(media::Stretch::Fill);
    state->curveImage.IsHitTestVisible(false);
    state->curveStage.Children().Append(state->curveImage);

    auto initTick = [](controls::TextBlock& tb, wchar_t const* s) {
        tb.Text(s);
        tb.FontSize(10.0);
        tb.FontFamily(media::FontFamily(L"Consolas"));
        tb.IsHitTestVisible(false);
    };
    initTick(state->tickY1, L"1");
    state->tickY1.HorizontalAlignment(xaml::HorizontalAlignment::Left);
    state->tickY1.VerticalAlignment(xaml::VerticalAlignment::Top);
    state->tickY1.Margin(xaml::Thickness{8.0, 9.0, 0.0, 0.0});
    initTick(state->tickY5, L".5");
    state->tickY5.HorizontalAlignment(xaml::HorizontalAlignment::Left);
    state->tickY5.VerticalAlignment(xaml::VerticalAlignment::Center);
    state->tickY5.Margin(xaml::Thickness{4.0, 0.0, 0.0, 6.0});
    initTick(state->tickY0, L"0");
    state->tickY0.HorizontalAlignment(xaml::HorizontalAlignment::Left);
    state->tickY0.VerticalAlignment(xaml::VerticalAlignment::Bottom);
    state->tickY0.Margin(xaml::Thickness{8.0, 0.0, 0.0, 17.0});

    initTick(state->tickX0, L"0.0");
    state->tickX0.HorizontalAlignment(xaml::HorizontalAlignment::Left);
    state->tickX0.VerticalAlignment(xaml::VerticalAlignment::Bottom);
    state->tickX0.Margin(xaml::Thickness{26.0, 0.0, 0.0, 4.0});
    initTick(state->tickX5, L"0.5");
    state->tickX5.HorizontalAlignment(xaml::HorizontalAlignment::Center);
    state->tickX5.VerticalAlignment(xaml::VerticalAlignment::Bottom);
    state->tickX5.Margin(xaml::Thickness{12.0, 0.0, 0.0, 4.0});
    initTick(state->tickX1, L"1.0");
    state->tickX1.HorizontalAlignment(xaml::HorizontalAlignment::Right);
    state->tickX1.VerticalAlignment(xaml::VerticalAlignment::Bottom);
    state->tickX1.Margin(xaml::Thickness{0.0, 0.0, 14.0, 4.0});

    for (auto const& tk : {state->tickY1, state->tickY5, state->tickY0, state->tickX0, state->tickX5, state->tickX1}) {
        state->curveStage.Children().Append(tk);
    }

    // --- LEFT FOOTER PRESET BAR ---
    {
        for (int i = 0; i < 4; ++i) {
            controls::ColumnDefinition col;
            col.Width(xaml::GridLength{1.0, xaml::GridUnitType::Star});
            state->presetGrid.ColumnDefinitions().Append(col);
            if (i < 3) {
                controls::ColumnDefinition dcol;
                dcol.Width(xaml::GridLength{1.0, xaml::GridUnitType::Pixel});
                state->presetGrid.ColumnDefinitions().Append(dcol);
            }
        }
        wchar_t const* numStrs[4] = {L"0.65", L"1.00", L"1.55", L"2.20"};
        for (int i = 0; i < 4; ++i) {
            controls::Grid cellGrid;
            state->presetTopStripes[i].Height(2.0);
            state->presetTopStripes[i].VerticalAlignment(xaml::VerticalAlignment::Top);
            cellGrid.Children().Append(state->presetTopStripes[i]);

            controls::StackPanel sp;
            sp.Orientation(controls::Orientation::Horizontal);
            sp.Spacing(3.0);
            sp.HorizontalAlignment(xaml::HorizontalAlignment::Center);
            sp.VerticalAlignment(xaml::VerticalAlignment::Center);
            state->presetLabels[i].FontSize(11.5);
            state->presetNums[i].Text(numStrs[i]);
            state->presetNums[i].FontSize(10.5);
            state->presetNums[i].FontFamily(media::FontFamily(L"Consolas"));
            sp.Children().Append(state->presetLabels[i]);
            sp.Children().Append(state->presetNums[i]);
            cellGrid.Children().Append(sp);

            state->presetCells[i].Child(cellGrid);
            double pg = PressureLabState::kPresets[i];
            state->presetCells[i].PointerPressed([state, pg](auto const& sender, xaml::Input::PointerRoutedEventArgs const& e) {
                state->SetGammaInteractive(pg, true, e.GetCurrentPoint(sender.template as<xaml::UIElement>()).Timestamp());
                e.Handled(true);
            });
            controls::Grid::SetColumn(state->presetCells[i], i * 2);
            state->presetGrid.Children().Append(state->presetCells[i]);

            if (i < 3) {
                controls::Grid::SetColumn(state->presetDividers[i], i * 2 + 1);
                state->presetGrid.Children().Append(state->presetDividers[i]);
            }
        }
    }

    controls::Grid::SetRow(state->leftHeader, 0);
    controls::Grid::SetRow(state->leftHeaderLine, 1);
    controls::Grid::SetRow(state->curveStage, 2);
    controls::Grid::SetRow(state->leftFooterLine, 3);
    controls::Grid::SetRow(state->presetGrid, 4);
    state->leftPane.Children().Append(state->leftHeader);
    state->leftPane.Children().Append(state->leftHeaderLine);
    state->leftPane.Children().Append(state->curveStage);
    state->leftPane.Children().Append(state->leftFooterLine);
    state->leftPane.Children().Append(state->presetGrid);

    // --- RIGHT HEADER ---
    {
        controls::ColumnDefinition c0, c1;
        c0.Width(xaml::GridLength{1.0, xaml::GridUnitType::Star});
        c1.Width(xaml::GridLength{0.0, xaml::GridUnitType::Auto});
        state->rightHeader.ColumnDefinitions().Append(c0);
        state->rightHeader.ColumnDefinitions().Append(c1);
        state->rightHeader.Padding(xaml::Thickness{8.0, 0.0, 8.0, 0.0});

        controls::StackPanel nibRow;
        nibRow.Orientation(controls::Orientation::Horizontal);
        for (int i = 0; i < 3; ++i) {
            state->nibLabels[i].FontSize(11.5);
            state->nibLabels[i].VerticalAlignment(xaml::VerticalAlignment::Center);
            state->nibCells[i].Padding(xaml::Thickness{8.0, 0.0, 8.0, 0.0});
            state->nibCells[i].Height(20.0);
            state->nibCells[i].Child(state->nibLabels[i]);
            auto nibVal = static_cast<PressureLabState::Nib>(i);
            state->nibCells[i].PointerPressed([state, nibVal](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
                state->selectedNib = nibVal;
                if (state->strokes.size() == 1 && state->strokes[0].isDemo) {
                    state->strokes[0].nib = nibVal;
                    state->RenderPaper();
                }
                state->UpdateNibHighlights();
                state->UpdateTelemetry(state->lastTelRaw, state->lastTelTilt);
                e.Handled(true);
            });
            nibRow.Children().Append(state->nibCells[i]);
            if (i < 2) {
                state->nibDividers[i].Width(1.0);
                nibRow.Children().Append(state->nibDividers[i]);
            }
        }
        state->nibGroupBorder.CornerRadius(xaml::CornerRadius{2.0, 2.0, 2.0, 2.0});
        state->nibGroupBorder.BorderThickness(xaml::Thickness{1.0, 1.0, 1.0, 1.0});
        state->nibGroupBorder.VerticalAlignment(xaml::VerticalAlignment::Center);
        state->nibGroupBorder.HorizontalAlignment(xaml::HorizontalAlignment::Left);
        state->nibGroupBorder.Child(nibRow);
        controls::Grid::SetColumn(state->nibGroupBorder, 0);
        state->rightHeader.Children().Append(state->nibGroupBorder);

        controls::StackPanel btnRow;
        btnRow.Orientation(controls::Orientation::Horizontal);
        btnRow.Spacing(5.0);
        btnRow.VerticalAlignment(xaml::VerticalAlignment::Center);

        auto setupSmallBtn = [](controls::Border& b, controls::TextBlock& tb) {
            tb.FontSize(11.5);
            tb.VerticalAlignment(xaml::VerticalAlignment::Center);
            b.Height(22.0);
            b.Padding(xaml::Thickness{7.0, 0.0, 7.0, 0.0});
            b.CornerRadius(xaml::CornerRadius{2.0, 2.0, 2.0, 2.0});
            b.BorderThickness(xaml::Thickness{1.0, 1.0, 1.0, 1.0});
            b.Child(tb);
        };
        setupSmallBtn(state->redrawBtn, state->redrawBtnText);
        setupSmallBtn(state->clearBtn, state->clearBtnText);
        state->redrawBtn.PointerPressed([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
            if (state->strokes.empty()) {
                state->strokes.push_back(PressureLabState::MakeDemoStroke(state->selectedNib));
                state->UpdateTelemetry(0.62, 0.0);
            } else {
                for (auto& s : state->strokes) {
                    if (s.isDemo) s.nib = state->selectedNib;
                }
            }
            state->RenderPaper();
            e.Handled(true);
        });
        state->clearBtn.PointerPressed([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
            state->strokes.clear();
            state->activeStrokeIdx = -1;
            state->hasLiveTracking = false;
            state->UpdateTelemetry(0.0, 0.0);
            state->RenderCurve();
            state->RenderPaper();
            e.Handled(true);
        });
        btnRow.Children().Append(state->redrawBtn);
        btnRow.Children().Append(state->clearBtn);
        controls::Grid::SetColumn(btnRow, 1);
        state->rightHeader.Children().Append(btnRow);
    }

    // --- RIGHT PAPER STAGE ---
    state->paperStage.Background(media::SolidColorBrush(winrt::Windows::UI::Color{255, 255, 255, 255}));
    state->paperImage.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->paperImage.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->paperImage.Stretch(media::Stretch::Fill);
    state->paperImage.IsHitTestVisible(false);
    state->paperStage.Children().Append(state->paperImage);

    // --- RIGHT FOOTER TELEMETRY BAR ---
    {
        controls::ColumnDefinition c0, c1, c2;
        c0.Width(xaml::GridLength{0.0, xaml::GridUnitType::Auto});
        c1.Width(xaml::GridLength{1.0, xaml::GridUnitType::Star});
        c2.Width(xaml::GridLength{0.0, xaml::GridUnitType::Auto});
        state->telemetryBar.ColumnDefinitions().Append(c0);
        state->telemetryBar.ColumnDefinitions().Append(c1);
        state->telemetryBar.ColumnDefinitions().Append(c2);
        state->telemetryBar.Padding(xaml::Thickness{8.0, 0.0, 8.0, 0.0});

        controls::Grid meterGrid;
        meterGrid.Width(34.0);
        meterGrid.Height(10.0);
        controls::StackPanel bars;
        bars.Spacing(2.0);
        bars.Margin(xaml::Thickness{1.0, 1.0, 1.0, 1.0});
        state->meterRawBar.Height(3.0);
        state->meterRawBar.HorizontalAlignment(xaml::HorizontalAlignment::Left);
        state->meterMappedBar.Height(3.0);
        state->meterMappedBar.HorizontalAlignment(xaml::HorizontalAlignment::Left);
        bars.Children().Append(state->meterRawBar);
        bars.Children().Append(state->meterMappedBar);
        state->meterMidTick.Width(1.0);
        state->meterMidTick.Height(10.0);
        state->meterMidTick.HorizontalAlignment(xaml::HorizontalAlignment::Center);
        meterGrid.Children().Append(bars);
        meterGrid.Children().Append(state->meterMidTick);

        state->meterBorder.CornerRadius(xaml::CornerRadius{1.0, 1.0, 1.0, 1.0});
        state->meterBorder.BorderThickness(xaml::Thickness{1.0, 1.0, 1.0, 1.0});
        state->meterBorder.VerticalAlignment(xaml::VerticalAlignment::Center);
        state->meterBorder.Margin(xaml::Thickness{0.0, 0.0, 6.0, 0.0});
        state->meterBorder.Child(meterGrid);
        controls::Grid::SetColumn(state->meterBorder, 0);
        state->telemetryBar.Children().Append(state->meterBorder);

        state->telLeftText.FontSize(10.5);
        state->telLeftText.FontFamily(media::FontFamily(L"Consolas"));
        state->telLeftText.VerticalAlignment(xaml::VerticalAlignment::Center);
        controls::Grid::SetColumn(state->telLeftText, 1);
        state->telemetryBar.Children().Append(state->telLeftText);

        state->telRightText.FontSize(10.5);
        state->telRightText.FontFamily(media::FontFamily(L"Consolas"));
        state->telRightText.VerticalAlignment(xaml::VerticalAlignment::Center);
        state->telRightText.Margin(xaml::Thickness{6.0, 0.0, 0.0, 0.0});
        controls::Grid::SetColumn(state->telRightText, 2);
        state->telemetryBar.Children().Append(state->telRightText);
    }

    controls::Grid::SetRow(state->rightHeader, 0);
    controls::Grid::SetRow(state->rightHeaderLine, 1);
    controls::Grid::SetRow(state->paperStage, 2);
    controls::Grid::SetRow(state->rightFooterLine, 3);
    controls::Grid::SetRow(state->telemetryBar, 4);
    state->rightPane.Children().Append(state->rightHeader);
    state->rightPane.Children().Append(state->rightHeaderLine);
    state->rightPane.Children().Append(state->paperStage);
    state->rightPane.Children().Append(state->rightFooterLine);
    state->rightPane.Children().Append(state->telemetryBar);

    // --- CURVE INTERACTION ---
    state->curveStage.SizeChanged([state](auto const&, xaml::SizeChangedEventArgs const& e) {
        auto sz = e.NewSize();
        if (sz.Width > 16.0 && sz.Height > 16.0) {
            state->curveViewW = static_cast<double>(sz.Width);
            state->curveViewH = static_cast<double>(sz.Height);
            state->RenderCurve();
        }
    });
    state->curveStage.PointerEntered([state](auto const&, auto const&) {
        state->hoveringCurve = true;
        state->RenderCurve();
    });
    state->curveStage.PointerExited([state](auto const&, auto const&) {
        state->hoveringCurve = false;
        state->RenderCurve();
    });
    state->curveStage.PointerPressed([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        auto pt = e.GetCurrentPoint(state->curveStage);
        if (!pt.Properties().IsLeftButtonPressed()) return;
        state->draggingCurve = true;
        state->curvePointerId = e.Pointer().PointerId();
        state->curveStage.CapturePointer(e.Pointer());
        auto pos = pt.Position();
        double g = state->GammaFromCurvePoint(static_cast<double>(pos.X), static_cast<double>(pos.Y));
        state->SetGammaInteractive(g, false, pt.Timestamp());
        e.Handled(true);
    });
    state->curveStage.PointerMoved([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (!state->draggingCurve || e.Pointer().PointerId() != state->curvePointerId) return;
        auto pt = e.GetCurrentPoint(state->curveStage);
        auto pos = pt.Position();
        double g = state->GammaFromCurvePoint(static_cast<double>(pos.X), static_cast<double>(pos.Y));
        state->SetGammaInteractive(g, false, pt.Timestamp());
        e.Handled(true);
    });
    auto finishCurveDrag = [state](xaml::Input::PointerRoutedEventArgs const& e) {
        if (!state->draggingCurve || e.Pointer().PointerId() != state->curvePointerId) return;
        auto pt = e.GetCurrentPoint(state->curveStage);
        auto pos = pt.Position();
        state->draggingCurve = false;
        state->curveStage.ReleasePointerCapture(e.Pointer());
        double g = state->GammaFromCurvePoint(static_cast<double>(pos.X), static_cast<double>(pos.Y));
        state->SetGammaInteractive(g, true, pt.Timestamp());
        e.Handled(true);
    };
    state->curveStage.PointerReleased([finishCurveDrag](auto const&, xaml::Input::PointerRoutedEventArgs const& e) { finishCurveDrag(e); });
    state->curveStage.PointerCanceled([finishCurveDrag](auto const&, xaml::Input::PointerRoutedEventArgs const& e) { finishCurveDrag(e); });
    state->curveStage.PointerCaptureLost([finishCurveDrag](auto const&, xaml::Input::PointerRoutedEventArgs const& e) { finishCurveDrag(e); });
    state->curveStage.PointerWheelChanged([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        auto pt = e.GetCurrentPoint(state->curveStage);
        int32_t delta = pt.Properties().MouseWheelDelta();
        if (delta == 0) return;
        double step = delta > 0 ? -0.05 : 0.05;
        state->SetGammaInteractive(state->gamma + step, true, pt.Timestamp());
        e.Handled(true);
    });

    // --- PAPER STYLUS + MOUSE DRAWING INTERACTION ---
    auto isPenPointer = [](xaml::Input::PointerRoutedEventArgs const& e) -> bool {
#if BERN_WINUI
        return e.Pointer().PointerDeviceType() == winrt::Microsoft::UI::Input::PointerDeviceType::Pen;
#else
        return e.Pointer().PointerDeviceType() == winrt::Windows::Devices::Input::PointerDeviceType::Pen;
#endif
    };

    state->paperStage.SizeChanged([state](auto const&, xaml::SizeChangedEventArgs const& e) {
        auto sz = e.NewSize();
        if (sz.Width > 16.0 && sz.Height > 16.0) {
            state->paperViewW = static_cast<double>(sz.Width);
            state->paperViewH = static_cast<double>(sz.Height);
            state->RenderPaper();
        }
    });
    state->paperStage.PointerPressed([state, isPenPointer](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        auto pt = e.GetCurrentPoint(state->paperStage);
        auto pprops = pt.Properties();
        if (!pprops.IsLeftButtonPressed() && !isPenPointer(e)) return;
        auto pos = pt.Position();
        double x = static_cast<double>(pos.X);
        double y = static_cast<double>(pos.Y);
        uint64_t ts = pt.Timestamp();
        bool pen = isPenPointer(e);

        double raw = 0.18;
        double tiltDeg = 0.0;
        if (pen) {
            raw = PressureLabState::Clamp(static_cast<double>(pprops.Pressure()), 0.01, 1.0);
            double tx = static_cast<double>(pprops.XTilt());
            double ty = static_cast<double>(pprops.YTilt());
            tiltDeg = PressureLabState::Clamp(std::hypot(tx, ty), 0.0, 90.0);
        } else if (!state->pressureEnabled && !state->simulatePressure) {
            raw = 1.0;
        } else {
            state->simSmoothPressure = 0.16;
            raw = 0.18;
        }

        double mapped = PressureLabState::MapPressure(raw, state->gamma, state->pressureEnabled);
        double nx = PressureLabState::Clamp(x / (std::max)(1.0, state->paperViewW), 0.0, 1.0);
        double ny = PressureLabState::Clamp(y / (std::max)(1.0, state->paperViewH), 0.0, 1.0);

        PressureLabState::Stroke s;
        s.nib = state->selectedNib;
        s.isDemo = false;
        s.points.push_back(PressureLabState::StrokePoint{nx, ny, raw, tiltDeg});
        state->strokes.push_back(std::move(s));
        state->activeStrokeIdx = static_cast<int32_t>(state->strokes.size() - 1);
        state->paperPointerId = e.Pointer().PointerId();
        state->strokeStartUs = ts;
        state->lastPointUs = ts;
        state->lastPaperX = x;
        state->lastPaperY = y;
        state->peakRaw = raw;
        state->peakTiltDeg = tiltDeg;

        state->paperStage.CapturePointer(e.Pointer());
        state->hasLiveTracking = true;
        state->liveRaw = raw;
        state->liveMapped = mapped;
        state->UpdateTelemetry(raw, tiltDeg);
        state->EmitDiag("DOWN", x, y, raw, mapped, tiltDeg);
        state->RenderCurve();
        state->RenderPaper();
        e.Handled(true);
    });

    state->paperStage.PointerMoved([state, isPenPointer](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->activeStrokeIdx < 0 || e.Pointer().PointerId() != state->paperPointerId) return;
        size_t idx = static_cast<size_t>(state->activeStrokeIdx);
        if (idx >= state->strokes.size()) return;
        auto pt = e.GetCurrentPoint(state->paperStage);
        auto pos = pt.Position();
        double x = static_cast<double>(pos.X);
        double y = static_cast<double>(pos.Y);
        double dist = std::hypot(x - state->lastPaperX, y - state->lastPaperY);
        if (dist < 1.2) return;

        uint64_t ts = pt.Timestamp();
        double dtMs = (ts > state->lastPointUs) ? static_cast<double>(ts - state->lastPointUs) / 1000.0 : 8.0;
        auto pprops = pt.Properties();
        bool pen = isPenPointer(e);

        double raw = 1.0;
        double tiltDeg = 0.0;
        if (pen) {
            raw = PressureLabState::Clamp(static_cast<double>(pprops.Pressure()), 0.01, 1.0);
            tiltDeg = PressureLabState::Clamp(std::hypot(static_cast<double>(pprops.XTilt()), static_cast<double>(pprops.YTilt())), 0.0, 90.0);
        } else if (!state->pressureEnabled && !state->simulatePressure) {
            raw = 1.0;
        } else {
            double speed = dist / (std::max)(8.0, dtMs);
            double elapsedMs = (ts > state->strokeStartUs) ? static_cast<double>(ts - state->strokeStartUs) / 1000.0 : 16.0;
            double rampIn = (std::min)(1.0, elapsedMs / 110.0);
            double k = state->simulatePressure ? 1.55 : 1.05;
            double speedFactor = std::exp(-speed * k);
            double target = PressureLabState::Clamp((0.18 + 0.78 * speedFactor) * (0.35 + 0.65 * rampIn), 0.08, 0.96);
            state->simSmoothPressure = state->simSmoothPressure * 0.65 + target * 0.35;
            raw = state->simSmoothPressure;
        }

        double mapped = PressureLabState::MapPressure(raw, state->gamma, state->pressureEnabled);
        double nx = PressureLabState::Clamp(x / (std::max)(1.0, state->paperViewW), 0.0, 1.0);
        double ny = PressureLabState::Clamp(y / (std::max)(1.0, state->paperViewH), 0.0, 1.0);
        state->strokes[idx].points.push_back(PressureLabState::StrokePoint{nx, ny, raw, tiltDeg});
        if (raw > state->peakRaw) {
            state->peakRaw = raw;
            state->peakTiltDeg = tiltDeg;
        }
        state->lastPaperX = x;
        state->lastPaperY = y;
        state->lastPointUs = ts;

        state->hasLiveTracking = true;
        state->liveRaw = raw;
        state->liveMapped = mapped;
        state->UpdateTelemetry(raw, tiltDeg);
        state->RenderCurve();
        state->RenderPaper();
        e.Handled(true);
    });

    auto finishPaperStroke = [state](xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->activeStrokeIdx < 0 || e.Pointer().PointerId() != state->paperPointerId) return;
        auto pt = e.GetCurrentPoint(state->paperStage);
        auto pos = pt.Position();
        double peakMapped = PressureLabState::MapPressure(state->peakRaw, state->gamma, state->pressureEnabled);
        state->EmitDiag("UP", static_cast<double>(pos.X), static_cast<double>(pos.Y), state->peakRaw, peakMapped, state->peakTiltDeg);
        state->activeStrokeIdx = -1;
        state->paperStage.ReleasePointerCapture(e.Pointer());
        state->hasLiveTracking = false;
        state->UpdateTelemetry(state->peakRaw, state->peakTiltDeg);
        state->RenderCurve();
        e.Handled(true);
    };
    state->paperStage.PointerReleased([finishPaperStroke](auto const&, xaml::Input::PointerRoutedEventArgs const& e) { finishPaperStroke(e); });
    state->paperStage.PointerCanceled([finishPaperStroke](auto const&, xaml::Input::PointerRoutedEventArgs const& e) { finishPaperStroke(e); });
    state->paperStage.PointerCaptureLost([finishPaperStroke](auto const&, xaml::Input::PointerRoutedEventArgs const& e) { finishPaperStroke(e); });

    // --- REACTIVE PROPS & THEME SYNC ---
    state->outerBorder.ActualThemeChanged([state, theme](xaml::FrameworkElement const& el, auto const&) {
        auto act = el.ActualTheme();
        bool dark = (act == xaml::ElementTheme::Default)
            ? theme.is_dark()
            : (act == xaml::ElementTheme::Dark);
        PressureLabPalette nextPal = PressureLabPalette::FromTheme(theme, dark);
        if (!state->chromeInitialized || nextPal != state->pal) {
            state->chromeInitialized = true;
            state->pal = nextPal;
            state->ApplyChromeTheme();
            state->RenderCurve();
        }
    });

    Reactive::Run([state, props, theme]() mutable {
        bool firstSync = !state->chromeInitialized;
        bool pEnabled = props.pressure_enabled();
        bool simP = props.simulate_pressure();
        double incomingGamma = PressureLabState::SnapGamma(props.curve_gamma());
        bool themeDark = theme.is_dark();
        auto act = state->outerBorder.ActualTheme();
        bool dark = (act == xaml::ElementTheme::Default)
            ? themeDark
            : (act == xaml::ElementTheme::Dark);

        auto tCurve  = props.title_curve();
        auto tPencil = props.brush_pencil();
        auto tCel    = props.brush_cel();
        auto tInk    = props.brush_ink();
        auto tRedraw = props.btn_redraw();
        auto tClear  = props.btn_clear();
        auto tPLight = props.preset_light();
        auto tPLin   = props.preset_linear();
        auto tPHeavy = props.preset_heavy();
        auto tPHard  = props.preset_hard();
        auto tRaw    = props.lbl_raw();
        auto tMapped = props.lbl_mapped();
        auto tWidth  = props.lbl_width();
        auto tTilt   = props.lbl_tilt();

        bool chromeDirty = firstSync;
        bool curveDirty = firstSync;
        bool paperDirty = firstSync;
        bool telemetryDirty = firstSync;

        if (state->pressureEnabled != pEnabled) {
            state->pressureEnabled = pEnabled;
            chromeDirty = true;
            curveDirty = true;
            paperDirty = true;
            telemetryDirty = true;
        }
        state->simulatePressure = simP;

        PressureLabPalette nextPal = PressureLabPalette::FromTheme(theme, dark);
        if (nextPal != state->pal) {
            state->pal = nextPal;
            chromeDirty = true;
            curveDirty = true;
        }
        state->chromeInitialized = true;

        if (!state->draggingCurve && std::fabs(incomingGamma - state->gamma) > 1e-4) {
            state->gamma = incomingGamma;
            state->lastDispatchedGamma = incomingGamma;
            chromeDirty = true;
            curveDirty = true;
            paperDirty = true;
            telemetryDirty = true;
        }

        state->titleCurveText.Text(tCurve);
        state->nibLabels[0].Text(tPencil);
        state->nibLabels[1].Text(tCel);
        state->nibLabels[2].Text(tInk);
        state->redrawBtnText.Text(tRedraw);
        state->clearBtnText.Text(tClear);
        state->presetLabels[0].Text(tPLight);
        state->presetLabels[1].Text(tPLin);
        state->presetLabels[2].Text(tPHeavy);
        state->presetLabels[3].Text(tPHard);
        if (state->lblRawText != tRaw || state->lblMappedText != tMapped ||
            state->lblWidthText != tWidth || state->lblTiltText != tTilt) {
            state->lblRawText = tRaw;
            state->lblMappedText = tMapped;
            state->lblWidthText = tWidth;
            state->lblTiltText = tTilt;
            telemetryDirty = true;
        }

        if (chromeDirty) state->ApplyChromeTheme();
        if (telemetryDirty) state->UpdateTelemetry(state->lastTelRaw, state->lastTelTilt);
        if (curveDirty) state->RenderCurve();
        if (paperDirty) state->RenderPaper();
    });

    return state->outerBorder;
}
