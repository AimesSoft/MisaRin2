//! Desktop/CSP/Tablet dock column shells and inner tab switchers.

use super::{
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
    color_wheel_section,
    color_wheel_section_props,
    layers_panel_docked,
    layers_panel_docked_props,
    navigator_section,
    navigator_section_props,
    reference_and_3d_panel,
    reference_and_3d_panel_props,
};
use crate::AppWindows;
use crate::actions_panel::*;
use crate::sai2_workspace::{docked_tool_options_panel, docked_tool_options_panel_props};
use crate::state::{
    CspColorTab,
    CspLeftTab,
    CspTabletTab,
    DesktopInnerTab,
    InspectorTab,
    StudioDraft,
};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CanvasTool};

/// Shared resizable desktop inner dock column (`画室 | 参考 | 动作`),
/// reused by both default/CSP right dual-column dock and SAI2 left studio column.
#[component(cached)]
pub fn desktop_inner_dock_column(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: dock_column) {
            Column(gap: 0) {
                Stack(variant: tab_strip, height: 30) {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 8, padding_x: 8, padding_y: 0, height: 30, align: center) {
                            Column(gap: 1, align: center) {
                                if draft.desktop_inner_tab == DesktopInnerTab::Studio {
                                    Button(
                                        id: inner_tab_studio_on,
                                        label: tr! { "zh-Hans" => "画室", "zh-Hant" => "畫室", "en" => "Studio", "ja" => "アトリエ", "ko" => "스튜디오" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "画室", "zh-Hant" => "畫室", "en" => "Studio", "ja" => "アトリエ", "ko" => "스튜디오" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.desktop_inner_tab.set(DesktopInnerTab::Studio)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: inner_tab_studio_off,
                                        label: tr! { "zh-Hans" => "画室", "zh-Hant" => "畫室", "en" => "Studio", "ja" => "アトリエ", "ko" => "스튜디오" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "画室", "zh-Hant" => "畫室", "en" => "Studio", "ja" => "アトリエ", "ko" => "스튜디오" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.desktop_inner_tab.set(DesktopInnerTab::Studio)
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.desktop_inner_tab == DesktopInnerTab::Reference3d {
                                    Button(
                                        id: inner_tab_ref3d_on,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "참고" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "참고" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.desktop_inner_tab.set(DesktopInnerTab::Reference3d)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: inner_tab_ref3d_off,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "참고" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "참고" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.desktop_inner_tab.set(DesktopInnerTab::Reference3d)
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.desktop_inner_tab == DesktopInnerTab::Actions {
                                    Button(
                                        id: inner_tab_actions_on,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.desktop_inner_tab.set(DesktopInnerTab::Actions)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: inner_tab_actions_off,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.desktop_inner_tab.set(DesktopInnerTab::Actions)
                                }
                            }
                        }
                    }
                }
                Divider

                match draft.desktop_inner_tab {
                    DesktopInnerTab::Studio => {
                        ScrollView(indicators: hidden) {
                            Column(gap: 0) {
                                if app.panels.navigator_open {
                                    navigator_section(app: app)
                                    Divider
                                }
                                color_wheel_section(app: app, windows: windows)
                            }
                        }
                    }
                    DesktopInnerTab::Reference3d => {
                        ScrollView(indicators: hidden) {
                            Column(gap: 8, padding: 8) {
                                reference_and_3d_panel(app: app, windows: windows)
                            }
                        }
                    }
                    DesktopInnerTab::Actions => {
                        actions_panel(app: app)
                    }
                }
            }
        }
    }
}

/// PC (`expanded`) side-by-side 2-column resizable darkroom dock (`画室/参考/动作` | `图层`).
/// The two heavy columns are cached individually; leaving the split wrapper uncached
/// avoids nesting cached views and keeps CSP layout cost aligned with SAI2.
#[component]
pub fn right_desktop_dock(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: dock_panel) {
            SplitPane(
                id: right_dock_split,
                axis: horizontal,
                ratio: draft.right_split_ratio,
                min_first: 220,
                min_second: 204,
            ) {
                desktop_inner_dock_column(app: app, windows: windows)
                layers_panel_docked(app: app)
            }
        }
    }
}

/// Compact lower color switcher for CSP left column (`色轮 | 色板` + Hex + quick swatches & controls).
/// Reuses existing wheel/palette/quick-swatch/slider blocks without duplicating FG/BG (already in `left_tool_rail`).
#[component]
pub fn csp_color_section(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 0) {
            Stack(variant: tab_strip, height: 28) {
                Row(gap: 6, padding_x: 8, padding_y: 0, height: 28, align: center) {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 6, height: 28, align: center) {
                            Column(gap: 1, align: center) {
                                if draft.csp_color_tab == CspColorTab::Wheel || !app.features.palette_area {
                                    Button(
                                        id: csp_col_wheel_on,
                                        label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_color_tab.set(CspColorTab::Wheel)
                                    Stack(variant: active_accent_line, width: 24, height: 2) {}
                                } else {
                                    Button(
                                        id: csp_col_wheel_off,
                                        label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_color_tab.set(CspColorTab::Wheel)
                                }
                            }
                            if app.features.palette_area {
                                Column(gap: 1, align: center) {
                                    if draft.csp_color_tab == CspColorTab::Palette {
                                        Button(
                                            id: csp_col_pal_on,
                                            label: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatches", "ja" => "色見本", "ko" => "팔레트" },
                                            height: 24,
                                            variant: bare_tab_active,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatches", "ja" => "色見本", "ko" => "팔레트" },
                                                font_size: 12,
                                                lines: 1,
                                            )
                                        } => draft.csp_color_tab.set(CspColorTab::Palette)
                                        Stack(variant: active_accent_line, width: 24, height: 2) {}
                                    } else {
                                        Button(
                                            id: csp_col_pal_off,
                                            label: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatches", "ja" => "色見本", "ko" => "팔레트" },
                                            height: 24,
                                            variant: bare_tab_idle,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatches", "ja" => "色見本", "ko" => "팔레트" },
                                                font_size: 12,
                                                lines: 1,
                                            )
                                        } => draft.csp_color_tab.set(CspColorTab::Palette)
                                    }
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

            Column(gap: 4, padding_x: 8, padding_y: 4) {
                if draft.csp_color_tab == CspColorTab::Wheel || !app.features.palette_area {
                    color_wheel_native_view(app: app, wheel_height: 184.0)
                } else {
                    Stack(height: 184) {
                        ScrollView(indicators: hidden) {
                            color_palettes_and_recent_section(app: app)
                        }
                    }
                }

                if app.features.palette_area {
                    color_quick_swatches_row(app: app)
                }

                Row(gap: 4, align: center) {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 4, align: center) {
                            if draft.color_sliders_open {
                                Button(
                                    id: csp_cw_sliders_on,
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
                                    id: csp_cw_sliders_off,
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
                                    id: csp_cw_manage_pal,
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
                            }
                        }
                    }
                    if app.features.palette_area {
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
                                id: csp_cw_pop_pal,
                                icon: "assets/icons/palette.svg",
                                font_size: 13,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "浮动色卡", "zh-Hant" => "浮動色卡", "en" => "Floating Palette", "ja" => "フローティングパレット", "ko" => "플로팅 팔레트" },
                            ) => windows.palette_window.open()
                        }
                    }
                }

                if draft.color_sliders_open {
                    color_sliders_panel(app: app)
                }
            }
        }
    }
}

/// Shared CSP left studio body (used by both desktop `csp_left_dock_column` and tablet `csp_tablet_left_dock`):
/// - Brush tools (`Pen` / `PerspectivePen` / `CurvePen` / `SelectionPen` / `Shape`) with `favorite_brushes_area`:
///   scrollable `brush_quick_panel` (top) -> shared 18-tool `docked_tool_options_panel` (middle) -> compact `csp_color_section` (bottom).
/// - All other tools: scrollable `docked_tool_options_panel` (top) -> compact `csp_color_section` (bottom).
#[component]
pub fn csp_studio_body(app: misarin::Client, windows: AppWindows) -> impl View {
    ui! {
        if app.features.favorite_brushes_area
            && (app.canvas_controls.active_tool == CanvasTool::Pen
                || app.canvas_controls.active_tool == CanvasTool::PerspectivePen
                || app.canvas_controls.active_tool == CanvasTool::CurvePen
                || app.canvas_controls.active_tool == CanvasTool::SelectionPen
                || app.canvas_controls.active_tool == CanvasTool::Shape)
        {
            Column(gap: 0) {
                brush_quick_panel(app: app)
                Divider
                docked_tool_options_panel(app: app)
                Divider
                csp_color_section(app: app, windows: windows)
            }
        } else {
            Column(gap: 0) {
                ScrollView(indicators: hidden) {
                    docked_tool_options_panel(app: app)
                }
                Divider
                csp_color_section(app: app, windows: windows)
            }
        }
    }
}

/// CSP left inner column (`工具·属性 | 动作`):
/// Uses independent `draft.csp_left_tab` so it never collides with Floating layout's `desktop_inner_tab`.
#[component]
pub fn csp_left_dock_column(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: dock_column) {
            Column(gap: 0) {
                Stack(variant: tab_strip, height: 30) {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 8, padding_x: 8, padding_y: 0, height: 30, align: center) {
                            Column(gap: 1, align: center) {
                                if draft.csp_left_tab != CspLeftTab::Actions {
                                    Button(
                                        id: csp_left_tab_bc_on,
                                        label: tr! {
                                            "zh-Hans" => "工具·属性",
                                            "zh-Hant" => "工具·屬性",
                                            "en" => "Tool·Prop",
                                            "ja" => "ツール・属性",
                                            "ko" => "도구·속성"
                                        },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "工具·属性",
                                                "zh-Hant" => "工具·屬性",
                                                "en" => "Tool·Prop",
                                                "ja" => "ツール・属性",
                                                "ko" => "도구·속성"
                                            },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_left_tab.set(CspLeftTab::Studio)
                                    Stack(variant: active_accent_line, width: 38, height: 2) {}
                                } else {
                                    Button(
                                        id: csp_left_tab_bc_off,
                                        label: tr! {
                                            "zh-Hans" => "工具·属性",
                                            "zh-Hant" => "工具·屬性",
                                            "en" => "Tool·Prop",
                                            "ja" => "ツール・属性",
                                            "ko" => "도구·속성"
                                        },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "工具·属性",
                                                "zh-Hant" => "工具·屬性",
                                                "en" => "Tool·Prop",
                                                "ja" => "ツール・属性",
                                                "ko" => "도구·속성"
                                            },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_left_tab.set(CspLeftTab::Studio)
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.csp_left_tab == CspLeftTab::Actions {
                                    Button(
                                        id: csp_left_tab_act_on,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_left_tab.set(CspLeftTab::Actions)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: csp_left_tab_act_off,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_left_tab.set(CspLeftTab::Actions)
                                }
                            }
                        }
                    }
                }
                Divider

                if draft.csp_left_tab == CspLeftTab::Actions {
                    actions_panel(app: app)
                } else {
                    csp_studio_body(app: app, windows: windows)
                }
            }
        }
    }
}

/// CSP right single column: `图层 | 参考` switcher.
/// - `图层`: Navigator (when open) directly above full Layers stack.
/// - `参考`: full-height Reference & 3D panel.
#[component]
pub fn csp_right_dock_column(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: dock_panel) {
            Column(gap: 0) {
                Stack(variant: tab_strip, height: 30) {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 8, padding_x: 8, padding_y: 0, height: 30, align: center) {
                            Column(gap: 1, align: center) {
                                if draft.csp_right_top_tab != DesktopInnerTab::Reference3d {
                                    Button(
                                        id: csp_right_tab_nav_on,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_right_top_tab.set(DesktopInnerTab::Studio)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: csp_right_tab_nav_off,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_right_top_tab.set(DesktopInnerTab::Studio)
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.csp_right_top_tab == DesktopInnerTab::Reference3d {
                                    Button(
                                        id: csp_right_tab_ref_on,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "참고" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "참고" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_right_top_tab.set(DesktopInnerTab::Reference3d)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: csp_right_tab_ref_off,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "참고" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "참고" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_right_top_tab.set(DesktopInnerTab::Reference3d)
                                }
                            }
                        }
                    }
                }
                Divider

                if draft.csp_right_top_tab == DesktopInnerTab::Reference3d {
                    ScrollView(indicators: hidden) {
                        Column(gap: 8, padding: 8) {
                            reference_and_3d_panel(app: app, windows: windows)
                        }
                    }
                } else {
                    if app.panels.navigator_open {
                        navigator_section(app: app)
                        Divider
                    }
                    layers_panel_docked(app: app)
                }
            }
        }
    }
}

/// iPad (`medium`) collapsible 244px right inspector dock reusing the exact same panels.
#[component(cached)]
pub fn right_inspector_dock(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: dock_panel) {
            Column(gap: 0) {
                // Bare 4-tab darkroom header matching r3/ipad.png + Actions
                Stack(variant: tab_strip, height: 30) {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 6, padding_x: 8, padding_y: 0, height: 30, align: center) {
                            Column(gap: 1, align: center) {
                                if draft.inspector_tab == InspectorTab::Layers {
                                    Button(
                                        id: ipad_tab_layers_on,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.inspector_tab.set(InspectorTab::Layers)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: ipad_tab_layers_off,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.inspector_tab.set(InspectorTab::Layers)
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.inspector_tab == InspectorTab::ColorBrush {
                                    Button(
                                        id: ipad_tab_cb_on,
                                        label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Color", "ja" => "カラー", "ko" => "색상" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Color", "ja" => "カラー", "ko" => "색상" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.inspector_tab.set(InspectorTab::ColorBrush)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: ipad_tab_cb_off,
                                        label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Color", "ja" => "カラー", "ko" => "색상" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Color", "ja" => "カラー", "ko" => "색상" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.inspector_tab.set(InspectorTab::ColorBrush)
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.inspector_tab == InspectorTab::Reference3d {
                                    Button(
                                        id: ipad_tab_ref_on,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.inspector_tab.set(InspectorTab::Reference3d)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: ipad_tab_ref_off,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.inspector_tab.set(InspectorTab::Reference3d)
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.inspector_tab == InspectorTab::Actions {
                                    Button(
                                        id: ipad_tab_actions_on,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.inspector_tab.set(InspectorTab::Actions)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: ipad_tab_actions_off,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.inspector_tab.set(InspectorTab::Actions)
                                }
                            }
                        }
                    }
                }
                Divider

                match draft.inspector_tab {
                    InspectorTab::Layers => {
                        Column(gap: 0) {
                            if app.panels.navigator_open {
                                navigator_section(app: app)
                                Divider
                            }
                            layers_panel_docked(app: app)
                        }
                    }
                    InspectorTab::ColorBrush => {
                        ScrollView(indicators: hidden) {
                            color_wheel_section(app: app, windows: windows)
                        }
                    }
                    InspectorTab::Reference3d => {
                        ScrollView(indicators: hidden) {
                            Column(gap: 8, padding: 8) {
                                reference_and_3d_panel(app: app, windows: windows)
                            }
                        }
                    }
                    InspectorTab::Actions => {
                        actions_panel(app: app)
                    }
                }
            }
        }
    }
}

/// Tablet (`medium`) inner-left dock for CSP workspace (sits right beside `tablet_tool_rail`):
/// defaults to Sub Tool · Tool Property · Color Wheel, with quick tabs for Layers / Reference / Actions.
#[component]
pub fn csp_tablet_left_dock(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: dock_panel) {
            Column(gap: 0) {
                Stack(variant: tab_strip, height: 30) {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 6, padding_x: 8, padding_y: 0, height: 30, align: center) {
                            Column(gap: 1, align: center) {
                                if draft.csp_tablet_tab == CspTabletTab::SubTool {
                                    Button(
                                        id: csp_tab_t_sub_on,
                                        label: tr! { "zh-Hans" => "子工具·属性", "zh-Hant" => "子工具·屬性", "en" => "Sub Tool", "ja" => "サブツール", "ko" => "보조도구" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "子工具·属性", "zh-Hant" => "子工具·屬性", "en" => "Sub Tool", "ja" => "サブツール", "ko" => "보조도구" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_tablet_tab.set(CspTabletTab::SubTool)
                                    Stack(variant: active_accent_line, width: 38, height: 2) {}
                                } else {
                                    Button(
                                        id: csp_tab_t_sub_off,
                                        label: tr! { "zh-Hans" => "子工具·属性", "zh-Hant" => "子工具·屬性", "en" => "Sub Tool", "ja" => "サブツール", "ko" => "보조도구" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "子工具·属性", "zh-Hant" => "子工具·屬性", "en" => "Sub Tool", "ja" => "サブツール", "ko" => "보조도구" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_tablet_tab.set(CspTabletTab::SubTool)
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.csp_tablet_tab == CspTabletTab::Layers {
                                    Button(
                                        id: csp_tab_t_layers_on,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_tablet_tab.set(CspTabletTab::Layers)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: csp_tab_t_layers_off,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_tablet_tab.set(CspTabletTab::Layers)
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.csp_tablet_tab == CspTabletTab::Reference3d {
                                    Button(
                                        id: csp_tab_t_ref_on,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_tablet_tab.set(CspTabletTab::Reference3d)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: csp_tab_t_ref_off,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_tablet_tab.set(CspTabletTab::Reference3d)
                                }
                            }
                            Column(gap: 1, align: center) {
                                if draft.csp_tablet_tab == CspTabletTab::Actions {
                                    Button(
                                        id: csp_tab_t_act_on,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                        height: 24,
                                        variant: bare_tab_active,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_tablet_tab.set(CspTabletTab::Actions)
                                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                                } else {
                                    Button(
                                        id: csp_tab_t_act_off,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                        height: 24,
                                        variant: bare_tab_idle,
                                    ) {
                                        Text(
                                            content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => draft.csp_tablet_tab.set(CspTabletTab::Actions)
                                }
                            }
                        }
                    }
                }
                Divider

                match draft.csp_tablet_tab {
                    CspTabletTab::SubTool => {
                        csp_studio_body(app: app, windows: windows)
                    }
                    CspTabletTab::Layers => {
                        Column(gap: 0) {
                            if app.panels.navigator_open {
                                navigator_section(app: app)
                                Divider
                            }
                            layers_panel_docked(app: app)
                        }
                    }
                    CspTabletTab::Reference3d => {
                        ScrollView(indicators: hidden) {
                            Column(gap: 8, padding: 8) {
                                reference_and_3d_panel(app: app, windows: windows)
                            }
                        }
                    }
                    CspTabletTab::Actions => {
                        actions_panel(app: app)
                    }
                }
            }
        }
    }
}
