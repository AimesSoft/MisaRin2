//! Generic 3D Layer canvas HUD launcher strip and collapsible inspector panel.

use crate::state::StudioDraft;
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
                    if app.active_scene3d.panel_expanded {
                        scene3d_inspector_panel(app: app)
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
                                "zh-Hans" => "缺少 3D 资产插件：{plugin}",
                                "zh-Hant" => "缺少 3D 資產外掛：{plugin}",
                                "en" => "Missing 3D plugin: {plugin}",
                                "ja" => "3Dアセットプラグイン不足：{plugin}",
                                "ko" => "3D 자산 플러그인 없음: {plugin}";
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
                                "ja" => "3Dモデルアセットが見つかりません",
                                "ko" => "3D 모델 자산 없음"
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
                        height: 22,
                        variant: sharp_btn,
                    ) => app.scene3d_rasterize_layer(app.active_scene3d.layer_id)
                }
            }
            Spacer
        }
    }
}

/// Compact single-row launcher strip docked at the top of the canvas.
#[component]
fn scene3d_quick_launcher_bar(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 6, padding_x: 8, padding_y: 5, align: center) {
                // Paint / Orbit two-state toggle
                Stack(variant: view_group_frame) {
                    Row(gap: 0, align: center) {
                        if !app.active_scene3d.orbit_mode {
                            Button(
                                id: s3d_mode_paint_on,
                                label: tr! {
                                    "zh-Hans" => "绘制",
                                    "zh-Hant" => "繪製",
                                    "en" => "Paint",
                                    "ja" => "描画",
                                    "ko" => "그리기"
                                },
                                height: 22,
                                variant: view_toggle_active,
                            ) => app.scene3d_set_orbit_mode(false)
                            Button(
                                id: s3d_mode_orbit_off,
                                label: tr! {
                                    "zh-Hans" => "旋转",
                                    "zh-Hant" => "旋轉",
                                    "en" => "Orbit",
                                    "ja" => "回転",
                                    "ko" => "회전"
                                },
                                height: 22,
                                variant: view_toggle_idle,
                            ) => app.scene3d_set_orbit_mode(true)
                        } else {
                            Button(
                                id: s3d_mode_paint_off,
                                label: tr! {
                                    "zh-Hans" => "绘制",
                                    "zh-Hant" => "繪製",
                                    "en" => "Paint",
                                    "ja" => "描画",
                                    "ko" => "그리기"
                                },
                                height: 22,
                                variant: view_toggle_idle,
                            ) => app.scene3d_set_orbit_mode(false)
                            Button(
                                id: s3d_mode_orbit_on,
                                label: tr! {
                                    "zh-Hans" => "旋转",
                                    "zh-Hant" => "旋轉",
                                    "en" => "Orbit",
                                    "ja" => "回転",
                                    "ko" => "회전"
                                },
                                height: 22,
                                variant: view_toggle_active,
                            ) => app.scene3d_set_orbit_mode(true)
                        }
                    }
                }

                // Quick camera presets + reset
                Row(gap: 3, align: center) {
                    ForEach(items: app.active_scene3d.camera_presets, key: id) |preset| {
                        Button(
                            id: s3d_cam_preset_btn,
                            label: preset.label,
                            height: 22,
                            variant: sharp_micro,
                        ) => app.scene3d_apply_camera_preset(preset.id)
                    }
                    Button(
                        id: s3d_cam_reset_btn,
                        label: tr! {
                            "zh-Hans" => "复位",
                            "zh-Hant" => "重設",
                            "en" => "Reset",
                            "ja" => "リセット",
                            "ko" => "초기화"
                        },
                        height: 22,
                        variant: sharp_micro,
                    ) => app.scene3d_apply_camera_preset("reset")
                }

                // Core toggles & quick actions
                Row(gap: 4, align: center) {
                    if app.active_scene3d.symmetry_x {
                        Button(
                            id: s3d_sym_on,
                            label: tr! {
                                "zh-Hans" => "对称",
                                "zh-Hant" => "對稱",
                                "en" => "Symmetry",
                                "ja" => "対称",
                                "ko" => "대칭"
                            },
                            height: 22,
                            variant: view_toggle_active,
                        ) => app.scene3d_set_symmetry_x(false)
                    } else {
                        Button(
                            id: s3d_sym_off,
                            label: tr! {
                                "zh-Hans" => "对称",
                                "zh-Hant" => "對稱",
                                "en" => "Symmetry",
                                "ja" => "対称",
                                "ko" => "대칭"
                            },
                            height: 22,
                            variant: sharp_micro,
                        ) => app.scene3d_set_symmetry_x(true)
                    }

                    if app.active_scene3d.guide_mode == 0 {
                        Button(
                            id: s3d_guide_cycle_0,
                            label: tr! {
                                "zh-Hans" => "参考线",
                                "zh-Hant" => "參考線",
                                "en" => "Guide",
                                "ja" => "ガイド",
                                "ko" => "가이드"
                            },
                            height: 22,
                            variant: sharp_micro,
                        ) => app.scene3d_set_guide(
                            1,
                            app.active_scene3d.guide_opacity,
                            app.active_scene3d.guide_above_paint,
                        )
                    } else if app.active_scene3d.guide_mode == 1 {
                        Button(
                            id: s3d_guide_cycle_1,
                            label: tr! {
                                "zh-Hans" => "结构线",
                                "zh-Hant" => "結構線",
                                "en" => "Lines",
                                "ja" => "構造線",
                                "ko" => "구조선"
                            },
                            height: 22,
                            variant: view_toggle_active,
                        ) => app.scene3d_set_guide(
                            2,
                            app.active_scene3d.guide_opacity,
                            app.active_scene3d.guide_above_paint,
                        )
                    } else if app.active_scene3d.guide_mode == 2 {
                        Button(
                            id: s3d_guide_cycle_2,
                            label: tr! {
                                "zh-Hans" => "块面",
                                "zh-Hant" => "塊面",
                                "en" => "Planes",
                                "ja" => "面分割",
                                "ko" => "면 분할"
                            },
                            height: 22,
                            variant: view_toggle_active,
                        ) => app.scene3d_set_guide(
                            3,
                            app.active_scene3d.guide_opacity,
                            app.active_scene3d.guide_above_paint,
                        )
                    } else {
                        Button(
                            id: s3d_guide_cycle_3,
                            label: tr! {
                                "zh-Hans" => "全显",
                                "zh-Hant" => "全顯",
                                "en" => "All Guides",
                                "ja" => "全ガイド",
                                "ko" => "전체 가이드"
                            },
                            height: 22,
                            variant: view_toggle_active,
                        ) => app.scene3d_set_guide(
                            0,
                            app.active_scene3d.guide_opacity,
                            app.active_scene3d.guide_above_paint,
                        )
                    }

                    if app.active_scene3d.show_outline {
                        Button(
                            id: s3d_outline_on,
                            label: tr! {
                                "zh-Hans" => "描边",
                                "zh-Hant" => "描邊",
                                "en" => "Outline",
                                "ja" => "輪郭線",
                                "ko" => "외곽선"
                            },
                            height: 22,
                            variant: view_toggle_active,
                        ) => app.scene3d_set_outline(false, app.active_scene3d.outline_width)
                    } else {
                        Button(
                            id: s3d_outline_off,
                            label: tr! {
                                "zh-Hans" => "描边",
                                "zh-Hant" => "描邊",
                                "en" => "Outline",
                                "ja" => "輪郭線",
                                "ko" => "외곽선"
                            },
                            height: 22,
                            variant: sharp_micro,
                        ) => app.scene3d_set_outline(true, app.active_scene3d.outline_width)
                    }

                    Button(
                        id: s3d_sync_persp,
                        label: tr! {
                            "zh-Hans" => "透视尺",
                            "zh-Hant" => "透視尺",
                            "en" => "Perspective",
                            "ja" => "パース定規",
                            "ko" => "투시 자"
                        },
                        height: 22,
                        variant: sharp_micro,
                    ) => app.scene3d_sync_perspective_guide()

                    Button(
                        id: s3d_rasterize_btn,
                        label: tr! {
                            "zh-Hans" => "栅格化",
                            "zh-Hant" => "柵格化",
                            "en" => "Rasterize",
                            "ja" => "ラスタライズ",
                            "ko" => "래스터화"
                        },
                        height: 22,
                        variant: sharp_micro,
                    ) => app.scene3d_rasterize_layer(app.active_scene3d.layer_id)
                }

                Spacer

                if app.active_scene3d.panel_expanded {
                    Button(
                        id: s3d_panel_collapse,
                        label: tr! {
                            "zh-Hans" => "收起",
                            "zh-Hant" => "收起",
                            "en" => "Hide",
                            "ja" => "閉じる",
                            "ko" => "접기"
                        },
                        height: 22,
                        variant: view_toggle_active,
                    ) => app.scene3d_toggle_panel_expanded()
                } else {
                    Button(
                        id: s3d_panel_expand,
                        label: tr! {
                            "zh-Hans" => "更多",
                            "zh-Hant" => "更多",
                            "en" => "More",
                            "ja" => "詳細",
                            "ko" => "더보기"
                        },
                        height: 22,
                        variant: sharp_micro,
                    ) => app.scene3d_toggle_panel_expanded()
                }
            }
        }
    }
}

/// Top-right non-modal inspector panel for 3D camera, shading/lighting, guides, and paint sublayers.
#[component]
fn scene3d_inspector_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 0, align: top) {
            Spacer
            Stack(variant: hud_panel, width: 316) {
                if !draft.scrub_scene3d_fov_active {
                    Watch(value: app.active_scene3d.fov_deg) => draft.scrub_scene3d_fov.set(app.active_scene3d.fov_deg)
                }
                if !draft.scrub_scene3d_dist_active {
                    Watch(value: app.active_scene3d.distance) => draft.scrub_scene3d_dist.set(app.active_scene3d.distance)
                }

                Column(gap: 10, padding_x: 10, padding_y: 8) {
                    // 1. Camera & Perspective
                    Column(gap: 6) {
                        Row(gap: 6, align: center) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "相机与透视",
                                    "zh-Hant" => "相機與透視",
                                    "en" => "Camera",
                                    "ja" => "カメラ",
                                    "ko" => "카메라"
                                },
                                style: caption,
                                bold: true,
                                lines: 1,
                            )
                            Spacer
                            Text(
                                content: app.active_scene3d.asset_display_name,
                                style: caption2,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }

                        // FOV Scrub Track (15..=85)
                        Row(gap: 6, align: center) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "焦距",
                                    "zh-Hant" => "焦距",
                                    "en" => "FOV",
                                    "ja" => "画角",
                                    "ko" => "화각"
                                },
                                style: caption,
                                emphasis: secondary,
                                lines: 1,
                            )
                            Spacer
                            Stack(width: 230, height: 24) {
                                if draft.scrub_scene3d_fov_active {
                                    Stack(variant: scrub_box_active, width: 230, height: 24) {}
                                } else {
                                    Stack(variant: scrub_box, width: 230, height: 24) {}
                                }
                                Swipe(
                                    id: s3d_fov_swipe,
                                    label: tr! {
                                        "zh-Hans" => "焦距 FOV",
                                        "zh-Hant" => "焦距 FOV",
                                        "en" => "FOV",
                                        "ja" => "画角 FOV",
                                        "ko" => "화각 FOV"
                                    },
                                    value: draft.scrub_scene3d_fov,
                                    min: 15.0,
                                    max: 85.0,
                                    axis: horizontal,
                                    track: true,
                                    continuous: true,
                                    active: draft.scrub_scene3d_fov_active,
                                ) {
                                    OnCommit => app.scene3d_commit_camera(
                                        app.active_scene3d.yaw_deg,
                                        app.active_scene3d.pitch_deg,
                                        app.active_scene3d.roll_deg,
                                        draft.scrub_scene3d_fov,
                                        app.active_scene3d.distance,
                                        app.active_scene3d.pan_x,
                                        app.active_scene3d.pan_y,
                                    )
                                    Row(gap: 6, padding_x: 8, width: 230, height: 24, align: center) {
                                        Stack(width: 156, height: 4) {
                                            Progress(
                                                value: draft.scrub_scene3d_fov,
                                                total: 85.0,
                                                style: bar,
                                            )
                                        }
                                        Spacer
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "{v}°",
                                                "zh-Hant" => "{v}°",
                                                "en" => "{v}°",
                                                "ja" => "{v}°",
                                                "ko" => "{v}°";
                                                v: app.active_scene3d.fov_deg
                                            },
                                            style: code,
                                            lines: 1,
                                        )
                                    }
                                } => app.scene3d_preview_camera(
                                    app.active_scene3d.yaw_deg,
                                    app.active_scene3d.pitch_deg,
                                    app.active_scene3d.roll_deg,
                                    draft.scrub_scene3d_fov,
                                    app.active_scene3d.distance,
                                    app.active_scene3d.pan_x,
                                    app.active_scene3d.pan_y,
                                )
                            }
                        }

                        // Camera Distance Scrub Track (0.5..=12.0)
                        Row(gap: 6, align: center) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "距离",
                                    "zh-Hant" => "距離",
                                    "en" => "Distance",
                                    "ja" => "距離",
                                    "ko" => "거리"
                                },
                                style: caption,
                                emphasis: secondary,
                                lines: 1,
                            )
                            Spacer
                            Stack(width: 230, height: 24) {
                                if draft.scrub_scene3d_dist_active {
                                    Stack(variant: scrub_box_active, width: 230, height: 24) {}
                                } else {
                                    Stack(variant: scrub_box, width: 230, height: 24) {}
                                }
                                Swipe(
                                    id: s3d_dist_swipe,
                                    label: tr! {
                                        "zh-Hans" => "相机距离",
                                        "zh-Hant" => "相機距離",
                                        "en" => "Distance",
                                        "ja" => "カメラ距離",
                                        "ko" => "카메라 거리"
                                    },
                                    value: draft.scrub_scene3d_dist,
                                    min: 0.5,
                                    max: 12.0,
                                    axis: horizontal,
                                    track: true,
                                    continuous: true,
                                    active: draft.scrub_scene3d_dist_active,
                                ) {
                                    OnCommit => app.scene3d_commit_camera(
                                        app.active_scene3d.yaw_deg,
                                        app.active_scene3d.pitch_deg,
                                        app.active_scene3d.roll_deg,
                                        app.active_scene3d.fov_deg,
                                        draft.scrub_scene3d_dist,
                                        app.active_scene3d.pan_x,
                                        app.active_scene3d.pan_y,
                                    )
                                    Row(gap: 6, padding_x: 8, width: 230, height: 24, align: center) {
                                        Stack(width: 156, height: 4) {
                                            Progress(
                                                value: draft.scrub_scene3d_dist,
                                                total: 12.0,
                                                style: bar,
                                            )
                                        }
                                        Spacer
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "{v}",
                                                "zh-Hant" => "{v}",
                                                "en" => "{v}",
                                                "ja" => "{v}",
                                                "ko" => "{v}";
                                                v: app.active_scene3d.distance
                                            },
                                            style: code,
                                            lines: 1,
                                        )
                                    }
                                } => app.scene3d_preview_camera(
                                    app.active_scene3d.yaw_deg,
                                    app.active_scene3d.pitch_deg,
                                    app.active_scene3d.roll_deg,
                                    app.active_scene3d.fov_deg,
                                    draft.scrub_scene3d_dist,
                                    app.active_scene3d.pan_x,
                                    app.active_scene3d.pan_y,
                                )
                            }
                        }
                    }

                    Divider

                    // 2. Shading & Lighting
                    Column(gap: 6) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "着色与打光",
                                "zh-Hant" => "著色與打光",
                                "en" => "Shading & Lighting",
                                "ja" => "シェーディング・照明",
                                "ko" => "셰이딩 및 조명"
                            },
                            style: caption,
                            bold: true,
                            lines: 1,
                        )

                        // Shading modes: 0 Cel, 1 Sketch, 2 Sculpt, 3 Shaded
                        Row(gap: 4, align: center) {
                            if app.active_scene3d.shading_mode == 0 {
                                Button(
                                    id: s3d_shade_cel_on,
                                    label: tr! { "zh-Hans" => "赛璐璐", "zh-Hant" => "賽璐璐", "en" => "Cel", "ja" => "セル", "ko" => "셀" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_shading_mode(0)
                            } else {
                                Button(
                                    id: s3d_shade_cel_off,
                                    label: tr! { "zh-Hans" => "赛璐璐", "zh-Hant" => "賽璐璐", "en" => "Cel", "ja" => "セル", "ko" => "셀" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_shading_mode(0)
                            }

                            if app.active_scene3d.shading_mode == 1 {
                                Button(
                                    id: s3d_shade_sketch_on,
                                    label: tr! { "zh-Hans" => "素描", "zh-Hant" => "素描", "en" => "Sketch", "ja" => "スケッチ", "ko" => "스케치" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_shading_mode(1)
                            } else {
                                Button(
                                    id: s3d_shade_sketch_off,
                                    label: tr! { "zh-Hans" => "素描", "zh-Hant" => "素描", "en" => "Sketch", "ja" => "スケッチ", "ko" => "스케치" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_shading_mode(1)
                            }

                            if app.active_scene3d.shading_mode == 2 {
                                Button(
                                    id: s3d_shade_sculpt_on,
                                    label: tr! { "zh-Hans" => "雕塑", "zh-Hant" => "雕塑", "en" => "Sculpt", "ja" => "彫刻", "ko" => "조각" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_shading_mode(2)
                            } else {
                                Button(
                                    id: s3d_shade_sculpt_off,
                                    label: tr! { "zh-Hans" => "雕塑", "zh-Hant" => "雕塑", "en" => "Sculpt", "ja" => "彫刻", "ko" => "조각" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_shading_mode(2)
                            }

                            if app.active_scene3d.shading_mode == 3 {
                                Button(
                                    id: s3d_shade_shaded_on,
                                    label: tr! { "zh-Hans" => "柔和", "zh-Hant" => "柔和", "en" => "Shaded", "ja" => "標準", "ko" => "부드럽게" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_shading_mode(3)
                            } else {
                                Button(
                                    id: s3d_shade_shaded_off,
                                    label: tr! { "zh-Hans" => "柔和", "zh-Hant" => "柔和", "en" => "Shaded", "ja" => "標準", "ko" => "부드럽게" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_shading_mode(3)
                            }
                        }

                        // Lighting presets: 0..=5
                        Flow(gap: 4) {
                            if app.active_scene3d.light_preset == 0 {
                                Button(
                                    id: s3d_light_0_on,
                                    label: tr! { "zh-Hans" => "日光", "zh-Hant" => "日光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_light_preset(0)
                            } else {
                                Button(
                                    id: s3d_light_0_off,
                                    label: tr! { "zh-Hans" => "日光", "zh-Hant" => "日光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_light_preset(0)
                            }

                            if app.active_scene3d.light_preset == 1 {
                                Button(
                                    id: s3d_light_1_on,
                                    label: tr! { "zh-Hans" => "棚拍", "zh-Hant" => "棚拍", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_light_preset(1)
                            } else {
                                Button(
                                    id: s3d_light_1_off,
                                    label: tr! { "zh-Hans" => "棚拍", "zh-Hant" => "棚拍", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_light_preset(1)
                            }

                            if app.active_scene3d.light_preset == 2 {
                                Button(
                                    id: s3d_light_2_on,
                                    label: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Backlight", "ja" => "逆光", "ko" => "역광" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_light_preset(2)
                            } else {
                                Button(
                                    id: s3d_light_2_off,
                                    label: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Backlight", "ja" => "逆光", "ko" => "역광" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_light_preset(2)
                            }

                            if app.active_scene3d.light_preset == 3 {
                                Button(
                                    id: s3d_light_3_on,
                                    label: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_light_preset(3)
                            } else {
                                Button(
                                    id: s3d_light_3_off,
                                    label: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_light_preset(3)
                            }

                            if app.active_scene3d.light_preset == 4 {
                                Button(
                                    id: s3d_light_4_on,
                                    label: tr! { "zh-Hans" => "月光", "zh-Hant" => "月光", "en" => "Moonlight", "ja" => "月光", "ko" => "달빛" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_light_preset(4)
                            } else {
                                Button(
                                    id: s3d_light_4_off,
                                    label: tr! { "zh-Hans" => "月光", "zh-Hant" => "月光", "en" => "Moonlight", "ja" => "月光", "ko" => "달빛" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_light_preset(4)
                            }

                            if app.active_scene3d.light_preset == 5 {
                                Button(
                                    id: s3d_light_5_on,
                                    label: tr! { "zh-Hans" => "霓虹", "zh-Hant" => "霓虹", "en" => "Neon", "ja" => "ネオン", "ko" => "네온" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_light_preset(5)
                            } else {
                                Button(
                                    id: s3d_light_5_off,
                                    label: tr! { "zh-Hans" => "霓虹", "zh-Hant" => "霓虹", "en" => "Neon", "ja" => "ネオン", "ko" => "네온" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_light_preset(5)
                            }
                        }

                        Flow(gap: 8) {
                            Switch(
                                id: s3d_base_tex_sw,
                                label: tr! {
                                    "zh-Hans" => "底模贴图",
                                    "zh-Hant" => "底模貼圖",
                                    "en" => "Base Texture",
                                    "ja" => "ベーステクスチャ",
                                    "ko" => "기본 텍스처"
                                },
                                checked: app.active_scene3d.show_base_texture,
                                style: checkbox,
                            ) => app.scene3d_set_base_texture(app.active_scene3d.show_base_texture)

                            Switch(
                                id: s3d_shading_sw,
                                label: tr! {
                                    "zh-Hans" => "阴影光照",
                                    "zh-Hant" => "陰影光照",
                                    "en" => "Shading",
                                    "ja" => "陰影・照明",
                                    "ko" => "음영 및 조명"
                                },
                                checked: app.active_scene3d.show_shading,
                                style: checkbox,
                            ) => app.scene3d_set_shading(app.active_scene3d.show_shading)
                        }

                        if app.active_scene3d.has_view_morphs {
                            Row(gap: 6, align: center) {
                                Switch(
                                    id: s3d_view_morph_sw,
                                    label: tr! {
                                        "zh-Hans" => "视角形变",
                                        "zh-Hant" => "視角形變",
                                        "en" => "View Morph",
                                        "ja" => "視点モーフ",
                                        "ko" => "시점 모프"
                                    },
                                    checked: app.active_scene3d.view_morph_enabled,
                                    style: checkbox,
                                ) => app.scene3d_set_view_morph(
                                    app.active_scene3d.view_morph_enabled,
                                    app.active_scene3d.view_morph_strength,
                                )
                                Spacer
                                if app.active_scene3d.view_morph_enabled {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "{v}",
                                            "zh-Hant" => "{v}",
                                            "en" => "{v}",
                                            "ja" => "{v}",
                                            "ko" => "{v}";
                                            v: app.active_scene3d.view_morph_strength
                                        },
                                        style: code,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            }
                            if app.active_scene3d.view_morph_enabled {
                                Slider(
                                    id: s3d_view_morph_sl,
                                    label: tr! {
                                        "zh-Hans" => "视角形变强度",
                                        "zh-Hant" => "視角形變強度",
                                        "en" => "View Morph Strength",
                                        "ja" => "視点モーフ強度",
                                        "ko" => "시점 모프 강도"
                                    },
                                    label_hidden: true,
                                    current: app.active_scene3d.view_morph_strength,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.05,
                                ) => app.scene3d_set_view_morph(
                                    app.active_scene3d.view_morph_enabled,
                                    app.active_scene3d.view_morph_strength,
                                )
                            }
                        }
                    }

                    Divider

                    // 3. Drawing Guides
                    Column(gap: 6) {
                        Row(gap: 6, align: center) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "作画参考线",
                                    "zh-Hant" => "作畫參考線",
                                    "en" => "Guides",
                                    "ja" => "作画ガイド",
                                    "ko" => "작화 가이드"
                                },
                                style: caption,
                                bold: true,
                                lines: 1,
                            )
                            Spacer
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{p}%",
                                    "zh-Hant" => "{p}%",
                                    "en" => "{p}%",
                                    "ja" => "{p}%",
                                    "ko" => "{p}%";
                                    p: app.active_scene3d.guide_opacity_pct
                                },
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }

                        Row(gap: 4, align: center) {
                            if app.active_scene3d.guide_mode == 0 {
                                Button(
                                    id: s3d_gm_0_on,
                                    label: tr! { "zh-Hans" => "关", "zh-Hant" => "關", "en" => "Off", "ja" => "オフ", "ko" => "끔" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_guide(0, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                            } else {
                                Button(
                                    id: s3d_gm_0_off,
                                    label: tr! { "zh-Hans" => "关", "zh-Hant" => "關", "en" => "Off", "ja" => "オフ", "ko" => "끔" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_guide(0, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                            }

                            if app.active_scene3d.guide_mode == 1 {
                                Button(
                                    id: s3d_gm_1_on,
                                    label: tr! { "zh-Hans" => "结构", "zh-Hant" => "結構", "en" => "Lines", "ja" => "構造線", "ko" => "구조선" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_guide(1, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                            } else {
                                Button(
                                    id: s3d_gm_1_off,
                                    label: tr! { "zh-Hans" => "结构", "zh-Hant" => "結構", "en" => "Lines", "ja" => "構造線", "ko" => "구조선" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_guide(1, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                            }

                            if app.active_scene3d.guide_mode == 2 {
                                Button(
                                    id: s3d_gm_2_on,
                                    label: tr! { "zh-Hans" => "块面", "zh-Hant" => "塊面", "en" => "Planes", "ja" => "面分割", "ko" => "면 분할" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_guide(2, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                            } else {
                                Button(
                                    id: s3d_gm_2_off,
                                    label: tr! { "zh-Hans" => "块面", "zh-Hant" => "塊面", "en" => "Planes", "ja" => "面分割", "ko" => "면 분할" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_guide(2, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                            }

                            if app.active_scene3d.guide_mode == 3 {
                                Button(
                                    id: s3d_gm_3_on,
                                    label: tr! { "zh-Hans" => "全显", "zh-Hant" => "全顯", "en" => "Both", "ja" => "全表示", "ko" => "모두" },
                                    height: 22,
                                    variant: view_toggle_active,
                                ) => app.scene3d_set_guide(3, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                            } else {
                                Button(
                                    id: s3d_gm_3_off,
                                    label: tr! { "zh-Hans" => "全显", "zh-Hant" => "全顯", "en" => "Both", "ja" => "全表示", "ko" => "모두" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) => app.scene3d_set_guide(3, app.active_scene3d.guide_opacity, app.active_scene3d.guide_above_paint)
                            }
                        }

                        Slider(
                            id: s3d_guide_op_sl,
                            label: tr! {
                                "zh-Hans" => "参考线不透明度",
                                "zh-Hant" => "參考線不透明度",
                                "en" => "Guide Opacity",
                                "ja" => "ガイド不透明度",
                                "ko" => "가이드 불투명도"
                            },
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

                        Switch(
                            id: s3d_guide_above_sw,
                            label: tr! {
                                "zh-Hans" => "参考线置顶",
                                "zh-Hant" => "參考線置頂",
                                "en" => "Guides Above Paint",
                                "ja" => "ガイドを前面表示",
                                "ko" => "가이드 맨 위로"
                            },
                            checked: app.active_scene3d.guide_above_paint,
                            style: checkbox,
                        ) => app.scene3d_set_guide(
                            app.active_scene3d.guide_mode,
                            app.active_scene3d.guide_opacity,
                            app.active_scene3d.guide_above_paint,
                        )
                    }

                    Divider

                    // 4. UV Paint Sublayers
                    Column(gap: 6) {
                        Row(gap: 4, align: center) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "自绘子层",
                                    "zh-Hant" => "自繪子層",
                                    "en" => "Paint Sublayers",
                                    "ja" => "ペイント層",
                                    "ko" => "페인트 하위 레이어"
                                },
                                style: caption,
                                bold: true,
                                lines: 1,
                            )
                            Spacer
                            Button(
                                id: s3d_sub_add,
                                label: tr! {
                                    "zh-Hans" => "新建",
                                    "zh-Hant" => "新建",
                                    "en" => "New",
                                    "ja" => "新規",
                                    "ko" => "새로 만들기"
                                },
                                height: 22,
                                variant: sharp_micro,
                            ) => app.scene3d_add_paint_sublayer("")
                            Button(
                                id: s3d_sub_import_png,
                                label: tr! {
                                    "zh-Hans" => "导入 PNG…",
                                    "zh-Hant" => "匯入 PNG…",
                                    "en" => "Import PNG…",
                                    "ja" => "PNG読込…",
                                    "ko" => "PNG 가져오기…"
                                },
                                height: 22,
                                pick: draft.scene3d_sublayer_png_file,
                                files: ".png picture",
                                variant: sharp_micro,
                            ) => draft.scene3d_sublayer_png_pick_trigger.add(1)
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
                                                    height: 22,
                                                    variant: layer_name_active,
                                                ) => app.scene3d_select_paint_sublayer(sub.id)
                                                Spacer
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => "{p}%",
                                                        "zh-Hant" => "{p}%",
                                                        "en" => "{p}%",
                                                        "ja" => "{p}%",
                                                        "ko" => "{p}%";
                                                        p: sub.opacity_pct
                                                    },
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
                                                    label: tr! { "zh-Hans" => "导出", "zh-Hant" => "匯出", "en" => "PNG", "ja" => "書出", "ko" => "내보내기" },
                                                    height: 20,
                                                    save: draft.scene3d_export_sublayer_png_path,
                                                    suggested_name: tr! {
                                                        "zh-Hans" => "paint_sublayer.png",
                                                        "zh-Hant" => "paint_sublayer.png",
                                                        "en" => "paint_sublayer.png",
                                                        "ja" => "paint_sublayer.png",
                                                        "ko" => "paint_sublayer.png"
                                                    },
                                                    variant: sharp_micro,
                                                ) => app.scene3d_export_paint_sublayer_png(sub.id, draft.scene3d_export_sublayer_png_path)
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
                                                label: tr! { "zh-Hans" => "子层不透明度", "zh-Hant" => "子層不透明度", "en" => "Sublayer Opacity", "ja" => "不透明度", "ko" => "불투명도" },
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
                                                height: 22,
                                                variant: layer_name_idle,
                                            ) => app.scene3d_select_paint_sublayer(sub.id)
                                            Spacer
                                            Text(
                                                content: tr! {
                                                    "zh-Hans" => "{p}%",
                                                    "zh-Hant" => "{p}%",
                                                    "en" => "{p}%",
                                                    "ja" => "{p}%",
                                                    "ko" => "{p}%";
                                                    p: sub.opacity_pct
                                                },
                                                style: code,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                            IconButton(
                                                id: s3d_sub_clear_i,
                                                icon: "assets/icons/layer_clear.svg",
                                                font_size: 12,
                                                height: 22,
                                                prominence: plain,
                                                variant: sharp_tool,
                                                label: tr! { "zh-Hans" => "清空", "zh-Hant" => "清空", "en" => "Clear", "ja" => "消去", "ko" => "지우기" },
                                            ) => app.scene3d_clear_paint_sublayer(sub.id)
                                            Button(
                                                id: s3d_sub_exp_i,
                                                label: tr! { "zh-Hans" => "导出", "zh-Hant" => "匯出", "en" => "PNG", "ja" => "書出", "ko" => "내보내기" },
                                                height: 20,
                                                save: draft.scene3d_export_sublayer_png_path,
                                                suggested_name: tr! {
                                                    "zh-Hans" => "paint_sublayer.png",
                                                    "zh-Hant" => "paint_sublayer.png",
                                                    "en" => "paint_sublayer.png",
                                                    "ja" => "paint_sublayer.png",
                                                    "ko" => "paint_sublayer.png"
                                                },
                                                variant: sharp_micro,
                                            ) => app.scene3d_export_paint_sublayer_png(sub.id, draft.scene3d_export_sublayer_png_path)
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
                }
            }
        }
    }
}
