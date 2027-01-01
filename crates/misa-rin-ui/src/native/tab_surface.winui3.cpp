// Included in both WinUI 3 and XAML Islands native view namespaces.
inline void edit_tab(controls::Grid const& anchor, Props const& props, Actions const& actions) {
    controls::Flyout popup;
    popup.Placement(controls::Primitives::FlyoutPlacementMode::Bottom);
    controls::StackPanel panel, buttons;
    panel.Width(220);
    panel.Spacing(10);
    controls::TextBox field;
    field.Header(winrt::box_value(props.tab_title_label()));
    field.Text(props.tab_title());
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
    auto trimText = [](winrt::hstring const& value) -> winrt::hstring {
        std::wstring_view view(value);
        constexpr std::wstring_view ws = L" \t\r\n\u3000";
        auto first = view.find_first_not_of(ws);
        if (first == std::wstring_view::npos) return {};
        auto last = view.find_last_not_of(ws);
        return winrt::hstring(view.substr(first, last - first + 1));
    };
    save.IsEnabled(!trimText(props.tab_title()).empty());
    field.TextChanged([save, trimText](auto const& sender, auto&&) {
        save.IsEnabled(!trimText(sender.template as<controls::TextBox>().Text()).empty());
    });
    auto currentTitle = props.tab_title();
    auto commit = [weak, actions, input = winrt::make_weak(field), trimText, currentTitle]() {
        auto text = input.get();
        if (!text) return;
        auto trimmed = trimText(text.Text());
        if (trimmed.empty()) return;
        if (trimmed != currentTitle) {
            actions.set_tab_title(trimmed);
        }
        if (auto flyout = weak.get()) flyout.Hide();
    };
    cancel.Click([weak](auto&&, auto&&) {
        if (auto flyout = weak.get()) flyout.Hide();
    });
    save.Click([commit](auto&&, auto&&) { commit(); });
    field.KeyDown([weak, commit](auto&&, xaml::Input::KeyRoutedEventArgs const& event) {
        if (event.Key() == winrt::Windows::System::VirtualKey::Enter) {
            event.Handled(true);
            commit();
        } else if (event.Key() == winrt::Windows::System::VirtualKey::Escape) {
            event.Handled(true);
            if (auto flyout = weak.get()) flyout.Hide();
        }
    });
    popup.Opened([field, actions](auto&&, auto&&) {
        actions.set_rename_open(true);
        field.Focus(xaml::FocusState::Programmatic);
        field.SelectAll();
    });
    popup.Closed([actions](auto&&, auto&&) {
        actions.set_rename_open(false);
    });
    popup.ShowAt(anchor);
}

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const&) {
    controls::Grid area;
    area.Background(media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));
    area.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    area.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    auto hint = controls::ToolTip();
    B::SetToolTip(area, hint);
    Reactive::Run([props, area, hint]() {
        (void)props.tab_id();
        (void)props.active();
        xaml::Automation::AutomationProperties::SetName(area, props.tab_title());
        hint.Content(winrt::box_value(props.tab_title() + L"\n" + props.hint()));
    });

    // Do NOT CapturePointer on PointerPressed so DoubleTapped fires reliably
    // and horizontal touch scrolling on the enclosing tab strip stays smooth.
    area.PointerPressed([props, actions](auto const& sender, xaml::Input::PointerRoutedEventArgs const& e) {
        auto self = sender.template as<controls::Grid>();
        auto pprops = e.GetCurrentPoint(self).Properties();
        if (!pprops.IsLeftButtonPressed()) return;
        auto deviceType = e.Pointer().PointerDeviceType();
        if (deviceType == decltype(deviceType)::Mouse) {
            if (!props.active()) {
                actions.select_tab();
            }
        }
    });
    area.Tapped([props, actions](auto const&, xaml::Input::TappedRoutedEventArgs const& e) {
        auto deviceType = e.PointerDeviceType();
        if (deviceType != decltype(deviceType)::Mouse && !props.active()) {
            actions.select_tab();
        }
    });
    area.DoubleTapped([props, actions](auto const& sender, xaml::Input::DoubleTappedRoutedEventArgs const& e) {
        e.Handled(true);
        if (!props.active()) {
            actions.select_tab();
        }
        edit_tab(sender.template as<controls::Grid>(), props, actions);
    });
    return area;
}
