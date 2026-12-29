//! PaintTool SAI Ver.2 workspace layout built by rearranging MisaRin2's existing controls:
//! - Full-height left 2-column dock (`sai2_nav_layers_column` + `sai2_studio_column`) directly beneath
//!   `document_tab_bar`, with no extra full-width `tool_options_bar` or canvas quick bar.
//! - Left column 1 reuses `navigator_section` directly above `layers_panel_docked`.
//! - Left column 2 (`色轮 | 色板 | 参考 | 动作`) splits vertically via `sai2_studio_vsplit`:
//!   - Upper scrollable pane: Color Wheel / Palettes -> Scheme B row (original overlapping
//!     `fg_bg_transparent_swatch_cluster` paired with quick swatches & slider/palette controls) ->
//!     unified compact `tool_rail_cell` grid -> active tool options directly beneath tools.
//!   - Lower scrollable pane: original `brush_quick_panel` with independent vertical scrolling.

use crate::AppWindows;
use crate::actions_panel::*;
use crate::enclose_fill::{enclose_options_docked, enclose_options_docked_props};
use crate::panels::{
    brush_quick_panel, brush_quick_panel_props, color_palettes_and_recent_section,
    color_palettes_and_recent_section_props, color_quick_swatches_row,
    color_quick_swatches_row_props, color_sliders_panel, color_sliders_panel_props,
    color_wheel_native_view, color_wheel_native_view_props, layers_panel_docked,
    layers_panel_docked_props, navigator_section, navigator_section_props, reference_and_3d_panel,
    reference_and_3d_panel_props,
};
use crate::state::{Sai2StudioTab, Sai2TabletTab, StudioDraft};
use crate::tool_bar::{
    brush_size_background, brush_size_background_props, brush_size_readout,
    brush_size_readout_props, bucket_aa_popover, bucket_aa_popover_props,
    bucket_pattern_density_control, bucket_pattern_density_control_props,
    bucket_pattern_size_control, bucket_pattern_size_control_props,
    bucket_texture_picker_trigger, bucket_texture_picker_trigger_props, eraser_size_control,
    eraser_size_control_props, fg_bg_transparent_swatch_cluster,
    fg_bg_transparent_swatch_cluster_props, lasso_mask_switch, lasso_mask_switch_props,
    pen_size_popover, pen_size_popover_props, rotate_options_inline, rotate_options_inline_props,
    scrub_tick_track, scrub_tick_track_int, scrub_tick_track_int_props, scrub_tick_track_props,
    selection_pen_pressure_switch, selection_pen_pressure_switch_props, spray_size_popover,
    spray_size_popover_props, streamline_switch, streamline_switch_props, text_size_popover,
    text_size_popover_props, text_typography_popover, text_typography_popover_props,
    tool_rail_cell, tool_rail_cell_props, wand_options_inline, wand_options_inline_props,
};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, BucketTexture, CanvasTool, DialogKind};

/// SAI2 leftmost column 1: existing `navigator_section` directly above `layers_panel_docked`.
#[component]
pub fn sai2_nav_layers_column(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: dock_column) {
            Column(gap: 0) {
                if app.panels.navigator_open {
                    navigator_section(app: app)
                    Divider
                }
                layers_panel_docked(app: app)
            }
        }
    }
}

/// SAI2 left inner column 2:
/// Single-row switcher (`色轮 | 色板 | 参考 | 动作` + Hex readout), followed by the vertical
/// 2-pane SAI2 studio stack (top: color + tools + tool options; bottom: scrollable quick brushes).
#[component]
pub fn sai2_studio_column(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: dock_column) {
            Column(gap: 0) {
                Stack(variant: tab_strip, height: 30) {
                    Row(gap: 6, padding_x: 8, padding_y: 0, height: 30, align: center) {
                        ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                            Row(gap: 6, height: 30, align: center) {
                                Column(gap: 1, align: center) {
                                    if draft.sai2_studio_tab == Sai2StudioTab::Wheel
                                        || (draft.sai2_studio_tab == Sai2StudioTab::Palette && !app.features.palette_area)
                                    {
                                        Button(
                                            id: sai2_tab_wheel_on,
                                            label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                            height: 24,
                                            variant: bare_tab_active,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                                font_size: 12,
                                                lines: 1,
                                            )
                                        } => draft.sai2_studio_tab.set(Sai2StudioTab::Wheel)
                                        Stack(variant: active_accent_line, width: 24, height: 2) {}
                                    } else {
                                        Button(
                                            id: sai2_tab_wheel_off,
                                            label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                            height: 24,
                                            variant: bare_tab_idle,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                                font_size: 12,
                                                lines: 1,
                                            )
                                        } => draft.sai2_studio_tab.set(Sai2StudioTab::Wheel)
                                    }
                                }

                                if app.features.palette_area {
                                    Column(gap: 1, align: center) {
                                        if draft.sai2_studio_tab == Sai2StudioTab::Palette {
                                            Button(
                                                id: sai2_tab_pal_on,
                                                label: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                                height: 24,
                                                variant: bare_tab_active,
                                            ) {
                                                Text(
                                                    content: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                                    font_size: 12,
                                                    lines: 1,
                                                )
                                            } => draft.sai2_studio_tab.set(Sai2StudioTab::Palette)
                                            Stack(variant: active_accent_line, width: 24, height: 2) {}
                                        } else {
                                            Button(
                                                id: sai2_tab_pal_off,
                                                label: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                                height: 24,
                                                variant: bare_tab_idle,
                                            ) {
                                                Text(
                                                    content: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                                    font_size: 12,
                                                    lines: 1,
                                                )
                                            } => draft.sai2_studio_tab.set(Sai2StudioTab::Palette)
                                        }
                                    }
                                }

                                Column(gap: 1, align: center) {
                                    if draft.sai2_studio_tab == Sai2StudioTab::Reference3d {
                                        Button(
                                            id: sai2_tab_ref3d_on,
                                            label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                            height: 24,
                                            variant: bare_tab_active,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                                font_size: 12,
                                                lines: 1,
                                            )
                                        } => draft.sai2_studio_tab.set(Sai2StudioTab::Reference3d)
                                        Stack(variant: active_accent_line, width: 24, height: 2) {}
                                    } else {
                                        Button(
                                            id: sai2_tab_ref3d_off,
                                            label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                            height: 24,
                                            variant: bare_tab_idle,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                                font_size: 12,
                                                lines: 1,
                                            )
                                        } => draft.sai2_studio_tab.set(Sai2StudioTab::Reference3d)
                                    }
                                }

                                Column(gap: 1, align: center) {
                                    if draft.sai2_studio_tab == Sai2StudioTab::Actions {
                                        Button(
                                            id: sai2_tab_actions_on,
                                            label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                            height: 24,
                                            variant: bare_tab_active,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                                font_size: 12,
                                                lines: 1,
                                            )
                                        } => draft.sai2_studio_tab.set(Sai2StudioTab::Actions)
                                        Stack(variant: active_accent_line, width: 24, height: 2) {}
                                    } else {
                                        Button(
                                            id: sai2_tab_actions_off,
                                            label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                            height: 24,
                                            variant: bare_tab_idle,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                                font_size: 12,
                                                lines: 1,
                                            )
                                        } => draft.sai2_studio_tab.set(Sai2StudioTab::Actions)
                                    }
                                }
                            }
                        }

                        Text(
                            content: app.color.primary_hex,
                            style: code,
                            font_size: 11,
                            emphasis: secondary,
                            lines: 1,
                        )
                    }
                }
                Divider

                match draft.sai2_studio_tab {
                    Sai2StudioTab::Wheel => {
                        sai2_studio_body(app: app, windows: windows, show_palette: false)
                    }
                    Sai2StudioTab::Palette => {
                        sai2_studio_body(app: app, windows: windows, show_palette: app.features.palette_area)
                    }
                    Sai2StudioTab::Reference3d => {
                        ScrollView(indicators: hidden) {
                            Column(gap: 8, padding: 8) {
                                reference_and_3d_panel(app: app, windows: windows)
                            }
                        }
                    }
                    Sai2StudioTab::Actions => {
                        actions_panel(app: app)
                    }
                }
            }
        }
    }
}

/// Tablet (`medium`) left dock for SAI2 workspace:
/// Single-row switcher (`色轮 | 色板 | 图层 | 参考 | 动作`) with `active_accent_line`.
#[component]
pub fn sai2_tablet_left_dock(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: dock_panel) {
            Column(gap: 0) {
                Stack(variant: tab_strip, height: 30) {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, height: 30, align: center) {
                            Column(gap: 1, align: center) {
                                if draft.sai2_tablet_tab == Sai2TabletTab::Studio
                                    || (draft.sai2_tablet_tab == Sai2TabletTab::Palette && !app.features.palette_area)
                                {
                                    Button(
                                        id: sai2_tab_t_studio_on,
                                        label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.sai2_tablet_tab.set(Sai2TabletTab::Studio)
                                    Stack(variant: active_accent_line, width: 24, height: 2) {}
                                } else {
                                    Button(
                                        id: sai2_tab_t_studio_off,
                                        label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.sai2_tablet_tab.set(Sai2TabletTab::Studio)
                                    Stack(width: 24, height: 2) {}
                                }
                            }
                            if app.features.palette_area {
                                Column(gap: 1, align: center) {
                                    if draft.sai2_tablet_tab == Sai2TabletTab::Palette {
                                        Button(
                                            id: sai2_tab_t_pal_on,
                                            label: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                            height: 24,
                                            variant: bare_tab_active,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                                font_size: 12,
                                                lines: 1,
                                            )
                                        } => draft.sai2_tablet_tab.set(Sai2TabletTab::Palette)
                                        Stack(variant: active_accent_line, width: 24, height: 2) {}
                                    } else {
                                        Button(
                                            id: sai2_tab_t_pal_off,
                                            label: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                            height: 24,
                                            variant: bare_tab_idle,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                                font_size: 12,
                                                lines: 1,
                                            )
                                        } => draft.sai2_tablet_tab.set(Sai2TabletTab::Palette)
                                        Stack(width: 24, height: 2) {}
                                    }
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.sai2_tablet_tab == Sai2TabletTab::Layers {
                                    Button(
                                        id: sai2_tab_t_layers_on,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.sai2_tablet_tab.set(Sai2TabletTab::Layers)
                                    Stack(variant: active_accent_line, width: 24, height: 2) {}
                                } else {
                                    Button(
                                        id: sai2_tab_t_layers_off,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.sai2_tablet_tab.set(Sai2TabletTab::Layers)
                                    Stack(width: 24, height: 2) {}
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.sai2_tablet_tab == Sai2TabletTab::Reference3d {
                                    Button(
                                        id: sai2_tab_t_ref_on,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.sai2_tablet_tab.set(Sai2TabletTab::Reference3d)
                                    Stack(variant: active_accent_line, width: 24, height: 2) {}
                                } else {
                                    Button(
                                        id: sai2_tab_t_ref_off,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.sai2_tablet_tab.set(Sai2TabletTab::Reference3d)
                                    Stack(width: 24, height: 2) {}
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.sai2_tablet_tab == Sai2TabletTab::Actions {
                                    Button(
                                        id: sai2_tab_t_act_on,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.sai2_tablet_tab.set(Sai2TabletTab::Actions)
                                    Stack(variant: active_accent_line, width: 24, height: 2) {}
                                } else {
                                    Button(
                                        id: sai2_tab_t_act_off,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.sai2_tablet_tab.set(Sai2TabletTab::Actions)
                                    Stack(width: 24, height: 2) {}
                                }
                            }
                        }
                    }
                }
                Divider

                match draft.sai2_tablet_tab {
                    Sai2TabletTab::Studio => {
                        sai2_studio_body(app: app, windows: windows, show_palette: false)
                    }
                    Sai2TabletTab::Palette => {
                        sai2_studio_body(app: app, windows: windows, show_palette: app.features.palette_area)
                    }
                    Sai2TabletTab::Layers => {
                        sai2_nav_layers_column(app: app)
                    }
                    Sai2TabletTab::Reference3d => {
                        ScrollView(indicators: hidden) {
                            Column(gap: 8, padding: 8) {
                                reference_and_3d_panel(app: app, windows: windows)
                            }
                        }
                    }
                    Sai2TabletTab::Actions => {
                        actions_panel(app: app)
                    }
                }
            }
        }
    }
}

/// SAI2 studio column body:
/// - Upper intrinsic-height stack: Color area (Wheel / bounded scrollable Palettes + Scheme B
///   swatches/controls on left, FG/BG/Transparent cluster flush-right) -> unified grid ->
///   active tool options directly beneath tools (ZERO dead space below tool options).
/// - Lower flexible pane: original `brush_quick_panel` in an independent `ScrollView` taking all
///   remaining vertical space (when `favorite_brushes_area` is enabled).
#[component]
pub fn sai2_studio_body(
    app: misarin::Client,
    windows: AppWindows,
    show_palette: bool,
) -> impl View {
    ui! {
        if app.features.favorite_brushes_area {
            Column(gap: 0) {
                sai2_studio_upper_content(app: app, windows: windows, show_palette: show_palette)
                Divider
                brush_quick_panel(app: app)
            }
        } else {
            ScrollView(indicators: hidden) {
                sai2_studio_upper_content(app: app, windows: windows, show_palette: show_palette)
            }
        }
    }
}

/// Upper intrinsic-height stack of SAI2 column 2:
/// 1. Color Wheel (168px) or bounded scrollable Palette + Recent Colors section (168px)
/// 2. Scheme B row directly beneath: quick swatches + Sliders/Manage/Float aligned left in one column,
///    original `fg_bg_transparent_swatch_cluster` flush right
/// 3. Optional expandable `color_sliders_panel`
/// 4. Unified compact `tool_rail_cell` grid
/// 5. Active tool options directly beneath the tool grid
#[component]
pub fn sai2_studio_upper_content(
    app: misarin::Client,
    windows: AppWindows,
    show_palette: bool,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 0) {
            Column(gap: 4, padding_x: 8, padding_y: 4) {
                if !show_palette {
                    color_wheel_native_view(app: app, wheel_height: 168.0)
                } else {
                    Stack(height: 168) {
                        ScrollView(indicators: hidden) {
                            color_palettes_and_recent_section(app: app)
                        }
                    }
                }

                // Scheme B: quick swatches + Sliders/Manage/Float stacked in one left-aligned column;
                // original overlapping FG/BG/Swap/Reset/Transparent cluster anchored flush right.
                Row(gap: 6, align: center) {
                    Column(gap: 6) {
                        if app.features.palette_area {
                            color_quick_swatches_row(app: app)
                        }
                        ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                            Row(gap: 4, align: center) {
                                if draft.color_sliders_open {
                                    Button(
                                        id: sai2_cw_sliders_on,
                                        label: tr! { "zh-Hans" => "滑块", "zh-Hant" => "滑桿", "en" => "Sliders", "ja" => "スライダー", "ko" => "슬라이더" },
                                        height: 24,
                                        variant: sharp_toggle_on,
                                    ) {
                                        Label(
                                            title: tr! { "zh-Hans" => "滑块", "zh-Hant" => "滑桿", "en" => "Sliders", "ja" => "スライダー", "ko" => "슬라이더" },
                                            icon: "assets/icons/sliders.svg",
                                            font_size: 12,
                                        )
                                    } => draft.color_sliders_open.toggle()
                                } else {
                                    Button(
                                        id: sai2_cw_sliders_off,
                                        label: tr! { "zh-Hans" => "滑块", "zh-Hant" => "滑桿", "en" => "Sliders", "ja" => "スライダー", "ko" => "슬라이더" },
                                        height: 24,
                                        variant: sharp_toggle_off,
                                    ) {
                                        Label(
                                            title: tr! { "zh-Hans" => "滑块", "zh-Hant" => "滑桿", "en" => "Sliders", "ja" => "スライダー", "ko" => "슬라이더" },
                                            icon: "assets/icons/sliders.svg",
                                            font_size: 12,
                                        )
                                    } => draft.color_sliders_open.toggle()
                                }
                                if app.features.palette_area {
                                    Button(
                                        id: sai2_cw_manage_pal,
                                        label: tr! { "zh-Hans" => "管理", "zh-Hant" => "管理", "en" => "Manage", "ja" => "管理", "ko" => "관리" },
                                        height: 24,
                                        variant: sharp_toggle_off,
                                    ) {
                                        Label(
                                            title: tr! { "zh-Hans" => "管理", "zh-Hant" => "管理", "en" => "Manage", "ja" => "管理", "ko" => "관리" },
                                            icon: "assets/icons/palette.svg",
                                            font_size: 12,
                                        )
                                    } => draft.palette_dialog_open.set(true)
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "弹出浮动调色盘",
                                            "zh-Hant" => "彈出浮動調色盤",
                                            "en" => "Open Floating Palette",
                                            "ja" => "フローティングパレットを開く",
                                            "ko" => "플로팅 팔레트 열기"
                                        },
                                    ) {
                                        IconButton(
                                            id: sai2_cw_pop_pal,
                                            icon: "assets/icons/palette.svg",
                                            font_size: 13,
                                            height: 24,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "플로팅" },
                                        ) => windows.palette_window.open()
                                    }
                                }
                            }
                        }
                    }

                    fg_bg_transparent_swatch_cluster(app: app)
                }

                if draft.color_sliders_open {
                    color_sliders_panel(app: app)
                }
            }

            Divider

            // Unified compact grid reusing the original 32×32 `tool_rail_cell` controls
            sai2_tool_grid(app: app)

            Divider

            // Active tool options directly beneath the tool grid
            docked_tool_options_panel(app: app)
        }
    }
}

/// Unified compact grid reusing `tool_rail_cell` in the exact same order as `left_tool_rail`.
#[component]
pub fn sai2_tool_grid(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0, padding_x: 8, padding_y: 4) {
            Flow(gap: 2) {
                tool_rail_cell(app: app, tool: CanvasTool::Selection)
                tool_rail_cell(app: app, tool: CanvasTool::Lasso)
                tool_rail_cell(app: app, tool: CanvasTool::MagicWand)
                tool_rail_cell(app: app, tool: CanvasTool::SelectionPen)
                tool_rail_cell(app: app, tool: CanvasTool::LayerAdjust)
                tool_rail_cell(app: app, tool: CanvasTool::Pen)
                tool_rail_cell(app: app, tool: CanvasTool::PerspectivePen)
                tool_rail_cell(app: app, tool: CanvasTool::Spray)
                tool_rail_cell(app: app, tool: CanvasTool::Smudge)
                tool_rail_cell(app: app, tool: CanvasTool::Liquify)
                tool_rail_cell(app: app, tool: CanvasTool::Eraser)
                tool_rail_cell(app: app, tool: CanvasTool::IntersectEraser)
                tool_rail_cell(app: app, tool: CanvasTool::Bucket)
                tool_rail_cell(app: app, tool: CanvasTool::EncloseFill)
                tool_rail_cell(app: app, tool: CanvasTool::Eyedropper)
                tool_rail_cell(app: app, tool: CanvasTool::CurvePen)
                tool_rail_cell(app: app, tool: CanvasTool::VectorPen)
                tool_rail_cell(app: app, tool: CanvasTool::Shape)
                tool_rail_cell(app: app, tool: CanvasTool::Text)
                tool_rail_cell(app: app, tool: CanvasTool::Hand)
                tool_rail_cell(app: app, tool: CanvasTool::Rotate)
            }
        }
    }
}

/// Complete dynamic docked tool options panel shared by SAI2 and CSP workspaces.
/// 100% reuses MisaRin2's precision `Swipe` scale tracks, `streamline_switch`, and native popovers.
#[component]
pub fn docked_tool_options_panel(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6, padding_x: 8, padding_y: 6) {
            match app.canvas_controls.active_tool {
                CanvasTool::Pen => {
                    sai2_pen_options_panel(app: app)
                }
                CanvasTool::PerspectivePen => {
                    sai2_pen_options_panel(app: app)
                }
                CanvasTool::CurvePen => {
                    sai2_pen_options_panel(app: app)
                }
                CanvasTool::Eraser => {
                    eraser_size_control(app: app)
                }
                CanvasTool::IntersectEraser => {
                    eraser_size_control(app: app)
                }
                CanvasTool::Spray => {
                    sai2_spray_options_panel(app: app)
                }
                CanvasTool::Smudge => {
                    sai2_smudge_options_panel(app: app)
                }
                CanvasTool::Liquify => {
                    sai2_liquify_options_panel(app: app)
                }
                CanvasTool::VectorPen => {
                    sai2_vector_pen_options_panel(app: app)
                }
                CanvasTool::Shape => {
                    sai2_shape_options_panel(app: app)
                }
                CanvasTool::Bucket => {
                    sai2_bucket_options_panel(app: app)
                }
                CanvasTool::EncloseFill => {
                    enclose_options_docked(app: app)
                }
                CanvasTool::MagicWand => {
                    wand_options_inline(app: app)
                }
                CanvasTool::Selection => {
                    Column(gap: 6) {
                        Picker(
                            id: sai2_opt_sel_shape,
                            label: tr! { "zh-Hans" => "选区形状", "zh-Hant" => "選區形狀", "en" => "Selection Shape", "ja" => "選択形状", "ko" => "선택 모양" },
                            selected: app.brush_options.selection_shape,
                            style: segmented,
                            label_hidden: true,
                        ) => app.set_selection_params(
                            app.brush_options.selection_shape,
                            app.brush_options.selection_additive,
                            app.tools.selection_pen_size,
                        )
                        Row(gap: 8, align: center) {
                            Switch(
                                id: sai2_opt_sel_add,
                                label: tr! { "zh-Hans" => "叠加", "zh-Hant" => "疊加", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                                checked: app.brush_options.selection_additive,
                                style: checkbox,
                            ) => app.set_selection_params(
                                app.brush_options.selection_shape,
                                app.brush_options.selection_additive,
                                app.tools.selection_pen_size,
                            )
                            Spacer
                            Button(
                                id: sai2_opt_sel_desel,
                                label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                                height: 26,
                                enabled: app.selection.has_selection,
                                variant: sharp_btn,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                                    font_size: 12,
                                    lines: 1,
                                )
                            } => app.deselect()
                        }
                    }
                }
                CanvasTool::Lasso => {
                    Column(gap: 6) {
                        lasso_mask_switch(app: app)
                        Row(gap: 8, align: center) {
                            Switch(
                                id: sai2_opt_lasso_add,
                                label: tr! { "zh-Hans" => "叠加", "zh-Hant" => "疊加", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                                checked: app.brush_options.selection_additive,
                                style: checkbox,
                            ) => app.set_selection_params(
                                app.brush_options.selection_shape,
                                app.brush_options.selection_additive,
                                app.tools.selection_pen_size,
                            )
                            Spacer
                            Button(
                                id: sai2_opt_lasso_desel,
                                label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                                height: 26,
                                enabled: app.selection.has_selection,
                                variant: sharp_btn,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                                    font_size: 12,
                                    lines: 1,
                                )
                            } => app.deselect()
                        }
                    }
                }
                CanvasTool::SelectionPen => {
                    sai2_selection_pen_options_panel(app: app)
                }
                CanvasTool::LayerAdjust => {
                    Column(gap: 6) {
                        Switch(
                            id: sai2_opt_la_crop,
                            label: tr! { "zh-Hans" => "裁剪超界", "zh-Hant" => "裁剪超界", "en" => "Crop Outside", "ja" => "キャンバス外切抜", "ko" => "밖 자르기" },
                            checked: app.tools.layer_adjust_crop_outside,
                            style: checkbox,
                        ) => app.set_layer_adjust_crop_outside(app.tools.layer_adjust_crop_outside)
                        Button(
                            id: sai2_opt_la_ft,
                            label: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" },
                            width: fill,
                            height: 26,
                            variant: sharp_btn,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" },
                                font_size: 12,
                                lines: 1,
                            )
                        } => app.begin_free_transform()
                    }
                }
                CanvasTool::Rotate => {
                    rotate_options_inline(app: app)
                }
                CanvasTool::Text => {
                    sai2_text_options_panel(app: app)
                }
                CanvasTool::Eyedropper => {
                    Column(gap: 6) {
                        Row(gap: 8, align: center) {
                            ColorPicker(
                                id: sai2_opt_eye_fg,
                                label: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "Foreground", "ja" => "描画色", "ko" => "전경색" },
                                label_hidden: true,
                                width: 24,
                                height: 24,
                                corner: 1,
                                current: app.color.primary_argb,
                            ) => app.set_primary_color_argb(app.color.primary_argb)
                            Text(content: app.color.primary_hex, style: code, lines: 1)
                            Spacer
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "无视图层效果",
                                "zh-Hant" => "無視圖層效果",
                                "en" => "Ignore Layer Effects",
                                "ja" => "レイヤー効果を無視",
                                "ko" => "레이어 효과 무시",
                            },
                            detail: tr! {
                                "zh-Hans" => "开启后直接吸取图层原始颜色，忽略正片叠底等混合模式、不透明度与剪贴蒙版叠加效果。",
                                "zh-Hant" => "開啟後直接吸取圖層原始顏色，忽略色彩增值等混合模式、不透明度與剪裁遮色片疊加效果。",
                                "en" => "Sample raw layer pixels directly, ignoring blend modes (such as Multiply), layer opacity, and clipping masks.",
                                "ja" => "オンにすると乗算などの合成モード・不透明度・クリッピングマスクを無視してレイヤー本来の色を採取します。",
                                "ko" => "켜면 곱하기 등의 혼합 모드, 불투명도, 클리핑 마스크를 무시하고 레이어의 원본 색상을 추출합니다.",
                            },
                        ) {
                            Switch(
                                id: sai2_opt_eye_ignore_fx,
                                label: tr! {
                                    "zh-Hans" => "无视图层效果",
                                    "zh-Hant" => "無視圖層效果",
                                    "en" => "Ignore Layer Effects",
                                    "ja" => "レイヤー効果を無視",
                                    "ko" => "레이어 효과 무시",
                                },
                                checked: app.tools.eyedropper_ignore_layer_effects,
                                style: checkbox,
                            ) => app.set_eyedropper_ignore_layer_effects(app.tools.eyedropper_ignore_layer_effects)
                        }
                    }
                }
                CanvasTool::Hand => {
                    Button(
                        id: sai2_opt_hand_reset,
                        label: tr! { "zh-Hans" => "复位视图", "zh-Hant" => "重設檢視", "en" => "Reset View", "ja" => "表示リセット", "ko" => "보기 초기화" },
                        width: fill,
                        height: 26,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "复位视图", "zh-Hant" => "重設檢視", "en" => "Reset View", "ja" => "表示リセット", "ko" => "보기 초기화" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.reset_view()
                }
            }
        }
    }
}

/// Docked Shape tool precision options panel (SAI2 & CSP):
/// shape variant, solid fill toggle, brush size scrub track, and virtual pressure toggle.
#[component]
pub fn sai2_shape_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 6) {
            Picker(
                id: sai2_opt_shape_var,
                label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" },
                selected: app.tools.shape_variant,
                style: segmented,
                label_hidden: true,
            ) => app.set_shape_params(app.tools.shape_variant, app.tools.shape_filled)
            Flow(gap: 6) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "绘制起点",
                        "zh-Hant" => "繪製起點",
                        "en" => "Draw Origin",
                        "ja" => "描画基準点",
                        "ko" => "그리기 기준점",
                    },
                    detail: tr! {
                        "zh-Hans" => "选择拖拽起始锚点：从左上角拉出，或以落笔处为中心向四周展开。",
                        "zh-Hant" => "選擇拖曳起始錨點：從左上角拉出，或以落筆處為中心向四周展開。",
                        "en" => "Choose where dragging anchors the shape: from the top-left corner or outward from the center.",
                        "ja" => "ドラッグ開始位置を左上基準にするか、中心から広げるかを選択します。",
                        "ko" => "드래그 시작점을 왼쪽 위 모서리로 할지 중심에서 펼칠지 선택합니다.",
                    },
                ) {
                    Picker(
                        id: sai2_opt_shape_origin,
                        label: tr! { "zh-Hans" => "绘制起点", "zh-Hant" => "繪製起點", "en" => "Draw Origin", "ja" => "描画基準点", "ko" => "그리기 기준점" },
                        selected: app.tools.shape_origin,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_shape_origin(app.tools.shape_origin)
                }
                Switch(
                    id: sai2_opt_shape_fill,
                    label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Filled", "ja" => "塗りつぶし", "ko" => "채우기" },
                    checked: app.tools.shape_filled,
                    style: checkbox,
                ) => app.set_shape_params(app.tools.shape_variant, app.tools.shape_filled)
            }
            Flow(gap: 6) {
                Stack(width: 126, height: 28) {
                    brush_size_background(app: app, tool: CanvasTool::Pen)
                    Row(gap: 0, width: 126, height: 28, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "画笔尺寸",
                                "zh-Hant" => "畫筆尺寸",
                                "en" => "Brush Size",
                                "ja" => "ブラシサイズ",
                                "ko" => "브러시 크기"
                            },
                            detail: tr! {
                                "zh-Hans" => "设置形状描边的像素直径，左右拖拽或滚动滚轮精细调节。",
                                "zh-Hant" => "設定形狀描邊的像素直徑，左右拖曳或滾動滾輪精細調節。",
                                "en" => "Set the pixel diameter of shape strokes. Drag horizontally or scroll to adjust.",
                                "ja" => "図形の輪郭線のピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                                "ko" => "도형 윤곽선의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요."
                            },
                        ) {
                            Swipe(
                                id: sai2_shape_scrub_pen_sz,
                                label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                value: draft.scrub_pen_size,
                                min: 0,
                                max: 100,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_pen_size_active,
                            ) {
                                OnCommit => app.set_pen_size_pos(draft.scrub_pen_size)
                                Stack(width: 106, height: 28) {
                                    WheelUp => app.step_pen_size(1.0)
                                    WheelDown => app.step_pen_size(-1.0)
                                    brush_size_readout(app: app)
                                }
                            } => app.preview_brush_size_pos(CanvasTool::Pen, draft.scrub_pen_size)
                        }
                        Divider
                        Stack(width: 19, height: 26, align: center) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "尺寸预设与量程",
                                    "zh-Hant" => "尺寸預設與量程",
                                    "en" => "Size Presets & Range",
                                    "ja" => "サイズプリセットと範囲",
                                    "ko" => "크기 프리셋 및 범위"
                                },
                            ) {
                                PopoverButton(
                                    id: sai2_shape_pen_size_pop_btn,
                                    icon: "chevron.down",
                                    font_size: 9,
                                    label: tr! { "zh-Hans" => "尺寸预设与量程", "zh-Hant" => "尺寸預設與量程", "en" => "Size Presets & Range", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                                    height: 19,
                                    prominence: plain,
                                    placement: below,
                                    presented: draft.pen_size_pop_open,
                                ) {
                                    pen_size_popover(app: app)
                                }
                            }
                        }
                    }
                }

                if app.features.virtual_pressure {
                    Tooltip(
                        content: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                        detail: tr! {
                            "zh-Hans" => "开启后形状描边起止两端自动收尖并应用笔刷压感动力学；关闭则保持均匀线宽。",
                            "zh-Hant" => "開啟後形狀描邊起止兩端自動收尖並套用筆刷筆壓動力學；關閉則保持均勻線寬。",
                            "en" => "Taper shape stroke ends with virtual pressure and brush dynamics; turn off for uniform stroke width.",
                            "ja" => "オンにすると図形輪郭の両端に仮想筆圧とブラシダイナミクスを適用します。オフでは均一な線幅になります。",
                            "ko" => "켜면 도형 윤곽선 양끝에 가상 필압과 브러시 다이내믹스를 적용하며, 끄면 균일한 선 굵기를 유지합니다."
                        },
                    ) {
                        Stack(variant: view_group_frame, height: 28) {
                            if app.brush_options.simulate_pressure {
                                Button(
                                    id: sai2_shape_vpress_on,
                                    label: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_simulate_pressure(false)
                            } else {
                                Button(
                                    id: sai2_shape_vpress_off,
                                    label: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_simulate_pressure(true)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Pen / PerspectivePen / CurvePen precision options panel:
/// - Row 1 (`126 + 6 + 106 = 238px`): Size precision scrub track + `pen_size_popover` & Stabilizer precision scrub track
/// - Row 2 (`242×28`): native `streamline_switch(app: app)` (or single-feature `view_group_frame` switch)
/// - CurvePen extra: native `End Curve` anchor disconnect button
#[component]
pub fn sai2_pen_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_stabilizer_active {
                Watch(value: app.brush_options.stabilizer_strength) => draft.scrub_stabilizer.set(app.brush_options.stabilizer_strength)
            }

            Column(gap: 6) {
                // Row 1: Size precision scrub track + popover (126×28) & Stabilizer precision scrub track (106×28)
                Flow(gap: 6) {
                    Stack(width: 126, height: 28) {
                        brush_size_background(app: app, tool: CanvasTool::Pen)
                        Row(gap: 0, width: 126, height: 28, align: center) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "画笔尺寸",
                                    "zh-Hant" => "畫筆尺寸",
                                    "en" => "Brush Size",
                                    "ja" => "ブラシサイズ",
                                    "ko" => "브러시 크기"
                                },
                                detail: tr! {
                                    "zh-Hans" => "设置当前笔刷的像素直径，左右拖拽或滚动滚轮精细调节。",
                                    "zh-Hant" => "設定目前筆刷的像素直徑，左右拖曳或滾動滾輪精細調節。",
                                    "en" => "Set the pixel diameter of the active brush. Drag horizontally or scroll to adjust.",
                                    "ja" => "現在のブラシのピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                                    "ko" => "현재 브러시의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요."
                                },
                            ) {
                                Swipe(
                                    id: sai2_scrub_pen_sz,
                                    label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                    value: draft.scrub_pen_size,
                                    min: 0,
                                    max: 100,
                                    axis: horizontal,
                                    track: true,
                                    continuous: true,
                                    active: draft.scrub_pen_size_active,
                                ) {
                                    OnCommit => app.set_pen_size_pos(draft.scrub_pen_size)
                                    Stack(width: 106, height: 28) {
                                        WheelUp => app.step_pen_size(1.0)
                                        WheelDown => app.step_pen_size(-1.0)
                                        brush_size_readout(app: app)
                                    }
                                } => app.preview_brush_size_pos(CanvasTool::Pen, draft.scrub_pen_size)
                            }
                            Divider
                            Stack(width: 19, height: 26, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "尺寸预设与量程",
                                        "zh-Hant" => "尺寸預設與量程",
                                        "en" => "Size Presets & Range",
                                        "ja" => "サイズプリセットと範囲",
                                        "ko" => "크기 프리셋 및 범위"
                                    },
                                ) {
                                    PopoverButton(
                                        id: sai2_pen_size_pop_btn,
                                        icon: "chevron.down",
                                        font_size: 9,
                                        label: tr! { "zh-Hans" => "尺寸预设与量程", "zh-Hant" => "尺寸預設與量程", "en" => "Size Presets & Range", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                                        height: 19,
                                        prominence: plain,
                                        placement: below,
                                        presented: draft.pen_size_pop_open,
                                    ) {
                                        pen_size_popover(app: app)
                                    }
                                }
                            }
                        }
                    }

                    Stack(width: 106, height: 28) {
                        if draft.scrub_stabilizer_active {
                            Stack(variant: scrub_box_active, width: 106, height: 28) {}
                        } else {
                            Stack(variant: scrub_box, width: 106, height: 28) {}
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "手抖修正（防抖）",
                                "zh-Hant" => "手抖修正（防手震）",
                                "en" => "Stabilizer",
                                "ja" => "手ブレ補正",
                                "ko" => "손떨림 보정"
                            },
                            detail: tr! {
                                "zh-Hans" => "平滑笔迹，减轻手抖。左右拖动微调，滚轮每格调整 4 个百分点。",
                                "zh-Hant" => "平滑筆跡，減輕手震。左右拖曳微調，滾輪每格調整 4 個百分點。",
                                "en" => "Steady your lines. Drag to fine-tune or scroll by 4 percentage points per step.",
                                "ja" => "手ブレを補正します。左右にドラッグして微調整するか、ホイールで 4% ずつ調整できます。",
                                "ko" => "손떨림을 줄입니다. 좌우로 끌어 미세 조절하거나 휠을 한 칸씩 돌려 4%p씩 조절하세요."
                            },
                        ) {
                            Swipe(
                                id: sai2_scrub_pen_stab,
                                label: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stab", "ja" => "手ブレ", "ko" => "보정" },
                                value: draft.scrub_stabilizer,
                                min: 0,
                                max: 1,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_stabilizer_active,
                            ) {
                                Stack(width: 106, height: 28) {
                                    WheelUp => app.step_stabilizer(4.0)
                                    WheelDown => app.step_stabilizer(-4.0)
                                    Column(gap: 0, width: 106, height: 26, align: center) {
                                        Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                            Text(
                                                content: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stab", "ja" => "手ブレ", "ko" => "보정" },
                                                style: caption,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                            Spacer
                                            Text(
                                                content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.stabilizer_pct },
                                                style: code,
                                                lines: 1,
                                            )
                                        }
                                        scrub_tick_track_int(pos: app.brush_options.stabilizer_pct)
                                    }
                                }
                            } => app.set_stabilizer_strength(draft.scrub_stabilizer)
                        }
                    }
                }

                // Row 2: Native streamline_switch (242×28) or single-feature view_group_frame switch
                if app.features.streamline && app.features.virtual_pressure {
                    streamline_switch(app: app)
                } else if app.features.streamline {
                    Tooltip(
                        content: tr! { "zh-Hans" => "笔触流线", "zh-Hant" => "筆觸流線", "en" => "Stroke Streamline", "ja" => "ストロークの流線補正", "ko" => "획 스트림라인" },
                        detail: tr! {
                            "zh-Hans" => "实时平滑笔迹。运笔时预测笔尖位置，停笔时预测收回。",
                            "zh-Hant" => "即時平滑筆跡。運筆時預測筆尖位置，停筆時收回預測。",
                            "en" => "Smooths strokes in real time. Predicts the pen tip as you draw and retracts the prediction when you stop.",
                            "ja" => "筆跡をリアルタイムで滑らかにします。描画中はペン先を予測し、止めると予測を引き戻します。",
                            "ko" => "획을 실시간으로 부드럽게 합니다. 그리는 동안 펜 끝 위치를 예측하고 멈추면 예측을 거둡니다."
                        },
                    ) {
                        Stack(variant: view_group_frame, height: 28) {
                            if app.brush_options.streamline_enabled {
                                Button(
                                    id: sai2_pen_streamline_only_on,
                                    label: tr! { "zh-Hans" => "流线 开", "zh-Hant" => "流線 開", "en" => "Flow On", "ja" => "流線 入", "ko" => "유선 켬" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "流线 开", "zh-Hant" => "流線 開", "en" => "Flow On", "ja" => "流線 入", "ko" => "유선 켬" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_streamline_enabled(false)
                            } else {
                                Button(
                                    id: sai2_pen_streamline_only_off,
                                    label: tr! { "zh-Hans" => "流线 关", "zh-Hant" => "流線 關", "en" => "Flow Off", "ja" => "流線 切", "ko" => "유선 끔" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "流线 关", "zh-Hant" => "流線 關", "en" => "Flow Off", "ja" => "流線 切", "ko" => "유선 끔" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_streamline_enabled(true)
                            }
                        }
                    }
                } else if app.features.virtual_pressure {
                    Tooltip(
                        content: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                        detail: tr! {
                            "zh-Hans" => "用鼠标或手指绘画时，根据移动速度和停留时间估算笔压。停留越久笔压越重。数位笔仍使用自身压感。",
                            "zh-Hant" => "用滑鼠或手指繪畫時，依移動速度和停留時間估算筆壓。停留越久筆壓越重。數位筆仍使用自身筆壓。",
                            "en" => "Estimate pressure from mouse or finger speed and contact time. Pause to press harder. A stylus keeps its own pressure.",
                            "ja" => "マウスや指の移動速度と停止時間から筆圧を推定します。長く止めるほど筆圧が強くなります。ペンでは実際の筆圧を使います。",
                            "ko" => "마우스나 손가락의 이동 속도와 머무는 시간으로 필압을 추정합니다. 오래 멈출수록 필압이 강해집니다. 펜은 자체 필압을 사용합니다."
                        },
                    ) {
                        Stack(variant: view_group_frame, height: 28) {
                            if app.brush_options.simulate_pressure {
                                Button(
                                    id: sai2_pen_vpress_only_on,
                                    label: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_simulate_pressure(false)
                            } else {
                                Button(
                                    id: sai2_pen_vpress_only_off,
                                    label: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_simulate_pressure(true)
                            }
                        }
                    }
                }

                // CurvePen anchor disconnect button
                if app.canvas_controls.active_tool == CanvasTool::CurvePen {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "断开锚点",
                            "zh-Hant" => "斷開錨點",
                            "en" => "End Curve",
                            "ja" => "アンカー解除",
                            "ko" => "앵커 해제"
                        },
                        detail: tr! {
                            "zh-Hans" => "断开当前曲线笔锚点以重新起笔（也可双击、按 Esc 或 Cmd/Ctrl+点击）。",
                            "zh-Hant" => "斷開目前曲線筆錨點以重新起筆（也可雙擊、按 Esc 或 Cmd/Ctrl+點擊）。",
                            "en" => "Disconnect the current curve brush anchor to start a new curve (or double-click / press Esc / Cmd+Click).",
                            "ja" => "現在の曲線ブラシアンカーを解除して新しく描き始めます（ダブルクリック・Esc・Cmd/Ctrl+クリックでも可）。",
                            "ko" => "현재 곡선 브러시 앵커를 해제하고 새로 시작합니다(더블클릭, Esc 또는 Cmd/Ctrl+클릭 가능)."
                        },
                    ) {
                        Button(
                            id: sai2_curve_clear,
                            label: tr! { "zh-Hans" => "断开锚点", "zh-Hant" => "斷開錨點", "en" => "End Curve", "ja" => "アンカー解除", "ko" => "앵커 해제" },
                            width: fill,
                            height: 26,
                            enabled: app.canvas_controls.curve_point_count > 0,
                            variant: sharp_btn,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "断开锚点", "zh-Hant" => "斷開錨點", "en" => "End Curve", "ja" => "アンカー解除", "ko" => "앵커 해제" },
                                font_size: 12,
                                lines: 1,
                            )
                        } => app.curve_pen_clear()
                    }
                }
            }
        }
    }
}

/// Spray options: segmented mode picker (row 1) + precision size scrub track with `spray_size_popover` (row 2).
#[component]
pub fn sai2_spray_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 6) {
            Picker(
                id: sai2_opt_spray_mode,
                label: tr! { "zh-Hans" => "喷枪模式", "zh-Hant" => "噴槍模式", "en" => "Spray Mode", "ja" => "エアブラシモード", "ko" => "에어브러시 모드" },
                selected: app.brush_options.spray_mode,
                style: segmented,
                label_hidden: true,
            ) => app.set_spray_params(app.tools.spray_size, app.tools.spray_slider_range, app.brush_options.spray_mode)

            Stack(width: 126, height: 28) {
                brush_size_background(app: app, tool: CanvasTool::Spray)
                Row(gap: 0, width: 126, height: 28, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "喷枪尺寸",
                            "zh-Hant" => "噴槍尺寸",
                            "en" => "Spray Size",
                            "ja" => "エアブラシサイズ",
                            "ko" => "에어브러시 크기"
                        },
                        detail: tr! {
                            "zh-Hans" => "设置喷枪喷洒覆盖区域的像素直径，左右拖拽或滚动滚轮精细调节。",
                            "zh-Hant" => "設定噴槍噴灑覆蓋區域的像素直徑，左右拖曳或滾動滾輪精細調節。",
                            "en" => "Set the pixel diameter of the spray area. Drag horizontally or scroll to adjust.",
                            "ja" => "噴霧範囲のピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                            "ko" => "분사 범위의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요."
                        },
                    ) {
                        Swipe(
                            id: sai2_scrub_spray_sz,
                            label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                            value: draft.scrub_spray_size,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_spray_size_active,
                        ) {
                            OnCommit => app.set_spray_size_pos(draft.scrub_spray_size)
                            Stack(width: 106, height: 28) {
                                WheelUp => app.step_spray_size(1.0)
                                WheelDown => app.step_spray_size(-1.0)
                                brush_size_readout(app: app)
                            }
                        } => app.preview_brush_size_pos(CanvasTool::Spray, draft.scrub_spray_size)
                    }
                    Divider
                    Stack(width: 19, height: 26, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "尺寸预设与量程",
                                "zh-Hant" => "尺寸預設與量程",
                                "en" => "Size Presets & Range",
                                "ja" => "サイズプリセットと範囲",
                                "ko" => "크기 프리셋 및 범위"
                            },
                        ) {
                            PopoverButton(
                                id: sai2_spray_size_pop_btn,
                                icon: "chevron.down",
                                font_size: 9,
                                label: tr! { "zh-Hans" => "尺寸预设与量程", "zh-Hant" => "尺寸預設與量程", "en" => "Size Presets & Range", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                                height: 19,
                                prominence: plain,
                                placement: below,
                                presented: draft.spray_size_pop_open,
                            ) {
                                spray_size_popover(app: app)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Smudge precision scale tracks (106×28 Size / Strength / Softness) in 2 clean rows.
#[component]
pub fn sai2_smudge_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_smudge_str_active {
                Watch(value: app.brush_options.smudge_strength) => draft.scrub_smudge_str.set(app.brush_options.smudge_strength)
            }
            if !draft.scrub_smudge_soft_active {
                Watch(value: app.brush_options.smudge_softness) => draft.scrub_smudge_soft.set(app.brush_options.smudge_softness)
            }

            Column(gap: 6) {
                bucket_texture_picker_trigger(app: app)

                if app.tools.bucket_texture != BucketTexture::Solid {
                    Flow(gap: 6) {
                        bucket_pattern_size_control(app: app)
                        bucket_pattern_density_control(app: app)
                    }
                }

                Flow(gap: 6) {
                    Stack(width: 106, height: 28) {
                        brush_size_background(app: app, tool: CanvasTool::Smudge)
                        Tooltip(
                            content: tr! { "zh-Hans" => "涂抹尺寸", "zh-Hant" => "塗抹尺寸", "en" => "Smudge Size", "ja" => "指先サイズ", "ko" => "문지르기 크기" },
                        ) {
                            Swipe(
                                id: sai2_scrub_sm_sz,
                                label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                value: draft.scrub_smudge_size,
                                min: 0,
                                max: 100,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_smudge_size_active,
                            ) {
                                OnCommit => app.set_smudge_size_pos(draft.scrub_smudge_size)
                                brush_size_readout(app: app)
                            } => app.preview_brush_size_pos(CanvasTool::Smudge, draft.scrub_smudge_size)
                        }
                    }

                    Stack(width: 106, height: 28) {
                        if draft.scrub_smudge_str_active {
                            Stack(variant: scrub_box_active, width: 106, height: 28) {}
                        } else {
                            Stack(variant: scrub_box, width: 106, height: 28) {}
                        }
                        Tooltip(
                            content: tr! { "zh-Hans" => "涂抹强度", "zh-Hant" => "塗抹強度", "en" => "Smudge Strength", "ja" => "指先の強さ", "ko" => "문지르기 강도" },
                        ) {
                            Swipe(
                                id: sai2_scrub_sm_str,
                                label: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" },
                                value: draft.scrub_smudge_str,
                                min: 0,
                                max: 1,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_smudge_str_active,
                            ) {
                                Column(gap: 0, width: 106, height: 26, align: center) {
                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                        Text(content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" }, style: caption, emphasis: secondary, lines: 1)
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.smudge_strength_pct }, style: code, lines: 1)
                                    }
                                    scrub_tick_track_int(pos: app.brush_options.smudge_strength_pct)
                                }
                            } => app.set_smudge_params(app.tools.smudge_size, draft.scrub_smudge_str, app.brush_options.smudge_softness)
                        }
                    }

                    Stack(width: 106, height: 28) {
                        if draft.scrub_smudge_soft_active {
                            Stack(variant: scrub_box_active, width: 106, height: 28) {}
                        } else {
                            Stack(variant: scrub_box, width: 106, height: 28) {}
                        }
                        Tooltip(
                            content: tr! { "zh-Hans" => "涂抹柔边", "zh-Hant" => "塗抹柔邊", "en" => "Smudge Softness", "ja" => "指先のぼかし", "ko" => "문지르기 부드러움" },
                        ) {
                            Swipe(
                                id: sai2_scrub_sm_soft,
                                label: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Soft", "ja" => "ぼかし", "ko" => "부드러움" },
                                value: draft.scrub_smudge_soft,
                                min: 0,
                                max: 1,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_smudge_soft_active,
                            ) {
                                Column(gap: 0, width: 106, height: 26, align: center) {
                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                        Text(content: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Soft", "ja" => "ぼかし", "ko" => "부드러움" }, style: caption, emphasis: secondary, lines: 1)
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.smudge_softness_pct }, style: code, lines: 1)
                                    }
                                    scrub_tick_track_int(pos: app.brush_options.smudge_softness_pct)
                                }
                            } => app.set_smudge_params(app.tools.smudge_size, app.brush_options.smudge_strength, draft.scrub_smudge_soft)
                        }
                    }
                }
            }
        }
    }
}

/// Liquify precision scale tracks (106×28 Size / Strength / Softness / Mix) in a crisp 2×2 grid.
#[component]
pub fn sai2_liquify_options_panel(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_liquify_str_active {
                Watch(value: app.brush_options.liquify_strength) => draft.scrub_liquify_str.set(app.brush_options.liquify_strength)
            }
            if !draft.scrub_liquify_soft_active {
                Watch(value: app.brush_options.liquify_softness) => draft.scrub_liquify_soft.set(app.brush_options.liquify_softness)
            }
            if !draft.scrub_liquify_blend_active {
                Watch(value: app.brush_options.liquify_mix) => draft.scrub_liquify_blend.set(app.brush_options.liquify_mix)
            }

            Column(gap: 6) {
                bucket_texture_picker_trigger(app: app)

                if app.tools.bucket_texture != BucketTexture::Solid {
                    Flow(gap: 6) {
                        bucket_pattern_size_control(app: app)
                        bucket_pattern_density_control(app: app)
                    }
                }

                Flow(gap: 6) {
                    Stack(width: 106, height: 28) {
                        brush_size_background(app: app, tool: CanvasTool::Liquify)
                        Tooltip(
                            content: tr! { "zh-Hans" => "液化尺寸", "zh-Hant" => "液化尺寸", "en" => "Liquify Size", "ja" => "ゆがみサイズ", "ko" => "유동화 크기" },
                        ) {
                            Swipe(
                                id: sai2_scrub_lq_sz,
                                label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                value: draft.scrub_liquify_size,
                                min: 0,
                                max: 100,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_liquify_size_active,
                            ) {
                                OnCommit => app.set_liquify_size_pos(draft.scrub_liquify_size)
                                brush_size_readout(app: app)
                            } => app.preview_brush_size_pos(CanvasTool::Liquify, draft.scrub_liquify_size)
                        }
                    }

                    Stack(width: 106, height: 28) {
                        if draft.scrub_liquify_str_active {
                            Stack(variant: scrub_box_active, width: 106, height: 28) {}
                        } else {
                            Stack(variant: scrub_box, width: 106, height: 28) {}
                        }
                        Tooltip(
                            content: tr! { "zh-Hans" => "液化强度", "zh-Hant" => "液化強度", "en" => "Liquify Strength", "ja" => "ゆがみの強さ", "ko" => "유동화 강도" },
                        ) {
                            Swipe(
                                id: sai2_scrub_lq_str,
                                label: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" },
                                value: draft.scrub_liquify_str,
                                min: 0,
                                max: 1,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_liquify_str_active,
                            ) {
                                Column(gap: 0, width: 106, height: 26, align: center) {
                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                        Text(content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" }, style: caption, emphasis: secondary, lines: 1)
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.liquify_strength_pct }, style: code, lines: 1)
                                    }
                                    scrub_tick_track_int(pos: app.brush_options.liquify_strength_pct)
                                }
                            } => app.set_liquify_params(app.tools.liquify_size, draft.scrub_liquify_str, app.brush_options.liquify_softness, app.brush_options.liquify_mix)
                        }
                    }

                    Stack(width: 106, height: 28) {
                        if draft.scrub_liquify_soft_active {
                            Stack(variant: scrub_box_active, width: 106, height: 28) {}
                        } else {
                            Stack(variant: scrub_box, width: 106, height: 28) {}
                        }
                        Tooltip(
                            content: tr! { "zh-Hans" => "液化柔边", "zh-Hant" => "液化柔邊", "en" => "Liquify Softness", "ja" => "ゆがみのぼかし", "ko" => "유동화 부드러움" },
                        ) {
                            Swipe(
                                id: sai2_scrub_lq_soft,
                                label: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Soft", "ja" => "ぼかし", "ko" => "부드러움" },
                                value: draft.scrub_liquify_soft,
                                min: 0,
                                max: 1,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_liquify_soft_active,
                            ) {
                                Column(gap: 0, width: 106, height: 26, align: center) {
                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                        Text(content: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Soft", "ja" => "ぼかし", "ko" => "부드러움" }, style: caption, emphasis: secondary, lines: 1)
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.liquify_softness_pct }, style: code, lines: 1)
                                    }
                                    scrub_tick_track_int(pos: app.brush_options.liquify_softness_pct)
                                }
                            } => app.set_liquify_params(app.tools.liquify_size, app.brush_options.liquify_strength, draft.scrub_liquify_soft, app.brush_options.liquify_mix)
                        }
                    }

                    Stack(width: 106, height: 28) {
                        if draft.scrub_liquify_blend_active {
                            Stack(variant: scrub_box_active, width: 106, height: 28) {}
                        } else {
                            Stack(variant: scrub_box, width: 106, height: 28) {}
                        }
                        Tooltip(
                            content: tr! { "zh-Hans" => "液化融色", "zh-Hant" => "液化融色", "en" => "Liquify Color Mix", "ja" => "ゆがみ混色", "ko" => "유동화 혼색" },
                        ) {
                            Swipe(
                                id: sai2_scrub_lq_mix,
                                label: tr! { "zh-Hans" => "融色", "zh-Hant" => "融色", "en" => "Mix", "ja" => "混色", "ko" => "혼색" },
                                value: draft.scrub_liquify_blend,
                                min: 0,
                                max: 1,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_liquify_blend_active,
                            ) {
                                Column(gap: 0, width: 106, height: 26, align: center) {
                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                        Text(content: tr! { "zh-Hans" => "融色", "zh-Hant" => "融色", "en" => "Mix", "ja" => "混色", "ko" => "혼색" }, style: caption, emphasis: secondary, lines: 1)
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.liquify_blend_pct }, style: code, lines: 1)
                                    }
                                    scrub_tick_track_int(pos: app.brush_options.liquify_blend_pct)
                                }
                            } => app.set_liquify_params(app.tools.liquify_size, app.brush_options.liquify_strength, app.brush_options.liquify_softness, draft.scrub_liquify_blend)
                        }
                    }
                }
            }
        }
    }
}

/// SelectionPen options: segmented mode picker + 106×28 size scrub track & 124×28 pressure switch + Deselect button.
#[component]
pub fn sai2_selection_pen_options_panel(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 6) {
            Picker(
                id: sai2_opt_selpen_mode,
                label: tr! { "zh-Hans" => "选区笔模式", "zh-Hant" => "選區筆模式", "en" => "Selection Pen Mode", "ja" => "選択ペンモード", "ko" => "선택 펜 모드" },
                selected: app.brush_options.selection_pen_mode,
                style: segmented,
                label_hidden: true,
            ) => app.set_selection_pen_mode(app.brush_options.selection_pen_mode)

            Flow(gap: 6) {
                Stack(width: 106, height: 28) {
                    brush_size_background(app: app, tool: CanvasTool::SelectionPen)
                    Tooltip(
                        content: tr! { "zh-Hans" => "选区笔尺寸", "zh-Hant" => "選區筆尺寸", "en" => "Selection Pen Size", "ja" => "選択ペンサイズ", "ko" => "선택 펜 크기" },
                    ) {
                        Swipe(
                            id: sai2_scrub_sel_sz,
                            label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                            value: draft.scrub_sel_pen_size,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_sel_pen_size_active,
                        ) {
                            OnCommit => app.set_selection_pen_size_pos(draft.scrub_sel_pen_size)
                            brush_size_readout(app: app)
                        } => app.preview_brush_size_pos(CanvasTool::SelectionPen, draft.scrub_sel_pen_size)
                    }
                }

                selection_pen_pressure_switch(app: app)
            }

            Button(
                id: sai2_opt_selpen_desel,
                label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                width: fill,
                height: 26,
                enabled: app.selection.has_selection,
                variant: sharp_btn,
            ) {
                Text(
                    content: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                    font_size: 12,
                    lines: 1,
                )
            } => app.deselect()
        }
    }
}

/// VectorPen options: mode picker + Rubber Band / Auto Add-Delete checkboxes + 2×2 action grid.
#[component]
pub fn sai2_vector_pen_options_panel(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            Picker(
                id: sai2_opt_vpen_mode,
                label: tr! { "zh-Hans" => "钢笔模式", "zh-Hant" => "鋼筆模式", "en" => "Pen Mode", "ja" => "ペンモード", "ko" => "펜 모드" },
                selected: app.brush_options.vector_pen_mode,
                style: segmented,
                label_hidden: true,
            ) => app.set_vector_pen_params(
                app.brush_options.vector_pen_mode,
                app.brush_options.vector_pen_rubber_band,
                app.brush_options.vector_pen_auto_add_delete,
            )

            Flow(gap: 8) {
                Switch(
                    id: sai2_opt_vpen_rubber,
                    label: tr! { "zh-Hans" => "橡皮筋", "zh-Hant" => "橡皮筋", "en" => "Rubber Band", "ja" => "ラバーバンド", "ko" => "고무 밴드" },
                    checked: app.brush_options.vector_pen_rubber_band,
                    style: checkbox,
                ) => app.set_vector_pen_params(
                    app.brush_options.vector_pen_mode,
                    app.brush_options.vector_pen_rubber_band,
                    app.brush_options.vector_pen_auto_add_delete,
                )
                Switch(
                    id: sai2_opt_vpen_auto,
                    label: tr! { "zh-Hans" => "自动增删", "zh-Hant" => "自動增刪", "en" => "Auto Add/Delete", "ja" => "自動追加/削除", "ko" => "자동 추가/삭제" },
                    checked: app.brush_options.vector_pen_auto_add_delete,
                    style: checkbox,
                ) => app.set_vector_pen_params(
                    app.brush_options.vector_pen_mode,
                    app.brush_options.vector_pen_rubber_band,
                    app.brush_options.vector_pen_auto_add_delete,
                )
            }

            Column(gap: 3) {
                Row(gap: 3, align: center) {
                    Button(
                        id: sai2_opt_vpen_sel,
                        label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" },
                        width: fill,
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 3,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.vector_pen_make_selection(false)
                    Button(
                        id: sai2_opt_vpen_stroke,
                        label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "描線", "ko" => "획" },
                        width: fill,
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 2,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "描線", "ko" => "획" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.vector_pen_stroke_path()
                }
                Row(gap: 3, align: center) {
                    Button(
                        id: sai2_opt_vpen_fill,
                        label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Fill", "ja" => "塗り", "ko" => "채우기" },
                        width: fill,
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 3,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Fill", "ja" => "塗り", "ko" => "채우기" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.vector_pen_fill_path()
                    Button(
                        id: sai2_opt_vpen_clear,
                        label: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "クリア", "ko" => "지우기" },
                        width: fill,
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count > 0,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "クリア", "ko" => "지우기" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.vector_pen_clear()
                }
            }
        }
    }
}

/// Bucket fill options: 106×28 Tolerance & Close Gap precision scrub tracks + native `bucket_aa_popover`
/// + All Layers / Contiguous / Swallow checkboxes + Swallow mode picker.
#[component]
pub fn sai2_bucket_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_bucket_tol_active {
                Watch(value: app.tools.bucket_tolerance_pos) => draft.scrub_bucket_tol.set(app.tools.bucket_tolerance_pos)
            }
            if !draft.scrub_bucket_gap_active {
                Watch(value: app.tools.bucket_gap_pos) => draft.scrub_bucket_gap.set(app.tools.bucket_gap_pos)
            }

            Column(gap: 6) {
                bucket_texture_picker_trigger(app: app)

                if app.tools.bucket_texture != BucketTexture::Solid {
                    Flow(gap: 6) {
                        bucket_pattern_size_control(app: app)
                        bucket_pattern_density_control(app: app)
                    }
                }

                Flow(gap: 6) {
                    Stack(width: 106, height: 28) {
                        if draft.scrub_bucket_tol_active {
                            Stack(variant: scrub_box_active, width: 106, height: 28) {}
                        } else {
                            Stack(variant: scrub_box, width: 106, height: 28) {}
                        }
                        Tooltip(
                            content: tr! { "zh-Hans" => "油漆桶容差", "zh-Hant" => "油漆桶容差", "en" => "Fill Tolerance", "ja" => "塗りつぶし許容値", "ko" => "채우기 허용치" },
                        ) {
                            Swipe(
                                id: sai2_scrub_bkt_tol,
                                label: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" },
                                value: draft.scrub_bucket_tol,
                                min: 0,
                                max: 100,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_bucket_tol_active,
                            ) {
                                Column(gap: 0, width: 106, height: 26, align: center) {
                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                        Text(content: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" }, style: caption, emphasis: secondary, lines: 1)
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.tools.bucket_tolerance }, style: code, lines: 1)
                                    }
                                    scrub_tick_track(pos: draft.scrub_bucket_tol)
                                }
                            } => app.set_bucket_tolerance_pos(draft.scrub_bucket_tol)
                        }
                    }

                    Stack(width: 106, height: 28) {
                        if draft.scrub_bucket_gap_active {
                            Stack(variant: scrub_box_active, width: 106, height: 28) {}
                        } else {
                            Stack(variant: scrub_box, width: 106, height: 28) {}
                        }
                        Tooltip(
                            content: tr! { "zh-Hans" => "闭合间隙", "zh-Hant" => "閉合間隙", "en" => "Close Gap", "ja" => "隙間閉じ", "ko" => "틈새 닫기" },
                            detail: tr! {
                                "zh-Hans" => "填色时沿线头方向补齐缺口，不改动线稿。数值为最大连接距离（0–64 像素），设为 0 关闭。",
                                "zh-Hant" => "填色時沿線頭方向補齊缺口，不改動線稿。數值為最大連接距離（0–64 像素），設為 0 關閉。",
                                "en" => "Follow the direction of line ends to bridge gaps during filling without changing the line art. Set the maximum distance (0–64 px), or use 0 to turn this off.",
                                "ja" => "塗りつぶすときだけ線の端の向きに沿って隙間を閉じます。元の線画は変わりません。接続する最大距離（0～64 px）を指定し、0 で無効にします。",
                                "ko" => "채울 때 선 끝의 방향을 따라 틈을 메우며 원본 선화는 바꾸지 않습니다. 최대 연결 거리(0~64 px)를 지정하세요. 0으로 설정하면 꺼집니다.",
                            },
                        ) {
                            Swipe(
                                id: sai2_scrub_bkt_gap,
                                label: tr! { "zh-Hans" => "间隙", "zh-Hant" => "間隙", "en" => "Gap", "ja" => "隙間", "ko" => "틈새" },
                                value: draft.scrub_bucket_gap,
                                min: 0,
                                max: 100,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_bucket_gap_active,
                            ) {
                                Column(gap: 0, width: 106, height: 26, align: center) {
                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                        Text(content: tr! { "zh-Hans" => "间隙", "zh-Hant" => "間隙", "en" => "Gap", "ja" => "隙間", "ko" => "틈새" }, style: caption, emphasis: secondary, lines: 1)
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.tools.bucket_fill_gap }, style: code, lines: 1)
                                    }
                                    scrub_tick_track(pos: draft.scrub_bucket_gap)
                                }
                            } => app.set_bucket_gap_pos(draft.scrub_bucket_gap)
                        }
                    }
                }

                // Native bucket_aa_popover trigger
                Tooltip(
                    content: tr! { "zh-Hans" => "填充抗锯齿", "zh-Hant" => "填充抗鋸齒", "en" => "Fill Antialiasing", "ja" => "塗りつぶしアンチエイリアス", "ko" => "채우기 안티앨리어싱" },
                ) {
                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 0, padding_x: 5, padding_y: 0, height: 26, align: center) {
                            PopoverButton(
                                id: sai2_bkt_aa_pop,
                                icon: "assets/icons/antialias.svg",
                                label: tr! { "zh-Hans" => "抗锯齿", "zh-Hant" => "抗鋸齒", "en" => "Antialias", "ja" => "アンチエイリアス", "ko" => "안티앨리어싱" },
                                height: 24,
                                prominence: plain,
                                placement: below,
                                presented: draft.bkt_aa_pop_open,
                            ) {
                                bucket_aa_popover(app: app)
                            }
                            if app.tools.bucket_antialias_level == 0 {
                                Button(
                                    id: sai2_bkt_aa_0,
                                    label: tr! { "zh-Hans" => "抗锯齿: 关闭", "zh-Hant" => "抗鋸齒: 關閉", "en" => "AA: Off", "ja" => "AA: 切", "ko" => "AA: 끔" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 关闭", "zh-Hant" => "抗鋸齒: 關閉", "en" => "AA: Off", "ja" => "AA: 切", "ko" => "AA: 끔" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else if app.tools.bucket_antialias_level <= 3 {
                                Button(
                                    id: sai2_bkt_aa_std,
                                    label: tr! { "zh-Hans" => "抗锯齿: 标准", "zh-Hant" => "抗鋸齒: 標準", "en" => "AA: Std", "ja" => "AA: 標準", "ko" => "AA: 표준" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 标准", "zh-Hant" => "抗鋸齒: 標準", "en" => "AA: Std", "ja" => "AA: 標準", "ko" => "AA: 표준" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else if app.tools.bucket_antialias_level <= 6 {
                                Button(
                                    id: sai2_bkt_aa_sm,
                                    label: tr! { "zh-Hans" => "抗锯齿: 平滑", "zh-Hant" => "抗鋸齒: 平滑", "en" => "AA: Smooth", "ja" => "AA: 滑らか", "ko" => "AA: 부드럽게" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 平滑", "zh-Hant" => "抗鋸齒: 平滑", "en" => "AA: Smooth", "ja" => "AA: 滑らか", "ko" => "AA: 부드럽게" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else {
                                Button(
                                    id: sai2_bkt_aa_sf,
                                    label: tr! { "zh-Hans" => "抗锯齿: 柔和", "zh-Hant" => "抗鋸齒: 柔和", "en" => "AA: Soft", "ja" => "AA: ソフト", "ko" => "AA: 소프트" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 柔和", "zh-Hant" => "抗鋸齒: 柔和", "en" => "AA: Soft", "ja" => "AA: ソフト", "ko" => "AA: 소프트" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            }
                        }
                    }
                }

                Flow(gap: 8) {
                    Switch(
                        id: sai2_opt_bkt_all,
                        label: tr! { "zh-Hans" => "跨层", "zh-Hant" => "跨層", "en" => "All", "ja" => "全層", "ko" => "전체" },
                        checked: app.tools.bucket_sample_all_layers,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                    Switch(
                        id: sai2_opt_bkt_contig,
                        label: tr! { "zh-Hans" => "连续", "zh-Hant" => "連續", "en" => "Contig", "ja" => "隣接", "ko" => "인접" },
                        checked: app.tools.bucket_contiguous,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                    Switch(
                        id: sai2_opt_bkt_swallow,
                        label: tr! { "zh-Hans" => "吞色线", "zh-Hant" => "吞色線", "en" => "Swallow", "ja" => "色線", "ko" => "색선" },
                        checked: app.tools.bucket_swallow_color_line,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                }

                if app.tools.bucket_swallow_color_line {
                    Picker(
                        id: sai2_opt_bkt_swallow_mode,
                        label: tr! { "zh-Hans" => "色线模式", "zh-Hant" => "色線模式", "en" => "Line Mode", "ja" => "色線モード", "ko" => "색선 모드" },
                        selected: app.tools.bucket_swallow_mode,
                        style: menu,
                        label_hidden: true,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                }
            }
        }
    }
}

/// Text tool options: 100% reuses MisaRin2's Font Picker button, B/I/U/S control group,
/// scrubbable Font Size + `NumberInput` + `text_size_popover`, Text Color picker,
/// `text_typography_popover` (Line Height, Tracking, Rotation, Antialias, Stroke),
/// Alignment & Orientation pickers, and Text plugin actions.
#[component]
pub fn sai2_text_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_text_font_size_active {
                Watch(value: app.text_tool.font_size) => draft.scrub_text_font_size.set(app.text_tool.font_size)
            }
            if !draft.text_size_pop_open {
                Watch(value: app.text_tool.font_size) => draft.text_size_input.set(app.text_tool.font_size)
            }
            if !draft.scrub_text_line_height_active {
                Watch(value: app.text_tool.line_height) => draft.scrub_text_line_height.set(app.text_tool.line_height)
            }
            if !draft.scrub_text_letter_spacing_active {
                Watch(value: app.text_tool.letter_spacing) => draft.scrub_text_letter_spacing.set(app.text_tool.letter_spacing)
            }
            if !draft.scrub_text_stroke_width_active {
                Watch(value: app.text_tool.stroke_width) => draft.scrub_text_stroke_width.set(app.text_tool.stroke_width)
            }
            if !draft.scrub_text_rotation_active {
                Watch(value: app.text_tool.rotation_deg) => draft.scrub_text_rotation.set(app.text_tool.rotation_deg)
            }

            Column(gap: 6) {
                // 1. Font Family Picker
                Button(
                    id: sai2_opt_txt_font,
                    label: app.text_tool.font_family,
                    width: fill,
                    height: 26,
                    variant: sharp_btn,
                ) {
                    Label(
                        title: app.text_tool.font_family,
                        icon: "assets/icons/tool_text.svg",
                        font_size: 12,
                    )
                } => app.open_dialog(DialogKind::FontPicker)

                // 2. B / I / U / S toggles + Text Fill Color
                Row(gap: 6, align: center) {
                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 0, padding_x: 0, padding_y: 0, height: 26, align: center) {
                            if app.text_tool.bold {
                                Button(
                                    id: sai2_opt_txt_b_on,
                                    label: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(false, app.text_tool.italic, app.text_tool.underline, app.text_tool.strikethrough)
                            } else {
                                Button(
                                    id: sai2_opt_txt_b_off,
                                    label: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(true, app.text_tool.italic, app.text_tool.underline, app.text_tool.strikethrough)
                            }
                            Divider
                            if app.text_tool.italic {
                                Button(
                                    id: sai2_opt_txt_i_on,
                                    label: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, false, app.text_tool.underline, app.text_tool.strikethrough)
                            } else {
                                Button(
                                    id: sai2_opt_txt_i_off,
                                    label: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, true, app.text_tool.underline, app.text_tool.strikethrough)
                            }
                            Divider
                            if app.text_tool.underline {
                                Button(
                                    id: sai2_opt_txt_u_on,
                                    label: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, false, app.text_tool.strikethrough)
                            } else {
                                Button(
                                    id: sai2_opt_txt_u_off,
                                    label: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, true, app.text_tool.strikethrough)
                            }
                            Divider
                            if app.text_tool.strikethrough {
                                Button(
                                    id: sai2_opt_txt_s_on,
                                    label: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, app.text_tool.underline, false)
                            } else {
                                Button(
                                    id: sai2_opt_txt_s_off,
                                    label: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, app.text_tool.underline, true)
                            }
                        }
                    }

                    Spacer

                    Tooltip(
                        content: tr! { "zh-Hans" => "文字颜色", "zh-Hant" => "文字顏色", "en" => "Text Color", "ja" => "文字色", "ko" => "텍스트 색상" },
                    ) {
                        ColorPicker(
                            id: sai2_opt_txt_color,
                            label: tr! { "zh-Hans" => "文字颜色", "zh-Hant" => "文字顏色", "en" => "Text Color", "ja" => "文字色", "ko" => "텍스트 색상" },
                            label_hidden: true,
                            width: 24,
                            height: 24,
                            corner: 1,
                            current: app.color.primary_argb,
                        ) => app.set_text_tool_color(app.color.primary_argb)
                    }
                }

                // 3. Scrubbable Font Size + NumberInput + text_size_popover & text_typography_popover
                Flow(gap: 6) {
                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, height: 26, align: center) {
                            Swipe(
                                id: sai2_scrub_txt_size,
                                label: tr! { "zh-Hans" => "字号", "zh-Hant" => "字號", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                value: draft.scrub_text_font_size,
                                min: 6,
                                max: 1000,
                                axis: horizontal,
                                distance: 160,
                                continuous: true,
                                active: draft.scrub_text_font_size_active,
                            ) {
                                OnCommit => app.commit_text_tool_style(
                                    draft.scrub_text_font_size,
                                    app.text_tool.line_height,
                                    app.text_tool.letter_spacing,
                                    app.text_tool.align,
                                    app.text_tool.orientation,
                                    app.text_tool.antialias,
                                    app.text_tool.stroke_enabled,
                                    app.text_tool.stroke_color_argb,
                                    app.text_tool.stroke_width,
                                )
                                Text(
                                    content: tr! { "zh-Hans" => "字号", "zh-Hant" => "字號", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            } => app.preview_text_tool_style(
                                draft.scrub_text_font_size,
                                app.text_tool.line_height,
                                app.text_tool.letter_spacing,
                                app.text_tool.align,
                                app.text_tool.orientation,
                                app.text_tool.antialias,
                                app.text_tool.stroke_enabled,
                                app.text_tool.stroke_color_argb,
                                app.text_tool.stroke_width,
                            )
                            NumberInput(
                                id: sai2_opt_txt_size,
                                label: tr! { "zh-Hans" => "字号", "zh-Hant" => "字號", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                label_hidden: true,
                                value: draft.scrub_text_font_size,
                                min: 6,
                                max: 1000,
                                step: 1,
                                precision: 0,
                            ) => app.set_text_tool_style(
                                draft.scrub_text_font_size,
                                app.text_tool.line_height,
                                app.text_tool.letter_spacing,
                                app.text_tool.align,
                                app.text_tool.orientation,
                                app.text_tool.antialias,
                                app.text_tool.stroke_enabled,
                                app.text_tool.stroke_color_argb,
                                app.text_tool.stroke_width,
                            )
                            Divider
                            PopoverButton(
                                id: sai2_txt_size_pop_btn,
                                icon: "chevron.down",
                                font_size: 9,
                                label: tr! { "zh-Hans" => "字号预设", "zh-Hant" => "字號預設", "en" => "Size Presets", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                                height: 19,
                                prominence: plain,
                                placement: below,
                                presented: draft.text_size_pop_open,
                            ) {
                                text_size_popover(app: app)
                            }
                        }
                    }

                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, height: 26, align: center) {
                            PopoverButton(
                                id: sai2_txt_typo_pop_btn,
                                label: tr! { "zh-Hans" => "排版", "zh-Hant" => "排版", "en" => "Type", "ja" => "文字組み", "ko" => "조판" },
                                icon: "chevron.down",
                                height: 26,
                                prominence: plain,
                                placement: below,
                                presented: draft.text_typo_pop_open,
                            ) {
                                text_typography_popover(app: app)
                            }
                            if app.text_tool.stroke_enabled {
                                Button(
                                    id: sai2_txt_typo_badge_stroke,
                                    label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "縁", "ko" => "외곽선" },
                                    height: 24,
                                    variant: sharp_toggle_on,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "縁", "ko" => "외곽선" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.text_typo_pop_open.toggle()
                            }
                            if app.text_tool.rotation_deg > 0.05 || app.text_tool.rotation_deg < -0.05 {
                                Button(
                                    id: sai2_txt_typo_badge_rot,
                                    label: tr! { "zh-Hans" => "{deg}°", "zh-Hant" => "{deg}°", "en" => "{deg}°", "ja" => "{deg}°", "ko" => "{deg}°"; deg: app.text_tool.rotation_deg },
                                    height: 24,
                                    variant: sharp_toggle_on,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "{deg}°", "zh-Hant" => "{deg}°", "en" => "{deg}°", "ja" => "{deg}°", "ko" => "{deg}°"; deg: app.text_tool.rotation_deg },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.text_typo_pop_open.toggle()
                            }
                        }
                    }
                }

                // 4. Alignment & Writing Orientation
                Flow(gap: 6) {
                    Picker(
                        id: sai2_opt_txt_align,
                        label: tr! { "zh-Hans" => "对齐", "zh-Hant" => "對齊", "en" => "Align", "ja" => "揃え", "ko" => "정렬" },
                        selected: app.text_tool.align,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        app.text_tool.stroke_width,
                    )

                    Picker(
                        id: sai2_opt_txt_orient,
                        label: tr! { "zh-Hans" => "方向", "zh-Hant" => "方向", "en" => "Direction", "ja" => "向き", "ko" => "방향" },
                        selected: app.text_tool.orientation,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        app.text_tool.stroke_width,
                    )
                }

                if app.features.plugins && app.plugins.has_menu_text {
                    Flow(gap: 4) {
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "text" {
                                Button(
                                    id: sai2_txt_plg_action,
                                    label: item.label,
                                    height: 26,
                                    variant: sharp_btn,
                                ) {
                                    Label(
                                        title: item.label,
                                        icon: "assets/icons/plugin.svg",
                                        font_size: 12,
                                    )
                                } => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }
            }
        }
    }
}
