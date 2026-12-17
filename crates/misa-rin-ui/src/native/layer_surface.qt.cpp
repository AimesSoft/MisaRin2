// Co-located Qt 6 Quick native Layer Row Gesture Surface (`id: layer_surface`).
//
// Features:
// - Transparent gesture overlay over each layer row (left-button only so right-click
//   context menus pass through to Bern's ContextMenu wrapper).
// - Single-click selects the row (`actions.select_row`).
// - Vertical drag computes target row index (`actions.set_move_to`) and commits on release
//   (`actions.reorder` + reset `move_to` to -1).
// - Double-click opens a native `QInputDialog` to rename the layer, syncing
//   `actions.set_rename_open(true/false)` and committing trimmed non-empty names via
//   `actions.set_layer_name`.
//
// Compiled inside `namespace bern::qt::native_layer_surface`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

class LayerSurfaceItem final : public QQuickItem {
public:
    LayerSurfaceItem(Props props, Actions actions, QQuickItem* parent = nullptr)
        : QQuickItem(parent), m_props(std::move(props)), m_actions(std::move(actions)) {
        setAcceptedMouseButtons(Qt::LeftButton);
        setAcceptHoverEvents(true);
        setCursor(Qt::PointingHandCursor);

        m_tooltip = CreateQmlObject("qrc:/Bern/BernToolTip.qml", nullptr, this);
        if (m_tooltip) {
            m_tooltip->setProperty("parent", QVariant::fromValue(static_cast<QObject*>(this)));
        }
    }

    void UpdateTooltipText(QString const& text) {
        m_tooltipText = text;
        if (m_tooltip) {
            m_tooltip->setProperty("labelText", m_tooltipText);
        }
    }

protected:
    void hoverEnterEvent(QHoverEvent* event) override {
        (void)event;
        if (m_tooltip && !m_tooltipText.isEmpty() && !m_dragging) {
            m_tooltip->setProperty("labelText", m_tooltipText);
            m_tooltip->setProperty("visible", true);
        }
    }

    void hoverLeaveEvent(QHoverEvent* event) override {
        (void)event;
        if (m_tooltip) {
            m_tooltip->setProperty("visible", false);
        }
    }

    void mousePressEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            QQuickItem::mousePressEvent(event);
            return;
        }
        if (m_tooltip) {
            m_tooltip->setProperty("visible", false);
        }
        m_dragging = true;
        m_startLocalY = event->position().y();
        m_startSceneY = event->scenePosition().y();
        if (!m_props.selected() && m_actions.select_row) {
            m_actions.select_row();
        }
        event->accept();
    }

    void mouseMoveEvent(QMouseEvent* event) override {
        if (!event || !m_dragging) {
            QQuickItem::mouseMoveEvent(event);
            return;
        }
        double dy = event->scenePosition().y() - m_startSceneY;
        double h = std::max(1.0, height());
        double relY = m_startLocalY + dy;
        int64_t offset = static_cast<int64_t>(std::floor(relY / h));
        int64_t row = m_props.row_index();
        int64_t maxIdx = std::max<int64_t>(0, m_props.row_count() - 1);
        int64_t target = std::clamp<int64_t>(row + offset, 0, maxIdx);
        int64_t nextMoveTo = (std::fabs(dy) < 4.0 || target == row) ? -1 : target;
        if (m_actions.set_move_to) {
            m_actions.set_move_to(nextMoveTo);
        }
        event->accept();
    }

    void mouseReleaseEvent(QMouseEvent* event) override {
        if (!event || !m_dragging) {
            QQuickItem::mouseReleaseEvent(event);
            return;
        }
        m_dragging = false;
        if (m_props.move_to() >= 0) {
            if (m_actions.reorder) {
                m_actions.reorder();
            }
            if (m_actions.set_move_to) {
                m_actions.set_move_to(-1);
            }
        }
        event->accept();
    }

    void mouseUngrabEvent() override {
        if (m_dragging) {
            m_dragging = false;
            if (m_actions.set_move_to) {
                m_actions.set_move_to(-1);
            }
        }
        QQuickItem::mouseUngrabEvent();
    }

    void mouseDoubleClickEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            QQuickItem::mouseDoubleClickEvent(event);
            return;
        }
        m_dragging = false;
        if (m_props.move_to() >= 0 && m_actions.set_move_to) {
            m_actions.set_move_to(-1);
        }
        event->accept();

        // Defer modal dialog opening by one tick so Qt Quick finishes unwinding the mouse grab cleanly.
        QPointer<LayerSurfaceItem> weak(this);
        QTimer::singleShot(0, this, [weak]() {
            if (!weak) return;
            weak->OpenRenameDialog();
        });
    }

private:
    void OpenRenameDialog() {
        QString const label = m_props.layer_name_label();
        QString const current = m_props.layer_name();
        QString const saveText = m_props.save_text();
        QString const cancelText = m_props.cancel_text();

        QInputDialog dlg;
        dlg.setWindowTitle(label);
        dlg.setLabelText(label);
        dlg.setTextValue(current);
        if (!saveText.isEmpty()) dlg.setOkButtonText(saveText);
        if (!cancelText.isEmpty()) dlg.setCancelButtonText(cancelText);
        dlg.setInputMode(QInputDialog::TextInput);

        if (m_actions.set_rename_open) {
            m_actions.set_rename_open(true);
        }
        int const res = dlg.exec();
        if (m_actions.set_rename_open) {
            m_actions.set_rename_open(false);
        }

        if (res == QDialog::Accepted) {
            QString trimmed = dlg.textValue().trimmed();
            if (!trimmed.isEmpty() && trimmed != current && m_actions.set_layer_name) {
                m_actions.set_layer_name(trimmed);
            }
        }
    }

    Props m_props;
    Actions m_actions;
    bool m_dragging = false;
    double m_startLocalY = 0.0;
    double m_startSceneY = 0.0;
    QString m_tooltipText;
    QPointer<QObject> m_tooltip;
};

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    (void)theme;
    auto* item = new LayerSurfaceItem(props, actions);
    QPointer<LayerSurfaceItem> weak(item);

    bern::Reactive::Run([weak, props]() {
        // Read reactive props unconditionally so Bern Effect never drops subscriptions.
        QString name = props.layer_name();
        QString hint = props.hint();
        (void)props.selected();
        (void)props.row_index();
        (void)props.row_count();
        (void)props.rename_open();
        if (!weak) return;
        QString tip = name;
        if (!hint.isEmpty()) {
            if (!tip.isEmpty()) tip += QLatin1Char('\n');
            tip += hint;
        }
        weak->UpdateTooltipText(tip);
    });

    return item;
}
