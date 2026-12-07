// Co-located WinUI 3 (`BERN_WINUI == 1`) / XAML Islands (`BERN_WINUI == 0`) native
// Floating Canvas Card Drag Bar (`id: floating_drag_bar`).
//
// Features:
// - Minimal, clean card header drag handle (subtle 2x3 dot grip + single-line title).
// - PointerPressed immediately focuses the card via `misarin_bridge_card_focus` and
//   `actions.focus_card`, then captures the pointer.
// - Jitter-free dragging: computes pointer deltas strictly in global window-root
//   coordinates (`e.GetCurrentPoint(nullptr).Position()`) so moving the host card
//   never perturbs the pointer coordinate frame.
//
// Compiled inside `namespace bern::winui::native_floating_drag_bar`
// (and `bern::islands::native_floating_drag_bar`); do NOT add `#include <...>` directives here.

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

struct FloatingDragBarState : std::enable_shared_from_this<FloatingDragBarState> {
    controls::Grid root;
    controls::Grid gripGrid;
    controls::TextBlock titleBlock;
    std::vector<xaml::Shapes::Ellipse> gripDots;

    std::string cardId;
    bool isDragging = false;
    uint32_t activePointerId = 0;
    double lastRootX = 0.0;
    double lastRootY = 0.0;

    uint8_t const* IdPtr() const {
        return cardId.empty() ? nullptr : reinterpret_cast<uint8_t const*>(cardId.data());
    }

    size_t IdLen() const {
        return cardId.size();
    }
};

inline xaml::UIElement build(Props const& props, Actions const& actions, Theme const& theme) {
    auto state = std::make_shared<FloatingDragBarState>();

    state->root.HorizontalAlignment(xaml::HorizontalAlignment::Stretch);
    state->root.VerticalAlignment(xaml::VerticalAlignment::Stretch);
    // Non-null transparent brush guarantees pointer hit-testing across the entire bar
    // while keeping the parent card header surface visually clean.
    state->root.Background(media::SolidColorBrush(winrt::Windows::UI::Color{0, 0, 0, 0}));
    state->root.Padding(xaml::Thickness{6.0, 0.0, 6.0, 0.0});

    controls::ColumnDefinition gripCol;
    gripCol.Width(xaml::GridLength{0.0, xaml::GridUnitType::Auto});
    controls::ColumnDefinition titleCol;
    titleCol.Width(xaml::GridLength{1.0, xaml::GridUnitType::Star});
    state->root.ColumnDefinitions().Append(gripCol);
    state->root.ColumnDefinitions().Append(titleCol);

    // Subtle 2x3 micro-dot drag grip
    state->gripGrid.VerticalAlignment(xaml::VerticalAlignment::Center);
    state->gripGrid.Margin(xaml::Thickness{0.0, 0.0, 6.0, 0.0});
    state->gripGrid.IsHitTestVisible(false);
    for (int c = 0; c < 3; ++c) {
        controls::ColumnDefinition colDef;
        colDef.Width(xaml::GridLength{0.0, xaml::GridUnitType::Auto});
        state->gripGrid.ColumnDefinitions().Append(colDef);
    }
    for (int r = 0; r < 2; ++r) {
        controls::RowDefinition rowDef;
        rowDef.Height(xaml::GridLength{0.0, xaml::GridUnitType::Auto});
        state->gripGrid.RowDefinitions().Append(rowDef);
    }
    auto initialDotBrush = media::SolidColorBrush(winrt::Windows::UI::Color{76, 255, 255, 255});
    state->gripDots.reserve(6);
    for (int r = 0; r < 2; ++r) {
        for (int c = 0; c < 3; ++c) {
            xaml::Shapes::Ellipse dot;
            dot.Width(2.0);
            dot.Height(2.0);
            dot.Margin(xaml::Thickness{c == 0 ? 0.0 : 1.5, r == 0 ? 0.0 : 1.5, 0.0, 0.0});
            dot.Fill(initialDotBrush);
            dot.IsHitTestVisible(false);
            controls::Grid::SetRow(dot, r);
            controls::Grid::SetColumn(dot, c);
            state->gripGrid.Children().Append(dot);
            state->gripDots.push_back(dot);
        }
    }

    state->titleBlock.VerticalAlignment(xaml::VerticalAlignment::Center);
    state->titleBlock.FontSize(12.0);
    state->titleBlock.FontWeight(winrt::Windows::UI::Text::FontWeight{600});
    state->titleBlock.MaxLines(1);
    state->titleBlock.TextTrimming(xaml::TextTrimming::CharacterEllipsis);
    state->titleBlock.IsHitTestVisible(false);

    controls::Grid::SetColumn(state->gripGrid, 0);
    controls::Grid::SetColumn(state->titleBlock, 1);
    state->root.Children().Append(state->gripGrid);
    state->root.Children().Append(state->titleBlock);

    state->root.PointerPressed([state, actions](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        auto rootPt = e.GetCurrentPoint(nullptr);
        if (!rootPt.Properties().IsLeftButtonPressed()) {
            return;
        }
        if (!state->cardId.empty()) {
            misarin_bridge_card_focus(state->IdPtr(), state->IdLen());
        }
        if (actions.focus_card) {
            actions.focus_card();
        }
        auto pos = rootPt.Position();
        state->activePointerId = e.Pointer().PointerId();
        state->isDragging = true;
        state->lastRootX = static_cast<double>(pos.X);
        state->lastRootY = static_cast<double>(pos.Y);
        state->root.CapturePointer(e.Pointer());
        e.Handled(true);
    });

    state->root.PointerMoved([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (!state->isDragging || e.Pointer().PointerId() != state->activePointerId) {
            return;
        }
        // Global window-root coordinates prevent feedback jitter while the card moves.
        auto pos = e.GetCurrentPoint(nullptr).Position();
        double curX = static_cast<double>(pos.X);
        double curY = static_cast<double>(pos.Y);
        double dx = curX - state->lastRootX;
        double dy = curY - state->lastRootY;
        state->lastRootX = curX;
        state->lastRootY = curY;
        if (!state->cardId.empty() && (std::fabs(dx) > 1e-6 || std::fabs(dy) > 1e-6)) {
            misarin_bridge_card_drag(state->IdPtr(), state->IdLen(), dx, dy);
        }
        e.Handled(true);
    });

    state->root.PointerReleased([state](auto const&, xaml::Input::PointerRoutedEventArgs const& e) {
        if (!state->isDragging || e.Pointer().PointerId() != state->activePointerId) {
            return;
        }
        state->isDragging = false;
        state->root.ReleasePointerCapture(e.Pointer());
        e.Handled(true);
    });

    state->root.PointerCanceled([state](auto const&, xaml::Input::PointerRoutedEventArgs const&) {
        state->isDragging = false;
    });

    state->root.PointerCaptureLost([state](auto const&, xaml::Input::PointerRoutedEventArgs const&) {
        state->isDragging = false;
    });

    Reactive::Run([state, props, theme]() mutable {
        bool dark = theme.is_dark();

        // Read all reactive props unconditionally so Bern Effect never drops subscriptions.
        winrt::hstring hCardId = props.card_id();
        winrt::hstring hTitle = props.title();

        state->cardId = winrt::to_string(hCardId);
        state->titleBlock.Text(hTitle);
        state->titleBlock.Foreground(media::SolidColorBrush(theme.text_primary()));

        auto dotColor = dark
            ? winrt::Windows::UI::Color{78, 255, 255, 255}
            : winrt::Windows::UI::Color{72, 0, 0, 0};
        auto dotBrush = media::SolidColorBrush(dotColor);
        for (auto& dot : state->gripDots) {
            dot.Fill(dotBrush);
        }
    });

    return state->root;
}
