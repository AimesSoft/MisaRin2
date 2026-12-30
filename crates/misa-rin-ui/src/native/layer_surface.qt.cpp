// Co-located Qt 6 Quick native Layer Row Gesture Surface (`id: layer_surface`).
//
// Features:
// - Transparent gesture overlay over each layer row (right-click notifies
//   `actions.context_select_row` when unselected and ignores the event so Bern's
//   ContextMenu wrapper opens normally).
// - Modifier-aware selection: Shift (`actions.range_select_row`), Cmd/Ctrl
//   (`actions.toggle_select_row`), and plain click (`actions.select_row`, deferring
//   multi-selection collapse until release so selected groups can be dragged together).
// - Vertical drag previews the fractional row position and commits once on release.
// - Unmodified double-click opens a native `QInputDialog` to rename the layer, syncing
//   `actions.set_rename_open(true/false)` and committing trimmed non-empty names via
//   `actions.set_layer_name`.
//
// Compiled inside `namespace bern::qt::native_layer_surface`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

class LayerSurfaceItem final : public QQuickItem {
public:
    LayerSurfaceItem(Props props, Actions actions, QQuickItem* parent = nullptr)
        : QQuickItem(parent), m_props(std::move(props)), m_actions(std::move(actions)) {
        setAcceptedMouseButtons(Qt::LeftButton | Qt::RightButton);
        setAcceptHoverEvents(true);
        setCursor(Qt::PointingHandCursor);

        m_tooltip = bern::qt::B::CreateBernTooltip(this);
    }

    void UpdateTooltip(QString const& title, QString const& detail) {
        m_tooltipTitle = title;
        m_tooltipDetail = detail;
    }

protected:
    void hoverEnterEvent(QHoverEvent* event) override {
        if (m_tooltip && !m_dragging && (!m_tooltipTitle.isEmpty() || !m_tooltipDetail.isEmpty())) {
            bern::qt::B::ShowBernTooltip(m_tooltip, this, m_tooltipTitle, m_tooltipDetail, QString());
        }
        if (event) {
            event->ignore();
        }
    }

    void hoverLeaveEvent(QHoverEvent* event) override {
        if (m_tooltip) {
            bern::qt::B::HideBernTooltip(m_tooltip);
        }
        if (event) {
            event->ignore();
        }
    }

    void mousePressEvent(QMouseEvent* event) override {
        if (!event) {
            QQuickItem::mousePressEvent(event);
            return;
        }
        if (event->button() == Qt::RightButton) {
            if (m_tooltip) {
                bern::qt::B::HideBernTooltip(m_tooltip);
            }
            event->ignore();
            return;
        }
        if (event->button() != Qt::LeftButton) {
            QQuickItem::mousePressEvent(event);
            return;
        }
        if (m_tooltip) {
            bern::qt::B::HideBernTooltip(m_tooltip);
        }
        Qt::KeyboardModifiers mods = event->modifiers();
        bool shift = mods.testFlag(Qt::ShiftModifier);
        // Qt maps Command on macOS and Control on Windows/Linux to Qt::ControlModifier.
        bool primary = mods.testFlag(Qt::ControlModifier);
        finishDrag(false);
        m_doubleClicked = false;
        if (shift) {
            if (m_actions.range_select_row) {
                m_actions.range_select_row();
            }
            event->accept();
            return;
        }
        if (primary) {
            if (m_actions.toggle_select_row) {
                m_actions.toggle_select_row();
            }
            event->accept();
            return;
        }
        m_dragging = true;
        m_startSceneY = event->scenePosition().y();
        if (!m_props.selected()) {
            if (m_actions.select_row) {
                m_actions.select_row();
            }
        } else if (m_props.multi_selected()) {
            m_pendingCollapse = true;
        }
        event->accept();
    }

    void mouseMoveEvent(QMouseEvent* event) override {
        if (!event || !m_dragging) {
            QQuickItem::mouseMoveEvent(event);
            return;
        }
        const double dy = event->scenePosition().y() - m_startSceneY;
        const bool starting = !m_dragMoved;
        if (starting) {
            if (std::fabs(dy) < 4.0) {
                event->accept();
                return;
            }
            m_dragMoved = true;
            m_pendingCollapse = false;
        }
        const auto row = m_props.row_index();
        const double position = std::clamp(row + dy / std::max(1.0, height()),
                                           0.0, std::max(0.0, m_props.row_count() - 1.0));
        const auto target = static_cast<int64_t>(std::floor(position + 0.5));
        const auto next = target == row ? -1 : target;
        m_actions.set_move_position(position * m_props.row_height());
        if (starting) m_actions.set_move_from(row);
        if (next != m_props.move_to()) m_actions.set_move_to(next);
        event->accept();
    }

    void mouseReleaseEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton || !m_dragging) {
            QQuickItem::mouseReleaseEvent(event);
            return;
        }
        bool shouldCollapse = m_pendingCollapse && !m_dragMoved && !m_doubleClicked;
        finishDrag(true);
        if (shouldCollapse) {
            if (m_actions.select_row) {
                m_actions.select_row();
            }
        }
        event->accept();
    }

    void mouseUngrabEvent() override {
        finishDrag(false);
        QQuickItem::mouseUngrabEvent();
    }

    void mouseDoubleClickEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            QQuickItem::mouseDoubleClickEvent(event);
            return;
        }
        Qt::KeyboardModifiers mods = event->modifiers();
        bool shift = mods.testFlag(Qt::ShiftModifier);
        bool primary = mods.testFlag(Qt::ControlModifier);
        finishDrag(false);
        if (shift) {
            if (m_actions.range_select_row) {
                m_actions.range_select_row();
            }
            event->accept();
            return;
        }
        if (primary) {
            if (m_actions.toggle_select_row) {
                m_actions.toggle_select_row();
            }
            event->accept();
            return;
        }
        m_doubleClicked = true;
        event->accept();

        // Defer modal dialog opening by one tick so Qt Quick finishes unwinding the mouse grab cleanly.
        QPointer<LayerSurfaceItem> weak(this);
        QTimer::singleShot(0, this, [weak]() {
            if (!weak) return;
            weak->OpenRenameDialog();
        });
    }

private:
    void finishDrag(bool commit) {
        m_dragging = false;
        m_pendingCollapse = false;
        if (!m_dragMoved) return;
        m_dragMoved = false;
        const auto actions = m_actions;
        const auto target = m_props.move_to();
        if (commit && m_props.move_from() == m_props.row_index()
            && target >= 0 && target < m_props.row_count() && target != m_props.row_index()) {
            actions.reorder();
        }
        actions.set_move_from(-1);
        actions.set_move_to(-1);
    }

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
    bool m_dragMoved = false;
    bool m_pendingCollapse = false;
    bool m_doubleClicked = false;
    double m_startSceneY = 0.0;
    QString m_tooltipTitle;
    QString m_tooltipDetail;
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
        (void)props.multi_selected();
        (void)props.row_index();
        (void)props.row_count();
        (void)props.rename_open();
        if (!weak) return;
        weak->UpdateTooltip(name, hint);
    });

    return item;
}
