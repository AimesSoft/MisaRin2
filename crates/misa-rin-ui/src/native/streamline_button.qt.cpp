// Co-located Qt 6 Quick native dual Stroke Streamline & Virtual Pressure toggle (`id: streamline_button`).
//
// Features:
// - Two side-by-side 28px-tall switches (106px Streamline + 6px gap + 130px Virtual Pressure = 242px).
// - Animated 57-sample variable-width vector stroke preview with 115ms cubic ease-out transition.
// - Clicking toggles `actions.set_pen_streamline` / `actions.set_virtual_pressure` without stealing
//   keyboard focus so canvas drawing shortcuts stay active.
// - Native Bern QML tooltip on hover showing localized title and description.
//
// Compiled inside `namespace bern::qt::native_streamline_button`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

class StreamlineButtonItem final : public QQuickPaintedItem {
public:
    static constexpr double kFlowW = 106.0;
    static constexpr double kGap = 6.0;
    static constexpr double kPressureW = 130.0;
    static constexpr double kTotalW = kFlowW + kGap + kPressureW;
    static constexpr double kHeight = 28.0;
    static constexpr double kAnimDurationMs = 115.0;

    struct SwitchSlot {
        bool pressure = false;
        double x = 0.0;
        double w = 106.0;
        bool initialized = false;
        bool checked = false;
        double t = 0.0;
        double from = 0.0;
        bool animating = false;
        QElapsedTimer clock;

        QString caption;
        QString label;
        QString hint;
    };

    explicit StreamlineButtonItem(Actions actions, QQuickItem* parent = nullptr)
        : QQuickPaintedItem(parent), m_actions(std::move(actions)) {
        setAcceptedMouseButtons(Qt::LeftButton);
        setAcceptHoverEvents(true);
        setAntialiasing(true);
        setOpaquePainting(false);
        setActiveFocusOnTab(false);
        setFocus(false);
        setCursor(Qt::PointingHandCursor);
        setImplicitWidth(kTotalW);
        setImplicitHeight(kHeight);

        m_slots[0].pressure = false;
        m_slots[0].x = 0.0;
        m_slots[0].w = kFlowW;

        m_slots[1].pressure = true;
        m_slots[1].x = kFlowW + kGap;
        m_slots[1].w = kPressureW;

        m_tooltip = CreateQmlObject("qrc:/Bern/BernToolTip.qml", nullptr, this);
        if (m_tooltip) {
            m_tooltip->setProperty("parent", QVariant::fromValue(static_cast<QObject*>(this)));
        }

        m_animTimer = new QTimer(this);
        m_animTimer->setInterval(16);
        QObject::connect(m_animTimer, &QTimer::timeout, this, [this]() {
            TickAnimation();
        });
    }

    void ApplyProps(
        bool flowOn, QString const& flowCaption, QString const& flowLabel, QString const& flowHint,
        bool pressureOn, QString const& pressureCaption, QString const& pressureLabel, QString const& pressureHint,
        QString const& onText, QString const& offText, Theme const& theme
    ) {
        m_fill = theme.role("fill.subtle");
        m_hover = theme.role("fill.strong");
        m_pressed = theme.role("selection.background");
        m_primary = theme.text_primary();
        m_secondary = theme.text_secondary();
        m_border = theme.border();
        m_onText = onText;
        m_offText = offText;

        UpdateSlot(m_slots[0], flowOn, flowCaption, flowLabel, flowHint);
        UpdateSlot(m_slots[1], pressureOn, pressureCaption, pressureLabel, pressureHint);
        SyncTooltip();
        update();
    }

    void paint(QPainter* painter) override {
        if (!painter) return;
        double const w = width();
        double const h = height();
        if (w <= 0.0 || h <= 0.0) return;

        painter->setRenderHint(QPainter::Antialiasing, true);
        double const offX = (w - kTotalW) * 0.5;
        double const offY = (h - kHeight) * 0.5;

        painter->save();
        painter->translate(offX, offY);
        for (int i = 0; i < 2; ++i) {
            DrawSlot(painter, i, m_slots[i]);
        }
        painter->restore();
    }

protected:
    void hoverMoveEvent(QHoverEvent* event) override {
        if (!event) return;
        int idx = HitSlot(event->position());
        if (idx != m_hoverIdx) {
            m_hoverIdx = idx;
            SyncTooltip();
            update();
        }
    }

    void hoverLeaveEvent(QHoverEvent* event) override {
        (void)event;
        if (m_hoverIdx != -1) {
            m_hoverIdx = -1;
            HideTooltip();
            update();
        }
    }

    void mousePressEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            QQuickPaintedItem::mousePressEvent(event);
            return;
        }
        // Intentionally do NOT call forceActiveFocus(): keep canvas keyboard shortcuts active.
        int idx = HitSlot(event->position());
        if (idx < 0) {
            event->ignore();
            return;
        }
        m_pressedIdx = idx;
        m_hoverIdx = idx;
        HideTooltip();
        update();
        event->accept();
    }

    void mouseMoveEvent(QMouseEvent* event) override {
        if (!event || m_pressedIdx < 0) {
            QQuickPaintedItem::mouseMoveEvent(event);
            return;
        }
        int idx = HitSlot(event->position());
        if (idx != m_hoverIdx) {
            m_hoverIdx = idx;
            update();
        }
        event->accept();
    }

    void mouseReleaseEvent(QMouseEvent* event) override {
        if (!event || m_pressedIdx < 0) {
            QQuickPaintedItem::mouseReleaseEvent(event);
            return;
        }
        int pressed = m_pressedIdx;
        m_pressedIdx = -1;
        int hit = HitSlot(event->position());
        m_hoverIdx = hit;
        if (hit == pressed) {
            if (pressed == 0) {
                if (m_actions.set_pen_streamline) {
                    m_actions.set_pen_streamline(!m_slots[0].checked);
                }
            } else if (pressed == 1) {
                if (m_actions.set_virtual_pressure) {
                    m_actions.set_virtual_pressure(!m_slots[1].checked);
                }
            }
        }
        SyncTooltip();
        update();
        event->accept();
    }

    void mouseUngrabEvent() override {
        if (m_pressedIdx >= 0) {
            m_pressedIdx = -1;
            update();
        }
        QQuickPaintedItem::mouseUngrabEvent();
    }

private:
    QColor m_fill, m_hover, m_pressed, m_primary, m_secondary, m_border;

    int HitSlot(QPointF const& pos) const {
        double const offX = (width() - kTotalW) * 0.5;
        double const offY = (height() - kHeight) * 0.5;
        double lx = pos.x() - offX;
        double ly = pos.y() - offY;
        if (ly < 0.0 || ly > kHeight) return -1;
        for (int i = 0; i < 2; ++i) {
            if (lx >= m_slots[i].x && lx <= m_slots[i].x + m_slots[i].w) {
                return i;
            }
        }
        return -1;
    }

    void UpdateSlot(SwitchSlot& slot, bool on, QString const& caption, QString const& label, QString const& hint) {
        slot.caption = caption;
        slot.label = label;
        slot.hint = hint;
        if (slot.initialized && slot.checked == on) {
            return;
        }
        slot.checked = on;
        if (!slot.initialized) {
            slot.initialized = true;
            slot.t = on ? 1.0 : 0.0;
            slot.animating = false;
            return;
        }
        slot.from = slot.t;
        slot.clock.start();
        slot.animating = true;
        if (m_animTimer && !m_animTimer->isActive()) {
            m_animTimer->start();
        }
    }

    void TickAnimation() {
        bool anyRunning = false;
        for (int i = 0; i < 2; ++i) {
            auto& slot = m_slots[i];
            if (!slot.animating) continue;
            double elapsedMs = static_cast<double>(slot.clock.elapsed());
            double u = std::clamp(elapsedMs / kAnimDurationMs, 0.0, 1.0);
            double ease = 1.0 - std::pow(1.0 - u, 3.0);
            double target = slot.checked ? 1.0 : 0.0;
            slot.t = slot.from + (target - slot.from) * ease;
            if (u >= 1.0) {
                slot.t = target;
                slot.animating = false;
            } else {
                anyRunning = true;
            }
        }
        if (!anyRunning && m_animTimer && m_animTimer->isActive()) {
            m_animTimer->stop();
        }
        update();
    }

    void SyncTooltip() {
        if (!m_tooltip) return;
        if (m_hoverIdx >= 0 && m_hoverIdx < 2 && m_pressedIdx < 0) {
            auto const& slot = m_slots[m_hoverIdx];
            QString combined = slot.label;
            if (!slot.hint.isEmpty()) {
                if (!combined.isEmpty()) combined += QLatin1Char('\n');
                combined += slot.hint;
            }
            m_tooltip->setProperty("labelText", combined);
            m_tooltip->setProperty("visible", !combined.isEmpty());
        } else {
            m_tooltip->setProperty("visible", false);
        }
    }

    void HideTooltip() {
        if (m_tooltip) {
            m_tooltip->setProperty("visible", false);
        }
    }

    void DrawSlot(QPainter* painter, int idx, SwitchSlot const& slot) const {
        bool hover = (m_hoverIdx == idx);
        bool pressed = (m_pressedIdx == idx && hover);

        QRectF rect(slot.x + 0.5, 0.5, slot.w - 1.0, kHeight - 1.0);
        painter->setPen(QPen(pressed ? m_primary : hover ? m_secondary : m_border, 1.0));
        painter->setBrush(pressed ? m_pressed : hover ? m_hover : m_fill);
        painter->drawRoundedRect(rect, 2.0, 2.0);

        // Variable-width animated vector stroke polygon
        constexpr double kPi = 3.14159265358979323846;
        QPolygonF poly;
        poly.reserve(114);
        for (int edge = 0; edge < 2; ++edge) {
            for (int i = 0; i <= 56; ++i) {
                double u = static_cast<double>(edge ? (56 - i) : i) / 56.0;
                double env = std::sin(kPi * u);
                double px = slot.x + slot.w - 67.0 + 38.0 * u;
                double py = slot.pressure
                    ? (17.0 - 6.0 * u)
                    : (14.0 - 3.9 * std::sin(2.0 * kPi * u) + 2.55 * (1.0 - slot.t) * env * std::sin(9.0 * kPi * u));
                double r = slot.pressure
                    ? (1.5 * (1.0 - slot.t) + 3.5 * slot.t * env)
                    : (0.5 + 1.1 * env * (0.65 + 0.35 * slot.t));
                poly.append(QPointF(px, edge ? (py + r) : (py - r)));
            }
        }
        painter->setPen(Qt::NoPen);
        auto ink = m_primary;
        ink.setAlphaF(0.68 + 0.32 * slot.t);
        painter->setBrush(ink);
        painter->drawPolygon(poly);

        // Vertical separator before status column
        painter->fillRect(QRectF(slot.x + slot.w - 24.0, 5.0, 1.0, 18.0), m_border);

        QFont font = painter->font();
        font.setPixelSize(12);
        font.setWeight(QFont::Normal);
        painter->setFont(font);

        // Leading caption
        painter->setPen(m_primary);
        painter->drawText(
            QRectF(slot.x + 6.0, 0.0, slot.w - 30.0, kHeight),
            Qt::AlignVCenter | Qt::AlignLeft | Qt::TextSingleLine,
            slot.caption
        );

        // Trailing On/Off state
        auto status = m_primary;
        status.setAlphaF(slot.checked ? 1.0 : 0.8);
        painter->setPen(status);
        painter->drawText(
            QRectF(slot.x + slot.w - 24.0, 0.0, 24.0, kHeight),
            Qt::AlignCenter | Qt::TextSingleLine,
            slot.checked ? m_onText : m_offText
        );
    }

    Actions m_actions;
    SwitchSlot m_slots[2];
    QString m_onText;
    QString m_offText;
    int m_hoverIdx = -1;
    int m_pressedIdx = -1;
    QPointer<QTimer> m_animTimer;
    QPointer<QObject> m_tooltip;
};

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    auto* item = new StreamlineButtonItem(actions);
    QPointer<StreamlineButtonItem> weak(item);

    bern::Reactive::Run([weak, props, theme]() {
        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        bool flowOn = props.pen_streamline();
        QString flowLabel = props.pen_streamline_label();
        QString flowCaption = props.caption();
        QString flowHint = props.hint();

        bool pressureOn = props.virtual_pressure();
        QString pressureLabel = props.virtual_pressure_label();
        QString pressureCaption = props.pressure_caption();
        QString pressureHint = props.pressure_hint();

        QString onText = props.on_text();
        QString offText = props.off_text();

        if (!weak) return;
        weak->ApplyProps(
            flowOn, flowCaption, flowLabel, flowHint,
            pressureOn, pressureCaption, pressureLabel, pressureHint,
            onText, offText, theme
        );
    });

    return item;
}
