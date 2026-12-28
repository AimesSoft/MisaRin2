// Included in both WinUI 3 and XAML Islands native view namespaces.
inline void edit_layer(controls::Grid const& anchor, Props const& props, Actions const& actions) {
    controls::Flyout popup;
    popup.Placement(controls::Primitives::FlyoutPlacementMode::Bottom);
    controls::StackPanel panel, buttons;
    panel.Width(220);
    panel.Spacing(10);
    controls::TextBox field;
    field.Header(winrt::box_value(props.layer_name_label()));
    field.Text(props.layer_name());
    panel.Children().Append(field);
    buttons.Orientation(controls::Orientation::Horizontal);
    buttons.HorizontalAlignment(xaml::HorizontalAlignment::Right);
    buttons.Spacing(6);
    controls::Button cancel, save;
    cancel.Content(winrt::box_value(props.cancel_text()));
    save.Content(winrt::box_value(props.save_text()));
    buttons.Children().Append(cancel);
    buttons.Children().Append(save);
    panel.Children().Append(buttons);
    popup.Content(panel);
    auto weak = winrt::make_weak(popup);
    auto hasText = [](winrt::hstring const& value) {
        return std::wstring_view(value).find_first_not_of(L" \t\r\n\u3000") != std::wstring_view::npos;
    };
    field.TextChanged([save, hasText](auto const& sender, auto&&) {
        save.IsEnabled(hasText(sender.template as<controls::TextBox>().Text()));
    });
    auto commit = [weak, actions, input = winrt::make_weak(field), hasText]() {
        if (auto text = input.get(); text && hasText(text.Text())) {
            actions.set_layer_name(text.Text());
            if (auto flyout = weak.get()) flyout.Hide();
        }
    };
    cancel.Click([weak](auto&&, auto&&) { if (auto flyout = weak.get()) flyout.Hide(); });
    save.Click([commit](auto&&, auto&&) { commit(); });
    field.KeyDown([commit](auto&&, xaml::Input::KeyRoutedEventArgs const& event) {
        if (event.Key() == winrt::Windows::System::VirtualKey::Enter) {
            event.Handled(true);
            commit();
        }
    });
    popup.Opened([field, actions](auto&&, auto&&) {
        actions.set_rename_open(true);
        field.Focus(xaml::FocusState::Programmatic);
        field.SelectAll();
    });
    popup.Closed([actions](auto&&, auto&&) { actions.set_rename_open(false); });
    popup.ShowAt(anchor);
}

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const&) {
    controls::Grid area;
    area.Background(media::SolidColorBrush(winrt::Windows::UI::Color{0,0,0,0}));
    area.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    area.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    auto hint = controls::ToolTip();
    B::SetToolTip(area, hint);
    Reactive::Run([props, area, hint]() {
        xaml::Automation::AutomationProperties::SetName(area, props.layer_name());
        hint.Content(winrt::box_value(props.layer_name() + L"\n" + props.hint()));
    });

    struct Drag {
        bool active = false;
        bool captured = false;
        bool dragged = false;
        bool pendingCollapse = false;
        bool doubleTapped = false;
        bool modifierDown = false;
        bool isTouch = false;
        uint32_t id = 0;
        double startY = 0;
    };
    auto drag = std::make_shared<Drag>();
    area.PointerPressed([drag, props, actions](auto const& sender, xaml::Input::PointerRoutedEventArgs const& e) {
        auto self = sender.template as<controls::Grid>();
        auto pt = e.GetCurrentPoint(self);
        auto pprops = pt.Properties();
        if (pprops.IsRightButtonPressed()) {
            // Preserve current selection/anchor so context menu selection actions work cleanly.
            return;
        }
        if (!pprops.IsLeftButtonPressed()) return;
        bool shift = (::GetKeyState(VK_SHIFT) & 0x8000) != 0;
        bool ctrl = (::GetKeyState(VK_CONTROL) & 0x8000) != 0;
        drag->dragged = false;
        drag->captured = false;
        drag->pendingCollapse = false;
        drag->doubleTapped = false;
        drag->modifierDown = shift || ctrl;
        auto deviceType = e.Pointer().PointerDeviceType();
        drag->isTouch = deviceType != decltype(deviceType)::Mouse;
        if (shift) {
            drag->active = false;
            actions.range_select_row();
            return;
        }
        if (ctrl) {
            drag->active = false;
            actions.toggle_select_row();
            return;
        }
        drag->active = true;
        if (!drag->isTouch) {
            drag->captured = self.CapturePointer(e.Pointer());
        }
        drag->id = e.Pointer().PointerId();
        drag->startY = pt.Position().Y;
        if (!props.selected()) {
            if (!drag->isTouch) {
                actions.select_row();
            }
        } else if (props.multi_selected()) {
            drag->pendingCollapse = true;
        }
    });
    area.PointerMoved([drag, props, actions](auto const& sender, xaml::Input::PointerRoutedEventArgs const& e) {
        if (!drag->active || drag->id != e.Pointer().PointerId()) return;
        auto self = sender.template as<controls::Grid>();
        double y = e.GetCurrentPoint(self).Position().Y;
        if (!drag->dragged && std::abs(y - drag->startY) >= 4.0) {
            drag->dragged = true;
            drag->pendingCollapse = false;
            if (!drag->captured) {
                drag->captured = self.CapturePointer(e.Pointer());
            }
            if (!props.selected()) {
                actions.select_row();
            }
        }
        auto offset = static_cast<int64_t>(std::floor(y / std::max(1.0, self.ActualHeight())));
        auto row = props.row_index();
        auto target = std::clamp<int64_t>(row + offset, 0, std::max<int64_t>(0, props.row_count() - 1));
        actions.set_move_to(!drag->dragged || target == row ? -1 : target);
    });
    area.PointerReleased([drag, props, actions](auto const& sender, xaml::Input::PointerRoutedEventArgs const& e) {
        if (!drag->active || drag->id != e.Pointer().PointerId()) return;
        bool shouldCollapse = drag->pendingCollapse && !drag->dragged && !drag->doubleTapped;
        bool shouldSelectTouch = drag->isTouch && !drag->dragged && !drag->doubleTapped && !props.selected();
        bool wasCaptured = drag->captured;
        drag->active = false;
        drag->captured = false;
        drag->dragged = false;
        drag->pendingCollapse = false;
        if (wasCaptured) {
            sender.template as<controls::Grid>().ReleasePointerCapture(e.Pointer());
        }
        if (props.move_to() >= 0) {
            actions.reorder();
            actions.set_move_to(-1);
        } else if (shouldCollapse || shouldSelectTouch) {
            actions.select_row();
        }
    });
    auto clear = [drag, actions](auto&&, auto&&) {
        if (drag->active) actions.set_move_to(-1);
        drag->active = false;
        drag->captured = false;
        drag->dragged = false;
        drag->pendingCollapse = false;
    };
    area.PointerCanceled(clear);
    area.PointerCaptureLost(clear);
    area.DoubleTapped([drag, props, actions](auto const& sender, xaml::Input::DoubleTappedRoutedEventArgs const& e) {
        bool shift = (::GetKeyState(VK_SHIFT) & 0x8000) != 0;
        bool ctrl = (::GetKeyState(VK_CONTROL) & 0x8000) != 0;
        if (shift || ctrl || drag->modifierDown) return;
        drag->doubleTapped = true;
        drag->pendingCollapse = false;
        e.Handled(true);
        edit_layer(sender.template as<controls::Grid>(), props, actions);
    });
    return area;
}
