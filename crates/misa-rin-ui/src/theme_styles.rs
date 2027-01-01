//! MisaRin2 application-wide Bern `style!` declarations:
//! sharp-geometry darkroom surfaces, controls, action tags, preferences,
//! new-canvas presets, and text-layer guard HUD variants.

use bern::prelude::*;

style! {
    Stack.darkroom_root {
        background: surface.canvas,
    }
    Stack.dock_panel {
        background: surface.panel,
    }
    Stack.dock_column {
        background: surface.raised,
    }
    Stack.tool_rail {
        background: surface.panel,
    }
    Stack.hud_panel {
        background: surface.raised,
        border: control.border,
        corner: 2,
    }
    Stack.filter_pending_dot {
        background: accent,
        corner: 3,
    }
    Stack.modal_surface {
        background: surface.raised,
        border: control.border,
        corner: 4,
    }
    Stack.tab_strip {
        background: surface.panel,
        corner: 0,
    }
    Stack.tool_strip {
        background: surface.raised,
        corner: 0,
    }
    Stack.scrub_box {
        background: surface.canvas,
        border: control.border,
        corner: 2,
    }
    Stack.scrub_box_active {
        background: surface.panel,
        border: accent,
        corner: 2,
    }
    Stack.topbar_ctrl_box {
        background: surface.panel,
        border: control.border,
        corner: 2,
    }
    Stack.topbar_ctrl_box_active {
        background: fill.strong,
        border: accent,
        corner: 2,
    }
    Stack.view_group_frame {
        background: surface.canvas,
        border: control.border,
        corner: 2,
    }
    Stack.status_strip {
        background: surface.panel,
    }
    Stack.doc_tab_active {
        background: fill.subtle,
        corner: 0,
    }
    Stack.doc_tab_idle {
        background: surface.panel,
        corner: 0,
    }
    Stack.doc_tab_label_hover {
        corner: 0,
        hover: background(fill.strong),
    }
    Stack.active_accent_line {
        background: accent,
        corner: 0,
    }
    Stack.layer_row {
        background: surface.raised,
        corner: 0,
    }
    Stack.layer_tree_row {
        background: surface.raised,
        corner: 0,
    }
    Stack.layer_tree_row_hover {
        corner: 2,
        hover: background(fill.subtle),
    }
    Stack.layer_tree_row_selected_fg {
        foreground: selection.on_container,
    }
    Stack.layer_drag_card {
        background: surface.panel,
        border: accent,
        corner: 8,
        shadow: shadow(10, y: 4, opacity: 0.35),
    }
    Stack.layer_row_active {
        background: fill.strong,
        corner: 2,
    }
    Stack.swatch_rose {
        background: color(light: "#E84C6F", dark: "#E84C6F"),
        corner: 2,
    }
    Stack.swatch_ink {
        background: color(light: "#1C1C24", dark: "#1C1C24"),
        border: control.border,
        corner: 2,
    }
    Stack.swatch_skin {
        background: color(light: "#F3D3B8", dark: "#F3D3B8"),
        corner: 2,
    }
    Stack.swatch_sky {
        background: color(light: "#69B3E7", dark: "#69B3E7"),
        corner: 2,
    }
    Stack.swatch_green {
        background: color(light: "#4DA872", dark: "#4DA872"),
        corner: 2,
    }
    Stack.swatch_violet {
        background: color(light: "#7C6AE8", dark: "#7C6AE8"),
        corner: 2,
    }
    Stack.swatch_charcoal {
        background: color(light: "#303038", dark: "#303038"),
        border: control.border,
        corner: 2,
    }
    Stack.swatch_white {
        background: color(light: "#F4F4F6", dark: "#F4F4F6"),
        border: control.border,
        corner: 2,
    }
    Stack.swatch_reset_bg {
        background: color(light: "#FFFFFF", dark: "#FFFFFF"),
        border: control.border,
        corner: 0,
    }
    Stack.swatch_reset_fg {
        background: color(light: "#141416", dark: "#141416"),
        border: control.border,
        corner: 0,
    }
    Stack.trans_swatch_idle {
        background: fill.subtle,
        border: control.border,
        corner: 1,
    }
    Stack.trans_swatch_active {
        background: fill.subtle,
        border: accent,
        corner: 1,
    }
    Stack.trans_checker_cell {
        background: fill.strong,
        corner: 0,
    }
    Stack.swatch_cell {
        border: control.border,
        corner: 2,
    }
    Stack.brush_preview_stage {
        background: surface.canvas,
        border: control.border,
        corner: 2,
    }
    Stack.tl_preview_stage {
        background: surface.canvas,
        border: control.border,
        corner: 2,
    }
    Stack.tl_transport_deck {
        background: surface.panel,
        border: control.border,
        corner: 2,
    }
    Stack.tl_export_footer {
        background: surface.panel,
        corner: 0,
    }
    Stack.tl_export_rail_track {
        background: surface.canvas,
        corner: 0,
    }
    Stack.tl_export_rail_fill {
        background: accent,
        corner: 0,
    }
    IconButton.tl_play_btn {
        background: accent,
        foreground: on_accent,
        corner: 2,
        padding: 6,
        hover: background(accent) + foreground(on_accent) + opacity(0.88),
        pressed: background(accent) + foreground(on_accent) + opacity(0.76),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.swatch_btn {
        foreground: text.primary,
        corner: 1,
        padding: 0,
        hover: background(fill.subtle),
        pressed: background(fill.strong),
    }
    Button.sharp_btn {
        background: fill.subtle,
        foreground: text.primary,
        border: control.border,
        corner: 2,
        padding: 6,
        hover: background(fill.strong) + foreground(text.primary) + border(control.border),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: background(disabled.surface) + foreground(disabled.foreground) + border(control.border),
    }
    Button.sharp_primary {
        background: accent,
        foreground: on_accent,
        corner: 2,
        padding: 6,
        hover: background(accent) + foreground(on_accent) + opacity(0.88),
        pressed: background(accent) + foreground(on_accent) + opacity(0.76),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.export_sharp {
        foreground: text.primary,
        border: control.border,
        corner: 2,
        padding: 6,
        hover: background(accent) + foreground(on_accent) + border(accent),
        pressed: background(accent) + foreground(on_accent) + border(accent) + opacity(0.78),
        disabled: foreground(disabled.foreground) + border(control.border),
    }
    Button.sharp_micro {
        background: fill.subtle,
        foreground: text.primary,
        border: control.border,
        corner: 2,
        padding: 4,
        hover: background(fill.strong) + foreground(text.primary) + border(control.border),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: background(disabled.surface) + foreground(disabled.foreground) + border(control.border),
    }
    Button.touch_hud_btn {
        background: fill.subtle,
        foreground: text.primary,
        border: control.border,
        corner: 2,
        padding: 6,
        hover: background(fill.strong) + foreground(text.primary) + border(control.border),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: background(disabled.surface) + foreground(disabled.foreground) + border(control.border),
    }
    Button.touch_hud_active {
        background: selection.background,
        foreground: selection.foreground,
        border: accent,
        corner: 2,
        padding: 6,
        hover: background(selection.background) + foreground(selection.foreground) + border(accent) + opacity(0.88),
        pressed: background(selection.background) + foreground(selection.foreground) + border(accent) + opacity(0.76),
        disabled: background(disabled.surface) + foreground(disabled.foreground) + border(control.border),
    }
    IconButton.touch_hud_btn {
        background: fill.subtle,
        foreground: icon.primary,
        border: control.border,
        corner: 2,
        padding: 6,
        hover: background(fill.strong) + foreground(icon.primary) + border(control.border),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: background(disabled.surface) + foreground(disabled.foreground) + border(control.border),
    }
    Button.sharp_toggle_on {
        foreground: text.primary,
        corner: 0,
        padding: 3,
        hover: background(fill.strong) + foreground(text.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.sharp_toggle_off {
        foreground: text.secondary,
        corner: 0,
        padding: 3,
        hover: background(fill.strong) + foreground(text.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.bare_tab_active {
        foreground: text.primary,
        corner: 0,
        padding: 3,
        hover: background(fill.strong) + foreground(text.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.bare_tab_idle {
        foreground: text.secondary,
        corner: 0,
        padding: 3,
        hover: background(fill.strong) + foreground(text.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.layer_name_active {
        foreground: text.primary,
        corner: 0,
        padding: 2,
        hover: background(fill.strong) + foreground(text.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.layer_name_idle {
        foreground: text.secondary,
        corner: 0,
        padding: 2,
        hover: background(fill.strong) + foreground(text.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.layer_row_body {
        foreground: text.primary,
        corner: 2,
        padding: 2,
        hover: background(fill.subtle) + foreground(text.primary),
        pressed: background(fill.strong) + foreground(text.primary),
        disabled: foreground(disabled.foreground),
    }
    Button.sharp_tab {
        foreground: text.secondary,
        corner: 0,
        padding: 4,
        hover: background(fill.strong) + foreground(text.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.sharp_tab_active {
        foreground: text.primary,
        corner: 0,
        padding: 4,
        hover: background(fill.strong) + foreground(text.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.view_toggle_idle {
        foreground: text.secondary,
        corner: 0,
        padding: 6,
        hover: background(fill.subtle) + foreground(text.primary),
        pressed: background(fill.strong) + foreground(text.primary),
        disabled: foreground(disabled.foreground),
    }
    Button.view_toggle_active {
        background: accent,
        foreground: on_accent,
        corner: 0,
        padding: 6,
        hover: background(accent) + foreground(on_accent) + opacity(0.88),
        pressed: background(accent) + foreground(on_accent) + opacity(0.76),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.topbar_doc_action {
        foreground: text.secondary,
        corner: 2,
        padding: 5,
        hover: background(fill.subtle) + foreground(text.primary),
        pressed: background(fill.strong) + foreground(text.primary),
        disabled: foreground(disabled.foreground),
    }
    Button.popover_item_idle {
        foreground: text.primary,
        corner: 2,
        padding: 6,
        hover: background(fill.subtle) + foreground(text.primary),
        pressed: background(fill.strong) + foreground(text.primary),
        disabled: foreground(disabled.foreground),
    }
    Button.popover_item_active {
        background: accent,
        foreground: on_accent,
        corner: 2,
        padding: 6,
        hover: background(accent) + foreground(on_accent) + opacity(0.88),
        pressed: background(accent) + foreground(on_accent) + opacity(0.76),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    PopoverButton {
        background: surface.raised,
        foreground: text.primary,
    }
    IconButton.sharp_tool {
        foreground: icon.secondary,
        corner: 2,
        padding: 4,
        hover: background(fill.strong) + foreground(icon.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    IconButton.sharp_tool_active {
        background: accent,
        foreground: on_accent,
        corner: 2,
        padding: 4,
        hover: background(accent) + foreground(on_accent) + opacity(0.88),
        pressed: background(accent) + foreground(on_accent) + opacity(0.76),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    IconButton.touch_top_tool {
        foreground: icon.primary,
        corner: 4,
        padding: 6,
        hover: background(fill.strong) + foreground(icon.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    IconButton.touch_top_tool_active {
        background: accent,
        foreground: on_accent,
        corner: 4,
        padding: 6,
        hover: background(accent) + foreground(on_accent) + opacity(0.88),
        pressed: background(accent) + foreground(on_accent) + opacity(0.76),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    IconButton.layer_vis_off {
        foreground: disabled.foreground,
        corner: 2,
        padding: 4,
        hover: background(fill.strong) + foreground(icon.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    IconButton.swatch_micro_icon {
        foreground: icon.secondary,
        corner: 2,
        padding: 1,
        hover: background(fill.strong) + foreground(icon.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.sai2_tool_cell_idle {
        background: surface.panel,
        foreground: text.primary,
        border: control.border,
        corner: 2,
        padding: 2,
        hover: background(fill.strong) + foreground(text.primary) + border(control.border),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: background(disabled.surface) + foreground(disabled.foreground) + border(control.border),
    }
    Button.sai2_tool_cell_active {
        background: fill.strong,
        foreground: text.primary,
        border: accent,
        corner: 2,
        padding: 2,
        hover: background(fill.strong) + foreground(text.primary) + border(accent),
        pressed: background(selection.background) + foreground(selection.foreground) + border(accent),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    IconButton.sai2_aux_tool {
        background: surface.panel,
        foreground: icon.secondary,
        border: control.border,
        corner: 2,
        padding: 3,
        hover: background(fill.strong) + foreground(icon.primary) + border(control.border),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    IconButton.sai2_aux_tool_active {
        background: accent,
        foreground: on_accent,
        border: accent,
        corner: 2,
        padding: 3,
        hover: background(accent) + foreground(on_accent) + border(accent) + opacity(0.88),
        pressed: background(accent) + foreground(on_accent) + border(accent) + opacity(0.76),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }

    // --- Actions panel rows, recording, modal toggle, and PS 8-color tags / Button Mode ---
    Stack.action_set_row {
        background: surface.panel,
        corner: 0,
    }
    Stack.action_set_row_selected {
        background: fill.strong,
        corner: 0,
    }
    Stack.action_row {
        background: surface.raised,
        corner: 0,
    }
    Stack.action_row_selected {
        background: fill.strong,
        corner: 0,
    }
    Stack.action_row_playing {
        background: color(light: "#D6E8FA", dark: "#223A54"),
        corner: 0,
    }
    Stack.action_rec_dot {
        background: color(light: "#D93025", dark: "#EF4444"),
        corner: 4,
    }
    Stack.action_dot_red {
        background: color(light: "#D93B3B", dark: "#E05252"),
        corner: 3,
    }
    Stack.action_dot_orange {
        background: color(light: "#D97A2B", dark: "#E68A3E"),
        corner: 3,
    }
    Stack.action_dot_yellow {
        background: color(light: "#C9A227", dark: "#DFB838"),
        corner: 3,
    }
    Stack.action_dot_green {
        background: color(light: "#369457", dark: "#48B36D"),
        corner: 3,
    }
    Stack.action_dot_blue {
        background: color(light: "#2F74C0", dark: "#4B91DE"),
        corner: 3,
    }
    Stack.action_dot_purple {
        background: color(light: "#7F52B8", dark: "#9B70D4"),
        corner: 3,
    }
    Stack.action_dot_gray {
        background: color(light: "#7A7A82", dark: "#8E8E96"),
        corner: 3,
    }
    IconButton.action_rec_on {
        foreground: color(light: "#D93025", dark: "#EF4444"),
        corner: 2,
        padding: 4,
        hover: background(fill.strong) + foreground(color(light: "#B91C1C", dark: "#F87171")),
        pressed: background(selection.background) + foreground(color(light: "#D93025", dark: "#EF4444")),
        disabled: foreground(disabled.foreground),
    }
    IconButton.action_modal_off {
        foreground: icon.secondary,
        corner: 2,
        padding: 1,
        hover: background(fill.strong) + foreground(icon.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    IconButton.action_modal_partial {
        background: color(light: "#FEE2E2", dark: "#5C1B1B"),
        foreground: color(light: "#DC2626", dark: "#F87171"),
        border: color(light: "#DC2626", dark: "#EF4444"),
        corner: 2,
        padding: 1,
        hover: background(color(light: "#FECACA", dark: "#7A2222")) + foreground(color(light: "#B91C1C", dark: "#FCA5A5")) + border(color(light: "#B91C1C", dark: "#F87171")),
        pressed: background(color(light: "#FCA5A5", dark: "#991B1B")) + foreground(color(light: "#991B1B", dark: "#FFFFFF")) + border(color(light: "#991B1B", dark: "#FCA5A5")),
        disabled: background(disabled.surface) + foreground(disabled.foreground) + border(control.border),
    }
    IconButton.action_modal_on {
        background: fill.strong,
        foreground: icon.primary,
        border: icon.secondary,
        corner: 2,
        padding: 1,
        hover: background(selection.background) + foreground(selection.foreground) + border(selection.foreground),
        pressed: background(selection.background) + foreground(selection.foreground) + border(selection.foreground),
        disabled: background(disabled.surface) + foreground(disabled.foreground) + border(control.border),
    }
    IconButton.action_check_on {
        foreground: icon.primary,
        corner: 2,
        padding: 1,
        hover: background(fill.strong) + foreground(icon.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    IconButton.action_check_off {
        foreground: disabled.foreground,
        corner: 2,
        padding: 1,
        hover: background(fill.strong) + foreground(icon.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    IconButton.action_twisty {
        foreground: icon.secondary,
        corner: 2,
        padding: 1,
        hover: background(fill.strong) + foreground(icon.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.action_btn_none {
        background: fill.subtle,
        foreground: text.primary,
        border: control.border,
        corner: 2,
        padding: 5,
        hover: background(fill.strong) + foreground(text.primary) + border(control.border),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.action_btn_red {
        background: color(light: "#E55353", dark: "#8C2D2D"),
        foreground: color(light: "#FFFFFF", dark: "#F5F5F5"),
        border: color(light: "#C93E3E", dark: "#B03E3E"),
        corner: 2,
        padding: 5,
        hover: background(color(light: "#D44242", dark: "#A33636")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        pressed: background(color(light: "#B83333", dark: "#752323")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.action_btn_orange {
        background: color(light: "#E28336", dark: "#8F4F1C"),
        foreground: color(light: "#FFFFFF", dark: "#F5F5F5"),
        border: color(light: "#C76D24", dark: "#B26426"),
        corner: 2,
        padding: 5,
        hover: background(color(light: "#D17226", dark: "#A65C22")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        pressed: background(color(light: "#B55F1B", dark: "#784115")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.action_btn_yellow {
        background: color(light: "#D9B234", dark: "#826B1C"),
        foreground: color(light: "#1C1C1E", dark: "#F5F5F5"),
        border: color(light: "#BD9822", dark: "#A68928"),
        corner: 2,
        padding: 5,
        hover: background(color(light: "#C7A128", dark: "#997E24")) + foreground(color(light: "#141416", dark: "#FFFFFF")),
        pressed: background(color(light: "#AD8A1D", dark: "#6E5A16")) + foreground(color(light: "#141416", dark: "#FFFFFF")),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.action_btn_green {
        background: color(light: "#3E9B5F", dark: "#24633B"),
        foreground: color(light: "#FFFFFF", dark: "#F5F5F5"),
        border: color(light: "#30824D", dark: "#327E4D"),
        corner: 2,
        padding: 5,
        hover: background(color(light: "#338951", dark: "#2D7848")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        pressed: background(color(light: "#277041", dark: "#1C4F2F")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.action_btn_blue {
        background: color(light: "#397EC8", dark: "#245282"),
        foreground: color(light: "#FFFFFF", dark: "#F5F5F5"),
        border: color(light: "#2B69AC", dark: "#336BA6"),
        corner: 2,
        padding: 5,
        hover: background(color(light: "#2E6FB5", dark: "#2D639C")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        pressed: background(color(light: "#235B96", dark: "#1B4169")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.action_btn_purple {
        background: color(light: "#8458C2", dark: "#543482"),
        foreground: color(light: "#FFFFFF", dark: "#F5F5F5"),
        border: color(light: "#6E44AA", dark: "#6C46A3"),
        corner: 2,
        padding: 5,
        hover: background(color(light: "#7449B0", dark: "#644099")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        pressed: background(color(light: "#5E3894", dark: "#43286B")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.action_btn_gray {
        background: color(light: "#787880", dark: "#4C4C52"),
        foreground: color(light: "#FFFFFF", dark: "#F5F5F5"),
        border: color(light: "#62626A", dark: "#66666E"),
        corner: 2,
        padding: 5,
        hover: background(color(light: "#696970", dark: "#5C5C63")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        pressed: background(color(light: "#55555C", dark: "#3D3D42")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }

    // --- External Plugins: floating 3D cards & plugin manager cards ---
    Stack.floating_card_header {
        background: surface.panel,
        corner: 0,
    }
    Stack.floating_card_footer {
        background: surface.panel,
        corner: 0,
    }
    Stack.plugin_card_row {
        background: surface.panel,
        border: control.border,
        corner: 4,
    }
    Stack.plugin_notice_bar {
        background: fill.subtle,
        border: control.border,
        corner: 2,
    }
    Stack.plugin_detail_hero {
        background: surface.panel,
        border: control.border,
        corner: 6,
    }
    Stack.plugin_detail_stage {
        background: surface.canvas,
        border: control.border,
        corner: 6,
    }
    Stack.plugin_detail_thumb {
        background: surface.panel,
        border: control.border,
        corner: 4,
    }
    Stack.plugin_detail_thumb_active {
        background: selection.background,
        border: accent,
        corner: 4,
    }
    Stack.plugin_detail_meta_card {
        background: surface.panel,
        border: control.border,
        corner: 6,
    }
    Stack.plugin_detail_code_box {
        background: surface.canvas,
        border: control.border,
        corner: 4,
    }
    Stack.plugin_detail_quote_box {
        background: fill.subtle,
        border: control.border,
        corner: 4,
    }
    Stack.sharp_tag {
        background: surface.canvas,
        border: control.border,
        corner: 2,
    }
    Stack.sharp_tag_accent {
        background: fill.subtle,
        border: control.border,
        corner: 2,
    }
    Stack.sharp_tag_success {
        background: color(light: "#E9F5EE", dark: "#1F2E25"),
        border: color(light: "#4DA872", dark: "#38684B"),
        corner: 2,
    }
    Stack.sharp_tag_warning {
        background: color(light: "#FBF3E0", dark: "#2F281A"),
        border: color(light: "#C9A227", dark: "#7D6424"),
        corner: 2,
    }
    Stack.sharp_tag_error {
        background: color(light: "#FEE2E2", dark: "#3D1B1B"),
        border: color(light: "#DC2626", dark: "#993333"),
        corner: 2,
    }
    IconButton.floating_card_close {
        foreground: icon.secondary,
        corner: 2,
        padding: 3,
        hover: background(color(light: "#DC2626", dark: "#B91C1C")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        pressed: background(color(light: "#991B1B", dark: "#991B1B")) + foreground(color(light: "#FFFFFF", dark: "#FFFFFF")),
        disabled: foreground(disabled.foreground),
    }

    // --- Preferences Direction 1 (Darkroom Blueprint: PS left nav + right engineering form) ---
    Stack.pref_modal_shell {
        background: surface.panel,
        border: control.border,
        corner: 4,
    }
    Stack.pref_header_bar {
        background: surface.panel,
        corner: 0,
    }
    Stack.pref_sidebar_bg {
        background: surface.canvas,
        corner: 0,
    }
    Stack.pref_content_bg {
        background: surface.panel,
        corner: 0,
    }
    Stack.pref_footer_bar {
        background: surface.canvas,
        corner: 0,
    }
    Stack.pref_rule_line {
        background: control.border,
        corner: 0,
    }
    Stack.pref_nav_row_active {
        background: selection.background,
        corner: 0,
    }
    Stack.pref_nav_row_idle {
        corner: 0,
    }
    Button.pref_nav_btn_active {
        foreground: selection.foreground,
        corner: 0,
        padding: 0,
        hover: background(selection.background) + foreground(selection.foreground),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.pref_nav_btn_idle {
        foreground: text.secondary,
        corner: 0,
        padding: 0,
        hover: background(surface.raised) + foreground(text.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Stack.pref_seg_frame {
        background: surface.canvas,
        border: control.border,
        corner: 2,
    }
    Button.pref_seg_active {
        background: accent,
        foreground: on_accent,
        corner: 0,
        padding: 4,
        hover: background(accent) + foreground(on_accent) + opacity(0.88),
        pressed: background(accent) + foreground(on_accent) + opacity(0.76),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.pref_seg_idle {
        foreground: text.secondary,
        corner: 0,
        padding: 4,
        hover: background(surface.raised) + foreground(text.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Stack.pref_swatch_white {
        background: color(light: "#FFFFFF", dark: "#FFFFFF"),
        border: color(light: "#9898A4", dark: "#787884"),
        corner: 1,
    }
    Stack.pref_swatch_gray {
        background: color(light: "#808080", dark: "#808080"),
        border: color(light: "#5A5A64", dark: "#A0A0AC"),
        corner: 1,
    }
    Stack.pref_swatch_dark {
        background: color(light: "#282828", dark: "#282828"),
        border: color(light: "#888894", dark: "#787884"),
        corner: 1,
    }
    Stack.pref_checker_frame {
        background: color(light: "#F5F5F7", dark: "#F5F5F7"),
        border: color(light: "#9898A4", dark: "#787884"),
        corner: 1,
    }
    Stack.pref_checker_dark {
        background: color(light: "#A0A0AC", dark: "#A0A0AC"),
        corner: 0,
    }
    Stack.pref_swatch_tone_deep {
        background: color(light: "#272727", dark: "#272727"),
        border: control.border,
        corner: 1,
    }
    Stack.pref_swatch_tone_bal {
        background: color(light: "#323232", dark: "#323232"),
        border: control.border,
        corner: 1,
    }
    Stack.pref_swatch_tone_soft {
        background: color(light: "#3F3F3F", dark: "#3F3F3F"),
        border: control.border,
        corner: 1,
    }
    Stack.handref_skin_0 {
        background: color(light: "#F1C7A8", dark: "#F1C7A8"),
        border: control.border,
        corner: 2,
    }
    Stack.handref_skin_1 {
        background: color(light: "#D9A07C", dark: "#D9A07C"),
        border: control.border,
        corner: 2,
    }
    Stack.handref_skin_2 {
        background: color(light: "#A8714F", dark: "#A8714F"),
        border: control.border,
        corner: 2,
    }
    Stack.handref_skin_3 {
        background: color(light: "#6B4630", dark: "#6B4630"),
        border: control.border,
        corner: 2,
    }
    Stack.handref_bg_0 {
        background: color(light: "#F2F3F5", dark: "#F2F3F5"),
        border: color(light: "#9898A4", dark: "#787884"),
        corner: 2,
    }
    Stack.handref_bg_1 {
        background: color(light: "#E6E4DF", dark: "#E6E4DF"),
        border: color(light: "#9898A4", dark: "#787884"),
        corner: 2,
    }
    Stack.handref_bg_2 {
        background: color(light: "#787878", dark: "#787878"),
        border: control.border,
        corner: 2,
    }
    Stack.handref_bg_3 {
        background: color(light: "#171717", dark: "#171717"),
        border: control.border,
        corner: 2,
    }
    Stack.onb_key_diff {
        background: selection.background,
        border: accent,
        corner: 2,
    }
    Stack.pref_diag_terminal {
        background: surface.canvas,
        border: control.border,
        corner: 2,
    }
    Stack.pref_table_frame {
        background: surface.canvas,
        border: control.border,
        corner: 2,
    }
    Stack.pref_conflict_banner {
        background: color(light: "#FEE2E2", dark: "#3F1D1D"),
        border: color(light: "#DC2626", dark: "#EF4444"),
        corner: 2,
    }
    Button.pref_danger_btn {
        background: fill.subtle,
        foreground: text.primary,
        border: control.border,
        corner: 2,
        padding: 6,
        hover: background(color(light: "#FEE2E2", dark: "#4A1E1E")) + foreground(color(light: "#D93025", dark: "#EF4444")) + border(color(light: "#D93025", dark: "#EF4444")),
        pressed: background(color(light: "#FECACA", dark: "#5C2222")) + foreground(color(light: "#B91C1C", dark: "#FCA5A5")) + border(color(light: "#B91C1C", dark: "#F87171")),
        disabled: background(disabled.surface) + foreground(disabled.foreground) + border(control.border),
    }
    Button.pref_search_hit_btn {
        foreground: text.primary,
        corner: 2,
        padding: 0,
        hover: background(surface.raised) + foreground(text.primary),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }
    Button.pref_search_locate_btn {
        background: fill.subtle,
        foreground: text.secondary,
        border: control.border,
        corner: 2,
        padding: 4,
        hover: background(surface.raised) + foreground(text.primary) + border(accent),
        pressed: background(selection.background) + foreground(selection.foreground),
        disabled: foreground(disabled.foreground),
    }

    // --- New Canvas Dialog (Direction 1: Left Preset List + Right Clean Preview & 3-Row Form) ---
    Stack.nc_preview_well {
        background: color(light: "#DCDCE2", dark: "#202020"),
        corner: 0,
    }
    Stack.nc_paper_white {
        background: color(light: "#FFFFFF", dark: "#FFFFFF"),
        border: color(light: "#BCBCC6", dark: "#4A4A4A"),
        corner: 0,
        shadow: shadow(16, y: 4, opacity: 0.50),
    }
    Stack.nc_paper_gray {
        background: color(light: "#808080", dark: "#808080"),
        border: color(light: "#666670", dark: "#565656"),
        corner: 0,
        shadow: shadow(16, y: 4, opacity: 0.50),
    }
    Stack.nc_paper_black {
        background: color(light: "#000000", dark: "#000000"),
        border: color(light: "#5A5A64", dark: "#4E4E4E"),
        corner: 0,
        shadow: shadow(16, y: 4, opacity: 0.55),
    }
    Stack.nc_paper_dark_gray {
        background: color(light: "#282828", dark: "#282828"),
        border: color(light: "#686872", dark: "#565656"),
        corner: 0,
        shadow: shadow(16, y: 4, opacity: 0.50),
    }
    Stack.nc_swatch_black {
        background: color(light: "#000000", dark: "#000000"),
        border: color(light: "#787884", dark: "#5E5E5E"),
        corner: 1,
    }
    Button.nc_cat_active {
        background: surface.raised,
        foreground: text.primary,
        corner: 0,
        padding: 0,
        hover: background(surface.raised) + foreground(text.primary),
        pressed: background(selection.background) + foreground(text.primary),
        disabled: foreground(disabled.foreground),
    }
    Button.nc_cat_idle {
        foreground: text.secondary,
        corner: 0,
        padding: 0,
        hover: background(surface.raised) + foreground(text.primary),
        pressed: background(selection.background) + foreground(text.primary),
        disabled: foreground(disabled.foreground),
    }
    Stack.nc_preset_row_active {
        background: selection.background,
        corner: 0,
    }
    Stack.nc_preset_row_idle {
        corner: 0,
    }
    Stack.nc_thumb_slot {
        background: color(light: "#E4E4EA", dark: "#1C1C1C"),
        border: color(light: "#C8C8D2", dark: "#323232"),
        corner: 2,
    }
    Stack.nc_thumb_paper_idle {
        background: color(light: "#FFFFFF", dark: "#B8B8B8"),
        border: color(light: "#8E8E9A", dark: "#585858"),
        corner: 0,
    }
    Stack.nc_thumb_paper_active {
        background: color(light: "#FFFFFF", dark: "#F5F5F5"),
        border: color(light: "#2A2A32", dark: "#FFFFFF"),
        corner: 0,
    }
    Button.nc_preset_btn {
        foreground: text.primary,
        corner: 0,
        padding: 0,
        hover: background(surface.raised) + foreground(text.primary),
        pressed: background(selection.background) + foreground(text.primary),
        disabled: foreground(disabled.foreground),
    }
    Button.nc_bg_opt_active {
        background: selection.background,
        foreground: text.primary,
        corner: 0,
        padding: 0,
        hover: background(selection.background) + foreground(text.primary),
        pressed: background(selection.background) + foreground(text.primary),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    Button.nc_bg_opt_idle {
        foreground: text.secondary,
        corner: 0,
        padding: 0,
        hover: background(surface.raised) + foreground(text.primary),
        pressed: background(selection.background) + foreground(text.primary),
        disabled: foreground(disabled.foreground),
    }
    IconButton.nc_icon_btn {
        background: surface.raised,
        foreground: text.secondary,
        border: control.border,
        corner: 2,
        padding: 4,
        hover: background(fill.strong) + foreground(text.primary) + border(control.border),
        pressed: background(selection.background) + foreground(text.primary),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }
    IconButton.nc_icon_btn_active {
        background: selection.background,
        foreground: text.primary,
        border: accent,
        corner: 2,
        padding: 4,
        hover: background(selection.background) + foreground(text.primary) + border(accent),
        pressed: background(selection.background) + foreground(text.primary),
        disabled: background(disabled.surface) + foreground(disabled.foreground),
    }

    // --- Direction A: Darkroom Split-Cell Text Layer Guard HUD ---
    Stack.text_guard_hud {
        background: color(light: "#1B1B1E", dark: "#1B1B1E"),
        foreground: color(light: "#EAEAEF", dark: "#EAEAEF"),
        border: color(light: "#45454D", dark: "#45454D"),
        corner: 2,
        shadow: shadow(16, y: 6, opacity: 0.34),
    }
    Stack.text_guard_icon {
        foreground: color(light: "#B6B6C0", dark: "#B6B6C0"),
    }
    Stack.text_guard_sep {
        background: color(light: "#45454D", dark: "#45454D"),
        corner: 0,
    }
    Stack.text_guard_notch_light {
        background: color(light: "#F2F2F5", dark: "#F2F2F5"),
        corner: 0,
    }
    Stack.text_guard_notch_dark {
        background: color(light: "#141416", dark: "#141416"),
        corner: 0,
    }
    Stack.text_guard_track {
        background: color(light: "#34343A", dark: "#34343A"),
        corner: 0,
    }
    Stack.text_guard_fill {
        background: color(light: "#F2F2F5", dark: "#F2F2F5"),
        corner: 0,
    }
    Button.text_guard_act {
        background: color(light: "#F2F2F5", dark: "#F2F2F5"),
        foreground: color(light: "#0D0D0F", dark: "#0D0D0F"),
        corner: 0,
        padding: 0,
        hover: background(color(light: "#FFFFFF", dark: "#FFFFFF")) + foreground(color(light: "#0D0D0F", dark: "#0D0D0F")),
        pressed: background(color(light: "#D4D4DC", dark: "#D4D4DC")) + foreground(color(light: "#0D0D0F", dark: "#0D0D0F")),
        disabled: background(color(light: "#D4D4DC", dark: "#D4D4DC")) + foreground(color(light: "#6E6E78", dark: "#6E6E78")),
    }

    // --- Bucket Plaid Texture Preset Cards & Editor Preview ---
    Stack.plaid_card_active {
        background: fill.strong,
        border: accent,
        corner: 4,
    }
    Stack.plaid_card_idle {
        background: surface.panel,
        border: control.border,
        corner: 4,
        hover: background(fill.subtle),
    }
    Stack.plaid_preview_frame {
        background: surface.canvas,
        border: control.border,
        corner: 4,
    }
    Stack.plaid_thumb_frame {
        background: surface.canvas,
        border: control.border,
        corner: 2,
    }
}
