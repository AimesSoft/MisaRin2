//! Brush Studio 11-channel dynamics & graphical spline curve editor.

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

/// Full 11-channel Brush Studio dynamics panel with graphical spline curve editor (`NativeView(id: curve_editor)`).
#[component]
pub fn brush_dynamics_editor(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8) {
            // 11-channel switcher bar
            Flow(gap: 4) {
                // 1. Size
                if app.brush_editor_curve_channel == "size" || app.brush_editor_curve_channel == "" {
                    Button(id: be_ch_size_on, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "サイズ", "ko" => "크기" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("size")
                } else {
                    Button(id: be_ch_size_off, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "サイズ", "ko" => "크기" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.size_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "サイズ", "ko" => "크기" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("size")
                }
                // 2. Opacity
                if app.brush_editor_curve_channel == "opacity" {
                    Button(id: be_ch_op_on, label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("opacity")
                } else {
                    Button(id: be_ch_op_off, label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.opacity_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("opacity")
                }
                // 3. Flow
                if app.brush_editor_curve_channel == "flow" {
                    Button(id: be_ch_flow_on, label: tr! { "zh-Hans" => "流量", "zh-Hant" => "流量", "en" => "Flow", "ja" => "流量", "ko" => "흐름" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("flow")
                } else {
                    Button(id: be_ch_flow_off, label: tr! { "zh-Hans" => "流量", "zh-Hant" => "流量", "en" => "Flow", "ja" => "流量", "ko" => "흐름" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.flow_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "流量", "zh-Hant" => "流量", "en" => "Flow", "ja" => "流量", "ko" => "흐름" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("flow")
                }
                // 4. Softness
                if app.brush_editor_curve_channel == "softness" {
                    Button(id: be_ch_soft_on, label: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Softness", "ja" => "柔らかさ", "ko" => "부드러움" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("softness")
                } else {
                    Button(id: be_ch_soft_off, label: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Softness", "ja" => "柔らかさ", "ko" => "부드러움" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.softness_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Softness", "ja" => "柔らかさ", "ko" => "부드러움" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("softness")
                }
                // 5. Rotation
                if app.brush_editor_curve_channel == "rotation" {
                    Button(id: be_ch_rot_on, label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotation", "ja" => "回転", "ko" => "회전" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("rotation")
                } else {
                    Button(id: be_ch_rot_off, label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotation", "ja" => "回転", "ko" => "회전" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.rotation_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotation", "ja" => "回転", "ko" => "회전" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("rotation")
                }
                // 6. Ratio
                if app.brush_editor_curve_channel == "ratio" {
                    Button(id: be_ch_ratio_on, label: tr! { "zh-Hans" => "圆度", "zh-Hant" => "圓度", "en" => "Ratio", "ja" => "比率", "ko" => "비율" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("ratio")
                } else {
                    Button(id: be_ch_ratio_off, label: tr! { "zh-Hans" => "圆度", "zh-Hant" => "圓度", "en" => "Ratio", "ja" => "比率", "ko" => "비율" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.ratio_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "圆度", "zh-Hant" => "圓度", "en" => "Ratio", "ja" => "比率", "ko" => "비율" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("ratio")
                }
                // 7. Spacing
                if app.brush_editor_curve_channel == "spacing" {
                    Button(id: be_ch_sp_on, label: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("spacing")
                } else {
                    Button(id: be_ch_sp_off, label: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.spacing_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("spacing")
                }
                // 8. Scatter
                if app.brush_editor_curve_channel == "scatter" {
                    Button(id: be_ch_sc_on, label: tr! { "zh-Hans" => "散射", "zh-Hant" => "散射", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("scatter")
                } else {
                    Button(id: be_ch_sc_off, label: tr! { "zh-Hans" => "散射", "zh-Hant" => "散射", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.scatter_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "散射", "zh-Hant" => "散射", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("scatter")
                }
                // 9. Hue
                if app.brush_editor_curve_channel == "hue" {
                    Button(id: be_ch_hue_on, label: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("hue")
                } else {
                    Button(id: be_ch_hue_off, label: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.hue_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("hue")
                }
                // 10. Saturation
                if app.brush_editor_curve_channel == "saturation" {
                    Button(id: be_ch_sat_on, label: tr! { "zh-Hans" => "饱和度", "zh-Hant" => "飽和度", "en" => "Saturation", "ja" => "彩度", "ko" => "채도" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("saturation")
                } else {
                    Button(id: be_ch_sat_off, label: tr! { "zh-Hans" => "饱和度", "zh-Hant" => "飽和度", "en" => "Saturation", "ja" => "彩度", "ko" => "채도" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.saturation_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "饱和度", "zh-Hant" => "飽和度", "en" => "Saturation", "ja" => "彩度", "ko" => "채도" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("saturation")
                }
                // 11. Value
                if app.brush_editor_curve_channel == "value" {
                    Button(id: be_ch_val_on, label: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Value", "ja" => "明度", "ko" => "명도" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("value")
                } else {
                    Button(id: be_ch_val_off, label: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Value", "ja" => "明度", "ko" => "명도" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.value_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Value", "ja" => "明度", "ko" => "명도" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("value")
                }
            }

            // Active channel enable switch + sensor & combine mode selectors
            if app.brush_editor_curve_channel == "opacity" {
                Switch(
                    id: be_dyn_op,
                    label: tr! { "zh-Hans" => "启用不透明度动态", "zh-Hant" => "啟用不透明度動態", "en" => "Enable Opacity Dynamics", "ja" => "不透明度動的制御を有効", "ko" => "불투명도 다이나믹 사용" },
                    checked: app.brush_editor_draft.opacity_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("opacity", app.brush_editor_draft.opacity_dynamics_enabled, app.brush_editor_draft.opacity_curve, app.brush_editor_draft.opacity_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "opacity", enabled: app.brush_editor_draft.opacity_dynamics_enabled, curve: app.brush_editor_draft.opacity_curve, sensor: app.brush_editor_draft.opacity_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "flow" {
                Switch(
                    id: be_dyn_flow,
                    label: tr! { "zh-Hans" => "启用流量动态", "zh-Hant" => "啟用流量動態", "en" => "Enable Flow Dynamics", "ja" => "流量動的制御を有効", "ko" => "흐름 다이나믹 사용" },
                    checked: app.brush_editor_draft.flow_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("flow", app.brush_editor_draft.flow_dynamics_enabled, app.brush_editor_draft.flow_curve, app.brush_editor_draft.flow_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "flow", enabled: app.brush_editor_draft.flow_dynamics_enabled, curve: app.brush_editor_draft.flow_curve, sensor: app.brush_editor_draft.flow_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "softness" {
                Switch(
                    id: be_dyn_soft,
                    label: tr! { "zh-Hans" => "启用柔边动态", "zh-Hant" => "啟用柔邊動態", "en" => "Enable Softness Dynamics", "ja" => "柔らかさ動的制御を有効", "ko" => "부드러움 다이나믹 사용" },
                    checked: app.brush_editor_draft.softness_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("softness", app.brush_editor_draft.softness_dynamics_enabled, app.brush_editor_draft.softness_curve, app.brush_editor_draft.softness_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "softness", enabled: app.brush_editor_draft.softness_dynamics_enabled, curve: app.brush_editor_draft.softness_curve, sensor: app.brush_editor_draft.softness_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "rotation" {
                Switch(
                    id: be_dyn_rot,
                    label: tr! { "zh-Hans" => "启用旋转动态", "zh-Hant" => "啟用旋轉動態", "en" => "Enable Rotation Dynamics", "ja" => "回転動的制御を有効", "ko" => "회전 다이나믹 사용" },
                    checked: app.brush_editor_draft.rotation_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("rotation", app.brush_editor_draft.rotation_dynamics_enabled, app.brush_editor_draft.rotation_curve, app.brush_editor_draft.rotation_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "rotation", enabled: app.brush_editor_draft.rotation_dynamics_enabled, curve: app.brush_editor_draft.rotation_curve, sensor: app.brush_editor_draft.rotation_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "ratio" {
                Switch(
                    id: be_dyn_ratio,
                    label: tr! { "zh-Hans" => "启用圆度动态", "zh-Hant" => "啟用圓度動態", "en" => "Enable Ratio Dynamics", "ja" => "比率動的制御を有効", "ko" => "비율 다이나믹 사용" },
                    checked: app.brush_editor_draft.ratio_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("ratio", app.brush_editor_draft.ratio_dynamics_enabled, app.brush_editor_draft.ratio_curve, app.brush_editor_draft.ratio_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "ratio", enabled: app.brush_editor_draft.ratio_dynamics_enabled, curve: app.brush_editor_draft.ratio_curve, sensor: app.brush_editor_draft.ratio_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "spacing" {
                Switch(
                    id: be_dyn_sp,
                    label: tr! { "zh-Hans" => "启用间距动态", "zh-Hant" => "啟用間距動態", "en" => "Enable Spacing Dynamics", "ja" => "間隔動的制御を有効", "ko" => "간격 다이나믹 사용" },
                    checked: app.brush_editor_draft.spacing_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("spacing", app.brush_editor_draft.spacing_dynamics_enabled, app.brush_editor_draft.spacing_curve, app.brush_editor_draft.spacing_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "spacing", enabled: app.brush_editor_draft.spacing_dynamics_enabled, curve: app.brush_editor_draft.spacing_curve, sensor: app.brush_editor_draft.spacing_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "scatter" {
                Switch(
                    id: be_dyn_sc,
                    label: tr! { "zh-Hans" => "启用散射动态", "zh-Hant" => "啟用散射動態", "en" => "Enable Scatter Dynamics", "ja" => "散布動的制御を有効", "ko" => "분산 다이나믹 사용" },
                    checked: app.brush_editor_draft.scatter_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("scatter", app.brush_editor_draft.scatter_dynamics_enabled, app.brush_editor_draft.scatter_curve, app.brush_editor_draft.scatter_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "scatter", enabled: app.brush_editor_draft.scatter_dynamics_enabled, curve: app.brush_editor_draft.scatter_curve, sensor: app.brush_editor_draft.scatter_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "hue" {
                Switch(
                    id: be_dyn_hue,
                    label: tr! { "zh-Hans" => "启用色相动态", "zh-Hant" => "啟用色相動態", "en" => "Enable Hue Dynamics", "ja" => "色相動的制御を有効", "ko" => "색조 다이나믹 사용" },
                    checked: app.brush_editor_draft.hue_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("hue", app.brush_editor_draft.hue_dynamics_enabled, app.brush_editor_draft.hue_curve, app.brush_editor_draft.hue_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "hue", enabled: app.brush_editor_draft.hue_dynamics_enabled, curve: app.brush_editor_draft.hue_curve, sensor: app.brush_editor_draft.hue_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "saturation" {
                Switch(
                    id: be_dyn_sat,
                    label: tr! { "zh-Hans" => "启用饱和度动态", "zh-Hant" => "啟用飽和度動態", "en" => "Enable Saturation Dynamics", "ja" => "彩度動的制御を有効", "ko" => "채도 다이나믹 사용" },
                    checked: app.brush_editor_draft.saturation_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("saturation", app.brush_editor_draft.saturation_dynamics_enabled, app.brush_editor_draft.saturation_curve, app.brush_editor_draft.saturation_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "saturation", enabled: app.brush_editor_draft.saturation_dynamics_enabled, curve: app.brush_editor_draft.saturation_curve, sensor: app.brush_editor_draft.saturation_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "value" {
                Switch(
                    id: be_dyn_val,
                    label: tr! { "zh-Hans" => "启用明度动态", "zh-Hant" => "啟用明度動態", "en" => "Enable Value Dynamics", "ja" => "明度動的制御を有効", "ko" => "명도 다이나믹 사용" },
                    checked: app.brush_editor_draft.value_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("value", app.brush_editor_draft.value_dynamics_enabled, app.brush_editor_draft.value_curve, app.brush_editor_draft.value_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "value", enabled: app.brush_editor_draft.value_dynamics_enabled, curve: app.brush_editor_draft.value_curve, sensor: app.brush_editor_draft.value_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else {
                Switch(
                    id: be_dyn_size,
                    label: tr! { "zh-Hans" => "启用大小动态", "zh-Hant" => "啟用大小動態", "en" => "Enable Size Dynamics", "ja" => "サイズ動的制御を有効", "ko" => "크기 다이나믹 사용" },
                    checked: app.brush_editor_draft.size_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("size", app.brush_editor_draft.size_dynamics_enabled, app.brush_editor_draft.size_curve, app.brush_editor_draft.size_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "size", enabled: app.brush_editor_draft.size_dynamics_enabled, curve: app.brush_editor_draft.size_curve, sensor: app.brush_editor_draft.size_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            }

            // Interactive 5-backend graphical spline curve editor
            Stack(height: 180) {
                NativeView(
                    id: curve_editor,
                    label: tr! { "zh-Hans" => "动力学曲线编辑器", "zh-Hant" => "動力學曲線編輯器", "en" => "Dynamics Curve Editor", "ja" => "ダイナミクスカーブ", "ko" => "다이나믹 커브 편집기" },
                    swiftui: "../native/curve_editor.swiftui.swift",
                    winui3: "../native/curve_editor.winui3.cpp",
                    compose: "../native/curve_editor.compose.kt",
                    gtk: "../native/curve_editor.gtk.rs",
                    gpui: "../native/curve_editor.gpui.rs",
                    qt: "../native/curve_editor.qt.cpp",
                    web: "../native/curve_editor.web.js",
                ) {
                    NativeValue(
                        name: channel,
                        value: if app.brush_editor_curve_channel == "" { "size" } else { app.brush_editor_curve_channel },
                    )
                    NativeValue(
                        name: curve,
                        value: if app.brush_editor_curve_channel == "opacity" {
                            app.brush_editor_draft.opacity_curve
                        } else if app.brush_editor_curve_channel == "flow" {
                            app.brush_editor_draft.flow_curve
                        } else if app.brush_editor_curve_channel == "softness" {
                            app.brush_editor_draft.softness_curve
                        } else if app.brush_editor_curve_channel == "rotation" {
                            app.brush_editor_draft.rotation_curve
                        } else if app.brush_editor_curve_channel == "ratio" {
                            app.brush_editor_draft.ratio_curve
                        } else if app.brush_editor_curve_channel == "spacing" {
                            app.brush_editor_draft.spacing_curve
                        } else if app.brush_editor_curve_channel == "scatter" {
                            app.brush_editor_draft.scatter_curve
                        } else if app.brush_editor_curve_channel == "hue" {
                            app.brush_editor_draft.hue_curve
                        } else if app.brush_editor_curve_channel == "saturation" {
                            app.brush_editor_draft.saturation_curve
                        } else if app.brush_editor_curve_channel == "value" {
                            app.brush_editor_draft.value_curve
                        } else {
                            app.brush_editor_draft.size_curve
                        },
                    )
                    NativeValue(name: dark_brightness, value: app.preferences.dark_brightness)
                    NativeAction(
                        id: curve_committed,
                        label: tr! { "zh-Hans" => "同步曲线", "zh-Hant" => "同步曲線", "en" => "Sync Curve", "ja" => "カーブ同期", "ko" => "커브 동기화" },
                    ) => app.set_brush_editor_curve_channel(
                        if app.brush_editor_curve_channel == "" { "size" } else { app.brush_editor_curve_channel }
                    )
                    Fallback {
                        brush_curve_text_input(app: app)
                    }
                }
            }

            // Compact action strip: reset to linear + collapsible numeric curve input
            Row(gap: 6, align: center) {
                if app.brush_editor_curve_channel == "opacity" {
                    Button(id: be_curve_rst_op, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("opacity", app.brush_editor_draft.opacity_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.opacity_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "flow" {
                    Button(id: be_curve_rst_flow, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("flow", app.brush_editor_draft.flow_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.flow_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "softness" {
                    Button(id: be_curve_rst_soft, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("softness", app.brush_editor_draft.softness_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.softness_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "rotation" {
                    Button(id: be_curve_rst_rot, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("rotation", app.brush_editor_draft.rotation_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.rotation_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "ratio" {
                    Button(id: be_curve_rst_ratio, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("ratio", app.brush_editor_draft.ratio_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.ratio_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "spacing" {
                    Button(id: be_curve_rst_sp, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("spacing", app.brush_editor_draft.spacing_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.spacing_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "scatter" {
                    Button(id: be_curve_rst_sc, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("scatter", app.brush_editor_draft.scatter_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.scatter_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "hue" {
                    Button(id: be_curve_rst_hue, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("hue", app.brush_editor_draft.hue_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.hue_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "saturation" {
                    Button(id: be_curve_rst_sat, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("saturation", app.brush_editor_draft.saturation_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.saturation_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "value" {
                    Button(id: be_curve_rst_val, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("value", app.brush_editor_draft.value_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.value_sensor, app.brush_editor_draft.curve_combine_mode)
                } else {
                    Button(id: be_curve_rst_size, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("size", app.brush_editor_draft.size_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.size_sensor, app.brush_editor_draft.curve_combine_mode)
                }
                Spacer
                if draft.brush_curve_text_open {
                    Button(id: be_curve_txt_on, label: tr! { "zh-Hans" => "曲线数值", "zh-Hant" => "曲線數值", "en" => "Curve Text", "ja" => "数値入力", "ko" => "커브 수치" }, height: 24, variant: sharp_toggle_on) => draft.brush_curve_text_open.toggle()
                } else {
                    Button(id: be_curve_txt_off, label: tr! { "zh-Hans" => "曲线数值", "zh-Hant" => "曲線數值", "en" => "Curve Text", "ja" => "数値入力", "ko" => "커브 수치" }, height: 24, variant: sharp_toggle_off) => draft.brush_curve_text_open.toggle()
                }
            }
            if draft.brush_curve_text_open {
                brush_curve_text_input(app: app)
            }
        }
    }
}

/// Reusable 10-sensor & 5-combine-mode dropdown row for the active dynamics channel.
#[component]
pub fn brush_curve_sensor_bar(
    app: misarin::Client,
    channel_id: String,
    enabled: bool,
    curve: String,
    sensor: String,
    combine_mode: i64,
) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            Text(
                content: tr! { "zh-Hans" => "传感器", "zh-Hant" => "感測器", "en" => "Sensor", "ja" => "センサー", "ko" => "센서" },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
            if sensor == "speed" {
                Text(content: tr! { "zh-Hans" => "速度", "zh-Hant" => "速度", "en" => "Speed", "ja" => "速度", "ko" => "속도" }, style: caption, bold: true, lines: 1)
            } else if sensor == "tiltElevation" {
                Text(content: tr! { "zh-Hans" => "倾角", "zh-Hant" => "傾角", "en" => "Tilt Elevation", "ja" => "傾き", "ko" => "기울기" }, style: caption, bold: true, lines: 1)
            } else if sensor == "tiltDirection" {
                Text(content: tr! { "zh-Hans" => "倾斜方向", "zh-Hant" => "傾斜方向", "en" => "Tilt Direction", "ja" => "傾き方向", "ko" => "기울기 방향" }, style: caption, bold: true, lines: 1)
            } else if sensor == "drawingAngle" {
                Text(content: tr! { "zh-Hans" => "运笔角度", "zh-Hant" => "運筆角度", "en" => "Drawing Angle", "ja" => "描画角度", "ko" => "그리기 각도" }, style: caption, bold: true, lines: 1)
            } else if sensor == "rotation" {
                Text(content: tr! { "zh-Hans" => "笔杆旋转", "zh-Hant" => "筆桿旋轉", "en" => "Barrel Rotation", "ja" => "回転", "ko" => "회전" }, style: caption, bold: true, lines: 1)
            } else if sensor == "distance" {
                Text(content: tr! { "zh-Hans" => "距离", "zh-Hant" => "距離", "en" => "Distance", "ja" => "距離", "ko" => "거리" }, style: caption, bold: true, lines: 1)
            } else if sensor == "fade" {
                Text(content: tr! { "zh-Hans" => "渐隐", "zh-Hant" => "漸隱", "en" => "Fade", "ja" => "フェード", "ko" => "페이드" }, style: caption, bold: true, lines: 1)
            } else if sensor == "fuzzyDab" {
                Text(content: tr! { "zh-Hans" => "单印章随机", "zh-Hant" => "單印章隨機", "en" => "Fuzzy Dab", "ja" => "ランダム(スタンプ)", "ko" => "랜덤(스탬프)" }, style: caption, bold: true, lines: 1)
            } else if sensor == "fuzzyStroke" {
                Text(content: tr! { "zh-Hans" => "单笔触随机", "zh-Hant" => "單筆觸隨機", "en" => "Fuzzy Stroke", "ja" => "ランダム(ストローク)", "ko" => "랜덤(스트로크)" }, style: caption, bold: true, lines: 1)
            } else {
                Text(content: tr! { "zh-Hans" => "压感", "zh-Hant" => "壓感", "en" => "Pressure", "ja" => "筆圧", "ko" => "필압" }, style: caption, bold: true, lines: 1)
            }
            Menu(
                id: be_sensor_menu,
                label: tr! { "zh-Hans" => "选择传感器", "zh-Hant" => "選擇感測器", "en" => "Sensor", "ja" => "センサー選択", "ko" => "센서 선택" },
            ) {
                MenuItem(id: be_s_pressure, label: tr! { "zh-Hans" => "压感", "zh-Hant" => "壓感", "en" => "Pressure", "ja" => "筆圧", "ko" => "필압" }, checked: sensor == "pressure" || sensor == "") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "pressure", combine_mode)
                MenuItem(id: be_s_speed, label: tr! { "zh-Hans" => "速度", "zh-Hant" => "速度", "en" => "Speed", "ja" => "速度", "ko" => "속도" }, checked: sensor == "speed") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "speed", combine_mode)
                MenuItem(id: be_s_tilt_el, label: tr! { "zh-Hans" => "倾角", "zh-Hant" => "傾角", "en" => "Tilt Elevation", "ja" => "傾き", "ko" => "기울기" }, checked: sensor == "tiltElevation") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "tiltElevation", combine_mode)
                MenuItem(id: be_s_tilt_dir, label: tr! { "zh-Hans" => "倾斜方向", "zh-Hant" => "傾斜方向", "en" => "Tilt Direction", "ja" => "傾き方向", "ko" => "기울기 방향" }, checked: sensor == "tiltDirection") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "tiltDirection", combine_mode)
                MenuItem(id: be_s_draw_ang, label: tr! { "zh-Hans" => "运笔角度", "zh-Hant" => "運筆角度", "en" => "Drawing Angle", "ja" => "描画角度", "ko" => "그리기 각도" }, checked: sensor == "drawingAngle") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "drawingAngle", combine_mode)
                MenuItem(id: be_s_rot, label: tr! { "zh-Hans" => "笔杆旋转", "zh-Hant" => "筆桿旋轉", "en" => "Barrel Rotation", "ja" => "回転", "ko" => "회전" }, checked: sensor == "rotation") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "rotation", combine_mode)
                MenuItem(id: be_s_dist, label: tr! { "zh-Hans" => "距离", "zh-Hant" => "距離", "en" => "Distance", "ja" => "距離", "ko" => "거리" }, checked: sensor == "distance") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "distance", combine_mode)
                MenuItem(id: be_s_fade, label: tr! { "zh-Hans" => "渐隐", "zh-Hant" => "漸隱", "en" => "Fade", "ja" => "フェード", "ko" => "페이드" }, checked: sensor == "fade") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "fade", combine_mode)
                MenuItem(id: be_s_fdab, label: tr! { "zh-Hans" => "单印章随机", "zh-Hant" => "單印章隨機", "en" => "Fuzzy Dab", "ja" => "ランダム(スタンプ)", "ko" => "랜덤(스탬프)" }, checked: sensor == "fuzzyDab") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "fuzzyDab", combine_mode)
                MenuItem(id: be_s_fstr, label: tr! { "zh-Hans" => "单笔触随机", "zh-Hant" => "單筆觸隨機", "en" => "Fuzzy Stroke", "ja" => "ランダム(ストローク)", "ko" => "랜덤(스트로크)" }, checked: sensor == "fuzzyStroke") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "fuzzyStroke", combine_mode)
            }
            Spacer
            Text(
                content: tr! { "zh-Hans" => "组合", "zh-Hant" => "組合", "en" => "Combine", "ja" => "合成", "ko" => "결합" },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
            if combine_mode == 1 {
                Text(content: tr! { "zh-Hans" => "相加", "zh-Hant" => "相加", "en" => "Add", "ja" => "加算", "ko" => "더하기" }, style: caption, bold: true, lines: 1)
            } else if combine_mode == 2 {
                Text(content: tr! { "zh-Hans" => "最大", "zh-Hant" => "最大", "en" => "Max", "ja" => "最大", "ko" => "최대" }, style: caption, bold: true, lines: 1)
            } else if combine_mode == 3 {
                Text(content: tr! { "zh-Hans" => "最小", "zh-Hant" => "最小", "en" => "Min", "ja" => "最小", "ko" => "최소" }, style: caption, bold: true, lines: 1)
            } else if combine_mode == 4 {
                Text(content: tr! { "zh-Hans" => "差值", "zh-Hant" => "差值", "en" => "Diff", "ja" => "差", "ko" => "차이" }, style: caption, bold: true, lines: 1)
            } else {
                Text(content: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, style: caption, bold: true, lines: 1)
            }
            Menu(
                id: be_combine_menu,
                label: tr! { "zh-Hans" => "组合模式", "zh-Hant" => "組合模式", "en" => "Combine Mode", "ja" => "合成モード", "ko" => "결합 모드" },
            ) {
                MenuItem(id: be_cm_mul, label: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, checked: combine_mode == 0) => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, sensor, 0)
                MenuItem(id: be_cm_add, label: tr! { "zh-Hans" => "相加", "zh-Hant" => "相加", "en" => "Add", "ja" => "加算", "ko" => "더하기" }, checked: combine_mode == 1) => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, sensor, 1)
                MenuItem(id: be_cm_max, label: tr! { "zh-Hans" => "最大", "zh-Hant" => "最大", "en" => "Max", "ja" => "最大", "ko" => "최대" }, checked: combine_mode == 2) => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, sensor, 2)
                MenuItem(id: be_cm_min, label: tr! { "zh-Hans" => "最小", "zh-Hant" => "最小", "en" => "Min", "ja" => "最小", "ko" => "최소" }, checked: combine_mode == 3) => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, sensor, 3)
                MenuItem(id: be_cm_diff, label: tr! { "zh-Hans" => "差值", "zh-Hant" => "差值", "en" => "Difference", "ja" => "差の絶対値", "ko" => "차이" }, checked: combine_mode == 4) => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, sensor, 4)
            }
        }
    }
}

/// Active channel numeric curve text input (used both as collapsible precision editor and NativeView fallback).
#[component]
pub fn brush_curve_text_input(app: misarin::Client) -> impl View {
    ui! {
        if app.brush_editor_curve_channel == "opacity" {
            TextInput(id: be_ct_op, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.opacity_curve) => app.set_brush_draft_dynamics_channel("opacity", app.brush_editor_draft.opacity_dynamics_enabled, app.brush_editor_draft.opacity_curve, app.brush_editor_draft.opacity_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "flow" {
            TextInput(id: be_ct_flow, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.flow_curve) => app.set_brush_draft_dynamics_channel("flow", app.brush_editor_draft.flow_dynamics_enabled, app.brush_editor_draft.flow_curve, app.brush_editor_draft.flow_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "softness" {
            TextInput(id: be_ct_soft, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.softness_curve) => app.set_brush_draft_dynamics_channel("softness", app.brush_editor_draft.softness_dynamics_enabled, app.brush_editor_draft.softness_curve, app.brush_editor_draft.softness_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "rotation" {
            TextInput(id: be_ct_rot, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.rotation_curve) => app.set_brush_draft_dynamics_channel("rotation", app.brush_editor_draft.rotation_dynamics_enabled, app.brush_editor_draft.rotation_curve, app.brush_editor_draft.rotation_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "ratio" {
            TextInput(id: be_ct_ratio, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.ratio_curve) => app.set_brush_draft_dynamics_channel("ratio", app.brush_editor_draft.ratio_dynamics_enabled, app.brush_editor_draft.ratio_curve, app.brush_editor_draft.ratio_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "spacing" {
            TextInput(id: be_ct_sp, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.spacing_curve) => app.set_brush_draft_dynamics_channel("spacing", app.brush_editor_draft.spacing_dynamics_enabled, app.brush_editor_draft.spacing_curve, app.brush_editor_draft.spacing_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "scatter" {
            TextInput(id: be_ct_sc, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.scatter_curve) => app.set_brush_draft_dynamics_channel("scatter", app.brush_editor_draft.scatter_dynamics_enabled, app.brush_editor_draft.scatter_curve, app.brush_editor_draft.scatter_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "hue" {
            TextInput(id: be_ct_hue, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.hue_curve) => app.set_brush_draft_dynamics_channel("hue", app.brush_editor_draft.hue_dynamics_enabled, app.brush_editor_draft.hue_curve, app.brush_editor_draft.hue_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "saturation" {
            TextInput(id: be_ct_sat, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.saturation_curve) => app.set_brush_draft_dynamics_channel("saturation", app.brush_editor_draft.saturation_dynamics_enabled, app.brush_editor_draft.saturation_curve, app.brush_editor_draft.saturation_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "value" {
            TextInput(id: be_ct_val, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.value_curve) => app.set_brush_draft_dynamics_channel("value", app.brush_editor_draft.value_dynamics_enabled, app.brush_editor_draft.value_curve, app.brush_editor_draft.value_sensor, app.brush_editor_draft.curve_combine_mode)
        } else {
            TextInput(id: be_ct_size, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.size_curve) => app.set_brush_draft_dynamics_channel("size", app.brush_editor_draft.size_dynamics_enabled, app.brush_editor_draft.size_curve, app.brush_editor_draft.size_sensor, app.brush_editor_draft.curve_combine_mode)
        }
    }
}
