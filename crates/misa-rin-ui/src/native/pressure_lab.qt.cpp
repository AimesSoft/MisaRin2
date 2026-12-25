// Co-located Qt 6 Quick (`QQuickPaintedItem`) native 50/50 Dual Pressure Curve +
// Live Stylus Test Pad (`id: pressure_lab`).
//
// Compiled inside `namespace bern::qt::native_pressure_lab`; do NOT add
// `#include <...>` directives or `Q_OBJECT` macros here.

struct PressureLabPalette {
    QColor surfaceCanvas{40, 40, 40, 255};
    QColor surfacePanel{50, 50, 50, 255};
    QColor surfaceRaised{58, 58, 58, 255};
    QColor selectionBg{78, 78, 78, 255};
    QColor controlBorder{86, 86, 86, 255};
    QColor divider{66, 66, 66, 255};
    QColor accent{234, 234, 234, 255};
    QColor onAccent{30, 30, 30, 255};
    QColor textPrimary{236, 236, 236, 255};
    QColor textSecondary{188, 188, 188, 255};
    QColor textMuted{126, 126, 126, 255};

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

    static QColor Mix(QColor const& a, QColor const& b, double t) {
        t = std::clamp(t, 0.0, 1.0);
        auto channel = [t](int x, int y) {
            return static_cast<int>(std::clamp(
                std::lround(static_cast<double>(x) + (static_cast<double>(y) - static_cast<double>(x)) * t),
                0L, 255L));
        };
        return QColor(
            channel(a.red(), b.red()),
            channel(a.green(), b.green()),
            channel(a.blue(), b.blue()),
            255);
    }

    static QColor Over(QColor const& fg, QColor const& bg) {
        if (!fg.isValid()) return bg;
        double alpha = std::clamp(static_cast<double>(fg.alphaF()), 0.0, 1.0);
        return Mix(bg, fg, alpha);
    }

    static double Luminance(QColor const& c) {
        auto linear = [](int v) {
            double x = static_cast<double>(v) / 255.0;
            return x <= 0.04045 ? x / 12.92 : std::pow((x + 0.055) / 1.055, 2.4);
        };
        return 0.2126 * linear(c.red()) + 0.7152 * linear(c.green()) + 0.0722 * linear(c.blue());
    }

    static double Contrast(QColor const& a, QColor const& b) {
        double x = Luminance(a);
        double y = Luminance(b);
        return (std::max(x, y) + 0.05) / (std::min(x, y) + 0.05);
    }

    static PressureLabPalette FromTheme(Theme const& theme) {
        bool dark = theme.is_dark();
        QColor baseBg = dark ? QColor(0x1E, 0x1F, 0x25, 255) : QColor(0xF7, 0xF7, 0xFA, 255);
        QColor surface = Over(theme.role("surface.canvas"), baseBg);
        QColor panel = Over(theme.role("surface.panel"), surface);
        QColor accent = Over(theme.role("accent"), panel);
        QColor border = Over(theme.role("control.border"), panel);
        QColor textPrimary = Over(theme.role("text.primary"), panel);
        QColor textSecondary = Over(theme.role("text.secondary"), panel);

        PressureLabPalette p;
        p.surfaceCanvas = surface;
        p.surfacePanel = panel;
        p.surfaceRaised = dark
            ? Mix(p.surfacePanel, textPrimary, 0.05)
            : Mix(p.surfacePanel, QColor(255, 255, 255, 255), 0.55);
        p.selectionBg = Mix(p.surfacePanel, accent, dark ? 0.17 : 0.08);
        p.controlBorder = border;
        p.divider = Mix(surface, border, 0.55);
        p.accent = accent;
        QColor onDark(28, 28, 30, 255);
        QColor onLight(248, 248, 250, 255);
        p.onAccent = Contrast(accent, onDark) >= Contrast(accent, onLight) ? onDark : onLight;
        p.textPrimary = textPrimary;
        p.textSecondary = textSecondary;
        p.textMuted = Mix(textSecondary, surface, 0.35);
        return p;
    }
};

class PressureLabItem final : public QQuickPaintedItem {
public:
    static constexpr double kTotalHeight = 266.0;
    static constexpr double kHeaderHeight = 30.0;
    static constexpr double kFooterHeight = 34.0;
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

    struct Layout {
        QRectF outer;
        QRectF leftPane;
        QRectF centerDivider;
        QRectF rightPane;

        QRectF leftHeader;
        QRectF curveStage;
        QRectF leftFooter;
        QRectF resetBtn;
        QRectF gammaBadge;
        QRectF presetRects[4];

        QRectF rightHeader;
        QRectF paperStage;
        QRectF rightFooter;
        QRectF nibGroup;
        QRectF nibRects[3];
        QRectF redrawBtn;
        QRectF clearBtn;
        QRectF meterRect;
    };

    explicit PressureLabItem(Actions actions, QQuickItem* parent = nullptr)
        : QQuickPaintedItem(parent), m_actions(std::move(actions)) {
        setAntialiasing(true);
        setOpaquePainting(false);
        setAcceptedMouseButtons(Qt::LeftButton);
        setAcceptHoverEvents(true);
        setImplicitWidth(640.0);
        setImplicitHeight(kTotalHeight);
        setHeight(kTotalHeight);

        m_clock.start();
        m_strokes.push_back(MakeDemoStroke(Nib::Cel));
        m_paperDirty = true;
    }

    static double Clamp(double v, double lo, double hi) {
        if (!std::isfinite(v)) return lo;
        return std::clamp(v, lo, hi);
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

    static QString FmtFixed(double v, int decimals) {
        if (!std::isfinite(v)) v = 0.0;
        return QString::number(v, 'f', decimals);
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

    void SyncProps(
        PressureLabPalette const& palette,
        bool pressureEnabled,
        bool simulatePressure,
        double incomingGamma,
        QString const& titleCurve,
        QString const& brushPencil,
        QString const& brushCel,
        QString const& brushInk,
        QString const& btnRedraw,
        QString const& btnClear,
        QString const& presetLight,
        QString const& presetLinear,
        QString const& presetHeavy,
        QString const& presetHard,
        QString const& lblRaw,
        QString const& lblMapped,
        QString const& lblWidth,
        QString const& lblTilt
    ) {
        bool paperNeedsRebuild = false;
        if (m_pressureEnabled != pressureEnabled) {
            m_pressureEnabled = pressureEnabled;
            paperNeedsRebuild = true;
        }
        m_simulatePressure = simulatePressure;
        m_pal = palette;

        double snapped = SnapGamma(incomingGamma);
        if (!m_draggingCurve && std::fabs(snapped - m_gamma) > 1e-4) {
            m_gamma = snapped;
            m_lastDispatchedGamma = snapped;
            paperNeedsRebuild = true;
        }

        m_titleCurve = titleCurve;
        m_nibLabels[0] = brushPencil;
        m_nibLabels[1] = brushCel;
        m_nibLabels[2] = brushInk;
        m_btnRedraw = btnRedraw;
        m_btnClear = btnClear;
        m_presetLabels[0] = presetLight;
        m_presetLabels[1] = presetLinear;
        m_presetLabels[2] = presetHeavy;
        m_presetLabels[3] = presetHard;
        m_lblRaw = lblRaw;
        m_lblMapped = lblMapped;
        m_lblWidth = lblWidth;
        m_lblTilt = lblTilt;

        if (paperNeedsRebuild) {
            m_paperDirty = true;
        }
        update();
    }

    void paint(QPainter* painter) override {
        if (!painter) return;
        double const w = width();
        double const h = height();
        if (w < 8.0 || h < 8.0) return;

        painter->setRenderHint(QPainter::Antialiasing, true);
        painter->setRenderHint(QPainter::TextAntialiasing, true);

        Layout lay = ComputeLayout(w, h);

        // Outer clipped rounded container (2px radius, 1px crisp border)
        QPainterPath outerClip;
        outerClip.addRoundedRect(lay.outer, 2.0, 2.0);
        painter->save();
        painter->setClipPath(outerClip);

        painter->fillRect(lay.outer, m_pal.surfaceCanvas);

        // Center 1px vertical divider
        painter->fillRect(lay.centerDivider, m_pal.controlBorder);

        // Left pane (dimmed to 0.45 opacity when pressure is disabled)
        painter->save();
        if (!m_pressureEnabled) {
            painter->setOpacity(0.45);
        }
        PaintLeftHeader(painter, lay);
        PaintCurveStage(painter, lay);
        PaintLeftFooter(painter, lay);
        painter->restore();

        // Right pane
        PaintRightHeader(painter, lay);
        PaintPaperStage(painter, lay);
        PaintRightFooter(painter, lay);

        painter->restore();

        // Outer 1px border
        QPen borderPen(m_pal.controlBorder, 1.0);
        painter->setPen(borderPen);
        painter->setBrush(Qt::NoBrush);
        painter->drawRoundedRect(lay.outer.adjusted(0.5, 0.5, -0.5, -0.5), 2.0, 2.0);
    }

protected:
    void geometryChange(QRectF const& newGeometry, QRectF const& oldGeometry) override {
        QQuickPaintedItem::geometryChange(newGeometry, oldGeometry);
        if (std::fabs(newGeometry.width() - oldGeometry.width()) >= 0.5 ||
            std::fabs(newGeometry.height() - oldGeometry.height()) >= 0.5) {
            m_paperDirty = true;
            update();
        }
    }

    bool event(QEvent* ev) override {
        if (!ev) return QQuickPaintedItem::event(ev);
        switch (ev->type()) {
        case QEvent::TabletPress: {
            auto* te = static_cast<QTabletEvent*>(ev);
            if (HandleTabletPress(te)) {
                te->accept();
                return true;
            }
            break;
        }
        case QEvent::TabletMove: {
            auto* te = static_cast<QTabletEvent*>(ev);
            if (HandleTabletMove(te)) {
                te->accept();
                return true;
            }
            break;
        }
        case QEvent::TabletRelease: {
            auto* te = static_cast<QTabletEvent*>(ev);
            if (HandleTabletRelease(te)) {
                te->accept();
                return true;
            }
            break;
        }
        default:
            break;
        }
        return QQuickPaintedItem::event(ev);
    }

    void hoverEnterEvent(QHoverEvent* event) override {
        if (!event) return;
        UpdateHoverState(event->position());
    }

    void hoverMoveEvent(QHoverEvent* event) override {
        if (!event) return;
        UpdateHoverState(event->position());
    }

    void hoverLeaveEvent(QHoverEvent*) override {
        bool changed = m_hoveringCurve || m_hoverReset || m_hoverRedraw || m_hoverClear ||
                       m_hoverPreset != -1 || m_hoverNib != -1;
        m_hoveringCurve = false;
        m_hoverReset = false;
        m_hoverRedraw = false;
        m_hoverClear = false;
        m_hoverPreset = -1;
        m_hoverNib = -1;
        setCursor(Qt::ArrowCursor);
        if (changed) update();
    }

    void mousePressEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            return;
        }
        // Ignore synthetic mouse events emitted by Qt while a real tablet stroke is active.
        if (m_tabletActive && event->source() != Qt::MouseEventNotSynthesized) {
            event->accept();
            return;
        }

        QPointF pos = event->position();
        Layout lay = ComputeLayout(width(), height());
        int64_t nowUs = NowUs();

        // Reset gamma button
        if (lay.resetBtn.contains(pos)) {
            SetGammaInteractive(1.00, true, nowUs);
            event->accept();
            return;
        }

        // Preset buttons
        for (int i = 0; i < 4; ++i) {
            if (lay.presetRects[i].contains(pos)) {
                SetGammaInteractive(kPresets[i], true, nowUs);
                event->accept();
                return;
            }
        }

        // Nib selector cells
        for (int i = 0; i < 3; ++i) {
            if (lay.nibRects[i].contains(pos)) {
                Nib nibVal = static_cast<Nib>(i);
                m_selectedNib = nibVal;
                if (m_strokes.size() == 1 && m_strokes[0].isDemo) {
                    m_strokes[0].nib = nibVal;
                    m_paperDirty = true;
                }
                update();
                event->accept();
                return;
            }
        }

        // Redraw button
        if (lay.redrawBtn.contains(pos)) {
            if (m_strokes.empty()) {
                m_strokes.push_back(MakeDemoStroke(m_selectedNib));
                m_lastTelRaw = 0.62;
                m_lastTelTilt = 0.0;
            } else {
                for (auto& s : m_strokes) {
                    if (s.isDemo) s.nib = m_selectedNib;
                }
            }
            m_paperDirty = true;
            update();
            event->accept();
            return;
        }

        // Clear button
        if (lay.clearBtn.contains(pos)) {
            m_strokes.clear();
            m_activeStrokeIdx = -1;
            m_hasLiveTracking = false;
            m_lastTelRaw = 0.0;
            m_lastTelTilt = 0.0;
            m_paperDirty = true;
            update();
            event->accept();
            return;
        }

        // Curve stage drag
        if (lay.curveStage.contains(pos)) {
            m_draggingCurve = true;
            double g = GammaFromCurvePoint(pos.x() - lay.curveStage.left(), pos.y() - lay.curveStage.top(),
                                           lay.curveStage.width(), lay.curveStage.height());
            SetGammaInteractive(g, false, nowUs);
            event->accept();
            return;
        }

        // Paper stage mouse drawing
        if (lay.paperStage.contains(pos)) {
            BeginPaperStroke(pos.x() - lay.paperStage.left(), pos.y() - lay.paperStage.top(),
                             lay.paperStage.width(), lay.paperStage.height(),
                             false, 0.0, 0.0, nowUs);
            event->accept();
            return;
        }
    }

    void mouseMoveEvent(QMouseEvent* event) override {
        if (!event) return;
        if (m_tabletActive && event->source() != Qt::MouseEventNotSynthesized) {
            event->accept();
            return;
        }
        QPointF pos = event->position();
        Layout lay = ComputeLayout(width(), height());
        int64_t nowUs = NowUs();

        if (m_draggingCurve) {
            double g = GammaFromCurvePoint(pos.x() - lay.curveStage.left(), pos.y() - lay.curveStage.top(),
                                           lay.curveStage.width(), lay.curveStage.height());
            SetGammaInteractive(g, false, nowUs);
            event->accept();
            return;
        }

        if (m_activeStrokeIdx >= 0 && !m_tabletActive) {
            ContinuePaperStroke(pos.x() - lay.paperStage.left(), pos.y() - lay.paperStage.top(),
                                lay.paperStage.width(), lay.paperStage.height(),
                                false, 0.0, 0.0, nowUs);
            event->accept();
            return;
        }
    }

    void mouseReleaseEvent(QMouseEvent* event) override {
        if (!event) return;
        if (m_tabletActive && event->source() != Qt::MouseEventNotSynthesized) {
            event->accept();
            return;
        }
        QPointF pos = event->position();
        Layout lay = ComputeLayout(width(), height());
        int64_t nowUs = NowUs();

        if (m_draggingCurve) {
            m_draggingCurve = false;
            double g = GammaFromCurvePoint(pos.x() - lay.curveStage.left(), pos.y() - lay.curveStage.top(),
                                           lay.curveStage.width(), lay.curveStage.height());
            SetGammaInteractive(g, true, nowUs);
            event->accept();
            return;
        }

        if (m_activeStrokeIdx >= 0 && !m_tabletActive) {
            FinishPaperStroke(pos.x() - lay.paperStage.left(), pos.y() - lay.paperStage.top());
            event->accept();
            return;
        }
    }

    void wheelEvent(QWheelEvent* event) override {
        if (!event) return;
        Layout lay = ComputeLayout(width(), height());
        if (!lay.curveStage.contains(event->position())) {
            event->ignore();
            return;
        }
        int delta = event->angleDelta().y();
        if (delta == 0) delta = event->pixelDelta().y();
        if (delta == 0) return;
        double step = delta > 0 ? -0.05 : 0.05;
        SetGammaInteractive(m_gamma + step, true, NowUs());
        event->accept();
    }

private:
    int64_t NowUs() const {
        return m_clock.nsecsElapsed() / 1000;
    }

    QFont UiFont(double px, bool bold = false) const {
        QFont f;
        f.setPixelSize(static_cast<int>(std::lround(px)));
        if (bold) f.setWeight(QFont::Medium);
        return f;
    }

    QFont MonoFont(double px) const {
        QFont f(QStringLiteral("monospace"));
        f.setStyleHint(QFont::Monospace);
        f.setPixelSize(static_cast<int>(std::lround(px)));
        return f;
    }

    Layout ComputeLayout(double w, double h) const {
        Layout lay{};
        lay.outer = QRectF(0.0, 0.0, w, h);
        double innerX = 1.0;
        double innerY = 1.0;
        double innerW = std::max(2.0, w - 2.0);
        double innerH = std::max(2.0, h - 2.0);

        double leftW = std::floor((innerW - 1.0) * 0.5);
        double rightX = innerX + leftW + 1.0;
        double rightW = std::max(1.0, innerW - leftW - 1.0);

        lay.leftPane = QRectF(innerX, innerY, leftW, innerH);
        lay.centerDivider = QRectF(innerX + leftW, innerY, 1.0, innerH);
        lay.rightPane = QRectF(rightX, innerY, rightW, innerH);

        double stageH = std::max(20.0, innerH - kHeaderHeight - 1.0 - 1.0 - kFooterHeight);

        // Left pane vertical splits
        lay.leftHeader = QRectF(lay.leftPane.left(), innerY, leftW, kHeaderHeight);
        lay.curveStage = QRectF(lay.leftPane.left(), innerY + kHeaderHeight + 1.0, leftW, stageH);
        lay.leftFooter = QRectF(lay.leftPane.left(), lay.curveStage.bottom() + 1.0, leftW, kFooterHeight);

        // Left header controls
        lay.resetBtn = QRectF(lay.leftHeader.right() - 7.0 - 22.0,
                              lay.leftHeader.top() + (kHeaderHeight - 22.0) * 0.5,
                              22.0, 22.0);
        QFontMetricsF monoFm(MonoFont(11.5));
        QString gammaStr = QStringLiteral("γ ") + FmtFixed(m_gamma, 2);
        double badgeW = std::max(46.0, monoFm.horizontalAdvance(gammaStr) + 12.0);
        lay.gammaBadge = QRectF(lay.resetBtn.left() - 5.0 - badgeW,
                                lay.leftHeader.top() + (kHeaderHeight - 20.0) * 0.5,
                                badgeW, 20.0);

        // Left footer 4 equal preset cells with 1px dividers
        double availPresetW = std::max(4.0, leftW - 3.0);
        double cellW = availPresetW / 4.0;
        double cx = lay.leftFooter.left();
        for (int i = 0; i < 4; ++i) {
            double cw = (i == 3) ? (lay.leftFooter.right() - cx) : std::floor(cellW);
            lay.presetRects[i] = QRectF(cx, lay.leftFooter.top(), std::max(1.0, cw), kFooterHeight);
            cx += cw + 1.0;
        }

        // Right pane vertical splits
        lay.rightHeader = QRectF(lay.rightPane.left(), innerY, rightW, kHeaderHeight);
        lay.paperStage = QRectF(lay.rightPane.left(), innerY + kHeaderHeight + 1.0, rightW, stageH);
        lay.rightFooter = QRectF(lay.rightPane.left(), lay.paperStage.bottom() + 1.0, rightW, kFooterHeight);

        // Right header: segmented nib control on left, Redraw + Clear on right
        QFontMetricsF uiFm(UiFont(11.5));
        double nibX = lay.rightHeader.left() + 8.0;
        double nibY = lay.rightHeader.top() + (kHeaderHeight - 20.0) * 0.5;
        double totalNibW = 0.0;
        for (int i = 0; i < 3; ++i) {
            double nw = std::max(34.0, uiFm.horizontalAdvance(m_nibLabels[i]) + 16.0);
            lay.nibRects[i] = QRectF(nibX + totalNibW, nibY, nw, 20.0);
            totalNibW += nw + (i < 2 ? 1.0 : 0.0);
        }
        lay.nibGroup = QRectF(nibX, nibY, totalNibW, 20.0);

        double clearW = std::max(36.0, uiFm.horizontalAdvance(m_btnClear) + 14.0);
        double redrawW = std::max(36.0, uiFm.horizontalAdvance(m_btnRedraw) + 14.0);
        double btnY = lay.rightHeader.top() + (kHeaderHeight - 22.0) * 0.5;
        lay.clearBtn = QRectF(lay.rightHeader.right() - 8.0 - clearW, btnY, clearW, 22.0);
        lay.redrawBtn = QRectF(lay.clearBtn.left() - 5.0 - redrawW, btnY, redrawW, 22.0);

        // Right footer meter box
        lay.meterRect = QRectF(lay.rightFooter.left() + 8.0,
                               lay.rightFooter.top() + (kFooterHeight - 10.0) * 0.5,
                               34.0, 10.0);
        return lay;
    }

    void UpdateHoverState(QPointF const& pos) {
        Layout lay = ComputeLayout(width(), height());
        bool nextCurve = lay.curveStage.contains(pos);
        bool nextReset = lay.resetBtn.contains(pos);
        bool nextRedraw = lay.redrawBtn.contains(pos);
        bool nextClear = lay.clearBtn.contains(pos);
        int nextPreset = -1;
        for (int i = 0; i < 4; ++i) {
            if (lay.presetRects[i].contains(pos)) {
                nextPreset = i;
                break;
            }
        }
        int nextNib = -1;
        for (int i = 0; i < 3; ++i) {
            if (lay.nibRects[i].contains(pos)) {
                nextNib = i;
                break;
            }
        }

        if (lay.paperStage.contains(pos)) {
            setCursor(Qt::CrossCursor);
        } else if (nextCurve || nextReset || nextRedraw || nextClear || nextPreset != -1 || nextNib != -1) {
            setCursor(Qt::PointingHandCursor);
        } else {
            setCursor(Qt::ArrowCursor);
        }

        if (nextCurve != m_hoveringCurve || nextReset != m_hoverReset ||
            nextRedraw != m_hoverRedraw || nextClear != m_hoverClear ||
            nextPreset != m_hoverPreset || nextNib != m_hoverNib) {
            m_hoveringCurve = nextCurve;
            m_hoverReset = nextReset;
            m_hoverRedraw = nextRedraw;
            m_hoverClear = nextClear;
            m_hoverPreset = nextPreset;
            m_hoverNib = nextNib;
            update();
        }
    }

    void PaintLeftHeader(QPainter* p, Layout const& lay) const {
        p->fillRect(lay.leftHeader, m_pal.surfacePanel);
        p->fillRect(QRectF(lay.leftHeader.left(), lay.leftHeader.bottom(), lay.leftHeader.width(), 1.0),
                    m_pal.controlBorder);

        // Title
        QRectF titleRect(lay.leftHeader.left() + 9.0, lay.leftHeader.top(),
                         std::max(0.0, lay.gammaBadge.left() - lay.leftHeader.left() - 15.0),
                         lay.leftHeader.height());
        p->setFont(UiFont(12.5));
        p->setPen(m_pal.textPrimary);
        p->drawText(titleRect, Qt::AlignVCenter | Qt::AlignLeft, m_titleCurve);

        // Gamma badge
        p->setPen(QPen(m_pal.controlBorder, 1.0));
        p->setBrush(m_pal.surfaceRaised);
        p->drawRoundedRect(lay.gammaBadge.adjusted(0.5, 0.5, -0.5, -0.5), 2.0, 2.0);
        p->setFont(MonoFont(11.5));
        p->setPen(m_pal.textPrimary);
        p->drawText(lay.gammaBadge, Qt::AlignCenter, QStringLiteral("γ ") + FmtFixed(m_gamma, 2));

        // Reset button
        if (m_hoverReset) {
            p->setPen(QPen(m_pal.controlBorder, 1.0));
            p->setBrush(m_pal.surfaceRaised);
            p->drawRoundedRect(lay.resetBtn.adjusted(0.5, 0.5, -0.5, -0.5), 2.0, 2.0);
        }
        p->setFont(UiFont(13.0));
        p->setPen(m_hoverReset ? m_pal.textPrimary : m_pal.textSecondary);
        p->drawText(lay.resetBtn, Qt::AlignCenter, QStringLiteral("↺"));
    }

    void PaintCurveStage(QPainter* p, Layout const& lay) const {
        QRectF const& r = lay.curveStage;
        p->fillRect(r, m_pal.surfaceCanvas);

        double pL = r.left() + kPadL;
        double pT = r.top() + kPadT;
        double pR = r.right() - kPadR;
        double pB = r.bottom() - kPadB;
        double pW = std::max(16.0, pR - pL);
        double pH = std::max(16.0, pB - pT);

        // 4x4 grid lines
        p->setPen(QPen(m_pal.divider, 1.0));
        for (int step = 1; step <= 3; ++step) {
            double f = static_cast<double>(step) / 4.0;
            double gx = std::round(pL + f * pW) + 0.5;
            double gy = std::round(pT + f * pH) + 0.5;
            p->drawLine(QPointF(gx, pT), QPointF(gx, pB));
            p->drawLine(QPointF(pL, gy), QPointF(pR, gy));
        }

        // Plot frame
        p->setPen(QPen(m_pal.controlBorder, 1.0));
        p->setBrush(Qt::NoBrush);
        p->drawRect(QRectF(pL, pT, pW, pH));

        // Axis tick labels
        p->setFont(MonoFont(10.0));
        p->setPen(m_pal.textMuted);
        p->drawText(QRectF(r.left() + 2.0, pT - 5.0, kPadL - 6.0, 12.0), Qt::AlignRight | Qt::AlignVCenter, QStringLiteral("1"));
        p->drawText(QRectF(r.left() + 2.0, pT + pH * 0.5 - 6.0, kPadL - 6.0, 12.0), Qt::AlignRight | Qt::AlignVCenter, QStringLiteral(".5"));
        p->drawText(QRectF(r.left() + 2.0, pB - 7.0, kPadL - 6.0, 12.0), Qt::AlignRight | Qt::AlignVCenter, QStringLiteral("0"));
        p->drawText(QRectF(pL - 2.0, pB + 4.0, 26.0, 13.0), Qt::AlignLeft | Qt::AlignVCenter, QStringLiteral("0.0"));
        p->drawText(QRectF(pL + pW * 0.5 - 14.0, pB + 4.0, 28.0, 13.0), Qt::AlignCenter, QStringLiteral("0.5"));
        p->drawText(QRectF(pR - 24.0, pB + 4.0, 26.0, 13.0), Qt::AlignRight | Qt::AlignVCenter, QStringLiteral("1.0"));

        // Diagonal y = x dashed line
        {
            QColor diagCol = m_pal.textMuted;
            diagCol.setAlphaF(0.65);
            QPen diagPen(diagCol, 1.0);
            diagPen.setDashPattern({4.0, 4.0});
            p->setPen(diagPen);
            p->drawLine(QPointF(pL, pB), QPointF(pR, pT));
        }

        // Curve path + translucent area fill beneath y = x^gamma
        constexpr int kSteps = 64;
        QPainterPath curvePath;
        QPainterPath areaPath;
        curvePath.moveTo(pL, pB);
        areaPath.moveTo(pL, pB);
        for (int i = 1; i <= kSteps; ++i) {
            double nx = static_cast<double>(i) / static_cast<double>(kSteps);
            double ny = std::pow(nx, m_gamma);
            double cx = pL + nx * pW;
            double cy = pB - ny * pH;
            curvePath.lineTo(cx, cy);
            areaPath.lineTo(cx, cy);
        }
        areaPath.lineTo(pR, pB);
        areaPath.closeSubpath();

        QColor areaCol = m_pal.accent;
        areaCol.setAlphaF(0.09);
        p->fillPath(areaPath, areaCol);

        QPen curvePen(m_pal.accent, 2.0, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
        p->setPen(curvePen);
        p->setBrush(Qt::NoBrush);
        p->drawPath(curvePath);

        // Handle crosshair & hollow ring at x = 0.5
        double hx = pL + 0.5 * pW;
        double hy = pB - std::pow(0.5, m_gamma) * pH;
        {
            QColor crossCol = m_pal.textMuted;
            crossCol.setAlphaF(0.50);
            QPen crossPen(crossCol, 1.0);
            crossPen.setDashPattern({2.0, 3.0});
            p->setPen(crossPen);
            p->drawLine(QPointF(hx, pT), QPointF(hx, pB));
            p->drawLine(QPointF(pL, hy), QPointF(pR, hy));
        }
        if (m_draggingCurve || m_hoveringCurve) {
            QColor halo = m_pal.accent;
            halo.setAlphaF(m_draggingCurve ? 0.18 : 0.11);
            double hr = m_draggingCurve ? 11.0 : 9.5;
            p->setPen(Qt::NoPen);
            p->setBrush(halo);
            p->drawEllipse(QPointF(hx, hy), hr, hr);
        }
        p->setPen(QPen(m_pal.accent, 2.0));
        p->setBrush(m_pal.surfaceCanvas);
        p->drawEllipse(QPointF(hx, hy), 6.5, 6.5);
        p->setPen(Qt::NoPen);
        p->setBrush(m_pal.accent);
        p->drawEllipse(QPointF(hx, hy), 2.2, 2.2);

        // Live stylus tracking dot + projection hairlines
        if (m_hasLiveTracking) {
            double tx = pL + Clamp(m_liveRaw, 0.0, 1.0) * pW;
            double ty = pB - Clamp(m_liveMapped, 0.0, 1.0) * pH;
            QColor projCol = m_pal.accent;
            projCol.setAlphaF(0.60);
            QPen projPen(projCol, 1.0);
            projPen.setDashPattern({3.0, 2.0});
            p->setPen(projPen);
            p->drawLine(QPointF(tx, ty), QPointF(tx, pB));
            p->drawLine(QPointF(pL, ty), QPointF(tx, ty));

            QColor dotHalo = m_pal.accent;
            dotHalo.setAlphaF(0.22);
            p->setPen(Qt::NoPen);
            p->setBrush(dotHalo);
            p->drawEllipse(QPointF(tx, ty), 8.0, 8.0);
            p->setBrush(m_pal.accent);
            p->drawEllipse(QPointF(tx, ty), 3.5, 3.5);
        }
    }

    void PaintLeftFooter(QPainter* p, Layout const& lay) const {
        p->fillRect(QRectF(lay.leftFooter.left(), lay.leftFooter.top() - 1.0, lay.leftFooter.width(), 1.0),
                    m_pal.controlBorder);
        p->fillRect(lay.leftFooter, m_pal.surfacePanel);

        static char const* const kPresetNums[4] = {"0.65", "1.00", "1.55", "2.20"};
        QFont labelFont = UiFont(11.5);
        QFont numFont = MonoFont(10.5);
        QFontMetricsF lFm(labelFont);
        QFontMetricsF nFm(numFont);

        for (int i = 0; i < 4; ++i) {
            QRectF const& cr = lay.presetRects[i];
            bool active = std::fabs(m_gamma - kPresets[i]) < 0.03;
            bool hovered = (m_hoverPreset == i);
            if (active) {
                p->fillRect(cr, m_pal.selectionBg);
                p->fillRect(QRectF(cr.left(), cr.top(), cr.width(), 2.0), m_pal.accent);
            } else if (hovered) {
                p->fillRect(cr, m_pal.surfaceRaised);
            }

            QString lbl = m_presetLabels[i];
            QString num = QString::fromLatin1(kPresetNums[i]);
            double lw = lFm.horizontalAdvance(lbl);
            double nw = nFm.horizontalAdvance(num);
            double totalW = lw + 3.0 + nw;
            double startX = cr.left() + (cr.width() - totalW) * 0.5;

            p->setFont(labelFont);
            p->setPen(active ? m_pal.textPrimary : m_pal.textSecondary);
            p->drawText(QRectF(startX, cr.top(), lw + 2.0, cr.height()),
                        Qt::AlignVCenter | Qt::AlignLeft, lbl);

            p->setFont(numFont);
            p->setPen(active ? m_pal.textPrimary : m_pal.textMuted);
            p->drawText(QRectF(startX + lw + 3.0, cr.top(), nw + 2.0, cr.height()),
                        Qt::AlignVCenter | Qt::AlignLeft, num);

            if (i < 3) {
                p->fillRect(QRectF(cr.right(), cr.top(), 1.0, cr.height()), m_pal.controlBorder);
            }
        }
    }

    void PaintRightHeader(QPainter* p, Layout const& lay) const {
        p->fillRect(lay.rightHeader, m_pal.surfacePanel);
        p->fillRect(QRectF(lay.rightHeader.left(), lay.rightHeader.bottom(), lay.rightHeader.width(), 1.0),
                    m_pal.controlBorder);

        // Segmented nib selector
        QPainterPath nibClip;
        nibClip.addRoundedRect(lay.nibGroup, 2.0, 2.0);
        p->save();
        p->setClipPath(nibClip);
        p->fillRect(lay.nibGroup, m_pal.surfaceCanvas);
        p->setFont(UiFont(11.5));
        for (int i = 0; i < 3; ++i) {
            bool active = static_cast<int>(m_selectedNib) == i;
            if (active) {
                p->fillRect(lay.nibRects[i], m_pal.accent);
            } else if (m_hoverNib == i) {
                p->fillRect(lay.nibRects[i], m_pal.surfaceRaised);
            }
            p->setPen(active ? m_pal.onAccent : m_pal.textSecondary);
            p->drawText(lay.nibRects[i], Qt::AlignCenter, m_nibLabels[i]);
            if (i < 2) {
                p->fillRect(QRectF(lay.nibRects[i].right(), lay.nibGroup.top(), 1.0, lay.nibGroup.height()),
                            m_pal.controlBorder);
            }
        }
        p->restore();
        p->setPen(QPen(m_pal.controlBorder, 1.0));
        p->setBrush(Qt::NoBrush);
        p->drawRoundedRect(lay.nibGroup.adjusted(0.5, 0.5, -0.5, -0.5), 2.0, 2.0);

        // Redraw & Clear buttons
        auto paintBtn = [&](QRectF const& br, QString const& text, bool hovered) {
            p->setPen(QPen(m_pal.controlBorder, 1.0));
            p->setBrush(hovered ? m_pal.selectionBg : m_pal.surfaceRaised);
            p->drawRoundedRect(br.adjusted(0.5, 0.5, -0.5, -0.5), 2.0, 2.0);
            p->setFont(UiFont(11.5));
            p->setPen(m_pal.textPrimary);
            p->drawText(br, Qt::AlignCenter, text);
        };
        paintBtn(lay.redrawBtn, m_btnRedraw, m_hoverRedraw);
        paintBtn(lay.clearBtn, m_btnClear, m_hoverClear);
    }

    void StampSegmentOnPaper(QPainter& pp, double w, double h,
                             StrokePoint const& p0, StrokePoint const& p1, Nib nib) const {
        double x0 = p0.nx * w;
        double y0 = p0.ny * h;
        double x1 = p1.nx * w;
        double y1 = p1.ny * h;
        double m0 = MapPressure(p0.raw, m_gamma, m_pressureEnabled);
        double m1 = MapPressure(p1.raw, m_gamma, m_pressureEnabled);
        double w0 = WidthFor(m0, nib);
        double w1 = WidthFor(m1, nib);
        double dx = x1 - x0;
        double dy = y1 - y0;
        double dist = std::hypot(dx, dy);
        int steps = std::max(1, static_cast<int>(std::ceil(dist / 1.4)));

        pp.setPen(Qt::NoPen);
        for (int i = 0; i <= steps; ++i) {
            double t = static_cast<double>(i) / static_cast<double>(steps);
            double x = x0 + dx * t;
            double y = y0 + dy * t;
            double bw = w0 + (w1 - w0) * t;
            double m = m0 + (m1 - m0) * t;
            if (nib == Nib::Pencil) {
                double a = 0.20 + m * 0.72;
                QColor core(26, 26, 28);
                core.setAlphaF(std::clamp(a, 0.0, 1.0));
                pp.setBrush(core);
                pp.drawEllipse(QPointF(x, y), bw * 0.5, bw * 0.5);
                double rawG = std::sin(x * 12.9898 + y * 78.233) * 43758.5453;
                double grain = rawG - std::trunc(rawG);
                if (std::fabs(grain) > 0.35) {
                    QColor gc(40, 40, 44);
                    gc.setAlphaF(std::clamp(a * 0.45, 0.0, 1.0));
                    pp.fillRect(QRectF(x + grain * bw * 0.6, y - grain * bw * 0.5, 1.0, 1.0), gc);
                }
            } else if (nib == Nib::Ink) {
                QColor bleed(12, 12, 14);
                bleed.setAlphaF(0.12);
                pp.setBrush(bleed);
                pp.drawEllipse(QPointF(x, y), bw * 0.58, bw * 0.58);
                pp.setBrush(QColor(13, 13, 15, 255));
                pp.drawEllipse(QPointF(x, y), bw * 0.48, bw * 0.48);
            } else {
                pp.setBrush(QColor(17, 17, 19, 255));
                pp.drawEllipse(QPointF(x, y), bw * 0.5, bw * 0.5);
            }
        }
    }

    void EnsurePaperCache(QRectF const& paperRect) {
        double dpr = window() ? std::max(1.0, window()->effectiveDevicePixelRatio()) : 1.0;
        int pw = std::clamp(static_cast<int>(std::lround(paperRect.width() * dpr)), 32, 2048);
        int ph = std::clamp(static_cast<int>(std::lround(paperRect.height() * dpr)), 32, 2048);

        if (m_paperCache.isNull() || m_paperCache.width() != pw || m_paperCache.height() != ph ||
            std::fabs(m_paperCacheDpr - dpr) > 1e-3) {
            m_paperCache = QImage(pw, ph, QImage::Format_ARGB32_Premultiplied);
            m_paperCache.setDevicePixelRatio(dpr);
            m_paperCacheDpr = dpr;
            m_paperDirty = true;
        }
        if (!m_paperDirty) return;

        m_paperCache.fill(QColor(255, 255, 255, 255));
        QPainter pp(&m_paperCache);
        pp.setRenderHint(QPainter::Antialiasing, true);

        double lw = paperRect.width();
        double lh = paperRect.height();

        // Faint center crosshair
        QColor guide(0, 0, 0);
        guide.setAlphaF(0.055);
        pp.setPen(QPen(guide, 1.0));
        pp.drawLine(QPointF(0.0, lh * 0.5), QPointF(lw, lh * 0.5));
        pp.drawLine(QPointF(lw * 0.5, 0.0), QPointF(lw * 0.5, lh));

        for (auto const& s : m_strokes) {
            if (s.points.empty()) continue;
            if (s.points.size() == 1) {
                StampSegmentOnPaper(pp, lw, lh, s.points[0], s.points[0], s.nib);
            } else {
                for (size_t i = 1; i < s.points.size(); ++i) {
                    StampSegmentOnPaper(pp, lw, lh, s.points[i - 1], s.points[i], s.nib);
                }
            }
        }
        m_paperDirty = false;
    }

    void PaintPaperStage(QPainter* p, Layout const& lay) {
        EnsurePaperCache(lay.paperStage);
        p->setRenderHint(QPainter::SmoothPixmapTransform, true);
        p->drawImage(lay.paperStage, m_paperCache);
    }

    void PaintRightFooter(QPainter* p, Layout const& lay) const {
        p->fillRect(QRectF(lay.rightFooter.left(), lay.rightFooter.top() - 1.0, lay.rightFooter.width(), 1.0),
                    m_pal.controlBorder);
        p->fillRect(lay.rightFooter, m_pal.surfacePanel);

        double r = Clamp(m_lastTelRaw, 0.0, 1.0);
        double m = r > 0.0 ? MapPressure(r, m_gamma, m_pressureEnabled) : 0.0;
        double bw = r > 0.0 ? WidthFor(m, m_selectedNib) : 0.0;

        // Dual bar meter
        QRectF const& mr = lay.meterRect;
        p->fillRect(mr, m_pal.surfaceCanvas);
        double rawW = std::max(0.0, (mr.width() - 2.0) * r);
        double mapW = std::max(0.0, (mr.width() - 2.0) * m);
        p->fillRect(QRectF(mr.left() + 1.0, mr.top() + 1.0, rawW, 3.0), m_pal.textMuted);
        p->fillRect(QRectF(mr.left() + 1.0, mr.top() + 6.0, mapW, 3.0), m_pal.accent);
        p->fillRect(QRectF(mr.left() + mr.width() * 0.5, mr.top(), 1.0, mr.height()), m_pal.divider);
        p->setPen(QPen(m_pal.controlBorder, 1.0));
        p->setBrush(Qt::NoBrush);
        p->drawRoundedRect(mr.adjusted(0.5, 0.5, -0.5, -0.5), 1.0, 1.0);

        // Telemetry text
        QString leftStr = m_lblRaw + QStringLiteral(" ") + FmtFixed(r, 2)
            + QStringLiteral(" → ") + m_lblMapped + QStringLiteral(" ") + FmtFixed(m, 2);
        QString rightStr = m_lblWidth + QStringLiteral(" ") + FmtFixed(bw, 1) + QStringLiteral("px · ")
            + m_lblTilt + QStringLiteral(" ") + QString::number(static_cast<int>(std::lround(m_lastTelTilt)))
            + QStringLiteral("°");

        QFont tf = MonoFont(10.5);
        QFontMetricsF tfm(tf);
        p->setFont(tf);
        p->setPen(m_pal.textSecondary);

        double rightStrW = tfm.horizontalAdvance(rightStr) + 2.0;
        double rightTextX = std::max(mr.right() + 6.0, lay.rightFooter.right() - 8.0 - rightStrW);
        QRectF leftTextRect(mr.right() + 6.0, lay.rightFooter.top(),
                            std::max(0.0, rightTextX - (mr.right() + 12.0)), lay.rightFooter.height());
        QRectF rightTextRect(rightTextX, lay.rightFooter.top(),
                             lay.rightFooter.right() - 8.0 - rightTextX, lay.rightFooter.height());
        p->drawText(leftTextRect, Qt::AlignVCenter | Qt::AlignLeft, leftStr);
        p->drawText(rightTextRect, Qt::AlignVCenter | Qt::AlignRight, rightStr);
    }

    double GammaFromCurvePoint(double x, double y, double stageW, double stageH) const {
        double pW = std::max(24.0, stageW - kPadL - kPadR);
        double pH = std::max(24.0, stageH - kPadT - kPadB);
        double nx = Clamp((x - kPadL) / pW, 0.12, 0.88);
        double ny = Clamp(1.0 - (y - kPadT) / pH, 0.03, 0.97);
        return SnapGamma(std::log(ny) / std::log(nx));
    }

    void SetGammaInteractive(double value, bool forceCommit, int64_t nowUs) {
        double next = SnapGamma(value);
        if (std::fabs(next - m_gamma) > 1e-5) {
            m_gamma = next;
            m_paperDirty = true;
            update();
        }
        if (forceCommit ||
            (std::fabs(next - m_lastDispatchedGamma) > 1e-5 &&
             (nowUs < m_lastGammaDispatchUs || (nowUs - m_lastGammaDispatchUs) >= 25000LL))) {
            m_lastDispatchedGamma = next;
            m_lastGammaDispatchUs = nowUs;
            if (m_actions.set_curve_gamma) {
                m_actions.set_curve_gamma(next);
            }
        }
    }

    void EmitDiag(char const* kind, double x, double y, double raw, double mapped, double tiltDeg) const {
        if (!m_actions.set_diag_entry) return;
        QString msg = QStringLiteral("STYLUS ") + QString::fromLatin1(kind)
            + QStringLiteral(" (") + FmtFixed(x, 1) + QStringLiteral(",") + FmtFixed(y, 1)
            + QStringLiteral(") p=") + FmtFixed(Clamp(raw, 0.0, 1.0), 2)
            + QStringLiteral("->") + FmtFixed(Clamp(mapped, 0.0, 1.0), 2)
            + QStringLiteral(" tilt=") + QString::number(static_cast<int>(std::lround(tiltDeg)))
            + QStringLiteral("°");
        m_actions.set_diag_entry(msg);
    }

    void BeginPaperStroke(double x, double y, double stageW, double stageH,
                          bool isPen, double penPressure, double penTiltDeg, int64_t tsUs) {
        double raw = 0.18;
        double tiltDeg = 0.0;
        if (isPen) {
            raw = Clamp(penPressure, 0.01, 1.0);
            tiltDeg = Clamp(penTiltDeg, 0.0, 90.0);
        } else if (!m_pressureEnabled && !m_simulatePressure) {
            raw = 1.0;
        } else {
            m_simSmoothPressure = 0.16;
            raw = 0.18;
        }

        double mapped = MapPressure(raw, m_gamma, m_pressureEnabled);
        double nx = Clamp(x / std::max(1.0, stageW), 0.0, 1.0);
        double ny = Clamp(y / std::max(1.0, stageH), 0.0, 1.0);

        Stroke s;
        s.nib = m_selectedNib;
        s.isDemo = false;
        s.points.push_back(StrokePoint{nx, ny, raw, tiltDeg});
        m_strokes.push_back(std::move(s));
        m_activeStrokeIdx = static_cast<int>(m_strokes.size()) - 1;

        m_strokeStartUs = tsUs;
        m_lastPointUs = tsUs;
        m_lastPaperX = x;
        m_lastPaperY = y;
        m_peakRaw = raw;
        m_peakTiltDeg = tiltDeg;

        m_hasLiveTracking = true;
        m_liveRaw = raw;
        m_liveMapped = mapped;
        m_lastTelRaw = raw;
        m_lastTelTilt = tiltDeg;

        // Stamp initial dot incrementally if cache is clean
        if (!m_paperDirty && !m_paperCache.isNull()) {
            QPainter pp(&m_paperCache);
            pp.setRenderHint(QPainter::Antialiasing, true);
            auto const& pt = m_strokes[static_cast<size_t>(m_activeStrokeIdx)].points.back();
            StampSegmentOnPaper(pp, stageW, stageH, pt, pt, m_selectedNib);
        } else {
            m_paperDirty = true;
        }

        EmitDiag("DOWN", x, y, raw, mapped, tiltDeg);
        update();
    }

    void ContinuePaperStroke(double x, double y, double stageW, double stageH,
                             bool isPen, double penPressure, double penTiltDeg, int64_t tsUs) {
        if (m_activeStrokeIdx < 0) return;
        size_t idx = static_cast<size_t>(m_activeStrokeIdx);
        if (idx >= m_strokes.size()) return;

        double dist = std::hypot(x - m_lastPaperX, y - m_lastPaperY);
        if (dist < 1.2) return;

        double dtMs = (tsUs > m_lastPointUs) ? static_cast<double>(tsUs - m_lastPointUs) / 1000.0 : 8.0;
        double raw = 1.0;
        double tiltDeg = 0.0;
        if (isPen) {
            raw = Clamp(penPressure, 0.01, 1.0);
            tiltDeg = Clamp(penTiltDeg, 0.0, 90.0);
        } else if (!m_pressureEnabled && !m_simulatePressure) {
            raw = 1.0;
        } else {
            double speed = dist / std::max(8.0, dtMs);
            double elapsedMs = (tsUs > m_strokeStartUs) ? static_cast<double>(tsUs - m_strokeStartUs) / 1000.0 : 16.0;
            double rampIn = std::min(1.0, elapsedMs / 110.0);
            double k = m_simulatePressure ? 1.55 : 1.05;
            double speedFactor = std::exp(-speed * k);
            double target = Clamp((0.18 + 0.78 * speedFactor) * (0.35 + 0.65 * rampIn), 0.08, 0.96);
            m_simSmoothPressure = m_simSmoothPressure * 0.65 + target * 0.35;
            raw = m_simSmoothPressure;
        }

        double mapped = MapPressure(raw, m_gamma, m_pressureEnabled);
        double nx = Clamp(x / std::max(1.0, stageW), 0.0, 1.0);
        double ny = Clamp(y / std::max(1.0, stageH), 0.0, 1.0);

        auto& pts = m_strokes[idx].points;
        StrokePoint nextPt{nx, ny, raw, tiltDeg};
        if (!m_paperDirty && !m_paperCache.isNull() && !pts.empty()) {
            QPainter pp(&m_paperCache);
            pp.setRenderHint(QPainter::Antialiasing, true);
            StampSegmentOnPaper(pp, stageW, stageH, pts.back(), nextPt, m_strokes[idx].nib);
        } else {
            m_paperDirty = true;
        }
        pts.push_back(nextPt);

        if (raw > m_peakRaw) {
            m_peakRaw = raw;
            m_peakTiltDeg = tiltDeg;
        }
        m_lastPaperX = x;
        m_lastPaperY = y;
        m_lastPointUs = tsUs;

        m_hasLiveTracking = true;
        m_liveRaw = raw;
        m_liveMapped = mapped;
        m_lastTelRaw = raw;
        m_lastTelTilt = tiltDeg;
        update();
    }

    void FinishPaperStroke(double x, double y) {
        if (m_activeStrokeIdx < 0) return;
        double peakMapped = MapPressure(m_peakRaw, m_gamma, m_pressureEnabled);
        EmitDiag("UP", x, y, m_peakRaw, peakMapped, m_peakTiltDeg);
        m_activeStrokeIdx = -1;
        m_hasLiveTracking = false;
        m_lastTelRaw = m_peakRaw;
        m_lastTelTilt = m_peakTiltDeg;
        update();
    }

    bool HandleTabletPress(QTabletEvent* te) {
        QPointF pos = te->position();
        Layout lay = ComputeLayout(width(), height());
        int64_t nowUs = NowUs();

        if (lay.paperStage.contains(pos)) {
            m_tabletActive = true;
            double tiltDeg = std::hypot(static_cast<double>(te->xTilt()), static_cast<double>(te->yTilt()));
            BeginPaperStroke(pos.x() - lay.paperStage.left(), pos.y() - lay.paperStage.top(),
                             lay.paperStage.width(), lay.paperStage.height(),
                             true, static_cast<double>(te->pressure()), tiltDeg, nowUs);
            return true;
        }
        if (lay.curveStage.contains(pos)) {
            m_tabletActive = true;
            m_draggingCurve = true;
            double g = GammaFromCurvePoint(pos.x() - lay.curveStage.left(), pos.y() - lay.curveStage.top(),
                                           lay.curveStage.width(), lay.curveStage.height());
            SetGammaInteractive(g, false, nowUs);
            return true;
        }
        return false;
    }

    bool HandleTabletMove(QTabletEvent* te) {
        if (!m_tabletActive) return false;
        QPointF pos = te->position();
        Layout lay = ComputeLayout(width(), height());
        int64_t nowUs = NowUs();

        if (m_draggingCurve) {
            double g = GammaFromCurvePoint(pos.x() - lay.curveStage.left(), pos.y() - lay.curveStage.top(),
                                           lay.curveStage.width(), lay.curveStage.height());
            SetGammaInteractive(g, false, nowUs);
            return true;
        }
        if (m_activeStrokeIdx >= 0) {
            double tiltDeg = std::hypot(static_cast<double>(te->xTilt()), static_cast<double>(te->yTilt()));
            ContinuePaperStroke(pos.x() - lay.paperStage.left(), pos.y() - lay.paperStage.top(),
                                lay.paperStage.width(), lay.paperStage.height(),
                                true, static_cast<double>(te->pressure()), tiltDeg, nowUs);
            return true;
        }
        return false;
    }

    bool HandleTabletRelease(QTabletEvent* te) {
        if (!m_tabletActive) return false;
        m_tabletActive = false;
        QPointF pos = te->position();
        Layout lay = ComputeLayout(width(), height());
        int64_t nowUs = NowUs();

        if (m_draggingCurve) {
            m_draggingCurve = false;
            double g = GammaFromCurvePoint(pos.x() - lay.curveStage.left(), pos.y() - lay.curveStage.top(),
                                           lay.curveStage.width(), lay.curveStage.height());
            SetGammaInteractive(g, true, nowUs);
            return true;
        }
        if (m_activeStrokeIdx >= 0) {
            FinishPaperStroke(pos.x() - lay.paperStage.left(), pos.y() - lay.paperStage.top());
            return true;
        }
        return true;
    }

    Actions m_actions;
    QElapsedTimer m_clock;
    PressureLabPalette m_pal;

    bool m_pressureEnabled = true;
    bool m_simulatePressure = false;
    double m_gamma = 1.00;
    Nib m_selectedNib = Nib::Cel;

    bool m_draggingCurve = false;
    bool m_hoveringCurve = false;
    bool m_hoverReset = false;
    bool m_hoverRedraw = false;
    bool m_hoverClear = false;
    int m_hoverPreset = -1;
    int m_hoverNib = -1;
    bool m_tabletActive = false;

    bool m_hasLiveTracking = false;
    double m_liveRaw = 0.0;
    double m_liveMapped = 0.0;

    std::vector<Stroke> m_strokes;
    int m_activeStrokeIdx = -1;
    double m_simSmoothPressure = 0.16;
    int64_t m_strokeStartUs = 0;
    int64_t m_lastPointUs = 0;
    double m_lastPaperX = 0.0;
    double m_lastPaperY = 0.0;
    double m_peakRaw = 0.0;
    double m_peakTiltDeg = 0.0;

    double m_lastTelRaw = 0.62;
    double m_lastTelTilt = 0.0;

    int64_t m_lastGammaDispatchUs = 0;
    double m_lastDispatchedGamma = -1.0;

    QImage m_paperCache;
    double m_paperCacheDpr = 1.0;
    bool m_paperDirty = true;

    QString m_titleCurve = QStringLiteral("Pressure Curve");
    QString m_nibLabels[3] = {QStringLiteral("Pencil"), QStringLiteral("Cel"), QStringLiteral("Ink")};
    QString m_btnRedraw = QStringLiteral("Redraw");
    QString m_btnClear = QStringLiteral("Clear");
    QString m_presetLabels[4] = {QStringLiteral("Light"), QStringLiteral("Linear"), QStringLiteral("Heavy"), QStringLiteral("Firm")};
    QString m_lblRaw = QStringLiteral("Raw");
    QString m_lblMapped = QStringLiteral("Out");
    QString m_lblWidth = QStringLiteral("Width");
    QString m_lblTilt = QStringLiteral("Tilt");
};

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    auto* item = new PressureLabItem(actions);

    bern::Reactive::Run([weak = QPointer<PressureLabItem>(item), props, theme]() {
        if (!weak) return;
        weak->SyncProps(
            PressureLabPalette::FromTheme(theme),
            props.pressure_enabled(),
            props.simulate_pressure(),
            props.curve_gamma(),
            props.title_curve(),
            props.brush_pencil(),
            props.brush_cel(),
            props.brush_ink(),
            props.btn_redraw(),
            props.btn_clear(),
            props.preset_light(),
            props.preset_linear(),
            props.preset_heavy(),
            props.preset_hard(),
            props.lbl_raw(),
            props.lbl_mapped(),
            props.lbl_width(),
            props.lbl_tilt()
        );
    });

    return item;
}
