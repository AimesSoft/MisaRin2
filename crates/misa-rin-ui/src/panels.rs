//! Studio Graphite Native darkroom dock panels shared across PC (`expanded`),
//! iPad (`medium`), and iPhone (`compact` `BottomSheet`):
//! - PC Side-by-Side 2-Column Dock (`right_desktop_dock`):
//!   - Resizable nested horizontal `SplitPane` (`right_dock_split`, default ratio `0.48`):
//!   - Inner Column (`min_first: 184`, default ~216px): subtle `画室 | 参考 | 动作` switcher, defaulting to `画室`
//!     with 3 straight-cut 1px-divided sections: Navigator (96px thumb) | True Native HSV Color Wheel (184px) + 8 Swatches | Frameless Quick Brushes
//!   - Outer Column (`min_second: 196`, default ~234px): Permanent full Layers panel (27 blend modes, clip/lock,
//!     opacity slider, full-width draggable list with 34×26 thumbnails & ContextMenu,
//!     and fixed 30px bottom bare-icon CRUD bar)
//! - iPad Collapsible Dock (`right_inspector_dock`): reuses the exact same panels in a 244px dock.

use crate::AppWindows;
use crate::actions_panel::*;
use crate::palette_grid::{active_palette_grid, active_palette_grid_props};
use crate::plugin_ui::{pixel_image_view, pixel_image_view_props};
use crate::sai2_workspace::{docked_tool_options_panel, docked_tool_options_panel_props};
use crate::state::{
    CspColorTab, CspLeftTab, CspTabletTab, DesktopInnerTab, InspectorTab, StudioDraft,
};
use crate::tool_bar::{scrub_tick_track, scrub_tick_track_props};
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, CanvasTool, ColorPickerMode, DialogKind, LayerSummary, PerspectiveMode,
};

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

/// Section 1: Compact Navigator (title + zoom readout + 96px thumbnail + `- [slider] +`).
#[component]
pub fn navigator_section(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6, padding_x: 10, padding_y: 8) {
            Row(gap: 6, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "导航器", "zh-Hant" => "導覽器", "en" => "Navigator", "ja" => "ナビゲーター", "ko" => "내비게이터" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "复位画布视图",
                        "zh-Hant" => "重設畫布檢視",
                        "en" => "Reset Canvas View",
                        "ja" => "キャンバス表示をリセット",
                        "ko" => "캔버스 보기 초기화"
                    },
                    keys: "cmd+0",
                    detail: tr! {
                        "zh-Hans" => "将画布缩放、旋转与偏移恢复为适应窗口的默认视角。",
                        "zh-Hant" => "將畫布縮放、旋轉與偏移恢復為符合視窗的預設視角。",
                        "en" => "Restore canvas zoom, rotation, and pan to the default fit-to-window view.",
                        "ja" => "拡大率・回転・位置をウィンドウに収まる初期状態へ戻します。",
                        "ko" => "캔버스 확대, 회전 및 위치를 창에 맞는 기본 시점으로 되돌립니다."
                    },
                ) {
                    Button(
                        id: nav_reset_zoom,
                        label: tr! { "zh-Hans" => "{z}×", "zh-Hant" => "{z}×", "en" => "{z}×", "ja" => "{z}×", "ko" => "{z}×"; z: app.view.zoom },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "{z}×", "zh-Hant" => "{z}×", "en" => "{z}×", "ja" => "{z}×", "ko" => "{z}×"; z: app.view.zoom },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.reset_view()
                }
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "画布导航缩略图",
                    "zh-Hant" => "畫布導覽縮圖",
                    "en" => "Navigator Thumbnail",
                    "ja" => "ナビゲーターサムネイル",
                    "ko" => "내비게이터 썸네일"
                },
                detail: tr! {
                    "zh-Hans" => "实时预览整张画布的构图全貌，便于局部细化时把握整体画面。",
                    "zh-Hant" => "即時預覽整張畫布的構圖全貌，便於局部細化時把握整體畫面。",
                    "en" => "Live full-canvas overview to monitor composition while working on details.",
                    "ja" => "細部を描き込みながらキャンバス全体の構図バランスをリアルタイム確認できます。",
                    "ko" => "세부를 그리는 동안 캔버스 전체 구도를 실시간으로 확인할 수 있습니다."
                },
            ) {
                Stack(height: 96) {
                    pixel_image_view(
                        source: app.view.navigator_thumbnail_url,
                        checker: true,
                        checker_cell: 6,
                    )
                }
            }
            Row(gap: 4, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "缩小视图",
                        "zh-Hant" => "縮小檢視",
                        "en" => "Zoom Out",
                        "ja" => "キャンバスを縮小",
                        "ko" => "캔버스 축소"
                    },
                    detail: tr! {
                        "zh-Hans" => "按预设档位逐级缩小画布显示比例，便于检查整体构图与留白。",
                        "zh-Hant" => "依預設檔位逐級縮小畫布顯示比例，便於檢查整體構圖與留白。",
                        "en" => "Step down the canvas zoom level to inspect overall composition and framing.",
                        "ja" => "プリセット段階で表示倍率を下げ、全体の構図や余白を確認します。",
                        "ko" => "단계별로 캔버스 배율을 줄여 전체 구도와 여백을 확인합니다."
                    },
                ) {
                    IconButton(
                        id: nav_zoom_out,
                        icon: "minus",
                        font_size: 12,
                        height: 22,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "缩小", "zh-Hant" => "縮小", "en" => "Zoom Out", "ja" => "縮小", "ko" => "축소" },
                    ) => app.set_view_zoom(
                        if app.view.zoom > 4.0 {
                            2.0
                        } else {
                            if app.view.zoom > 1.5 {
                                1.0
                            } else {
                                if app.view.zoom > 0.6 {
                                    0.5
                                } else {
                                    0.25
                                }
                            }
                        }
                    )
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "画布缩放倍率",
                        "zh-Hant" => "畫布縮放倍率",
                        "en" => "Canvas Zoom Slider",
                        "ja" => "キャンバス拡大率スライダー",
                        "ko" => "캔버스 확대 배율 슬라이더"
                    },
                    detail: tr! {
                        "zh-Hans" => "拖动滑块在 5% 至 3200% 间无级调节画布的显示缩放比例。",
                        "zh-Hant" => "拖曳滑桿在 5% 至 3200% 間無段調節畫布的顯示縮放比例。",
                        "en" => "Drag to smoothly adjust canvas magnification between 5% and 3200%.",
                        "ja" => "5%〜3200% の範囲でキャンバス表示倍率を滑らかに調整します。",
                        "ko" => "드래그하여 5%에서 3200% 사이로 캔버스 배율을 세밀하게 조절합니다."
                    },
                ) {
                    Slider(
                        id: nav_zoom,
                        label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "拡大率", "ko" => "확대" },
                        label_hidden: true,
                        current: app.view.zoom_pos,
                        continuous: true,
                        min: 0,
                        max: 1,
                        step: 0.005,
                    ) => app.set_view_zoom_pos(app.view.zoom_pos)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "放大视图",
                        "zh-Hant" => "放大檢視",
                        "en" => "Zoom In",
                        "ja" => "キャンバスを拡大",
                        "ko" => "캔버스 확대"
                    },
                    detail: tr! {
                        "zh-Hans" => "按预设档位逐级放大画布显示比例，便于精细勾线与像素修边。",
                        "zh-Hant" => "依預設檔位逐級放大畫布顯示比例，便於精細勾線與像素修邊。",
                        "en" => "Step up the canvas zoom level for crisp linework and pixel-level touch-ups.",
                        "ja" => "プリセット段階で表示倍率を上げ、細かな線画やエッジ修正を行います。",
                        "ko" => "단계별로 캔버스 배율을 높여 섬세한 선화와 픽셀 보정을 진행합니다."
                    },
                ) {
                    IconButton(
                        id: nav_zoom_in,
                        icon: "plus",
                        font_size: 12,
                        height: 22,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "放大", "zh-Hant" => "放大", "en" => "Zoom In", "ja" => "拡大", "ko" => "확대" },
                    ) => app.set_view_zoom(
                        if app.view.zoom < 0.5 {
                            0.5
                        } else {
                            if app.view.zoom < 1.0 {
                                1.0
                            } else {
                                if app.view.zoom < 2.0 {
                                    2.0
                                } else {
                                    4.0
                                }
                            }
                        }
                    )
                }
            }
        }
    }
}

/// Shared 4-platform NativeView HSV Color Wheel host (single `NativeView(id: color_wheel)` definition).
#[component]
pub fn color_wheel_native_view(app: misarin::Client, wheel_height: f64) -> impl View {
    ui! {
        Tooltip(
            content: tr! {
                "zh-Hans" => "HSV 色轮",
                "zh-Hant" => "HSV 色輪",
                "en" => "HSV Color Wheel",
                "ja" => "HSV カラーホイール",
                "ko" => "HSV 색상환"
            },
            detail: tr! {
                "zh-Hans" => "外环选择色相、内区调节饱和度与明度，直观拾取当前前景色。",
                "zh-Hant" => "外環選擇色相、內區調節飽和度與明度，直觀拾取目前前景色。",
                "en" => "Drag the outer ring for hue and inner field for saturation and value.",
                "ja" => "外周リングで色相、内側の領域で彩度と明度を直感的に選びます。",
                "ko" => "바깥 고리에서 색조를, 안쪽 영역에서 채도와 명도를 직관적으로 고릅니다."
            },
        ) {
            Stack(height: wheel_height) {
                NativeView(
                    id: color_wheel,
                    label: tr! { "zh-Hans" => "HSV 色环", "zh-Hant" => "HSV 色環", "en" => "HSV Color Wheel", "ja" => "HSV カラーホイール", "ko" => "HSV 색상환" },
                    swiftui: "native/color_wheel.swiftui.swift",
                    winui3: "native/color_wheel.winui3.cpp",
                    compose: "native/color_wheel.compose.kt",
                    gtk: "native/color_wheel.gtk.rs",
                    gpui: "native/color_wheel.gpui.rs",
                    qt: "native/color_wheel.qt.cpp",
                    web: "native/color_wheel.web.js",
                ) {
                    NativeValue(name: hue, value: app.color.primary_h)
                    NativeValue(name: saturation, value: app.color.primary_s)
                    NativeValue(name: value, value: app.color.primary_v)
                    NativeValue(name: primary_rgb, value: app.color.primary_argb)
                    NativeValue(name: secondary_rgb, value: app.color.secondary_argb)
                    NativeValue(name: dark_brightness, value: app.preferences.dark_brightness)
                    NativeNumber(
                        id: hue_num,
                        label: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" },
                        current: app.color.primary_h,
                        min: 0,
                        max: 360,
                        step: 1,
                    ) => app.set_primary_color_hsv(app.color.primary_h, app.color.primary_s, app.color.primary_v, app.color.primary_a)
                    NativeAction(
                        id: swap_colors,
                        label: tr! { "zh-Hans" => "交换前背景色", "zh-Hant" => "交換前背景色", "en" => "Swap Colors", "ja" => "描画色/背景色切替", "ko" => "전경/배경색 전환" },
                    ) => app.swap_primary_secondary_colors()
                    Fallback {
                        ColorPicker(
                            id: cw_fallback_pick,
                            label: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "Primary", "ja" => "描画色", "ko" => "전경색" },
                            current: app.color.primary_argb,
                        ) => app.set_primary_color_argb(app.color.primary_argb)
                    }
                }
            }
        }
    }
}

/// Section 2: True Native 4-Platform HSV Color Wheel (`NativeView(id: color_wheel)` in 184px square),
/// 8-swatch studio/cel row, recent colors strip, active palette dynamic swatch grid,
/// and dedicated `ColorPickerMode::Swatches` full swatch view.
#[component]
pub fn color_wheel_section(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 6, padding_x: 10, padding_y: 8) {
            Row(gap: 6, align: center) {
                if app.features.palette_area && app.color.picker_mode == ColorPickerMode::Swatches {
                    Text(
                        content: tr! { "zh-Hans" => "色卡", "zh-Hant" => "色卡", "en" => "Swatches", "ja" => "スウォッチ", "ko" => "견본" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Color Wheel", "ja" => "カラーホイール", "ko" => "색상환" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                }
                Spacer
                Text(
                    content: app.color.primary_hex,
                    style: code,
                    font_size: 11,
                    emphasis: secondary,
                    lines: 1,
                )
            }

            if !app.features.palette_area || app.color.picker_mode != ColorPickerMode::Swatches {
                // Shared 4-platform NativeView HSV Color Wheel contract (exact square height: 184)
                color_wheel_native_view(app: app, wheel_height: 184.0)

                // Compact studio quick swatches row (fits cleanly in 184px min width)
                if app.features.palette_area {
                    color_quick_swatches_row(app: app)
                }
            }

            // Compact micro action row (`滑块 / 管理 / 浮窗 / 交换`)
            Row(gap: 4, align: center) {
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    Row(gap: 4, align: center) {
                        if draft.color_sliders_open {
                            Button(
                                id: cw_sliders_on,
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
                                id: cw_sliders_off,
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
                                id: color_open_palette,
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
                            id: cw_pop_palette_win,
                            icon: "assets/icons/palette.svg",
                            font_size: 13,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "플로팅" },
                        ) => windows.palette_window.open()
                    }
                }
                Tooltip(
                    content: tr! { "zh-Hans" => "交换前背景色", "zh-Hant" => "交換前背景色", "en" => "Swap Foreground & Background", "ja" => "描画色と背景色を切替", "ko" => "전경색과 배경색 전환" },
                    keys: app.keymap.swap_colors,
                ) {
                    IconButton(
                        id: cw_swap_inline,
                        icon: "assets/icons/swap.svg",
                        font_size: 14,
                        height: 24,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "交换前背景色", "zh-Hant" => "交換前背景色", "en" => "Swap", "ja" => "切替", "ko" => "전환" },
                    ) => app.swap_primary_secondary_colors()
                }
            }

            // Expandable precise HSV/RGB/Hex & 4-mode controls
            if draft.color_sliders_open {
                color_sliders_panel(app: app)
            }

            // Extra quick-create row, active palette selector strip + swatch grid, and recent colors
            if app.features.palette_area {
                color_palettes_and_recent_section(app: app)
            }
        }
    }
}

/// Reusable 5-swatch studio quick color row (`墨黑 / 肤色 / 阴影紫 / 炭灰 / 纯白`).
#[component]
pub fn color_quick_swatches_row(app: misarin::Client) -> impl View {
    ui! {
        Flow(gap: 4) {
            Tooltip(
                content: tr! { "zh-Hans" => "墨黑线稿", "zh-Hant" => "墨黑線稿", "en" => "Line Ink", "ja" => "線画黒", "ko" => "선화 흑색" },
            ) {
                Button(
                    id: sw_ink,
                    label: tr! { "zh-Hans" => "墨黑", "zh-Hant" => "墨黑", "en" => "Ink", "ja" => "墨", "ko" => "먹색" },
                ) {
                    Stack(variant: swatch_ink, width: 16, height: 16) {}
                } => app.set_primary_color_argb(4280032292)
            }
            Tooltip(
                content: tr! { "zh-Hans" => "暖肤色", "zh-Hant" => "暖膚色", "en" => "Warm Skin", "ja" => "暖色肌", "ko" => "따뜻한 피부색" },
            ) {
                Button(
                    id: sw_skin,
                    label: tr! { "zh-Hans" => "肤色", "zh-Hant" => "膚色", "en" => "Skin", "ja" => "肌", "ko" => "피부" },
                ) {
                    Stack(variant: swatch_skin, width: 16, height: 16) {}
                } => app.set_primary_color_argb(4294169528)
            }
            Tooltip(
                content: tr! { "zh-Hans" => "阴影紫", "zh-Hant" => "陰影紫", "en" => "Shadow Violet", "ja" => "影紫", "ko" => "그림자 보라" },
            ) {
                Button(
                    id: sw_violet,
                    label: tr! { "zh-Hans" => "阴影紫", "zh-Hant" => "陰影紫", "en" => "Violet", "ja" => "紫", "ko" => "보라" },
                ) {
                    Stack(variant: swatch_violet, width: 16, height: 16) {}
                } => app.set_primary_color_argb(4286343912)
            }
            Tooltip(
                content: tr! { "zh-Hans" => "炭灰", "zh-Hant" => "炭灰", "en" => "Charcoal", "ja" => "チャコール", "ko" => "차콜" },
            ) {
                Button(
                    id: sw_charcoal,
                    label: tr! { "zh-Hans" => "炭灰", "zh-Hant" => "炭灰", "en" => "Charcoal", "ja" => "灰", "ko" => "회색" },
                ) {
                    Stack(variant: swatch_charcoal, width: 16, height: 16) {}
                } => app.set_primary_color_argb(4281348152)
            }
            Tooltip(
                content: tr! { "zh-Hans" => "高光白", "zh-Hant" => "高光白", "en" => "Paper White", "ja" => "ハイライト白", "ko" => "하이라이트 흰색" },
            ) {
                Button(
                    id: sw_white,
                    label: tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" },
                ) {
                    Stack(variant: swatch_white, width: 16, height: 16) {}
                } => app.set_primary_color_argb(4294243574)
            }
        }
    }
}

/// Reusable expandable precise HSV/RGB/Hex & picker-mode controls.
#[component]
pub fn color_sliders_panel(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 5, padding_y: 2) {
            Picker(
                id: color_mode_pick,
                label: tr! { "zh-Hans" => "取色模式", "zh-Hant" => "取色模式", "en" => "Picker Mode", "ja" => "ピッカー形式", "ko" => "선택 모드" },
                selected: app.color.picker_mode,
                style: menu,
                label_hidden: true,
            ) => app.set_color_picker_mode(app.color.picker_mode)

            Row(gap: 6, align: center) {
                ColorPicker(
                    id: primary_color_pick,
                    label: tr! { "zh-Hans" => "前景", "zh-Hant" => "前景", "en" => "FG", "ja" => "描画", "ko" => "전경" },
                    label_hidden: true,
                    current: app.color.primary_argb,
                ) => app.set_primary_color_argb(app.color.primary_argb)
                ColorPicker(
                    id: secondary_color_pick,
                    label: tr! { "zh-Hans" => "背景", "zh-Hant" => "背景", "en" => "BG", "ja" => "背景", "ko" => "배경" },
                    label_hidden: true,
                    current: app.color.secondary_argb,
                ) => app.set_secondary_color_argb(app.color.secondary_argb)
                TextInput(
                    id: color_hex_field,
                    label: tr! { "zh-Hans" => "Hex", "zh-Hant" => "Hex", "en" => "Hex", "ja" => "Hex", "ko" => "Hex" },
                    label_hidden: true,
                    current: app.color.primary_hex,
                    prompt: tr! { "zh-Hans" => "#RRGGBB", "zh-Hant" => "#RRGGBB", "en" => "#RRGGBB", "ja" => "#RRGGBB", "ko" => "#RRGGBB" },
                ) => app.set_primary_color_hex(app.color.primary_hex)
            }

            if !app.features.palette_area || app.color.picker_mode != ColorPickerMode::Swatches {
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "H", "zh-Hant" => "H", "en" => "H", "ja" => "H", "ko" => "H" }, style: code, emphasis: secondary)
                    Slider(
                        id: hsv_h,
                        label: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" },
                        label_hidden: true,
                        current: app.color.primary_h,
                        continuous: true,
                        min: 0,
                        max: 360,
                        step: 1,
                    ) => app.set_primary_color_hsv(app.color.primary_h, app.color.primary_s, app.color.primary_v, app.color.primary_a)
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" }, style: code, emphasis: secondary)
                    Slider(
                        id: hsv_s,
                        label: tr! { "zh-Hans" => "饱和度", "zh-Hant" => "飽和度", "en" => "Saturation", "ja" => "彩度", "ko" => "채도" },
                        label_hidden: true,
                        current: app.color.primary_s,
                        continuous: true,
                        min: 0,
                        max: 1,
                        step: 0.01,
                    ) => app.set_primary_color_hsv(app.color.primary_h, app.color.primary_s, app.color.primary_v, app.color.primary_a)
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "V", "zh-Hant" => "V", "en" => "V", "ja" => "V", "ko" => "V" }, style: code, emphasis: secondary)
                    Slider(
                        id: hsv_v,
                        label: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Value", "ja" => "明度", "ko" => "명도" },
                        label_hidden: true,
                        current: app.color.primary_v,
                        continuous: true,
                        min: 0,
                        max: 1,
                        step: 0.01,
                    ) => app.set_primary_color_hsv(app.color.primary_h, app.color.primary_s, app.color.primary_v, app.color.primary_a)
                }
                Text(
                    content: tr! {
                        "zh-Hans" => "RGB ({r}, {g}, {b}) · A {a}",
                        "zh-Hant" => "RGB ({r}, {g}, {b}) · A {a}",
                        "en" => "RGB ({r}, {g}, {b}) · A {a}",
                        "ja" => "RGB ({r}, {g}, {b}) · A {a}",
                        "ko" => "RGB ({r}, {g}, {b}) · A {a}";
                        r: app.color.primary_r,
                        g: app.color.primary_g,
                        b: app.color.primary_b,
                        a: app.color.primary_a
                    },
                    style: code,
                    emphasis: secondary,
                )
            }
        }
    }
}

/// Reusable active palette selector strip + dynamic swatch grid (with ContextMenu) + recent colors strip.
#[component]
pub fn color_palettes_and_recent_section(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 4) {
            if app.color.picker_mode == ColorPickerMode::Swatches {
                Row(gap: 4, align: center) {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 4, align: center) {
                            Button(
                                id: sw_mode_extract,
                                label: tr! { "zh-Hans" => "提色", "zh-Hant" => "提色", "en" => "Extract", "ja" => "抽出", "ko" => "추출" },
                                height: 24,
                                variant: sharp_micro,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "提色", "zh-Hant" => "提色", "en" => "Extract", "ja" => "抽出", "ko" => "추출" },
                                    font_size: 11,
                                    lines: 1,
                                )
                            } => app.extract_palette_from_canvas(8)
                            Button(
                                id: sw_mode_gradient,
                                label: tr! { "zh-Hans" => "渐变", "zh-Hant" => "漸層", "en" => "Gradient", "ja" => "グラデ", "ko" => "그라데" },
                                height: 24,
                                variant: sharp_micro,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "渐变", "zh-Hant" => "漸層", "en" => "Gradient", "ja" => "グラデ", "ko" => "그라데" },
                                    font_size: 11,
                                    lines: 1,
                                )
                            } => app.generate_gradient_palette()
                            Button(
                                id: sw_mode_new,
                                label: tr! { "zh-Hans" => "新建", "zh-Hant" => "新建", "en" => "New", "ja" => "新規", "ko" => "신규" },
                                height: 24,
                                variant: sharp_micro,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "新建", "zh-Hant" => "新建", "en" => "New", "ja" => "新規", "ko" => "신규" },
                                    font_size: 11,
                                    lines: 1,
                                )
                            } => app.create_palette_card("")
                        }
                    }
                    Button(
                        id: cw_back_wheel,
                        label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.set_color_picker_mode(ColorPickerMode::Wheel)
                }
            }

            // Active palette selector strip + real clickable dynamic swatch grid
            Column(gap: 4, padding_y: 2) {
                if app.color.active_palette_id != "" {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 2, align: center) {
                            ForEach(items: app.color.palette_cards, key: id) |card| {
                                if card.id == app.color.active_palette_id {
                                    Stack(variant: doc_tab_active, height: 24) {
                                        Button(
                                            id: pal_dock_tab_on,
                                            label: card.name,
                                            height: 24,
                                            variant: bare_tab_active,
                                        ) {
                                            Row(padding_x: 4, align: center) {
                                                Text(content: card.name, font_size: 11, lines: 1)
                                            }
                                        } => app.select_palette_card(card.id)
                                    }
                                } else {
                                    Stack(variant: doc_tab_idle, height: 24) {
                                        Button(
                                            id: pal_dock_tab_off,
                                            label: card.name,
                                            height: 24,
                                            variant: bare_tab_idle,
                                        ) {
                                            Row(padding_x: 4, align: center) {
                                                Text(content: card.name, font_size: 11, emphasis: secondary, lines: 1)
                                            }
                                        } => app.select_palette_card(card.id)
                                    }
                                }
                            }
                        }
                    }

                    Row(gap: 4, align: center) {
                        Text(
                            content: app.color.active_palette_name,
                            style: caption2,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Text(
                            content: tr! { "zh-Hans" => "{n}", "zh-Hant" => "{n}", "en" => "{n}", "ja" => "{n}", "ko" => "{n}"; n: app.color.active_palette_color_count },
                            style: code,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Spacer
                        Tooltip(
                            content: tr! { "zh-Hans" => "将前景色存入当前色板", "zh-Hant" => "將前景色存入目前色板", "en" => "Add Foreground to Palette", "ja" => "描画色をパレットに追加", "ko" => "전경색을 팔레트에 추가" },
                        ) {
                            IconButton(
                                id: pal_dock_add_fg,
                                icon: "plus",
                                font_size: 10,
                                height: 20,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "存入当前色", "zh-Hant" => "存入目前色", "en" => "Add Color", "ja" => "色を追加", "ko" => "색상 추가" },
                            ) => app.add_primary_color_to_palette(app.color.active_palette_id)
                        }
                    }

                    if app.color.picker_mode == ColorPickerMode::Swatches {
                        active_palette_grid(app: app, size: 24.0)
                    } else {
                        active_palette_grid(app: app, size: 20.0)
                    }
                }
            }

            // Recent colors real clickable swatch strip
            Column(gap: 3, padding_y: 2) {
                Text(
                    content: tr! { "zh-Hans" => "近期颜色", "zh-Hant" => "近期顏色", "en" => "Recent", "ja" => "最近使った色", "ko" => "최근 색상" },
                    style: caption2,
                    emphasis: secondary,
                    lines: 1,
                )
                Flow(gap: 4) {
                    ForEach(items: app.color.recent_swatches, key: id) |swatch| {
                        Stack(variant: swatch_cell, width: 18, height: 18) {
                            Tooltip(
                                content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: swatch.tooltip },
                            ) {
                                Button(
                                    id: pal_dock_recent_sw,
                                    label: swatch.hex,
                                    variant: swatch_btn,
                                ) {
                                    Image(
                                        source: swatch.image_url,
                                        width: 18,
                                        height: 18,
                                        fit: fill,
                                        label: swatch.hex,
                                    )
                                } => app.set_primary_color_argb(swatch.argb)
                            }
                            ContextMenu {
                                MenuItem(
                                    id: pal_dock_rec_fg,
                                    label: tr! { "zh-Hans" => "设为前景色", "zh-Hant" => "設為前景色", "en" => "Set as Foreground", "ja" => "描画色に設定", "ko" => "전경색으로 설정" },
                                ) => app.set_primary_color_argb(swatch.argb)
                                MenuItem(
                                    id: pal_dock_rec_bg,
                                    label: tr! { "zh-Hans" => "设为背景色", "zh-Hant" => "設為背景色", "en" => "Set as Background", "ja" => "背景色に設定", "ko" => "배경색으로 설정" },
                                ) => app.set_secondary_color_argb(swatch.argb)
                                Divider
                                MenuItem(
                                    id: pal_dock_rec_add,
                                    label: tr! { "zh-Hans" => "加入当前调色板", "zh-Hant" => "加入目前調色盤", "en" => "Add to Active Palette", "ja" => "現在のパレットに追加", "ko" => "현재 팔레트에 추가" },
                                ) => app.add_color_to_palette(app.color.active_palette_id, swatch.argb)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Combined Navigator + Color Wheel panel reused in phone BottomSheet & SAI2 layout.
#[component]
pub fn navigator_and_color_panel(app: misarin::Client, windows: AppWindows) -> impl View {
    ui! {
        Column(gap: 0) {
            if app.panels.navigator_open {
                navigator_section(app: app)
                Divider
            }
            color_wheel_section(app: app, windows: windows)
        }
    }
}

/// Section 3: Frameless full-bleed Quick Brush Preset List + bare `管理 / 编辑` triggers.
#[component]
pub fn brush_quick_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 6, padding_x: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "常用笔刷", "zh-Hant" => "常用筆刷", "en" => "Brushes", "ja" => "常用ブラシ", "ko" => "자주 쓰는 브러시" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "笔刷库管理",
                        "zh-Hant" => "筆刷庫管理",
                        "en" => "Brush Library Manager",
                        "ja" => "ブラシライブラリ管理",
                        "ko" => "브러시 라이브러리 관리"
                    },
                    detail: tr! {
                        "zh-Hans" => "打开笔刷库窗口，导入外部笔刷、新建预设或分组整理笔刷。",
                        "zh-Hant" => "開啟筆刷庫視窗，匯入外部筆刷、新建預設或分組整理筆刷。",
                        "en" => "Open the brush library to import external brushes, create presets, or organize groups.",
                        "ja" => "ブラシライブラリを開き、外部ブラシの読み込みやプリセットの作成・整理を行います。",
                        "ko" => "브러시 라이브러리를 열어 외부 브러시 가져오기, 새 프리셋 생성 및 정리를 수행합니다."
                    },
                ) {
                    Button(
                        id: brush_open_lib,
                        label: tr! { "zh-Hans" => "管理", "zh-Hant" => "管理", "en" => "Library", "ja" => "管理", "ko" => "관리" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "管理", "zh-Hant" => "管理", "en" => "Library", "ja" => "管理", "ko" => "관리" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.open_dialog(DialogKind::BrushLibrary)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "编辑当前笔刷",
                        "zh-Hant" => "編輯目前筆刷",
                        "en" => "Edit Active Brush",
                        "ja" => "選択中のブラシを編集",
                        "ko" => "선택한 브러시 편집"
                    },
                    detail: tr! {
                        "zh-Hans" => "打开笔刷编辑器，微调当前选中笔刷的笔尖形状、压感与纹理参数。",
                        "zh-Hant" => "開啟筆刷編輯器，微調目前選中筆刷的筆尖形狀、壓感與紋理參數。",
                        "en" => "Open the brush editor to fine-tune tip shape, pressure response, and texture settings.",
                        "ja" => "ブラシエディタを開き、先端形状・筆圧応答・テクスチャ設定を細かく調整します。",
                        "ko" => "브러시 편집기를 열어 팁 모양, 필압 반응 및 텍스처 세부 값을 조정합니다."
                    },
                ) {
                    Button(
                        id: brush_open_ed,
                        label: tr! { "zh-Hans" => "编辑", "zh-Hant" => "編輯", "en" => "Edit", "ja" => "編集", "ko" => "편집" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "编辑", "zh-Hant" => "編輯", "en" => "Edit", "ja" => "編集", "ko" => "편집" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.begin_edit_brush(app.selected_brush_id)
                }
            }

            Column(gap: 0, padding_x: 8, padding_y: 4) {
                Flow(gap: 4) {
                    if draft.brush_list_filter == "all" || draft.brush_list_filter == "" {
                        Button(
                            id: brush_flt_all_on,
                            label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                            height: 24,
                            variant: sharp_primary,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("all")
                    } else {
                        Button(
                            id: brush_flt_all_off,
                            label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("all")
                    }
                    if draft.brush_list_filter == "builtin" {
                        Button(
                            id: brush_flt_builtin_on,
                            label: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                            height: 24,
                            variant: sharp_primary,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("builtin")
                    } else {
                        Button(
                            id: brush_flt_builtin_off,
                            label: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("builtin")
                    }
                    if draft.brush_list_filter == "pack" {
                        Button(
                            id: brush_flt_pack_on,
                            label: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Packs", "ja" => "パック", "ko" => "팩" },
                            height: 24,
                            variant: sharp_primary,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Packs", "ja" => "パック", "ko" => "팩" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("pack")
                    } else {
                        Button(
                            id: brush_flt_pack_off,
                            label: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Packs", "ja" => "パック", "ko" => "팩" },
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Packs", "ja" => "パック", "ko" => "팩" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("pack")
                    }
                    if draft.brush_list_filter == "eraser" {
                        Button(
                            id: brush_flt_eraser_on,
                            label: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                            height: 24,
                            variant: sharp_primary,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("eraser")
                    } else {
                        Button(
                            id: brush_flt_eraser_off,
                            label: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("eraser")
                    }
                    if draft.brush_list_filter == "smudge" {
                        Button(
                            id: brush_flt_smudge_on,
                            label: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                            height: 24,
                            variant: sharp_primary,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("smudge")
                    } else {
                        Button(
                            id: brush_flt_smudge_off,
                            label: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("smudge")
                    }
                }
            }
            Divider

            ScrollView(indicators: hidden) {
            Column(gap: 2, padding_y: 2) {
                ForEach(items: app.brushes, key: id) |brush| {
                    if draft.brush_list_filter == "all"
                        || draft.brush_list_filter == ""
                        || (draft.brush_list_filter == "builtin" && brush.is_builtin)
                        || (draft.brush_list_filter == "pack" && (!brush.is_builtin || brush.pack_name != "" || brush.pack_id != ""))
                        || (draft.brush_list_filter == "eraser" && brush.is_eraser)
                        || (draft.brush_list_filter == "smudge" && !brush.is_eraser && brush.smudge_enabled)
                    {
                        if brush.id == app.selected_brush_id {
                            Stack(variant: layer_row_active, height: 36) {
                                Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                                    Stack(variant: active_accent_line, width: 2, height: 32) {}
                                    Button(
                                        id: brush_sel_on,
                                        label: brush.name,
                                        width: fill,
                                        height: 34,
                                        variant: layer_name_active,
                                    ) {
                                        Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                            if brush.pack_name == "" && !brush.is_eraser && !brush.smudge_enabled {
                                                Text(content: brush.name, style: caption, bold: true, lines: 1)
                                            } else {
                                                Column(gap: 1) {
                                                    if brush.is_eraser {
                                                        Row(gap: 4, align: center) {
                                                            Text(content: brush.name, style: caption, bold: true, lines: 1)
                                                            Stack(variant: sharp_tag_warning) {
                                                                Column(padding_x: 5, padding_y: 1) {
                                                                    Text(
                                                                        content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                                                        style: caption2,
                                                                        color: status.warning,
                                                                        lines: 1,
                                                                    )
                                                                }
                                                            }
                                                        }
                                                    } else if brush.smudge_enabled {
                                                        Row(gap: 4, align: center) {
                                                            Text(content: brush.name, style: caption, bold: true, lines: 1)
                                                            Stack(variant: sharp_tag_accent) {
                                                                Column(padding_x: 5, padding_y: 1) {
                                                                    Text(
                                                                        content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                                                        style: caption2,
                                                                        lines: 1,
                                                                    )
                                                                }
                                                            }
                                                        }
                                                    } else {
                                                        Text(content: brush.name, style: caption, bold: true, lines: 1)
                                                    }
                                                    if brush.pack_name != "" {
                                                        Text(content: brush.pack_name, style: caption2, emphasis: secondary, lines: 1)
                                                    }
                                                }
                                            }
                                            Spacer
                                            Image(
                                                source: brush.preview_url,
                                                width: 80,
                                                height: 22,
                                                fit: contain,
                                                rendering: template,
                                                label: brush.name,
                                            )
                                        }
                                    } => app.select_brush(brush.id)
                                }
                            }
                        } else {
                            Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                                Button(
                                    id: brush_sel_off,
                                    label: brush.name,
                                    width: fill,
                                    height: 34,
                                    variant: layer_name_idle,
                                ) {
                                    Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                                        if brush.pack_name == "" && !brush.is_eraser && !brush.smudge_enabled {
                                            Text(content: brush.name, style: caption, emphasis: secondary, lines: 1)
                                        } else {
                                            Column(gap: 1) {
                                                if brush.is_eraser {
                                                    Row(gap: 4, align: center) {
                                                        Text(content: brush.name, style: caption, emphasis: secondary, lines: 1)
                                                        Stack(variant: sharp_tag_warning) {
                                                            Column(padding_x: 5, padding_y: 1) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                                                    style: caption2,
                                                                    color: status.warning,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    }
                                                } else if brush.smudge_enabled {
                                                    Row(gap: 4, align: center) {
                                                        Text(content: brush.name, style: caption, emphasis: secondary, lines: 1)
                                                        Stack(variant: sharp_tag_accent) {
                                                            Column(padding_x: 5, padding_y: 1) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                                                    style: caption2,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    }
                                                } else {
                                                    Text(content: brush.name, style: caption, emphasis: secondary, lines: 1)
                                                }
                                                if brush.pack_name != "" {
                                                    Text(content: brush.pack_name, style: caption2, emphasis: secondary, lines: 1)
                                                }
                                            }
                                        }
                                        Spacer
                                        Image(
                                            source: brush.preview_url,
                                            width: 80,
                                            height: 22,
                                            fit: contain,
                                            rendering: template,
                                            label: brush.name,
                                        )
                                    }
                                } => app.select_brush(brush.id)
                            }
                        }
                    }
                }
            }
            }
        }
    }
}

/// Pure-Bern exact `i64` (0..=100) -> `f64` (0.0..=100.0) sync watch for the active layer's
/// opacity scrub track (zero arithmetic, zero `i64`/`f64` macro mismatch).
#[component]
fn sync_layer_opacity_watch(opacity_pct: i64, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Watch(value: opacity_pct) => draft.scrub_layer_opacity.set(
            if opacity_pct < 10 {
                if opacity_pct <= 0 { 0.0 }
                else if opacity_pct == 1 { 1.0 }
                else if opacity_pct == 2 { 2.0 }
                else if opacity_pct == 3 { 3.0 }
                else if opacity_pct == 4 { 4.0 }
                else if opacity_pct == 5 { 5.0 }
                else if opacity_pct == 6 { 6.0 }
                else if opacity_pct == 7 { 7.0 }
                else if opacity_pct == 8 { 8.0 }
                else { 9.0 }
            } else if opacity_pct < 20 {
                if opacity_pct == 10 { 10.0 }
                else if opacity_pct == 11 { 11.0 }
                else if opacity_pct == 12 { 12.0 }
                else if opacity_pct == 13 { 13.0 }
                else if opacity_pct == 14 { 14.0 }
                else if opacity_pct == 15 { 15.0 }
                else if opacity_pct == 16 { 16.0 }
                else if opacity_pct == 17 { 17.0 }
                else if opacity_pct == 18 { 18.0 }
                else { 19.0 }
            } else if opacity_pct < 30 {
                if opacity_pct == 20 { 20.0 }
                else if opacity_pct == 21 { 21.0 }
                else if opacity_pct == 22 { 22.0 }
                else if opacity_pct == 23 { 23.0 }
                else if opacity_pct == 24 { 24.0 }
                else if opacity_pct == 25 { 25.0 }
                else if opacity_pct == 26 { 26.0 }
                else if opacity_pct == 27 { 27.0 }
                else if opacity_pct == 28 { 28.0 }
                else { 29.0 }
            } else if opacity_pct < 40 {
                if opacity_pct == 30 { 30.0 }
                else if opacity_pct == 31 { 31.0 }
                else if opacity_pct == 32 { 32.0 }
                else if opacity_pct == 33 { 33.0 }
                else if opacity_pct == 34 { 34.0 }
                else if opacity_pct == 35 { 35.0 }
                else if opacity_pct == 36 { 36.0 }
                else if opacity_pct == 37 { 37.0 }
                else if opacity_pct == 38 { 38.0 }
                else { 39.0 }
            } else if opacity_pct < 50 {
                if opacity_pct == 40 { 40.0 }
                else if opacity_pct == 41 { 41.0 }
                else if opacity_pct == 42 { 42.0 }
                else if opacity_pct == 43 { 43.0 }
                else if opacity_pct == 44 { 44.0 }
                else if opacity_pct == 45 { 45.0 }
                else if opacity_pct == 46 { 46.0 }
                else if opacity_pct == 47 { 47.0 }
                else if opacity_pct == 48 { 48.0 }
                else { 49.0 }
            } else if opacity_pct < 60 {
                if opacity_pct == 50 { 50.0 }
                else if opacity_pct == 51 { 51.0 }
                else if opacity_pct == 52 { 52.0 }
                else if opacity_pct == 53 { 53.0 }
                else if opacity_pct == 54 { 54.0 }
                else if opacity_pct == 55 { 55.0 }
                else if opacity_pct == 56 { 56.0 }
                else if opacity_pct == 57 { 57.0 }
                else if opacity_pct == 58 { 58.0 }
                else { 59.0 }
            } else if opacity_pct < 70 {
                if opacity_pct == 60 { 60.0 }
                else if opacity_pct == 61 { 61.0 }
                else if opacity_pct == 62 { 62.0 }
                else if opacity_pct == 63 { 63.0 }
                else if opacity_pct == 64 { 64.0 }
                else if opacity_pct == 65 { 65.0 }
                else if opacity_pct == 66 { 66.0 }
                else if opacity_pct == 67 { 67.0 }
                else if opacity_pct == 68 { 68.0 }
                else { 69.0 }
            } else if opacity_pct < 80 {
                if opacity_pct == 70 { 70.0 }
                else if opacity_pct == 71 { 71.0 }
                else if opacity_pct == 72 { 72.0 }
                else if opacity_pct == 73 { 73.0 }
                else if opacity_pct == 74 { 74.0 }
                else if opacity_pct == 75 { 75.0 }
                else if opacity_pct == 76 { 76.0 }
                else if opacity_pct == 77 { 77.0 }
                else if opacity_pct == 78 { 78.0 }
                else { 79.0 }
            } else if opacity_pct < 90 {
                if opacity_pct == 80 { 80.0 }
                else if opacity_pct == 81 { 81.0 }
                else if opacity_pct == 82 { 82.0 }
                else if opacity_pct == 83 { 83.0 }
                else if opacity_pct == 84 { 84.0 }
                else if opacity_pct == 85 { 85.0 }
                else if opacity_pct == 86 { 86.0 }
                else if opacity_pct == 87 { 87.0 }
                else if opacity_pct == 88 { 88.0 }
                else { 89.0 }
            } else {
                if opacity_pct == 90 { 90.0 }
                else if opacity_pct == 91 { 91.0 }
                else if opacity_pct == 92 { 92.0 }
                else if opacity_pct == 93 { 93.0 }
                else if opacity_pct == 94 { 94.0 }
                else if opacity_pct == 95 { 95.0 }
                else if opacity_pct == 96 { 96.0 }
                else if opacity_pct == 97 { 97.0 }
                else if opacity_pct == 98 { 98.0 }
                else if opacity_pct == 99 { 99.0 }
                else { 100.0 }
            }
        )
    }
}

/// Full docked Layer Stack column (PC outer 236px permanent column & iPad Layers tab):
/// - Top header (`图层`)
/// - Blend mode (all 27 modes) + clip / alpha lock / lock toggles + precision scrub opacity track
/// - Independent scrollable full-width draggable layer stack (34×26 thumbnails)
/// - Fixed 28px bottom bare-icon CRUD bar (`+` / `复制` / `向下合并` / `填充` / `清空` / `栅格化` ... `🗑`)
#[component(cached)]
pub fn layers_panel_docked(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: dock_column) {
            Column(gap: 0) {
                // Header
                Row(gap: 6, padding_x: 10, padding_y: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    if app.has_active_layer {
                        Text(
                            content: tr! {
                                "zh-Hans" => "{mode}",
                                "zh-Hant" => "{mode}",
                                "en" => "{mode}",
                                "ja" => "{mode}",
                                "ko" => "{mode}";
                                mode: app.active_layer_blend_mode
                            },
                            style: caption2,
                            emphasis: secondary,
                            lines: 1,
                        )
                    }
                }

                // Active layer 3-row controls: (1) blend mode, (2) zero-snapback precision opacity scrub track, (3) clip/alpha lock/lock
                if app.has_active_layer {
                    Stack {
                        if !draft.scrub_layer_opacity_active {
                            sync_layer_opacity_watch(opacity_pct: app.active_layer_opacity_pct)
                        }
                        Column(gap: 6, padding_x: 10, padding_y: 6) {
                            Row(gap: 6, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "图层混合模式",
                                        "zh-Hant" => "圖層混合模式",
                                        "en" => "Layer Blend Mode",
                                        "ja" => "レイヤー合成モード",
                                        "ko" => "레이어 블렌드 모드"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "决定当前图层与下方图层的颜色合成方式，如正片叠底、滤色或叠加。",
                                        "zh-Hant" => "決定目前圖層與下方圖層的顏色合成方式，如色彩增值、濾色或覆蓋。",
                                        "en" => "Controls how this layer's colors composite with layers below (e.g. Multiply, Screen, Overlay).",
                                        "ja" => "乗算・スクリーン・オーバーレイなど、下位レイヤーとの色の合成方法を選びます。",
                                        "ko" => "곱하기, 스크린, 오버레이 등 아래 레이어와 색상이 합성되는 방식을 결정합니다."
                                    },
                                ) {
                                    Picker(
                                        id: active_layer_blend,
                                        label: tr! { "zh-Hans" => "混合模式", "zh-Hant" => "混合模式", "en" => "Blend Mode", "ja" => "合成モード", "ko" => "블렌드 모드" },
                                        selected: app.active_layer_blend_mode,
                                        style: menu,
                                        label_hidden: true,
                                    ) => app.set_layer_blend_mode(app.active_layer_id, app.active_layer_blend_mode)
                                }
                                Spacer
                            }
                            Row(gap: 6, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                                Spacer
                                Stack(width: 106, height: 28) {
                                    if draft.scrub_layer_opacity_active {
                                        Stack(variant: scrub_box_active, width: 106, height: 28) {}
                                    } else {
                                        Stack(variant: scrub_box, width: 106, height: 28) {}
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "图层不透明度",
                                            "zh-Hant" => "圖層不透明度",
                                            "en" => "Layer Opacity",
                                            "ja" => "レイヤー不透明度",
                                            "ko" => "레이어 불투명도"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "左右拖拽或滚动滚轮微调当前图层的整体透叠程度（0% 透明至 100% 不透明）。",
                                            "zh-Hant" => "左右拖曳或滾動滾輪微調目前圖層的整體透疊程度（0% 透明至 100% 不透明）。",
                                            "en" => "Drag horizontally or scroll to adjust active layer transparency from 0% invisible to 100% solid.",
                                            "ja" => "左右ドラッグまたはホイール操作で現在レイヤーの不透明度（0%〜100%）を調整します。",
                                            "ko" => "좌우 드래그 또는 마우스 휠로 현재 레이어의 불투명도(0%~100%)를 조절합니다."
                                        },
                                    ) {
                                        Swipe(
                                            id: active_layer_opacity,
                                            label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" },
                                            value: draft.scrub_layer_opacity,
                                            min: 0,
                                            max: 100,
                                            axis: horizontal,
                                            track: true,
                                            continuous: true,
                                            active: draft.scrub_layer_opacity_active,
                                        ) {
                                            OnCommit => app.commit_layer_opacity_pct(app.active_layer_id, draft.scrub_layer_opacity)
                                            Stack(width: 106, height: 28) {
                                                WheelUp => app.set_layer_opacity_pct(
                                                    app.active_layer_id,
                                                    if app.active_layer_opacity_pct < 5 { 5.0 }
                                                    else if app.active_layer_opacity_pct < 10 { 10.0 }
                                                    else if app.active_layer_opacity_pct < 15 { 15.0 }
                                                    else if app.active_layer_opacity_pct < 20 { 20.0 }
                                                    else if app.active_layer_opacity_pct < 25 { 25.0 }
                                                    else if app.active_layer_opacity_pct < 30 { 30.0 }
                                                    else if app.active_layer_opacity_pct < 35 { 35.0 }
                                                    else if app.active_layer_opacity_pct < 40 { 40.0 }
                                                    else if app.active_layer_opacity_pct < 45 { 45.0 }
                                                    else if app.active_layer_opacity_pct < 50 { 50.0 }
                                                    else if app.active_layer_opacity_pct < 55 { 55.0 }
                                                    else if app.active_layer_opacity_pct < 60 { 60.0 }
                                                    else if app.active_layer_opacity_pct < 65 { 65.0 }
                                                    else if app.active_layer_opacity_pct < 70 { 70.0 }
                                                    else if app.active_layer_opacity_pct < 75 { 75.0 }
                                                    else if app.active_layer_opacity_pct < 80 { 80.0 }
                                                    else if app.active_layer_opacity_pct < 85 { 85.0 }
                                                    else if app.active_layer_opacity_pct < 90 { 90.0 }
                                                    else if app.active_layer_opacity_pct < 95 { 95.0 }
                                                    else { 100.0 }
                                                )
                                                WheelDown => app.set_layer_opacity_pct(
                                                    app.active_layer_id,
                                                    if app.active_layer_opacity_pct > 95 { 95.0 }
                                                    else if app.active_layer_opacity_pct > 90 { 90.0 }
                                                    else if app.active_layer_opacity_pct > 85 { 85.0 }
                                                    else if app.active_layer_opacity_pct > 80 { 80.0 }
                                                    else if app.active_layer_opacity_pct > 75 { 75.0 }
                                                    else if app.active_layer_opacity_pct > 70 { 70.0 }
                                                    else if app.active_layer_opacity_pct > 65 { 65.0 }
                                                    else if app.active_layer_opacity_pct > 60 { 60.0 }
                                                    else if app.active_layer_opacity_pct > 55 { 55.0 }
                                                    else if app.active_layer_opacity_pct > 50 { 50.0 }
                                                    else if app.active_layer_opacity_pct > 45 { 45.0 }
                                                    else if app.active_layer_opacity_pct > 40 { 40.0 }
                                                    else if app.active_layer_opacity_pct > 35 { 35.0 }
                                                    else if app.active_layer_opacity_pct > 30 { 30.0 }
                                                    else if app.active_layer_opacity_pct > 25 { 25.0 }
                                                    else if app.active_layer_opacity_pct > 20 { 20.0 }
                                                    else if app.active_layer_opacity_pct > 15 { 15.0 }
                                                    else if app.active_layer_opacity_pct > 10 { 10.0 }
                                                    else if app.active_layer_opacity_pct > 5 { 5.0 }
                                                    else { 0.0 }
                                                )
                                                Column(gap: 0, width: 106, height: 26, align: center) {
                                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                                        Spacer
                                                        Text(
                                                            content: tr! {
                                                                "zh-Hans" => "{op}%",
                                                                "zh-Hant" => "{op}%",
                                                                "en" => "{op}%",
                                                                "ja" => "{op}%",
                                                                "ko" => "{op}%";
                                                                op: app.active_layer_opacity_pct
                                                            },
                                                            style: code,
                                                            lines: 1,
                                                        )
                                                    }
                                                    scrub_tick_track(pos: draft.scrub_layer_opacity)
                                                }
                                            }
                                        } => app.preview_layer_opacity_pct(app.active_layer_id, draft.scrub_layer_opacity)
                                    }
                                }
                            }
                            Row(gap: 4, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "保护", "zh-Hant" => "保護", "en" => "Protect", "ja" => "保護", "ko" => "보호" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                                if app.active_layer_clipping_mask {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "取消剪贴蒙版",
                                            "zh-Hant" => "取消剪裁遮色片",
                                            "en" => "Release Clipping Mask",
                                            "ja" => "クリッピングを解除",
                                            "ko" => "클리핑 마스크 해제"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "解除与下方图层的剪贴绑定，恢复为普通图层并显示全部像素。",
                                            "zh-Hant" => "解除與下方圖層的剪裁綁定，恢復為一般圖層並顯示全部像素。",
                                            "en" => "Unclip from the layer below and display all pixels on this layer normally.",
                                            "ja" => "下のレイヤーへのクリッピングを解除し、通常レイヤーとして全ピクセルを表示します。",
                                            "ko" => "아래 레이어와의 클리핑을 해제해 일반 레이어로 전체 픽셀을 표시합니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_clip_on,
                                            icon: "assets/icons/layer_clip.svg",
                                            font_size: 14,
                                            height: 26,
                                            variant: sharp_tool_active,
                                            label: tr! { "zh-Hans" => "剪贴蒙版", "zh-Hant" => "剪裁遮色片", "en" => "Clip", "ja" => "クリップ", "ko" => "클립" },
                                        ) => app.set_layer_clipping_mask(app.active_layer_id, false)
                                    }
                                } else {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "剪贴蒙版",
                                            "zh-Hant" => "剪裁遮色片",
                                            "en" => "Clipping Mask",
                                            "ja" => "クリッピング",
                                            "ko" => "클리핑 마스크"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "将当前图层绑定到下方图层，仅显示落在下层不透明区域内的内容。",
                                            "zh-Hant" => "將目前圖層綁定到下方圖層，僅顯示落在下層不透明區域內的內容。",
                                            "en" => "Clip this layer to the layer below so only pixels inside its opaque area are visible.",
                                            "ja" => "下のレイヤーの不透明範囲内だけに描画内容が表示されるよう制限します。",
                                            "ko" => "아래 레이어의 불투명 영역 안에만 현재 레이어 내용이 보이도록 제한합니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_clip_off,
                                            icon: "assets/icons/layer_clip.svg",
                                            font_size: 14,
                                            height: 26,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "剪贴蒙版", "zh-Hant" => "剪裁遮色片", "en" => "Clip", "ja" => "クリップ", "ko" => "클립" },
                                        ) => app.set_layer_clipping_mask(app.active_layer_id, true)
                                    }
                                }
                                if app.active_layer_alpha_lock {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "取消锁定透明像素",
                                            "zh-Hant" => "取消鎖定透明像素",
                                            "en" => "Unlock Transparent Pixels",
                                            "ja" => "透明ピクセル保護を解除",
                                            "ko" => "투명 픽셀 잠금 해제"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "恢复对透明区域的绘制和擦除。",
                                            "zh-Hant" => "恢復在透明區域繪製及擦除的功能。",
                                            "en" => "Allow painting and erasing in transparent areas again.",
                                            "ja" => "透明部分にも描画や消去ができるようにします。",
                                            "ko" => "투명 영역에 다시 그리거나 지울 수 있습니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_alpha_lock_on,
                                            icon: "assets/icons/pixel_grid.svg",
                                            font_size: 14,
                                            height: 26,
                                            variant: sharp_tool_active,
                                            label: tr! { "zh-Hans" => "锁定透明像素", "zh-Hant" => "鎖定透明像素", "en" => "Alpha Lock", "ja" => "透明保護", "ko" => "투명 잠금" },
                                        ) => app.set_layer_alpha_lock(app.active_layer_id, false)
                                    }
                                } else {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "锁定透明像素",
                                            "zh-Hant" => "鎖定透明像素",
                                            "en" => "Lock Transparent Pixels",
                                            "ja" => "透明ピクセルを保護",
                                            "ko" => "투명 픽셀 잠금"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "保留每个像素的透明度，只修改已有内容的颜色。",
                                            "zh-Hant" => "保留每個像素的透明度，只修改已有內容的顏色。",
                                            "en" => "Preserve pixel opacity while recoloring existing marks.",
                                            "ja" => "各ピクセルの透明度を保ったまま色を変更します。",
                                            "ko" => "각 픽셀의 투명도를 유지하면서 기존 색상만 변경합니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_alpha_lock_off,
                                            icon: "assets/icons/pixel_grid.svg",
                                            font_size: 14,
                                            height: 26,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "锁定透明像素", "zh-Hant" => "鎖定透明像素", "en" => "Alpha Lock", "ja" => "透明保護", "ko" => "투명 잠금" },
                                        ) => app.set_layer_alpha_lock(app.active_layer_id, true)
                                    }
                                }
                                if app.active_layer_locked {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "解锁图层",
                                            "zh-Hant" => "解鎖圖層",
                                            "en" => "Unlock Layer",
                                            "ja" => "レイヤーのロックを解除",
                                            "ko" => "레이어 잠금 해제"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "解除当前图层的编辑保护，恢复绘制、移动与滤镜修改操作。",
                                            "zh-Hant" => "解除目前圖層的編輯保護，恢復繪製、移動與濾鏡修改操作。",
                                            "en" => "Remove edit protection on this layer to allow drawing, transforms, and filters again.",
                                            "ja" => "編集保護を解除し、描画・移動・フィルター適用を再び行えるようにします。",
                                            "ko" => "현재 레이어의 편집 보호를 풀어 그리기, 이동 및 필터 적용을 다시 허용합니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_lock_on,
                                            icon: "assets/icons/lock.svg",
                                            font_size: 14,
                                            height: 26,
                                            variant: sharp_tool_active,
                                            label: tr! { "zh-Hans" => "锁定", "zh-Hant" => "鎖定", "en" => "Lock", "ja" => "ロック", "ko" => "잠금" },
                                        ) => app.set_layer_locked(app.active_layer_id, false)
                                    }
                                } else {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "锁定图层",
                                            "zh-Hant" => "鎖定圖層",
                                            "en" => "Lock Layer",
                                            "ja" => "レイヤーをロック",
                                            "ko" => "레이어 잠금"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "锁定后不可绘制、移动或修改该图层像素，防止误操作破坏画稿。",
                                            "zh-Hant" => "鎖定後不可繪製、移動或修改該圖層像素，防止誤操作破壞畫稿。",
                                            "en" => "Prevent accidental drawing, moving, or pixel edits on this layer.",
                                            "ja" => "描画・移動・ピクセル編集をロックして誤操作による破損を防ぎます。",
                                            "ko" => "그리기, 이동 및 픽셀 수정이 불가능하도록 잠가 실수로 인한 손상을 방지합니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_lock_off,
                                            icon: "assets/icons/lock.svg",
                                            font_size: 14,
                                            height: 26,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "锁定", "zh-Hant" => "鎖定", "en" => "Lock", "ja" => "ロック", "ko" => "잠금" },
                                        ) => app.set_layer_locked(app.active_layer_id, true)
                                    }
                                }
                                Spacer
                            }
                        }
                    }
                }

                Divider

                // One top-aligned scroll layout owns both the rows and their drag preview.
                // Expanding a group must resize the list in the same pass as its children.
                ScrollView(indicators: hidden, clip: true) {
                    Stack(align: top_leading) {
                        Column(gap: 0) {
                            ForEach(items: app.layers, key: id) |layer| {
                                // Keep a single stable outer Stack and hover overlay wrapping
                                // `layer_row_content` so toggling `layer.selected` never unmounts
                                // `NativeView(layer_surface)` or `ContextMenu` mid-drag/right-click.
                                Stack(
                                    variant: layer_tree_row,
                                    height: 44,
                                    opacity: if draft.layer_move_from == layer.stack_index { 0.22 } else { 1.0 },
                                ) {
                                    Canvas(opacity: if layer.selected { 1.0 } else { 0.0 }) {
                                        Shape(kind: rounded, corner: 2, fill: selection.container)
                                    }
                                    Stack(variant: layer_tree_row_hover, height: 44) {
                                        Row(gap: 0, height: 44, align: center) {
                                            if layer.selected {
                                                Canvas(
                                                    width: 2,
                                                    height: 34,
                                                    opacity: if !app.has_multi_layer_selection || layer.id == app.selected_layer_id { 1.0 } else { 0.65 },
                                                ) {
                                                    Shape(kind: rounded, corner: 1, fill: accent)
                                                }
                                            }
                                            Spacer
                                        }
                                        layer_row_content(app: app, layer: layer)
                                    }
                                }
                            }
                        }
                        if draft.layer_move_from >= 0 && draft.layer_move_from < app.layer_count {
                            layer_drag_preview(app: app)
                        }
                    }
                }

                Divider

                // Fixed 30px bottom bare-icon CRUD bar matching r3/pc.png & r3/ipad.png
                Stack(variant: status_strip, height: 30) {
                    Row(gap: 2, padding_x: 4, padding_y: 0, height: 30, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "新建图层",
                                "zh-Hant" => "新建圖層",
                                "en" => "New Layer",
                                "ja" => "新規レイヤー",
                                "ko" => "새 레이어"
                            },
                            keys: app.keymap.mb_add_layer,
                            detail: tr! {
                                "zh-Hans" => "在当前图层上方插入一个空白透明图层，用于分步绘制线稿或上色。",
                                "zh-Hant" => "在目前圖層上方插入一個空白透明圖層，用於分步繪製線稿或上色。",
                                "en" => "Insert a blank transparent layer above the active layer for clean linework or coloring.",
                                "ja" => "現在のレイヤーの上に透明な新規レイヤーを追加します。",
                                "ko" => "현재 레이어 위에 빈 투명 레이어를 추가해 선화나 채색을 분리합니다."
                            },
                        ) {
                            IconButton(
                                id: layer_add_btn,
                                icon: "assets/icons/layer_new.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "新建图层", "zh-Hant" => "新建圖層", "en" => "New Layer", "ja" => "新規レイヤー", "ko" => "새 레이어" },
                            ) => app.add_layer()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "新建图层组",
                                "zh-Hant" => "新建圖層群組",
                                "en" => "New Layer Group",
                                "ja" => "新規レイヤーグループ",
                                "ko" => "새 레이어 그룹"
                            },
                            keys: app.keymap.mb_group_layers,
                            detail: tr! {
                                "zh-Hans" => "创建用于整理图层的文件夹分组；选中多个图层时按快捷键可直接编组。",
                                "zh-Hant" => "建立用於整理圖層的資料夾群組；選取多個圖層時按快速鍵可直接編組。",
                                "en" => "Create a folder group to organize layers, or press the shortcut to group selected layers.",
                                "ja" => "レイヤーを整理するフォルダーグループを作成します。",
                                "ko" => "레이어를 정리하는 폴더 그룹을 만듭니다."
                            },
                        ) {
                            IconButton(
                                id: layer_add_group_btn,
                                icon: "assets/icons/folder.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "新建图层组", "zh-Hant" => "新建圖層群組", "en" => "New Group", "ja" => "新規グループ", "ko" => "새 그룹" },
                            ) => app.add_layer_group()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "复制图层",
                                "zh-Hant" => "複製圖層",
                                "en" => "Duplicate Layer",
                                "ja" => "レイヤーを複製",
                                "ko" => "레이어 복제"
                            },
                            keys: app.keymap.mb_dup_layer,
                            detail: tr! {
                                "zh-Hans" => "完整复制当前图层内容与混合设置，新副本会创建在原图层上方。",
                                "zh-Hant" => "完整複製目前圖層內容與混合設定，新副本會建立在原圖層上方。",
                                "en" => "Clone the active layer's pixels and blend settings into a new copy directly above it.",
                                "ja" => "現在のレイヤー内容と合成設定を丸ごと複製し、すぐ上に配置します。",
                                "ko" => "현재 레이어 내용과 블렌드 설정을 그대로 복제해 바로 위에 새 사본을 만듭니다."
                            },
                        ) {
                            IconButton(
                                id: layer_dup_btn,
                                icon: "assets/icons/layer_duplicate.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "复制图层", "zh-Hant" => "複製圖層", "en" => "Duplicate Layer", "ja" => "レイヤー複製", "ko" => "레이어 복제" },
                            ) => app.duplicate_selected_layers()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "合并图层",
                                "zh-Hant" => "合併圖層",
                                "en" => "Merge Layers",
                                "ja" => "レイヤーを結合",
                                "ko" => "레이어 병합"
                            },
                            keys: app.keymap.mb_merge_down,
                            detail: tr! {
                                "zh-Hans" => "单选时向下合并到下方图层；多选时将所有选中图层合并为一层。",
                                "zh-Hant" => "單選時向下合併到下方圖層；多選時將所有選取圖層合併為一層。",
                                "en" => "Merge down when one layer is selected, or merge all selected layers into one.",
                                "ja" => "単一選択時は下のレイヤーと結合、複数選択時は選択レイヤーを統合します。",
                                "ko" => "단일 선택 시 아래 레이어와 병합하고, 다중 선택 시 선택한 레이어를 하나로 병합합니다."
                            },
                        ) {
                            IconButton(
                                id: layer_merge_btn,
                                icon: "assets/icons/layer_merge_down.svg",
                                font_size: 14,
                                height: 24,
                                enabled: app.can_merge_selected_layers,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "合并图层", "zh-Hant" => "合併圖層", "en" => "Merge Layers", "ja" => "結合", "ko" => "병합" },
                            ) => app.merge_selected_layers()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "前景色填充图层",
                                "zh-Hant" => "前景色填滿圖層",
                                "en" => "Fill Layer with Foreground",
                                "ja" => "描画色でレイヤーを塗りつぶし",
                                "ko" => "전경색으로 레이어 채우기"
                            },
                            detail: tr! {
                                "zh-Hans" => "用当前前景色填满选区或所选图层，便于快速铺设背景与底色。",
                                "zh-Hant" => "以目前前景色填滿選取範圍或所選圖層，便於快速鋪設背景與底色。",
                                "en" => "Fill the active selection or selected layers with the foreground color for fast flat base fills.",
                                "ja" => "選択範囲または選択レイヤーを現在の描画色で一括塗りつぶしします。",
                                "ko" => "선택 영역 또는 선택한 레이어를 현재 전경색으로 채워 배경과 밑색을 빠르게 깝니다."
                            },
                        ) {
                            IconButton(
                                id: layer_fill_btn,
                                icon: "assets/icons/tool_bucket.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Fill", "ja" => "塗る", "ko" => "채우기" },
                            ) => app.fill_selected_layers()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "清空图层内容",
                                "zh-Hant" => "清空圖層內容",
                                "en" => "Clear Layer Pixels",
                                "ja" => "レイヤー内容を消去",
                                "ko" => "레이어 내용 지우기"
                            },
                            detail: tr! {
                                "zh-Hans" => "清除所选图层或选区内的全部像素，同时保留图层与混合设置。",
                                "zh-Hant" => "清除所選圖層或選取範圍內的全部像素，同時保留圖層與混合設定。",
                                "en" => "Erase all pixels in the selection or selected layers while keeping layer settings intact.",
                                "ja" => "レイヤーや合成設定は残したまま、選択範囲または選択レイヤー内のピクセルを消去します。",
                                "ko" => "레이어와 설정은 유지한 채 선택 영역 또는 선택한 레이어의 픽셀을 지웁니다."
                            },
                        ) {
                            IconButton(
                                id: layer_clear_btn,
                                icon: "assets/icons/layer_clear.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "清空", "zh-Hant" => "清空", "en" => "Clear", "ja" => "消去", "ko" => "지우기" },
                            ) => app.clear_selected_layers()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "栅格化文本图层",
                                "zh-Hant" => "柵格化文字圖層",
                                "en" => "Rasterize Text Layer",
                                "ja" => "テキストレイヤーをラスタライズ",
                                "ko" => "텍스트 레이어 래스터화"
                            },
                            detail: tr! {
                                "zh-Hans" => "将可编辑文本图层转为普通像素图层，以便使用笔刷、液化或滤镜。",
                                "zh-Hant" => "將可編輯文字圖層轉為一般像素圖層，以便使用筆刷、液化或濾鏡。",
                                "en" => "Convert an editable text layer into normal pixels so you can paint, liquify, or apply filters.",
                                "ja" => "テキスト層を通常の画像レイヤーへ変換し、ブラシ描画やフィルター適用を可能にします。",
                                "ko" => "편집 가능한 텍스트 레이어를 일반 픽셀 레이어로 변환해 브러시·유동화·필터를 적용합니다."
                            },
                        ) {
                            IconButton(
                                id: layer_rast_btn,
                                icon: "assets/icons/layer_rasterize.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "栅格化", "zh-Hant" => "柵格化", "en" => "Rasterize", "ja" => "ラスタライズ", "ko" => "래스터화" },
                            ) => app.rasterize_text_layer(app.selected_layer_id)
                        }
                        Spacer
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "删除图层",
                                "zh-Hant" => "刪除圖層",
                                "en" => "Delete Layer",
                                "ja" => "レイヤーを削除",
                                "ko" => "레이어 삭제"
                            },
                            keys: app.keymap.mb_del_layer,
                            detail: tr! {
                                "zh-Hans" => "移除当前选中的一个或多个图层；若误删可立即通过撤销操作恢复原状。",
                                "zh-Hant" => "移除目前選中的一個或多個圖層；若誤刪可立即透過還原操作恢復原狀。",
                                "en" => "Remove the selected layer(s) from the stack; accidental deletions can be undone immediately.",
                                "ja" => "選択中のレイヤーを削除します。誤って消しても取り消し操作ですぐ復元できます。",
                                "ko" => "선택한 레이어를 제거합니다. 실수로 지워도 실행 취소로 즉시 복구할 수 있습니다."
                            },
                        ) {
                            IconButton(
                                id: layer_del_btn,
                                icon: "assets/icons/trash.svg",
                                font_size: 14,
                                height: 24,
                                enabled: app.can_delete_selected_layers,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "删除图层", "zh-Hant" => "刪除圖層", "en" => "Delete Layer", "ja" => "レイヤー削除", "ko" => "레이어 삭제" },
                            ) => app.delete_selected_layers()
                        }
                    }
                }
            }
        }
    }
}

/// Alias used by phone BottomSheet (`layers_panel`).
#[component]
pub fn layers_panel(app: misarin::Client) -> impl View {
    ui! {
        layers_panel_docked(app: app)
    }
}

/// The eye has its own space. Everything from the thumbnail through the trailing
/// edge belongs to a single gesture surface, independent of the text's intrinsic width.
#[component]
pub fn layer_row_content(
    app: misarin::Client,
    layer: LayerSummary,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        // Single stable Stack + unified ContextMenu so toggling multi-selection NEVER
        // unmounts `NativeView(layer_surface)` or cancels an open gesture/context menu.
        Stack(height: 44) {
            layer_row_interactive(app: app, layer: layer)
            ContextMenu {
                MenuItem(id: cm_sel_add, label: tr! { "zh-Hans" => "选择", "zh-Hant" => "選擇", "en" => "Select", "ja" => "選択", "ko" => "선택" }, enabled: !layer.selected) => app.select_layer_add(layer.id)
                MenuItem(id: cm_sel_first, label: tr! { "zh-Hans" => "选择为第一个", "zh-Hant" => "選擇為第一個", "en" => "Select as First", "ja" => "先頭として選択", "ko" => "첫 번째로 선택" }) => app.select_layer_as_first(layer.id)
                MenuItem(id: cm_sel_last, label: tr! { "zh-Hans" => "选择为最后一个", "zh-Hant" => "選擇為最後一個", "en" => "Select as Last", "ja" => "末尾として選択", "ko" => "마지막으로 선택" }, enabled: app.layer_count > 1) => app.select_layer_as_last(layer.id)
                MenuItem(id: cm_desel_one, label: tr! { "zh-Hans" => "取消选择", "zh-Hant" => "取消選擇", "en" => "Deselect", "ja" => "選択を解除", "ko" => "선택 해제" }, enabled: layer.selected && app.has_multi_layer_selection) => app.deselect_layer(layer.id)
                MenuItem(id: cm_sel_all, label: tr! { "zh-Hans" => "全选图层", "zh-Hant" => "全選圖層", "en" => "Select All Layers", "ja" => "すべてのレイヤーを選択", "ko" => "모든 레이어 선택" }, enabled: app.selected_layer_count < app.layer_count) => app.select_all_layers()
                MenuItem(id: cm_desel_all, label: tr! { "zh-Hans" => "取消多选", "zh-Hant" => "取消多選", "en" => "Clear Multi-Selection", "ja" => "複数選択を解除", "ko" => "다중 선택 해제" }, enabled: app.has_multi_layer_selection) => app.deselect_multi_layers()
                Divider
                MenuItem(id: cm_new_grp, label: tr! { "zh-Hans" => "新建图层组", "zh-Hant" => "新建圖層群組", "en" => "New Layer Group", "ja" => "新規レイヤーグループ", "ko" => "새 레이어 그룹" }) => app.add_layer_group()
                MenuItem(id: cm_group, label: tr! { "zh-Hans" => "图层编组", "zh-Hant" => "圖層編組", "en" => "Group Layers", "ja" => "レイヤーをグループ化", "ko" => "레이어 그룹화" }) => app.context_group_layers(layer.id)
                MenuItem(id: cm_ungroup, label: tr! { "zh-Hans" => "取消编组", "zh-Hant" => "取消編組", "en" => "Ungroup", "ja" => "グループを解除", "ko" => "그룹 해제" }, enabled: layer.is_group || layer.depth > 0 || app.can_ungroup_active_layer) => app.context_ungroup_layer(layer.id)
                MenuItem(id: cm_move_out_grp, label: tr! { "zh-Hans" => "移出分组", "zh-Hant" => "移出群組", "en" => "Move Out of Group", "ja" => "グループから出す", "ko" => "그룹에서 꺼내기" }, enabled: layer.depth > 0) => app.move_layer_out_of_group(layer.id)
                Divider
                MenuItem(id: cm_dup, label: tr! { "zh-Hans" => "复制图层", "zh-Hant" => "複製圖層", "en" => "Duplicate", "ja" => "複製", "ko" => "복제" }) => app.context_duplicate_layer(layer.id)
                MenuItem(id: cm_merge, label: tr! { "zh-Hans" => "合并图层", "zh-Hant" => "合併圖層", "en" => "Merge", "ja" => "結合", "ko" => "병합" }, enabled: app.can_merge_selected_layers || layer.is_group || app.layer_count > 1) => app.context_merge_layer(layer.id)
                MenuItem(id: cm_edit_txt, label: tr! { "zh-Hans" => "编辑文本", "zh-Hant" => "編輯文字", "en" => "Edit Text", "ja" => "テキスト編集", "ko" => "텍스트 편집" }, enabled: layer.is_text) => app.edit_text_layer(layer.id)
                MenuItem(id: cm_rast, label: tr! { "zh-Hans" => "栅格化文本", "zh-Hant" => "柵格化文字", "en" => "Rasterize Text", "ja" => "ラスタライズ", "ko" => "래스터화" }, enabled: layer.is_text) => app.rasterize_text_layer(layer.id)
                MenuItem(id: cm_scene3d_persp, label: tr! { "zh-Hans" => "从 3D 生成透视尺", "zh-Hant" => "從 3D 產生透視尺", "en" => "Perspective Ruler from 3D", "ja" => "3Dからパース定規を作成", "ko" => "3D에서 투시 자 생성" }, enabled: layer.is_3d && !layer.scene3d_missing_asset) => app.scene3d_sync_perspective_guide()
                MenuItem(id: cm_scene3d_rast, label: tr! { "zh-Hans" => "栅格化 3D 图层", "zh-Hant" => "柵格化 3D 圖層", "en" => "Rasterize 3D Layer", "ja" => "3Dレイヤーをラスタライズ", "ko" => "3D 레이어 래스터화" }, enabled: layer.is_3d) => app.scene3d_rasterize_layer(layer.id)
                Divider
                MenuItem(id: cm_vis, label: tr! { "zh-Hans" => "显示图层", "zh-Hant" => "顯示圖層", "en" => "Visible", "ja" => "表示", "ko" => "표시" }, checked: layer.visible) => app.context_set_layer_visibility(layer.id, !layer.visible)
                MenuItem(id: cm_lock, label: tr! { "zh-Hans" => "锁定图层", "zh-Hant" => "鎖定圖層", "en" => "Lock Layer", "ja" => "レイヤーをロック", "ko" => "레이어 잠금" }, checked: layer.locked) => app.context_set_layer_locked(layer.id, !layer.locked)
                MenuItem(id: cm_alpha_lock, label: tr! { "zh-Hans" => "锁定透明像素", "zh-Hant" => "鎖定透明像素", "en" => "Alpha Lock", "ja" => "透明ピクセルをロック", "ko" => "투명 픽셀 잠금" }, checked: layer.alpha_lock, enabled: !layer.is_group) => app.context_set_layer_alpha_lock(layer.id, !layer.alpha_lock)
                MenuItem(id: cm_clip, label: tr! { "zh-Hans" => "剪贴蒙版", "zh-Hant" => "剪裁遮色片", "en" => "Clipping Mask", "ja" => "クリッピング", "ko" => "클리핑 마스크" }, checked: layer.clipping_mask) => app.context_set_layer_clipping_mask(layer.id, !layer.clipping_mask)
                Divider
                MenuItem(id: cm_fill, label: tr! { "zh-Hans" => "填充前景色", "zh-Hant" => "填滿前景色", "en" => "Fill Primary", "ja" => "描画色で塗る", "ko" => "전경색 채우기" }, enabled: !layer.is_group) => app.context_fill_layer(layer.id)
                MenuItem(id: cm_clear, label: tr! { "zh-Hans" => "清空图层", "zh-Hant" => "清空圖層", "en" => "Clear Layer", "ja" => "消去", "ko" => "지우기" }, enabled: !layer.is_group) => app.context_clear_layer(layer.id)
                Divider
                MenuItem(id: cm_del, label: tr! { "zh-Hans" => "删除图层", "zh-Hant" => "刪除圖層", "en" => "Delete Layer", "ja" => "削除", "ko" => "삭제" }, enabled: app.can_delete_selected_layers || !layer.selected, role: destructive) => app.context_delete_layer(layer.id)
            }
        }
    }
}

#[component]
pub fn layer_row_interactive(
    app: misarin::Client,
    layer: LayerSummary,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Row(gap: 0, height: 44, align: center) {
            Stack(width: 32, height: 44) {
                if layer.visible {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "隐藏图层",
                            "zh-Hant" => "隱藏圖層",
                            "en" => "Hide Layer",
                            "ja" => "レイヤーを非表示",
                            "ko" => "레이어 숨기기"
                        },
                        detail: tr! {
                            "zh-Hans" => "暂时隐藏该图层的画面显示，不删除内容且随时可再次点亮。",
                            "zh-Hant" => "暫時隱藏該圖層的畫面顯示，不刪除內容且隨時可再次點亮。",
                            "en" => "Temporarily hide this layer on the canvas without deleting any pixels.",
                            "ja" => "内容を削除せず、キャンバス上の表示だけを一時的にオフにします。",
                            "ko" => "내용을 삭제하지 않고 캔버스에서 이 레이어 표시만 잠시 끕니다."
                        },
                    ) {
                        IconButton(
                            id: layer_vis_on,
                            icon: "assets/icons/eye.svg",
                            font_size: 14,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "显示", "zh-Hant" => "顯示", "en" => "Visible", "ja" => "表示", "ko" => "표시" },
                        ) => app.set_layer_visibility(layer.id, false)
                    }
                } else {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "显示图层",
                            "zh-Hant" => "顯示圖層",
                            "en" => "Show Layer",
                            "ja" => "レイヤーを表示",
                            "ko" => "레이어 표시"
                        },
                        detail: tr! {
                            "zh-Hans" => "重新显示已隐藏的图层，使其像素内容参与画布合成与导出。",
                            "zh-Hant" => "重新顯示已隱藏的圖層，使其像素內容參與畫布合成與匯出。",
                            "en" => "Make this hidden layer visible again in canvas compositing and exports.",
                            "ja" => "非表示のレイヤーを再表示し、キャンバス合成と書き出しに含めます。",
                            "ko" => "숨겨진 레이어를 다시 표시하여 캔버스 합성과 내보내기에 포함합니다."
                        },
                    ) {
                        IconButton(
                            id: layer_vis_off,
                            icon: "assets/icons/eye_off.svg",
                            font_size: 14,
                            height: 24,
                            prominence: plain,
                            variant: layer_vis_off,
                            label: tr! { "zh-Hans" => "已隐藏", "zh-Hant" => "已隱藏", "en" => "Hidden", "ja" => "非表示", "ko" => "숨김" },
                        ) => app.set_layer_visibility(layer.id, true)
                    }
                }
            }
            if layer.depth >= 1 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 2 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 3 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 4 {
                Stack(width: 12, height: 44) {}
            }
            if layer.is_group {
                Stack(width: 20, height: 44) {
                    if layer.expanded {
                        IconButton(
                            id: layer_grp_collapse,
                            icon: "chevron.down",
                            font_size: 10,
                            height: 22,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "折叠组", "zh-Hant" => "收合群組", "en" => "Collapse Group", "ja" => "グループを折りたたむ", "ko" => "그룹 접기" },
                        ) => app.toggle_layer_group_expanded(layer.id)
                    } else {
                        IconButton(
                            id: layer_grp_expand,
                            icon: "chevron.right",
                            font_size: 10,
                            height: 22,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "展开组", "zh-Hant" => "展開群組", "en" => "Expand Group", "ja" => "グループを展開", "ko" => "그룹 펼치기" },
                        ) => app.toggle_layer_group_expanded(layer.id)
                    }
                }
            }
            Stack(height: 44) {
                layer_row_face(layer: layer)
                NativeView(
                    id: layer_surface,
                    label: layer.name,
                    swiftui: "native/layer_surface.swiftui.swift",
                    winui3: "native/layer_surface.winui3.cpp",
                    compose: "native/layer_surface.compose.kt",
                    gtk: "native/layer_surface.gtk.rs",
                    gpui: "native/layer_surface.gpui.rs",
                    qt: "native/layer_surface.qt.cpp",
                    web: "native/layer_surface.web.js",
                ) {
                    NativeValue(name: row_index, value: layer.stack_index)
                    NativeValue(name: row_count, value: app.layer_count)
                    NativeValue(name: row_height, value: 44.0)
                    NativeValue(name: selected, value: layer.selected)
                    NativeValue(name: multi_selected, value: app.has_multi_layer_selection)
                    NativeDraft(name: move_from, value: draft.layer_move_from)
                    NativeDraft(name: move_position, value: draft.layer_move_position)
                    NativeDraft(name: move_to, value: draft.layer_move_to)
                    NativeDraft(name: rename_open, value: draft.layer_rename_open)
                    NativeText(name: hint, content: tr! {
                        "zh-Hans" => "单击选择，Cmd/Ctrl 多选，Shift 连选，双击重命名，拖动调整顺序。",
                        "zh-Hant" => "按一下選取，Cmd/Ctrl 多選，Shift 連選，按兩下重新命名，拖曳調整順序。",
                        "en" => "Click to select, Cmd/Ctrl to toggle, Shift for range, double-click to rename, drag to reorder.",
                        "ja" => "クリックで選択、Cmd/Ctrlで複数選択、Shiftで範囲選択、ダブルクリックで名前変更、ドラッグで並べ替え。",
                        "ko" => "클릭 선택, Cmd/Ctrl 다중 선택, Shift 범위 선택, 더블클릭 이름 변경, 드래그 순서 변경."
                    })
                    NativeText(name: cancel_text, content: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" })
                    NativeText(name: save_text, content: tr! { "zh-Hans" => "保存", "zh-Hant" => "儲存", "en" => "Save", "ja" => "保存", "ko" => "저장" })
                    NativeAction(id: select_row, label: layer.name) => app.select_layer(layer.id)
                    NativeAction(id: toggle_select_row, label: tr! { "zh-Hans" => "切换多选图层", "zh-Hant" => "切換多選圖層", "en" => "Toggle Layer Selection", "ja" => "レイヤー複数選択を切替", "ko" => "레이어 다중 선택 전환" }) => app.select_layer_toggle(layer.id)
                    NativeAction(id: range_select_row, label: tr! { "zh-Hans" => "连续范围选择图层", "zh-Hant" => "連續範圍選取圖層", "en" => "Select Layer Range", "ja" => "レイヤー範囲選択", "ko" => "레이어 범위 선택" }) => app.select_layer_range(layer.id)
                    NativeAction(id: context_select_row, label: tr! { "zh-Hans" => "准备图层右键菜单", "zh-Hant" => "準備圖層右鍵選單", "en" => "Focus Layer for Context Menu", "ja" => "メニュー対象レイヤーを選択", "ko" => "메뉴 대상 레이어 선택" }) => app.select_layer_for_context(layer.id)
                    NativeAction(id: reorder, label: tr! { "zh-Hans" => "调整图层顺序", "zh-Hant" => "調整圖層順序", "en" => "Reorder Layer", "ja" => "レイヤーを並べ替え", "ko" => "레이어 순서 변경" }) => app.reorder_layer(layer.stack_index, draft.layer_move_to)
                    NativeInput(
                        id: layer_name,
                        label: tr! { "zh-Hans" => "重命名图层", "zh-Hant" => "重新命名圖層", "en" => "Rename Layer", "ja" => "レイヤー名を変更", "ko" => "레이어 이름 변경" },
                        current: layer.name,
                    ) => app.rename_layer(layer.id, layer.name)
                }
            }
        }
    }
}

#[component]
fn layer_row_face(layer: LayerSummary) -> impl View {
    ui! {
        Row(gap: 6, padding_x: 4, height: 44, align: center) {
            if layer.is_group {
                Stack(width: 26, height: 26) {
                    Label(
                        title: layer.name,
                        icon: "assets/icons/folder.svg",
                        style: body,
                        display: icon,
                    )
                }
            } else {
                Stack(width: 34, height: 26) {
                    pixel_image_view(source: layer.thumbnail_url, checker: true, checker_cell: 4)
                }
            }
            layer_row_body(layer: layer)
        }
    }
}

/// Keep every pointer target fixed. Only paint the neighbors that give way,
/// with an empty slot at the destination and the picked row above them.
#[component]
fn layer_drag_preview(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(align: top_leading) {
            if draft.layer_move_to >= 0 && draft.layer_move_to < app.layer_count {
                Column(gap: 0) {
                    ForEach(items: app.layers, key: id) |layer| {
                        if layer.stack_index < draft.layer_move_from && layer.stack_index < draft.layer_move_to {
                            Stack(width: 1, height: 44) {}
                        }
                        if layer.stack_index == draft.layer_move_to && draft.layer_move_to < draft.layer_move_from {
                            layer_drop_slot()
                        }
                        if (layer.stack_index > draft.layer_move_from && layer.stack_index <= draft.layer_move_to)
                            || (layer.stack_index < draft.layer_move_from && layer.stack_index >= draft.layer_move_to) {
                            Stack(variant: layer_tree_row, height: 44) {
                                layer_drag_row(layer: layer)
                            }
                        }
                        if layer.stack_index == draft.layer_move_to && draft.layer_move_to > draft.layer_move_from {
                            layer_drop_slot()
                        }
                    }
                }
            }
            Column(gap: 0, padding_x: 4) {
                Stack(width: 1, height: draft.layer_move_position) {}
                Stack(variant: layer_drag_card, height: 44) {
                    ForEach(items: app.layers, key: id) |layer| {
                        if layer.stack_index == draft.layer_move_from {
                            layer_drag_row(layer: layer)
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn layer_drop_slot() -> impl View {
    ui! {
        Stack(variant: dock_panel, height: 44) {
            Column(gap: 0, padding_x: 4) {
                Canvas(height: 44) {
                    Shape(kind: rounded, corner: 8, fill: accent, opacity: 0.12)
                    Shape(kind: rounded, corner: 8, stroke: accent, stroke_width: 1, opacity: 0.55)
                }
            }
        }
    }
}

/// A read-only copy of the row, without a second gesture surface or menu.
#[component]
fn layer_drag_row(layer: LayerSummary) -> impl View {
    ui! {
        Row(gap: 0, height: 44, align: center) {
            Stack(width: 32, height: 44) {
                if layer.visible {
                    Label(title: layer.name, icon: "assets/icons/eye.svg", font_size: 14, color: icon.secondary, display: icon)
                } else {
                    Label(title: layer.name, icon: "assets/icons/eye_off.svg", font_size: 14, color: icon.secondary, display: icon)
                }
            }
            if layer.depth >= 1 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 2 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 3 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 4 {
                Stack(width: 12, height: 44) {}
            }
            if layer.is_group {
                Stack(width: 20, height: 44) {
                    if layer.expanded {
                        Label(title: layer.name, icon: "chevron.down", font_size: 10, color: icon.secondary, display: icon)
                    } else {
                        Label(title: layer.name, icon: "chevron.right", font_size: 10, color: icon.secondary, display: icon)
                    }
                }
            }
            layer_row_face(layer: layer)
        }
    }
}

/// Non-interactive metadata underneath the row gesture surface.
#[component]
pub fn layer_row_body(layer: LayerSummary) -> impl View {
    ui! {
        Row(gap: 0, align: center) {
            Column(gap: 1) {
                if layer.selected {
                    Stack(variant: layer_tree_row_selected_fg) {
                        Text(
                            content: layer.name,
                            style: body,
                            lines: 1,
                        )
                    }
                } else {
                    Text(
                        content: layer.name,
                        style: body,
                        lines: 1,
                    )
                }
                Row(gap: 4, align: center) {
                    if layer.selected {
                        Stack(variant: layer_tree_row_selected_fg) {
                            Text(
                                content: tr! { "zh-Hans" => "{mode}", "zh-Hant" => "{mode}", "en" => "{mode}", "ja" => "{mode}", "ko" => "{mode}"; mode: layer.blend_mode },
                                style: caption2,
                                lines: 1,
                            )
                        }
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "{mode}", "zh-Hant" => "{mode}", "en" => "{mode}", "ja" => "{mode}", "ko" => "{mode}"; mode: layer.blend_mode },
                            style: caption2,
                            emphasis: secondary,
                            lines: 1,
                        )
                    }
                    if layer.clipping_mask {
                        Stack(variant: sharp_tag) {
                            Row(padding_x: 4, padding_y: 1, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "剪贴", "zh-Hant" => "剪裁", "en" => "Clip", "ja" => "クリップ", "ko" => "클립" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                    }
                    if layer.alpha_lock {
                        Stack(variant: sharp_tag) {
                            Row(padding_x: 4, padding_y: 1, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "锁透", "zh-Hant" => "鎖透", "en" => "Alpha", "ja" => "透明保護", "ko" => "투명 잠금" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                    }
                    if layer.locked {
                        Stack(variant: sharp_tag) {
                            Row(padding_x: 4, padding_y: 1, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "锁", "zh-Hant" => "鎖", "en" => "Lock", "ja" => "鍵", "ko" => "잠금" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                    }
                    if layer.is_text {
                        Stack(variant: sharp_tag) {
                            Row(padding_x: 4, padding_y: 1, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "T", "zh-Hant" => "T", "en" => "T", "ja" => "T", "ko" => "T" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                    }
                    if layer.is_3d {
                        if layer.scene3d_missing_asset {
                            Stack(variant: sharp_tag_warning) {
                                Row(padding_x: 4, padding_y: 1, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "3D!", "zh-Hant" => "3D!", "en" => "3D!", "ja" => "3D!", "ko" => "3D!" },
                                        style: caption2,
                                        bold: true,
                                        lines: 1,
                                    )
                                }
                            }
                        } else {
                            Stack(variant: sharp_tag) {
                                Row(padding_x: 4, padding_y: 1, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "3D", "zh-Hant" => "3D", "en" => "3D", "ja" => "3D", "ko" => "3D" },
                                        style: caption2,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            }
                        }
                    }
                }
            }

            Spacer
        }
    }
}

/// Floating Reference Image Cards + Minecraft Bedrock 3D Reference Model (42 animations) +
/// Cube 3D Art Text launcher + 1/2/3-Point Perspective Ruler controls.
#[component]
pub fn reference_and_3d_panel(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 10) {
            if !draft.scrub_perspective_horizon_active {
                Watch(value: app.perspective.horizon_y) => draft.scrub_perspective_horizon.set(app.perspective.horizon_y)
            }
            // 1. Reference Image Manager (opens floating reference window)
            Row(gap: 4, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "参考图", "zh-Hant" => "參考圖", "en" => "Reference", "ja" => "資料", "ko" => "레퍼런스" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "画布快照",
                        "zh-Hant" => "畫布快照",
                        "en" => "Canvas Snapshot",
                        "ja" => "キャンバススナップ",
                        "ko" => "캔버스 스냅샷"
                    },
                    keys: app.keymap.mb_ref_snap,
                ) {
                    Button(
                        id: ref_snap_btn,
                        label: tr! { "zh-Hans" => "快照", "zh-Hant" => "快照", "en" => "Snap", "ja" => "スナップ", "ko" => "스냅" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "快照", "zh-Hant" => "快照", "en" => "Snap", "ja" => "スナップ", "ko" => "스냅" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.add_reference_from_canvas()
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "导入参考图",
                        "zh-Hant" => "匯入參考圖",
                        "en" => "Import Reference Image",
                        "ja" => "参照画像を読み込む",
                        "ko" => "레퍼런스 이미지 가져오기"
                    },
                    keys: app.keymap.mb_ref_file,
                ) {
                    Button(
                        id: ref_import_btn,
                        label: tr! { "zh-Hans" => "导入", "zh-Hant" => "匯入", "en" => "Import", "ja" => "読込", "ko" => "가져오기" },
                        height: 24,
                        pick: draft.ref_image_file,
                        files: "picture",
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "导入", "zh-Hant" => "匯入", "en" => "Import", "ja" => "読込", "ko" => "가져오기" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => draft.ref_pick_trigger.add(1)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "打开参考图像浮窗",
                        "zh-Hant" => "開啟參考圖像浮動視窗",
                        "en" => "Open Reference Window",
                        "ja" => "参照画像ウィンドウを開く",
                        "ko" => "레퍼런스 창 열기"
                    },
                ) {
                    Button(
                        id: ref_open_win_btn,
                        label: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "창" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "창" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => windows.reference_window.open()
                }
            }

            ForEach(items: app.reference_cards, key: id) |card| {
                if card.id == app.active_reference_id {
                    Stack(variant: layer_row_active) {
                        Column(gap: 4, padding: 6) {
                            Row(gap: 4, align: center) {
                                Button(
                                    id: ref_card_sel_active,
                                    label: card.title,
                                    height: 24,
                                    variant: layer_name_active,
                                ) {
                                    Text(
                                        content: card.title,
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.select_reference_card(card.id)
                                Spacer
                                IconButton(
                                    id: ref_close_active,
                                    icon: "xmark",
                                    font_size: 10,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    label: tr! { "zh-Hans" => "关闭参考图", "zh-Hant" => "關閉參考圖", "en" => "Close Reference", "ja" => "閉じる", "ko" => "닫기" },
                                ) => app.close_reference_card(card.id)
                            }
                            Stack(height: 84) {
                                pixel_image_view(
                                    source: card.image_url,
                                    checker: true,
                                    checker_cell: 6,
                                )
                            }
                        }
                    }
                } else {
                    Stack(variant: layer_row) {
                        Column(gap: 4, padding: 6) {
                            Row(gap: 4, align: center) {
                                Button(
                                    id: ref_card_sel_idle,
                                    label: card.title,
                                    height: 24,
                                    variant: layer_name_idle,
                                ) {
                                    Text(
                                        content: card.title,
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.select_reference_card(card.id)
                                Spacer
                                IconButton(
                                    id: ref_close_idle,
                                    icon: "xmark",
                                    font_size: 10,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    label: tr! { "zh-Hans" => "关闭参考图", "zh-Hant" => "關閉參考圖", "en" => "Close Reference", "ja" => "閉じる", "ko" => "닫기" },
                                ) => app.close_reference_card(card.id)
                            }
                            Stack(height: 84) {
                                pixel_image_view(
                                    source: card.image_url,
                                    checker: true,
                                    checker_cell: 6,
                                )
                            }
                        }
                    }
                }
            }

            if app.features.plugins && app.plugins.has_menu_reference {
                Divider
                Row(gap: 4, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "3D 参考", "zh-Hant" => "3D 參考", "en" => "3D Reference", "ja" => "3D 資料", "ko" => "3D 레퍼런스" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                }
                Flow(gap: 4) {
                    ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                        if item.target_menu == "reference" {
                            if item.plugin_id == "minecraft-bedrock-3d" && item.action_id == "import_model" {
                                Button(
                                    id: ref_plg_import_bedrock,
                                    label: item.label,
                                    height: 24,
                                    pick: draft.plugin_bedrock_import_file,
                                    files: ".json",
                                    variant: sharp_micro,
                                ) {
                                    Text(
                                        content: item.label,
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.plugin_bedrock_import_trigger.add(1)
                            } else {
                                Button(
                                    id: ref_plg_item,
                                    label: item.label,
                                    height: 24,
                                    variant: sharp_micro,
                                ) {
                                    Text(
                                        content: item.label,
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }
            }

            Divider

            // 2. 1/2/3-Point Perspective Ruler Controls
            Row(gap: 4, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "透视尺", "zh-Hant" => "透視尺", "en" => "Perspective", "ja" => "パース定規", "ko" => "투시 자" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "显示透视辅助线",
                        "zh-Hant" => "顯示透視輔助線",
                        "en" => "Show Perspective Guides",
                        "ja" => "パース補助線を表示",
                        "ko" => "투시 안내선 표시"
                    },
                    detail: tr! {
                        "zh-Hans" => "在画布上开启或隐藏透视网格线，配合透视画笔可自动吸附绘制。",
                        "zh-Hant" => "在畫布上開啟或隱藏透視格線，配合透視畫筆可自動吸附繪製。",
                        "en" => "Toggle perspective guide lines on the canvas for snapping strokes with the Perspective Pen.",
                        "ja" => "キャンバス上のパースガイド線を切り替え、パースペンでの自動スナップ描画に使います。",
                        "ko" => "캔버스에 투시 안내선을 표시하거나 숨기며, 투시 펜과 함께 자동 스냅 드로잉에 사용합니다."
                    },
                ) {
                    Switch(
                        id: persp_vis,
                        label: tr! { "zh-Hans" => "显示", "zh-Hant" => "顯示", "en" => "Show", "ja" => "表示", "ko" => "표시" },
                        checked: app.perspective.visible,
                        style: checkbox,
                    ) => app.toggle_perspective_visible()
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "复位透视尺",
                        "zh-Hant" => "重設透視尺",
                        "en" => "Reset Perspective Ruler",
                        "ja" => "パース定規をリセット",
                        "ko" => "투시 자 초기화"
                    },
                    detail: tr! {
                        "zh-Hans" => "将透视尺的所有灭点与地平线位置恢复为默认居中布局。",
                        "zh-Hant" => "將透視尺的所有滅點與地平線位置恢復為預設置中佈局。",
                        "en" => "Restore all vanishing points and the horizon line back to their default centered positions.",
                        "ja" => "すべての消失点と地平線の位置を初期の中央配置へ戻します。",
                        "ko" => "모든 소실점과 지평선 위치를 기본 중앙 배치로 되돌립니다."
                    },
                ) {
                    Button(
                        id: persp_rst,
                        label: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.reset_perspective()
                }
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "透视尺模式",
                    "zh-Hant" => "透視尺模式",
                    "en" => "Perspective Mode",
                    "ja" => "パース定規モード",
                    "ko" => "투시 자 모드"
                },
                detail: tr! {
                    "zh-Hans" => "切换关闭、一点、两点或三点透视辅助线，辅助建筑与场景构图。",
                    "zh-Hant" => "切換關閉、一點、兩點或三點透視輔助線，輔助建築與場景構圖。",
                    "en" => "Switch between Off, 1-point, 2-point, and 3-point perspective guides for scene layout.",
                    "ja" => "オフ・1点・2点・3点透視を切り替えて背景や建築の構図を補助します。",
                    "ko" => "끄기, 1점, 2점, 3점 투시 안내선을 전환해 건축과 배경 구도를 보조합니다."
                },
            ) {
                Picker(
                    id: persp_mode_panel,
                    label: tr! { "zh-Hans" => "透视模式", "zh-Hant" => "透視模式", "en" => "Mode", "ja" => "モード", "ko" => "모드" },
                    selected: app.perspective.mode,
                    style: segmented,
                    label_hidden: true,
                ) => app.set_perspective_mode(app.perspective.mode)
            }
            if app.perspective.mode != PerspectiveMode::Off {
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "地平线", "zh-Hant" => "地平線", "en" => "Horizon", "ja" => "地平線", "ko" => "지평선" }, style: caption2, emphasis: secondary)
                    Spacer
                    Stack(width: 112, height: 26) {
                        if draft.scrub_perspective_horizon_active {
                            Stack(variant: scrub_box_active, width: 112, height: 26) {}
                        } else {
                            Stack(variant: scrub_box, width: 112, height: 26) {}
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "地平线高度",
                                "zh-Hant" => "地平線高度",
                                "en" => "Horizon Line Height",
                                "ja" => "地平線の高さ",
                                "ko" => "지평선 높이"
                            },
                            detail: tr! {
                                "zh-Hans" => "上下移动透视尺的视平线位置，快速调整场景的平视、俯视或仰视视角。",
                                "zh-Hant" => "上下移動透視尺的視平線位置，快速調整場景的平視、俯視或仰視視角。",
                                "en" => "Raise or lower the eye-level horizon line to adjust flat, high-angle, or low-angle perspective.",
                                "ja" => "アイレベル（地平線）を上下に移動し、平視・俯瞰・アオリの視点を調整します。",
                                "ko" => "투시 자의 눈높이 지평선을 위아래로 이동해 평시·부감·앙각 시점을 조절합니다."
                            },
                        ) {
                            Swipe(
                                id: persp_horizon,
                                label: tr! { "zh-Hans" => "地平线", "zh-Hant" => "地平線", "en" => "Horizon", "ja" => "地平線", "ko" => "지평선" },
                                value: draft.scrub_perspective_horizon,
                                min: 0,
                                max: 1,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_perspective_horizon_active,
                            ) {
                                OnCommit => app.commit_perspective_horizon(draft.scrub_perspective_horizon)
                                Row(gap: 4, padding_x: 8, padding_y: 0, width: 112, height: 26, align: center) {
                                    Progress(value: draft.scrub_perspective_horizon)
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "{v}",
                                            "zh-Hant" => "{v}",
                                            "en" => "{v}",
                                            "ja" => "{v}",
                                            "ko" => "{v}";
                                            v: app.perspective.horizon_y
                                        },
                                        style: code,
                                        lines: 1,
                                    )
                                }
                            } => app.preview_perspective_horizon(draft.scrub_perspective_horizon)
                        }
                    }
                }
            }
        }
    }
}
