//! 3D Layer V2 contextual floating HUD, missing-asset bar, quick launcher,
//! synchronized 2x2 All Sides Quad View panel, and 4-tab inspector shell.

use super::{
    scene3d_tab_paint, scene3d_tab_paint_props, scene3d_tab_scene, scene3d_tab_scene_props,
    scene3d_tab_sculpt, scene3d_tab_sculpt_props, scene3d_tab_shading, scene3d_tab_shading_props,
};
use crate::state::{Scene3dTab, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin;

/// Contextual floating HUD for the active 3D layer inside `canvas_stage`.
#[component]
pub fn scene3d_overlay_bar(app: misarin::Client) -> impl View {
    ui! {
        // Offset clear of the 22px top & left canvas rulers (canvas_stage already adds 8px padding).
        Column(gap: 0, padding_x: 18, padding_y: 18) {
            if app.active_scene3d.missing_asset {
                scene3d_missing_asset_bar(app: app)
            } else {
                Column(gap: 6) {
                    scene3d_quick_launcher_bar(app: app)
                    if app.active_scene3d.quad_view_open || app.active_scene3d.panel_expanded {
                        Row(gap: 8, align: top) {
                            if app.active_scene3d.quad_view_open {
                                scene3d_quad_view_panel(app: app)
                            }
                            Spacer
                            if app.active_scene3d.panel_expanded {
                                scene3d_inspector_panel(app: app)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Frozen read-only bar shown when the active 3D layer's plugin asset is unavailable.
#[component]
pub fn scene3d_missing_asset_bar(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 0, align: top) {
            Stack(variant: hud_panel) {
                Row(gap: 8, padding_x: 10, padding_y: 5, align: center) {
                    Stack(variant: sharp_tag_warning) {
                        Row(padding_x: 4, padding_y: 1, align: center) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "3D!",
                                    "zh-Hant" => "3D!",
                                    "en" => "3D!",
                                    "ja" => "3D!",
                                    "ko" => "3D!"
                                },
                                style: caption2,
                                bold: true,
                                lines: 1,
                            )
                        }
                    }
                    if app.active_scene3d.missing_plugin_id != "" {
                        Text(
                            content: tr! {
                                "zh-Hans" => "缺少插件：{plugin}",
                                "zh-Hant" => "缺少外掛：{plugin}",
                                "en" => "Missing plugin: {plugin}",
                                "ja" => "プラグイン不足：{plugin}",
                                "ko" => "플러그인 없음: {plugin}";
                                plugin: app.active_scene3d.missing_plugin_id
                            },
                            style: caption,
                            lines: 1,
                        )
                    } else {
                        Text(
                            content: tr! {
                                "zh-Hans" => "缺少 3D 模型资产",
                                "zh-Hant" => "缺少 3D 模型資產",
                                "en" => "Missing 3D asset",
                                "ja" => "3Dアセット不明",
                                "ko" => "3D 모델 없음"
                            },
                            style: caption,
                            lines: 1,
                        )
                    }
                    Button(
                        id: s3d_missing_rasterize,
                        label: tr! {
                            "zh-Hans" => "栅格化",
                            "zh-Hant" => "柵格化",
                            "en" => "Rasterize",
                            "ja" => "ラスタライズ",
                            "ko" => "래스터화"
                        },
                        height: 24,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "栅格化",
                                "zh-Hant" => "柵格化",
                                "en" => "Rasterize",
                                "ja" => "ラスタライズ",
                                "ko" => "래스터화"
                            },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.scene3d_rasterize_layer(app.active_scene3d.layer_id)
                }
            }
            Spacer
        }
    }
}

/// Compact single-row top mode bar: Paint/Orbit + 3D Gizmo + Quad View + quick actions.
#[component]
pub fn scene3d_quick_launcher_bar(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 6, padding_x: 8, padding_y: 5, align: center) {
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    Row(gap: 6, align: center) {
                        // Paint / Orbit segmented toggle
                        Stack(variant: view_group_frame) {
                            Row(gap: 0, align: center) {
                                if !app.active_scene3d.orbit_mode {
                                    Button(
                                        id: s3d_mode_paint_on,
                                        label: tr! { "zh-Hans" => "绘画", "zh-Hant" => "繪畫", "en" => "Paint", "ja" => "描画", "ko" => "그리기" },
                                        height: 24,
                                        variant: view_toggle_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "绘画", "zh-Hant" => "繪畫", "en" => "Paint", "ja" => "描画", "ko" => "그리기" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_orbit_mode(false)
                                    Button(
                                        id: s3d_mode_orbit_off,
                                        label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Orbit", "ja" => "回転", "ko" => "회전" },
                                        height: 24,
                                        variant: view_toggle_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Orbit", "ja" => "回転", "ko" => "회전" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_orbit_mode(true)
                                } else {
                                    Button(
                                        id: s3d_mode_paint_off,
                                        label: tr! { "zh-Hans" => "绘画", "zh-Hant" => "繪畫", "en" => "Paint", "ja" => "描画", "ko" => "그리기" },
                                        height: 24,
                                        variant: view_toggle_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "绘画", "zh-Hant" => "繪畫", "en" => "Paint", "ja" => "描画", "ko" => "그리기" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_orbit_mode(false)
                                    Button(
                                        id: s3d_mode_orbit_on,
                                        label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Orbit", "ja" => "回転", "ko" => "회전" },
                                        height: 24,
                                        variant: view_toggle_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Orbit", "ja" => "回転", "ko" => "회전" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_orbit_mode(true)
                                }
                            }
                        }

                        // 3D Gizmo segmented toggle: None / Rotate / Scale / Translate
                        Stack(variant: view_group_frame) {
                            Row(gap: 0, align: center) {
                                if app.active_scene3d.gizmo_mode == "none" || app.active_scene3d.gizmo_mode == "" {
                                    Button(
                                        id: s3d_gz_none_on,
                                        label: tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "Off", "ja" => "なし", "ko" => "없음" },
                                        height: 24,
                                        variant: view_toggle_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "Off", "ja" => "なし", "ko" => "없음" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_gizmo_mode("none")
                                } else {
                                    Button(
                                        id: s3d_gz_none_off,
                                        label: tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "Off", "ja" => "なし", "ko" => "없음" },
                                        height: 24,
                                        variant: view_toggle_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "Off", "ja" => "なし", "ko" => "없음" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_gizmo_mode("none")
                                }
                                if app.active_scene3d.gizmo_mode == "rotate" {
                                    Button(
                                        id: s3d_gz_rot_on,
                                        label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rot", "ja" => "回転", "ko" => "회전" },
                                        height: 24,
                                        variant: view_toggle_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rot", "ja" => "回転", "ko" => "회전" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_gizmo_mode("rotate")
                                } else {
                                    Button(
                                        id: s3d_gz_rot_off,
                                        label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rot", "ja" => "回転", "ko" => "회전" },
                                        height: 24,
                                        variant: view_toggle_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rot", "ja" => "回転", "ko" => "회전" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_gizmo_mode("rotate")
                                }
                                if app.active_scene3d.gizmo_mode == "scale" {
                                    Button(
                                        id: s3d_gz_scl_on,
                                        label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Scale", "ja" => "拡縮", "ko" => "크기" },
                                        height: 24,
                                        variant: view_toggle_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Scale", "ja" => "拡縮", "ko" => "크기" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_gizmo_mode("scale")
                                } else {
                                    Button(
                                        id: s3d_gz_scl_off,
                                        label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Scale", "ja" => "拡縮", "ko" => "크기" },
                                        height: 24,
                                        variant: view_toggle_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Scale", "ja" => "拡縮", "ko" => "크기" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_gizmo_mode("scale")
                                }
                                if app.active_scene3d.gizmo_mode == "translate" {
                                    Button(
                                        id: s3d_gz_tr_on,
                                        label: tr! { "zh-Hans" => "平移", "zh-Hant" => "平移", "en" => "Move", "ja" => "移動", "ko" => "이동" },
                                        height: 24,
                                        variant: view_toggle_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "平移", "zh-Hant" => "平移", "en" => "Move", "ja" => "移動", "ko" => "이동" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_gizmo_mode("translate")
                                } else {
                                    Button(
                                        id: s3d_gz_tr_off,
                                        label: tr! { "zh-Hans" => "平移", "zh-Hant" => "平移", "en" => "Move", "ja" => "移動", "ko" => "이동" },
                                        height: 24,
                                        variant: view_toggle_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "平移", "zh-Hant" => "平移", "en" => "Move", "ja" => "移動", "ko" => "이동" }, font_size: 11, lines: 1)
                                    } => app.scene3d_set_gizmo_mode("translate")
                                }
                            }
                        }

                        // All Sides Quad View toggle
                        if app.active_scene3d.quad_view_open {
                            Button(
                                id: s3d_quad_on,
                                label: tr! { "zh-Hans" => "四视图", "zh-Hant" => "四視圖", "en" => "Quad", "ja" => "四面図", "ko" => "4분할" },
                                height: 24,
                                variant: view_toggle_active,
                            ) {
                                Text(content: tr! { "zh-Hans" => "四视图", "zh-Hant" => "四視圖", "en" => "Quad", "ja" => "四面図", "ko" => "4분할" }, font_size: 11, lines: 1)
                            } => app.scene3d_set_quad_view_open(false)
                        } else {
                            Button(
                                id: s3d_quad_off,
                                label: tr! { "zh-Hans" => "四视图", "zh-Hant" => "四視圖", "en" => "Quad", "ja" => "四面図", "ko" => "4분할" },
                                height: 24,
                                variant: sharp_micro,
                            ) {
                                Text(content: tr! { "zh-Hans" => "四视图", "zh-Hant" => "四視圖", "en" => "Quad", "ja" => "四面図", "ko" => "4분할" }, font_size: 11, lines: 1)
                            } => app.scene3d_set_quad_view_open(true)
                        }

                        // Quick actions
                        Row(gap: 4, align: center) {
                            if app.active_scene3d.symmetry_x {
                                Button(
                                    id: s3d_sym_on,
                                    label: tr! { "zh-Hans" => "对称", "zh-Hant" => "對稱", "en" => "Sym", "ja" => "対称", "ko" => "대칭" },
                                    height: 24,
                                    variant: view_toggle_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "对称", "zh-Hant" => "對稱", "en" => "Sym", "ja" => "対称", "ko" => "대칭" }, font_size: 11, lines: 1)
                                } => app.scene3d_set_symmetry_x(false)
                            } else {
                                Button(
                                    id: s3d_sym_off,
                                    label: tr! { "zh-Hans" => "对称", "zh-Hant" => "對稱", "en" => "Sym", "ja" => "対称", "ko" => "대칭" },
                                    height: 24,
                                    variant: sharp_micro,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "对称", "zh-Hant" => "對稱", "en" => "Sym", "ja" => "対称", "ko" => "대칭" }, font_size: 11, lines: 1)
                                } => app.scene3d_set_symmetry_x(true)
                            }

                            Button(
                                id: s3d_sync_persp,
                                label: tr! { "zh-Hans" => "透视尺", "zh-Hant" => "透視尺", "en" => "Persp", "ja" => "パース", "ko" => "투시자" },
                                height: 24,
                                variant: sharp_micro,
                            ) {
                                Text(content: tr! { "zh-Hans" => "透视尺", "zh-Hant" => "透視尺", "en" => "Persp", "ja" => "パース", "ko" => "투시자" }, font_size: 11, lines: 1)
                            } => app.scene3d_sync_perspective_guide()

                            Button(
                                id: s3d_rasterize_btn,
                                label: tr! { "zh-Hans" => "栅格化", "zh-Hant" => "柵格化", "en" => "Rasterize", "ja" => "ラスタライズ", "ko" => "래스터화" },
                                height: 24,
                                variant: sharp_micro,
                            ) {
                                Text(content: tr! { "zh-Hans" => "栅格化", "zh-Hant" => "柵格化", "en" => "Rasterize", "ja" => "ラスタライズ", "ko" => "래스터화" }, font_size: 11, lines: 1)
                            } => app.scene3d_rasterize_layer(app.active_scene3d.layer_id)
                        }
                    }
                }

                if app.active_scene3d.panel_expanded {
                    Button(
                        id: s3d_panel_collapse,
                        label: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" },
                        height: 24,
                        variant: view_toggle_active,
                    ) {
                        Text(content: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" }, font_size: 11, lines: 1)
                    } => app.scene3d_toggle_panel_expanded()
                } else {
                    Button(
                        id: s3d_panel_expand,
                        label: tr! { "zh-Hans" => "工作台", "zh-Hant" => "工作台", "en" => "Studio", "ja" => "詳細", "ko" => "작업대" },
                        height: 24,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "工作台", "zh-Hant" => "工作台", "en" => "Studio", "ja" => "詳細", "ko" => "작업대" }, font_size: 11, lines: 1)
                    } => app.scene3d_toggle_panel_expanded()
                }
            }
        }
    }
}

/// Synchronized 2x2 All Sides Quad View card docked on the top-left of the canvas.
#[component]
pub fn scene3d_quad_view_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: hud_panel, width: 268) {
            Watch(value: app.active_scene3d.quad_view_version) => draft.scene3d_quad_orbit_dx.set(0.0)
            Column(gap: 6, padding: 8) {
                Row(gap: 4, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "四视图", "zh-Hant" => "四視圖", "en" => "All Sides", "ja" => "四面図", "ko" => "4분할 뷰" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    IconButton(
                        id: s3d_quad_refresh,
                        icon: "assets/icons/reset_view.svg",
                        font_size: 11,
                        height: 20,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "刷新", "zh-Hant" => "重新整理", "en" => "Refresh", "ja" => "更新", "ko" => "새로고침" },
                    ) => app.scene3d_refresh_quad_view()
                    IconButton(
                        id: s3d_quad_close,
                        icon: "xmark",
                        font_size: 10,
                        height: 20,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                    ) => app.scene3d_set_quad_view_open(false)
                }

                // Row 1: Current | Front
                Row(gap: 6) {
                    Stack(variant: brush_preview_stage, width: 123) {
                        WheelUp => app.scene3d_quad_view_orbit("current", 0.0, -16.0)
                        WheelDown => app.scene3d_quad_view_orbit("current", 0.0, 16.0)
                        Column(gap: 0) {
                            Row(gap: 0, padding_x: 4, padding_y: 2, align: center) {
                                Button(
                                    id: s3d_qv_cur_btn,
                                    label: tr! { "zh-Hans" => "当前", "zh-Hant" => "目前", "en" => "Current", "ja" => "現在", "ko" => "현재" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "当前", "zh-Hant" => "目前", "en" => "Current", "ja" => "現在", "ko" => "현재" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_camera_preset("reset")
                                Spacer
                            }
                            Swipe(
                                id: s3d_qv_cur_swipe,
                                label: tr! { "zh-Hans" => "拖动当前视角", "zh-Hant" => "拖曳目前視角", "en" => "Orbit Current", "ja" => "現在視点を回転", "ko" => "현재 시점 회전" },
                                value: draft.scene3d_quad_orbit_dx,
                                min: -120.0,
                                max: 120.0,
                                axis: horizontal,
                                distance: 160.0,
                            ) {
                                Image(
                                    source: app.active_scene3d.quad_view_current_url,
                                    width: 121,
                                    height: 108,
                                    fit: contain,
                                    label: tr! { "zh-Hans" => "当前视角", "zh-Hant" => "目前視角", "en" => "Current", "ja" => "現在", "ko" => "현재" },
                                )
                            } => app.scene3d_quad_view_orbit("current", draft.scene3d_quad_orbit_dx, 0.0)
                        }
                    }

                    Stack(variant: brush_preview_stage, width: 123) {
                        WheelUp => app.scene3d_quad_view_orbit("front", 0.0, -16.0)
                        WheelDown => app.scene3d_quad_view_orbit("front", 0.0, 16.0)
                        Column(gap: 0) {
                            Row(gap: 0, padding_x: 4, padding_y: 2, align: center) {
                                Button(
                                    id: s3d_qv_front_btn,
                                    label: tr! { "zh-Hans" => "正面", "zh-Hant" => "正面", "en" => "Front", "ja" => "正面", "ko" => "정면" },
                                    height: 22,
                                    variant: bare_tab_idle,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "正面", "zh-Hant" => "正面", "en" => "Front", "ja" => "正面", "ko" => "정면" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_camera_preset("front")
                                Spacer
                            }
                            Swipe(
                                id: s3d_qv_front_swipe,
                                label: tr! { "zh-Hans" => "拖动正面视角", "zh-Hant" => "拖曳正面視角", "en" => "Orbit Front", "ja" => "正面から回転", "ko" => "정면 시점 회전" },
                                value: draft.scene3d_quad_orbit_dx,
                                min: -120.0,
                                max: 120.0,
                                axis: horizontal,
                                distance: 160.0,
                            ) {
                                Image(
                                    source: app.active_scene3d.quad_view_front_url,
                                    width: 121,
                                    height: 108,
                                    fit: contain,
                                    label: tr! { "zh-Hans" => "正面视角", "zh-Hant" => "正面視角", "en" => "Front", "ja" => "正面", "ko" => "정면" },
                                )
                            } => app.scene3d_quad_view_orbit("front", draft.scene3d_quad_orbit_dx, 0.0)
                        }
                    }
                }

                // Row 2: Side | Top
                Row(gap: 6) {
                    Stack(variant: brush_preview_stage, width: 123) {
                        WheelUp => app.scene3d_quad_view_orbit("side", 0.0, -16.0)
                        WheelDown => app.scene3d_quad_view_orbit("side", 0.0, 16.0)
                        Column(gap: 0) {
                            Row(gap: 0, padding_x: 4, padding_y: 2, align: center) {
                                Button(
                                    id: s3d_qv_side_btn,
                                    label: tr! { "zh-Hans" => "正侧", "zh-Hant" => "正側", "en" => "Side", "ja" => "側面", "ko" => "측면" },
                                    height: 22,
                                    variant: bare_tab_idle,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "正侧", "zh-Hant" => "正側", "en" => "Side", "ja" => "側面", "ko" => "측면" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_camera_preset("profile")
                                Spacer
                            }
                            Swipe(
                                id: s3d_qv_side_swipe,
                                label: tr! { "zh-Hans" => "拖动正侧视角", "zh-Hant" => "拖曳正側視角", "en" => "Orbit Side", "ja" => "側面から回転", "ko" => "측면 시점 회전" },
                                value: draft.scene3d_quad_orbit_dx,
                                min: -120.0,
                                max: 120.0,
                                axis: horizontal,
                                distance: 160.0,
                            ) {
                                Image(
                                    source: app.active_scene3d.quad_view_side_url,
                                    width: 121,
                                    height: 108,
                                    fit: contain,
                                    label: tr! { "zh-Hans" => "正侧视角", "zh-Hant" => "正側視角", "en" => "Side", "ja" => "側面", "ko" => "측면" },
                                )
                            } => app.scene3d_quad_view_orbit("side", draft.scene3d_quad_orbit_dx, 0.0)
                        }
                    }

                    Stack(variant: brush_preview_stage, width: 123) {
                        WheelUp => app.scene3d_quad_view_orbit("top", 0.0, -16.0)
                        WheelDown => app.scene3d_quad_view_orbit("top", 0.0, 16.0)
                        Column(gap: 0) {
                            Row(gap: 0, padding_x: 4, padding_y: 2, align: center) {
                                Button(
                                    id: s3d_qv_top_btn,
                                    label: tr! { "zh-Hans" => "顶视", "zh-Hant" => "頂視", "en" => "Top", "ja" => "上面", "ko" => "상단" },
                                    height: 22,
                                    variant: bare_tab_idle,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "顶视", "zh-Hant" => "頂視", "en" => "Top", "ja" => "上面", "ko" => "상단" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_camera_preset("high_angle")
                                Spacer
                            }
                            Swipe(
                                id: s3d_qv_top_swipe,
                                label: tr! { "zh-Hans" => "拖动顶视视角", "zh-Hant" => "拖曳頂視視角", "en" => "Orbit Top", "ja" => "上面から回転", "ko" => "상단 시점 회전" },
                                value: draft.scene3d_quad_orbit_dx,
                                min: -120.0,
                                max: 120.0,
                                axis: horizontal,
                                distance: 160.0,
                            ) {
                                Image(
                                    source: app.active_scene3d.quad_view_top_url,
                                    width: 121,
                                    height: 108,
                                    fit: contain,
                                    label: tr! { "zh-Hans" => "顶视视角", "zh-Hant" => "頂視視角", "en" => "Top", "ja" => "上面", "ko" => "상단" },
                                )
                            } => app.scene3d_quad_view_orbit("top", draft.scene3d_quad_orbit_dx, 0.0)
                        }
                    }
                }
            }
        }
    }
}

/// 4-tab compact professional 3D workbench docked on the top-right of the canvas.
#[component]
pub fn scene3d_inspector_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: hud_panel, width: 328, height: 536) {
            Column(gap: 0) {
                // 4-tab segmented bar
                Stack(variant: tab_strip) {
                    Row(gap: 3, padding_x: 8, padding_y: 6, align: center) {
                        if draft.scene3d_tab == Scene3dTab::Sculpt {
                            Button(
                                id: s3d_tab_sculpt_on,
                                label: tr! { "zh-Hans" => "造型", "zh-Hant" => "造型", "en" => "Sculpt", "ja" => "造形", "ko" => "조형" },
                                width: fill,
                                height: 26,
                                variant: view_toggle_active,
                            ) {
                                Text(content: tr! { "zh-Hans" => "造型", "zh-Hant" => "造型", "en" => "Sculpt", "ja" => "造形", "ko" => "조형" }, font_size: 12, lines: 1)
                            } => draft.scene3d_tab.set(Scene3dTab::Sculpt)
                        } else {
                            Button(
                                id: s3d_tab_sculpt_off,
                                label: tr! { "zh-Hans" => "造型", "zh-Hant" => "造型", "en" => "Sculpt", "ja" => "造形", "ko" => "조형" },
                                width: fill,
                                height: 26,
                                variant: sharp_micro,
                            ) {
                                Text(content: tr! { "zh-Hans" => "造型", "zh-Hant" => "造型", "en" => "Sculpt", "ja" => "造形", "ko" => "조형" }, font_size: 12, lines: 1)
                            } => draft.scene3d_tab.set(Scene3dTab::Sculpt)
                        }

                        if draft.scene3d_tab == Scene3dTab::Paint {
                            Button(
                                id: s3d_tab_paint_on,
                                label: tr! { "zh-Hans" => "绘面", "zh-Hant" => "繪面", "en" => "Paint", "ja" => "ペイント", "ko" => "페인트" },
                                width: fill,
                                height: 26,
                                variant: view_toggle_active,
                            ) {
                                Text(content: tr! { "zh-Hans" => "绘面", "zh-Hant" => "繪面", "en" => "Paint", "ja" => "ペイント", "ko" => "페인트" }, font_size: 12, lines: 1)
                            } => draft.scene3d_tab.set(Scene3dTab::Paint)
                        } else {
                            Button(
                                id: s3d_tab_paint_off,
                                label: tr! { "zh-Hans" => "绘面", "zh-Hant" => "繪面", "en" => "Paint", "ja" => "ペイント", "ko" => "페인트" },
                                width: fill,
                                height: 26,
                                variant: sharp_micro,
                            ) {
                                Text(content: tr! { "zh-Hans" => "绘面", "zh-Hant" => "繪面", "en" => "Paint", "ja" => "ペイント", "ko" => "페인트" }, font_size: 12, lines: 1)
                            } => draft.scene3d_tab.set(Scene3dTab::Paint)
                        }

                        if draft.scene3d_tab == Scene3dTab::Shading {
                            Button(
                                id: s3d_tab_shading_on,
                                label: tr! { "zh-Hans" => "光影", "zh-Hant" => "光影", "en" => "Shading", "ja" => "照明", "ko" => "조명" },
                                width: fill,
                                height: 26,
                                variant: view_toggle_active,
                            ) {
                                Text(content: tr! { "zh-Hans" => "光影", "zh-Hant" => "光影", "en" => "Shading", "ja" => "照明", "ko" => "조명" }, font_size: 12, lines: 1)
                            } => draft.scene3d_tab.set(Scene3dTab::Shading)
                        } else {
                            Button(
                                id: s3d_tab_shading_off,
                                label: tr! { "zh-Hans" => "光影", "zh-Hant" => "光影", "en" => "Shading", "ja" => "照明", "ko" => "조명" },
                                width: fill,
                                height: 26,
                                variant: sharp_micro,
                            ) {
                                Text(content: tr! { "zh-Hans" => "光影", "zh-Hant" => "光影", "en" => "Shading", "ja" => "照明", "ko" => "조명" }, font_size: 12, lines: 1)
                            } => draft.scene3d_tab.set(Scene3dTab::Shading)
                        }

                        if draft.scene3d_tab == Scene3dTab::Scene {
                            Button(
                                id: s3d_tab_scene_on,
                                label: tr! { "zh-Hans" => "场景", "zh-Hant" => "場景", "en" => "Scene", "ja" => "シーン", "ko" => "씬" },
                                width: fill,
                                height: 26,
                                variant: view_toggle_active,
                            ) {
                                Text(content: tr! { "zh-Hans" => "场景", "zh-Hant" => "場景", "en" => "Scene", "ja" => "シーン", "ko" => "씬" }, font_size: 12, lines: 1)
                            } => draft.scene3d_tab.set(Scene3dTab::Scene)
                        } else {
                            Button(
                                id: s3d_tab_scene_off,
                                label: tr! { "zh-Hans" => "场景", "zh-Hant" => "場景", "en" => "Scene", "ja" => "シーン", "ko" => "씬" },
                                width: fill,
                                height: 26,
                                variant: sharp_micro,
                            ) {
                                Text(content: tr! { "zh-Hans" => "场景", "zh-Hant" => "場景", "en" => "Scene", "ja" => "シーン", "ko" => "씬" }, font_size: 12, lines: 1)
                            } => draft.scene3d_tab.set(Scene3dTab::Scene)
                        }
                    }
                }
                Divider

                if app.active_scene3d.has_model_switcher {
                    Column(gap: 4, padding_x: 10, padding_y: 6) {
                        Text(
                            content: tr! { "zh-Hans" => "模型", "zh-Hant" => "模型", "en" => "Model", "ja" => "モデル", "ko" => "모델" },
                            style: caption,
                            bold: true,
                            lines: 1,
                        )
                        Flow(gap: 4) {
                            ForEach(items: app.active_scene3d.model_options, key: id) |opt| {
                                if opt.active {
                                    Button(
                                        id: s3d_model_opt_on,
                                        label: opt.label,
                                        height: 24,
                                        variant: view_toggle_active,
                                    ) {
                                        Text(content: opt.label, font_size: 11, lines: 1)
                                    } => app.scene3d_switch_plugin_model(opt.asset_rel_path, opt.meta_rel_path)
                                } else {
                                    Button(
                                        id: s3d_model_opt_off,
                                        label: opt.label,
                                        height: 24,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: opt.label, font_size: 11, lines: 1)
                                    } => app.scene3d_switch_plugin_model(opt.asset_rel_path, opt.meta_rel_path)
                                }
                            }
                        }
                    }
                    Divider
                }

                ScrollView(indicators: hidden) {
                    Column(gap: 10, padding_x: 10, padding_y: 8) {
                        match draft.scene3d_tab {
                            Scene3dTab::Sculpt => { scene3d_tab_sculpt(app: app) }
                            Scene3dTab::Paint => { scene3d_tab_paint(app: app) }
                            Scene3dTab::Shading => { scene3d_tab_shading(app: app) }
                            Scene3dTab::Scene => { scene3d_tab_scene(app: app) }
                        }
                    }
                }
            }
        }
    }
}
