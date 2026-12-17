// Co-located Qt 6 Quick native Floating Canvas Card Drag Bar (`id: floating_drag_bar`).
//
// Features:
// - Minimal, clean card header drag handle (subtle 2x3 dot grip + single-line elided title).
// - Left-button press immediately focuses the card via `misarin_bridge_card_focus` and
//   `actions.focus_card`.
// - Jitter-free dragging: computes pointer deltas strictly in window-scene coordinates
//   (`event->scenePosition()`) so moving the host card never perturbs the coordinate frame
//   on either X11 or Wayland.
//
// Compiled inside `namespace bern::qt::native_floating_drag_bar`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

extern "C" {
int32_t misarin_bridge_card_focus(
    uint8_t const* id_ptr,
    size_t id_len
);
int32_t misarin_bridge_card_drag(
    uint8_t const* id_ptr,
    size_t id_len,
    double dx,
    double dy
);
}

class FloatingDragBarItem final : public QQuickPaintedItem {
public:
    explicit FloatingDragBarItem(Actions actions, QQuickItem* parent = nullptr)
        : QQuickPaintedItem(parent), m_actions(std::move(actions)) {
        setAcceptedMouseButtons(Qt::LeftButton);
        setAcceptHoverEvents(true);
        setAntialiasing(true);
        setOpaquePainting(false);
        setClip(true);
        setCursor(Qt::OpenHandCursor);
        setImplicitHeight(26.0);
    }

    void ApplyState(std::string cardId, QString title, bool isDark, QColor textColor) {
        bool changed = (m_cardId != cardId)
            || (m_title != title)
            || (m_isDark != isDark)
            || (m_textColor != textColor);
        m_cardId = std::move(cardId);
        m_title = std::move(title);
        m_isDark = isDark;
        m_textColor = textColor;
        if (changed) {
            update();
        }
    }

    void paint(QPainter* painter) override {
        if (!painter) return;
        double const w = width();
        double const h = height();
        if (w <= 0.0 || h <= 0.0) return;

        painter->setRenderHint(QPainter::Antialiasing, true);

        // Subtle 2x3 micro-dot drag grip on the leading edge
        constexpr double kPadLeft = 6.0;
        constexpr double kPadRight = 6.0;
        constexpr double kDotDiam = 2.0;
        constexpr double kDotStep = 3.5;
        constexpr double kGripW = kDotStep * 2.0 + kDotDiam;
        constexpr double kGripH = kDotStep + kDotDiam;
        double const gripX = kPadLeft;
        double const gripY = (h - kGripH) * 0.5;

        QColor dotColor = m_isDark ? QColor(255, 255, 255, 78) : QColor(0, 0, 0, 72);
        painter->setPen(Qt::NoPen);
        painter->setBrush(dotColor);
        for (int r = 0; r < 2; ++r) {
            for (int c = 0; c < 3; ++c) {
                double dx = gripX + c * kDotStep;
                double dy = gripY + r * kDotStep;
                painter->drawEllipse(QRectF(dx, dy, kDotDiam, kDotDiam));
            }
        }

        // Single-line elided title
        double const textX = gripX + kGripW + 6.0;
        double const availW = std::max(0.0, w - textX - kPadRight);
        if (availW > 1.0 && !m_title.isEmpty()) {
            QFont font = painter->font();
            font.setPixelSize(12);
            font.setWeight(QFont::DemiBold);
            painter->setFont(font);
            QFontMetricsF fm(font);
            QString elided = fm.elidedText(m_title, Qt::ElideRight, availW);
            painter->setPen(m_textColor.isValid() ? m_textColor : (m_isDark ? QColor(240, 240, 244) : QColor(24, 24, 28)));
            painter->drawText(QRectF(textX, 0.0, availW, h), Qt::AlignVCenter | Qt::AlignLeft | Qt::TextSingleLine, elided);
        }
    }

protected:
    void mousePressEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            QQuickPaintedItem::mousePressEvent(event);
            return;
        }
        if (!m_cardId.empty()) {
            misarin_bridge_card_focus(
                reinterpret_cast<uint8_t const*>(m_cardId.data()),
                m_cardId.size()
            );
        }
        if (m_actions.focus_card) {
            m_actions.focus_card();
        }
        m_isDragging = true;
        m_lastScenePos = event->scenePosition();
        setCursor(Qt::ClosedHandCursor);
        event->accept();
    }

    void mouseMoveEvent(QMouseEvent* event) override {
        if (!event || !m_isDragging) {
            QQuickPaintedItem::mouseMoveEvent(event);
            return;
        }
        QPointF cur = event->scenePosition();
        double dx = cur.x() - m_lastScenePos.x();
        double dy = cur.y() - m_lastScenePos.y();
        m_lastScenePos = cur;
        if (!m_cardId.empty()
            && std::isfinite(dx)
            && std::isfinite(dy)
            && (std::fabs(dx) > 1e-6 || std::fabs(dy) > 1e-6)) {
            misarin_bridge_card_drag(
                reinterpret_cast<uint8_t const*>(m_cardId.data()),
                m_cardId.size(),
                dx,
                dy
            );
        }
        event->accept();
    }

    void mouseReleaseEvent(QMouseEvent* event) override {
        if (!event || !m_isDragging) {
            QQuickPaintedItem::mouseReleaseEvent(event);
            return;
        }
        m_isDragging = false;
        setCursor(Qt::OpenHandCursor);
        event->accept();
    }

    void mouseUngrabEvent() override {
        m_isDragging = false;
        setCursor(Qt::OpenHandCursor);
        QQuickPaintedItem::mouseUngrabEvent();
    }

private:
    Actions m_actions;
    std::string m_cardId;
    QString m_title;
    bool m_isDark = true;
    QColor m_textColor = QColor(240, 240, 244);

    bool m_isDragging = false;
    QPointF m_lastScenePos;
};

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    auto* item = new FloatingDragBarItem(actions);
    QPointer<FloatingDragBarItem> weak(item);

    bern::Reactive::Run([weak, props, theme]() {
        bool dark = theme.is_dark();
        QColor fg = theme.text_primary();
        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        QString hCardId = props.card_id();
        QString hTitle = props.title();
        if (!weak) return;
        weak->ApplyState(bern::Utf8(hCardId), hTitle, dark, fg);
    });

    return item;
}
