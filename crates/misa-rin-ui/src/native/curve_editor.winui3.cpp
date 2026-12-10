// Co-located WinUI 3 (`BERN_WINUI == 1`) / XAML Islands (`BERN_WINUI == 0`) native
// interactive Natural Cubic Spline Brush Curve Editor (`id: curve_editor`).
// Compiled inside `namespace bern::winui::native_curve_editor`
// (and `bern::islands::native_curve_editor`); do NOT add `#include <...>` directives here.

extern "C" {
int32_t misarin_bridge_set_brush_curve(
    uint8_t const* channel_ptr,
    size_t channel_len,
    uint8_t const* curve_ptr,
    size_t curve_len
);
}

struct CurveEditorState : std::enable_shared_from_this<CurveEditorState> {
    static constexpr double kDefaultHeight = 180.0;
    static constexpr double kPlotPad = 12.0;
    static constexpr double kHitRadius = 11.0;
    static constexpr double kMinXGap = 0.008;
    static constexpr double kEndpointSnapEps = 0.015;
    static constexpr size_t kMinPoints = 2;
    static constexpr size_t kMaxPoints = 16;
    static constexpr uint64_t kThrottleUs = 33000ULL;
    static constexpr uint64_t kDoubleClickUs = 340000ULL;
    static constexpr double kDoubleClickMaxDist = 12.0;

    struct ControlPoint {
        double x = 0.0;
        double y = 0.0;
        bool corner = false;
    };

    struct SamplePoint {
        double x = 0.0;
        double y = 0.0;
    };

    controls::Grid root;
    controls::Image curveImage;
    controls::Border coordBadge;
    controls::TextBlock coordText;
    media::Imaging::WriteableBitmap bitmap{nullptr};
    int32_t bmpW = 0;
    int32_t bmpH = 0;

    double viewW = 280.0;
    double viewH = kDefaultHeight;
    bool isDark = true;
    double darkBrightness = 0.50;

    std::string channel;
    std::string lastSyncedCurve;
    std::string lastDispatchedCurve;
    std::vector<ControlPoint> points;

    int32_t selectedIndex = -1;
    int32_t hoverIndex = -1;
    int32_t draggingIndex = -1;
    uint32_t activePointerId = 0;

    uint64_t lastDispatchUs = 0;
    uint64_t lastTapUs = 0;
    double lastTapX = 0.0;
    double lastTapY = 0.0;
    int32_t lastTapIndex = -1;

    std::function<void()> onCommitted;

    CurveEditorState() {
        points = DefaultPoints();
    }

    static double Clamp01(double v) {
        if (!std::isfinite(v)) return 0.0;
        return (std::clamp)(v, 0.0, 1.0);
    }

    static std::vector<ControlPoint> DefaultPoints() {
        return std::vector<ControlPoint>{
            ControlPoint{0.0, 0.0, false},
            ControlPoint{1.0, 1.0, false},
        };
    }

    static std::string TrimAscii(std::string const& s) {
        size_t b = 0;
        while (b < s.size() && (s[b] == ' ' || s[b] == '\t' || s[b] == '\r' || s[b] == '\n')) ++b;
        size_t e = s.size();
        while (e > b && (s[e - 1] == ' ' || s[e - 1] == '\t' || s[e - 1] == '\r' || s[e - 1] == '\n')) --e;
        return s.substr(b, e - b);
    }

    // Locale-independent pure-ASCII floating-point parser (immune to comma decimal locales).
    static bool ParseAsciiDouble(std::string const& token, double& out) {
        if (token.empty()) return false;
        size_t i = 0;
        bool neg = false;
        if (token[i] == '+' || token[i] == '-') {
            neg = (token[i] == '-');
            ++i;
        }
        double whole = 0.0;
        double frac = 0.0;
        double fracScale = 0.1;
        bool hasDigit = false;
        bool seenDot = false;
        while (i < token.size()) {
            char c = token[i];
            if (c >= '0' && c <= '9') {
                hasDigit = true;
                int d = c - '0';
                if (!seenDot) {
                    whole = whole * 10.0 + static_cast<double>(d);
                } else {
                    frac += static_cast<double>(d) * fracScale;
                    fracScale *= 0.1;
                }
                ++i;
            } else if (c == '.' && !seenDot) {
                seenDot = true;
                ++i;
            } else if (c == 'e' || c == 'E') {
                ++i;
                bool expNeg = false;
                if (i < token.size() && (token[i] == '+' || token[i] == '-')) {
                    expNeg = (token[i] == '-');
                    ++i;
                }
                int expVal = 0;
                bool hasExpDigit = false;
                while (i < token.size() && token[i] >= '0' && token[i] <= '9') {
                    hasExpDigit = true;
                    if (expVal < 300) expVal = expVal * 10 + (token[i] - '0');
                    ++i;
                }
                if (!hasExpDigit || i != token.size()) return false;
                double val = (whole + frac) * std::pow(10.0, expNeg ? -expVal : expVal);
                if (!hasDigit || !std::isfinite(val)) return false;
                out = neg ? -val : val;
                return true;
            } else {
                return false;
            }
        }
        if (!hasDigit) return false;
        double val = neg ? -(whole + frac) : (whole + frac);
        if (!std::isfinite(val)) return false;
        out = val;
        return true;
    }

    static void SortPointsByX(std::vector<ControlPoint>& pts) {
        for (size_t i = 1; i < pts.size(); ++i) {
            ControlPoint key = pts[i];
            size_t j = i;
            while (j > 0 && pts[j - 1].x > key.x) {
                pts[j] = pts[j - 1];
                --j;
            }
            pts[j] = key;
        }
    }

    static std::vector<ControlPoint> ParseCurve(std::string const& raw) {
        std::vector<ControlPoint> pts;
        size_t pos = 0;
        while (pos < raw.size()) {
            size_t next = raw.find(';', pos);
            std::string seg = (next == std::string::npos)
                ? raw.substr(pos)
                : raw.substr(pos, next - pos);
            pos = (next == std::string::npos) ? raw.size() : (next + 1);

            std::string token = TrimAscii(seg);
            if (token.empty()) continue;
            bool corner = false;
            if (!token.empty() && token.back() == '@') {
                corner = true;
                token.pop_back();
                token = TrimAscii(token);
            }
            size_t comma = token.find(',');
            if (comma == std::string::npos) continue;
            double x = 0.0, y = 0.0;
            if (!ParseAsciiDouble(TrimAscii(token.substr(0, comma)), x)) continue;
            if (!ParseAsciiDouble(TrimAscii(token.substr(comma + 1)), y)) continue;
            pts.push_back(ControlPoint{Clamp01(x), Clamp01(y), corner});
        }

        if (pts.size() < kMinPoints) {
            return DefaultPoints();
        }
        SortPointsByX(pts);
        if (pts.size() > kMaxPoints) {
            ControlPoint last = pts.back();
            pts.resize(kMaxPoints - 1);
            pts.push_back(last);
        }
        for (size_t i = 1; i < pts.size(); ++i) {
            if (pts[i].x <= pts[i - 1].x + 1e-5) {
                pts[i].x = (std::min)(1.0, pts[i - 1].x + 1e-4);
            }
        }
        return pts;
    }

    static void AppendFixed3(std::string& out, double v) {
        int32_t m = static_cast<int32_t>(std::lround(Clamp01(v) * 1000.0));
        if (m < 0) m = 0;
        if (m > 1000) m = 1000;
        int32_t whole = m / 1000;
        int32_t frac = m % 1000;
        out.push_back(static_cast<char>('0' + whole));
        out.push_back('.');
        out.push_back(static_cast<char>('0' + (frac / 100) % 10));
        out.push_back(static_cast<char>('0' + (frac / 10) % 10));
        out.push_back(static_cast<char>('0' + frac % 10));
    }

    static void AppendFixed2(std::string& out, double v) {
        int32_t c = static_cast<int32_t>(std::lround(Clamp01(v) * 100.0));
        if (c < 0) c = 0;
        if (c > 100) c = 100;
        int32_t whole = c / 100;
        int32_t frac = c % 100;
        out.push_back(static_cast<char>('0' + whole));
        out.push_back('.');
        out.push_back(static_cast<char>('0' + (frac / 10) % 10));
        out.push_back(static_cast<char>('0' + frac % 10));
    }

    static std::string SerializeCurve(std::vector<ControlPoint> pts) {
        if (pts.size() < kMinPoints) {
            pts = DefaultPoints();
        }
        SortPointsByX(pts);
        std::string out;
        out.reserve(pts.size() * 14);
        for (auto const& p : pts) {
            AppendFixed3(out, p.x);
            out.push_back(',');
            AppendFixed3(out, p.y);
            if (p.corner) out.push_back('@');
            out.push_back(';');
        }
        return out;
    }

    static std::vector<double> ComputeSecondDerivatives(std::vector<ControlPoint> const& seg) {
        size_t m = seg.size();
        std::vector<double> mVals(m, 0.0);
        if (m <= 2) return mVals;

        std::vector<double> h(m - 1, 0.0);
        for (size_t i = 0; i + 1 < m; ++i) {
            h[i] = (std::max)(seg[i + 1].x - seg[i].x, 1e-6);
        }

        size_t k = m - 2;
        std::vector<double> lower(k, 0.0);
        std::vector<double> diag(k, 0.0);
        std::vector<double> upper(k, 0.0);
        std::vector<double> rhs(k, 0.0);

        for (size_t i = 0; i < k; ++i) {
            size_t idx = i + 1;
            double hPrev = h[idx - 1];
            double hNext = h[idx];
            lower[i] = hPrev;
            diag[i] = 2.0 * (hPrev + hNext);
            upper[i] = hNext;
            double slopeNext = (seg[idx + 1].y - seg[idx].y) / hNext;
            double slopePrev = (seg[idx].y - seg[idx - 1].y) / hPrev;
            rhs[i] = 6.0 * (slopeNext - slopePrev);
        }

        for (size_t i = 1; i < k; ++i) {
            double factor = lower[i] / (std::max)(diag[i - 1], 1e-12);
            diag[i] -= factor * upper[i - 1];
            rhs[i] -= factor * rhs[i - 1];
        }

        mVals[k] = rhs[k - 1] / (std::max)(diag[k - 1], 1e-12);
        for (size_t rev = k; rev >= 2; --rev) {
            size_t i = rev - 2;
            mVals[i + 1] = (rhs[i] - upper[i] * mVals[i + 2]) / (std::max)(diag[i], 1e-12);
        }
        return mVals;
    }

    static std::vector<SamplePoint> SampleCurve(std::vector<ControlPoint> pts, int totalSegments = 112) {
        if (pts.size() < kMinPoints) {
            pts = DefaultPoints();
        }
        SortPointsByX(pts);

        std::vector<SamplePoint> out;
        out.reserve(static_cast<size_t>(totalSegments) + pts.size() + 4);
        if (pts.front().x > 1e-6) {
            out.push_back(SamplePoint{0.0, Clamp01(pts.front().y)});
        }

        size_t segStart = 0;
        while (segStart + 1 < pts.size()) {
            size_t segEnd = segStart + 1;
            while (segEnd + 1 < pts.size() && !pts[segEnd].corner) {
                ++segEnd;
            }
            std::vector<ControlPoint> seg(pts.begin() + static_cast<ptrdiff_t>(segStart),
                                          pts.begin() + static_cast<ptrdiff_t>(segEnd + 1));
            auto mVals = ComputeSecondDerivatives(seg);

            for (size_t i = 0; i + 1 < seg.size(); ++i) {
                auto const& p0 = seg[i];
                auto const& p1 = seg[i + 1];
                double h = (std::max)(p1.x - p0.x, 1e-6);
                int steps = (std::max)(2, static_cast<int>(std::lround(h * static_cast<double>(totalSegments))));
                int startStep = out.empty() ? 0 : 1;
                for (int s = startStep; s <= steps; ++s) {
                    double t = static_cast<double>(s) / static_cast<double>(steps);
                    double x = p0.x + h * t;
                    double y = 0.0;
                    if (seg.size() == 2) {
                        y = p0.y + (p1.y - p0.y) * t;
                    } else {
                        double dx = x - p0.x;
                        double u = p1.x - x;
                        double m0 = mVals[i];
                        double m1 = mVals[i + 1];
                        y = (m0 * u * u * u + m1 * dx * dx * dx) / (6.0 * h)
                          + (p0.y / h - m0 * h / 6.0) * u
                          + (p1.y / h - m1 * h / 6.0) * dx;
                    }
                    out.push_back(SamplePoint{Clamp01(x), Clamp01(y)});
                }
            }
            segStart = segEnd;
        }

        if (pts.back().x < 1.0 - 1e-6) {
            out.push_back(SamplePoint{1.0, Clamp01(pts.back().y)});
        }
        return out;
    }

    static double EvalSamplesY(std::vector<SamplePoint> const& samples, double nx) {
        if (samples.empty()) return nx;
        if (nx <= samples.front().x) return samples.front().y;
        if (nx >= samples.back().x) return samples.back().y;
        size_t lo = 0;
        size_t hi = samples.size() - 1;
        while (lo + 1 < hi) {
            size_t mid = (lo + hi) >> 1;
            if (samples[mid].x <= nx) lo = mid;
            else hi = mid;
        }
        double denom = (std::max)(samples[hi].x - samples[lo].x, 1e-6);
        double t = Clamp01((nx - samples[lo].x) / denom);
        return samples[lo].y + (samples[hi].y - samples[lo].y) * t;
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
        double outR = r * sa + dr * inv;
        double outG = g * sa + dg * inv;
        double outB = b * sa + db * inv;
        double outA = sa + da * inv;
        dst[off + 0] = static_cast<uint8_t>((std::clamp)(std::lround(outB * 255.0), 0L, 255L));
        dst[off + 1] = static_cast<uint8_t>((std::clamp)(std::lround(outG * 255.0), 0L, 255L));
        dst[off + 2] = static_cast<uint8_t>((std::clamp)(std::lround(outR * 255.0), 0L, 255L));
        dst[off + 3] = static_cast<uint8_t>((std::clamp)(std::lround(outA * 255.0), 0L, 255L));
    }

    static double RoundedRectSdf(double px, double py, double x0, double y0, double x1, double y1, double radius) {
        double cx = (x0 + x1) * 0.5;
        double cy = (y0 + y1) * 0.5;
        double hx = (std::max)(0.0, (x1 - x0) * 0.5 - radius);
        double hy = (std::max)(0.0, (y1 - y0) * 0.5 - radius);
        double qx = std::fabs(px - cx) - hx;
        double qy = std::fabs(py - cy) - hy;
        double outD = std::hypot((std::max)(qx, 0.0), (std::max)(qy, 0.0));
        double inD = (std::min)((std::max)(qx, qy), 0.0);
        return outD + inD - radius;
    }

    static void DrawSegmentAA(uint8_t* dst, int32_t w, int32_t h,
                              double x0, double y0, double x1, double y1,
                              double halfWidth, double r, double g, double b, double a) {
        double pad = halfWidth + 1.5;
        int32_t minX = (std::max)(0, static_cast<int32_t>(std::floor((std::min)(x0, x1) - pad)));
        int32_t maxX = (std::min)(w - 1, static_cast<int32_t>(std::ceil((std::max)(x0, x1) + pad)));
        int32_t minY = (std::max)(0, static_cast<int32_t>(std::floor((std::min)(y0, y1) - pad)));
        int32_t maxY = (std::min)(h - 1, static_cast<int32_t>(std::ceil((std::max)(y0, y1) + pad)));
        double vx = x1 - x0;
        double vy = y1 - y0;
        double len2 = vx * vx + vy * vy;
        for (int32_t y = minY; y <= maxY; ++y) {
            double py = static_cast<double>(y) + 0.5;
            for (int32_t x = minX; x <= maxX; ++x) {
                double px = static_cast<double>(x) + 0.5;
                double t = (len2 > 1e-9) ? (std::clamp)(((px - x0) * vx + (py - y0) * vy) / len2, 0.0, 1.0) : 0.0;
                double dist = std::hypot(px - (x0 + vx * t), py - (y0 + vy * t));
                double cov = (std::clamp)(halfWidth + 0.5 - dist, 0.0, 1.0);
                if (cov > 0.0) {
                    BlendPixelPremul(dst, w, h, x, y, r, g, b, a * cov);
                }
            }
        }
    }

    static void DrawDiscAA(uint8_t* dst, int32_t w, int32_t h,
                           double cx, double cy, double radius,
                           double r, double g, double b, double a) {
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
                    BlendPixelPremul(dst, w, h, x, y, r, g, b, a * cov);
                }
            }
        }
    }

    static void DrawRingAA(uint8_t* dst, int32_t w, int32_t h,
                           double cx, double cy, double radius, double halfStroke,
                           double r, double g, double b, double a) {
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
                    BlendPixelPremul(dst, w, h, x, y, r, g, b, a * cov);
                }
            }
        }
    }

    static void DrawDiamondAA(uint8_t* dst, int32_t w, int32_t h,
                              double cx, double cy, double radius,
                              double fillR, double fillG, double fillB,
                              double strokeOuterHalf, double strokeInnerHalf) {
        double ext = radius + strokeOuterHalf + 2.0;
        int32_t minX = (std::max)(0, static_cast<int32_t>(std::floor(cx - ext)));
        int32_t maxX = (std::min)(w - 1, static_cast<int32_t>(std::ceil(cx + ext)));
        int32_t minY = (std::max)(0, static_cast<int32_t>(std::floor(cy - ext)));
        int32_t maxY = (std::min)(h - 1, static_cast<int32_t>(std::ceil(cy + ext)));
        constexpr double kInvSqrt2 = 0.7071067811865475;
        for (int32_t y = minY; y <= maxY; ++y) {
            double dy = std::fabs((static_cast<double>(y) + 0.5) - cy);
            for (int32_t x = minX; x <= maxX; ++x) {
                double dx = std::fabs((static_cast<double>(x) + 0.5) - cx);
                double sdf = (dx + dy - radius) * kInvSqrt2;
                double fillCov = (std::clamp)(0.5 - sdf, 0.0, 1.0);
                if (fillCov > 0.0) {
                    BlendPixelPremul(dst, w, h, x, y, fillR, fillG, fillB, fillCov);
                }
                double outerCov = (std::clamp)(strokeOuterHalf + 0.5 - std::fabs(sdf), 0.0, 1.0);
                if (outerCov > 0.0) {
                    BlendPixelPremul(dst, w, h, x, y, 0.05, 0.05, 0.08, 0.85 * outerCov);
                }
                double innerCov = (std::clamp)(strokeInnerHalf + 0.5 - std::fabs(sdf), 0.0, 1.0);
                if (innerCov > 0.0) {
                    BlendPixelPremul(dst, w, h, x, y, 1.0, 1.0, 1.0, 0.96 * innerCov);
                }
            }
        }
    }

    double PlotLeft() const { return kPlotPad; }
    double PlotTop() const { return kPlotPad; }
    double PlotW() const { return (std::max)(16.0, viewW - kPlotPad * 2.0); }
    double PlotH() const { return (std::max)(16.0, viewH - kPlotPad * 2.0); }

    void NormToView(ControlPoint const& cp, double& vx, double& vy) const {
        vx = PlotLeft() + cp.x * PlotW();
        vy = PlotTop() + (1.0 - cp.y) * PlotH();
    }

    void ViewToNorm(double vx, double vy, double& nx, double& ny) const {
        nx = Clamp01((vx - PlotLeft()) / PlotW());
        ny = Clamp01(1.0 - (vy - PlotTop()) / PlotH());
    }

    int32_t HitTestPoint(double vx, double vy) const {
        int32_t best = -1;
        double bestD = kHitRadius;
        for (size_t i = 0; i < points.size(); ++i) {
            double px = 0.0, py = 0.0;
            NormToView(points[i], px, py);
            double d = std::hypot(vx - px, vy - py);
            if (d <= bestD) {
                bestD = d;
                best = static_cast<int32_t>(i);
            }
        }
        return best;
    }

    void DispatchToCore(bool force, uint64_t nowUs) {
        std::string serialized = SerializeCurve(points);
        if (!force) {
            if (serialized == lastDispatchedCurve) return;
            if (nowUs > lastDispatchUs && (nowUs - lastDispatchUs) < kThrottleUs) return;
        }
        lastDispatchedCurve = serialized;
        lastSyncedCurve = serialized;
        lastDispatchUs = nowUs;

        uint8_t const* chPtr = channel.empty() ? nullptr : reinterpret_cast<uint8_t const*>(channel.data());
        uint8_t const* cvPtr = serialized.empty() ? nullptr : reinterpret_cast<uint8_t const*>(serialized.data());
        misarin_bridge_set_brush_curve(chPtr, channel.size(), cvPtr, serialized.size());
        if (onCommitted) {
            onCommitted();
        }
    }

    void UpdateCoordBadge() {
        if (draggingIndex < 0 || static_cast<size_t>(draggingIndex) >= points.size()) {
            coordBadge.Visibility(xaml::Visibility::Collapsed);
            return;
        }
        auto const& cp = points[static_cast<size_t>(draggingIndex)];
        std::string label;
        label.reserve(16);
        AppendFixed2(label, cp.x);
        label += ", ";
        AppendFixed2(label, cp.y);
        if (cp.corner) label += " @";

        coordText.Text(winrt::to_hstring(label));
        coordText.Foreground(media::SolidColorBrush(
            isDark ? winrt::Windows::UI::Color{245, 242, 244, 248}
                   : winrt::Windows::UI::Color{235, 24, 26, 30}
        ));
        coordBadge.Background(media::SolidColorBrush(
            isDark ? winrt::Windows::UI::Color{214, 20, 22, 30}
                   : winrt::Windows::UI::Color{226, 255, 255, 255}
        ));
        coordBadge.BorderBrush(media::SolidColorBrush(
            isDark ? winrt::Windows::UI::Color{44, 255, 255, 255}
                   : winrt::Windows::UI::Color{32, 0, 0, 0}
        ));

        bool avoidTopLeft = (cp.x < 0.42 && cp.y > 0.62);
        if (avoidTopLeft) {
            coordBadge.HorizontalAlignment(xaml::HorizontalAlignment::Right);
            coordBadge.VerticalAlignment(xaml::VerticalAlignment::Bottom);
            coordBadge.Margin(xaml::Thickness{0.0, 0.0, kPlotPad + 6.0, kPlotPad + 6.0});
        } else {
            coordBadge.HorizontalAlignment(xaml::HorizontalAlignment::Left);
            coordBadge.VerticalAlignment(xaml::VerticalAlignment::Top);
            coordBadge.Margin(xaml::Thickness{kPlotPad + 6.0, kPlotPad + 6.0, 0.0, 0.0});
        }
        coordBadge.Visibility(xaml::Visibility::Visible);
    }

    void Render() {
        double wDip = (std::max)(48.0, viewW);
        double hDip = (std::max)(48.0, viewH);
        constexpr double kScale = 2.0;
        int32_t targetW = (std::clamp)(static_cast<int32_t>(std::lround(wDip * kScale)), 96, 1280);
        int32_t targetH = (std::clamp)(static_cast<int32_t>(std::lround(hDip * kScale)), 96, 960);

        if (!bitmap || bmpW != targetW || bmpH != targetH) {
            bmpW = targetW;
            bmpH = targetH;
            bitmap = media::Imaging::WriteableBitmap(bmpW, bmpH);
            curveImage.Source(bitmap);
        }

        auto buf = bitmap.PixelBuffer();
        uint8_t* dst = buf.data();
        if (!dst || buf.Length() < static_cast<uint32_t>(bmpW * bmpH * 4)) return;
        std::memset(dst, 0, static_cast<size_t>(bmpW) * static_cast<size_t>(bmpH) * 4);

        double sx = static_cast<double>(bmpW) / wDip;
        double sy = static_cast<double>(bmpH) / hDip;
        double scale = (sx + sy) * 0.5;

        // 1. Darkroom / light rounded card background + border
        double bgR = 0.945, bgG = 0.950, bgB = 0.965;
        if (isDark) {
            double b = Clamp01(darkBrightness);
            constexpr double knots[5] = {0.0, 0.25, 0.50, 0.80, 1.0};
            constexpr double anchors[5] = {24.0, 32.0, 42.0, 52.0, 62.0};
            int i0 = (b <= knots[1]) ? 0 : (b <= knots[2]) ? 1 : (b <= knots[3]) ? 2 : 3;
            double t = Clamp01((b - knots[i0]) / (knots[i0 + 1] - knots[i0]));
            double v = (anchors[i0] + (anchors[i0 + 1] - anchors[i0]) * t) / 255.0;
            bgR = v;
            bgG = v;
            bgB = (std::min)(1.0, v + 0.012);
        }
        double borderRgb = isDark ? 1.0 : 0.0;
        double borderA = isDark ? 0.11 : 0.12;
        double cardRad = 8.0 * scale;

        for (int32_t y = 0; y < bmpH; ++y) {
            double py = static_cast<double>(y) + 0.5;
            for (int32_t x = 0; x < bmpW; ++x) {
                double px = static_cast<double>(x) + 0.5;
                double sdf = RoundedRectSdf(px, py, 0.5 * scale, 0.5 * scale,
                                            static_cast<double>(bmpW) - 0.5 * scale,
                                            static_cast<double>(bmpH) - 0.5 * scale, cardRad);
                double fillCov = (std::clamp)(0.5 - sdf, 0.0, 1.0);
                if (fillCov > 0.0) {
                    BlendPixelPremul(dst, bmpW, bmpH, x, y, bgR, bgG, bgB, fillCov);
                }
                double strokeCov = (std::clamp)(0.5 * scale + 0.5 - std::fabs(sdf), 0.0, 1.0);
                if (strokeCov > 0.0) {
                    BlendPixelPremul(dst, bmpW, bmpH, x, y, borderRgb, borderRgb, borderRgb, borderA * strokeCov);
                }
            }
        }

        double pL = PlotLeft() * sx;
        double pT = PlotTop() * sy;
        double pR = (PlotLeft() + PlotW()) * sx;
        double pB = (PlotTop() + PlotH()) * sy;
        double pW = pR - pL;
        double pH = pB - pT;

        // 2. 4x4 fine grid lines & 0..1 plot boundary
        double gridRgb = isDark ? 1.0 : 0.0;
        for (int step = 1; step <= 3; ++step) {
            double frac = static_cast<double>(step) / 4.0;
            double alpha = isDark ? (step == 2 ? 0.16 : 0.08) : (step == 2 ? 0.14 : 0.07);
            double gx = pL + frac * pW;
            double gy = pT + frac * pH;
            DrawSegmentAA(dst, bmpW, bmpH, gx, pT, gx, pB, 0.5 * scale, gridRgb, gridRgb, gridRgb, alpha);
            DrawSegmentAA(dst, bmpW, bmpH, pL, gy, pR, gy, 0.5 * scale, gridRgb, gridRgb, gridRgb, alpha);
        }
        double boxAlpha = isDark ? 0.18 : 0.16;
        DrawSegmentAA(dst, bmpW, bmpH, pL, pT, pR, pT, 0.5 * scale, gridRgb, gridRgb, gridRgb, boxAlpha);
        DrawSegmentAA(dst, bmpW, bmpH, pL, pB, pR, pB, 0.5 * scale, gridRgb, gridRgb, gridRgb, boxAlpha);
        DrawSegmentAA(dst, bmpW, bmpH, pL, pT, pL, pB, 0.5 * scale, gridRgb, gridRgb, gridRgb, boxAlpha);
        DrawSegmentAA(dst, bmpW, bmpH, pR, pT, pR, pB, 0.5 * scale, gridRgb, gridRgb, gridRgb, boxAlpha);

        // 3. Dashed diagonal y = x reference line
        {
            double diagLen = std::hypot(pR - pL, pB - pT);
            double dashLen = 4.0 * scale;
            double period = 8.0 * scale;
            double diagAlpha = isDark ? 0.22 : 0.18;
            for (double d0 = 0.0; d0 < diagLen; d0 += period) {
                double d1 = (std::min)(diagLen, d0 + dashLen);
                double t0 = d0 / (std::max)(diagLen, 1.0);
                double t1 = d1 / (std::max)(diagLen, 1.0);
                DrawSegmentAA(
                    dst, bmpW, bmpH,
                    pL + t0 * (pR - pL), pB - t0 * (pB - pT),
                    pL + t1 * (pR - pL), pB - t1 * (pB - pT),
                    0.5 * scale, gridRgb, gridRgb, gridRgb, diagAlpha
                );
            }
        }

        // 4. Natural cubic spline area fill + anti-aliased stroke
        auto samples = SampleCurve(points, 112);
        double accentR = isDark ? 0.39 : 0.11;
        double accentG = isDark ? 0.71 : 0.45;
        double accentB = isDark ? 1.00 : 0.92;
        double fillTopA = isDark ? 0.24 : 0.18;
        double fillBotA = 0.02;

        int32_t ix0 = (std::max)(0, static_cast<int32_t>(std::floor(pL)));
        int32_t ix1 = (std::min)(bmpW - 1, static_cast<int32_t>(std::ceil(pR)));
        int32_t iy0 = (std::max)(0, static_cast<int32_t>(std::floor(pT)));
        int32_t iy1 = (std::min)(bmpH - 1, static_cast<int32_t>(std::ceil(pB)));
        for (int32_t x = ix0; x <= ix1; ++x) {
            double nx = Clamp01((static_cast<double>(x) + 0.5 - pL) / (std::max)(pW, 1.0));
            double ny = EvalSamplesY(samples, nx);
            double curveY = pB - ny * pH;
            int32_t startY = (std::max)(iy0, static_cast<int32_t>(std::floor(curveY)));
            for (int32_t y = startY; y <= iy1; ++y) {
                double py = static_cast<double>(y) + 0.5;
                double edgeCov = (std::clamp)(py - curveY + 0.5, 0.0, 1.0);
                if (edgeCov <= 0.0) continue;
                double vFrac = Clamp01((py - pT) / (std::max)(pH, 1.0));
                double a = (fillTopA + (fillBotA - fillTopA) * vFrac) * edgeCov;
                BlendPixelPremul(dst, bmpW, bmpH, x, y, accentR, accentG, accentB, a);
            }
        }

        double curveHalfW = 1.1 * scale;
        for (size_t i = 0; i + 1 < samples.size(); ++i) {
            double x0 = pL + samples[i].x * pW;
            double y0 = pB - samples[i].y * pH;
            double x1 = pL + samples[i + 1].x * pW;
            double y1 = pB - samples[i + 1].y * pH;
            DrawSegmentAA(dst, bmpW, bmpH, x0, y0, x1, y1, curveHalfW, accentR, accentG, accentB, 0.98);
        }

        // 5. Control points (circle for smooth, diamond for `@` corner)
        for (size_t i = 0; i < points.size(); ++i) {
            auto const& cp = points[i];
            double cx = pL + cp.x * pW;
            double cy = pB - cp.y * pH;
            bool active = (static_cast<int32_t>(i) == draggingIndex || static_cast<int32_t>(i) == selectedIndex);
            bool hovered = (static_cast<int32_t>(i) == hoverIndex);
            bool emphasized = active || hovered;

            if (emphasized) {
                double haloR = (cp.corner ? 10.0 : 9.5) * scale;
                if (cp.corner) {
                    DrawDiscAA(dst, bmpW, bmpH, cx, cy, haloR, 1.0, 0.66, 0.25, active ? 0.28 : 0.18);
                } else {
                    DrawDiscAA(dst, bmpW, bmpH, cx, cy, haloR, accentR, accentG, accentB, active ? 0.28 : 0.18);
                }
            }

            if (cp.corner) {
                double rad = (emphasized ? 6.8 : 5.8) * scale;
                DrawDiamondAA(dst, bmpW, bmpH, cx, cy, rad, 1.0, 0.65, 0.22, 1.3 * scale, 0.65 * scale);
            } else {
                double rad = (emphasized ? 5.8 : 4.8) * scale;
                double fillR = isDark ? 0.14 : 1.0;
                double fillG = isDark ? 0.16 : 1.0;
                double fillB = isDark ? 0.20 : 1.0;
                if (active) {
                    fillR = isDark ? 0.46 : 0.12;
                    fillG = isDark ? 0.76 : 0.46;
                    fillB = isDark ? 1.00 : 0.92;
                }
                DrawDiscAA(dst, bmpW, bmpH, cx, cy, rad, fillR, fillG, fillB, 1.0);
                DrawRingAA(dst, bmpW, bmpH, cx, cy, rad, 1.3 * scale, 0.05, 0.05, 0.08, isDark ? 0.82 : 0.32);
                if (isDark) {
                    DrawRingAA(dst, bmpW, bmpH, cx, cy, rad, 0.75 * scale, 0.95, 0.97, 1.0, 0.96);
                } else {
                    DrawRingAA(dst, bmpW, bmpH, cx, cy, rad, 0.75 * scale, 0.11, 0.45, 0.92, 0.96);
                }
            }
        }

        bitmap.Invalidate();
        UpdateCoordBadge();
    }

    bool ToggleCorner(int32_t idx, uint64_t nowUs) {
        if (idx <= 0 || static_cast<size_t>(idx) + 1 >= points.size()) return false;
        points[static_cast<size_t>(idx)].corner = !points[static_cast<size_t>(idx)].corner;
        selectedIndex = idx;
        DispatchToCore(true, nowUs);
        Render();
        return true;
    }

    bool DeletePoint(int32_t idx, uint64_t nowUs) {
        if (points.size() <= kMinPoints) return false;
        if (idx <= 0 || static_cast<size_t>(idx) + 1 >= points.size()) return false;
        points.erase(points.begin() + idx);
        selectedIndex = -1;
        draggingIndex = -1;
        hoverIndex = -1;
        DispatchToCore(true, nowUs);
        Render();
        return true;
    }

    void HandlePointerDown(double vx, double vy, bool isRight, bool isShift, uint64_t nowUs) {
        int32_t hit = HitTestPoint(vx, vy);
        if (isRight) {
            if (hit >= 0) {
                ToggleCorner(hit, nowUs);
            }
            return;
        }

        if (hit >= 0) {
            if (isShift) {
                lastTapUs = 0;
                lastTapIndex = -1;
                ToggleCorner(hit, nowUs);
                return;
            }
            bool isDoubleTap = (
                lastTapIndex == hit &&
                nowUs >= lastTapUs &&
                (nowUs - lastTapUs) <= kDoubleClickUs &&
                std::hypot(vx - lastTapX, vy - lastTapY) <= kDoubleClickMaxDist
            );
            if (isDoubleTap && hit > 0 && static_cast<size_t>(hit) + 1 < points.size() && points.size() > kMinPoints) {
                lastTapUs = 0;
                lastTapIndex = -1;
                DeletePoint(hit, nowUs);
                return;
            }
            lastTapUs = nowUs;
            lastTapX = vx;
            lastTapY = vy;
            lastTapIndex = hit;
            selectedIndex = hit;
            draggingIndex = hit;
            Render();
            return;
        }

        lastTapUs = 0;
        lastTapIndex = -1;
        if (points.size() >= kMaxPoints) {
            selectedIndex = -1;
            draggingIndex = -1;
            Render();
            return;
        }

        double nx = 0.0, ny = 0.0;
        ViewToNorm(vx, vy, nx, ny);
        size_t insertIdx = points.size();
        for (size_t i = 0; i < points.size(); ++i) {
            if (nx < points[i].x) {
                insertIdx = i;
                break;
            }
        }
        double minX = (insertIdx > 0) ? (points[insertIdx - 1].x + kMinXGap) : 0.0;
        double maxX = (insertIdx < points.size()) ? (points[insertIdx].x - kMinXGap) : 1.0;
        if (minX > maxX) {
            int32_t fallback = static_cast<int32_t>((std::min)(points.size() - 1, insertIdx > 0 ? insertIdx - 1 : 0));
            selectedIndex = fallback;
            draggingIndex = fallback;
            Render();
            return;
        }
        nx = (std::clamp)(nx, minX, maxX);
        points.insert(points.begin() + static_cast<ptrdiff_t>(insertIdx), ControlPoint{nx, ny, false});
        selectedIndex = static_cast<int32_t>(insertIdx);
        draggingIndex = static_cast<int32_t>(insertIdx);
        DispatchToCore(false, nowUs);
        Render();
    }

    void HandlePointerMove(double vx, double vy, uint64_t nowUs) {
        if (draggingIndex < 0 || static_cast<size_t>(draggingIndex) >= points.size()) {
            int32_t nextHover = HitTestPoint(vx, vy);
            if (nextHover != hoverIndex) {
                hoverIndex = nextHover;
                Render();
            }
            return;
        }

        double rawX = 0.0, rawY = 0.0;
        ViewToNorm(vx, vy, rawX, rawY);
        size_t idx = static_cast<size_t>(draggingIndex);
        double nextX = rawX;
        if (idx == 0) {
            double maxX = (std::max)(0.0, points[1].x - kMinXGap);
            nextX = (std::clamp)(rawX, 0.0, maxX);
            if (nextX <= kEndpointSnapEps) nextX = 0.0;
        } else if (idx + 1 == points.size()) {
            double minX = (std::min)(1.0, points[idx - 1].x + kMinXGap);
            nextX = (std::clamp)(rawX, minX, 1.0);
            if (nextX >= 1.0 - kEndpointSnapEps) nextX = 1.0;
        } else {
            double minX = points[idx - 1].x + kMinXGap;
            double maxX = points[idx + 1].x - kMinXGap;
            nextX = (std::clamp)(rawX, minX, maxX);
        }

        points[idx].x = Clamp01(nextX);
        points[idx].y = Clamp01(rawY);
        DispatchToCore(false, nowUs);
        Render();
    }

    void HandlePointerUp(uint64_t nowUs) {
        if (draggingIndex < 0) return;
        draggingIndex = -1;
        DispatchToCore(true, nowUs);
        Render();
    }
};

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const& theme) {
    auto state = std::make_shared<CurveEditorState>();
    state->onCommitted = [actions]() {
        if (actions.curve_committed) {
            actions.curve_committed();
        }
    };

    state->root.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->root.Height(CurveEditorState::kDefaultHeight);
    state->root.Background(media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));

    state->curveImage.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->curveImage.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    state->curveImage.Stretch(media::Stretch::Fill);
    state->curveImage.IsHitTestVisible(false);

    state->coordText.FontSize(10.5);
    state->coordText.FontFamily(media::FontFamily(L"Consolas"));
    state->coordText.IsHitTestVisible(false);

    state->coordBadge.CornerRadius(xaml::CornerRadius{4.5, 4.5, 4.5, 4.5});
    state->coordBadge.BorderThickness(xaml::Thickness{1.0, 1.0, 1.0, 1.0});
    state->coordBadge.Padding(xaml::Thickness{6.0, 2.0, 6.0, 2.0});
    state->coordBadge.IsHitTestVisible(false);
    state->coordBadge.Visibility(xaml::Visibility::Collapsed);
    state->coordBadge.Child(state->coordText);

    state->root.Children().Append(state->curveImage);
    state->root.Children().Append(state->coordBadge);

    state->root.SizeChanged([state](auto const&, xaml::SizeChangedEventArgs const& e) {
        auto sz = e.NewSize();
        if (sz.Width > 16.0 && sz.Height > 16.0) {
            state->viewW = static_cast<double>(sz.Width);
            state->viewH = static_cast<double>(sz.Height);
            state->Render();
        }
    });

    state->root.PointerPressed([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        auto pt = e.GetCurrentPoint(state->root);
        auto pos = pt.Position();
        bool isRight = pt.Properties().IsRightButtonPressed();
        bool isShift = (GetKeyState(VK_SHIFT) & 0x8000) != 0;
        uint64_t nowUs = pt.Timestamp();

        state->HandlePointerDown(static_cast<double>(pos.X), static_cast<double>(pos.Y), isRight, isShift, nowUs);
        if (!isRight && state->draggingIndex >= 0) {
            state->activePointerId = e.Pointer().PointerId();
            state->root.CapturePointer(e.Pointer());
        }
        e.Handled(true);
    });

    state->root.PointerMoved([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        auto pt = e.GetCurrentPoint(state->root);
        if (state->draggingIndex >= 0 && e.Pointer().PointerId() != state->activePointerId) {
            return;
        }
        auto pos = pt.Position();
        state->HandlePointerMove(static_cast<double>(pos.X), static_cast<double>(pos.Y), pt.Timestamp());
        if (state->draggingIndex >= 0) {
            e.Handled(true);
        }
    });

    state->root.PointerReleased([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->draggingIndex >= 0 && e.Pointer().PointerId() == state->activePointerId) {
            auto pt = e.GetCurrentPoint(state->root);
            state->root.ReleasePointerCapture(e.Pointer());
            state->HandlePointerUp(pt.Timestamp());
            e.Handled(true);
        }
    });

    state->root.PointerCanceled([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->draggingIndex >= 0) {
            state->HandlePointerUp(e.GetCurrentPoint(state->root).Timestamp());
        }
    });

    state->root.PointerCaptureLost([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (state->draggingIndex >= 0) {
            state->HandlePointerUp(e.GetCurrentPoint(state->root).Timestamp());
        }
    });

    state->root.PointerExited([state](auto const&, xaml::Input::PointerRoutedEventArgs const&) {
        if (state->hoverIndex >= 0) {
            state->hoverIndex = -1;
            state->Render();
        }
    });

    Reactive::Run([state, props, theme]() mutable {
        bool dark = theme.is_dark();
        // Always read all reactive props unconditionally so Bern Effect never drops subscriptions.
        std::string nextChannel = winrt::to_string(props.channel());
        std::string nextCurve = winrt::to_string(props.curve());
        double nextBrightness = props.dark_brightness();

        bool needsRender = false;
        if (dark != state->isDark) {
            state->isDark = dark;
            needsRender = true;
        }
        if (std::isfinite(nextBrightness) && std::fabs(nextBrightness - state->darkBrightness) > 1e-6) {
            state->darkBrightness = nextBrightness;
            needsRender = true;
        }
        bool channelChanged = (nextChannel != state->channel);
        if (channelChanged) {
            state->channel = nextChannel;
            state->draggingIndex = -1;
            state->selectedIndex = -1;
            state->hoverIndex = -1;
            state->lastSyncedCurve.clear();
            state->lastDispatchedCurve.clear();
            needsRender = true;
        }
        if (state->draggingIndex < 0 || channelChanged) {
            if (nextCurve != state->lastSyncedCurve) {
                state->lastSyncedCurve = nextCurve;
                state->points = CurveEditorState::ParseCurve(nextCurve);
                if (state->selectedIndex >= static_cast<int32_t>(state->points.size())) {
                    state->selectedIndex = -1;
                }
                needsRender = true;
            }
        }
        if (needsRender || !state->bitmap) {
            state->Render();
        }
    });

    return state->root;
}
