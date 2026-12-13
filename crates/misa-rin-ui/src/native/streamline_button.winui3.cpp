// Included inside the generated WinUI / XAML Islands native-view namespace.
inline media::SolidColorBrush Gray(uint8_t v) {
    return media::SolidColorBrush(winrt::Windows::UI::Color{255, v, v, v});
}

struct StreamlineInk : std::enable_shared_from_this<StreamlineInk> {
    explicit StreamlineInk(bool isPressure) : pressure(isPressure) {}
    const bool pressure;
    double width() const { return pressure ? 130 : 106; }
    xaml::Shapes::Polygon polygon;
    bool initialized = false, checked = false;
    double t = 0, from = 0;
    std::chrono::steady_clock::time_point start;
    winrt::event_token token{};

    void paint() {
        media::PointCollection points;
        constexpr double pi = 3.141592653589793;
        for (int edge = 0; edge < 2; ++edge) {
            for (int i = 0; i <= 56; ++i) {
                double u = (edge ? 56-i : i) / 56.0, env = std::sin(pi*u);
                double y = pressure ? 17 - 6*u : 14 - 3.9*std::sin(2*pi*u) + 2.55*(1-t)*env*std::sin(9*pi*u);
                double r = pressure ? 1.5*(1-t) + 3.5*t*env : 0.5 + 1.1*env*(0.65 + 0.35*t);
                points.Append({static_cast<float>(width() - 67 + 38*u), static_cast<float>(edge ? y+r : y-r)});
            }
        }
        polygon.Points(points);
        polygon.Fill(Gray(static_cast<uint8_t>(std::lround(150 + 82*t))));
    }
    void stop() {
        if (token.value) { media::CompositionTarget::Rendering(token); token = {}; }
    }
    void set(bool on) {
        if (initialized && checked == on) return;
        stop();
        checked = on;
        if (!initialized || !winrt::Windows::UI::ViewManagement::UISettings().AnimationsEnabled()) {
            initialized = true;
            t = checked ? 1 : 0;
            paint();
            return;
        }
        from = t;
        start = std::chrono::steady_clock::now();
        token = media::CompositionTarget::Rendering([weak = weak_from_this()](auto&&, auto&&) {
            if (auto self = weak.lock()) {
                auto elapsed = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now()-self->start).count();
                double u = std::clamp(elapsed / 115.0, 0.0, 1.0);
                self->t = self->from + ((self->checked ? 1.0 : 0.0)-self->from)*(1-std::pow(1-u,3));
                self->paint();
                if (u == 1) self->stop();
            }
        });
    }
    ~StreamlineInk() { stop(); }
};

inline xaml::UIElement strokeSwitch(Props const& props, Actions const& actions, bool pressure) {
    auto ink = std::make_shared<StreamlineInk>(pressure);
    controls::Grid root;
    root.Width(ink->width()); root.Height(28);
    controls::Border shell;
    shell.CornerRadius(xaml::CornerRadius{2,2,2,2});
    shell.BorderThickness(xaml::Thickness{1,1,1,1});
    auto style = [shell](bool hover, bool pressed) {
        shell.Background(Gray(pressed ? 57 : hover ? 48 : 40));
        shell.BorderBrush(Gray(pressed ? 236 : hover ? 140 : 86));
    };
    style(false, false);
    root.Children().Append(shell);
    controls::Canvas drawing;
    drawing.Children().Append(ink->polygon);
    xaml::Shapes::Rectangle line;
    line.Width(1); line.Height(18); line.Fill(Gray(82));
    controls::Canvas::SetLeft(line,ink->width()-24); controls::Canvas::SetTop(line,5);
    drawing.Children().Append(line);
    root.Children().Append(drawing);
    controls::TextBlock caption, status;
    for (auto const& text : {caption, status}) {
        text.VerticalAlignment(xaml::VerticalAlignment::Center);
        text.FontSize(12);
        root.Children().Append(text);
    }
    caption.Margin(xaml::Thickness{6,0,0,0}); caption.Foreground(Gray(188));
    status.Width(24); status.HorizontalAlignment(xaml::HorizontalAlignment::Right);
    status.TextAlignment(xaml::TextAlignment::Center);
    // Platform toggle handles keyboard, touch and automation; canvas owns the face.
    controls::Primitives::ToggleButton input;
    input.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    input.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    input.MinWidth(0); input.MinHeight(0);
    input.Opacity(0);
    root.Children().Append(input);
    controls::Border focusRing;
    focusRing.BorderThickness(xaml::Thickness{2,2,2,2});
    focusRing.BorderBrush(Gray(240));
    focusRing.IsHitTestVisible(false);
    focusRing.Visibility(xaml::Visibility::Collapsed);
    root.Children().Append(focusRing);
    input.GotFocus([focusRing](auto const& sender, auto&&) {
        auto keyboard = sender.template as<controls::Control>().FocusState() == xaml::FocusState::Keyboard;
        focusRing.Visibility(keyboard ? xaml::Visibility::Visible : xaml::Visibility::Collapsed);
    });
    input.LostFocus([focusRing](auto&&, auto&&) { focusRing.Visibility(xaml::Visibility::Collapsed); });
    input.Click([actions, pressure](auto const& sender, auto&&) {
        auto checked = sender.template as<controls::Primitives::ToggleButton>().IsChecked();
        if (pressure) actions.set_virtual_pressure(checked && checked.Value());
        else actions.set_pen_streamline(checked && checked.Value());
    });
    root.PointerEntered([style](auto&&, auto&&) { style(true,false); });
    root.PointerExited([style](auto&&, auto&&) { style(false,false); });
    using PointerHandler = xaml::Input::PointerEventHandler;
    input.AddHandler(xaml::UIElement::PointerPressedEvent(),
        winrt::box_value(PointerHandler([style](auto&&, auto&&) { style(true, true); })), true);
    input.AddHandler(xaml::UIElement::PointerReleasedEvent(),
        winrt::box_value(PointerHandler([style](auto&&, auto&&) { style(true, false); })), true);
    root.Unloaded([ink](auto&&, auto&&) { ink->stop(); ink->t = ink->checked ? 1 : 0; ink->paint(); });
    auto tip = controls::ToolTip();
    controls::ToolTipService::SetToolTip(input,tip);
    Reactive::Run([ink, props, caption, status, input, tip]() {
        bool on = ink->pressure ? props.virtual_pressure() : props.pen_streamline();
        ink->set(on);
        input.IsChecked(winrt::box_value(on).as<winrt::Windows::Foundation::IReference<bool>>());
        caption.Text(ink->pressure ? props.pressure_caption() : props.caption());
        status.Text(on ? props.on_text() : props.off_text());
        status.Foreground(Gray(on ? 236 : 188));
        auto title = ink->pressure ? props.virtual_pressure_label() : props.pen_streamline_label();
        auto hint = ink->pressure ? props.pressure_hint() : props.hint();
        xaml::Automation::AutomationProperties::SetName(input,title);
        xaml::Automation::AutomationProperties::SetHelpText(input,hint);
        tip.Content(winrt::box_value(title + L"\n" + hint));
    });
    return root;
}

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const&) {
    controls::StackPanel row;
    row.Orientation(controls::Orientation::Horizontal);
    row.Spacing(6);
    row.Children().Append(strokeSwitch(props, actions, false));
    row.Children().Append(strokeSwitch(props, actions, true));
    return row;
}
