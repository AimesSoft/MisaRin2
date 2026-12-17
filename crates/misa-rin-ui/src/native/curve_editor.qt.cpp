// Co-located Qt 6 Quick native interactive Natural Cubic Spline Brush Curve Editor (`id: curve_editor`).
//
// Features:
// - Piecewise natural cubic spline with `@` C0 polyline corner breaks (2..16 control points).
// - Left-click empty plot to insert & drag; left-click control point to select & drag.
// - Holding `Shift` during drag snaps `(x, y)` to 1/8 (`0.125`) grid lines; `Shift + left-click`
//   or `Shift + right-click` on an interior point toggles `@` corner mode.
// - Double-click or right-click on an interior point (or Delete/Backspace key when selected)
//   deletes the control point.
// - Live coordinate badge while dragging; throttled (33ms) dispatch to
//   `misarin_bridge_set_brush_curve` + `actions.curve_committed`, flushed immediately on commit.
//
// Compiled inside `namespace bern::qt::native_curve_editor`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

extern "C" {
int32_t misarin_bridge_set_brush_curve(
    uint8_t const* channel_ptr,
    size_t channel_len,
    uint8_t const* curve_ptr,
    size_t curve_len
);
}

class CurveEditorItem final : public QQuickPaintedItem {
public:
    static constexpr double kPlotPad = 12.0;
    static constexpr double kHitRadius = 11.0;
    static constexpr double kMinXGap = 0.008;
    static constexpr double kEndpointSnapEps = 0.015;
    static constexpr size_t kMinPoints = 2;
    static constexpr size_t kMaxPoints = 16;
    static constexpr qint64 kThrottleMs = 33;

    struct ControlPoint {
        double x = 0.0;
        double y = 0.0;
        bool corner = false;
    };

    struct SamplePoint {
        double x = 0.0;
        double y = 0.0;
    };

    explicit CurveEditorItem(Actions actions, QQuickItem* parent = nullptr)
        : QQuickPaintedItem(parent), m_actions(std::move(actions)) {
        m_points = DefaultPoints();
        setAcceptedMouseButtons(Qt::LeftButton | Qt::RightButton);
        setAcceptHoverEvents(true);
        setAntialiasing(true);
        setOpaquePainting(false);
        setClip(true);
        setImplicitWidth(220.0);
        setImplicitHeight(180.0);
        setCursor(Qt::CrossCursor);
        m_dispatchClock.start();
    }

    void ApplyProps(bool dark, std::string nextChannel, std::string nextCurve, double nextBrightness) {
        bool needsRender = false;
        if (dark != m_isDark) {
            m_isDark = dark;
            needsRender = true;
        }
        if (std::isfinite(nextBrightness) && std::fabs(nextBrightness - m_darkBrightness) > 1e-6) {
            m_darkBrightness = Clamp01(nextBrightness);
            needsRender = true;
        }
        bool channelChanged = (nextChannel != m_channel);
        if (channelChanged) {
            m_channel = std::move(nextChannel);
            m_draggingIndex = -1;
            m_selectedIndex = -1;
            m_hoverIndex = -1;
            m_lastSyncedCurve.clear();
            m_lastDispatchedCurve.clear();
            needsRender = true;
        }
        if (m_draggingIndex < 0 || channelChanged) {
            if (nextCurve != m_lastSyncedCurve) {
                m_lastSyncedCurve = nextCurve;
                m_points = ParseCurve(nextCurve);
                if (m_selectedIndex >= static_cast<int32_t>(m_points.size())) {
                    m_selectedIndex = -1;
                }
                needsRender = true;
            }
        }
        if (needsRender) {
            update();
        }
    }

    void paint(QPainter* painter) override {
        if (!painter) return;
        double const w = width();
        double const h = height();
        if (w <= 8.0 || h <= 8.0) return;

        painter->setRenderHint(QPainter::Antialiasing, true);

        // 1. Rounded recessed card backdrop + hairline border
        QColor cardBg = m_isDark ? DarkSurfaceColor(m_darkBrightness) : QColor::fromRgbF(0.945, 0.950, 0.965);
        QColor cardBorder = m_isDark ? QColor(255, 255, 255, 28) : QColor(0, 0, 0, 31);
        painter->setBrush(cardBg);
        painter->setPen(QPen(cardBorder, 1.0));
        painter->drawRoundedRect(QRectF(0.5, 0.5, std::max(1.0, w - 1.0), std::max(1.0, h - 1.0)), 8.0, 8.0);

        double const pL = kPlotPad;
        double const pT = kPlotPad;
        double const pW = std::max(16.0, w - kPlotPad * 2.0);
        double const pH = std::max(16.0, h - kPlotPad * 2.0);
        double const pR = pL + pW;
        double const pB = pT + pH;

        // 2. 4x4 fine grid lines & 0..1 plot boundary
        int gridRgb = m_isDark ? 255 : 0;
        for (int step = 1; step <= 3; ++step) {
            double frac = static_cast<double>(step) / 4.0;
            int alpha = m_isDark ? (step == 2 ? 41 : 20) : (step == 2 ? 36 : 18);
            painter->setPen(QPen(QColor(gridRgb, gridRgb, gridRgb, alpha), 1.0));
            double gx = std::floor(pL + frac * pW) + 0.5;
            double gy = std::floor(pT + frac * pH) + 0.5;
            painter->drawLine(QPointF(gx, pT), QPointF(gx, pB));
            painter->drawLine(QPointF(pL, gy), QPointF(pR, gy));
        }
        painter->setPen(QPen(QColor(gridRgb, gridRgb, gridRgb, m_isDark ? 46 : 41), 1.0));
        painter->setBrush(Qt::NoBrush);
        painter->drawRect(QRectF(pL + 0.5, pT + 0.5, std::max(1.0, pW - 1.0), std::max(1.0, pH - 1.0)));

        // 3. Dashed diagonal y = x reference line
        {
            QPen diagPen(QColor(gridRgb, gridRgb, gridRgb, m_isDark ? 56 : 46), 1.0);
            diagPen.setDashPattern({4.0, 4.0});
            painter->setPen(diagPen);
            painter->drawLine(QPointF(pL, pB), QPointF(pR, pT));
        }

        // 4. Natural cubic spline curve + vertical gradient fill beneath curve
        auto samples = SampleCurve(m_points, 112);
        QColor accent = m_isDark ? QColor::fromRgbF(0.39, 0.71, 1.00) : QColor::fromRgbF(0.11, 0.45, 0.92);

        if (samples.size() >= 2) {
            QPainterPath curvePath;
            double firstX = pL + samples[0].x * pW;
            double firstY = pB - samples[0].y * pH;
            curvePath.moveTo(firstX, firstY);
            for (size_t i = 1; i < samples.size(); ++i) {
                curvePath.lineTo(pL + samples[i].x * pW, pB - samples[i].y * pH);
            }

            QPainterPath fillPath;
            fillPath.moveTo(firstX, pB);
            fillPath.lineTo(firstX, firstY);
            for (size_t i = 1; i < samples.size(); ++i) {
                fillPath.lineTo(pL + samples[i].x * pW, pB - samples[i].y * pH);
            }
            fillPath.lineTo(pL + samples.back().x * pW, pB);
            fillPath.closeSubpath();

            QLinearGradient grad(pL, pT, pL, pB);
            QColor topCol = accent;
            topCol.setAlphaF(m_isDark ? 0.24 : 0.18);
            QColor botCol = accent;
            botCol.setAlphaF(0.02);
            grad.setColorAt(0.0, topCol);
            grad.setColorAt(1.0, botCol);
            painter->setPen(Qt::NoPen);
            painter->setBrush(grad);
            painter->drawPath(fillPath);

            QColor strokeCol = accent;
            strokeCol.setAlphaF(0.98);
            QPen curvePen(strokeCol, 2.2, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
            painter->setPen(curvePen);
            painter->setBrush(Qt::NoBrush);
            painter->drawPath(curvePath);
        }

        // 5. Control points (circle for smooth spline, diamond for `@` corner)
        for (size_t i = 0; i < m_points.size(); ++i) {
            auto const& cp = m_points[i];
            double cx = pL + cp.x * pW;
            double cy = pB - cp.y * pH;
            bool active = (static_cast<int32_t>(i) == m_draggingIndex || static_cast<int32_t>(i) == m_selectedIndex);
            bool hovered = (static_cast<int32_t>(i) == m_hoverIndex);
            bool emphasized = active || hovered;

            if (emphasized) {
                double haloR = cp.corner ? 10.0 : 9.5;
                QColor halo = cp.corner ? QColor::fromRgbF(1.0, 0.66, 0.25) : accent;
                halo.setAlphaF(active ? 0.28 : 0.18);
                painter->setPen(Qt::NoPen);
                painter->setBrush(halo);
                painter->drawEllipse(QPointF(cx, cy), haloR, haloR);
            }

            if (cp.corner) {
                double r = emphasized ? 6.8 : 5.8;
                QPolygonF diamond;
                diamond << QPointF(cx, cy - r)
                        << QPointF(cx + r, cy)
                        << QPointF(cx, cy + r)
                        << QPointF(cx - r, cy);
                painter->setBrush(QColor::fromRgbF(1.0, 0.65, 0.22));
                painter->setPen(QPen(QColor(13, 13, 20, 217), 2.6));
                painter->drawPolygon(diamond);
                painter->setBrush(Qt::NoBrush);
                painter->setPen(QPen(QColor(255, 255, 255, 245), 1.3));
                painter->drawPolygon(diamond);
            } else {
                double r = emphasized ? 5.8 : 4.8;
                QColor fill = active
                    ? accent
                    : (m_isDark ? QColor::fromRgbF(0.14, 0.16, 0.20) : QColor(255, 255, 255));
                painter->setBrush(fill);
                painter->setPen(QPen(QColor(13, 13, 20, m_isDark ? 209 : 82), 2.6));
                painter->drawEllipse(QPointF(cx, cy), r, r);
                painter->setBrush(Qt::NoBrush);
                QColor innerRing = m_isDark ? QColor(242, 247, 255, 245) : accent;
                innerRing.setAlpha(245);
                painter->setPen(QPen(innerRing, 1.5));
                painter->drawEllipse(QPointF(cx, cy), r, r);
            }
        }

        // 6. Lightweight corner coordinate readout while dragging
        if (m_draggingIndex >= 0 && static_cast<size_t>(m_draggingIndex) < m_points.size()) {
            auto const& cp = m_points[static_cast<size_t>(m_draggingIndex)];
            std::string label;
            label.reserve(16);
            AppendFixed2(label, cp.x);
            label += ", ";
            AppendFixed2(label, cp.y);
            if (cp.corner) label += " @";

            QString qLabel = bern::Wide(label);
            QFont mono = QFontDatabase::systemFont(QFontDatabase::FixedFont);
            mono.setPixelSize(11);
            painter->setFont(mono);
            QFontMetricsF fm(mono);
            constexpr double padX = 6.0;
            constexpr double padY = 2.5;
            double bw = fm.horizontalAdvance(qLabel) + padX * 2.0;
            double bh = fm.height() + padY * 2.0;

            bool avoidTopLeft = (cp.x < 0.42 && cp.y > 0.62);
            double bx = avoidTopLeft ? (pR - bw - 6.0) : (pL + 6.0);
            double by = avoidTopLeft ? (pB - bh - 6.0) : (pT + 6.0);
            QRectF badgeRect(bx, by, bw, bh);

            painter->setBrush(m_isDark ? QColor(20, 22, 30, 214) : QColor(255, 255, 255, 226));
            painter->setPen(QPen(QColor(gridRgb, gridRgb, gridRgb, m_isDark ? 44 : 32), 0.75));
            painter->drawRoundedRect(badgeRect, 4.5, 4.5);

            painter->setPen(m_isDark ? QColor(242, 244, 248, 245) : QColor(24, 26, 30, 235));
            painter->drawText(badgeRect, Qt::AlignCenter, qLabel);
        }
    }

protected:
    void hoverMoveEvent(QHoverEvent* event) override {
        if (!event) return;
        QPointF pos = event->position();
        int32_t nextHover = HitTestPoint(pos.x(), pos.y());
        if (m_draggingIndex < 0) {
            setCursor(nextHover >= 0 ? Qt::OpenHandCursor : Qt::CrossCursor);
        }
        if (nextHover != m_hoverIndex) {
            m_hoverIndex = nextHover;
            update();
        }
    }

    void hoverLeaveEvent(QHoverEvent* event) override {
        (void)event;
        if (m_hoverIndex >= 0) {
            m_hoverIndex = -1;
            update();
        }
    }

    void mousePressEvent(QMouseEvent* event) override {
        if (!event) return;
        QPointF pos = event->position();
        bool isRight = (event->button() == Qt::RightButton);
        bool isLeft = (event->button() == Qt::LeftButton);
        if (!isLeft && !isRight) {
            QQuickPaintedItem::mousePressEvent(event);
            return;
        }
        bool isShift = event->modifiers().testFlag(Qt::ShiftModifier);
        int32_t hit = HitTestPoint(pos.x(), pos.y());

        if (isRight) {
            if (hit >= 0) {
                if (isShift) {
                    ToggleCorner(hit);
                } else {
                    DeletePoint(hit);
                }
            }
            event->accept();
            return;
        }

        if (hit >= 0) {
            if (isShift) {
                ToggleCorner(hit);
                event->accept();
                return;
            }
            m_selectedIndex = hit;
            m_draggingIndex = hit;
            setCursor(Qt::ClosedHandCursor);
            update();
            event->accept();
            return;
        }

        if (m_points.size() >= kMaxPoints) {
            m_selectedIndex = -1;
            m_draggingIndex = -1;
            update();
            event->accept();
            return;
        }

        double nx = 0.0;
        double ny = 0.0;
        ViewToNorm(pos.x(), pos.y(), nx, ny);
        if (isShift) {
            nx = SnapGrid(nx);
            ny = SnapGrid(ny);
        }
        size_t insertIdx = m_points.size();
        for (size_t i = 0; i < m_points.size(); ++i) {
            if (nx < m_points[i].x) {
                insertIdx = i;
                break;
            }
        }
        double minX = (insertIdx > 0) ? (m_points[insertIdx - 1].x + kMinXGap) : 0.0;
        double maxX = (insertIdx < m_points.size()) ? (m_points[insertIdx].x - kMinXGap) : 1.0;
        if (minX > maxX) {
            int32_t fallback = static_cast<int32_t>(std::min(m_points.size() - 1, insertIdx > 0 ? insertIdx - 1 : 0));
            m_selectedIndex = fallback;
            m_draggingIndex = fallback;
            setCursor(Qt::ClosedHandCursor);
            update();
            event->accept();
            return;
        }
        nx = std::clamp(nx, minX, maxX);
        m_points.insert(m_points.begin() + static_cast<std::ptrdiff_t>(insertIdx), ControlPoint{nx, ny, false});
        m_selectedIndex = static_cast<int32_t>(insertIdx);
        m_draggingIndex = static_cast<int32_t>(insertIdx);
        setCursor(Qt::ClosedHandCursor);
        DispatchToCore(false);
        update();
        event->accept();
    }

    void mouseMoveEvent(QMouseEvent* event) override {
        if (!event) return;
        QPointF pos = event->position();
        if (m_draggingIndex < 0 || static_cast<size_t>(m_draggingIndex) >= m_points.size()) {
            int32_t nextHover = HitTestPoint(pos.x(), pos.y());
            if (nextHover != m_hoverIndex) {
                m_hoverIndex = nextHover;
                update();
            }
            return;
        }

        double rawX = 0.0;
        double rawY = 0.0;
        ViewToNorm(pos.x(), pos.y(), rawX, rawY);
        if (event->modifiers().testFlag(Qt::ShiftModifier)) {
            rawX = SnapGrid(rawX);
            rawY = SnapGrid(rawY);
        }

        size_t idx = static_cast<size_t>(m_draggingIndex);
        double nextX = rawX;
        if (idx == 0) {
            double maxX = std::max(0.0, m_points[1].x - kMinXGap);
            nextX = std::clamp(rawX, 0.0, maxX);
            if (nextX <= kEndpointSnapEps) nextX = 0.0;
        } else if (idx + 1 == m_points.size()) {
            double minX = std::min(1.0, m_points[idx - 1].x + kMinXGap);
            nextX = std::clamp(rawX, minX, 1.0);
            if (nextX >= 1.0 - kEndpointSnapEps) nextX = 1.0;
        } else {
            double minX = m_points[idx - 1].x + kMinXGap;
            double maxX = m_points[idx + 1].x - kMinXGap;
            nextX = std::clamp(rawX, minX, maxX);
        }

        m_points[idx].x = Clamp01(nextX);
        m_points[idx].y = Clamp01(rawY);
        DispatchToCore(false);
        update();
        event->accept();
    }

    void mouseReleaseEvent(QMouseEvent* event) override {
        if (!event || m_draggingIndex < 0) {
            QQuickPaintedItem::mouseReleaseEvent(event);
            return;
        }
        m_draggingIndex = -1;
        QPointF pos = event->position();
        m_hoverIndex = HitTestPoint(pos.x(), pos.y());
        setCursor(m_hoverIndex >= 0 ? Qt::OpenHandCursor : Qt::CrossCursor);
        DispatchToCore(true);
        update();
        event->accept();
    }

    void mouseUngrabEvent() override {
        if (m_draggingIndex >= 0) {
            m_draggingIndex = -1;
            setCursor(Qt::CrossCursor);
            DispatchToCore(true);
            update();
        }
        QQuickPaintedItem::mouseUngrabEvent();
    }

    void mouseDoubleClickEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            QQuickPaintedItem::mouseDoubleClickEvent(event);
            return;
        }
        QPointF pos = event->position();
        int32_t hit = HitTestPoint(pos.x(), pos.y());
        if (hit > 0 && static_cast<size_t>(hit) + 1 < m_points.size() && m_points.size() > kMinPoints) {
            DeletePoint(hit);
            event->accept();
            return;
        }
        event->accept();
    }

    void keyPressEvent(QKeyEvent* event) override {
        if (event && (event->key() == Qt::Key_Delete || event->key() == Qt::Key_Backspace)) {
            if (m_selectedIndex > 0 && DeletePoint(m_selectedIndex)) {
                event->accept();
                return;
            }
        }
        QQuickPaintedItem::keyPressEvent(event);
    }

private:
    static double Clamp01(double v) {
        return std::isfinite(v) ? std::clamp(v, 0.0, 1.0) : 0.0;
    }

    static double SnapGrid(double v) {
        return Clamp01(std::round(Clamp01(v) * 8.0) / 8.0);
    }

    static std::vector<ControlPoint> DefaultPoints() {
        return std::vector<ControlPoint>{
            ControlPoint{0.0, 0.0, false},
            ControlPoint{1.0, 1.0, false},
        };
    }

    static QColor DarkSurfaceColor(double darkBrightness) {
        double b = Clamp01(darkBrightness);
        constexpr double knots[5] = {0.0, 0.25, 0.50, 0.80, 1.0};
        constexpr double anchors[5] = {24.0, 32.0, 42.0, 52.0, 62.0};
        int i0 = (b <= knots[1]) ? 0 : (b <= knots[2]) ? 1 : (b <= knots[3]) ? 2 : 3;
        double t = Clamp01((b - knots[i0]) / (knots[i0 + 1] - knots[i0]));
        double v = (anchors[i0] + (anchors[i0 + 1] - anchors[i0]) * t) / 255.0;
        return QColor::fromRgbF(v, v, std::min(1.0, v + 0.012));
    }

    static std::string TrimAscii(std::string const& s) {
        size_t b = 0;
        while (b < s.size() && (s[b] == ' ' || s[b] == '\t' || s[b] == '\r' || s[b] == '\n')) ++b;
        size_t e = s.size();
        while (e > b && (s[e - 1] == ' ' || s[e - 1] == '\t' || s[e - 1] == '\r' || s[e - 1] == '\n')) --e;
        return s.substr(b, e - b);
    }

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
            std::string seg = (next == std::string::npos) ? raw.substr(pos) : raw.substr(pos, next - pos);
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
            double x = 0.0;
            double y = 0.0;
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
                pts[i].x = std::min(1.0, pts[i - 1].x + 1e-4);
            }
        }
        return pts;
    }

    static void AppendFixed3(std::string& out, double v) {
        int32_t m = std::clamp<int32_t>(static_cast<int32_t>(std::lround(Clamp01(v) * 1000.0)), 0, 1000);
        out.push_back(static_cast<char>('0' + (m / 1000)));
        out.push_back('.');
        int32_t frac = m % 1000;
        out.push_back(static_cast<char>('0' + (frac / 100) % 10));
        out.push_back(static_cast<char>('0' + (frac / 10) % 10));
        out.push_back(static_cast<char>('0' + frac % 10));
    }

    static void AppendFixed2(std::string& out, double v) {
        int32_t c = std::clamp<int32_t>(static_cast<int32_t>(std::lround(Clamp01(v) * 100.0)), 0, 100);
        out.push_back(static_cast<char>('0' + (c / 100)));
        out.push_back('.');
        int32_t frac = c % 100;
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
            h[i] = std::max(seg[i + 1].x - seg[i].x, 1e-6);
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
            double factor = lower[i] / std::max(diag[i - 1], 1e-12);
            diag[i] -= factor * upper[i - 1];
            rhs[i] -= factor * rhs[i - 1];
        }

        mVals[k] = rhs[k - 1] / std::max(diag[k - 1], 1e-12);
        for (size_t rev = k; rev >= 2; --rev) {
            size_t i = rev - 2;
            mVals[i + 1] = (rhs[i] - upper[i] * mVals[i + 2]) / std::max(diag[i], 1e-12);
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
            std::vector<ControlPoint> seg(
                pts.begin() + static_cast<std::ptrdiff_t>(segStart),
                pts.begin() + static_cast<std::ptrdiff_t>(segEnd + 1)
            );
            auto mVals = ComputeSecondDerivatives(seg);

            for (size_t i = 0; i + 1 < seg.size(); ++i) {
                auto const& p0 = seg[i];
                auto const& p1 = seg[i + 1];
                double h = std::max(p1.x - p0.x, 1e-6);
                int steps = std::max(2, static_cast<int>(std::lround(h * static_cast<double>(totalSegments))));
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

    void NormToView(ControlPoint const& cp, double& vx, double& vy) const {
        double pW = std::max(16.0, width() - kPlotPad * 2.0);
        double pH = std::max(16.0, height() - kPlotPad * 2.0);
        vx = kPlotPad + cp.x * pW;
        vy = kPlotPad + (1.0 - cp.y) * pH;
    }

    void ViewToNorm(double vx, double vy, double& nx, double& ny) const {
        double pW = std::max(16.0, width() - kPlotPad * 2.0);
        double pH = std::max(16.0, height() - kPlotPad * 2.0);
        nx = Clamp01((vx - kPlotPad) / pW);
        ny = Clamp01(1.0 - (vy - kPlotPad) / pH);
    }

    int32_t HitTestPoint(double vx, double vy) const {
        int32_t best = -1;
        double bestD = kHitRadius;
        for (size_t i = 0; i < m_points.size(); ++i) {
            double px = 0.0;
            double py = 0.0;
            NormToView(m_points[i], px, py);
            double d = std::hypot(vx - px, vy - py);
            if (d <= bestD) {
                bestD = d;
                best = static_cast<int32_t>(i);
            }
        }
        return best;
    }

    bool ToggleCorner(int32_t idx) {
        if (idx <= 0 || static_cast<size_t>(idx) + 1 >= m_points.size()) return false;
        m_points[static_cast<size_t>(idx)].corner = !m_points[static_cast<size_t>(idx)].corner;
        m_selectedIndex = idx;
        DispatchToCore(true);
        update();
        return true;
    }

    bool DeletePoint(int32_t idx) {
        if (m_points.size() <= kMinPoints) return false;
        if (idx <= 0 || static_cast<size_t>(idx) + 1 >= m_points.size()) return false;
        m_points.erase(m_points.begin() + idx);
        m_selectedIndex = -1;
        m_draggingIndex = -1;
        m_hoverIndex = -1;
        setCursor(Qt::CrossCursor);
        DispatchToCore(true);
        update();
        return true;
    }

    void DispatchToCore(bool force) {
        std::string serialized = SerializeCurve(m_points);
        qint64 nowMs = m_dispatchClock.elapsed();
        if (!force) {
            if (serialized == m_lastDispatchedCurve) return;
            if (m_hasDispatched && (nowMs - m_lastDispatchMs) < kThrottleMs) return;
        }
        m_lastDispatchedCurve = serialized;
        m_lastSyncedCurve = serialized;
        m_lastDispatchMs = nowMs;
        m_hasDispatched = true;

        uint8_t const* chPtr = m_channel.empty() ? nullptr : reinterpret_cast<uint8_t const*>(m_channel.data());
        uint8_t const* cvPtr = serialized.empty() ? nullptr : reinterpret_cast<uint8_t const*>(serialized.data());
        misarin_bridge_set_brush_curve(chPtr, m_channel.size(), cvPtr, serialized.size());
        if (m_actions.curve_committed) {
            m_actions.curve_committed();
        }
    }

    Actions m_actions;
    bool m_isDark = true;
    double m_darkBrightness = 0.50;
    std::string m_channel;
    std::string m_lastSyncedCurve;
    std::string m_lastDispatchedCurve;
    std::vector<ControlPoint> m_points;

    int32_t m_selectedIndex = -1;
    int32_t m_hoverIndex = -1;
    int32_t m_draggingIndex = -1;

    QElapsedTimer m_dispatchClock;
    qint64 m_lastDispatchMs = 0;
    bool m_hasDispatched = false;
};

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    auto* item = new CurveEditorItem(actions);
    QPointer<CurveEditorItem> weak(item);

    bern::Reactive::Run([weak, props, theme]() {
        bool dark = theme.is_dark();
        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        std::string nextChannel = bern::Utf8(props.channel());
        std::string nextCurve = bern::Utf8(props.curve());
        double nextBrightness = props.dark_brightness();
        if (!weak) return;
        weak->ApplyProps(dark, std::move(nextChannel), std::move(nextCurve), nextBrightness);
    });

    return item;
}
