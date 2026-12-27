//! 3D Layer V2 contextual HUD, 4-tab sculpting/painting/shading/scene workbench,
//! and synchronized 2x2 All Sides Quad View panel.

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
fn scene3d_missing_asset_bar(app: misarin::Client) -> impl View {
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
fn scene3d_quick_launcher_bar(app: misarin::Client) -> impl View {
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
fn scene3d_quad_view_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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
fn scene3d_inspector_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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

// ============================================================================
// Tab 1: Sculpt & Mix (9-Style Face Mixer + 7-Part Facial Features + Templates)
// ============================================================================

#[component]
fn scene3d_tab_sculpt(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            // 1. Face Mixer 3x3 grid
            Column(gap: 6) {
                Row(gap: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "面型混合", "zh-Hant" => "面型混合", "en" => "Face Mixer", "ja" => "顔ブレンド", "ko" => "얼굴 믹서" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    Switch(
                        id: s3d_mix_limit_sw,
                        label: tr! { "zh-Hans" => "限制混合", "zh-Hant" => "限制混合", "en" => "Limit", "ja" => "制限", "ko" => "제한" },
                        checked: app.active_scene3d.limit_face_mixer,
                        style: checkbox,
                    ) => app.scene3d_set_face_mixer(
                        app.active_scene3d.mix_realistic,
                        app.active_scene3d.mix_manga_soft,
                        app.active_scene3d.mix_manga_hard,
                        app.active_scene3d.mix_anime_soft,
                        app.active_scene3d.mix_anime_hard,
                        app.active_scene3d.mix_toon_soft,
                        app.active_scene3d.mix_tough,
                        app.active_scene3d.mix_chibi,
                        app.active_scene3d.limit_face_mixer,
                        true,
                    )
                    Button(
                        id: s3d_mix_reset,
                        label: tr! { "zh-Hans" => "重置", "zh-Hant" => "重設", "en" => "Reset", "ja" => "初期化", "ko" => "초기화" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "重置", "zh-Hant" => "重設", "en" => "Reset", "ja" => "初期化", "ko" => "초기화" }, font_size: 11, lines: 1)
                    } => app.scene3d_reset_face_mixer()
                }

                // 3x3 Responsive Flow Grid (Basic, Realistic, Manga Soft, Manga Hard, Anime Soft, Anime Hard, Toon, Tough, Chibi)
                Flow(gap: 4) {
                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Button(
                                id: s3d_mix_basic_btn,
                                label: tr! { "zh-Hans" => "基础", "zh-Hant" => "基礎", "en" => "Basic", "ja" => "基本", "ko" => "기본" },
                                width: fill,
                                height: 24,
                                variant: sharp_micro,
                            ) {
                                Text(content: tr! { "zh-Hans" => "基础", "zh-Hant" => "基礎", "en" => "Basic", "ja" => "基本", "ko" => "기본" }, font_size: 11, lines: 1)
                            } => app.scene3d_apply_style_preset("basic")
                            Row(gap: 0, align: center) {
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "基准", "zh-Hant" => "基準", "en" => "Base", "ja" => "基準", "ko" => "기준" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                                Spacer
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_real_btn,
                                    label: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Real", "ja" => "リアル", "ko" => "실사" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Real", "ja" => "リアル", "ko" => "실사" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("realistic")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_realistic },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_real_sl_lim,
                                    label: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Realistic", "ja" => "リアル", "ko" => "실사" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_realistic,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_real_sl_free,
                                    label: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Realistic", "ja" => "リアル", "ko" => "실사" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_realistic,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_ms_btn,
                                    label: tr! { "zh-Hans" => "柔漫", "zh-Hant" => "柔漫", "en" => "Manga S", "ja" => "柔漫画", "ko" => "만화(유)" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "柔漫", "zh-Hant" => "柔漫", "en" => "Manga S", "ja" => "柔漫画", "ko" => "만화(유)" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("manga_soft")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_manga_soft },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_ms_sl_lim,
                                    label: tr! { "zh-Hans" => "柔漫", "zh-Hant" => "柔漫", "en" => "Manga Soft", "ja" => "柔漫画", "ko" => "만화(유)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_manga_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_ms_sl_free,
                                    label: tr! { "zh-Hans" => "柔漫", "zh-Hant" => "柔漫", "en" => "Manga Soft", "ja" => "柔漫画", "ko" => "만화(유)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_manga_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_mh_btn,
                                    label: tr! { "zh-Hans" => "硬漫", "zh-Hant" => "硬漫", "en" => "Manga H", "ja" => "硬漫画", "ko" => "만화(강)" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "硬漫", "zh-Hant" => "硬漫", "en" => "Manga H", "ja" => "硬漫画", "ko" => "만화(강)" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("manga_hard")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_manga_hard },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_mh_sl_lim,
                                    label: tr! { "zh-Hans" => "硬漫", "zh-Hant" => "硬漫", "en" => "Manga Hard", "ja" => "硬漫画", "ko" => "만화(강)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_manga_hard,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_mh_sl_free,
                                    label: tr! { "zh-Hans" => "硬漫", "zh-Hant" => "硬漫", "en" => "Manga Hard", "ja" => "硬漫画", "ko" => "만화(강)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_manga_hard,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_as_btn,
                                    label: tr! { "zh-Hans" => "柔动", "zh-Hant" => "柔動", "en" => "Anime S", "ja" => "柔アニメ", "ko" => "애니(유)" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "柔动", "zh-Hant" => "柔動", "en" => "Anime S", "ja" => "柔アニメ", "ko" => "애니(유)" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("anime_soft")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_anime_soft },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_as_sl_lim,
                                    label: tr! { "zh-Hans" => "柔动", "zh-Hant" => "柔動", "en" => "Anime Soft", "ja" => "柔アニメ", "ko" => "애니(유)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_anime_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_as_sl_free,
                                    label: tr! { "zh-Hans" => "柔动", "zh-Hant" => "柔動", "en" => "Anime Soft", "ja" => "柔アニメ", "ko" => "애니(유)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_anime_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_ah_btn,
                                    label: tr! { "zh-Hans" => "硬动", "zh-Hant" => "硬動", "en" => "Anime H", "ja" => "硬アニメ", "ko" => "애니(강)" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "硬动", "zh-Hant" => "硬動", "en" => "Anime H", "ja" => "硬アニメ", "ko" => "애니(강)" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("anime_hard")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_anime_hard },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_ah_sl_lim,
                                    label: tr! { "zh-Hans" => "硬动", "zh-Hant" => "硬動", "en" => "Anime Hard", "ja" => "硬アニメ", "ko" => "애니(강)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_anime_hard,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_ah_sl_free,
                                    label: tr! { "zh-Hans" => "硬动", "zh-Hant" => "硬動", "en" => "Anime Hard", "ja" => "硬アニメ", "ko" => "애니(강)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_anime_hard,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_ts_btn,
                                    label: tr! { "zh-Hans" => "卡通", "zh-Hant" => "卡通", "en" => "Toon", "ja" => "トゥーン", "ko" => "카툰" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "卡通", "zh-Hant" => "卡通", "en" => "Toon", "ja" => "トゥーン", "ko" => "카툰" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("toon_soft")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_toon_soft },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_ts_sl_lim,
                                    label: tr! { "zh-Hans" => "卡通", "zh-Hant" => "卡通", "en" => "Toon", "ja" => "トゥーン", "ko" => "카툰" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_toon_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_ts_sl_free,
                                    label: tr! { "zh-Hans" => "卡通", "zh-Hant" => "卡通", "en" => "Toon", "ja" => "トゥーン", "ko" => "카툰" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_toon_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_tg_btn,
                                    label: tr! { "zh-Hans" => "硬派", "zh-Hant" => "硬派", "en" => "Tough", "ja" => "劇画", "ko" => "터프" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "硬派", "zh-Hant" => "硬派", "en" => "Tough", "ja" => "劇画", "ko" => "터프" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("tough")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_tough },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_tg_sl_lim,
                                    label: tr! { "zh-Hans" => "硬派", "zh-Hant" => "硬派", "en" => "Tough", "ja" => "劇画", "ko" => "터프" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_tough,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_tg_sl_free,
                                    label: tr! { "zh-Hans" => "硬派", "zh-Hant" => "硬派", "en" => "Tough", "ja" => "劇画", "ko" => "터프" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_tough,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_cb_btn,
                                    label: tr! { "zh-Hans" => "Q版", "zh-Hant" => "Q版", "en" => "Chibi", "ja" => "ちび", "ko" => "SD" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "Q版", "zh-Hant" => "Q版", "en" => "Chibi", "ja" => "ちび", "ko" => "SD" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("chibi")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_chibi },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_cb_sl_lim,
                                    label: tr! { "zh-Hans" => "Q版", "zh-Hant" => "Q版", "en" => "Chibi", "ja" => "ちび", "ko" => "SD" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_chibi,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_cb_sl_free,
                                    label: tr! { "zh-Hans" => "Q版", "zh-Hant" => "Q版", "en" => "Chibi", "ja" => "ちび", "ko" => "SD" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_chibi,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }
                }
            }

            Divider

            // 2. 7-Part Facial Features & Head Direction
            scene3d_facial_features_section(app: app)

            Divider

            // 3. Character Template Library
            Column(gap: 6) {
                Row(gap: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "角色模板", "zh-Hant" => "角色範本", "en" => "Templates", "ja" => "テンプレート", "ko" => "템플릿" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    Button(
                        id: s3d_tpl_refresh,
                        label: tr! { "zh-Hans" => "刷新", "zh-Hant" => "重新整理", "en" => "Reload", "ja" => "更新", "ko" => "새로고침" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "刷新", "zh-Hant" => "重新整理", "en" => "Reload", "ja" => "更新", "ko" => "새로고침" }, font_size: 11, lines: 1)
                    } => app.scene3d_list_templates()
                }

                Row(gap: 4, align: center) {
                    TextInput(
                        id: s3d_tpl_name_in,
                        label: tr! { "zh-Hans" => "模板名称", "zh-Hant" => "範本名稱", "en" => "Template Name", "ja" => "テンプレート名", "ko" => "템플릿 이름" },
                        label_hidden: true,
                        value: draft.scene3d_template_name,
                        prompt: tr! { "zh-Hans" => "模板名称", "zh-Hant" => "範本名稱", "en" => "Template name", "ja" => "テンプレート名", "ko" => "템플릿 이름" },
                    )
                    Button(
                        id: s3d_tpl_save,
                        label: tr! { "zh-Hans" => "存为模板", "zh-Hant" => "存為範本", "en" => "Save", "ja" => "保存", "ko" => "저장" },
                        height: 24,
                        variant: sharp_btn,
                    ) {
                        Text(content: tr! { "zh-Hans" => "存为模板", "zh-Hant" => "存為範本", "en" => "Save", "ja" => "保存", "ko" => "저장" }, font_size: 11, lines: 1)
                    } => app.scene3d_save_template(draft.scene3d_template_name)
                }

                Column(gap: 3) {
                    ForEach(items: app.active_scene3d.templates, key: id) |tpl| {
                        Stack(variant: layer_row) {
                            Row(gap: 6, padding_x: 6, padding_y: 4, align: center) {
                                Image(
                                    source: tpl.thumb_url,
                                    width: 28,
                                    height: 28,
                                    fit: cover,
                                    label: tpl.name,
                                )
                                Text(
                                    content: tpl.name,
                                    style: caption,
                                    lines: 1,
                                )
                                Spacer
                                Button(
                                    id: s3d_tpl_apply,
                                    label: tr! { "zh-Hans" => "应用", "zh-Hant" => "套用", "en" => "Apply", "ja" => "適用", "ko" => "적용" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "应用", "zh-Hant" => "套用", "en" => "Apply", "ja" => "適用", "ko" => "적용" }, font_size: 11, lines: 1)
                                } => app.scene3d_load_template(tpl.id, false)
                                Button(
                                    id: s3d_tpl_new,
                                    label: tr! { "zh-Hans" => "新层", "zh-Hant" => "新層", "en" => "New", "ja" => "新層", "ko" => "새층" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "新层", "zh-Hant" => "新層", "en" => "New", "ja" => "新層", "ko" => "새층" }, font_size: 11, lines: 1)
                                } => app.scene3d_load_template(tpl.id, true)
                                IconButton(
                                    id: s3d_tpl_del,
                                    icon: "assets/icons/trash.svg",
                                    font_size: 11,
                                    height: 20,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                ) => app.scene3d_delete_template(tpl.id)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 7-part facial feature + head/neck direction editor inside the Sculpt tab.
#[component]
fn scene3d_facial_features_section(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            Row(gap: 4, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "五官与头颈", "zh-Hant" => "五官與頭頸", "en" => "Features", "ja" => "パーツ調整", "ko" => "이목구비" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Button(
                    id: s3d_feat_reset_part,
                    label: tr! { "zh-Hans" => "重置部位", "zh-Hant" => "重設部位", "en" => "Reset Part", "ja" => "部位初期化", "ko" => "부위 초기화" },
                    height: 22,
                    variant: sharp_micro,
                ) {
                    Text(content: tr! { "zh-Hans" => "重置部位", "zh-Hant" => "重設部位", "en" => "Reset Part", "ja" => "部位初期化", "ko" => "부위 초기화" }, font_size: 11, lines: 1)
                } => app.scene3d_reset_facial_feature(
                    app.active_scene3d.selected_feature_part,
                    app.active_scene3d.selected_feature_side,
                )
                Button(
                    id: s3d_feat_reset_all,
                    label: tr! { "zh-Hans" => "全部重置", "zh-Hant" => "全部重設", "en" => "Reset All", "ja" => "全初期化", "ko" => "전체 초기화" },
                    height: 22,
                    variant: sharp_micro,
                ) {
                    Text(content: tr! { "zh-Hans" => "全部重置", "zh-Hant" => "全部重設", "en" => "Reset All", "ja" => "全初期化", "ko" => "전체 초기화" }, font_size: 11, lines: 1)
                } => app.scene3d_reset_facial_feature("all", "both")
            }

            // 2x4 part selector grid
            Row(gap: 3) {
                if app.active_scene3d.selected_feature_part == "head" || app.active_scene3d.selected_feature_part == "" {
                    Button(id: s3d_pt_head_on, label: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("head", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_head_off, label: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("head", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "direction" {
                    Button(id: s3d_pt_dir_on, label: tr! { "zh-Hans" => "朝向", "zh-Hant" => "朝向", "en" => "Dir", "ja" => "向き", "ko" => "방향" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "朝向", "zh-Hant" => "朝向", "en" => "Dir", "ja" => "向き", "ko" => "방향" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("direction", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_dir_off, label: tr! { "zh-Hans" => "朝向", "zh-Hant" => "朝向", "en" => "Dir", "ja" => "向き", "ko" => "방향" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "朝向", "zh-Hant" => "朝向", "en" => "Dir", "ja" => "向き", "ko" => "방향" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("direction", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "eyebrows" {
                    Button(id: s3d_pt_brow_on, label: tr! { "zh-Hans" => "眉毛", "zh-Hant" => "眉毛", "en" => "Brows", "ja" => "眉", "ko" => "눈썹" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "眉毛", "zh-Hant" => "眉毛", "en" => "Brows", "ja" => "眉", "ko" => "눈썹" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("eyebrows", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_brow_off, label: tr! { "zh-Hans" => "眉毛", "zh-Hant" => "眉毛", "en" => "Brows", "ja" => "眉", "ko" => "눈썹" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "眉毛", "zh-Hant" => "眉毛", "en" => "Brows", "ja" => "眉", "ko" => "눈썹" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("eyebrows", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "eyes" {
                    Button(id: s3d_pt_eyes_on, label: tr! { "zh-Hans" => "眼睛", "zh-Hant" => "眼睛", "en" => "Eyes", "ja" => "目", "ko" => "눈" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "眼睛", "zh-Hant" => "眼睛", "en" => "Eyes", "ja" => "目", "ko" => "눈" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("eyes", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_eyes_off, label: tr! { "zh-Hans" => "眼睛", "zh-Hant" => "眼睛", "en" => "Eyes", "ja" => "目", "ko" => "눈" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "眼睛", "zh-Hant" => "眼睛", "en" => "Eyes", "ja" => "目", "ko" => "눈" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("eyes", app.active_scene3d.selected_feature_side)
                }
            }
            Row(gap: 3) {
                if app.active_scene3d.selected_feature_part == "nose" {
                    Button(id: s3d_pt_nose_on, label: tr! { "zh-Hans" => "鼻子", "zh-Hant" => "鼻子", "en" => "Nose", "ja" => "鼻", "ko" => "코" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "鼻子", "zh-Hant" => "鼻子", "en" => "Nose", "ja" => "鼻", "ko" => "코" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("nose", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_nose_off, label: tr! { "zh-Hans" => "鼻子", "zh-Hant" => "鼻子", "en" => "Nose", "ja" => "鼻", "ko" => "코" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "鼻子", "zh-Hant" => "鼻子", "en" => "Nose", "ja" => "鼻", "ko" => "코" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("nose", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "mouth" {
                    Button(id: s3d_pt_mouth_on, label: tr! { "zh-Hans" => "嘴巴", "zh-Hant" => "嘴巴", "en" => "Mouth", "ja" => "口", "ko" => "입" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "嘴巴", "zh-Hant" => "嘴巴", "en" => "Mouth", "ja" => "口", "ko" => "입" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("mouth", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_mouth_off, label: tr! { "zh-Hans" => "嘴巴", "zh-Hant" => "嘴巴", "en" => "Mouth", "ja" => "口", "ko" => "입" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "嘴巴", "zh-Hant" => "嘴巴", "en" => "Mouth", "ja" => "口", "ko" => "입" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("mouth", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "ears" {
                    Button(id: s3d_pt_ears_on, label: tr! { "zh-Hans" => "耳朵", "zh-Hant" => "耳朵", "en" => "Ears", "ja" => "耳", "ko" => "귀" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "耳朵", "zh-Hant" => "耳朵", "en" => "Ears", "ja" => "耳", "ko" => "귀" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("ears", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_ears_off, label: tr! { "zh-Hans" => "耳朵", "zh-Hant" => "耳朵", "en" => "Ears", "ja" => "耳", "ko" => "귀" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "耳朵", "zh-Hant" => "耳朵", "en" => "Ears", "ja" => "耳", "ko" => "귀" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("ears", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "neck" {
                    Button(id: s3d_pt_neck_on, label: tr! { "zh-Hans" => "脖子", "zh-Hant" => "脖子", "en" => "Neck", "ja" => "首", "ko" => "목" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "脖子", "zh-Hant" => "脖子", "en" => "Neck", "ja" => "首", "ko" => "목" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("neck", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_neck_off, label: tr! { "zh-Hans" => "脖子", "zh-Hant" => "脖子", "en" => "Neck", "ja" => "首", "ko" => "목" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "脖子", "zh-Hant" => "脖子", "en" => "Neck", "ja" => "首", "ko" => "목" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("neck", app.active_scene3d.selected_feature_side)
                }
            }

            // Side toggle for paired parts (eyebrows / eyes / ears)
            if app.active_scene3d.selected_feature_part == "eyebrows"
                || app.active_scene3d.selected_feature_part == "eyes"
                || app.active_scene3d.selected_feature_part == "ears"
            {
                Stack(variant: view_group_frame) {
                    Row(gap: 0, align: center) {
                        if app.active_scene3d.selected_feature_side == "both" || app.active_scene3d.selected_feature_side == "" {
                            Button(id: s3d_side_both_on, label: tr! { "zh-Hans" => "双侧", "zh-Hant" => "雙側", "en" => "Both", "ja" => "両側", "ko" => "양쪽" }, width: fill, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "双侧", "zh-Hant" => "雙側", "en" => "Both", "ja" => "両側", "ko" => "양쪽" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "both")
                        } else {
                            Button(id: s3d_side_both_off, label: tr! { "zh-Hans" => "双侧", "zh-Hant" => "雙側", "en" => "Both", "ja" => "両側", "ko" => "양쪽" }, width: fill, height: 22, variant: view_toggle_idle) { Text(content: tr! { "zh-Hans" => "双侧", "zh-Hant" => "雙側", "en" => "Both", "ja" => "両側", "ko" => "양쪽" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "both")
                        }
                        if app.active_scene3d.selected_feature_side == "left" {
                            Button(id: s3d_side_l_on, label: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, width: fill, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "left")
                        } else {
                            Button(id: s3d_side_l_off, label: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, width: fill, height: 22, variant: view_toggle_idle) { Text(content: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "left")
                        }
                        if app.active_scene3d.selected_feature_side == "right" {
                            Button(id: s3d_side_r_on, label: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, width: fill, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "right")
                        } else {
                            Button(id: s3d_side_r_off, label: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, width: fill, height: 22, variant: view_toggle_idle) { Text(content: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "right")
                        }
                    }
                }
            }

            // Per-part parameter sliders
            if app.active_scene3d.selected_feature_part == "direction" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "俯仰", "zh-Hant" => "俯仰", "en" => "Tilt", "ja" => "上下", "ko" => "상하" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.head_dir_tilt_deg }, style: code, lines: 1)
                    }
                    Slider(
                        id: s3d_dir_tilt_sl,
                        label: tr! { "zh-Hans" => "俯仰", "zh-Hant" => "俯仰", "en" => "Tilt", "ja" => "上下", "ko" => "상하" },
                        label_hidden: true,
                        current: app.active_scene3d.head_dir_tilt_deg,
                        continuous: true,
                        min: -45.0,
                        max: 45.0,
                        step: 1.0,
                    ) => app.scene3d_set_head_direction(app.active_scene3d.head_dir_tilt_deg, app.active_scene3d.head_dir_angle_deg, app.active_scene3d.head_dir_side_tilt_deg, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "转向", "zh-Hant" => "轉向", "en" => "Turn", "ja" => "左右", "ko" => "좌우" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.head_dir_angle_deg }, style: code, lines: 1)
                    }
                    Slider(
                        id: s3d_dir_yaw_sl,
                        label: tr! { "zh-Hans" => "转向", "zh-Hant" => "轉向", "en" => "Turn", "ja" => "左右", "ko" => "좌우" },
                        label_hidden: true,
                        current: app.active_scene3d.head_dir_angle_deg,
                        continuous: true,
                        min: -70.0,
                        max: 70.0,
                        step: 1.0,
                    ) => app.scene3d_set_head_direction(app.active_scene3d.head_dir_tilt_deg, app.active_scene3d.head_dir_angle_deg, app.active_scene3d.head_dir_side_tilt_deg, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "歪头", "zh-Hant" => "歪頭", "en" => "Roll", "ja" => "傾き", "ko" => "기울기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.head_dir_side_tilt_deg }, style: code, lines: 1)
                    }
                    Slider(
                        id: s3d_dir_roll_sl,
                        label: tr! { "zh-Hans" => "歪头", "zh-Hant" => "歪頭", "en" => "Roll", "ja" => "傾き", "ko" => "기울기" },
                        label_hidden: true,
                        current: app.active_scene3d.head_dir_side_tilt_deg,
                        continuous: true,
                        min: -40.0,
                        max: 40.0,
                        step: 1.0,
                    ) => app.scene3d_set_head_direction(app.active_scene3d.head_dir_tilt_deg, app.active_scene3d.head_dir_angle_deg, app.active_scene3d.head_dir_side_tilt_deg, true)
                }
            } else if app.active_scene3d.selected_feature_part == "eyebrows" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v0, label: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "pos_y", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v1, label: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "pos_x", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "深度", "zh-Hant" => "深度", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v2, label: tr! { "zh-Hans" => "深度", "zh-Hant" => "深度", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "pos_z", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v3, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "size", app.active_scene3d.feat_v3, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v4 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v4, label: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, label_hidden: true, current: app.active_scene3d.feat_v4, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "angle", app.active_scene3d.feat_v4, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "弯度", "zh-Hant" => "彎度", "en" => "Curve", "ja" => "カーブ", "ko" => "곡률" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v5 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v5, label: tr! { "zh-Hans" => "弯度", "zh-Hant" => "彎度", "en" => "Curve", "ja" => "カーブ", "ko" => "곡률" }, label_hidden: true, current: app.active_scene3d.feat_v5, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "curve", app.active_scene3d.feat_v5, true)
                }
            } else if app.active_scene3d.selected_feature_part == "eyes" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v0, label: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "pos_y", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "眼距", "zh-Hant" => "眼距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v1, label: tr! { "zh-Hans" => "眼距", "zh-Hant" => "眼距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "pos_x", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "深度", "zh-Hant" => "深度", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v2, label: tr! { "zh-Hans" => "深度", "zh-Hant" => "深度", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "pos_z", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v3, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "size", app.active_scene3d.feat_v3, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v4 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v4, label: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, label_hidden: true, current: app.active_scene3d.feat_v4, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "angle", app.active_scene3d.feat_v4, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "睁合", "zh-Hant" => "睜合", "en" => "Open", "ja" => "開閉", "ko" => "개폐" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v5 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v5, label: tr! { "zh-Hans" => "睁合", "zh-Hant" => "睜合", "en" => "Open", "ja" => "開閉", "ko" => "개폐" }, label_hidden: true, current: app.active_scene3d.feat_v5, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "openness", app.active_scene3d.feat_v5, true)
                }
            } else if app.active_scene3d.selected_feature_part == "nose" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ns_v0, label: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("nose", "both", "pos_y", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ns_v1, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("nose", "both", "size", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "鼻梁", "zh-Hant" => "鼻樑", "en" => "Bridge", "ja" => "鼻筋", "ko" => "콧대" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ns_v2, label: tr! { "zh-Hans" => "鼻梁", "zh-Hant" => "鼻樑", "en" => "Bridge", "ja" => "鼻筋", "ko" => "콧대" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("nose", "both", "bridge_height", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "鼻翼", "zh-Hant" => "鼻翼", "en" => "Width", "ja" => "幅", "ko" => "너비" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ns_v3, label: tr! { "zh-Hans" => "鼻翼", "zh-Hant" => "鼻翼", "en" => "Width", "ja" => "幅", "ko" => "너비" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("nose", "both", "width", app.active_scene3d.feat_v3, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "鼻尖", "zh-Hant" => "鼻尖", "en" => "Tip", "ja" => "鼻先", "ko" => "코끝" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v4 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ns_v4, label: tr! { "zh-Hans" => "鼻尖", "zh-Hant" => "鼻尖", "en" => "Tip", "ja" => "鼻先", "ko" => "코끝" }, label_hidden: true, current: app.active_scene3d.feat_v4, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("nose", "both", "tip_angle", app.active_scene3d.feat_v4, true)
                }
            } else if app.active_scene3d.selected_feature_part == "mouth" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_mo_v0, label: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("mouth", "both", "pos_y", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "宽度", "zh-Hant" => "寬度", "en" => "Width", "ja" => "幅", "ko" => "너비" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_mo_v1, label: tr! { "zh-Hans" => "宽度", "zh-Hant" => "寬度", "en" => "Width", "ja" => "幅", "ko" => "너비" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("mouth", "both", "width", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "唇厚", "zh-Hant" => "唇厚", "en" => "Lips", "ja" => "厚み", "ko" => "두께" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_mo_v2, label: tr! { "zh-Hans" => "唇厚", "zh-Hant" => "唇厚", "en" => "Lips", "ja" => "厚み", "ko" => "두께" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("mouth", "both", "lip_thickness", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "前后", "zh-Hant" => "前後", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_mo_v3, label: tr! { "zh-Hans" => "前后", "zh-Hant" => "前後", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("mouth", "both", "depth", app.active_scene3d.feat_v3, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "嘴角", "zh-Hant" => "嘴角", "en" => "Corners", "ja" => "口角", "ko" => "입꼬리" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v4 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_mo_v4, label: tr! { "zh-Hans" => "嘴角", "zh-Hant" => "嘴角", "en" => "Corners", "ja" => "口角", "ko" => "입꼬리" }, label_hidden: true, current: app.active_scene3d.feat_v4, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("mouth", "both", "corner_angle", app.active_scene3d.feat_v4, true)
                }
            } else if app.active_scene3d.selected_feature_part == "ears" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ea_v0, label: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("ears", app.active_scene3d.selected_feature_side, "pos_y", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ea_v1, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("ears", app.active_scene3d.selected_feature_side, "size", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ea_v2, label: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("ears", app.active_scene3d.selected_feature_side, "angle", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "张开", "zh-Hant" => "張開", "en" => "Flare", "ja" => "開き", "ko" => "벌어짐" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ea_v3, label: tr! { "zh-Hans" => "张开", "zh-Hant" => "張開", "en" => "Flare", "ja" => "開き", "ko" => "벌어짐" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("ears", app.active_scene3d.selected_feature_side, "flare", app.active_scene3d.feat_v3, true)
                }
            } else if app.active_scene3d.selected_feature_part == "neck" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "粗细", "zh-Hant" => "粗細", "en" => "Width", "ja" => "太さ", "ko" => "굵기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_nk_v0, label: tr! { "zh-Hans" => "粗细", "zh-Hant" => "粗細", "en" => "Width", "ja" => "太さ", "ko" => "굵기" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("neck", "both", "thickness", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "长度", "zh-Hant" => "長度", "en" => "Length", "ja" => "長さ", "ko" => "길이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_nk_v1, label: tr! { "zh-Hans" => "长度", "zh-Hant" => "長度", "en" => "Length", "ja" => "長さ", "ko" => "길이" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("neck", "both", "length", app.active_scene3d.feat_v1, true)
                }
            } else {
                // Head shape + XYZ non-uniform scale
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "颅顶", "zh-Hant" => "顱頂", "en" => "Crown", "ja" => "頭頂", "ko" => "정수리" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v0, label: tr! { "zh-Hans" => "颅顶", "zh-Hant" => "顱頂", "en" => "Crown", "ja" => "頭頂", "ko" => "정수리" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "crown_height", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "头宽", "zh-Hant" => "頭寬", "en" => "Width", "ja" => "頭幅", "ko" => "머리 너비" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v1, label: tr! { "zh-Hans" => "头宽", "zh-Hant" => "頭寬", "en" => "Width", "ja" => "頭幅", "ko" => "머리 너비" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "head_width", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "头深", "zh-Hant" => "頭深", "en" => "Depth", "ja" => "奥行", "ko" => "깊이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v2, label: tr! { "zh-Hans" => "头深", "zh-Hant" => "頭深", "en" => "Depth", "ja" => "奥行", "ko" => "깊이" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "head_depth", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "下颌", "zh-Hant" => "下頜", "en" => "Jaw", "ja" => "顎幅", "ko" => "턱 너비" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v3, label: tr! { "zh-Hans" => "下颌", "zh-Hant" => "下頜", "en" => "Jaw", "ja" => "顎幅", "ko" => "턱 너비" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "jaw_width", app.active_scene3d.feat_v3, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "下巴", "zh-Hant" => "下巴", "en" => "Chin", "ja" => "顎先", "ko" => "턱 길이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v4 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v4, label: tr! { "zh-Hans" => "下巴", "zh-Hant" => "下巴", "en" => "Chin", "ja" => "顎先", "ko" => "턱 길이" }, label_hidden: true, current: app.active_scene3d.feat_v4, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "chin_length", app.active_scene3d.feat_v4, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "脸颊", "zh-Hant" => "臉頰", "en" => "Cheek", "ja" => "頬", "ko" => "볼" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v5 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v5, label: tr! { "zh-Hans" => "脸颊", "zh-Hant" => "臉頰", "en" => "Cheek", "ja" => "頬", "ko" => "볼" }, label_hidden: true, current: app.active_scene3d.feat_v5, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "cheek_fullness", app.active_scene3d.feat_v5, true)

                    // Non-uniform XYZ scale
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "缩放 X", "zh-Hant" => "縮放 X", "en" => "Scale X", "ja" => "拡大 X", "ko" => "크기 X" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.head_scale_x }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_sx, label: tr! { "zh-Hans" => "缩放 X", "zh-Hant" => "縮放 X", "en" => "Scale X", "ja" => "拡大 X", "ko" => "크기 X" }, label_hidden: true, current: app.active_scene3d.head_scale_x, continuous: true, min: 0.4, max: 2.2, step: 0.02)
                        => app.scene3d_set_head_scale_xyz(app.active_scene3d.head_scale_x, app.active_scene3d.head_scale_y, app.active_scene3d.head_scale_z, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "缩放 Y", "zh-Hant" => "縮放 Y", "en" => "Scale Y", "ja" => "拡大 Y", "ko" => "크기 Y" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.head_scale_y }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_sy, label: tr! { "zh-Hans" => "缩放 Y", "zh-Hant" => "縮放 Y", "en" => "Scale Y", "ja" => "拡大 Y", "ko" => "크기 Y" }, label_hidden: true, current: app.active_scene3d.head_scale_y, continuous: true, min: 0.4, max: 2.2, step: 0.02)
                        => app.scene3d_set_head_scale_xyz(app.active_scene3d.head_scale_x, app.active_scene3d.head_scale_y, app.active_scene3d.head_scale_z, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "缩放 Z", "zh-Hant" => "縮放 Z", "en" => "Scale Z", "ja" => "拡大 Z", "ko" => "크기 Z" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.head_scale_z }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_sz, label: tr! { "zh-Hans" => "缩放 Z", "zh-Hant" => "縮放 Z", "en" => "Scale Z", "ja" => "拡大 Z", "ko" => "크기 Z" }, label_hidden: true, current: app.active_scene3d.head_scale_z, continuous: true, min: 0.4, max: 2.2, step: 0.02)
                        => app.scene3d_set_head_scale_xyz(app.active_scene3d.head_scale_x, app.active_scene3d.head_scale_y, app.active_scene3d.head_scale_z, true)
                }
            }
        }
    }
}

// ============================================================================
// Tab 2: Paint & Guides (Symmetry + Paint Sublayers w/ Base Lock + Guides)
// ============================================================================

#[component]
fn scene3d_tab_paint(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            // Symmetry toggle
            Switch(
                id: s3d_paint_sym_sw,
                label: tr! { "zh-Hans" => "左右对称", "zh-Hant" => "左右對稱", "en" => "X Symmetry", "ja" => "左右対称", "ko" => "좌우 대칭" },
                checked: app.active_scene3d.symmetry_x,
                style: checkbox,
            ) => app.scene3d_set_symmetry_x(app.active_scene3d.symmetry_x)

            Divider

            // UV Paint Sublayers with base-locked badge & lock button
            Column(gap: 6) {
                Row(gap: 4, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "自绘子层", "zh-Hant" => "自繪子層", "en" => "Paint Sublayers", "ja" => "ペイント層", "ko" => "페인트 레이어" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    Button(
                        id: s3d_sub_add,
                        label: tr! { "zh-Hans" => "新建", "zh-Hant" => "新建", "en" => "New", "ja" => "新規", "ko" => "새로 만들기" },
                        height: 24,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "新建", "zh-Hant" => "新建", "en" => "New", "ja" => "新規", "ko" => "새로 만들기" }, font_size: 11, lines: 1)
                    } => app.scene3d_add_paint_sublayer("")
                    Button(
                        id: s3d_sub_import_png,
                        label: tr! { "zh-Hans" => "导入 PNG…", "zh-Hant" => "匯入 PNG…", "en" => "Import…", "ja" => "PNG読込…", "ko" => "가져오기…" },
                        height: 24,
                        pick: draft.scene3d_sublayer_png_file,
                        files: ".png picture",
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "导入 PNG…", "zh-Hant" => "匯入 PNG…", "en" => "Import…", "ja" => "PNG読込…", "ko" => "가져오기…" }, font_size: 11, lines: 1)
                    } => draft.scene3d_sublayer_png_pick_trigger.add(1)
                }

                Column(gap: 3) {
                    ForEach(items: app.active_scene3d.paint_layers, key: id) |sub| {
                        if sub.is_active {
                            Stack(variant: layer_row_active) {
                                Column(gap: 3, padding_x: 6, padding_y: 4) {
                                    Row(gap: 4, align: center) {
                                        if sub.visible {
                                            IconButton(
                                                id: s3d_sub_vis_on_a,
                                                icon: "assets/icons/eye.svg",
                                                font_size: 12,
                                                height: 22,
                                                prominence: plain,
                                                variant: sharp_tool,
                                                label: tr! { "zh-Hans" => "隐藏", "zh-Hant" => "隱藏", "en" => "Hide", "ja" => "非表示", "ko" => "숨기기" },
                                            ) => app.scene3d_toggle_paint_sublayer_visible(sub.id)
                                        } else {
                                            IconButton(
                                                id: s3d_sub_vis_off_a,
                                                icon: "assets/icons/eye_off.svg",
                                                font_size: 12,
                                                height: 22,
                                                prominence: plain,
                                                variant: layer_vis_off,
                                                label: tr! { "zh-Hans" => "显示", "zh-Hant" => "顯示", "en" => "Show", "ja" => "表示", "ko" => "표시" },
                                            ) => app.scene3d_toggle_paint_sublayer_visible(sub.id)
                                        }
                                        Button(
                                            id: s3d_sub_sel_a,
                                            label: sub.name,
                                            height: 24,
                                            variant: layer_name_active,
                                        ) {
                                            Text(content: sub.name, font_size: 11, lines: 1)
                                        } => app.scene3d_select_paint_sublayer(sub.id)
                                        if sub.base_locked {
                                            Stack(variant: sharp_tag_warning) {
                                                Row(padding_x: 4, padding_y: 1, align: center) {
                                                    Text(
                                                        content: tr! { "zh-Hans" => "底绘", "zh-Hant" => "底繪", "en" => "Base", "ja" => "下絵", "ko" => "밑그림" },
                                                        style: caption2,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        }
                                        Spacer
                                        if sub.locked {
                                            IconButton(
                                                id: s3d_sub_lock_on_a,
                                                icon: "assets/icons/lock.svg",
                                                font_size: 11,
                                                height: 22,
                                                variant: sharp_tool_active,
                                                label: tr! { "zh-Hans" => "解锁", "zh-Hant" => "解鎖", "en" => "Unlock", "ja" => "ロック解除", "ko" => "잠금 해제" },
                                            ) => app.scene3d_set_paint_sublayer_locked(sub.id, false)
                                        } else {
                                            IconButton(
                                                id: s3d_sub_lock_off_a,
                                                icon: "assets/icons/lock.svg",
                                                font_size: 11,
                                                height: 22,
                                                prominence: plain,
                                                variant: sharp_tool,
                                                label: tr! { "zh-Hans" => "锁定", "zh-Hant" => "鎖定", "en" => "Lock", "ja" => "ロック", "ko" => "잠금" },
                                            ) => app.scene3d_set_paint_sublayer_locked(sub.id, true)
                                        }
                                        Text(
                                            content: tr! { "zh-Hans" => "{p}%", "zh-Hant" => "{p}%", "en" => "{p}%", "ja" => "{p}%", "ko" => "{p}%"; p: sub.opacity_pct },
                                            style: code,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        IconButton(
                                            id: s3d_sub_clear_a,
                                            icon: "assets/icons/layer_clear.svg",
                                            font_size: 12,
                                            height: 22,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "清空", "zh-Hant" => "清空", "en" => "Clear", "ja" => "消去", "ko" => "지우기" },
                                        ) => app.scene3d_clear_paint_sublayer(sub.id)
                                        Button(
                                            id: s3d_sub_exp_a,
                                            label: tr! { "zh-Hans" => "导出", "zh-Hant" => "匯出", "en" => "PNG", "ja" => "書出", "ko" => "PNG" },
                                            height: 22,
                                            save: draft.scene3d_export_sublayer_png_path,
                                            suggested_name: tr! { "zh-Hans" => "paint_sublayer.png", "zh-Hant" => "paint_sublayer.png", "en" => "paint_sublayer.png", "ja" => "paint_sublayer.png", "ko" => "paint_sublayer.png" },
                                            variant: sharp_micro,
                                        ) {
                                            Text(content: tr! { "zh-Hans" => "导出", "zh-Hant" => "匯出", "en" => "PNG", "ja" => "書出", "ko" => "PNG" }, font_size: 11, lines: 1)
                                        } => app.scene3d_export_paint_sublayer_png(sub.id, draft.scene3d_export_sublayer_png_path)
                                        IconButton(
                                            id: s3d_sub_del_a,
                                            icon: "assets/icons/trash.svg",
                                            font_size: 12,
                                            height: 22,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                        ) => app.scene3d_delete_paint_sublayer(sub.id)
                                    }
                                    Slider(
                                        id: s3d_sub_op_sl_a,
                                        label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" },
                                        label_hidden: true,
                                        current: sub.opacity,
                                        continuous: true,
                                        min: 0.0,
                                        max: 1.0,
                                        step: 0.02,
                                    ) => app.scene3d_set_paint_sublayer_opacity(sub.id, sub.opacity)
                                }
                            }
                        } else {
                            Stack(variant: layer_row) {
                                Row(gap: 4, padding_x: 6, padding_y: 3, align: center) {
                                    if sub.visible {
                                        IconButton(
                                            id: s3d_sub_vis_on_i,
                                            icon: "assets/icons/eye.svg",
                                            font_size: 12,
                                            height: 22,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "隐藏", "zh-Hant" => "隱藏", "en" => "Hide", "ja" => "非表示", "ko" => "숨기기" },
                                        ) => app.scene3d_toggle_paint_sublayer_visible(sub.id)
                                    } else {
                                        IconButton(
                                            id: s3d_sub_vis_off_i,
                                            icon: "assets/icons/eye_off.svg",
                                            font_size: 12,
                                            height: 22,
                                            prominence: plain,
                                            variant: layer_vis_off,
                                            label: tr! { "zh-Hans" => "显示", "zh-Hant" => "顯示", "en" => "Show", "ja" => "表示", "ko" => "표시" },
                                        ) => app.scene3d_toggle_paint_sublayer_visible(sub.id)
                                    }
                                    Button(
                                        id: s3d_sub_sel_i,
                                        label: sub.name,
                                        height: 24,
                                        variant: layer_name_idle,
                                    ) {
                                        Text(content: sub.name, font_size: 11, lines: 1)
                                    } => app.scene3d_select_paint_sublayer(sub.id)
                                    if sub.base_locked {
                                        Stack(variant: sharp_tag_warning) {
                                            Row(padding_x: 4, padding_y: 1, align: center) {
                                                Text(
                                                    content: tr! { "zh-Hans" => "底绘", "zh-Hant" => "底繪", "en" => "Base", "ja" => "下絵", "ko" => "밑그림" },
                                                    style: caption2,
                                                    lines: 1,
                                                )
                                            }
                                        }
                                    }
                                    Spacer
                                    if sub.locked {
                                        IconButton(
                                            id: s3d_sub_lock_on_i,
                                            icon: "assets/icons/lock.svg",
                                            font_size: 11,
                                            height: 22,
                                            variant: sharp_tool_active,
                                            label: tr! { "zh-Hans" => "解锁", "zh-Hant" => "解鎖", "en" => "Unlock", "ja" => "ロック解除", "ko" => "잠금 해제" },
                                        ) => app.scene3d_set_paint_sublayer_locked(sub.id, false)
                                    } else {
                                        IconButton(
                                            id: s3d_sub_lock_off_i,
                                            icon: "assets/icons/lock.svg",
                                            font_size: 11,
                                            height: 22,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "锁定", "zh-Hant" => "鎖定", "en" => "Lock", "ja" => "ロック", "ko" => "잠금" },
                                        ) => app.scene3d_set_paint_sublayer_locked(sub.id, true)
                                    }
                                    Text(
                                        content: tr! { "zh-Hans" => "{p}%", "zh-Hant" => "{p}%", "en" => "{p}%", "ja" => "{p}%", "ko" => "{p}%"; p: sub.opacity_pct },
                                        style: code,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                    IconButton(
                                        id: s3d_sub_del_i,
                                        icon: "assets/icons/trash.svg",
                                        font_size: 12,
                                        height: 22,
                                        prominence: plain,
                                        variant: sharp_tool,
                                        label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                    ) => app.scene3d_delete_paint_sublayer(sub.id)
                                }
                            }
                        }
                    }
                }
            }

            Divider

            // Drawing Guides + 3 granular guide sub-toggles
            Column(gap: 6) {
                Row(gap: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "作画参考线", "zh-Hant" => "作畫參考線", "en" => "Guides", "ja" => "作画ガイド", "ko" => "작화 가이드" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    Text(
                        content: tr! { "zh-Hans" => "{p}%", "zh-Hant" => "{p}%", "en" => "{p}%", "ja" => "{p}%", "ko" => "{p}%"; p: app.active_scene3d.guide_opacity_pct },
                        style: code,
                        emphasis: secondary,
                        lines: 1,
                    )
                }

                Row(gap: 4, align: center) {
                    if app.active_scene3d.guide_mode == 0 {
                        Button(id: s3d_gm_0_on, label: tr! { "zh-Hans" => "关", "zh-Hant" => "關", "en" => "Off", "ja" => "オフ", "ko" => "끔" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "关", "zh-Hant" => "關", "en" => "Off", "ja" => "オフ", "ko" => "끔" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_guide(0, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                    } else {
                        Button(id: s3d_gm_0_off, label: tr! { "zh-Hans" => "关", "zh-Hant" => "關", "en" => "Off", "ja" => "オフ", "ko" => "끔" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "关", "zh-Hant" => "關", "en" => "Off", "ja" => "オフ", "ko" => "끔" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_guide(0, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                    }
                    if app.active_scene3d.guide_mode == 1 {
                        Button(id: s3d_gm_1_on, label: tr! { "zh-Hans" => "结构线", "zh-Hant" => "結構線", "en" => "Lines", "ja" => "構造線", "ko" => "구조선" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "结构线", "zh-Hant" => "結構線", "en" => "Lines", "ja" => "構造線", "ko" => "구조선" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_guide(1, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                    } else {
                        Button(id: s3d_gm_1_off, label: tr! { "zh-Hans" => "结构线", "zh-Hant" => "結構線", "en" => "Lines", "ja" => "構造線", "ko" => "구조선" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "结构线", "zh-Hant" => "結構線", "en" => "Lines", "ja" => "構造線", "ko" => "구조선" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_guide(1, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                    }
                    if app.active_scene3d.guide_mode == 2 {
                        Button(id: s3d_gm_2_on, label: tr! { "zh-Hans" => "块面色", "zh-Hant" => "塊面色", "en" => "Planes", "ja" => "面分割", "ko" => "면 분할" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "块面色", "zh-Hant" => "塊面色", "en" => "Planes", "ja" => "面分割", "ko" => "면 분할" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_guide(2, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                    } else {
                        Button(id: s3d_gm_2_off, label: tr! { "zh-Hans" => "块面色", "zh-Hant" => "塊面色", "en" => "Planes", "ja" => "面分割", "ko" => "면 분할" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "块面色", "zh-Hant" => "塊面色", "en" => "Planes", "ja" => "面分割", "ko" => "면 분할" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_guide(2, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                    }
                    if app.active_scene3d.guide_mode == 3 {
                        Button(id: s3d_gm_3_on, label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "모두" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "모두" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_guide(3, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                    } else {
                        Button(id: s3d_gm_3_off, label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "모두" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "모두" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_guide(3, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                    }
                }

                Slider(
                    id: s3d_guide_op_sl,
                    label: tr! { "zh-Hans" => "参考线不透明度", "zh-Hant" => "參考線不透明度", "en" => "Guide Opacity", "ja" => "ガイド不透明度", "ko" => "가이드 불투명도" },
                    label_hidden: true,
                    current: app.active_scene3d.guide_opacity,
                    continuous: true,
                    min: 0.0,
                    max: 1.0,
                    step: 0.02,
                ) => app.scene3d_set_guide(
                    app.active_scene3d.guide_mode,
                    app.active_scene3d.guide_opacity,
                    app.active_scene3d.guide_above_paint,
                )

                Flow(gap: 8) {
                    Switch(
                        id: s3d_guide_above_sw,
                        label: tr! { "zh-Hans" => "置顶", "zh-Hant" => "置頂", "en" => "Above Paint", "ja" => "前面表示", "ko" => "맨 위로" },
                        checked: app.active_scene3d.guide_above_paint,
                        style: checkbox,
                    ) => app.scene3d_set_guide(
                        app.active_scene3d.guide_mode,
                        app.active_scene3d.guide_opacity,
                        app.active_scene3d.guide_above_paint,
                    )
                    Switch(
                        id: s3d_guide_center_sw,
                        label: tr! { "zh-Hans" => "中轴线", "zh-Hant" => "中軸線", "en" => "Center Line", "ja" => "中心線", "ko" => "중심선" },
                        checked: app.active_scene3d.guide_show_center_line,
                        style: checkbox,
                    ) => app.scene3d_set_guide_options(
                        app.active_scene3d.guide_show_center_line,
                        app.active_scene3d.guide_show_plane_break,
                        app.active_scene3d.guide_show_neck_planes,
                    )
                    Switch(
                        id: s3d_guide_plane_sw,
                        label: tr! { "zh-Hans" => "正侧面转折", "zh-Hant" => "正側面轉折", "en" => "Plane Break", "ja" => "面境界", "ko" => "면 경계" },
                        checked: app.active_scene3d.guide_show_plane_break,
                        style: checkbox,
                    ) => app.scene3d_set_guide_options(
                        app.active_scene3d.guide_show_center_line,
                        app.active_scene3d.guide_show_plane_break,
                        app.active_scene3d.guide_show_neck_planes,
                    )
                    Switch(
                        id: s3d_guide_neck_sw,
                        label: tr! { "zh-Hans" => "颈部块面", "zh-Hant" => "頸部塊面", "en" => "Neck Planes", "ja" => "首の面", "ko" => "목 면" },
                        checked: app.active_scene3d.guide_show_neck_planes,
                        style: checkbox,
                    ) => app.scene3d_set_guide_options(
                        app.active_scene3d.guide_show_center_line,
                        app.active_scene3d.guide_show_plane_break,
                        app.active_scene3d.guide_show_neck_planes,
                    )
                }
            }
        }
    }
}

// ============================================================================
// Tab 3: Shading & Lens (7 Shaders + Camera/Manga Persp + Dual Lights + PBR)
// ============================================================================

#[component]
fn scene3d_tab_shading(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            if !draft.scrub_scene3d_fov_active {
                Watch(value: app.active_scene3d.fov_deg) => draft.scrub_scene3d_fov.set(app.active_scene3d.fov_deg)
            }
            if !draft.scrub_scene3d_dist_active {
                Watch(value: app.active_scene3d.distance) => draft.scrub_scene3d_dist.set(app.active_scene3d.distance)
            }

            // 1. 9 Shaders + Stylized params / Surface toggles
            Column(gap: 6) {
                Text(
                    content: tr! { "zh-Hans" => "着色器", "zh-Hant" => "著色器", "en" => "Shader", "ja" => "シェーダー", "ko" => "셰이더" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )

                Flow(gap: 4) {
                    if app.active_scene3d.shading_mode_name == "cel" {
                        Button(id: s3d_sh_cel_on, label: tr! { "zh-Hans" => "赛璐璐", "zh-Hant" => "賽璐璐", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "赛璐璐", "zh-Hant" => "賽璐璐", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("cel")
                    } else {
                        Button(id: s3d_sh_cel_off, label: tr! { "zh-Hans" => "赛璐璐", "zh-Hant" => "賽璐璐", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "赛璐璐", "zh-Hant" => "賽璐璐", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("cel")
                    }
                    if app.active_scene3d.shading_mode_name == "gouraud" {
                        Button(id: s3d_sh_gou_on, label: tr! { "zh-Hans" => "极速 Gouraud", "zh-Hant" => "極速 Gouraud", "en" => "Gouraud", "ja" => "Gouraud", "ko" => "Gouraud" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "极速 Gouraud", "zh-Hant" => "極速 Gouraud", "en" => "Gouraud", "ja" => "Gouraud", "ko" => "Gouraud" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("gouraud")
                    } else {
                        Button(id: s3d_sh_gou_off, label: tr! { "zh-Hans" => "极速 Gouraud", "zh-Hant" => "極速 Gouraud", "en" => "Gouraud", "ja" => "Gouraud", "ko" => "Gouraud" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "极速 Gouraud", "zh-Hant" => "極速 Gouraud", "en" => "Gouraud", "ja" => "Gouraud", "ko" => "Gouraud" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("gouraud")
                    }
                    if app.active_scene3d.shading_mode_name == "phong" {
                        Button(id: s3d_sh_pho_on, label: tr! { "zh-Hans" => "柔和 Phong", "zh-Hant" => "柔和 Phong", "en" => "Phong", "ja" => "Phong", "ko" => "Phong" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "柔和 Phong", "zh-Hant" => "柔和 Phong", "en" => "Phong", "ja" => "Phong", "ko" => "Phong" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("phong")
                    } else {
                        Button(id: s3d_sh_pho_off, label: tr! { "zh-Hans" => "柔和 Phong", "zh-Hant" => "柔和 Phong", "en" => "Phong", "ja" => "Phong", "ko" => "Phong" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "柔和 Phong", "zh-Hant" => "柔和 Phong", "en" => "Phong", "ja" => "Phong", "ko" => "Phong" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("phong")
                    }
                    if app.active_scene3d.shading_mode_name == "realistic" {
                        Button(id: s3d_sh_pbr_on, label: tr! { "zh-Hans" => "PBR 写实", "zh-Hant" => "PBR 寫實", "en" => "PBR", "ja" => "PBR", "ko" => "PBR" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "PBR 写实", "zh-Hant" => "PBR 寫實", "en" => "PBR", "ja" => "PBR", "ko" => "PBR" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("realistic")
                    } else {
                        Button(id: s3d_sh_pbr_off, label: tr! { "zh-Hans" => "PBR 写实", "zh-Hant" => "PBR 寫實", "en" => "PBR", "ja" => "PBR", "ko" => "PBR" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "PBR 写实", "zh-Hant" => "PBR 寫實", "en" => "PBR", "ja" => "PBR", "ko" => "PBR" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("realistic")
                    }
                    if app.active_scene3d.shading_mode_name == "sketch" {
                        Button(id: s3d_sh_sk_on, label: tr! { "zh-Hans" => "素描", "zh-Hant" => "素描", "en" => "Sketch", "ja" => "スケッチ", "ko" => "스케치" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "素描", "zh-Hant" => "素描", "en" => "Sketch", "ja" => "スケッチ", "ko" => "스케치" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("sketch")
                    } else {
                        Button(id: s3d_sh_sk_off, label: tr! { "zh-Hans" => "素描", "zh-Hant" => "素描", "en" => "Sketch", "ja" => "スケッチ", "ko" => "스케치" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "素描", "zh-Hant" => "素描", "en" => "Sketch", "ja" => "スケッチ", "ko" => "스케치" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("sketch")
                    }
                    if app.active_scene3d.shading_mode_name == "sculpt" {
                        Button(id: s3d_sh_sc_on, label: tr! { "zh-Hans" => "灰模", "zh-Hant" => "灰模", "en" => "Sculpt", "ja" => "粘土", "ko" => "조각" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "灰模", "zh-Hant" => "灰模", "en" => "Sculpt", "ja" => "粘土", "ko" => "조각" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("sculpt")
                    } else {
                        Button(id: s3d_sh_sc_off, label: tr! { "zh-Hans" => "灰模", "zh-Hant" => "灰模", "en" => "Sculpt", "ja" => "粘土", "ko" => "조각" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "灰模", "zh-Hant" => "灰模", "en" => "Sculpt", "ja" => "粘土", "ko" => "조각" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("sculpt")
                    }
                    if app.active_scene3d.shading_mode_name == "shaded" {
                        Button(id: s3d_sh_sd_on, label: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "스무스" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "스무스" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("shaded")
                    } else {
                        Button(id: s3d_sh_sd_off, label: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "스무스" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "스무스" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("shaded")
                    }
                    if app.active_scene3d.shading_mode_name == "notan" {
                        Button(id: s3d_sh_notan_on, label: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("notan")
                    } else {
                        Button(id: s3d_sh_notan_off, label: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("notan")
                    }
                    if app.active_scene3d.shading_mode_name == "lineart" {
                        Button(id: s3d_sh_line_on, label: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("lineart")
                    } else {
                        Button(id: s3d_sh_line_off, label: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("lineart")
                    }
                }

                if app.active_scene3d.shading_mode_name == "notan" {
                    Column(gap: 2) {
                        Text(content: tr! { "zh-Hans" => "明暗阈值", "zh-Hant" => "明暗門檻", "en" => "Shadow Threshold", "ja" => "明暗の境界", "ko" => "음영 임계값" }, style: caption)
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "暗少", "zh-Hant" => "暗少", "en" => "Less", "ja" => "影少", "ko" => "적음" }, style: caption2, emphasis: secondary)
                            Slider(
                                id: s3d_notan_th,
                                label: tr! { "zh-Hans" => "明暗阈值", "zh-Hant" => "明暗門檻", "en" => "Shadow Threshold", "ja" => "明暗の境界", "ko" => "음영 임계값" },
                                label_hidden: true,
                                current: app.active_scene3d.notan_threshold,
                                continuous: true,
                                min: 0.05,
                                max: 0.95,
                                step: 0.01,
                            ) => app.scene3d_set_stylized_params(
                                app.active_scene3d.notan_threshold,
                                app.active_scene3d.line_width,
                                app.active_scene3d.line_threshold_deg,
                                app.active_scene3d.line_shade,
                                app.active_scene3d.toon_steps,
                                true,
                            )
                            Text(content: tr! { "zh-Hans" => "暗多", "zh-Hant" => "暗多", "en" => "More", "ja" => "影多", "ko" => "많음" }, style: caption2, emphasis: secondary)
                        }
                    }
                }

                if app.active_scene3d.shading_mode_name == "lineart" {
                    Column(gap: 2) {
                        Text(content: tr! { "zh-Hans" => "线宽", "zh-Hant" => "線寬", "en" => "Line Width", "ja" => "線幅", "ko" => "선 굵기" }, style: caption)
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "细", "zh-Hant" => "細", "en" => "Thin", "ja" => "細", "ko" => "세" }, style: caption2, emphasis: secondary)
                            Slider(
                                id: s3d_line_w,
                                label: tr! { "zh-Hans" => "线宽", "zh-Hant" => "線寬", "en" => "Line Width", "ja" => "線幅", "ko" => "선 굵기" },
                                label_hidden: true,
                                current: app.active_scene3d.line_width,
                                continuous: true,
                                min: 0.5,
                                max: 4.0,
                                step: 0.1,
                            ) => app.scene3d_set_stylized_params(
                                app.active_scene3d.notan_threshold,
                                app.active_scene3d.line_width,
                                app.active_scene3d.line_threshold_deg,
                                app.active_scene3d.line_shade,
                                app.active_scene3d.toon_steps,
                                true,
                            )
                            Text(content: tr! { "zh-Hans" => "粗", "zh-Hant" => "粗", "en" => "Bold", "ja" => "太", "ko" => "태" }, style: caption2, emphasis: secondary)
                        }
                    }

                    Column(gap: 2) {
                        Text(content: tr! { "zh-Hans" => "线稿阈值", "zh-Hant" => "線稿門檻", "en" => "Line Threshold", "ja" => "線のしきい値", "ko" => "선 임계값" }, style: caption)
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "线多", "zh-Hant" => "線多", "en" => "More", "ja" => "多", "ko" => "많음" }, style: caption2, emphasis: secondary)
                            Slider(
                                id: s3d_line_ang,
                                label: tr! { "zh-Hans" => "线稿阈值", "zh-Hant" => "線稿門檻", "en" => "Line Threshold", "ja" => "線のしきい値", "ko" => "선 임계값" },
                                label_hidden: true,
                                current: app.active_scene3d.line_threshold_deg,
                                continuous: true,
                                min: 2.0,
                                max: 45.0,
                                step: 1.0,
                            ) => app.scene3d_set_stylized_params(
                                app.active_scene3d.notan_threshold,
                                app.active_scene3d.line_width,
                                app.active_scene3d.line_threshold_deg,
                                app.active_scene3d.line_shade,
                                app.active_scene3d.toon_steps,
                                true,
                            )
                            Text(content: tr! { "zh-Hans" => "线少", "zh-Hant" => "線少", "en" => "Fewer", "ja" => "少", "ko" => "적음" }, style: caption2, emphasis: secondary)
                        }
                    }

                    Row(gap: 6, align: center) {
                        Switch(
                            id: s3d_line_shade,
                            label: tr! { "zh-Hans" => "叠加明暗", "zh-Hant" => "疊加明暗", "en" => "Shade Under Lines", "ja" => "影を重ねる", "ko" => "음영 중첩" },
                            checked: app.active_scene3d.line_shade,
                            style: checkbox,
                        ) => app.scene3d_set_stylized_params(
                            app.active_scene3d.notan_threshold,
                            app.active_scene3d.line_width,
                            app.active_scene3d.line_threshold_deg,
                            app.active_scene3d.line_shade,
                            app.active_scene3d.toon_steps,
                            true,
                        )

                        Spacer

                        if app.active_scene3d.line_shade {
                            Stack(variant: pref_seg_frame) {
                                Row(gap: 0, align: center) {
                                    if app.active_scene3d.toon_steps <= 2 {
                                        Button(id: s3d_ls_2_on, label: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, font_size: 11, lines: 1) }
                                            => app.scene3d_set_stylized_params(
                                                app.active_scene3d.notan_threshold,
                                                app.active_scene3d.line_width,
                                                app.active_scene3d.line_threshold_deg,
                                                app.active_scene3d.line_shade,
                                                2,
                                                true,
                                            )
                                    } else {
                                        Button(id: s3d_ls_2_off, label: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, font_size: 11, lines: 1) }
                                            => app.scene3d_set_stylized_params(
                                                app.active_scene3d.notan_threshold,
                                                app.active_scene3d.line_width,
                                                app.active_scene3d.line_threshold_deg,
                                                app.active_scene3d.line_shade,
                                                2,
                                                true,
                                            )
                                    }
                                    Stack(variant: pref_rule_line, width: 1, height: 24) {}
                                    if app.active_scene3d.toon_steps >= 3 {
                                        Button(id: s3d_ls_3_on, label: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, font_size: 11, lines: 1) }
                                            => app.scene3d_set_stylized_params(
                                                app.active_scene3d.notan_threshold,
                                                app.active_scene3d.line_width,
                                                app.active_scene3d.line_threshold_deg,
                                                app.active_scene3d.line_shade,
                                                3,
                                                true,
                                            )
                                    } else {
                                        Button(id: s3d_ls_3_off, label: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, font_size: 11, lines: 1) }
                                            => app.scene3d_set_stylized_params(
                                                app.active_scene3d.notan_threshold,
                                                app.active_scene3d.line_width,
                                                app.active_scene3d.line_threshold_deg,
                                                app.active_scene3d.line_shade,
                                                3,
                                                true,
                                            )
                                    }
                                }
                            }
                        }
                    }
                }

                if app.active_scene3d.shading_mode_name != "notan" && app.active_scene3d.shading_mode_name != "lineart" {
                    Flow(gap: 8) {
                        Switch(
                            id: s3d_base_tex_sw,
                            label: tr! { "zh-Hans" => "底模贴图", "zh-Hant" => "底模貼圖", "en" => "Base Texture", "ja" => "ベース質感", "ko" => "기본 텍스처" },
                            checked: app.active_scene3d.show_base_texture,
                            style: checkbox,
                        ) => app.scene3d_set_base_texture(app.active_scene3d.show_base_texture)

                        Switch(
                            id: s3d_shading_sw,
                            label: tr! { "zh-Hans" => "阴影着色", "zh-Hant" => "陰影著色", "en" => "Shading", "ja" => "陰影", "ko" => "음영" },
                            checked: app.active_scene3d.show_shading,
                            style: checkbox,
                        ) => app.scene3d_set_shading(app.active_scene3d.show_shading)

                        Switch(
                            id: s3d_outline_sw,
                            label: tr! { "zh-Hans" => "轮廓线", "zh-Hant" => "輪廓線", "en" => "Outline", "ja" => "輪郭線", "ko" => "외곽선" },
                            checked: app.active_scene3d.show_outline,
                            style: checkbox,
                        ) => app.scene3d_set_outline(app.active_scene3d.show_outline, app.active_scene3d.outline_width)
                    }

                    if app.active_scene3d.show_outline {
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "轮廓粗细", "zh-Hant" => "輪廓粗細", "en" => "Outline Width", "ja" => "輪郭幅", "ko" => "외곽선 굵기" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.outline_width }, style: code, lines: 1)
                        }
                        Slider(
                            id: s3d_outline_w_sl,
                            label: tr! { "zh-Hans" => "轮廓粗细", "zh-Hant" => "輪廓粗細", "en" => "Outline Width", "ja" => "輪郭幅", "ko" => "외곽선 굵기" },
                            label_hidden: true,
                            current: app.active_scene3d.outline_width,
                            continuous: true,
                            min: 0.2,
                            max: 5.0,
                            step: 0.1,
                        ) => app.scene3d_set_outline(app.active_scene3d.show_outline, app.active_scene3d.outline_width)
                    }
                }

                if app.active_scene3d.has_view_morphs {
                    Row(gap: 6, align: center) {
                        Switch(
                            id: s3d_view_morph_sw,
                            label: tr! { "zh-Hans" => "视角形变", "zh-Hant" => "視角形變", "en" => "View Morph", "ja" => "視点モーフ", "ko" => "시점 모프" },
                            checked: app.active_scene3d.view_morph_enabled,
                            style: checkbox,
                        ) => app.scene3d_set_view_morph(app.active_scene3d.view_morph_enabled, app.active_scene3d.view_morph_strength)
                        Spacer
                        if app.active_scene3d.view_morph_enabled {
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.view_morph_strength }, style: code, emphasis: secondary, lines: 1)
                        }
                    }
                    if app.active_scene3d.view_morph_enabled {
                        Slider(
                            id: s3d_view_morph_sl,
                            label: tr! { "zh-Hans" => "视角形变强度", "zh-Hant" => "視角形變強度", "en" => "View Morph", "ja" => "視点モーフ強度", "ko" => "시점 모프 강도" },
                            label_hidden: true,
                            current: app.active_scene3d.view_morph_strength,
                            continuous: true,
                            min: 0.0,
                            max: 1.5,
                            step: 0.05,
                        ) => app.scene3d_set_view_morph(app.active_scene3d.view_morph_enabled, app.active_scene3d.view_morph_strength)
                    }
                }
            }

            Divider

            // 2. Lens & Camera Presets + Manga Perspective
            Column(gap: 6) {
                Row(gap: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "镜头与透视", "zh-Hant" => "鏡頭與透視", "en" => "Camera & Lens", "ja" => "カメラ・パース", "ko" => "카메라" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    Button(
                        id: s3d_cam_reset_btn,
                        label: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "初期化", "ko" => "초기화" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "初期化", "ko" => "초기화" }, font_size: 11, lines: 1)
                    } => app.scene3d_apply_camera_preset("reset")
                }

                Flow(gap: 3) {
                    ForEach(items: app.active_scene3d.camera_presets, key: id) |preset| {
                        Button(
                            id: s3d_cam_preset_btn,
                            label: preset.label,
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(content: preset.label, font_size: 11, lines: 1)
                        } => app.scene3d_apply_camera_preset(preset.id)
                    }
                }

                // FOV
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "焦距 FOV", "zh-Hant" => "焦距 FOV", "en" => "FOV", "ja" => "画角", "ko" => "화각" }, style: caption, emphasis: secondary, lines: 1)
                    Spacer
                    Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.fov_deg }, style: code, lines: 1)
                }
                Stack(width: 308, height: 22) {
                    if draft.scrub_scene3d_fov_active {
                        Stack(variant: scrub_box_active, width: 308, height: 22) {}
                    } else {
                        Stack(variant: scrub_box, width: 308, height: 22) {}
                    }
                    Swipe(
                        id: s3d_fov_swipe,
                        label: tr! { "zh-Hans" => "焦距 FOV", "zh-Hant" => "焦距 FOV", "en" => "FOV", "ja" => "画角 FOV", "ko" => "화각 FOV" },
                        value: draft.scrub_scene3d_fov,
                        min: 15.0,
                        max: 85.0,
                        axis: horizontal,
                        track: true,
                        continuous: true,
                        active: draft.scrub_scene3d_fov_active,
                    ) {
                        OnCommit => app.scene3d_commit_camera(
                            app.active_scene3d.yaw_deg, app.active_scene3d.pitch_deg, app.active_scene3d.roll_deg,
                            draft.scrub_scene3d_fov, app.active_scene3d.distance, app.active_scene3d.pan_x, app.active_scene3d.pan_y,
                        )
                        Row(gap: 6, padding_x: 8, height: 22, align: center) {
                            Progress(value: draft.scrub_scene3d_fov, total: 85.0, style: bar)
                        }
                    } => app.scene3d_preview_camera(
                        app.active_scene3d.yaw_deg, app.active_scene3d.pitch_deg, app.active_scene3d.roll_deg,
                        draft.scrub_scene3d_fov, app.active_scene3d.distance, app.active_scene3d.pan_x, app.active_scene3d.pan_y,
                    )
                }

                // Distance
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "距离", "zh-Hant" => "距離", "en" => "Distance", "ja" => "距離", "ko" => "거리" }, style: caption, emphasis: secondary, lines: 1)
                    Spacer
                    Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.distance }, style: code, lines: 1)
                }
                Stack(width: 308, height: 22) {
                    if draft.scrub_scene3d_dist_active {
                        Stack(variant: scrub_box_active, width: 308, height: 22) {}
                    } else {
                        Stack(variant: scrub_box, width: 308, height: 22) {}
                    }
                    Swipe(
                        id: s3d_dist_swipe,
                        label: tr! { "zh-Hans" => "距离", "zh-Hant" => "距離", "en" => "Distance", "ja" => "距離", "ko" => "거리" },
                        value: draft.scrub_scene3d_dist,
                        min: 0.5,
                        max: 12.0,
                        axis: horizontal,
                        track: true,
                        continuous: true,
                        active: draft.scrub_scene3d_dist_active,
                    ) {
                        OnCommit => app.scene3d_commit_camera(
                            app.active_scene3d.yaw_deg, app.active_scene3d.pitch_deg, app.active_scene3d.roll_deg,
                            app.active_scene3d.fov_deg, draft.scrub_scene3d_dist, app.active_scene3d.pan_x, app.active_scene3d.pan_y,
                        )
                        Row(gap: 6, padding_x: 8, height: 22, align: center) {
                            Progress(value: draft.scrub_scene3d_dist, total: 12.0, style: bar)
                        }
                    } => app.scene3d_preview_camera(
                        app.active_scene3d.yaw_deg, app.active_scene3d.pitch_deg, app.active_scene3d.roll_deg,
                        app.active_scene3d.fov_deg, draft.scrub_scene3d_dist, app.active_scene3d.pan_x, app.active_scene3d.pan_y,
                    )
                }

                // Manga Perspective
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "漫画透视", "zh-Hant" => "漫畫透視", "en" => "Manga Persp", "ja" => "漫画パース", "ko" => "만화 투시" }, style: caption, emphasis: secondary, lines: 1)
                    Spacer
                    Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.manga_perspective }, style: code, lines: 1)
                }
                Slider(
                    id: s3d_manga_persp_sl,
                    label: tr! { "zh-Hans" => "漫画透视", "zh-Hant" => "漫畫透視", "en" => "Manga Perspective", "ja" => "漫画パース", "ko" => "만화 투시" },
                    label_hidden: true,
                    current: app.active_scene3d.manga_perspective,
                    continuous: true,
                    min: 0.0,
                    max: 1.0,
                    step: 0.02,
                ) => app.scene3d_set_manga_perspective(app.active_scene3d.manga_perspective, true)
            }

            Divider

            // 3. Dual Directional Lights & Self-Shadows
            scene3d_lighting_section(app: app)

            Divider

            // 4. PBR Material Panel (auto-visible in PBR Realistic mode, or toggleable)
            Column(gap: 6) {
                Row(gap: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "PBR 材质", "zh-Hant" => "PBR 材質", "en" => "PBR Material", "ja" => "PBRマテリアル", "ko" => "PBR 재질" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    if app.active_scene3d.shading_mode_name != "realistic" {
                        if draft.scene3d_pbr_open {
                            Button(id: s3d_pbr_hide, label: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" }, font_size: 11, lines: 1) }
                                => draft.scene3d_pbr_open.set(false)
                        } else {
                            Button(id: s3d_pbr_show, label: tr! { "zh-Hans" => "展开", "zh-Hant" => "展開", "en" => "Show", "ja" => "開く", "ko" => "펼치기" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "展开", "zh-Hant" => "展開", "en" => "Show", "ja" => "開く", "ko" => "펼치기" }, font_size: 11, lines: 1) }
                                => draft.scene3d_pbr_open.set(true)
                        }
                    }
                }

                if app.active_scene3d.shading_mode_name == "realistic" || draft.scene3d_pbr_open {
                    Column(gap: 4) {
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_opacity }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_op, label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" }, label_hidden: true, current: app.active_scene3d.mat_opacity, continuous: true, min: 0.05, max: 1.0, step: 0.02)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)

                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "粗糙度", "zh-Hant" => "粗糙度", "en" => "Roughness", "ja" => "粗さ", "ko" => "거칠기" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_roughness }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_rough, label: tr! { "zh-Hans" => "粗糙度", "zh-Hant" => "粗糙度", "en" => "Roughness", "ja" => "粗さ", "ko" => "거칠기" }, label_hidden: true, current: app.active_scene3d.mat_roughness, continuous: true, min: 0.04, max: 1.0, step: 0.02)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)

                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "金属度", "zh-Hant" => "金屬度", "en" => "Metallic", "ja" => "金属度", "ko" => "금속성" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_metallic }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_metal, label: tr! { "zh-Hans" => "金属度", "zh-Hant" => "金屬度", "en" => "Metallic", "ja" => "金属度", "ko" => "금속성" }, label_hidden: true, current: app.active_scene3d.mat_metallic, continuous: true, min: 0.0, max: 1.0, step: 0.02)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)

                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "自发光", "zh-Hant" => "自發光", "en" => "Glow", "ja" => "発光", "ko" => "자체 발광" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_glow_strength }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_glow, label: tr! { "zh-Hans" => "自发光", "zh-Hant" => "自發光", "en" => "Glow", "ja" => "発光", "ko" => "자체 발광" }, label_hidden: true, current: app.active_scene3d.mat_glow_strength, continuous: true, min: 0.0, max: 2.0, step: 0.04)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)

                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "AO 强度", "zh-Hant" => "AO 強度", "en" => "AO", "ja" => "AO強度", "ko" => "AO 강도" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_ao_strength }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_ao, label: tr! { "zh-Hans" => "AO 强度", "zh-Hant" => "AO 強度", "en" => "AO", "ja" => "AO強度", "ko" => "AO 강도" }, label_hidden: true, current: app.active_scene3d.mat_ao_strength, continuous: true, min: 0.0, max: 1.0, step: 0.02)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)

                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "法线强度", "zh-Hant" => "法線強度", "en" => "Normal", "ja" => "法線強度", "ko" => "노멀 강도" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_normal_strength }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_nrm, label: tr! { "zh-Hans" => "法线强度", "zh-Hant" => "法線強度", "en" => "Normal", "ja" => "法線強度", "ko" => "노멀 강도" }, label_hidden: true, current: app.active_scene3d.mat_normal_strength, continuous: true, min: 0.0, max: 2.0, step: 0.04)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)
                    }
                }
            }
        }
    }
}

/// Dual directional lights + lighting presets + self-shadows section inside Shading tab.
#[component]
fn scene3d_lighting_section(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            Text(
                content: tr! { "zh-Hans" => "双光源与自阴影", "zh-Hant" => "雙光源與自陰影", "en" => "Lighting & Shadows", "ja" => "ライト・影", "ko" => "조명 및 그림자" },
                style: caption,
                bold: true,
                lines: 1,
            )

            // 6 Lighting presets
            Flow(gap: 3) {
                if app.active_scene3d.light_preset == 0 {
                    Button(id: s3d_lp_0_on, label: tr! { "zh-Hans" => "日光", "zh-Hant" => "日光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "日光", "zh-Hant" => "日光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(0)
                } else {
                    Button(id: s3d_lp_0_off, label: tr! { "zh-Hans" => "日光", "zh-Hant" => "日光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "日光", "zh-Hant" => "日光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(0)
                }
                if app.active_scene3d.light_preset == 1 {
                    Button(id: s3d_lp_1_on, label: tr! { "zh-Hans" => "棚拍", "zh-Hant" => "棚拍", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "棚拍", "zh-Hant" => "棚拍", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(1)
                } else {
                    Button(id: s3d_lp_1_off, label: tr! { "zh-Hans" => "棚拍", "zh-Hant" => "棚拍", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "棚拍", "zh-Hant" => "棚拍", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(1)
                }
                if app.active_scene3d.light_preset == 2 {
                    Button(id: s3d_lp_2_on, label: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Rim", "ja" => "逆光", "ko" => "역광" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Rim", "ja" => "逆光", "ko" => "역광" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(2)
                } else {
                    Button(id: s3d_lp_2_off, label: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Rim", "ja" => "逆光", "ko" => "역광" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Rim", "ja" => "逆光", "ko" => "역광" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(2)
                }
                if app.active_scene3d.light_preset == 3 {
                    Button(id: s3d_lp_3_on, label: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(3)
                } else {
                    Button(id: s3d_lp_3_off, label: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(3)
                }
                if app.active_scene3d.light_preset == 4 {
                    Button(id: s3d_lp_4_on, label: tr! { "zh-Hans" => "月光", "zh-Hant" => "月光", "en" => "Moon", "ja" => "月光", "ko" => "달빛" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "月光", "zh-Hant" => "月光", "en" => "Moon", "ja" => "月光", "ko" => "달빛" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(4)
                } else {
                    Button(id: s3d_lp_4_off, label: tr! { "zh-Hans" => "月光", "zh-Hant" => "月光", "en" => "Moon", "ja" => "月光", "ko" => "달빛" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "月光", "zh-Hant" => "月光", "en" => "Moon", "ja" => "月光", "ko" => "달빛" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(4)
                }
                if app.active_scene3d.light_preset == 5 {
                    Button(id: s3d_lp_5_on, label: tr! { "zh-Hans" => "霓虹", "zh-Hant" => "霓虹", "en" => "Neon", "ja" => "ネオン", "ko" => "네온" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "霓虹", "zh-Hant" => "霓虹", "en" => "Neon", "ja" => "ネオン", "ko" => "네온" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(5)
                } else {
                    Button(id: s3d_lp_5_off, label: tr! { "zh-Hans" => "霓虹", "zh-Hant" => "霓虹", "en" => "Neon", "ja" => "ネオン", "ko" => "네온" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "霓虹", "zh-Hant" => "霓虹", "en" => "Neon", "ja" => "ネオン", "ko" => "네온" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(5)
                }
            }

            // Key light
            Row(gap: 6, align: center) {
                Switch(
                    id: s3d_key_en_sw,
                    label: tr! { "zh-Hans" => "主光", "zh-Hant" => "主光", "en" => "Key Light", "ja" => "メイン光", "ko" => "주 조명" },
                    checked: app.active_scene3d.key_light_enabled,
                    style: checkbox,
                ) => app.scene3d_set_key_light(app.active_scene3d.key_light_enabled, app.active_scene3d.key_light_color, app.active_scene3d.key_light_intensity, true)
                Spacer
                if app.active_scene3d.key_light_enabled {
                    Row(gap: 3, align: center) {
                        Button(id: s3d_key_c_warm, label: tr! { "zh-Hans" => "暖", "zh-Hant" => "暖", "en" => "W", "ja" => "暖", "ko" => "난" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "暖", "zh-Hant" => "暖", "en" => "W", "ja" => "暖", "ko" => "난" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_key_light(true, "#FFF2DF", app.active_scene3d.key_light_intensity, true)
                        Button(id: s3d_key_c_white, label: tr! { "zh-Hans" => "白", "zh-Hant" => "白", "en" => "N", "ja" => "白", "ko" => "백" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "白", "zh-Hant" => "白", "en" => "N", "ja" => "白", "ko" => "백" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_key_light(true, "#FFFFFF", app.active_scene3d.key_light_intensity, true)
                        Button(id: s3d_key_c_cool, label: tr! { "zh-Hans" => "冷", "zh-Hant" => "冷", "en" => "C", "ja" => "冷", "ko" => "한" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "冷", "zh-Hant" => "冷", "en" => "C", "ja" => "冷", "ko" => "한" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_key_light(true, "#D6E8FF", app.active_scene3d.key_light_intensity, true)
                        Button(id: s3d_key_c_sunset, label: tr! { "zh-Hans" => "夕", "zh-Hant" => "夕", "en" => "S", "ja" => "夕", "ko" => "석" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "夕", "zh-Hant" => "夕", "en" => "S", "ja" => "夕", "ko" => "석" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_key_light(true, "#FFB47A", app.active_scene3d.key_light_intensity, true)
                    }
                }
            }
            if app.active_scene3d.key_light_enabled {
                Column(gap: 3) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "方位", "zh-Hant" => "方位", "en" => "Azimuth", "ja" => "方位", "ko" => "방위각" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.light_azimuth_deg }, style: code, lines: 1)
                    }
                    Slider(id: s3d_key_az, label: tr! { "zh-Hans" => "主光方位", "zh-Hant" => "主光方位", "en" => "Key Azimuth", "ja" => "メイン光方位", "ko" => "주 조명 방위" }, label_hidden: true, current: app.active_scene3d.light_azimuth_deg, continuous: true, min: -180.0, max: 180.0, step: 2.0)
                        => app.scene3d_set_light_angles(app.active_scene3d.light_azimuth_deg, app.active_scene3d.light_elevation_deg)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "仰角", "zh-Hant" => "仰角", "en" => "Elevation", "ja" => "仰角", "ko" => "고도각" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.light_elevation_deg }, style: code, lines: 1)
                    }
                    Slider(id: s3d_key_el, label: tr! { "zh-Hans" => "主光仰角", "zh-Hant" => "主光仰角", "en" => "Key Elevation", "ja" => "メイン光仰角", "ko" => "주 조명 고도" }, label_hidden: true, current: app.active_scene3d.light_elevation_deg, continuous: true, min: -85.0, max: 85.0, step: 2.0)
                        => app.scene3d_set_light_angles(app.active_scene3d.light_azimuth_deg, app.active_scene3d.light_elevation_deg)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Intensity", "ja" => "強度", "ko" => "강도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.key_light_intensity }, style: code, lines: 1)
                    }
                    Slider(id: s3d_key_int, label: tr! { "zh-Hans" => "主光强度", "zh-Hant" => "主光強度", "en" => "Key Intensity", "ja" => "メイン光強度", "ko" => "주 조명 강도" }, label_hidden: true, current: app.active_scene3d.key_light_intensity, continuous: true, min: 0.0, max: 3.0, step: 0.05)
                        => app.scene3d_set_key_light(true, app.active_scene3d.key_light_color, app.active_scene3d.key_light_intensity, true)
                }
            }

            // Fill light
            Switch(
                id: s3d_fill_en_sw,
                label: tr! { "zh-Hans" => "副光", "zh-Hant" => "副光", "en" => "Fill Light", "ja" => "補助光", "ko" => "보조 조명" },
                checked: app.active_scene3d.fill_light_enabled,
                style: checkbox,
            ) => app.scene3d_set_fill_light(
                app.active_scene3d.fill_light_enabled,
                app.active_scene3d.fill_light_azimuth_deg,
                app.active_scene3d.fill_light_elevation_deg,
                app.active_scene3d.fill_light_color,
                app.active_scene3d.fill_light_intensity,
                true,
            )
            if app.active_scene3d.fill_light_enabled {
                Column(gap: 3) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "方位", "zh-Hant" => "方位", "en" => "Azimuth", "ja" => "方位", "ko" => "방위각" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.fill_light_azimuth_deg }, style: code, lines: 1)
                    }
                    Slider(id: s3d_fill_az, label: tr! { "zh-Hans" => "副光方位", "zh-Hant" => "副光方位", "en" => "Fill Azimuth", "ja" => "補助光方位", "ko" => "보조 조명 방위" }, label_hidden: true, current: app.active_scene3d.fill_light_azimuth_deg, continuous: true, min: -180.0, max: 180.0, step: 2.0)
                        => app.scene3d_set_fill_light(true, app.active_scene3d.fill_light_azimuth_deg, app.active_scene3d.fill_light_elevation_deg, app.active_scene3d.fill_light_color, app.active_scene3d.fill_light_intensity, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "仰角", "zh-Hant" => "仰角", "en" => "Elevation", "ja" => "仰角", "ko" => "고도각" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.fill_light_elevation_deg }, style: code, lines: 1)
                    }
                    Slider(id: s3d_fill_el, label: tr! { "zh-Hans" => "副光仰角", "zh-Hant" => "副光仰角", "en" => "Fill Elevation", "ja" => "補助光仰角", "ko" => "보조 조명 고도" }, label_hidden: true, current: app.active_scene3d.fill_light_elevation_deg, continuous: true, min: -85.0, max: 85.0, step: 2.0)
                        => app.scene3d_set_fill_light(true, app.active_scene3d.fill_light_azimuth_deg, app.active_scene3d.fill_light_elevation_deg, app.active_scene3d.fill_light_color, app.active_scene3d.fill_light_intensity, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Intensity", "ja" => "強度", "ko" => "강도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.fill_light_intensity }, style: code, lines: 1)
                    }
                    Slider(id: s3d_fill_int, label: tr! { "zh-Hans" => "副光强度", "zh-Hant" => "副光強度", "en" => "Fill Intensity", "ja" => "補助光強度", "ko" => "보조 조명 강도" }, label_hidden: true, current: app.active_scene3d.fill_light_intensity, continuous: true, min: 0.0, max: 3.0, step: 0.05)
                        => app.scene3d_set_fill_light(true, app.active_scene3d.fill_light_azimuth_deg, app.active_scene3d.fill_light_elevation_deg, app.active_scene3d.fill_light_color, app.active_scene3d.fill_light_intensity, true)
                }
            }

            // Self-shadows
            Switch(
                id: s3d_shadow_sw,
                label: tr! { "zh-Hans" => "自阴影", "zh-Hant" => "自陰影", "en" => "Self-Shadows", "ja" => "セルフシャドウ", "ko" => "자체 그림자" },
                checked: app.active_scene3d.cast_shadows,
                style: checkbox,
            ) => app.scene3d_set_shadows(app.active_scene3d.cast_shadows, app.active_scene3d.shadow_softness, app.active_scene3d.shadow_strength, true)
            if app.active_scene3d.cast_shadows {
                Column(gap: 3) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Softness", "ja" => "ぼかし", "ko" => "부드러움" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.shadow_softness }, style: code, lines: 1)
                    }
                    Slider(id: s3d_sh_soft, label: tr! { "zh-Hans" => "阴影柔边", "zh-Hant" => "陰影柔邊", "en" => "Shadow Softness", "ja" => "影のぼかし", "ko" => "그림자 부드러움" }, label_hidden: true, current: app.active_scene3d.shadow_softness, continuous: true, min: 0.0, max: 3.0, step: 0.05)
                        => app.scene3d_set_shadows(true, app.active_scene3d.shadow_softness, app.active_scene3d.shadow_strength, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "濃さ", "ko" => "강도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.shadow_strength }, style: code, lines: 1)
                    }
                    Slider(id: s3d_sh_str, label: tr! { "zh-Hans" => "阴影强度", "zh-Hant" => "陰影強度", "en" => "Shadow Strength", "ja" => "影の濃さ", "ko" => "그림자 강도" }, label_hidden: true, current: app.active_scene3d.shadow_strength, continuous: true, min: 0.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_shadows(true, app.active_scene3d.shadow_softness, app.active_scene3d.shadow_strength, true)
                }
            }
        }
    }
}

// ============================================================================
// Tab 4: Scene & LT (Body Figure Binding + GLB Attachments + One-Click LT)
// ============================================================================

#[component]
fn scene3d_tab_scene(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            // 1. Body Figure Binding
            Column(gap: 6) {
                Text(
                    content: tr! { "zh-Hans" => "全身绑定", "zh-Hant" => "全身綁定", "en" => "Body Figure", "ja" => "全身連携", "ko" => "전신 바인딩" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                if !app.active_scene3d.attached_to_body_figure {
                    Button(
                        id: s3d_bind_body,
                        label: tr! { "zh-Hans" => "绑定全身人偶", "zh-Hant" => "綁定全身人偶", "en" => "Attach to Body Figure", "ja" => "全身デッサン人形に結合", "ko" => "전신 인형에 결합" },
                        width: fill,
                        height: 26,
                        variant: sharp_primary,
                    ) {
                        Text(content: tr! { "zh-Hans" => "绑定全身人偶", "zh-Hant" => "綁定全身人偶", "en" => "Attach to Body Figure", "ja" => "全身デッサン人形に結合", "ko" => "전신 인형에 결합" }, font_size: 12, lines: 1)
                    } => app.scene3d_attach_body_figure(true, "")
                    Button(
                        id: s3d_sync_pose_attach,
                        label: tr! { "zh-Hans" => "同步人偶工作台姿势", "zh-Hant" => "同步人偶工作台姿勢", "en" => "Sync Pose Studio", "ja" => "ポーズスタジオと同期", "ko" => "포즈 스튜디오 동기화" },
                        width: fill,
                        height: 24,
                        variant: sharp_btn,
                    ) {
                        Text(content: tr! { "zh-Hans" => "同步人偶工作台姿势", "zh-Hant" => "同步人偶工作台姿勢", "en" => "Sync Pose Studio", "ja" => "ポーズスタジオと同期", "ko" => "포즈 스튜디오 동기화" }, font_size: 12, lines: 1)
                    } => app.host3d_anime_pose_apply_to_scene3d()
                } else {
                    Button(
                        id: s3d_sync_pose_bound,
                        label: tr! { "zh-Hans" => "同步人偶工作台姿势", "zh-Hant" => "同步人偶工作台姿勢", "en" => "Sync Pose Studio", "ja" => "ポーズスタジオと同期", "ko" => "포즈 스튜디오 동기화" },
                        width: fill,
                        height: 26,
                        variant: sharp_primary,
                    ) {
                        Text(content: tr! { "zh-Hans" => "同步人偶工作台姿势", "zh-Hant" => "同步人偶工作台姿勢", "en" => "Sync Pose Studio", "ja" => "ポーズスタジオと同期", "ko" => "포즈 스튜디오 동기화" }, font_size: 12, lines: 1)
                    } => app.host3d_anime_pose_apply_to_scene3d()
                    Row(gap: 6, align: center) {
                        Button(
                            id: s3d_unbind_body,
                            label: tr! { "zh-Hans" => "解除绑定", "zh-Hant" => "解除綁定", "en" => "Detach", "ja" => "結合解除", "ko" => "결합 해제" },
                            height: 24,
                            variant: sharp_btn,
                        ) {
                            Text(content: tr! { "zh-Hans" => "解除绑定", "zh-Hant" => "解除綁定", "en" => "Detach", "ja" => "結合解除", "ko" => "결합 해제" }, font_size: 12, lines: 1)
                        } => app.scene3d_detach_body_figure()
                        Spacer
                        Switch(
                            id: s3d_show_parent_head,
                            label: tr! { "zh-Hans" => "显示原人偶头部", "zh-Hant" => "顯示原人偶頭部", "en" => "Show Figure Head", "ja" => "元頭部を表示", "ko" => "원본 머리 표시" },
                            checked: app.active_scene3d.show_parent_figure_head,
                            style: checkbox,
                        ) => app.scene3d_set_show_parent_figure_head(app.active_scene3d.show_parent_figure_head)
                    }
                }
            }

            Divider

            // 2. GLB Attachments & Multi-Node Scene Tree
            Column(gap: 6) {
                Row(gap: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "场景节点", "zh-Hant" => "場景節點", "en" => "Scene Graph", "ja" => "シーン階層", "ko" => "씬 그래프" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    Button(
                        id: s3d_add_attach_glb,
                        label: tr! { "zh-Hans" => "挂载 GLB 配件…", "zh-Hant" => "掛載 GLB 配件…", "en" => "Attach GLB…", "ja" => "GLB追加…", "ko" => "GLB 부착…" },
                        height: 24,
                        pick: draft.scene3d_attach_glb_file,
                        files: ".glb .gltf",
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "挂载 GLB 配件…", "zh-Hant" => "掛載 GLB 配件…", "en" => "Attach GLB…", "ja" => "GLB追加…", "ko" => "GLB 부착…" }, font_size: 11, lines: 1)
                    } => draft.scene3d_attach_glb_pick_trigger.add(1)
                }

                // Anchor selector
                Flow(gap: 3) {
                    if draft.scene3d_attach_anchor == "head" {
                        Button(id: s3d_anc_head_on, label: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("head")
                    } else {
                        Button(id: s3d_anc_head_off, label: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("head")
                    }
                    if draft.scene3d_attach_anchor == "crown" {
                        Button(id: s3d_anc_crown_on, label: tr! { "zh-Hans" => "头顶", "zh-Hant" => "頭頂", "en" => "Crown", "ja" => "頭頂", "ko" => "정수리" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "头顶", "zh-Hant" => "頭頂", "en" => "Crown", "ja" => "頭頂", "ko" => "정수리" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("crown")
                    } else {
                        Button(id: s3d_anc_crown_off, label: tr! { "zh-Hans" => "头顶", "zh-Hant" => "頭頂", "en" => "Crown", "ja" => "頭頂", "ko" => "정수리" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "头顶", "zh-Hant" => "頭頂", "en" => "Crown", "ja" => "頭頂", "ko" => "정수리" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("crown")
                    }
                    if draft.scene3d_attach_anchor == "nose" {
                        Button(id: s3d_anc_nose_on, label: tr! { "zh-Hans" => "鼻梁", "zh-Hant" => "鼻樑", "en" => "Nose", "ja" => "鼻", "ko" => "콧대" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "鼻梁", "zh-Hant" => "鼻樑", "en" => "Nose", "ja" => "鼻", "ko" => "콧대" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("nose")
                    } else {
                        Button(id: s3d_anc_nose_off, label: tr! { "zh-Hans" => "鼻梁", "zh-Hant" => "鼻樑", "en" => "Nose", "ja" => "鼻", "ko" => "콧대" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "鼻梁", "zh-Hant" => "鼻樑", "en" => "Nose", "ja" => "鼻", "ko" => "콧대" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("nose")
                    }
                    if draft.scene3d_attach_anchor == "left_ear" {
                        Button(id: s3d_anc_le_on, label: tr! { "zh-Hans" => "左耳", "zh-Hant" => "左耳", "en" => "L Ear", "ja" => "左耳", "ko" => "좌귀" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左耳", "zh-Hant" => "左耳", "en" => "L Ear", "ja" => "左耳", "ko" => "좌귀" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("left_ear")
                    } else {
                        Button(id: s3d_anc_le_off, label: tr! { "zh-Hans" => "左耳", "zh-Hant" => "左耳", "en" => "L Ear", "ja" => "左耳", "ko" => "좌귀" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左耳", "zh-Hant" => "左耳", "en" => "L Ear", "ja" => "左耳", "ko" => "좌귀" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("left_ear")
                    }
                    if draft.scene3d_attach_anchor == "right_ear" {
                        Button(id: s3d_anc_re_on, label: tr! { "zh-Hans" => "右耳", "zh-Hant" => "右耳", "en" => "R Ear", "ja" => "右耳", "ko" => "우귀" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右耳", "zh-Hant" => "右耳", "en" => "R Ear", "ja" => "右耳", "ko" => "우귀" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("right_ear")
                    } else {
                        Button(id: s3d_anc_re_off, label: tr! { "zh-Hans" => "右耳", "zh-Hant" => "右耳", "en" => "R Ear", "ja" => "右耳", "ko" => "우귀" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右耳", "zh-Hant" => "右耳", "en" => "R Ear", "ja" => "右耳", "ko" => "우귀" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("right_ear")
                    }
                    if draft.scene3d_attach_anchor == "neck" {
                        Button(id: s3d_anc_nk_on, label: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("neck")
                    } else {
                        Button(id: s3d_anc_nk_off, label: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, font_size: 11, lines: 1) } => draft.scene3d_attach_anchor.set("neck")
                    }
                }

                // Node rows
                Column(gap: 3) {
                    ForEach(items: app.active_scene3d.nodes, key: id) |node| {
                        Stack(variant: layer_row) {
                            Column(gap: 4, padding_x: 6, padding_y: 4) {
                                Row(gap: 4, align: center) {
                                    if node.kind != "head" {
                                        if node.visible {
                                            IconButton(
                                                id: s3d_nd_vis_on,
                                                icon: "assets/icons/eye.svg",
                                                font_size: 11,
                                                height: 20,
                                                prominence: plain,
                                                variant: sharp_tool,
                                                label: tr! { "zh-Hans" => "隐藏", "zh-Hant" => "隱藏", "en" => "Hide", "ja" => "非表示", "ko" => "숨기기" },
                                            ) => app.scene3d_set_attachment_visible(node.id, false)
                                        } else {
                                            IconButton(
                                                id: s3d_nd_vis_off,
                                                icon: "assets/icons/eye_off.svg",
                                                font_size: 11,
                                                height: 20,
                                                prominence: plain,
                                                variant: layer_vis_off,
                                                label: tr! { "zh-Hans" => "显示", "zh-Hant" => "顯示", "en" => "Show", "ja" => "表示", "ko" => "표시" },
                                            ) => app.scene3d_set_attachment_visible(node.id, true)
                                        }
                                    }
                                    if draft.scene3d_selected_node_id == node.id {
                                        Button(
                                            id: s3d_nd_sel_on,
                                            label: node.name,
                                            height: 22,
                                            variant: layer_name_active,
                                        ) {
                                            Text(content: node.name, font_size: 11, lines: 1)
                                        } => draft.scene3d_selected_node_id.set("")
                                    } else {
                                        Button(
                                            id: s3d_nd_sel_off,
                                            label: node.name,
                                            height: 22,
                                            variant: layer_name_idle,
                                        ) {
                                            Text(content: node.name, font_size: 11, lines: 1)
                                        } => draft.scene3d_selected_node_id.set(node.id)
                                    }
                                    Spacer
                                    Stack(variant: sharp_tag) {
                                        Row(padding_x: 4, padding_y: 1, align: center) {
                                            Text(content: node.attach_anchor, style: caption2, emphasis: secondary, lines: 1)
                                        }
                                    }
                                    if node.kind == "attachment" {
                                        IconButton(
                                            id: s3d_nd_del,
                                            icon: "assets/icons/trash.svg",
                                            font_size: 11,
                                            height: 20,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Remove", "ja" => "削除", "ko" => "삭제" },
                                        ) => app.scene3d_remove_attachment(node.id)
                                    }
                                }

                                if draft.scene3d_selected_node_id == node.id {
                                    Column(gap: 3) {
                                        // Position X / Y / Z
                                        Row(gap: 6, align: center) {
                                            Text(content: tr! { "zh-Hans" => "位置 X", "zh-Hant" => "位置 X", "en" => "Pos X", "ja" => "位置 X", "ko" => "위치 X" }, style: caption2, emphasis: secondary, lines: 1)
                                            Spacer
                                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: node.tx }, style: code, lines: 1)
                                        }
                                        Slider(id: s3d_nd_tx, label: tr! { "zh-Hans" => "位置 X", "zh-Hant" => "位置 X", "en" => "Pos X", "ja" => "位置 X", "ko" => "위치 X" }, label_hidden: true, current: node.tx, continuous: true, min: -2.0, max: 2.0, step: 0.02)
                                            => app.scene3d_update_attachment_transform(node.id, node.tx, node.ty, node.tz, node.rx_deg, node.ry_deg, node.rz_deg, node.sx, node.sy, node.sz, true)

                                        Row(gap: 6, align: center) {
                                            Text(content: tr! { "zh-Hans" => "位置 Y", "zh-Hant" => "位置 Y", "en" => "Pos Y", "ja" => "位置 Y", "ko" => "위치 Y" }, style: caption2, emphasis: secondary, lines: 1)
                                            Spacer
                                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: node.ty }, style: code, lines: 1)
                                        }
                                        Slider(id: s3d_nd_ty, label: tr! { "zh-Hans" => "位置 Y", "zh-Hant" => "位置 Y", "en" => "Pos Y", "ja" => "位置 Y", "ko" => "위치 Y" }, label_hidden: true, current: node.ty, continuous: true, min: -2.0, max: 2.0, step: 0.02)
                                            => app.scene3d_update_attachment_transform(node.id, node.tx, node.ty, node.tz, node.rx_deg, node.ry_deg, node.rz_deg, node.sx, node.sy, node.sz, true)

                                        Row(gap: 6, align: center) {
                                            Text(content: tr! { "zh-Hans" => "位置 Z", "zh-Hant" => "位置 Z", "en" => "Pos Z", "ja" => "位置 Z", "ko" => "위치 Z" }, style: caption2, emphasis: secondary, lines: 1)
                                            Spacer
                                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: node.tz }, style: code, lines: 1)
                                        }
                                        Slider(id: s3d_nd_tz, label: tr! { "zh-Hans" => "位置 Z", "zh-Hant" => "位置 Z", "en" => "Pos Z", "ja" => "位置 Z", "ko" => "위치 Z" }, label_hidden: true, current: node.tz, continuous: true, min: -2.0, max: 2.0, step: 0.02)
                                            => app.scene3d_update_attachment_transform(node.id, node.tx, node.ty, node.tz, node.rx_deg, node.ry_deg, node.rz_deg, node.sx, node.sy, node.sz, true)

                                        // Rotation X / Y / Z
                                        Row(gap: 6, align: center) {
                                            Text(content: tr! { "zh-Hans" => "旋转 X", "zh-Hant" => "旋轉 X", "en" => "Rot X", "ja" => "回転 X", "ko" => "회전 X" }, style: caption2, emphasis: secondary, lines: 1)
                                            Spacer
                                            Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: node.rx_deg }, style: code, lines: 1)
                                        }
                                        Slider(id: s3d_nd_rx, label: tr! { "zh-Hans" => "旋转 X", "zh-Hant" => "旋轉 X", "en" => "Rot X", "ja" => "回転 X", "ko" => "회전 X" }, label_hidden: true, current: node.rx_deg, continuous: true, min: -180.0, max: 180.0, step: 1.0)
                                            => app.scene3d_update_attachment_transform(node.id, node.tx, node.ty, node.tz, node.rx_deg, node.ry_deg, node.rz_deg, node.sx, node.sy, node.sz, true)

                                        Row(gap: 6, align: center) {
                                            Text(content: tr! { "zh-Hans" => "旋转 Y", "zh-Hant" => "旋轉 Y", "en" => "Rot Y", "ja" => "回転 Y", "ko" => "회전 Y" }, style: caption2, emphasis: secondary, lines: 1)
                                            Spacer
                                            Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: node.ry_deg }, style: code, lines: 1)
                                        }
                                        Slider(id: s3d_nd_ry, label: tr! { "zh-Hans" => "旋转 Y", "zh-Hant" => "旋轉 Y", "en" => "Rot Y", "ja" => "回転 Y", "ko" => "회전 Y" }, label_hidden: true, current: node.ry_deg, continuous: true, min: -180.0, max: 180.0, step: 1.0)
                                            => app.scene3d_update_attachment_transform(node.id, node.tx, node.ty, node.tz, node.rx_deg, node.ry_deg, node.rz_deg, node.sx, node.sy, node.sz, true)

                                        Row(gap: 6, align: center) {
                                            Text(content: tr! { "zh-Hans" => "旋转 Z", "zh-Hant" => "旋轉 Z", "en" => "Rot Z", "ja" => "回転 Z", "ko" => "회전 Z" }, style: caption2, emphasis: secondary, lines: 1)
                                            Spacer
                                            Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: node.rz_deg }, style: code, lines: 1)
                                        }
                                        Slider(id: s3d_nd_rz, label: tr! { "zh-Hans" => "旋转 Z", "zh-Hant" => "旋轉 Z", "en" => "Rot Z", "ja" => "回転 Z", "ko" => "회전 Z" }, label_hidden: true, current: node.rz_deg, continuous: true, min: -180.0, max: 180.0, step: 1.0)
                                            => app.scene3d_update_attachment_transform(node.id, node.tx, node.ty, node.tz, node.rx_deg, node.ry_deg, node.rz_deg, node.sx, node.sy, node.sz, true)

                                        // Scale X / Y / Z
                                        Row(gap: 6, align: center) {
                                            Text(content: tr! { "zh-Hans" => "缩放 X", "zh-Hant" => "縮放 X", "en" => "Scale X", "ja" => "拡大 X", "ko" => "크기 X" }, style: caption2, emphasis: secondary, lines: 1)
                                            Spacer
                                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: node.sx }, style: code, lines: 1)
                                        }
                                        Slider(id: s3d_nd_sx, label: tr! { "zh-Hans" => "缩放 X", "zh-Hant" => "縮放 X", "en" => "Scale X", "ja" => "拡大 X", "ko" => "크기 X" }, label_hidden: true, current: node.sx, continuous: true, min: 0.1, max: 3.0, step: 0.02)
                                            => app.scene3d_update_attachment_transform(node.id, node.tx, node.ty, node.tz, node.rx_deg, node.ry_deg, node.rz_deg, node.sx, node.sy, node.sz, true)

                                        Row(gap: 6, align: center) {
                                            Text(content: tr! { "zh-Hans" => "缩放 Y", "zh-Hant" => "縮放 Y", "en" => "Scale Y", "ja" => "拡大 Y", "ko" => "크기 Y" }, style: caption2, emphasis: secondary, lines: 1)
                                            Spacer
                                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: node.sy }, style: code, lines: 1)
                                        }
                                        Slider(id: s3d_nd_sy, label: tr! { "zh-Hans" => "缩放 Y", "zh-Hant" => "縮放 Y", "en" => "Scale Y", "ja" => "拡大 Y", "ko" => "크기 Y" }, label_hidden: true, current: node.sy, continuous: true, min: 0.1, max: 3.0, step: 0.02)
                                            => app.scene3d_update_attachment_transform(node.id, node.tx, node.ty, node.tz, node.rx_deg, node.ry_deg, node.rz_deg, node.sx, node.sy, node.sz, true)

                                        Row(gap: 6, align: center) {
                                            Text(content: tr! { "zh-Hans" => "缩放 Z", "zh-Hant" => "縮放 Z", "en" => "Scale Z", "ja" => "拡大 Z", "ko" => "크기 Z" }, style: caption2, emphasis: secondary, lines: 1)
                                            Spacer
                                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: node.sz }, style: code, lines: 1)
                                        }
                                        Slider(id: s3d_nd_sz, label: tr! { "zh-Hans" => "缩放 Z", "zh-Hant" => "縮放 Z", "en" => "Scale Z", "ja" => "拡大 Z", "ko" => "크기 Z" }, label_hidden: true, current: node.sz, continuous: true, min: 0.1, max: 3.0, step: 0.02)
                                            => app.scene3d_update_attachment_transform(node.id, node.tx, node.ty, node.tz, node.rx_deg, node.ry_deg, node.rz_deg, node.sx, node.sy, node.sz, true)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Divider

            // 3. One-Click LT Conversion (Line + Tone)
            Column(gap: 6) {
                Text(
                    content: tr! { "zh-Hans" => "LT 转换", "zh-Hant" => "LT 轉換", "en" => "LT Conversion", "ja" => "LT変換", "ko" => "LT 변환" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )

                Flow(gap: 8) {
                    Switch(
                        id: s3d_lt_vec_sw,
                        label: tr! { "zh-Hans" => "提取矢量线稿", "zh-Hant" => "提取向量線稿", "en" => "Vector Lines", "ja" => "ベクター線画", "ko" => "벡터 선화" },
                        value: draft.scene3d_lt_vector_lines,
                        style: checkbox,
                    )
                    Switch(
                        id: s3d_lt_tone_sw,
                        label: tr! { "zh-Hans" => "提取网点阴影", "zh-Hant" => "提取網點陰影", "en" => "Halftone", "ja" => "トーン抽出", "ko" => "스크린톤" },
                        value: draft.scene3d_lt_extract_tone,
                        style: checkbox,
                    )
                }

                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "线宽", "zh-Hant" => "線寬", "en" => "Line Width", "ja" => "線幅", "ko" => "선 굵기" }, style: caption, emphasis: secondary, lines: 1)
                    Spacer
                    Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: draft.scene3d_lt_line_width }, style: code, lines: 1)
                }
                Slider(
                    id: s3d_lt_lw_sl,
                    label: tr! { "zh-Hans" => "线宽", "zh-Hant" => "線寬", "en" => "Line Width", "ja" => "線幅", "ko" => "선 굵기" },
                    label_hidden: true,
                    value: draft.scene3d_lt_line_width,
                    min: 0.5,
                    max: 6.0,
                    step: 0.25,
                )

                if draft.scene3d_lt_extract_tone {
                    Row(gap: 4, align: center) {
                        Text(content: tr! { "zh-Hans" => "网点阶数", "zh-Hant" => "網點階數", "en" => "Levels", "ja" => "階調", "ko" => "단계" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        if draft.scene3d_lt_tone_levels == 2 {
                            Button(id: s3d_lt_lv2_on, label: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, font_size: 11, lines: 1) } => draft.scene3d_lt_tone_levels.set(2)
                        } else {
                            Button(id: s3d_lt_lv2_off, label: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, font_size: 11, lines: 1) } => draft.scene3d_lt_tone_levels.set(2)
                        }
                        if draft.scene3d_lt_tone_levels == 3 {
                            Button(id: s3d_lt_lv3_on, label: tr! { "zh-Hans" => "3", "zh-Hant" => "3", "en" => "3", "ja" => "3", "ko" => "3" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "3", "zh-Hant" => "3", "en" => "3", "ja" => "3", "ko" => "3" }, font_size: 11, lines: 1) } => draft.scene3d_lt_tone_levels.set(3)
                        } else {
                            Button(id: s3d_lt_lv3_off, label: tr! { "zh-Hans" => "3", "zh-Hant" => "3", "en" => "3", "ja" => "3", "ko" => "3" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "3", "zh-Hant" => "3", "en" => "3", "ja" => "3", "ko" => "3" }, font_size: 11, lines: 1) } => draft.scene3d_lt_tone_levels.set(3)
                        }
                        if draft.scene3d_lt_tone_levels == 4 {
                            Button(id: s3d_lt_lv4_on, label: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, font_size: 11, lines: 1) } => draft.scene3d_lt_tone_levels.set(4)
                        } else {
                            Button(id: s3d_lt_lv4_off, label: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, font_size: 11, lines: 1) } => draft.scene3d_lt_tone_levels.set(4)
                        }
                        if draft.scene3d_lt_tone_levels == 5 {
                            Button(id: s3d_lt_lv5_on, label: tr! { "zh-Hans" => "5", "zh-Hant" => "5", "en" => "5", "ja" => "5", "ko" => "5" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "5", "zh-Hant" => "5", "en" => "5", "ja" => "5", "ko" => "5" }, font_size: 11, lines: 1) } => draft.scene3d_lt_tone_levels.set(5)
                        } else {
                            Button(id: s3d_lt_lv5_off, label: tr! { "zh-Hans" => "5", "zh-Hant" => "5", "en" => "5", "ja" => "5", "ko" => "5" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "5", "zh-Hant" => "5", "en" => "5", "ja" => "5", "ko" => "5" }, font_size: 11, lines: 1) } => draft.scene3d_lt_tone_levels.set(5)
                        }
                        if draft.scene3d_lt_tone_levels == 6 {
                            Button(id: s3d_lt_lv6_on, label: tr! { "zh-Hans" => "6", "zh-Hant" => "6", "en" => "6", "ja" => "6", "ko" => "6" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "6", "zh-Hant" => "6", "en" => "6", "ja" => "6", "ko" => "6" }, font_size: 11, lines: 1) } => draft.scene3d_lt_tone_levels.set(6)
                        } else {
                            Button(id: s3d_lt_lv6_off, label: tr! { "zh-Hans" => "6", "zh-Hant" => "6", "en" => "6", "ja" => "6", "ko" => "6" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "6", "zh-Hant" => "6", "en" => "6", "ja" => "6", "ko" => "6" }, font_size: 11, lines: 1) } => draft.scene3d_lt_tone_levels.set(6)
                        }
                    }

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "线数 LPI", "zh-Hant" => "線數 LPI", "en" => "LPI", "ja" => "線数 LPI", "ko" => "선밀도 LPI" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: draft.scene3d_lt_tone_lpi }, style: code, lines: 1)
                    }
                    Slider(id: s3d_lt_lpi_sl, label: tr! { "zh-Hans" => "线数 LPI", "zh-Hant" => "線數 LPI", "en" => "LPI", "ja" => "線数 LPI", "ko" => "선밀도 LPI" }, label_hidden: true, value: draft.scene3d_lt_tone_lpi, min: 15.0, max: 120.0, step: 5.0)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: draft.scene3d_lt_tone_angle }, style: code, lines: 1)
                    }
                    Slider(id: s3d_lt_ang_sl, label: tr! { "zh-Hans" => "网点角度", "zh-Hant" => "網點角度", "en" => "Tone Angle", "ja" => "トーン角度", "ko" => "톤 각도" }, label_hidden: true, value: draft.scene3d_lt_tone_angle, min: 0.0, max: 90.0, step: 5.0)

                    Row(gap: 3) {
                        if draft.scene3d_lt_dot_style == "circle" {
                            Button(id: s3d_lt_st_cir_on, label: tr! { "zh-Hans" => "圆点", "zh-Hant" => "圓點", "en" => "Dot", "ja" => "円", "ko" => "원점" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "圆点", "zh-Hant" => "圓點", "en" => "Dot", "ja" => "円", "ko" => "원점" }, font_size: 11, lines: 1) } => draft.scene3d_lt_dot_style.set("circle")
                        } else {
                            Button(id: s3d_lt_st_cir_off, label: tr! { "zh-Hans" => "圆点", "zh-Hant" => "圓點", "en" => "Dot", "ja" => "円", "ko" => "원점" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "圆点", "zh-Hant" => "圓點", "en" => "Dot", "ja" => "円", "ko" => "원점" }, font_size: 11, lines: 1) } => draft.scene3d_lt_dot_style.set("circle")
                        }
                        if draft.scene3d_lt_dot_style == "line" {
                            Button(id: s3d_lt_st_lin_on, label: tr! { "zh-Hans" => "线网", "zh-Hant" => "線網", "en" => "Line", "ja" => "線", "ko" => "선형" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "线网", "zh-Hant" => "線網", "en" => "Line", "ja" => "線", "ko" => "선형" }, font_size: 11, lines: 1) } => draft.scene3d_lt_dot_style.set("line")
                        } else {
                            Button(id: s3d_lt_st_lin_off, label: tr! { "zh-Hans" => "线网", "zh-Hant" => "線網", "en" => "Line", "ja" => "線", "ko" => "선형" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "线网", "zh-Hant" => "線網", "en" => "Line", "ja" => "線", "ko" => "선형" }, font_size: 11, lines: 1) } => draft.scene3d_lt_dot_style.set("line")
                        }
                        if draft.scene3d_lt_dot_style == "cross" {
                            Button(id: s3d_lt_st_crs_on, label: tr! { "zh-Hans" => "交叉", "zh-Hant" => "交叉", "en" => "Cross", "ja" => "クロス", "ko" => "교차" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "交叉", "zh-Hant" => "交叉", "en" => "Cross", "ja" => "クロス", "ko" => "교차" }, font_size: 11, lines: 1) } => draft.scene3d_lt_dot_style.set("cross")
                        } else {
                            Button(id: s3d_lt_st_crs_off, label: tr! { "zh-Hans" => "交叉", "zh-Hant" => "交叉", "en" => "Cross", "ja" => "クロス", "ko" => "교차" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "交叉", "zh-Hant" => "交叉", "en" => "Cross", "ja" => "クロス", "ko" => "교차" }, font_size: 11, lines: 1) } => draft.scene3d_lt_dot_style.set("cross")
                        }
                    }
                }

                Button(
                    id: s3d_lt_convert_btn,
                    label: tr! { "zh-Hans" => "生成线稿与网点层", "zh-Hant" => "生成線稿與網點層", "en" => "Generate Line & Tone", "ja" => "線画・トーン層を生成", "ko" => "선화 및 톤 레이어 생성" },
                    width: fill,
                    height: 26,
                    variant: sharp_primary,
                ) {
                    Text(content: tr! { "zh-Hans" => "生成线稿与网点层", "zh-Hant" => "生成線稿與網點層", "en" => "Generate Line & Tone", "ja" => "線画・トーン層を生成", "ko" => "선화 및 톤 레이어 생성" }, font_size: 12, lines: 1)
                } => app.scene3d_convert_lt(
                    draft.scene3d_lt_edge_thresh,
                    draft.scene3d_lt_normal_thresh,
                    draft.scene3d_lt_line_width,
                    draft.scene3d_lt_vector_lines,
                    draft.scene3d_lt_extract_tone,
                    draft.scene3d_lt_tone_levels,
                    draft.scene3d_lt_tone_lpi,
                    draft.scene3d_lt_tone_angle,
                    draft.scene3d_lt_dot_style,
                )
            }
        }
    }
}
