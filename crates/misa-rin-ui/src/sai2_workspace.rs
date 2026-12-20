//! PaintTool SAI Ver.2 faithful studio workspace components:
//! - Full-height left 2-column dock (`sai2_nav_layers_column` + `sai2_studio_column`) directly beneath
//!   the document tab bar, with NO full-width top `tool_options_bar`.
//! - Slim 28px `sai2_canvas_quick_bar` exclusively above `canvas_stage` (zoom, rotation, view aids).
//! - Single-row 26px studio switcher (`色轮 | 色板 | 参考 | 动作`) with `active_accent_line` indicator
//!   and a single vertical `ScrollView`: compact Color Wheel (156px) -> 2×5 Aux Tool Grid + 58px 2-row
//!   FG/BG/Swap/Transparent/Reset color cluster -> 4×2 SVG+text Painting Tool Grid -> native
//!   `brush_quick_panel` (only for pen-family tools) -> complete 18-tool `sai2_tool_options_panel`
//!   100% reusing MisaRin2's precision `Swipe` scale tracks, `streamline_switch`, and native popovers.

use crate::actions_panel::*;
use crate::canvas_view::{canvas_stage, canvas_stage_props};
use crate::panels::{
    brush_quick_panel, brush_quick_panel_props, color_wheel_native_view,
    color_wheel_native_view_props, layers_panel_docked, layers_panel_docked_props,
    reference_and_3d_panel, reference_and_3d_panel_props,
};
use crate::plugin_ui::{pixel_image_view, pixel_image_view_props};
use crate::state::{Sai2StudioTab, Sai2TabletTab, StudioDraft};
use crate::tool_bar::{
    brush_size_background, brush_size_background_props, brush_size_readout,
    brush_size_readout_props, bucket_aa_popover, bucket_aa_popover_props, eraser_options_inline,
    eraser_options_inline_props, pen_size_popover, pen_size_popover_props, perspective_popover,
    perspective_popover_props, rotate_options_inline, rotate_options_inline_props,
    scrub_tick_track, scrub_tick_track_int, scrub_tick_track_int_props, scrub_tick_track_props,
    spray_size_popover, spray_size_popover_props, streamline_switch, streamline_switch_props,
    symmetry_popover, symmetry_popover_props, text_size_popover, text_size_popover_props,
    text_typography_popover, text_typography_popover_props, wand_options_inline,
    wand_options_inline_props,
};
use crate::AppWindows;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, CanvasTool, DialogKind, PerspectiveMode, SelectionShape, ShapeVariant, SymmetryMode,
};

/// Right-hand canvas pane in SAI2 workspace: 28px canvas-only quick bar directly above `canvas_stage`.
#[component]
pub fn sai2_canvas_pane(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0) {
            sai2_canvas_quick_bar(app: app)
            Divider
            canvas_stage(app: app)
        }
    }
}

/// Slim 28px SAI2 canvas quick bar strictly above `canvas_stage`:
/// - Left: view zoom (`-` / `%` / `+` / reset) | view rotation (`↺` / clickable `{deg}°` reset / `↻`)
/// - Right: `view_group_frame` canvas aids (`透视` | `对称` | `镜像` | `网格` | `黑白`)
/// Zero brush preview, size, stabilizer, streamline, virtual pressure, or tool options live here.
#[component]
pub fn sai2_canvas_quick_bar(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: tool_strip, height: 28) {
            Row(gap: 4, padding_x: 6, padding_y: 0, height: 28, align: center) {
                // Left: View Zoom (- / % / + / Reset)
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "缩小视图",
                        "zh-Hant" => "縮小檢視",
                        "en" => "Zoom Out",
                        "ja" => "縮小",
                        "ko" => "축소"
                    },
                ) {
                    IconButton(
                        id: sai2_qb_zoom_out,
                        icon: "minus",
                        font_size: 11,
                        height: 22,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "缩小", "zh-Hant" => "縮小", "en" => "Zoom Out", "ja" => "縮小", "ko" => "축소" },
                    ) => app.set_view_zoom(
                        if app.view.zoom > 4.0 {
                            2.0
                        } else if app.view.zoom > 1.5 {
                            1.0
                        } else if app.view.zoom > 0.6 {
                            0.5
                        } else {
                            0.25
                        }
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "100% 实际像素",
                        "zh-Hant" => "100% 實際像素",
                        "en" => "100% Actual Pixels",
                        "ja" => "100% 等倍表示",
                        "ko" => "100% 실제 픽셀"
                    },
                ) {
                    Button(
                        id: sai2_qb_zoom_pct,
                        label: tr! {
                            "zh-Hans" => "{z}%",
                            "zh-Hant" => "{z}%",
                            "en" => "{z}%",
                            "ja" => "{z}%",
                            "ko" => "{z}%";
                            z: app.view.zoom_pct
                        },
                        height: 22,
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => app.set_view_zoom(1.0)
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "放大视图",
                        "zh-Hant" => "放大檢視",
                        "en" => "Zoom In",
                        "ja" => "拡大",
                        "ko" => "확대"
                    },
                ) {
                    IconButton(
                        id: sai2_qb_zoom_in,
                        icon: "plus",
                        font_size: 11,
                        height: 22,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "放大", "zh-Hant" => "放大", "en" => "Zoom In", "ja" => "拡大", "ko" => "확대" },
                    ) => app.set_view_zoom(
                        if app.view.zoom < 0.5 {
                            0.5
                        } else if app.view.zoom < 1.0 {
                            1.0
                        } else if app.view.zoom < 2.0 {
                            2.0
                        } else {
                            4.0
                        }
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "复位画布视图",
                        "zh-Hant" => "重設畫布檢視",
                        "en" => "Reset Canvas View",
                        "ja" => "表示をリセット",
                        "ko" => "보기 초기화"
                    },
                    keys: "cmd+0",
                ) {
                    IconButton(
                        id: sai2_qb_view_reset,
                        icon: "assets/icons/reset_view.svg",
                        font_size: 12,
                        height: 22,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" },
                    ) => app.reset_view()
                }

                Divider

                // View Rotation: ↺ + clickable {deg}° reset + ↻ (no duplicate 0°)
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "逆时针旋转 15°",
                        "zh-Hant" => "逆時針旋轉 15°",
                        "en" => "Rotate View -15°",
                        "ja" => "左に 15° 回転",
                        "ko" => "왼쪽으로 15° 회전"
                    },
                ) {
                    Button(
                        id: sai2_qb_rot_ccw,
                        label: tr! { "zh-Hans" => "↺", "zh-Hant" => "↺", "en" => "↺", "ja" => "↺", "ko" => "↺" },
                        height: 22,
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => app.set_view_rotation(
                        if app.view.rotation_deg > 165.0 { 165.0 }
                        else if app.view.rotation_deg > 150.0 { 150.0 }
                        else if app.view.rotation_deg > 135.0 { 135.0 }
                        else if app.view.rotation_deg > 120.0 { 120.0 }
                        else if app.view.rotation_deg > 105.0 { 105.0 }
                        else if app.view.rotation_deg > 90.0 { 90.0 }
                        else if app.view.rotation_deg > 75.0 { 75.0 }
                        else if app.view.rotation_deg > 60.0 { 60.0 }
                        else if app.view.rotation_deg > 45.0 { 45.0 }
                        else if app.view.rotation_deg > 30.0 { 30.0 }
                        else if app.view.rotation_deg > 15.0 { 15.0 }
                        else if app.view.rotation_deg > 0.0 { 0.0 }
                        else if app.view.rotation_deg > -15.0 { -15.0 }
                        else if app.view.rotation_deg > -30.0 { -30.0 }
                        else if app.view.rotation_deg > -45.0 { -45.0 }
                        else if app.view.rotation_deg > -60.0 { -60.0 }
                        else if app.view.rotation_deg > -75.0 { -75.0 }
                        else if app.view.rotation_deg > -90.0 { -90.0 }
                        else if app.view.rotation_deg > -105.0 { -105.0 }
                        else if app.view.rotation_deg > -120.0 { -120.0 }
                        else if app.view.rotation_deg > -135.0 { -135.0 }
                        else if app.view.rotation_deg > -150.0 { -150.0 }
                        else if app.view.rotation_deg > -165.0 { -165.0 }
                        else if app.view.rotation_deg > -180.0 { -180.0 }
                        else { 165.0 }
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "点击重置旋转为 0°",
                        "zh-Hant" => "點擊重設旋轉為 0°",
                        "en" => "Click to Reset Rotation to 0°",
                        "ja" => "クリックで回転を 0° にリセット",
                        "ko" => "클릭하여 회전 0° 초기화"
                    },
                ) {
                    Button(
                        id: sai2_qb_rot_deg,
                        label: tr! {
                            "zh-Hans" => "{deg}°",
                            "zh-Hant" => "{deg}°",
                            "en" => "{deg}°",
                            "ja" => "{deg}°",
                            "ko" => "{deg}°";
                            deg: app.view.rotation_deg_int
                        },
                        height: 22,
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => app.set_view_rotation(0.0)
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "顺时针旋转 15°",
                        "zh-Hant" => "順時針旋轉 15°",
                        "en" => "Rotate View +15°",
                        "ja" => "右に 15° 回転",
                        "ko" => "오른쪽으로 15° 회전"
                    },
                ) {
                    Button(
                        id: sai2_qb_rot_cw,
                        label: tr! { "zh-Hans" => "↻", "zh-Hant" => "↻", "en" => "↻", "ja" => "↻", "ko" => "↻" },
                        height: 22,
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => app.set_view_rotation(
                        if app.view.rotation_deg < -165.0 { -165.0 }
                        else if app.view.rotation_deg < -150.0 { -150.0 }
                        else if app.view.rotation_deg < -135.0 { -135.0 }
                        else if app.view.rotation_deg < -120.0 { -120.0 }
                        else if app.view.rotation_deg < -105.0 { -105.0 }
                        else if app.view.rotation_deg < -90.0 { -90.0 }
                        else if app.view.rotation_deg < -75.0 { -75.0 }
                        else if app.view.rotation_deg < -60.0 { -60.0 }
                        else if app.view.rotation_deg < -45.0 { -45.0 }
                        else if app.view.rotation_deg < -30.0 { -30.0 }
                        else if app.view.rotation_deg < -15.0 { -15.0 }
                        else if app.view.rotation_deg < 0.0 { 0.0 }
                        else if app.view.rotation_deg < 15.0 { 15.0 }
                        else if app.view.rotation_deg < 30.0 { 30.0 }
                        else if app.view.rotation_deg < 45.0 { 45.0 }
                        else if app.view.rotation_deg < 60.0 { 60.0 }
                        else if app.view.rotation_deg < 75.0 { 75.0 }
                        else if app.view.rotation_deg < 90.0 { 90.0 }
                        else if app.view.rotation_deg < 105.0 { 105.0 }
                        else if app.view.rotation_deg < 120.0 { 120.0 }
                        else if app.view.rotation_deg < 135.0 { 135.0 }
                        else if app.view.rotation_deg < 150.0 { 150.0 }
                        else if app.view.rotation_deg < 165.0 { 165.0 }
                        else if app.view.rotation_deg < 180.0 { 180.0 }
                        else { -165.0 }
                    )
                }

                Spacer

                // Right: MisaRin2 view_group_frame Canvas Aids (Perspective | Symmetry | Mirror | Grid | B&W)
                Stack(variant: view_group_frame, height: 24) {
                    Row(gap: 0, padding_x: 0, padding_y: 0, height: 22, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "透视尺",
                                "zh-Hant" => "透視尺",
                                "en" => "Perspective Ruler",
                                "ja" => "パース定規",
                                "ko" => "투시 자"
                            },
                        ) {
                            Row(gap: 0, padding_x: 3, padding_y: 0, height: 22, align: center) {
                                PopoverButton(
                                    id: sai2_qb_persp_pop,
                                    icon: "assets/icons/perspective.svg",
                                    label: tr! { "zh-Hans" => "透视尺", "zh-Hant" => "透視尺", "en" => "Persp", "ja" => "パース", "ko" => "투시" },
                                    height: 20,
                                    prominence: plain,
                                    placement: below,
                                    presented: draft.persp_pop_open,
                                ) {
                                    perspective_popover(app: app)
                                }
                                match app.perspective.mode {
                                    PerspectiveMode::Off => {
                                        Button(
                                            id: sai2_qb_persp_off,
                                            label: tr! { "zh-Hans" => "透视", "zh-Hant" => "透視", "en" => "Persp", "ja" => "パース", "ko" => "투시" },
                                            height: 22,
                                            prominence: plain,
                                            variant: bare_tab_idle,
                                        ) => draft.persp_pop_open.toggle()
                                    }
                                    PerspectiveMode::OnePoint => {
                                        Button(
                                            id: sai2_qb_persp_1p,
                                            label: tr! { "zh-Hans" => "1点", "zh-Hant" => "1點", "en" => "1P", "ja" => "1点", "ko" => "1점" },
                                            height: 22,
                                            variant: view_toggle_active,
                                        ) => draft.persp_pop_open.toggle()
                                    }
                                    PerspectiveMode::TwoPoint => {
                                        Button(
                                            id: sai2_qb_persp_2p,
                                            label: tr! { "zh-Hans" => "2点", "zh-Hant" => "2點", "en" => "2P", "ja" => "2点", "ko" => "2점" },
                                            height: 22,
                                            variant: view_toggle_active,
                                        ) => draft.persp_pop_open.toggle()
                                    }
                                    PerspectiveMode::ThreePoint => {
                                        Button(
                                            id: sai2_qb_persp_3p,
                                            label: tr! { "zh-Hans" => "3点", "zh-Hant" => "3點", "en" => "3P", "ja" => "3点", "ko" => "3점" },
                                            height: 22,
                                            variant: view_toggle_active,
                                        ) => draft.persp_pop_open.toggle()
                                    }
                                }
                            }
                        }

                        Divider

                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "对称绘画",
                                "zh-Hant" => "對稱繪畫",
                                "en" => "Symmetry Painting",
                                "ja" => "対称描画",
                                "ko" => "대칭 그리기"
                            },
                        ) {
                            Row(gap: 0, padding_x: 3, padding_y: 0, height: 22, align: center) {
                                PopoverButton(
                                    id: sai2_qb_sym_pop,
                                    icon: "assets/icons/mirror_h.svg",
                                    label: tr! { "zh-Hans" => "对称", "zh-Hant" => "對稱", "en" => "Sym", "ja" => "対称", "ko" => "대칭" },
                                    height: 20,
                                    prominence: plain,
                                    placement: below,
                                    presented: draft.symmetry_pop_open,
                                ) {
                                    symmetry_popover(app: app)
                                }
                                match app.symmetry.mode {
                                    SymmetryMode::Off => {
                                        Button(
                                            id: sai2_qb_sym_off,
                                            label: tr! { "zh-Hans" => "对称", "zh-Hant" => "對稱", "en" => "Sym", "ja" => "対称", "ko" => "대칭" },
                                            height: 22,
                                            prominence: plain,
                                            variant: bare_tab_idle,
                                        ) => draft.symmetry_pop_open.toggle()
                                    }
                                    SymmetryMode::Vertical => {
                                        Button(
                                            id: sai2_qb_sym_v,
                                            label: tr! { "zh-Hans" => "垂直", "zh-Hant" => "垂直", "en" => "V", "ja" => "左右", "ko" => "수직" },
                                            height: 22,
                                            variant: view_toggle_active,
                                        ) => draft.symmetry_pop_open.toggle()
                                    }
                                    SymmetryMode::Horizontal => {
                                        Button(
                                            id: sai2_qb_sym_h,
                                            label: tr! { "zh-Hans" => "水平", "zh-Hant" => "水平", "en" => "H", "ja" => "上下", "ko" => "수평" },
                                            height: 22,
                                            variant: view_toggle_active,
                                        ) => draft.symmetry_pop_open.toggle()
                                    }
                                    SymmetryMode::Both => {
                                        Button(
                                            id: sai2_qb_sym_both,
                                            label: tr! { "zh-Hans" => "四象限", "zh-Hant" => "四象限", "en" => "Quad", "ja" => "四象限", "ko" => "사분면" },
                                            height: 22,
                                            variant: view_toggle_active,
                                        ) => draft.symmetry_pop_open.toggle()
                                    }
                                    SymmetryMode::Radial => {
                                        Button(
                                            id: sai2_qb_sym_rad,
                                            label: tr! {
                                                "zh-Hans" => "{n}折",
                                                "zh-Hant" => "{n}折",
                                                "en" => "{n}x",
                                                "ja" => "{n}軸",
                                                "ko" => "{n}축";
                                                n: app.symmetry.radial_count
                                            },
                                            height: 22,
                                            variant: view_toggle_active,
                                        ) => draft.symmetry_pop_open.toggle()
                                    }
                                }
                            }
                        }

                        Divider

                        if app.view.mirror_preview {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "水平镜像",
                                    "zh-Hant" => "水平鏡像",
                                    "en" => "Horizontal Mirror",
                                    "ja" => "左右反転表示",
                                    "ko" => "좌우 반전 보기"
                                },
                                keys: app.keymap.mirror,
                            ) {
                                Button(
                                    id: sai2_qb_mirror_on,
                                    label: tr! { "zh-Hans" => "镜像", "zh-Hant" => "鏡像", "en" => "Mirror", "ja" => "反転", "ko" => "반전" },
                                    icon: "assets/icons/mirror_h.svg",
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.toggle_mirror_preview()
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "水平镜像",
                                    "zh-Hant" => "水平鏡像",
                                    "en" => "Horizontal Mirror",
                                    "ja" => "左右反転表示",
                                    "ko" => "좌우 반전 보기"
                                },
                                keys: app.keymap.mirror,
                            ) {
                                Button(
                                    id: sai2_qb_mirror_off,
                                    label: tr! { "zh-Hans" => "镜像", "zh-Hant" => "鏡像", "en" => "Mirror", "ja" => "反転", "ko" => "반전" },
                                    icon: "assets/icons/mirror_h.svg",
                                    height: 22,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.toggle_mirror_preview()
                            }
                        }

                        Divider

                        if app.view.pixel_grid_visible {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "像素网格",
                                    "zh-Hant" => "像素網格",
                                    "en" => "Pixel Grid",
                                    "ja" => "ピクセルグリッド",
                                    "ko" => "픽셀 격자"
                                },
                                keys: app.keymap.pixel_grid,
                            ) {
                                Button(
                                    id: sai2_qb_grid_on,
                                    label: tr! { "zh-Hans" => "网格", "zh-Hant" => "網格", "en" => "Grid", "ja" => "グリッド", "ko" => "격자" },
                                    icon: "assets/icons/pixel_grid.svg",
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.toggle_pixel_grid()
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "像素网格",
                                    "zh-Hant" => "像素網格",
                                    "en" => "Pixel Grid",
                                    "ja" => "ピクセルグリッド",
                                    "ko" => "픽셀 격자"
                                },
                                keys: app.keymap.pixel_grid,
                            ) {
                                Button(
                                    id: sai2_qb_grid_off,
                                    label: tr! { "zh-Hans" => "网格", "zh-Hant" => "網格", "en" => "Grid", "ja" => "グリッド", "ko" => "격자" },
                                    icon: "assets/icons/pixel_grid.svg",
                                    height: 22,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.toggle_pixel_grid()
                            }
                        }

                        Divider

                        if app.view.black_white_preview {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "黑白校色",
                                    "zh-Hant" => "黑白校色",
                                    "en" => "B&W Proof",
                                    "ja" => "白黒校正",
                                    "ko" => "흑백 교정"
                                },
                                keys: app.keymap.grayscale,
                            ) {
                                Button(
                                    id: sai2_qb_bw_on,
                                    label: tr! { "zh-Hans" => "黑白", "zh-Hant" => "黑白", "en" => "B&W", "ja" => "白黒", "ko" => "흑백" },
                                    icon: "assets/icons/bw_proof.svg",
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.toggle_black_white_preview()
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "黑白校色",
                                    "zh-Hant" => "黑白校色",
                                    "en" => "B&W Proof",
                                    "ja" => "白黒校正",
                                    "ko" => "흑백 교정"
                                },
                                keys: app.keymap.grayscale,
                            ) {
                                Button(
                                    id: sai2_qb_bw_off,
                                    label: tr! { "zh-Hans" => "黑白", "zh-Hant" => "黑白", "en" => "B&W", "ja" => "白黒", "ko" => "흑백" },
                                    icon: "assets/icons/bw_proof.svg",
                                    height: 22,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.toggle_black_white_preview()
                            }
                        }
                    }
                }
            }
        }
    }
}

/// SAI2 leftmost column 1: SAI2 Navigator (with compact zoom/rotate quick buttons) directly above Layers.
#[component]
pub fn sai2_nav_layers_column(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: dock_column) {
            Column(gap: 0) {
                if app.panels.navigator_open {
                    sai2_navigator_section(app: app)
                    Divider
                }
                layers_panel_docked(app: app)
            }
        }
    }
}

/// SAI2-styled Navigator with thumbnail, zoom slider, and compact zoom/rotate quick bar (`[-][+][1:1] | [↺][↻][0°]`).
#[component]
pub fn sai2_navigator_section(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 5, padding_x: 8, padding_y: 6) {
            Row(gap: 4, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "导航器", "zh-Hant" => "導覽器", "en" => "Navigator", "ja" => "ナビゲーター", "ko" => "내비게이터" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Text(
                    content: tr! {
                        "zh-Hans" => "{z}% · {deg}°",
                        "zh-Hant" => "{z}% · {deg}°",
                        "en" => "{z}% · {deg}°",
                        "ja" => "{z}% · {deg}°",
                        "ko" => "{z}% · {deg}°";
                        z: app.view.zoom_pct,
                        deg: app.view.rotation_deg_int
                    },
                    style: code,
                    emphasis: secondary,
                    lines: 1,
                )
            }

            Stack(height: 88) {
                pixel_image_view(
                    source: app.view.navigator_thumbnail_url,
                    checker: true,
                    checker_cell: 6,
                )
            }

            Slider(
                id: sai2_nav_zoom_slider,
                label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "拡大率", "ko" => "확대" },
                label_hidden: true,
                current: app.view.zoom_pos,
                continuous: true,
                min: 0,
                max: 1,
                step: 0.005,
            ) => app.set_view_zoom_pos(app.view.zoom_pos)

            // SAI2 signature compact zoom & rotation quick strip
            Row(gap: 2, align: center) {
                Button(
                    id: sai2_nav_z_out,
                    label: tr! { "zh-Hans" => "-", "zh-Hant" => "-", "en" => "-", "ja" => "-", "ko" => "-" },
                    width: fill,
                    height: 22,
                    variant: sai2_tool_cell_idle,
                ) => app.set_view_zoom(
                    if app.view.zoom > 4.0 { 2.0 }
                    else if app.view.zoom > 1.5 { 1.0 }
                    else if app.view.zoom > 0.6 { 0.5 }
                    else { 0.25 }
                )
                Button(
                    id: sai2_nav_z_in,
                    label: tr! { "zh-Hans" => "+", "zh-Hant" => "+", "en" => "+", "ja" => "+", "ko" => "+" },
                    width: fill,
                    height: 22,
                    variant: sai2_tool_cell_idle,
                ) => app.set_view_zoom(
                    if app.view.zoom < 0.5 { 0.5 }
                    else if app.view.zoom < 1.0 { 1.0 }
                    else if app.view.zoom < 2.0 { 2.0 }
                    else { 4.0 }
                )
                Button(
                    id: sai2_nav_z_100,
                    label: tr! { "zh-Hans" => "1:1", "zh-Hant" => "1:1", "en" => "1:1", "ja" => "1:1", "ko" => "1:1" },
                    width: fill,
                    height: 22,
                    variant: sai2_tool_cell_idle,
                ) => app.set_view_zoom(1.0)
                Button(
                    id: sai2_nav_r_ccw,
                    label: tr! { "zh-Hans" => "↺", "zh-Hant" => "↺", "en" => "↺", "ja" => "↺", "ko" => "↺" },
                    width: fill,
                    height: 22,
                    variant: sai2_tool_cell_idle,
                ) => app.set_view_rotation(
                    if app.view.rotation_deg > 165.0 { 165.0 }
                    else if app.view.rotation_deg > 150.0 { 150.0 }
                    else if app.view.rotation_deg > 135.0 { 135.0 }
                    else if app.view.rotation_deg > 120.0 { 120.0 }
                    else if app.view.rotation_deg > 105.0 { 105.0 }
                    else if app.view.rotation_deg > 90.0 { 90.0 }
                    else if app.view.rotation_deg > 75.0 { 75.0 }
                    else if app.view.rotation_deg > 60.0 { 60.0 }
                    else if app.view.rotation_deg > 45.0 { 45.0 }
                    else if app.view.rotation_deg > 30.0 { 30.0 }
                    else if app.view.rotation_deg > 15.0 { 15.0 }
                    else if app.view.rotation_deg > 0.0 { 0.0 }
                    else if app.view.rotation_deg > -15.0 { -15.0 }
                    else if app.view.rotation_deg > -30.0 { -30.0 }
                    else if app.view.rotation_deg > -45.0 { -45.0 }
                    else if app.view.rotation_deg > -60.0 { -60.0 }
                    else if app.view.rotation_deg > -75.0 { -75.0 }
                    else if app.view.rotation_deg > -90.0 { -90.0 }
                    else if app.view.rotation_deg > -105.0 { -105.0 }
                    else if app.view.rotation_deg > -120.0 { -120.0 }
                    else if app.view.rotation_deg > -135.0 { -135.0 }
                    else if app.view.rotation_deg > -150.0 { -150.0 }
                    else if app.view.rotation_deg > -165.0 { -165.0 }
                    else if app.view.rotation_deg > -180.0 { -180.0 }
                    else { 165.0 }
                )
                Button(
                    id: sai2_nav_r_cw,
                    label: tr! { "zh-Hans" => "↻", "zh-Hant" => "↻", "en" => "↻", "ja" => "↻", "ko" => "↻" },
                    width: fill,
                    height: 22,
                    variant: sai2_tool_cell_idle,
                ) => app.set_view_rotation(
                    if app.view.rotation_deg < -165.0 { -165.0 }
                    else if app.view.rotation_deg < -150.0 { -150.0 }
                    else if app.view.rotation_deg < -135.0 { -135.0 }
                    else if app.view.rotation_deg < -120.0 { -120.0 }
                    else if app.view.rotation_deg < -105.0 { -105.0 }
                    else if app.view.rotation_deg < -90.0 { -90.0 }
                    else if app.view.rotation_deg < -75.0 { -75.0 }
                    else if app.view.rotation_deg < -60.0 { -60.0 }
                    else if app.view.rotation_deg < -45.0 { -45.0 }
                    else if app.view.rotation_deg < -30.0 { -30.0 }
                    else if app.view.rotation_deg < -15.0 { -15.0 }
                    else if app.view.rotation_deg < 0.0 { 0.0 }
                    else if app.view.rotation_deg < 15.0 { 15.0 }
                    else if app.view.rotation_deg < 30.0 { 30.0 }
                    else if app.view.rotation_deg < 45.0 { 45.0 }
                    else if app.view.rotation_deg < 60.0 { 60.0 }
                    else if app.view.rotation_deg < 75.0 { 75.0 }
                    else if app.view.rotation_deg < 90.0 { 90.0 }
                    else if app.view.rotation_deg < 105.0 { 105.0 }
                    else if app.view.rotation_deg < 120.0 { 120.0 }
                    else if app.view.rotation_deg < 135.0 { 135.0 }
                    else if app.view.rotation_deg < 150.0 { 150.0 }
                    else if app.view.rotation_deg < 165.0 { 165.0 }
                    else if app.view.rotation_deg < 180.0 { 180.0 }
                    else { -165.0 }
                )
                Button(
                    id: sai2_nav_r_0,
                    label: tr! { "zh-Hans" => "0°", "zh-Hant" => "0°", "en" => "0°", "ja" => "0°", "ko" => "0°" },
                    width: fill,
                    height: 22,
                    variant: sai2_tool_cell_idle,
                ) => app.set_view_rotation(0.0)
            }
        }
    }
}

/// SAI2 left inner column 2:
/// Merged single-row 26px top switcher (`色轮 | 色板 | 参考 | 动作` with `active_accent_line`),
/// followed by ONE continuous vertical ScrollView holding the complete PaintTool SAI Ver.2 stack.
#[component]
pub fn sai2_studio_column(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: dock_column) {
            Column(gap: 0) {
                // Single-row 26px compact switcher with active_accent_line bottom indicator
                Stack(variant: tab_strip, height: 26) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, height: 26, align: center) {
                        Column(gap: 0, height: 26, align: center) {
                            if draft.sai2_studio_tab == Sai2StudioTab::Wheel
                                || (draft.sai2_studio_tab == Sai2StudioTab::Palette && !app.features.palette_area)
                            {
                                Button(
                                    id: sai2_tab_wheel_on,
                                    label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                    height: 24,
                                    prominence: plain,
                                    variant: bare_tab_active,
                                ) => draft.sai2_studio_tab.set(Sai2StudioTab::Wheel)
                                Stack(variant: active_accent_line, width: 24, height: 2) {}
                            } else {
                                Button(
                                    id: sai2_tab_wheel_off,
                                    label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                    height: 24,
                                    prominence: plain,
                                    variant: bare_tab_idle,
                                ) => draft.sai2_studio_tab.set(Sai2StudioTab::Wheel)
                                Stack(width: 24, height: 2) {}
                            }
                        }

                        if app.features.palette_area {
                            Column(gap: 0, height: 26, align: center) {
                                if draft.sai2_studio_tab == Sai2StudioTab::Palette {
                                    Button(
                                        id: sai2_tab_pal_on,
                                        label: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                        height: 24,
                                        prominence: plain,
                                        variant: bare_tab_active,
                                    ) => draft.sai2_studio_tab.set(Sai2StudioTab::Palette)
                                    Stack(variant: active_accent_line, width: 24, height: 2) {}
                                } else {
                                    Button(
                                        id: sai2_tab_pal_off,
                                        label: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                        height: 24,
                                        prominence: plain,
                                        variant: bare_tab_idle,
                                    ) => draft.sai2_studio_tab.set(Sai2StudioTab::Palette)
                                    Stack(width: 24, height: 2) {}
                                }
                            }
                        }

                        Column(gap: 0, height: 26, align: center) {
                            if draft.sai2_studio_tab == Sai2StudioTab::Reference3d {
                                Button(
                                    id: sai2_tab_ref3d_on,
                                    label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                    height: 24,
                                    prominence: plain,
                                    variant: bare_tab_active,
                                ) => draft.sai2_studio_tab.set(Sai2StudioTab::Reference3d)
                                Stack(variant: active_accent_line, width: 24, height: 2) {}
                            } else {
                                Button(
                                    id: sai2_tab_ref3d_off,
                                    label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                    height: 24,
                                    prominence: plain,
                                    variant: bare_tab_idle,
                                ) => draft.sai2_studio_tab.set(Sai2StudioTab::Reference3d)
                                Stack(width: 24, height: 2) {}
                            }
                        }

                        Column(gap: 0, height: 26, align: center) {
                            if draft.sai2_studio_tab == Sai2StudioTab::Actions {
                                Button(
                                    id: sai2_tab_actions_on,
                                    label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                    height: 24,
                                    prominence: plain,
                                    variant: bare_tab_active,
                                ) => draft.sai2_studio_tab.set(Sai2StudioTab::Actions)
                                Stack(variant: active_accent_line, width: 24, height: 2) {}
                            } else {
                                Button(
                                    id: sai2_tab_actions_off,
                                    label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                    height: 24,
                                    prominence: plain,
                                    variant: bare_tab_idle,
                                ) => draft.sai2_studio_tab.set(Sai2StudioTab::Actions)
                                Stack(width: 24, height: 2) {}
                            }
                        }

                        Spacer

                        Text(
                            content: app.color.primary_hex,
                            style: code,
                            emphasis: secondary,
                            lines: 1,
                        )
                        if draft.color_sliders_open {
                            IconButton(
                                id: sai2_hdr_sliders_on,
                                icon: "assets/icons/sliders.svg",
                                font_size: 11,
                                height: 20,
                                prominence: plain,
                                variant: sharp_tool_active,
                                label: tr! { "zh-Hans" => "HSV 滑块", "zh-Hant" => "HSV 滑桿", "en" => "HSV Sliders", "ja" => "HSV スライダー", "ko" => "HSV 슬라이더" },
                            ) => draft.color_sliders_open.toggle()
                        } else {
                            IconButton(
                                id: sai2_hdr_sliders_off,
                                icon: "assets/icons/sliders.svg",
                                font_size: 11,
                                height: 20,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "HSV 滑块", "zh-Hant" => "HSV 滑桿", "en" => "HSV Sliders", "ja" => "HSV スライダー", "ko" => "HSV 슬라이더" },
                            ) => draft.color_sliders_open.toggle()
                        }
                        if app.features.palette_area {
                            IconButton(
                                id: sai2_hdr_pop_pal,
                                icon: "assets/icons/palette.svg",
                                font_size: 11,
                                height: 20,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "浮动色卡", "zh-Hant" => "浮動色卡", "en" => "Floating Palettes", "ja" => "浮動パレット", "ko" => "플로팅 팔레트" },
                            ) => windows.palette_window.open()
                        }
                    }
                }
                Divider

                match draft.sai2_studio_tab {
                    Sai2StudioTab::Wheel => {
                        sai2_studio_scroll_body(app: app, windows: windows, show_palette: false)
                    }
                    Sai2StudioTab::Palette => {
                        sai2_studio_scroll_body(app: app, windows: windows, show_palette: app.features.palette_area)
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
                Stack(variant: tab_strip, height: 28) {
                    ScrollView(axis: horizontal, indicators: hidden) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, height: 28, align: center) {
                            Column(gap: 0, height: 28, align: center) {
                                if draft.sai2_tablet_tab == Sai2TabletTab::Studio
                                    || (draft.sai2_tablet_tab == Sai2TabletTab::Palette && !app.features.palette_area)
                                {
                                    Button(
                                        id: sai2_tab_t_studio_on,
                                        label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                        height: 26,
                                        prominence: plain,
                                        variant: bare_tab_active,
                                    ) => draft.sai2_tablet_tab.set(Sai2TabletTab::Studio)
                                    Stack(variant: active_accent_line, width: 24, height: 2) {}
                                } else {
                                    Button(
                                        id: sai2_tab_t_studio_off,
                                        label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                                        height: 26,
                                        prominence: plain,
                                        variant: bare_tab_idle,
                                    ) => draft.sai2_tablet_tab.set(Sai2TabletTab::Studio)
                                    Stack(width: 24, height: 2) {}
                                }
                            }
                            if app.features.palette_area {
                                Column(gap: 0, height: 28, align: center) {
                                    if draft.sai2_tablet_tab == Sai2TabletTab::Palette {
                                        Button(
                                            id: sai2_tab_t_pal_on,
                                            label: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                            height: 26,
                                            prominence: plain,
                                            variant: bare_tab_active,
                                        ) => draft.sai2_tablet_tab.set(Sai2TabletTab::Palette)
                                        Stack(variant: active_accent_line, width: 24, height: 2) {}
                                    } else {
                                        Button(
                                            id: sai2_tab_t_pal_off,
                                            label: tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatch", "ja" => "色見本", "ko" => "팔레트" },
                                            height: 26,
                                            prominence: plain,
                                            variant: bare_tab_idle,
                                        ) => draft.sai2_tablet_tab.set(Sai2TabletTab::Palette)
                                        Stack(width: 24, height: 2) {}
                                    }
                                }
                            }
                            Column(gap: 0, height: 28, align: center) {
                                if draft.sai2_tablet_tab == Sai2TabletTab::Layers {
                                    Button(
                                        id: sai2_tab_t_layers_on,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 26,
                                        prominence: plain,
                                        variant: bare_tab_active,
                                    ) => draft.sai2_tablet_tab.set(Sai2TabletTab::Layers)
                                    Stack(variant: active_accent_line, width: 24, height: 2) {}
                                } else {
                                    Button(
                                        id: sai2_tab_t_layers_off,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 26,
                                        prominence: plain,
                                        variant: bare_tab_idle,
                                    ) => draft.sai2_tablet_tab.set(Sai2TabletTab::Layers)
                                    Stack(width: 24, height: 2) {}
                                }
                            }
                            Column(gap: 0, height: 28, align: center) {
                                if draft.sai2_tablet_tab == Sai2TabletTab::Reference3d {
                                    Button(
                                        id: sai2_tab_t_ref_on,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                        height: 26,
                                        prominence: plain,
                                        variant: bare_tab_active,
                                    ) => draft.sai2_tablet_tab.set(Sai2TabletTab::Reference3d)
                                    Stack(variant: active_accent_line, width: 24, height: 2) {}
                                } else {
                                    Button(
                                        id: sai2_tab_t_ref_off,
                                        label: tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" },
                                        height: 26,
                                        prominence: plain,
                                        variant: bare_tab_idle,
                                    ) => draft.sai2_tablet_tab.set(Sai2TabletTab::Reference3d)
                                    Stack(width: 24, height: 2) {}
                                }
                            }
                            Column(gap: 0, height: 28, align: center) {
                                if draft.sai2_tablet_tab == Sai2TabletTab::Actions {
                                    Button(
                                        id: sai2_tab_t_act_on,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                        height: 26,
                                        prominence: plain,
                                        variant: bare_tab_active,
                                    ) => draft.sai2_tablet_tab.set(Sai2TabletTab::Actions)
                                    Stack(variant: active_accent_line, width: 24, height: 2) {}
                                } else {
                                    Button(
                                        id: sai2_tab_t_act_off,
                                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Act", "ja" => "動作", "ko" => "액션" },
                                        height: 26,
                                        prominence: plain,
                                        variant: bare_tab_idle,
                                    ) => draft.sai2_tablet_tab.set(Sai2TabletTab::Actions)
                                    Stack(width: 24, height: 2) {}
                                }
                            }
                        }
                    }
                }
                Divider

                match draft.sai2_tablet_tab {
                    Sai2TabletTab::Studio => {
                        sai2_studio_scroll_body(app: app, windows: windows, show_palette: false)
                    }
                    Sai2TabletTab::Palette => {
                        sai2_studio_scroll_body(app: app, windows: windows, show_palette: app.features.palette_area)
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

/// Single continuous vertical ScrollView matching PaintTool SAI Ver.2 column 2:
/// 1. Compact Color Wheel (156px) or Palette swatches (+ optional HSV sliders)
/// 2. 2×5 Aux Tool Grid (left) + 58px 2-row FG/BG/Swap/Transparent/Reset color cluster (right)
/// 3. 4×2 Full-Width Painting Tool Grid with native SVG icons + labels
/// 4. Native `brush_quick_panel` (with real stroke previews), ONLY when active tool is Pen / PerspectivePen / CurvePen
/// 5. Complete 18-tool `sai2_tool_options_panel` reusing MisaRin2 precision controls
#[component]
pub fn sai2_studio_scroll_body(
    app: misarin::Client,
    windows: AppWindows,
    show_palette: bool,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        ScrollView(indicators: mouse) {
            Column(gap: 0) {
                // 1. Compact Color Wheel (156px) or Palette swatches
                Column(gap: 4, padding_x: 8, padding_y: 4) {
                    if !show_palette {
                        color_wheel_native_view(app: app, wheel_height: 156.0)
                    } else {
                        sai2_palette_body(app: app, windows: windows)
                    }

                    if draft.color_sliders_open {
                        Column(gap: 3, padding_y: 2) {
                            Row(gap: 6, align: center) {
                                Text(content: tr! { "zh-Hans" => "H", "zh-Hant" => "H", "en" => "H", "ja" => "H", "ko" => "H" }, style: code, emphasis: secondary)
                                Slider(
                                    id: sai2_hsv_h,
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
                                    id: sai2_hsv_s,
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
                                    id: sai2_hsv_v,
                                    label: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Value", "ja" => "明度", "ko" => "명도" },
                                    label_hidden: true,
                                    current: app.color.primary_v,
                                    continuous: true,
                                    min: 0,
                                    max: 1,
                                    step: 0.01,
                                ) => app.set_primary_color_hsv(app.color.primary_h, app.color.primary_s, app.color.primary_v, app.color.primary_a)
                            }
                        }
                    }
                }

                Divider

                // 2. Side-by-side: 2×5 Aux Tool Grid (left) + 58px 2-row color cluster (right)
                sai2_aux_and_color_row(app: app)

                // 3. 4×2 Painting Tool Grid with native SVG icons + labels
                sai2_paint_tool_grid(app: app)

                Divider

                // 4. Native Favorite Brushes panel with real stroke previews — ONLY for pen-family tools
                if app.features.favorite_brushes_area
                    && (app.canvas_controls.active_tool == CanvasTool::Pen
                        || app.canvas_controls.active_tool == CanvasTool::PerspectivePen
                        || app.canvas_controls.active_tool == CanvasTool::CurvePen)
                {
                    Stack(height: 158) {
                        ScrollView(indicators: hidden) {
                            brush_quick_panel(app: app)
                        }
                    }
                    Divider
                }

                // 5. Complete 18-tool dynamic options panel reusing MisaRin2 precision controls
                sai2_tool_options_panel(app: app)
            }
        }
    }
}

/// Palette swatches + recent colors tucked cleanly inside the `色板` tab of SAI2 column 2.
#[component]
pub fn sai2_palette_body(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 5, padding_y: 2) {
            Row(gap: 4, align: center) {
                Button(
                    id: sai2_pal_manage,
                    label: tr! { "zh-Hans" => "管理", "zh-Hant" => "管理", "en" => "Manage", "ja" => "管理", "ko" => "관리" },
                    height: 22,
                    variant: sharp_micro,
                ) => draft.palette_dialog_open.set(true)
                Button(
                    id: sai2_pal_add_fg,
                    label: tr! { "zh-Hans" => "+ 存色", "zh-Hant" => "+ 存色", "en" => "+ Add", "ja" => "+ 追加", "ko" => "+ 추가" },
                    height: 22,
                    variant: sharp_micro,
                ) => app.add_primary_color_to_palette(app.color.active_palette_id)
                Spacer
                IconButton(
                    id: sai2_pal_float_btn,
                    icon: "assets/icons/palette.svg",
                    font_size: 11,
                    height: 20,
                    prominence: plain,
                    variant: sharp_tool,
                    label: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "플로팅" },
                ) => windows.palette_window.open()
            }
            if app.color.active_palette_id != "" {
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true) {
                    Row(gap: 2, align: center) {
                        ForEach(items: app.color.palette_cards, key: id) |card| {
                            if card.id == app.color.active_palette_id {
                                Stack(variant: doc_tab_active, height: 20) {
                                    Button(
                                        id: sai2_pal_tab_on,
                                        label: card.name,
                                        height: 20,
                                        variant: bare_tab_active,
                                    ) {
                                        Row(padding_x: 4, height: 20, align: center) {
                                            Text(content: card.name, style: caption2, lines: 1)
                                        }
                                    } => app.select_palette_card(card.id)
                                }
                            } else {
                                Stack(variant: doc_tab_idle, height: 20) {
                                    Button(
                                        id: sai2_pal_tab_off,
                                        label: card.name,
                                        height: 20,
                                        variant: bare_tab_idle,
                                    ) {
                                        Row(padding_x: 4, height: 20, align: center) {
                                            Text(content: card.name, style: caption2, emphasis: secondary, lines: 1)
                                        }
                                    } => app.select_palette_card(card.id)
                                }
                            }
                        }
                    }
                }
                Flow(gap: 4) {
                    ForEach(items: app.color.active_palette_swatches, key: id) |swatch| {
                        Stack(variant: swatch_cell, width: 20, height: 20) {
                            Button(
                                id: sai2_pal_sw,
                                label: swatch.hex,
                                variant: swatch_btn,
                            ) {
                                Image(
                                    source: swatch.image_url,
                                    width: 20,
                                    height: 20,
                                    fit: fill,
                                    label: swatch.hex,
                                )
                            } => app.set_primary_color_argb(swatch.argb)
                        }
                    }
                }
            }
            Flow(gap: 4) {
                ForEach(items: app.color.recent_swatches, key: id) |swatch| {
                    Stack(variant: swatch_cell, width: 18, height: 18) {
                        Button(
                            id: sai2_rec_sw,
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
                }
            }
        }
    }
}

/// Real PaintTool SAI Ver.2 side-by-side block:
/// - Left: strict 2×5 = 10 auxiliary tools (`28×28`, `gap: 2`, total `148×58`)
/// - Right (flush beside the 2×5 grid): strict `58px` tall 2-row color cluster:
///   - Row 1 (`26px`): `[FG 24×24]` + `[BG 24×24]` + `[Swap 22×24]`
///   - Row 2 (`26px`): `[Transparent 24×24 square 4×4 checker]` + `[Reset B/W 24×24 dedicated slot]`
#[component]
pub fn sai2_aux_and_color_row(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 8, padding_x: 8, padding_y: 5, align: center) {
            // Left: strict 2 rows × 5 cols = 10 auxiliary tool keycaps (148×58)
            Column(gap: 2, height: 58, align: leading) {
                Row(gap: 2, height: 28, align: center) {
                    sai2_aux_tool_cell(app: app, tool: CanvasTool::Selection)
                    sai2_aux_tool_cell(app: app, tool: CanvasTool::MagicWand)
                    sai2_aux_tool_cell(app: app, tool: CanvasTool::SelectionPen)
                    sai2_aux_tool_cell(app: app, tool: CanvasTool::Bucket)
                    sai2_aux_tool_cell(app: app, tool: CanvasTool::Text)
                }
                Row(gap: 2, height: 28, align: center) {
                    sai2_aux_tool_cell(app: app, tool: CanvasTool::LayerAdjust)
                    sai2_aux_tool_cell(app: app, tool: CanvasTool::Hand)
                    sai2_aux_tool_cell(app: app, tool: CanvasTool::Rotate)
                    sai2_aux_tool_cell(app: app, tool: CanvasTool::Shape)
                    sai2_aux_tool_cell(app: app, tool: CanvasTool::Eyedropper)
                }
            }

            // Right: flush 58px 2-row color cluster (zero stretching, zero overlap)
            Column(gap: 6, height: 58, align: leading) {
                // Row 1 (26px): FG 24×24 + BG 24×24 + Swap 22×24
                Row(gap: 4, height: 26, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "前景色",
                            "zh-Hant" => "前景色",
                            "en" => "Foreground Color",
                            "ja" => "描画色",
                            "ko" => "전경색"
                        },
                    ) {
                        ColorPicker(
                            id: sai2_fg_color,
                            label: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "Foreground", "ja" => "描画色", "ko" => "전경색" },
                            label_hidden: true,
                            width: 24,
                            height: 24,
                            corner: 1,
                            current: app.color.primary_argb,
                        ) => app.set_primary_color_argb(app.color.primary_argb)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "背景色",
                            "zh-Hant" => "背景色",
                            "en" => "Background Color",
                            "ja" => "背景色",
                            "ko" => "배경색"
                        },
                    ) {
                        ColorPicker(
                            id: sai2_bg_color,
                            label: tr! { "zh-Hans" => "背景色", "zh-Hant" => "背景色", "en" => "Background", "ja" => "背景色", "ko" => "배경색" },
                            label_hidden: true,
                            width: 24,
                            height: 24,
                            corner: 1,
                            current: app.color.secondary_argb,
                        ) => app.set_secondary_color_argb(app.color.secondary_argb)
                    }
                    Stack(width: 22, height: 24, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "交换前背景色",
                                "zh-Hant" => "交換前背景色",
                                "en" => "Swap Foreground & Background",
                                "ja" => "描画色と背景色を切替",
                                "ko" => "전경색/배경색 전환"
                            },
                            keys: app.keymap.swap_colors,
                        ) {
                            IconButton(
                                id: sai2_swap_color,
                                icon: "assets/icons/swap.svg",
                                font_size: 12,
                                height: 24,
                                prominence: plain,
                                variant: swatch_micro_icon,
                                label: tr! { "zh-Hans" => "交换颜色", "zh-Hant" => "交換顏色", "en" => "Swap Colors", "ja" => "色切替", "ko" => "색상 전환" },
                            ) => app.swap_primary_secondary_colors()
                        }
                    }
                }

                // Row 2 (26px): Transparent 24×24 square 4×4 checker + Default B/W Reset 24×24 dedicated slot
                Row(gap: 4, height: 26, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "透明画笔（擦除模式）",
                            "zh-Hant" => "透明畫筆（擦除模式）",
                            "en" => "Transparent Brush (Erase Mode)",
                            "ja" => "透明色ブラシ（消しゴムモード）",
                            "ko" => "투명 브러시(지우개 모드)"
                        },
                    ) {
                        Stack(width: 24, height: 24, align: center) {
                            Button(
                                id: sai2_trans_toggle,
                                label: tr! { "zh-Hans" => "透明画笔", "zh-Hant" => "透明畫筆", "en" => "Transparent Brush", "ja" => "透明色", "ko" => "투명" },
                                variant: swatch_btn,
                            ) {
                                if app.brush_options.global_eraser_mode {
                                    Stack(variant: trans_swatch_active, width: 24, height: 24) {
                                        Positioned(x: 2, y: 2, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 12, y: 2, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 7, y: 7, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 17, y: 7, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 2, y: 12, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 12, y: 12, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 7, y: 17, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 17, y: 17, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                    }
                                } else {
                                    Stack(variant: trans_swatch_idle, width: 24, height: 24) {
                                        Positioned(x: 2, y: 2, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 12, y: 2, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 7, y: 7, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 17, y: 7, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 2, y: 12, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 12, y: 12, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 7, y: 17, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                        Positioned(x: 17, y: 17, width: 5, height: 5) { Stack(variant: trans_checker_cell, width: 5, height: 5) {} }
                                    }
                                }
                            } => app.set_global_eraser_mode(!app.brush_options.global_eraser_mode)
                        }
                    }

                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "恢复默认黑白",
                            "zh-Hant" => "恢復預設黑白",
                            "en" => "Reset Default Colors",
                            "ja" => "初期色（黒/白）に戻す",
                            "ko" => "기본 흑백 복원"
                        },
                        keys: app.keymap.reset_colors,
                    ) {
                        Stack(variant: topbar_ctrl_box, width: 24, height: 24, align: center) {
                            Button(
                                id: sai2_reset_color,
                                label: tr! { "zh-Hans" => "默认黑白", "zh-Hant" => "預設黑白", "en" => "Default Colors", "ja" => "初期色", "ko" => "기본 색상" },
                                variant: swatch_btn,
                            ) {
                                Stack(width: 22, height: 22, align: center) {
                                    Stack(width: 14, height: 14) {
                                        Positioned(x: 6, y: 6, width: 8, height: 8) {
                                            Stack(variant: swatch_reset_bg, width: 8, height: 8) {}
                                        }
                                        Positioned(x: 0, y: 0, width: 8, height: 8) {
                                            Stack(variant: swatch_reset_fg, width: 8, height: 8) {}
                                        }
                                    }
                                }
                            } => app.reset_default_colors()
                        }
                    }
                }
            }
        }
    }
}

/// Compact 28×28 SAI2 auxiliary tool keycap.
#[component]
pub fn sai2_aux_tool_cell(app: misarin::Client, tool: CanvasTool) -> impl View {
    ui! {
        Stack(width: 28, height: 28, align: center) {
            if app.canvas_controls.active_tool == tool {
                sai2_aux_icon_active(app: app, tool: tool)
            } else {
                sai2_aux_icon_idle(app: app, tool: tool)
            }
        }
    }
}

#[component]
pub fn sai2_aux_icon_active(app: misarin::Client, tool: CanvasTool) -> impl View {
    ui! {
        match tool {
            CanvasTool::Selection => {
                Tooltip(
                    content: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" },
                    keys: app.keymap.tool_selection,
                ) {
                    match app.brush_options.selection_shape {
                        SelectionShape::Rectangle => {
                            IconButton(id: sai2_aux_sel_rect_on, icon: "assets/icons/tool_selection.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Ellipse => {
                            IconButton(id: sai2_aux_sel_ell_on, icon: "assets/icons/tool_selection_ellipse.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Polygon => {
                            IconButton(id: sai2_aux_sel_poly_on, icon: "assets/icons/tool_selection_polygon.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                    }
                }
            }
            CanvasTool::MagicWand => {
                Tooltip(
                    content: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" },
                    keys: app.keymap.tool_magic_wand,
                ) {
                    IconButton(id: sai2_aux_wand_on, icon: "assets/icons/tool_magic_wand.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" }) => app.select_tool(CanvasTool::MagicWand)
                }
            }
            CanvasTool::SelectionPen => {
                Tooltip(
                    content: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" },
                    keys: app.keymap.tool_selection_pen,
                ) {
                    IconButton(id: sai2_aux_selpen_on, icon: "assets/icons/tool_selection_pen.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" }) => app.select_tool(CanvasTool::SelectionPen)
                }
            }
            CanvasTool::Bucket => {
                Tooltip(
                    content: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" },
                    keys: app.keymap.tool_bucket,
                ) {
                    IconButton(id: sai2_aux_bucket_on, icon: "assets/icons/tool_bucket.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }) => app.select_tool(CanvasTool::Bucket)
                }
            }
            CanvasTool::Text => {
                Tooltip(
                    content: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" },
                    keys: app.keymap.tool_text,
                ) {
                    IconButton(id: sai2_aux_text_on, icon: "assets/icons/tool_text.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }) => app.select_tool(CanvasTool::Text)
                }
            }
            CanvasTool::LayerAdjust => {
                Tooltip(
                    content: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Move / Transform", "ja" => "移動・変形", "ko" => "이동/변형" },
                    keys: app.keymap.tool_layer_adjust,
                ) {
                    IconButton(id: sai2_aux_move_on, icon: "assets/icons/tool_move.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "移动", "zh-Hant" => "移動", "en" => "Move", "ja" => "移動", "ko" => "이동" }) => app.select_tool(CanvasTool::LayerAdjust)
                }
            }
            CanvasTool::Hand => {
                Tooltip(
                    content: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" },
                    keys: app.keymap.tool_hand,
                ) {
                    IconButton(id: sai2_aux_hand_on, icon: "assets/icons/tool_hand.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }) => app.select_tool(CanvasTool::Hand)
                }
            }
            CanvasTool::Rotate => {
                Tooltip(
                    content: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転表示", "ko" => "화면 회전" },
                    keys: app.keymap.tool_rotate,
                ) {
                    IconButton(id: sai2_aux_rot_on, icon: "assets/icons/tool_rotate.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotate", "ja" => "回転", "ko" => "회전" }) => app.select_tool(CanvasTool::Rotate)
                }
            }
            CanvasTool::Shape => {
                Tooltip(
                    content: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" },
                    keys: app.keymap.tool_shape,
                ) {
                    match app.tools.shape_variant {
                        ShapeVariant::Rectangle => {
                            IconButton(id: sai2_aux_shp_rect_on, icon: "assets/icons/tool_shape_rectangle.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Ellipse => {
                            IconButton(id: sai2_aux_shp_ell_on, icon: "assets/icons/tool_shape_ellipse.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Triangle => {
                            IconButton(id: sai2_aux_shp_tri_on, icon: "assets/icons/tool_shape_triangle.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Line => {
                            IconButton(id: sai2_aux_shp_line_on, icon: "assets/icons/tool_shape_line.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                    }
                }
            }
            CanvasTool::Eyedropper => {
                Tooltip(
                    content: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" },
                    keys: app.keymap.tool_eyedropper,
                ) {
                    IconButton(id: sai2_aux_eye_on, icon: "assets/icons/tool_eyedropper.svg", font_size: 15, height: 28, variant: sai2_aux_tool_active, label: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }) => app.select_tool(CanvasTool::Eyedropper)
                }
            }
            CanvasTool::Pen => {}
            CanvasTool::PerspectivePen => {}
            CanvasTool::Spray => {}
            CanvasTool::Smudge => {}
            CanvasTool::Liquify => {}
            CanvasTool::CurvePen => {}
            CanvasTool::VectorPen => {}
            CanvasTool::Eraser => {}
        }
    }
}

#[component]
pub fn sai2_aux_icon_idle(app: misarin::Client, tool: CanvasTool) -> impl View {
    ui! {
        match tool {
            CanvasTool::Selection => {
                Tooltip(
                    content: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" },
                    keys: app.keymap.tool_selection,
                ) {
                    match app.brush_options.selection_shape {
                        SelectionShape::Rectangle => {
                            IconButton(id: sai2_aux_sel_rect_off, icon: "assets/icons/tool_selection.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Ellipse => {
                            IconButton(id: sai2_aux_sel_ell_off, icon: "assets/icons/tool_selection_ellipse.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Polygon => {
                            IconButton(id: sai2_aux_sel_poly_off, icon: "assets/icons/tool_selection_polygon.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                    }
                }
            }
            CanvasTool::MagicWand => {
                Tooltip(
                    content: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" },
                    keys: app.keymap.tool_magic_wand,
                ) {
                    IconButton(id: sai2_aux_wand_off, icon: "assets/icons/tool_magic_wand.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" }) => app.select_tool(CanvasTool::MagicWand)
                }
            }
            CanvasTool::SelectionPen => {
                Tooltip(
                    content: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" },
                    keys: app.keymap.tool_selection_pen,
                ) {
                    IconButton(id: sai2_aux_selpen_off, icon: "assets/icons/tool_selection_pen.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" }) => app.select_tool(CanvasTool::SelectionPen)
                }
            }
            CanvasTool::Bucket => {
                Tooltip(
                    content: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" },
                    keys: app.keymap.tool_bucket,
                ) {
                    IconButton(id: sai2_aux_bucket_off, icon: "assets/icons/tool_bucket.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }) => app.select_tool(CanvasTool::Bucket)
                }
            }
            CanvasTool::Text => {
                Tooltip(
                    content: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" },
                    keys: app.keymap.tool_text,
                ) {
                    IconButton(id: sai2_aux_text_off, icon: "assets/icons/tool_text.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }) => app.select_tool(CanvasTool::Text)
                }
            }
            CanvasTool::LayerAdjust => {
                Tooltip(
                    content: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Move / Transform", "ja" => "移動・変形", "ko" => "이동/변형" },
                    keys: app.keymap.tool_layer_adjust,
                ) {
                    IconButton(id: sai2_aux_move_off, icon: "assets/icons/tool_move.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "移动", "zh-Hant" => "移動", "en" => "Move", "ja" => "移動", "ko" => "이동" }) => app.select_tool(CanvasTool::LayerAdjust)
                }
            }
            CanvasTool::Hand => {
                Tooltip(
                    content: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" },
                    keys: app.keymap.tool_hand,
                ) {
                    IconButton(id: sai2_aux_hand_off, icon: "assets/icons/tool_hand.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }) => app.select_tool(CanvasTool::Hand)
                }
            }
            CanvasTool::Rotate => {
                Tooltip(
                    content: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転表示", "ko" => "화면 회전" },
                    keys: app.keymap.tool_rotate,
                ) {
                    IconButton(id: sai2_aux_rot_off, icon: "assets/icons/tool_rotate.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotate", "ja" => "回転", "ko" => "회전" }) => app.select_tool(CanvasTool::Rotate)
                }
            }
            CanvasTool::Shape => {
                Tooltip(
                    content: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" },
                    keys: app.keymap.tool_shape,
                ) {
                    match app.tools.shape_variant {
                        ShapeVariant::Rectangle => {
                            IconButton(id: sai2_aux_shp_rect_off, icon: "assets/icons/tool_shape_rectangle.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Ellipse => {
                            IconButton(id: sai2_aux_shp_ell_off, icon: "assets/icons/tool_shape_ellipse.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Triangle => {
                            IconButton(id: sai2_aux_shp_tri_off, icon: "assets/icons/tool_shape_triangle.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Line => {
                            IconButton(id: sai2_aux_shp_line_off, icon: "assets/icons/tool_shape_line.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                    }
                }
            }
            CanvasTool::Eyedropper => {
                Tooltip(
                    content: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" },
                    keys: app.keymap.tool_eyedropper,
                ) {
                    IconButton(id: sai2_aux_eye_off, icon: "assets/icons/tool_eyedropper.svg", font_size: 15, height: 28, variant: sai2_aux_tool, label: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }) => app.select_tool(CanvasTool::Eyedropper)
                }
            }
            CanvasTool::Pen => {}
            CanvasTool::PerspectivePen => {}
            CanvasTool::Spray => {}
            CanvasTool::Smudge => {}
            CanvasTool::Liquify => {}
            CanvasTool::CurvePen => {}
            CanvasTool::VectorPen => {}
            CanvasTool::Eraser => {}
        }
    }
}

/// Iconic PaintTool SAI Ver.2 4-column × 2-row full-width painting tool grid:
/// Every cell displays both its native SVG tool icon and concise tool label;
/// active state uses `sai2_tool_cell_active` (`topbar_ctrl_box_active` darkroom border highlight).
#[component]
pub fn sai2_paint_tool_grid(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 2, padding_x: 8, padding_y: 4) {
            // Row 1: Pen | Spray | Smudge | Eraser
            Row(gap: 2, align: center) {
                Tooltip(
                    content: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" },
                    keys: app.keymap.tool_pen,
                ) {
                    if app.canvas_controls.active_tool == CanvasTool::Pen {
                        Button(
                            id: sai2_pt_pen_on,
                            label: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_active,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" },
                                    icon: "assets/icons/tool_pen.svg",
                                    style: caption2,
                                    color: text.primary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::Pen)
                    } else {
                        Button(
                            id: sai2_pt_pen_off,
                            label: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_idle,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" },
                                    icon: "assets/icons/tool_pen.svg",
                                    style: caption2,
                                    color: text.secondary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::Pen)
                    }
                }

                Tooltip(
                    content: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "스프레이" },
                    keys: app.keymap.tool_spray,
                ) {
                    if app.canvas_controls.active_tool == CanvasTool::Spray {
                        Button(
                            id: sai2_pt_spray_on,
                            label: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "噴霧", "ko" => "스프레이" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_active,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "噴霧", "ko" => "스프레이" },
                                    icon: "assets/icons/tool_spray.svg",
                                    style: caption2,
                                    color: text.primary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::Spray)
                    } else {
                        Button(
                            id: sai2_pt_spray_off,
                            label: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "噴霧", "ko" => "스프레이" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_idle,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "噴霧", "ko" => "스프레이" },
                                    icon: "assets/icons/tool_spray.svg",
                                    style: caption2,
                                    color: text.secondary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::Spray)
                    }
                }

                Tooltip(
                    content: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" },
                    keys: app.keymap.tool_smudge,
                ) {
                    if app.canvas_controls.active_tool == CanvasTool::Smudge {
                        Button(
                            id: sai2_pt_smudge_on,
                            label: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_active,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" },
                                    icon: "assets/icons/tool_smudge.svg",
                                    style: caption2,
                                    color: text.primary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::Smudge)
                    } else {
                        Button(
                            id: sai2_pt_smudge_off,
                            label: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_idle,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" },
                                    icon: "assets/icons/tool_smudge.svg",
                                    style: caption2,
                                    color: text.secondary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::Smudge)
                    }
                }

                Tooltip(
                    content: tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                    keys: app.keymap.tool_eraser,
                ) {
                    if app.canvas_controls.active_tool == CanvasTool::Eraser {
                        Button(
                            id: sai2_pt_eraser_on,
                            label: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消ゴム", "ko" => "지우개" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_active,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消ゴム", "ko" => "지우개" },
                                    icon: "assets/icons/tool_eraser.svg",
                                    style: caption2,
                                    color: text.primary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::Eraser)
                    } else {
                        Button(
                            id: sai2_pt_eraser_off,
                            label: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消ゴム", "ko" => "지우개" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_idle,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消ゴム", "ko" => "지우개" },
                                    icon: "assets/icons/tool_eraser.svg",
                                    style: caption2,
                                    color: text.secondary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::Eraser)
                    }
                }
            }

            // Row 2: PerspectivePen | CurvePen | VectorPen | Liquify
            Row(gap: 2, align: center) {
                Tooltip(
                    content: tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Perspective Pen", "ja" => "パースペン", "ko" => "투시 펜" },
                    keys: app.keymap.tool_perspective_pen,
                ) {
                    if app.canvas_controls.active_tool == CanvasTool::PerspectivePen {
                        Button(
                            id: sai2_pt_persp_on,
                            label: tr! { "zh-Hans" => "透视", "zh-Hant" => "透視", "en" => "Persp", "ja" => "パース", "ko" => "투시" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_active,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "透视", "zh-Hant" => "透視", "en" => "Persp", "ja" => "パース", "ko" => "투시" },
                                    icon: "assets/icons/tool_perspective_pen.svg",
                                    style: caption2,
                                    color: text.primary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::PerspectivePen)
                    } else {
                        Button(
                            id: sai2_pt_persp_off,
                            label: tr! { "zh-Hans" => "透视", "zh-Hant" => "透視", "en" => "Persp", "ja" => "パース", "ko" => "투시" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_idle,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "透视", "zh-Hant" => "透視", "en" => "Persp", "ja" => "パース", "ko" => "투시" },
                                    icon: "assets/icons/tool_perspective_pen.svg",
                                    style: caption2,
                                    color: text.secondary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::PerspectivePen)
                    }
                }

                Tooltip(
                    content: tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" },
                    keys: app.keymap.tool_curve_pen,
                ) {
                    if app.canvas_controls.active_tool == CanvasTool::CurvePen {
                        Button(
                            id: sai2_pt_curve_on,
                            label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "曲線", "ko" => "곡선" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_active,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "曲線", "ko" => "곡선" },
                                    icon: "assets/icons/tool_curve_pen.svg",
                                    style: caption2,
                                    color: text.primary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::CurvePen)
                    } else {
                        Button(
                            id: sai2_pt_curve_off,
                            label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "曲線", "ko" => "곡선" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_idle,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "曲線", "ko" => "곡선" },
                                    icon: "assets/icons/tool_curve_pen.svg",
                                    style: caption2,
                                    color: text.secondary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::CurvePen)
                    }
                }

                Tooltip(
                    content: tr! { "zh-Hans" => "矢量钢笔", "zh-Hant" => "向量鋼筆", "en" => "Vector Pen", "ja" => "ベクターペン", "ko" => "벡터 펜" },
                    keys: app.keymap.tool_vector_pen,
                ) {
                    if app.canvas_controls.active_tool == CanvasTool::VectorPen {
                        Button(
                            id: sai2_pt_vector_on,
                            label: tr! { "zh-Hans" => "矢量", "zh-Hant" => "向量", "en" => "Vector", "ja" => "ベクター", "ko" => "벡터" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_active,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "矢量", "zh-Hant" => "向量", "en" => "Vector", "ja" => "ベクター", "ko" => "벡터" },
                                    icon: "assets/icons/tool_vector_pen.svg",
                                    style: caption2,
                                    color: text.primary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::VectorPen)
                    } else {
                        Button(
                            id: sai2_pt_vector_off,
                            label: tr! { "zh-Hans" => "矢量", "zh-Hant" => "向量", "en" => "Vector", "ja" => "ベクター", "ko" => "벡터" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_idle,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "矢量", "zh-Hant" => "向量", "en" => "Vector", "ja" => "ベクター", "ko" => "벡터" },
                                    icon: "assets/icons/tool_vector_pen.svg",
                                    style: caption2,
                                    color: text.secondary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::VectorPen)
                    }
                }

                Tooltip(
                    content: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" },
                    keys: app.keymap.tool_liquify,
                ) {
                    if app.canvas_controls.active_tool == CanvasTool::Liquify {
                        Button(
                            id: sai2_pt_liquify_on,
                            label: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_active,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" },
                                    icon: "assets/icons/tool_liquify.svg",
                                    style: caption2,
                                    color: text.primary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::Liquify)
                    } else {
                        Button(
                            id: sai2_pt_liquify_off,
                            label: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" },
                            width: fill,
                            height: 26,
                            variant: sai2_tool_cell_idle,
                        ) {
                            Row(gap: 0, height: 22, align: center) {
                                Spacer
                                Label(
                                    title: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" },
                                    icon: "assets/icons/tool_liquify.svg",
                                    style: caption2,
                                    color: text.secondary,
                                )
                                Spacer
                            }
                        } => app.select_tool(CanvasTool::Liquify)
                    }
                }
            }
        }
    }
}

/// Complete dynamic tool options panel directly beneath the SAI2 tool/brush grid.
/// 100% reuses MisaRin2's precision `Swipe` scale tracks, `streamline_switch`, and native popovers.
#[component]
pub fn sai2_tool_options_panel(app: misarin::Client) -> impl View {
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
                    sai2_eraser_options_panel(app: app)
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
                    Column(gap: 6) {
                        Picker(
                            id: sai2_opt_shape_var,
                            label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" },
                            selected: app.tools.shape_variant,
                            style: segmented,
                            label_hidden: true,
                        ) => app.set_shape_params(app.tools.shape_variant, app.tools.shape_filled)
                        Switch(
                            id: sai2_opt_shape_fill,
                            label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Filled", "ja" => "塗りつぶし", "ko" => "채우기" },
                            checked: app.tools.shape_filled,
                            style: checkbox,
                        ) => app.set_shape_params(app.tools.shape_variant, app.tools.shape_filled)
                    }
                }
                CanvasTool::Bucket => {
                    sai2_bucket_options_panel(app: app)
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
                            ) => app.deselect()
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
                        ) => app.begin_free_transform()
                    }
                }
                CanvasTool::Rotate => {
                    rotate_options_inline(app: app)
                }
                CanvasTool::Text => {
                    sai2_text_options_panel(app: app)
                }
                CanvasTool::Eyedropper => {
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
                }
                CanvasTool::Hand => {
                    Button(
                        id: sai2_opt_hand_reset,
                        label: tr! { "zh-Hans" => "复位视图", "zh-Hant" => "重設檢視", "en" => "Reset View", "ja" => "表示リセット", "ko" => "보기 초기화" },
                        width: fill,
                        height: 26,
                        variant: sharp_btn,
                    ) => app.reset_view()
                }
            }
        }
    }
}

/// Pen / PerspectivePen / CurvePen precision options panel:
/// - Row 1 (`126 + 6 + 106 = 238px`): Size precision scrub track + `pen_size_popover` & Stabilizer precision scrub track
/// - Row 2 (`242×28`): native `streamline_switch(app: app)` (or single-feature `view_group_frame` switch)
/// - Row 3: compact 2×5 SAI2 circular dot diameter quick matrix (`1/2/4/8/12` & `16/24/36/50/80` px)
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
                Row(gap: 6, align: center) {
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
                                ) => app.set_streamline_enabled(false)
                            } else {
                                Button(
                                    id: sai2_pen_streamline_only_off,
                                    label: tr! { "zh-Hans" => "流线 关", "zh-Hant" => "流線 關", "en" => "Flow Off", "ja" => "流線 切", "ko" => "유선 끔" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_streamline_enabled(true)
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
                                ) => app.set_simulate_pressure(false)
                            } else {
                                Button(
                                    id: sai2_pen_vpress_only_off,
                                    label: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_simulate_pressure(true)
                            }
                        }
                    }
                }

                // Row 3: Compact 2 rows × 5 cols SAI2 circular dot diameter quick matrix
                Column(gap: 2) {
                    // Row 3a: 1 / 2 / 4 / 8 / 12 px
                    Row(gap: 2, align: center) {
                        if app.tools.pen_size <= 1.4 {
                            Button(id: sai2_sz_1_on, label: tr! { "zh-Hans" => "1", "zh-Hant" => "1", "en" => "1", "ja" => "1", "ko" => "1" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 6.0, y: 6.0, width: 2, height: 2, fill: text.primary) }
                                    Text(content: tr! { "zh-Hans" => "1", "zh-Hant" => "1", "en" => "1", "ja" => "1", "ko" => "1" }, style: caption2, bold: true, lines: 1)
                                }
                            } => app.set_pen_size(1.0)
                        } else {
                            Button(id: sai2_sz_1_off, label: tr! { "zh-Hans" => "1", "zh-Hant" => "1", "en" => "1", "ja" => "1", "ko" => "1" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 6.0, y: 6.0, width: 2, height: 2, fill: text.secondary) }
                                    Text(content: tr! { "zh-Hans" => "1", "zh-Hant" => "1", "en" => "1", "ja" => "1", "ko" => "1" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            } => app.set_pen_size(1.0)
                        }

                        if app.tools.pen_size > 1.4 && app.tools.pen_size <= 2.6 {
                            Button(id: sai2_sz_2_on, label: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 5.5, y: 5.5, width: 3, height: 3, fill: text.primary) }
                                    Text(content: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, style: caption2, bold: true, lines: 1)
                                }
                            } => app.set_pen_size(2.0)
                        } else {
                            Button(id: sai2_sz_2_off, label: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 5.5, y: 5.5, width: 3, height: 3, fill: text.secondary) }
                                    Text(content: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            } => app.set_pen_size(2.0)
                        }

                        if app.tools.pen_size >= 3.5 && app.tools.pen_size <= 4.6 {
                            Button(id: sai2_sz_4_on, label: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 5.0, y: 5.0, width: 4, height: 4, fill: text.primary) }
                                    Text(content: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, style: caption2, bold: true, lines: 1)
                                }
                            } => app.set_pen_size(4.0)
                        } else {
                            Button(id: sai2_sz_4_off, label: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 5.0, y: 5.0, width: 4, height: 4, fill: text.secondary) }
                                    Text(content: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            } => app.set_pen_size(4.0)
                        }

                        if app.tools.pen_size >= 7.0 && app.tools.pen_size <= 9.0 {
                            Button(id: sai2_sz_8_on, label: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 4.25, y: 4.25, width: 5.5, height: 5.5, fill: text.primary) }
                                    Text(content: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, style: caption2, bold: true, lines: 1)
                                }
                            } => app.set_pen_size(8.0)
                        } else {
                            Button(id: sai2_sz_8_off, label: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 4.25, y: 4.25, width: 5.5, height: 5.5, fill: text.secondary) }
                                    Text(content: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            } => app.set_pen_size(8.0)
                        }

                        if app.tools.pen_size >= 11.0 && app.tools.pen_size <= 13.5 {
                            Button(id: sai2_sz_12_on, label: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 3.5, y: 3.5, width: 7, height: 7, fill: text.primary) }
                                    Text(content: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, style: caption2, bold: true, lines: 1)
                                }
                            } => app.set_pen_size(12.0)
                        } else {
                            Button(id: sai2_sz_12_off, label: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 3.5, y: 3.5, width: 7, height: 7, fill: text.secondary) }
                                    Text(content: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            } => app.set_pen_size(12.0)
                        }
                    }

                    // Row 3b: 16 / 24 / 36 / 50 / 80 px
                    Row(gap: 2, align: center) {
                        if app.tools.pen_size >= 14.5 && app.tools.pen_size <= 17.5 {
                            Button(id: sai2_sz_16_on, label: tr! { "zh-Hans" => "16", "zh-Hant" => "16", "en" => "16", "ja" => "16", "ko" => "16" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 3.0, y: 3.0, width: 8, height: 8, fill: text.primary) }
                                    Text(content: tr! { "zh-Hans" => "16", "zh-Hant" => "16", "en" => "16", "ja" => "16", "ko" => "16" }, style: caption2, bold: true, lines: 1)
                                }
                            } => app.set_pen_size(16.0)
                        } else {
                            Button(id: sai2_sz_16_off, label: tr! { "zh-Hans" => "16", "zh-Hant" => "16", "en" => "16", "ja" => "16", "ko" => "16" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 3.0, y: 3.0, width: 8, height: 8, fill: text.secondary) }
                                    Text(content: tr! { "zh-Hans" => "16", "zh-Hant" => "16", "en" => "16", "ja" => "16", "ko" => "16" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            } => app.set_pen_size(16.0)
                        }

                        if app.tools.pen_size >= 22.0 && app.tools.pen_size <= 26.0 {
                            Button(id: sai2_sz_24_on, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 2.25, y: 2.25, width: 9.5, height: 9.5, fill: text.primary) }
                                    Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, style: caption2, bold: true, lines: 1)
                                }
                            } => app.set_pen_size(24.0)
                        } else {
                            Button(id: sai2_sz_24_off, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 2.25, y: 2.25, width: 9.5, height: 9.5, fill: text.secondary) }
                                    Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            } => app.set_pen_size(24.0)
                        }

                        if app.tools.pen_size >= 33.0 && app.tools.pen_size <= 39.0 {
                            Button(id: sai2_sz_36_on, label: tr! { "zh-Hans" => "36", "zh-Hant" => "36", "en" => "36", "ja" => "36", "ko" => "36" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 1.5, y: 1.5, width: 11, height: 11, fill: text.primary) }
                                    Text(content: tr! { "zh-Hans" => "36", "zh-Hant" => "36", "en" => "36", "ja" => "36", "ko" => "36" }, style: caption2, bold: true, lines: 1)
                                }
                            } => app.set_pen_size(36.0)
                        } else {
                            Button(id: sai2_sz_36_off, label: tr! { "zh-Hans" => "36", "zh-Hant" => "36", "en" => "36", "ja" => "36", "ko" => "36" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 1.5, y: 1.5, width: 11, height: 11, fill: text.secondary) }
                                    Text(content: tr! { "zh-Hans" => "36", "zh-Hant" => "36", "en" => "36", "ja" => "36", "ko" => "36" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            } => app.set_pen_size(36.0)
                        }

                        if app.tools.pen_size >= 46.0 && app.tools.pen_size <= 54.0 {
                            Button(id: sai2_sz_50_on, label: tr! { "zh-Hans" => "50", "zh-Hant" => "50", "en" => "50", "ja" => "50", "ko" => "50" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 1.0, y: 1.0, width: 12, height: 12, fill: text.primary) }
                                    Text(content: tr! { "zh-Hans" => "50", "zh-Hant" => "50", "en" => "50", "ja" => "50", "ko" => "50" }, style: caption2, bold: true, lines: 1)
                                }
                            } => app.set_pen_size(50.0)
                        } else {
                            Button(id: sai2_sz_50_off, label: tr! { "zh-Hans" => "50", "zh-Hant" => "50", "en" => "50", "ja" => "50", "ko" => "50" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 1.0, y: 1.0, width: 12, height: 12, fill: text.secondary) }
                                    Text(content: tr! { "zh-Hans" => "50", "zh-Hant" => "50", "en" => "50", "ja" => "50", "ko" => "50" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            } => app.set_pen_size(50.0)
                        }

                        if app.tools.pen_size >= 74.0 && app.tools.pen_size <= 86.0 {
                            Button(id: sai2_sz_80_on, label: tr! { "zh-Hans" => "80", "zh-Hant" => "80", "en" => "80", "ja" => "80", "ko" => "80" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 0.5, y: 0.5, width: 13, height: 13, fill: text.primary) }
                                    Text(content: tr! { "zh-Hans" => "80", "zh-Hant" => "80", "en" => "80", "ja" => "80", "ko" => "80" }, style: caption2, bold: true, lines: 1)
                                }
                            } => app.set_pen_size(80.0)
                        } else {
                            Button(id: sai2_sz_80_off, label: tr! { "zh-Hans" => "80", "zh-Hant" => "80", "en" => "80", "ja" => "80", "ko" => "80" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                                Column(gap: 1, padding_y: 2, align: center) {
                                    Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 0.5, y: 0.5, width: 13, height: 13, fill: text.secondary) }
                                    Text(content: tr! { "zh-Hans" => "80", "zh-Hant" => "80", "en" => "80", "ja" => "80", "ko" => "80" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            } => app.set_pen_size(80.0)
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
                        ) => app.curve_pen_clear()
                    }
                }
            }
        }
    }
}

/// Eraser options: native `eraser_options_inline` (precision scrub track + range/size popover)
/// + compact 5-dot presets (`4 / 12 / 24 / 60 / 120` px).
#[component]
pub fn sai2_eraser_options_panel(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            eraser_options_inline(app: app)

            Row(gap: 2, align: center) {
                if app.tools.eraser_size >= 3.0 && app.tools.eraser_size <= 5.5 {
                    Button(id: sai2_er_4_on, label: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                        Column(gap: 1, padding_y: 2, align: center) {
                            Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 5.0, y: 5.0, width: 4, height: 4, fill: text.primary) }
                            Text(content: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, style: caption2, bold: true, lines: 1)
                        }
                    } => app.set_eraser_size(4.0)
                } else {
                    Button(id: sai2_er_4_off, label: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                        Column(gap: 1, padding_y: 2, align: center) {
                            Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 5.0, y: 5.0, width: 4, height: 4, fill: text.secondary) }
                            Text(content: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, style: caption2, emphasis: secondary, lines: 1)
                        }
                    } => app.set_eraser_size(4.0)
                }

                if app.tools.eraser_size >= 10.0 && app.tools.eraser_size <= 14.0 {
                    Button(id: sai2_er_12_on, label: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                        Column(gap: 1, padding_y: 2, align: center) {
                            Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 4.0, y: 4.0, width: 6, height: 6, fill: text.primary) }
                            Text(content: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, style: caption2, bold: true, lines: 1)
                        }
                    } => app.set_eraser_size(12.0)
                } else {
                    Button(id: sai2_er_12_off, label: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                        Column(gap: 1, padding_y: 2, align: center) {
                            Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 4.0, y: 4.0, width: 6, height: 6, fill: text.secondary) }
                            Text(content: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, style: caption2, emphasis: secondary, lines: 1)
                        }
                    } => app.set_eraser_size(12.0)
                }

                if app.tools.eraser_size >= 21.0 && app.tools.eraser_size <= 27.0 {
                    Button(id: sai2_er_24_on, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                        Column(gap: 1, padding_y: 2, align: center) {
                            Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 2.75, y: 2.75, width: 8.5, height: 8.5, fill: text.primary) }
                            Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, style: caption2, bold: true, lines: 1)
                        }
                    } => app.set_eraser_size(24.0)
                } else {
                    Button(id: sai2_er_24_off, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                        Column(gap: 1, padding_y: 2, align: center) {
                            Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 2.75, y: 2.75, width: 8.5, height: 8.5, fill: text.secondary) }
                            Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, style: caption2, emphasis: secondary, lines: 1)
                        }
                    } => app.set_eraser_size(24.0)
                }

                if app.tools.eraser_size >= 54.0 && app.tools.eraser_size <= 66.0 {
                    Button(id: sai2_er_60_on, label: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                        Column(gap: 1, padding_y: 2, align: center) {
                            Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 1.5, y: 1.5, width: 11, height: 11, fill: text.primary) }
                            Text(content: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, style: caption2, bold: true, lines: 1)
                        }
                    } => app.set_eraser_size(60.0)
                } else {
                    Button(id: sai2_er_60_off, label: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                        Column(gap: 1, padding_y: 2, align: center) {
                            Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 1.5, y: 1.5, width: 11, height: 11, fill: text.secondary) }
                            Text(content: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, style: caption2, emphasis: secondary, lines: 1)
                        }
                    } => app.set_eraser_size(60.0)
                }

                if app.tools.eraser_size >= 110.0 && app.tools.eraser_size <= 130.0 {
                    Button(id: sai2_er_120_on, label: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, width: fill, height: 30, variant: sai2_tool_cell_active) {
                        Column(gap: 1, padding_y: 2, align: center) {
                            Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 0.5, y: 0.5, width: 13, height: 13, fill: text.primary) }
                            Text(content: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, style: caption2, bold: true, lines: 1)
                        }
                    } => app.set_eraser_size(120.0)
                } else {
                    Button(id: sai2_er_120_off, label: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, width: fill, height: 30, variant: sai2_tool_cell_idle) {
                        Column(gap: 1, padding_y: 2, align: center) {
                            Canvas(width: 14, height: 14) { Shape(kind: ellipse, x: 0.5, y: 0.5, width: 13, height: 13, fill: text.secondary) }
                            Text(content: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, style: caption2, emphasis: secondary, lines: 1)
                        }
                    } => app.set_eraser_size(120.0)
                }
            }
        }
    }
}

/// Spray options: segmented mode picker (row 1) + precision size scrub track with `spray_size_popover` (row 2)
/// + 5 quick presets (`8 / 24 / 60 / 120 / 240` px).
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

            Row(gap: 2, align: center) {
                if app.tools.spray_size >= 6.0 && app.tools.spray_size <= 10.0 {
                    Button(id: sai2_sp_8_on, label: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, width: fill, height: 24, variant: sai2_tool_cell_active) => app.set_spray_params(8.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                } else {
                    Button(id: sai2_sp_8_off, label: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, width: fill, height: 24, variant: sai2_tool_cell_idle) => app.set_spray_params(8.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                }
                if app.tools.spray_size >= 21.0 && app.tools.spray_size <= 27.0 {
                    Button(id: sai2_sp_24_on, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 24, variant: sai2_tool_cell_active) => app.set_spray_params(24.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                } else {
                    Button(id: sai2_sp_24_off, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 24, variant: sai2_tool_cell_idle) => app.set_spray_params(24.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                }
                if app.tools.spray_size >= 54.0 && app.tools.spray_size <= 66.0 {
                    Button(id: sai2_sp_60_on, label: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, width: fill, height: 24, variant: sai2_tool_cell_active) => app.set_spray_params(60.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                } else {
                    Button(id: sai2_sp_60_off, label: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, width: fill, height: 24, variant: sai2_tool_cell_idle) => app.set_spray_params(60.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                }
                if app.tools.spray_size >= 110.0 && app.tools.spray_size <= 130.0 {
                    Button(id: sai2_sp_120_on, label: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, width: fill, height: 24, variant: sai2_tool_cell_active) => app.set_spray_params(120.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                } else {
                    Button(id: sai2_sp_120_off, label: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, width: fill, height: 24, variant: sai2_tool_cell_idle) => app.set_spray_params(120.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                }
                if app.tools.spray_size >= 220.0 && app.tools.spray_size <= 260.0 {
                    Button(id: sai2_sp_240_on, label: tr! { "zh-Hans" => "240", "zh-Hant" => "240", "en" => "240", "ja" => "240", "ko" => "240" }, width: fill, height: 24, variant: sai2_tool_cell_active) => app.set_spray_params(240.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                } else {
                    Button(id: sai2_sp_240_off, label: tr! { "zh-Hans" => "240", "zh-Hant" => "240", "en" => "240", "ja" => "240", "ko" => "240" }, width: fill, height: 24, variant: sai2_tool_cell_idle) => app.set_spray_params(240.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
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
                Row(gap: 6, align: center) {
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
                }

                Row(gap: 6, align: center) {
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
pub fn sai2_liquify_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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
                Row(gap: 6, align: center) {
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
                }

                Row(gap: 6, align: center) {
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

/// SelectionPen options: segmented mode picker + 106×28 precision size scrub track + Deselect button.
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

            Row(gap: 6, align: center) {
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

                Spacer

                Button(
                    id: sai2_opt_selpen_desel,
                    label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                    height: 26,
                    enabled: app.selection.has_selection,
                    variant: sharp_btn,
                ) => app.deselect()
            }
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
                    ) => app.vector_pen_make_selection(false)
                    Button(
                        id: sai2_opt_vpen_stroke,
                        label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "描線", "ko" => "획" },
                        width: fill,
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 2,
                        variant: sharp_btn,
                    ) => app.vector_pen_stroke_path()
                }
                Row(gap: 3, align: center) {
                    Button(
                        id: sai2_opt_vpen_fill,
                        label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Fill", "ja" => "塗り", "ko" => "채우기" },
                        width: fill,
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 3,
                        variant: sharp_btn,
                    ) => app.vector_pen_fill_path()
                    Button(
                        id: sai2_opt_vpen_clear,
                        label: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "クリア", "ko" => "지우기" },
                        width: fill,
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count > 0,
                        variant: sharp_btn,
                    ) => app.vector_pen_clear()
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
                Row(gap: 6, align: center) {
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
                                Button(id: sai2_bkt_aa_0, label: tr! { "zh-Hans" => "抗锯齿: 关闭", "zh-Hant" => "抗鋸齒: 關閉", "en" => "AA: Off", "ja" => "AA: 切", "ko" => "AA: 끔" }, height: 24, prominence: plain, variant: bare_tab_active) => draft.bkt_aa_pop_open.toggle()
                            } else if app.tools.bucket_antialias_level <= 3 {
                                Button(id: sai2_bkt_aa_std, label: tr! { "zh-Hans" => "抗锯齿: 标准", "zh-Hant" => "抗鋸齒: 標準", "en" => "AA: Std", "ja" => "AA: 標準", "ko" => "AA: 표준" }, height: 24, prominence: plain, variant: bare_tab_active) => draft.bkt_aa_pop_open.toggle()
                            } else if app.tools.bucket_antialias_level <= 6 {
                                Button(id: sai2_bkt_aa_sm, label: tr! { "zh-Hans" => "抗锯齿: 平滑", "zh-Hant" => "抗鋸齒: 平滑", "en" => "AA: Smooth", "ja" => "AA: 滑らか", "ko" => "AA: 부드럽게" }, height: 24, prominence: plain, variant: bare_tab_active) => draft.bkt_aa_pop_open.toggle()
                            } else {
                                Button(id: sai2_bkt_aa_sf, label: tr! { "zh-Hans" => "抗锯齿: 柔和", "zh-Hant" => "抗鋸齒: 柔和", "en" => "AA: Soft", "ja" => "AA: ソフト", "ko" => "AA: 소프트" }, height: 24, prominence: plain, variant: bare_tab_active) => draft.bkt_aa_pop_open.toggle()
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
                    icon: "assets/icons/tool_text.svg",
                    width: fill,
                    height: 26,
                    variant: sharp_btn,
                ) => app.open_dialog(DialogKind::FontPicker)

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
                                ) => app.set_text_tool_decorations(false, app.text_tool.italic, app.text_tool.underline, app.text_tool.strikethrough)
                            } else {
                                Button(
                                    id: sai2_opt_txt_b_off,
                                    label: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(true, app.text_tool.italic, app.text_tool.underline, app.text_tool.strikethrough)
                            }
                            Divider
                            if app.text_tool.italic {
                                Button(
                                    id: sai2_opt_txt_i_on,
                                    label: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_text_tool_decorations(app.text_tool.bold, false, app.text_tool.underline, app.text_tool.strikethrough)
                            } else {
                                Button(
                                    id: sai2_opt_txt_i_off,
                                    label: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(app.text_tool.bold, true, app.text_tool.underline, app.text_tool.strikethrough)
                            }
                            Divider
                            if app.text_tool.underline {
                                Button(
                                    id: sai2_opt_txt_u_on,
                                    label: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, false, app.text_tool.strikethrough)
                            } else {
                                Button(
                                    id: sai2_opt_txt_u_off,
                                    label: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, true, app.text_tool.strikethrough)
                            }
                            Divider
                            if app.text_tool.strikethrough {
                                Button(
                                    id: sai2_opt_txt_s_on,
                                    label: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, app.text_tool.underline, false)
                            } else {
                                Button(
                                    id: sai2_opt_txt_s_off,
                                    label: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, app.text_tool.underline, true)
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
                                    height: 20,
                                    prominence: plain,
                                    variant: sharp_toggle_on,
                                ) => draft.text_typo_pop_open.toggle()
                            }
                            if app.text_tool.rotation_deg > 0.05 || app.text_tool.rotation_deg < -0.05 {
                                Button(
                                    id: sai2_txt_typo_badge_rot,
                                    label: tr! { "zh-Hans" => "{deg}°", "zh-Hant" => "{deg}°", "en" => "{deg}°", "ja" => "{deg}°", "ko" => "{deg}°"; deg: app.text_tool.rotation_deg },
                                    height: 20,
                                    prominence: plain,
                                    variant: sharp_toggle_on,
                                ) => draft.text_typo_pop_open.toggle()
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
                                    icon: "assets/icons/plugin.svg",
                                    height: 26,
                                    variant: sharp_btn,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }
            }
        }
    }
}
