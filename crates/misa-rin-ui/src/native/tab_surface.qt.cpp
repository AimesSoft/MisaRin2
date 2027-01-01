// Co-located Qt 6 Quick native Document Tab Gesture Surface (`id: tab_surface`).
//
// Features:
// - Transparent gesture overlay over each document tab title.
// - Single left-click activates the tab if inactive.
// - Double left-click ensures the tab is active and opens a native `QInputDialog`
//   to rename the canvas, syncing `actions.set_rename_open(true/false)` and
//   committing trimmed non-empty titles via `actions.set_tab_title`.
//
// Compiled inside `namespace bern::qt::native_tab_surface`;
// do NOT add `#include <...>` directives or `Q_OBJECT` macros here.

class TabSurfaceItem final : public QQuickItem {
public:
    TabSurfaceItem(Props props, Actions actions, QQuickItem* parent = nullptr)
        : QQuickItem(parent), m_props(std::move(props)), m_actions(std::move(actions)) {
        setAcceptedMouseButtons(Qt::LeftButton);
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
        if (m_tooltip && (!m_tooltipTitle.isEmpty() || !m_tooltipDetail.isEmpty())) {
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
        if (!event || event->button() != Qt::LeftButton) {
            QQuickItem::mousePressEvent(event);
            return;
        }
        if (m_tooltip) {
            bern::qt::B::HideBernTooltip(m_tooltip);
        }
        if (!m_props.active() && m_actions.select_tab) {
            m_actions.select_tab();
        }
        event->accept();
    }

    void mouseDoubleClickEvent(QMouseEvent* event) override {
        if (!event || event->button() != Qt::LeftButton) {
            QQuickItem::mouseDoubleClickEvent(event);
            return;
        }
        if (m_tooltip) {
            bern::qt::B::HideBernTooltip(m_tooltip);
        }
        if (!m_props.active() && m_actions.select_tab) {
            m_actions.select_tab();
        }
        event->accept();

        // Defer modal dialog opening by one tick so Qt Quick finishes unwinding the mouse grab cleanly.
        QPointer<TabSurfaceItem> weak(this);
        QTimer::singleShot(0, this, [weak]() {
            if (!weak) return;
            weak->OpenRenameDialog();
        });
    }

private:
    void OpenRenameDialog() {
        QString const label = m_props.tab_title_label();
        QString const current = m_props.tab_title();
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
            if (!trimmed.isEmpty() && trimmed != current && m_actions.set_tab_title) {
                m_actions.set_tab_title(trimmed);
            }
        }
    }

    Props m_props;
    Actions m_actions;
    QString m_tooltipTitle;
    QString m_tooltipDetail;
    QPointer<QObject> m_tooltip;
};

inline QQuickItem* build(Props const& props, Actions const& actions, Theme const& theme) {
    (void)theme;
    auto* item = new TabSurfaceItem(props, actions);
    QPointer<TabSurfaceItem> weak(item);

    bern::Reactive::Run([weak, props]() {
        // Read reactive props unconditionally so Bern Effect never drops subscriptions.
        (void)props.tab_id();
        QString title = props.tab_title();
        QString hint = props.hint();
        (void)props.active();
        (void)props.rename_open();
        if (!weak) return;
        weak->UpdateTooltip(title, hint);
    });

    return item;
}
