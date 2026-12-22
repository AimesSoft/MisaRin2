// Co-located Qt 6 Quick native single Pressure toggle (`id: pressure_toggle_button`).
//
// Features:
// - Single 124×28 switch matching `streamline_button`'s tapered pressure preview face.
// - Animated 57-sample variable-width vector stroke preview with 115ms cubic ease-out transition.
// - Clicking toggles `actions.set_pressure_enabled` without stealing keyboard focus so canvas
//   drawing shortcuts stay active.
// - Native Bern QML tooltip on hover showing localized title and description.
//
// Compiled inside `namespace bern::qt::native_pressure_toggle_button`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

class PressureToggleButtonItem final : public QQuickPaintedItem {
public:
    static constexpr double kWidth = 124.0;
    static constexpr double kHeight = 28.0;
    static constexpr double kAnimDurationMs = 115.0;

    explicit PressureToggleButtonItem(Actions actions, QQuickItem* parent = nullptr)
        : QQuickPaintedItem(parent), m_actions(std::move(actions)) {
        setAcceptedMouseButtons(Qt::LeftButton);
        setAcceptHoverEvents(true);
        setAntialiasing(true);
        setOpaquePainting(false);
        setActiveFocusOnTab(false);
        setFocus(false);
        setCursor(Qt::PointingHandCursor);
        setImplicitWidth(kWidth);
        setImplicitHeight(kHeight);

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
        bool on,
        QString const& caption,
        QString const& label,
        QString const& hint,
        QString const& onText,
        QString const& offText,
        Theme const& theme
    ) {
        m_fill = theme.role("fill.subtle");
        m_hover = theme.role("fill.strong");
        m_pressed = theme.role("selection.background");
        m_primary = theme.text_primary();
        m_secondary = theme.text_secondary();
        m_border = theme.border();
        m_caption = caption;
        m_label = label;
        m_hint = hint;
        m_onText = onText;
        m_offText = offText;

        if (!m_initialized || m_checked != on) {
            m_checked = on;
            if (!m_initialized) {
                m_initialized = true;
                m_t = on ? 1.0 : 0.0;
                m_animating = false;
            } else {
                m_from = m_t;
                m_clock.start();
                m_animating = true;
                if (m_animTimer && !m_animTimer->isActive()) {
                    m_animTimer->start();
                }
            }
        }
        SyncTooltip();
        update();
    }

    void paint(QPainter* painter) override {
        if (!painter) return;
        double const w = width();
        double const h = height();
        if (w <= 0.0 || h <= 0.0) return;

        painter->setRenderHint(QPainter::Antialiasing, true);
        double const offX = (w - kWidth) * 0.5;
        double const offY = (h - kHeight) * 0.5;

        painter->save();
        painter->translate(offX, offY);
        DrawSwitch(painter);
        painter->restore();
    }

protected:
    void hoverMoveEvent(QHoverEvent* event) override {
        if (!event) return;
        bool hit = HitSwitch(event->position());
        if (hit != m_hovered) {
            m_hovered = hit;
            SyncTooltip();
            update();
        }
    }

    void hoverLeaveEvent(QHoverEvent* event) override {
        (void)event;
        if (m_hovered) {
            m_hovered = false;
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
        if (!HitSwitch(event->position())) {
            event->ignore();
            return;
        }
        m_pressedDown = true;
        m_hovered = true;
        HideTooltip();
        update();
        event->accept();
    }

    void mouseMoveEvent(QMouseEvent* event) override {
        if (!event || !m_pressedDown) {
            QQuickPaintedItem::mouseMoveEvent(event);
            return;
        }
        bool hit = HitSwitch(event->position());
        if (hit != m_hovered) {
            m_hovered = hit;
            update();
        }
        event->accept();
    }

    void mouseReleaseEvent(QMouseEvent* event) override {
        if (!event || !m_pressedDown) {
            QQuickPaintedItem::mouseReleaseEvent(event);
            return;
        }
        m_pressedDown = false;
        bool hit = HitSwitch(event->position());
        m_hovered = hit;
        if (hit && m_actions.set_pressure_enabled) {
            m_actions.set_pressure_enabled(!m_checked);
        }
        SyncTooltip();
        update();
        event->accept();
    }

    void mouseUngrabEvent() override {
        if (m_pressedDown) {
            m_pressedDown = false;
            update();
        }
        QQuickPaintedItem::mouseUngrabEvent();
    }

private:
    QColor m_fill, m_hover, m_pressed, m_primary, m_secondary, m_border;

    bool HitSwitch(QPointF const& pos) const {
        double const offX = (width() - kWidth) * 0.5;
        double const offY = (height() - kHeight) * 0.5;
        double lx = pos.x() - offX;
        double ly = pos.y() - offY;
        return lx >= 0.0 && lx <= kWidth && ly >= 0.0 && ly <= kHeight;
    }

    void TickAnimation() {
        if (m_animating) {
            double elapsedMs = static_cast<double>(m_clock.elapsed());
            double u = std::clamp(elapsedMs / kAnimDurationMs, 0.0, 1.0);
            double ease = 1.0 - std::pow(1.0 - u, 3.0);
            double target = m_checked ? 1.0 : 0.0;
            m_t = m_from + (target - m_from) * ease;
            if (u >= 1.0) {
                m_t = target;
                m_animating = false;
            }
        }
        if (!m_animating && m_animTimer && m_animTimer->isActive()) {
            m_animTimer->stop();
        }
        update();
    }

    void SyncTooltip() {
        if (!m_tooltip) return;
        if (m_hovered && !m_pressedDown) {
            QString combined = m_label;
            if (!m_hint.isEmpty()) {
                if (!combined.isEmpty()) combined += QLatin1Char('\n');
                combined += m_hint;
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

    void DrawSwitch(QPainter* painter) const {
        bool hover = m_hovered;
        bool pressed = (m_pressedDown && hover);

        QRectF rect(0.5, 0.5, kWidth - 1.0, kHeight - 1.0);
        painter->setPen(QPen(pressed ? m_primary : hover ? m_secondary : m_border, 1.0));
        painter->setBrush(pressed ? m_pressed : hover ? m_hover : m_fill);
        painter->drawRoundedRect(rect, 2.0, 2.0);

        // Variable-width animated tapered pressure stroke polygon
        constexpr double kPi = 3.14159265358979323846;
        QPolygonF poly;
        poly.reserve(114);
        for (int edge = 0; edge < 2; ++edge) {
            for (int i = 0; i <= 56; ++i) {
                double u = static_cast<double>(edge ? (56 - i) : i) / 56.0;
                double env = std::sin(kPi * u);
                double px = kWidth - 67.0 + 38.0 * u;
                double py = 17.0 - 6.0 * u;
                double r = 1.5 * (1.0 - m_t) + 3.5 * m_t * env;
                poly.append(QPointF(px, edge ? (py + r) : (py - r)));
            }
        }
        painter->setPen(Qt::NoPen);
        auto ink = m_primary;
        ink.setAlphaF(0.68 + 0.32 * m_t);
        painter->setBrush(ink);
        painter->drawPolygon(poly);

        // Vertical separator before status column
        painter->fillRect(QRectF(kWidth - 24.0, 5.0, 1.0, 18.0), m_border);

        QFont font = painter->font();
        font.setPixelSize(12);
        font.setWeight(QFont::Normal);
        painter->setFont(font);

        // Leading caption
        painter->setPen(m_primary);
        painter->drawText(
            QRectF(6.0, 0.0, kWidth - 30.0, kHeight),
            Qt::AlignVCenter | Qt::AlignLeft | Qt::TextSingleLine,
            m_caption
        );

        // Trailing On/Off state
        auto status = m_primary;
        status.setAlphaF(m_checked ? 1.0 : 0.8);
        painter->setPen(status);
        painter->drawText(
            QRectF(kWidth - 24.0, 0.0, 24.0, kHeight),
            Qt::AlignCenter | Qt::TextSingleLine,
            m_checked ? m_onText : m_offText
        );
    }

    Actions m_actions;
    bool m_initialized = false;
    bool m_checked = false;
    double m_t = 0.0;
    double m_from = 0.0;
    bool m_animating = false;
    QElapsedTimer m_clock;
    QString m_caption;
    QString m_label;
    QString m_hint;
    QString m_onText;
    QString m_offText;
    bool m_hovered = false;
    bool m_pressedDown = false;
    QPointer<QTimer> m_animTimer;
    QPointer<QObject> m_tooltip;
};

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    auto* item = new PressureToggleButtonItem(actions);
    QPointer<PressureToggleButtonItem> weak(item);

    bern::Reactive::Run([weak, props, theme]() {
        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        bool on = props.pressure_enabled();
        QString label = props.pressure_enabled_label();
        QString caption = props.caption();
        QString hint = props.hint();
        QString onText = props.on_text();
        QString offText = props.off_text();

        if (!weak) return;
        weak->ApplyProps(on, caption, label, hint, onText, offText, theme);
    });

    return item;
}
