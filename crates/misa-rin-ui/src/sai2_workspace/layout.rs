//! SAI2 left dock layout columns, tablet dock, studio body, and compact tool grid.

use super::{docked_tool_options_panel, docked_tool_options_panel_props};
use crate::AppWindows;
use crate::actions_panel::*;
use crate::panels::{
    brush_quick_panel,
    brush_quick_panel_props,
    color_palettes_and_recent_section,
    color_palettes_and_recent_section_props,
    color_quick_swatches_row,
    color_quick_swatches_row_props,
    color_sliders_panel,
    color_sliders_panel_props,
    color_wheel_native_view,
    color_wheel_native_view_props,
    layers_panel_docked,
    layers_panel_docked_props,
    navigator_section,
    navigator_section_props,
    reference_and_3d_panel,
    reference_and_3d_panel_props,
};
use crate::state::{Sai2StudioTab, Sai2TabletTab, StudioDraft};
use crate::tool_bar::{fg_bg_transparent_swatch_cluster, fg_bg_transparent_swatch_cluster_props, tool_rail_cell, tool_rail_cell_props};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CanvasTool};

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
                tool_rail_cell(app: app, tool: CanvasTool::Scatter)
                tool_rail_cell(app: app, tool: CanvasTool::Smudge)
                tool_rail_cell(app: app, tool: CanvasTool::Grab)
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

