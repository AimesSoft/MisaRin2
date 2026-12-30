// Co-located Qt 6 Quick native single Lasso Mask toggle (`id: lasso_mask_button`).
//
// Features:
// - Single 112×28 switch matching `streamline_button`'s face.
// - Animated freehand lasso loop with dashed outline and translucent monochrome mask fill
//   fading in/out over 115ms cubic ease-out.
// - Clicking toggles `actions.set_mask_enabled` without stealing keyboard focus so canvas
//   drawing shortcuts stay active.
// - Native Bern QML tooltip on hover showing localized title and description.
//
// Compiled inside `namespace bern::qt::native_lasso_mask_button`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

class LassoMaskButtonItem final : public QQuickPaintedItem {
public:
    static constexpr double kWidth = 112.0;
    static constexpr double kHeight = 28.0;
    static constexpr double kAnimDurationMs = 115.0;

    explicit LassoMaskButtonItem(Actions actions, QQuickItem* parent = nullptr)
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

        m_tooltip = bern::qt::B::CreateBernTooltip(this);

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
        if (hit && m_actions.set_mask_enabled) {
            m_actions.set_mask_enabled(!m_checked);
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
            bern::qt::B::ShowBernTooltip(m_tooltip, this, m_label, m_hint, QString());
        } else {
            bern::qt::B::HideBernTooltip(m_tooltip);
        }
    }

    void HideTooltip() {
        if (m_tooltip) {
            bern::qt::B::HideBernTooltip(m_tooltip);
        }
    }

    void DrawSwitch(QPainter* painter) const {
        bool hover = m_hovered;
        bool pressed = (m_pressedDown && hover);

        QRectF rect(0.5, 0.5, kWidth - 1.0, kHeight - 1.0);
        painter->setPen(QPen(pressed ? m_primary : hover ? m_secondary : m_border, 1.0));
        painter->setBrush(pressed ? m_pressed : hover ? m_hover : m_fill);
        painter->drawRoundedRect(rect, 2.0, 2.0);

        constexpr double kTau = 6.283185307179586;
        double const cx = kWidth - 48.0;
        double const cy = 14.0;
        QPolygonF loop;
        loop.reserve(32);
        for (int i = 0; i < 32; ++i) {
            double a = (static_cast<double>(i) / 32.0) * kTau;
            double wobble = 1.0 + 0.10 * std::sin(2.0 * a + 0.6) - 0.08 * std::cos(3.0 * a - 0.4);
            loop.append(QPointF(cx + 14.5 * wobble * std::cos(a), cy + 7.4 * wobble * std::sin(a)));
        }
        if (m_t > 0.01) {
            QColor maskFill = m_primary;
            maskFill.setAlphaF(maskFill.alphaF() * 0.32 * m_t);
            painter->setPen(Qt::NoPen);
            painter->setBrush(maskFill);
            painter->drawPolygon(loop);
        }
        QColor strokeCol = m_primary;
        strokeCol.setAlphaF(0.72 + 0.28 * m_t);
        QPen dashPen(strokeCol, 1.25);
        dashPen.setDashPattern({3.0 / 1.25, 2.5 / 1.25});
        painter->setBrush(Qt::NoBrush);
        painter->setPen(dashPen);
        painter->drawPolygon(loop);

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
    auto* item = new LassoMaskButtonItem(actions);
    QPointer<LassoMaskButtonItem> weak(item);

    bern::Reactive::Run([weak, props, theme]() {
        bool on = props.mask_enabled();
        QString label = props.mask_enabled_label();
        QString caption = props.caption();
        QString hint = props.hint();
        QString onText = props.on_text();
        QString offText = props.off_text();

        if (!weak) return;
        weak->ApplyProps(on, caption, label, hint, onText, offText, theme);
    });

    return item;
}
