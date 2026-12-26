// Included inside the generated WinUI / XAML Islands native-view namespace.
struct PressureToggleInk : std::enable_shared_from_this<PressureToggleInk> {
    static constexpr double kWidth = 124.0;
    xaml::Shapes::Polygon polygon;
    bool initialized = false, checked = false;
    bool hovered = false, pressed = false;
    controls::Border shell;
    media::SolidColorBrush fill{nullptr}, hoverFill{nullptr}, pressedFill{nullptr};
    media::SolidColorBrush border{nullptr}, primary{nullptr}, secondary{nullptr};
    double t = 0, from = 0;
    std::chrono::steady_clock::time_point start;
    winrt::event_token token{};

    void style(bool over, bool down) {
        hovered = over;
        pressed = down;
        shell.Background(down ? pressedFill : over ? hoverFill : fill);
        shell.BorderBrush(down ? primary : over ? secondary : border);
    }

    void applyTheme(Theme const& theme) {
        fill = media::SolidColorBrush(theme.role("fill.subtle"));
        hoverFill = media::SolidColorBrush(theme.role("fill.strong"));
        pressedFill = media::SolidColorBrush(theme.role("selection.background"));
        primary = media::SolidColorBrush(theme.text_primary());
        secondary = media::SolidColorBrush(theme.text_secondary());
        border = media::SolidColorBrush(theme.border());
        polygon.Fill(primary);
        style(hovered, pressed);
    }

    void paint() {
        media::PointCollection points;
        constexpr double pi = 3.141592653589793;
        for (int edge = 0; edge < 2; ++edge) {
            for (int i = 0; i <= 56; ++i) {
                double u = (edge ? 56 - i : i) / 56.0, env = std::sin(pi * u);
                double y = 17.0 - 6.0 * u;
                double r = 1.5 * (1.0 - t) + 3.5 * t * env;
                points.Append({static_cast<float>(kWidth - 67.0 + 38.0 * u), static_cast<float>(edge ? y + r : y - r)});
            }
        }
        polygon.Points(points);
        polygon.Opacity(0.68 + 0.32 * t);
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
                auto elapsed = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - self->start).count();
                double u = std::clamp(elapsed / 115.0, 0.0, 1.0);
                self->t = self->from + ((self->checked ? 1.0 : 0.0) - self->from) * (1.0 - std::pow(1.0 - u, 3));
                self->paint();
                if (u == 1.0) self->stop();
            }
        });
    }

    ~PressureToggleInk() { stop(); }
};

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const& theme) {
    auto ink = std::make_shared<PressureToggleInk>();
    controls::Grid root;
    root.Width(PressureToggleInk::kWidth); root.Height(28);
    auto shell = ink->shell;
    shell.CornerRadius(xaml::CornerRadius{2, 2, 2, 2});
    shell.BorderThickness(xaml::Thickness{1, 1, 1, 1});
    root.Children().Append(shell);
    controls::Canvas drawing;
    drawing.Children().Append(ink->polygon);
    xaml::Shapes::Rectangle line;
    line.Width(1); line.Height(18);
    controls::Canvas::SetLeft(line, PressureToggleInk::kWidth - 24); controls::Canvas::SetTop(line, 5);
    drawing.Children().Append(line);
    root.Children().Append(drawing);
    controls::TextBlock caption, status;
    for (auto const& text : {caption, status}) {
        text.VerticalAlignment(xaml::VerticalAlignment::Center);
        text.FontSize(12);
        root.Children().Append(text);
    }
    caption.Margin(xaml::Thickness{6, 0, 0, 0});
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
    focusRing.BorderThickness(xaml::Thickness{2, 2, 2, 2});
    focusRing.IsHitTestVisible(false);
    focusRing.Visibility(xaml::Visibility::Collapsed);
    root.Children().Append(focusRing);
    input.GotFocus([focusRing](auto const& sender, auto&&) {
        auto keyboard = sender.template as<controls::Control>().FocusState() == xaml::FocusState::Keyboard;
        focusRing.Visibility(keyboard ? xaml::Visibility::Visible : xaml::Visibility::Collapsed);
    });
    input.LostFocus([focusRing](auto&&, auto&&) { focusRing.Visibility(xaml::Visibility::Collapsed); });
    input.Click([actions](auto const& sender, auto&&) {
        auto checked = sender.template as<controls::Primitives::ToggleButton>().IsChecked();
        actions.set_pressure_enabled(checked && checked.Value());
    });
    root.PointerEntered([ink](auto&&, auto&&) { ink->style(true, false); });
    root.PointerExited([ink](auto&&, auto&&) { ink->style(false, false); });
    using PointerHandler = xaml::Input::PointerEventHandler;
    input.AddHandler(xaml::UIElement::PointerPressedEvent(),
        winrt::box_value(PointerHandler([ink](auto&&, auto&&) { ink->style(true, true); })), true);
    input.AddHandler(xaml::UIElement::PointerReleasedEvent(),
        winrt::box_value(PointerHandler([ink](auto&&, auto&&) { ink->style(ink->hovered, false); })), true);
    input.PointerCanceled([ink](auto&&, auto&&) { ink->style(false, false); });
    controls::ToolTip tip;
    tip.PlacementTarget(input);
    tip.Placement(controls::Primitives::PlacementMode::Top);

    controls::StackPanel tipBody;
    tipBody.Orientation(controls::Orientation::Vertical);
    tipBody.Spacing(4);

    controls::TextBlock tipTitle;
    tipTitle.VerticalAlignment(xaml::VerticalAlignment::Center);
    tipBody.Children().Append(tipTitle);

    controls::TextBlock tipDetail;
    tipDetail.FontSize(11);
    tipDetail.TextWrapping(xaml::TextWrapping::Wrap);
    tipDetail.MaxLines(0);
    tipDetail.MaxWidth(280);
    tipDetail.Visibility(xaml::Visibility::Collapsed);
    tipBody.Children().Append(tipDetail);

    tip.Content(tipBody);
    ::B::SetToolTip(input, tip);

    auto relayoutTip = [tip, tipBody, tipDetail] {
        tipDetail.InvalidateMeasure();
        tipBody.InvalidateMeasure();
        tip.InvalidateMeasure();
        if (tip.IsOpen()) {
            tip.UpdateLayout();
        }
    };

    auto live = std::make_shared<bool>(true);
    auto inside = std::make_shared<bool>(false);
    auto expanded = std::make_shared<bool>(false);
    auto hasTitleText = std::make_shared<bool>(false);
    auto hasDetailText = std::make_shared<bool>(false);
    auto tipTimer = std::make_shared<dispatching::DispatcherQueueTimer>(nullptr);
    auto tipToken = std::make_shared<winrt::event_token>();
    auto stopAndHideTip = [tip, tipDetail, tipTimer, tipToken, inside, expanded] {
        *inside = false;
        *expanded = false;
        if (*tipTimer) {
            tipTimer->Stop();
            if (tipToken->value) {
                tipTimer->Tick(*tipToken);
                *tipToken = {};
            }
            *tipTimer = nullptr;
        }
        tipDetail.Visibility(xaml::Visibility::Collapsed);
        if (tip.IsOpen()) tip.IsOpen(false);
    };
    Reactive::OnCleanup([live, stopAndHideTip] {
        *live = false;
        stopAndHideTip();
    });

    static constexpr int64_t kDetailDelayMs = 500;
    input.AddHandler(xaml::UIElement::PointerEnteredEvent(),
        winrt::box_value(PointerHandler([live, tip, tipDetail, hasTitleText, hasDetailText, inside, expanded, tipTimer, tipToken, stopAndHideTip, relayoutTip](
            winrt::Windows::Foundation::IInspectable const& sender, xaml::Input::PointerRoutedEventArgs const&) {
            if (!::B::TooltipsEnabled()) {
                stopAndHideTip();
                return;
            }
            if (!*live || *inside || !*hasTitleText) return;
            stopAndHideTip();
            *inside = true;
            *expanded = false;
            tipDetail.Visibility(xaml::Visibility::Collapsed);
            tip.IsOpen(true);
            relayoutTip();
            if (!*hasDetailText) return;
            dispatching::DispatcherQueue queue{ nullptr };
#if BERN_WINUI
            if (auto el = sender.try_as<xaml::UIElement>()) queue = el.DispatcherQueue();
#endif
            if (!queue) queue = dispatching::DispatcherQueue::GetForCurrentThread();
            if (!queue) return;
            auto t = queue.CreateTimer();
            t.IsRepeating(false);
            t.Interval(std::chrono::milliseconds(kDetailDelayMs));
            *tipTimer = t;
            *tipToken = t.Tick([live, inside, expanded, hasDetailText, tipDetail, tipTimer, tipToken, stopAndHideTip, relayoutTip](auto&&, auto&&) {
                if (!::B::TooltipsEnabled()) {
                    stopAndHideTip();
                    return;
                }
                if (*tipTimer) {
                    tipTimer->Stop();
                    if (tipToken->value) {
                        tipTimer->Tick(*tipToken);
                        *tipToken = {};
                    }
                    *tipTimer = nullptr;
                }
                if (*live && *inside && *hasDetailText) {
                    *expanded = true;
                    tipDetail.Visibility(xaml::Visibility::Visible);
                    relayoutTip();
                }
            });
            t.Start();
        })), true);
    input.AddHandler(xaml::UIElement::PointerExitedEvent(),
        winrt::box_value(PointerHandler([stopAndHideTip](auto&&, auto&&) { stopAndHideTip(); })), true);
    input.AddHandler(xaml::UIElement::PointerPressedEvent(),
        winrt::box_value(PointerHandler([stopAndHideTip](auto&&, auto&&) { stopAndHideTip(); })), true);
    input.AddHandler(xaml::UIElement::PointerCanceledEvent(),
        winrt::box_value(PointerHandler([stopAndHideTip](auto&&, auto&&) { stopAndHideTip(); })), true);
    input.Unloaded([stopAndHideTip](auto&&, auto&&) { stopAndHideTip(); });
    root.Unloaded([ink, stopAndHideTip](auto&&, auto&&) {
        stopAndHideTip();
        ink->stop();
        ink->style(false, false);
        ink->t = ink->checked ? 1 : 0;
        ink->paint();
    });

    Reactive::Run([ink, theme, line, caption, status, focusRing, tipDetail]() {
        ink->applyTheme(theme);
        line.Fill(ink->border);
        caption.Foreground(ink->primary);
        status.Foreground(ink->primary);
        tipDetail.Foreground(ink->secondary);
        focusRing.BorderBrush(media::SolidColorBrush(theme.role("focus.indicator")));
    });
    Reactive::Run([ink, props, caption, status, input, tip, tipTitle, tipDetail, hasTitleText, hasDetailText, expanded, relayoutTip]() {
        bool on = props.pressure_enabled();
        ink->set(on);
        input.IsChecked(winrt::box_value(on).as<winrt::Windows::Foundation::IReference<bool>>());
        caption.Text(props.caption());
        status.Text(on ? props.on_text() : props.off_text());
        status.Opacity(on ? 1.0 : 0.8);
        auto title = props.pressure_enabled_label();
        auto hint = props.hint();
        tipTitle.Text(title);
        tipDetail.Text(hint);
        *hasTitleText = !title.empty();
        *hasDetailText = !hint.empty();
        tipDetail.Visibility((*expanded && *hasDetailText) ? xaml::Visibility::Visible : xaml::Visibility::Collapsed);
        relayoutTip();
        auto accessible = hint.empty() ? title : winrt::hstring(std::wstring(title) + L"\n" + std::wstring(hint));
        xaml::Automation::AutomationProperties::SetName(input, title);
        xaml::Automation::AutomationProperties::SetHelpText(input, hint);
        xaml::Automation::AutomationProperties::SetName(tip, accessible);
    });
    return root;
}
