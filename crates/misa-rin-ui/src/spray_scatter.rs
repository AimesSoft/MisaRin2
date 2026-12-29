//! Spray (Airbrush: Solid / Halftone Screentone) and Scatter (Circle / Botanical Leaf)
//! texture pickers and precision controls shared by the horizontal top bar and SAI2/CSP docks.

use crate::state::StudioDraft;
use crate::tool_bar::{
    brush_size_background, brush_size_background_props, brush_size_readout,
    brush_size_readout_props, scrub_tick_track, scrub_tick_track_props, spray_size_popover,
    spray_size_popover_props,
};
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, CanvasTool, ScatterTexture, SprayTexture, StrokeSliderRange,
};

// ============================================================================
// Spray Texture Picker & Controls
// ============================================================================

/// Spray texture dropdown trigger matching `bucket_texture_picker_trigger`.
#[component]
pub fn spray_texture_picker_trigger(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Tooltip(
            content: tr! {
                "zh-Hans" => "喷枪纹理",
                "zh-Hant" => "噴槍紋理",
                "en" => "Spray Texture",
                "ja" => "エアブラシテクスチャ",
                "ko" => "에어브러시 텍스처",
            },
        ) {
            Stack(variant: topbar_ctrl_box, height: 28) {
                Row(gap: 0, padding_x: 2, padding_y: 0, height: 26, align: center) {
                    Button(
                        id: top_spray_tex_preview_btn,
                        label: tr! {
                            "zh-Hans" => "{t}",
                            "zh-Hant" => "{t}",
                            "en" => "{t}",
                            "ja" => "{t}",
                            "ko" => "{t}";
                            t: app.tools.spray_texture
                        },
                        height: 24,
                        variant: swatch_btn,
                    ) {
                        Row(gap: 0, padding_x: 4, padding_y: 0, height: 24, align: center) {
                            Image(
                                source: app.tools.spray_texture_preview_url,
                                width: 68,
                                height: 18,
                                fit: contain,
                                rendering: template,
                                label: tr! {
                                    "zh-Hans" => "{t}",
                                    "zh-Hant" => "{t}",
                                    "en" => "{t}",
                                    "ja" => "{t}",
                                    "ko" => "{t}";
                                    t: app.tools.spray_texture
                                },
                            )
                        }
                    } => draft.spray_texture_pop_open.toggle()
                    PopoverButton(
                        id: top_spray_tex_picker,
                        label: tr! {
                            "zh-Hans" => "{t}",
                            "zh-Hant" => "{t}",
                            "en" => "{t}",
                            "ja" => "{t}",
                            "ko" => "{t}";
                            t: app.tools.spray_texture
                        },
                        height: 26,
                        prominence: plain,
                        placement: below,
                        presented: draft.spray_texture_pop_open,
                    ) {
                        spray_texture_popover(app: app)
                    }
                }
            }
        }
    }
}

/// Spray texture selector popover (Solid / Halftone Screentone).
#[component]
pub fn spray_texture_popover(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 2, padding: 6, width: 224) {
            if app.tools.spray_texture == SprayTexture::Solid {
                Stack(variant: layer_row_active, height: 36) {
                    Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                        Stack(variant: active_accent_line, width: 2, height: 32) {}
                        Button(
                            id: spr_tex_solid_on,
                            label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                            width: fill,
                            height: 34,
                            variant: layer_name_active,
                        ) {
                            Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                Text(content: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" }, style: caption, bold: true, lines: 1)
                                Spacer
                                Image(
                                    source: app.tools.spray_solid_preview_url,
                                    width: 80,
                                    height: 22,
                                    fit: contain,
                                    rendering: template,
                                    label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                                )
                            }
                        } => app.set_spray_texture(SprayTexture::Solid)
                    }
                }
            } else {
                Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                    Button(
                        id: spr_tex_solid_off,
                        label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                        width: fill,
                        height: 34,
                        variant: layer_name_idle,
                    ) {
                        Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                            Text(content: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Image(
                                source: app.tools.spray_solid_preview_url,
                                width: 80,
                                height: 22,
                                fit: contain,
                                rendering: template,
                                label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                            )
                        }
                    } => app.set_spray_texture(SprayTexture::Solid)
                }
            }

            if app.tools.spray_texture == SprayTexture::Screentone {
                Stack(variant: layer_row_active, height: 36) {
                    Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                        Stack(variant: active_accent_line, width: 2, height: 32) {}
                        Button(
                            id: spr_tex_tone_on,
                            label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                            width: fill,
                            height: 34,
                            variant: layer_name_active,
                        ) {
                            Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                Text(content: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" }, style: caption, bold: true, lines: 1)
                                Spacer
                                Image(
                                    source: app.tools.spray_screentone_preview_url,
                                    width: 80,
                                    height: 22,
                                    fit: contain,
                                    rendering: template,
                                    label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                                )
                            }
                        } => app.set_spray_texture(SprayTexture::Screentone)
                    }
                }
            } else {
                Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                    Button(
                        id: spr_tex_tone_off,
                        label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                        width: fill,
                        height: 34,
                        variant: layer_name_idle,
                    ) {
                        Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                            Text(content: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Image(
                                source: app.tools.spray_screentone_preview_url,
                                width: 80,
                                height: 22,
                                fit: contain,
                                rendering: template,
                                label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                            )
                        }
                    } => app.set_spray_texture(SprayTexture::Screentone)
                }
            }
        }
    }
}

#[component]
fn spray_size_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 126, height: 28) {
            brush_size_background(app: app, tool: CanvasTool::Spray)
            Row(gap: 0, width: 126, height: 28, align: center) {
                Tooltip(
                    content: tr! { "zh-Hans" => "喷枪尺寸", "zh-Hant" => "噴槍尺寸", "en" => "Spray Size", "ja" => "エアブラシサイズ", "ko" => "에어브러시 크기" },
                ) {
                    Swipe(
                        id: scrub_spray_sz,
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
                    PopoverButton(
                        id: spray_size_pop_btn,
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

#[component]
fn spray_flow_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_spray_flow_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
                Watch(value: app.tools.spray_flow_pos) => draft.scrub_spray_flow.set(app.tools.spray_flow_pos)
            }
            Swipe(
                id: scrub_spray_flow,
                label: tr! { "zh-Hans" => "浓度", "zh-Hant" => "濃度", "en" => "Flow", "ja" => "濃度", "ko" => "농도" },
                value: draft.scrub_spray_flow,
                min: 0,
                max: 100,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.scrub_spray_flow_active,
            ) {
                Column(gap: 0, width: 106, height: 26, align: center) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                        Text(content: tr! { "zh-Hans" => "浓度", "zh-Hant" => "濃度", "en" => "Flow", "ja" => "濃度", "ko" => "농도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.spray_flow }, style: code, lines: 1)
                    }
                    scrub_tick_track(pos: draft.scrub_spray_flow)
                }
            } => app.set_spray_flow_pos(draft.scrub_spray_flow)
        }
    }
}

#[component]
fn spray_hardness_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_spray_hardness_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
                Watch(value: app.tools.spray_hardness_pos) => draft.scrub_spray_hardness.set(app.tools.spray_hardness_pos)
            }
            Swipe(
                id: scrub_spray_hardness,
                label: tr! { "zh-Hans" => "硬度", "zh-Hant" => "硬度", "en" => "Hardness", "ja" => "硬さ", "ko" => "경도" },
                value: draft.scrub_spray_hardness,
                min: 0,
                max: 100,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.scrub_spray_hardness_active,
            ) {
                Column(gap: 0, width: 106, height: 26, align: center) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                        Text(content: tr! { "zh-Hans" => "硬度", "zh-Hant" => "硬度", "en" => "Hard", "ja" => "硬さ", "ko" => "경도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.spray_hardness }, style: code, lines: 1)
                    }
                    scrub_tick_track(pos: draft.scrub_spray_hardness)
                }
            } => app.set_spray_hardness_pos(draft.scrub_spray_hardness)
        }
    }
}

#[component]
fn spray_screentone_spacing_control(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 126, height: 28) {
            if draft.scrub_spray_tone_spacing_active {
                Stack(variant: scrub_box_active, width: 126, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 126, height: 28) {}
                Watch(value: app.tools.spray_screentone_spacing_pos) => draft.scrub_spray_tone_spacing.set(app.tools.spray_screentone_spacing_pos)
            }
            if !draft.spray_tone_spacing_pop_open {
                Watch(value: app.tools.spray_screentone_spacing) => draft.spray_tone_spacing_input.set(app.tools.spray_screentone_spacing)
            }
            Row(gap: 0, width: 126, height: 28, align: center) {
                Swipe(
                    id: scrub_spr_tone_sp,
                    label: tr! { "zh-Hans" => "网距", "zh-Hant" => "網距", "en" => "Pitch", "ja" => "網点間隔", "ko" => "간격" },
                    value: draft.scrub_spray_tone_spacing,
                    min: 0,
                    max: 100,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_spray_tone_spacing_active,
                ) {
                    Stack(width: 106, height: 28) {
                        WheelUp => app.step_spray_screentone_spacing(1.0)
                        WheelDown => app.step_spray_screentone_spacing(-1.0)
                        Column(gap: 0, width: 106, height: 26, align: center) {
                            Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                Text(content: tr! { "zh-Hans" => "网距", "zh-Hant" => "網距", "en" => "Pitch", "ja" => "間隔", "ko" => "간격" }, style: caption, emphasis: secondary, lines: 1)
                                Spacer
                                Text(content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.tools.spray_screentone_spacing_label }, style: code, lines: 1)
                            }
                            scrub_tick_track(pos: draft.scrub_spray_tone_spacing)
                        }
                    }
                } => app.set_spray_screentone_spacing_pos(draft.scrub_spray_tone_spacing)
                Divider
                Stack(width: 19, height: 26, align: center) {
                    PopoverButton(
                        id: spr_tone_sp_pop_btn,
                        icon: "chevron.down",
                        font_size: 9,
                        label: tr! { "zh-Hans" => "网距预设", "zh-Hant" => "網距預設", "en" => "Pitch Presets", "ja" => "間隔プリセット", "ko" => "간격 프리셋" },
                        height: 19,
                        prominence: plain,
                        placement: below,
                        presented: draft.spray_tone_spacing_pop_open,
                    ) {
                        Column(gap: 8, padding: 10, width: 224) {
                            NumberInput(
                                id: spr_tone_sp_exact,
                                label: tr! { "zh-Hans" => "网点间距 (px)", "zh-Hant" => "網點間距 (px)", "en" => "Dot Pitch (px)", "ja" => "網点間隔 (px)", "ko" => "점 간격 (px)" },
                                value: draft.spray_tone_spacing_input,
                                min: 4,
                                max: 64,
                                step: 1,
                                precision: 1,
                            ) => app.set_spray_screentone_spacing(draft.spray_tone_spacing_input)
                            Row(gap: 4, align: center) {
                                Button(id: spr_sp_6, label: tr! { "zh-Hans" => "6", "zh-Hant" => "6", "en" => "6", "ja" => "6", "ko" => "6" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "6", "zh-Hant" => "6", "en" => "6", "ja" => "6", "ko" => "6" }, font_size: 12, lines: 1)
                                } => app.set_spray_screentone_spacing(6.0)
                                Button(id: spr_sp_8, label: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, font_size: 12, lines: 1)
                                } => app.set_spray_screentone_spacing(8.0)
                                Button(id: spr_sp_12, label: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, font_size: 12, lines: 1)
                                } => app.set_spray_screentone_spacing(12.0)
                                Button(id: spr_sp_18, label: tr! { "zh-Hans" => "18", "zh-Hant" => "18", "en" => "18", "ja" => "18", "ko" => "18" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "18", "zh-Hant" => "18", "en" => "18", "ja" => "18", "ko" => "18" }, font_size: 12, lines: 1)
                                } => app.set_spray_screentone_spacing(18.0)
                                Button(id: spr_sp_28, label: tr! { "zh-Hans" => "28", "zh-Hant" => "28", "en" => "28", "ja" => "28", "ko" => "28" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "28", "zh-Hant" => "28", "en" => "28", "ja" => "28", "ko" => "28" }, font_size: 12, lines: 1)
                                } => app.set_spray_screentone_spacing(28.0)
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn spray_screentone_angle_control(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 126, height: 28) {
            if draft.scrub_spray_tone_angle_active {
                Stack(variant: scrub_box_active, width: 126, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 126, height: 28) {}
                Watch(value: app.tools.spray_screentone_angle_pos) => draft.scrub_spray_tone_angle.set(app.tools.spray_screentone_angle_pos)
            }
            if !draft.spray_tone_angle_pop_open {
                Watch(value: app.tools.spray_screentone_angle_value) => draft.spray_tone_angle_input.set(app.tools.spray_screentone_angle_value)
            }
            Row(gap: 0, width: 126, height: 28, align: center) {
                Swipe(
                    id: scrub_spr_tone_ang,
                    label: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" },
                    value: draft.scrub_spray_tone_angle,
                    min: 0,
                    max: 100,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_spray_tone_angle_active,
                ) {
                    Stack(width: 106, height: 28) {
                        WheelUp => app.step_spray_screentone_angle(1.0)
                        WheelDown => app.step_spray_screentone_angle(-1.0)
                        Column(gap: 0, width: 106, height: 26, align: center) {
                            Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                Text(content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, style: caption, emphasis: secondary, lines: 1)
                                Spacer
                                Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.tools.spray_screentone_angle }, style: code, lines: 1)
                            }
                            scrub_tick_track(pos: draft.scrub_spray_tone_angle)
                        }
                    }
                } => app.set_spray_screentone_angle_pos(draft.scrub_spray_tone_angle)
                Divider
                Stack(width: 19, height: 26, align: center) {
                    PopoverButton(
                        id: spr_tone_ang_pop_btn,
                        icon: "chevron.down",
                        font_size: 9,
                        label: tr! { "zh-Hans" => "角度预设", "zh-Hant" => "角度預設", "en" => "Angle Presets", "ja" => "角度プリセット", "ko" => "각도 프리셋" },
                        height: 19,
                        prominence: plain,
                        placement: below,
                        presented: draft.spray_tone_angle_pop_open,
                    ) {
                        Column(gap: 8, padding: 10, width: 224) {
                            NumberInput(
                                id: spr_tone_ang_exact,
                                label: tr! { "zh-Hans" => "网点角度 (°)", "zh-Hant" => "網點角度 (°)", "en" => "Dot Angle (°)", "ja" => "網点角度 (°)", "ko" => "각도 (°)" },
                                value: draft.spray_tone_angle_input,
                                min: 0,
                                max: 90,
                                step: 1,
                                precision: 0,
                            ) => app.set_spray_screentone_angle(draft.spray_tone_angle_input)
                            Row(gap: 4, align: center) {
                                Button(id: spr_ang_0, label: tr! { "zh-Hans" => "0°", "zh-Hant" => "0°", "en" => "0°", "ja" => "0°", "ko" => "0°" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "0°", "zh-Hant" => "0°", "en" => "0°", "ja" => "0°", "ko" => "0°" }, font_size: 12, lines: 1)
                                } => app.set_spray_screentone_angle(0.0)
                                Button(id: spr_ang_15, label: tr! { "zh-Hans" => "15°", "zh-Hant" => "15°", "en" => "15°", "ja" => "15°", "ko" => "15°" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "15°", "zh-Hant" => "15°", "en" => "15°", "ja" => "15°", "ko" => "15°" }, font_size: 12, lines: 1)
                                } => app.set_spray_screentone_angle(15.0)
                                Button(id: spr_ang_30, label: tr! { "zh-Hans" => "30°", "zh-Hant" => "30°", "en" => "30°", "ja" => "30°", "ko" => "30°" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "30°", "zh-Hant" => "30°", "en" => "30°", "ja" => "30°", "ko" => "30°" }, font_size: 12, lines: 1)
                                } => app.set_spray_screentone_angle(30.0)
                                Button(id: spr_ang_45, label: tr! { "zh-Hans" => "45°", "zh-Hant" => "45°", "en" => "45°", "ja" => "45°", "ko" => "45°" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "45°", "zh-Hant" => "45°", "en" => "45°", "ja" => "45°", "ko" => "45°" }, font_size: 12, lines: 1)
                                } => app.set_spray_screentone_angle(45.0)
                                Button(id: spr_ang_60, label: tr! { "zh-Hans" => "60°", "zh-Hant" => "60°", "en" => "60°", "ja" => "60°", "ko" => "60°" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "60°", "zh-Hant" => "60°", "en" => "60°", "ja" => "60°", "ko" => "60°" }, font_size: 12, lines: 1)
                                } => app.set_spray_screentone_angle(60.0)
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn spray_screentone_softness_control(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_spray_tone_soft_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
                Watch(value: app.tools.spray_screentone_softness_pos) => draft.scrub_spray_tone_soft.set(app.tools.spray_screentone_softness_pos)
            }
            Swipe(
                id: scrub_spr_tone_soft,
                label: tr! { "zh-Hans" => "柔化", "zh-Hant" => "柔化", "en" => "Soft", "ja" => "ぼかし", "ko" => "부드러움" },
                value: draft.scrub_spray_tone_soft,
                min: 0,
                max: 100,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.scrub_spray_tone_soft_active,
            ) {
                Column(gap: 0, width: 106, height: 26, align: center) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                        Text(content: tr! { "zh-Hans" => "柔化", "zh-Hant" => "柔化", "en" => "Soft", "ja" => "ぼかし", "ko" => "부드러움" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.spray_screentone_softness }, style: code, lines: 1)
                    }
                    scrub_tick_track(pos: draft.scrub_spray_tone_soft)
                }
            } => app.set_spray_screentone_softness_pos(draft.scrub_spray_tone_soft)
        }
    }
}

/// Horizontal top bar options for Spray (Airbrush).
#[component]
pub fn spray_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            spray_size_control(app: app)
            spray_flow_control(app: app)
            spray_hardness_control(app: app)
            if app.tools.spray_texture == SprayTexture::Screentone {
                Divider
                spray_screentone_spacing_control(app: app)
                spray_screentone_angle_control(app: app)
                spray_screentone_softness_control(app: app)
            }
        }
    }
}

/// Docked SAI2/CSP options panel for Spray (Airbrush).
#[component]
pub fn spray_options_docked(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            spray_texture_picker_trigger(app: app)
            Flow(gap: 6) {
                spray_size_control(app: app)
                spray_flow_control(app: app)
                spray_hardness_control(app: app)
            }
            if app.tools.spray_texture == SprayTexture::Screentone {
                Flow(gap: 6) {
                    spray_screentone_spacing_control(app: app)
                    spray_screentone_angle_control(app: app)
                    spray_screentone_softness_control(app: app)
                }
            }
        }
    }
}

// ============================================================================
// Scatter Texture Picker & Controls
// ============================================================================

/// Scatter texture dropdown trigger matching `bucket_texture_picker_trigger`.
#[component]
pub fn scatter_texture_picker_trigger(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Tooltip(
            content: tr! {
                "zh-Hans" => "散布纹理",
                "zh-Hant" => "散布紋理",
                "en" => "Scatter Texture",
                "ja" => "散布テクスチャ",
                "ko" => "분산 텍스처",
            },
        ) {
            Stack(variant: topbar_ctrl_box, height: 28) {
                Row(gap: 0, padding_x: 2, padding_y: 0, height: 26, align: center) {
                    Button(
                        id: top_scatter_tex_preview_btn,
                        label: tr! {
                            "zh-Hans" => "{t}",
                            "zh-Hant" => "{t}",
                            "en" => "{t}",
                            "ja" => "{t}",
                            "ko" => "{t}";
                            t: app.tools.scatter_texture
                        },
                        height: 24,
                        variant: swatch_btn,
                    ) {
                        Row(gap: 0, padding_x: 4, padding_y: 0, height: 24, align: center) {
                            Image(
                                source: app.tools.scatter_texture_preview_url,
                                width: 68,
                                height: 18,
                                fit: contain,
                                rendering: template,
                                label: tr! {
                                    "zh-Hans" => "{t}",
                                    "zh-Hant" => "{t}",
                                    "en" => "{t}",
                                    "ja" => "{t}",
                                    "ko" => "{t}";
                                    t: app.tools.scatter_texture
                                },
                            )
                        }
                    } => draft.scatter_texture_pop_open.toggle()
                    PopoverButton(
                        id: top_scatter_tex_picker,
                        label: tr! {
                            "zh-Hans" => "{t}",
                            "zh-Hant" => "{t}",
                            "en" => "{t}",
                            "ja" => "{t}",
                            "ko" => "{t}";
                            t: app.tools.scatter_texture
                        },
                        height: 26,
                        prominence: plain,
                        placement: below,
                        presented: draft.scatter_texture_pop_open,
                    ) {
                        scatter_texture_popover(app: app)
                    }
                }
            }
        }
    }
}

/// Scatter texture selector popover (Circle / Leaf).
#[component]
pub fn scatter_texture_popover(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 2, padding: 6, width: 224) {
            if app.tools.scatter_texture == ScatterTexture::Circle {
                Stack(variant: layer_row_active, height: 36) {
                    Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                        Stack(variant: active_accent_line, width: 2, height: 32) {}
                        Button(
                            id: sct_tex_circle_on,
                            label: tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" },
                            width: fill,
                            height: 34,
                            variant: layer_name_active,
                        ) {
                            Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                Text(content: tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" }, style: caption, bold: true, lines: 1)
                                Spacer
                                Image(
                                    source: app.tools.scatter_circle_preview_url,
                                    width: 80,
                                    height: 22,
                                    fit: contain,
                                    rendering: template,
                                    label: tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" },
                                )
                            }
                        } => app.set_scatter_texture(ScatterTexture::Circle)
                    }
                }
            } else {
                Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                    Button(
                        id: sct_tex_circle_off,
                        label: tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" },
                        width: fill,
                        height: 34,
                        variant: layer_name_idle,
                    ) {
                        Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                            Text(content: tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Image(
                                source: app.tools.scatter_circle_preview_url,
                                width: 80,
                                height: 22,
                                fit: contain,
                                rendering: template,
                                label: tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" },
                            )
                        }
                    } => app.set_scatter_texture(ScatterTexture::Circle)
                }
            }

            if app.tools.scatter_texture == ScatterTexture::Leaf {
                Stack(variant: layer_row_active, height: 36) {
                    Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                        Stack(variant: active_accent_line, width: 2, height: 32) {}
                        Button(
                            id: sct_tex_leaf_on,
                            label: tr! { "zh-Hans" => "树叶", "zh-Hant" => "樹葉", "en" => "Leaf", "ja" => "葉", "ko" => "나뭇잎" },
                            width: fill,
                            height: 34,
                            variant: layer_name_active,
                        ) {
                            Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                Text(content: tr! { "zh-Hans" => "树叶", "zh-Hant" => "樹葉", "en" => "Leaf", "ja" => "葉", "ko" => "나뭇잎" }, style: caption, bold: true, lines: 1)
                                Spacer
                                Image(
                                    source: app.tools.scatter_leaf_preview_url,
                                    width: 80,
                                    height: 22,
                                    fit: contain,
                                    rendering: template,
                                    label: tr! { "zh-Hans" => "树叶", "zh-Hant" => "樹葉", "en" => "Leaf", "ja" => "葉", "ko" => "나뭇잎" },
                                )
                            }
                        } => app.set_scatter_texture(ScatterTexture::Leaf)
                    }
                }
            } else {
                Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                    Button(
                        id: sct_tex_leaf_off,
                        label: tr! { "zh-Hans" => "树叶", "zh-Hant" => "樹葉", "en" => "Leaf", "ja" => "葉", "ko" => "나뭇잎" },
                        width: fill,
                        height: 34,
                        variant: layer_name_idle,
                    ) {
                        Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                            Text(content: tr! { "zh-Hans" => "树叶", "zh-Hant" => "樹葉", "en" => "Leaf", "ja" => "葉", "ko" => "나뭇잎" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Image(
                                source: app.tools.scatter_leaf_preview_url,
                                width: 80,
                                height: 22,
                                fit: contain,
                                rendering: template,
                                label: tr! { "zh-Hans" => "树叶", "zh-Hant" => "樹葉", "en" => "Leaf", "ja" => "葉", "ko" => "나뭇잎" },
                            )
                        }
                    } => app.set_scatter_texture(ScatterTexture::Leaf)
                }
            }
        }
    }
}

#[component]
fn scatter_size_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 244) {
            NumberInput(
                id: sct_sz_exact,
                label: tr! { "zh-Hans" => "范围 (px)", "zh-Hant" => "範圍 (px)", "en" => "Spread (px)", "ja" => "範囲 (px)", "ko" => "범위 (px)" },
                value: draft.scatter_size_input,
                min: 1,
                max: 5000,
                step: 1,
                precision: 1,
            ) => app.set_scatter_params(draft.scatter_size_input, app.tools.scatter_slider_range)

            Row(gap: 4, align: center) {
                Button(id: sct_pre_24, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, font_size: 12, lines: 1)
                } => app.set_scatter_params(24.0, app.tools.scatter_slider_range)
                Button(id: sct_pre_60, label: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, font_size: 12, lines: 1)
                } => app.set_scatter_params(60.0, app.tools.scatter_slider_range)
                Button(id: sct_pre_120, label: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, font_size: 12, lines: 1)
                } => app.set_scatter_params(120.0, app.tools.scatter_slider_range)
                Button(id: sct_pre_240, label: tr! { "zh-Hans" => "240", "zh-Hant" => "240", "en" => "240", "ja" => "240", "ko" => "240" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "240", "zh-Hant" => "240", "en" => "240", "ja" => "240", "ko" => "240" }, font_size: 12, lines: 1)
                } => app.set_scatter_params(240.0, app.tools.scatter_slider_range)
                Button(id: sct_pre_480, label: tr! { "zh-Hans" => "480", "zh-Hant" => "480", "en" => "480", "ja" => "480", "ko" => "480" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "480", "zh-Hant" => "480", "en" => "480", "ja" => "480", "ko" => "480" }, font_size: 12, lines: 1)
                } => app.set_scatter_params(480.0, app.tools.scatter_slider_range)
            }

            Divider

            Column(gap: 2) {
                if app.tools.scatter_slider_range == StrokeSliderRange::Compact {
                    Button(id: sct_rng_c_on, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_scatter_params(app.tools.scatter_size, StrokeSliderRange::Compact)
                } else {
                    Button(id: sct_rng_c_off, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_scatter_params(app.tools.scatter_size, StrokeSliderRange::Compact)
                }
                if app.tools.scatter_slider_range == StrokeSliderRange::Medium {
                    Button(id: sct_rng_m_on, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_scatter_params(app.tools.scatter_size, StrokeSliderRange::Medium)
                } else {
                    Button(id: sct_rng_m_off, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_scatter_params(app.tools.scatter_size, StrokeSliderRange::Medium)
                }
                if app.tools.scatter_slider_range == StrokeSliderRange::Full {
                    Button(id: sct_rng_f_on, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_scatter_params(app.tools.scatter_size, StrokeSliderRange::Full)
                } else {
                    Button(id: sct_rng_f_off, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_scatter_params(app.tools.scatter_size, StrokeSliderRange::Full)
                }
                if app.tools.scatter_slider_range == StrokeSliderRange::Huge {
                    Button(id: sct_rng_h_on, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_scatter_params(app.tools.scatter_size, StrokeSliderRange::Huge)
                } else {
                    Button(id: sct_rng_h_off, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_scatter_params(app.tools.scatter_size, StrokeSliderRange::Huge)
                }
            }
        }
    }
}

#[component]
fn scatter_size_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 126, height: 28) {
            brush_size_background(app: app, tool: CanvasTool::Scatter)
            Row(gap: 0, width: 126, height: 28, align: center) {
                Tooltip(
                    content: tr! { "zh-Hans" => "散布范围", "zh-Hant" => "散布範圍", "en" => "Scatter Spread", "ja" => "散布サイズ", "ko" => "분산 크기" },
                ) {
                    Swipe(
                        id: scrub_scatter_sz,
                        label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                        value: draft.scrub_scatter_size,
                        min: 0,
                        max: 100,
                        axis: horizontal,
                        track: true,
                        continuous: true,
                        active: draft.scrub_scatter_size_active,
                    ) {
                        OnCommit => app.set_scatter_size_pos(draft.scrub_scatter_size)
                        Stack(width: 106, height: 28) {
                            WheelUp => app.step_scatter_size(1.0)
                            WheelDown => app.step_scatter_size(-1.0)
                            brush_size_readout(app: app)
                        }
                    } => app.preview_brush_size_pos(CanvasTool::Scatter, draft.scrub_scatter_size)
                }
                Divider
                Stack(width: 19, height: 26, align: center) {
                    PopoverButton(
                        id: scatter_size_pop_btn,
                        icon: "chevron.down",
                        font_size: 9,
                        label: tr! { "zh-Hans" => "尺寸预设与量程", "zh-Hant" => "尺寸預設與量程", "en" => "Size Presets & Range", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                        height: 19,
                        prominence: plain,
                        placement: below,
                        presented: draft.scatter_size_pop_open,
                    ) {
                        scatter_size_popover(app: app)
                    }
                }
            }
        }
    }
}

#[component]
fn scatter_particle_size_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 126, height: 28) {
            if draft.scrub_scatter_particle_sz_active {
                Stack(variant: scrub_box_active, width: 126, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 126, height: 28) {}
                Watch(value: app.tools.scatter_particle_size_pos) => draft.scrub_scatter_particle_sz.set(app.tools.scatter_particle_size_pos)
            }
            if !draft.scatter_particle_sz_pop_open {
                Watch(value: app.tools.scatter_particle_size_value) => draft.scatter_particle_sz_input.set(app.tools.scatter_particle_size_value)
            }
            Row(gap: 0, width: 126, height: 28, align: center) {
                Swipe(
                    id: scrub_sct_psz,
                    label: tr! { "zh-Hans" => "粒子", "zh-Hant" => "粒子", "en" => "Particle", "ja" => "粒子", "ko" => "입자" },
                    value: draft.scrub_scatter_particle_sz,
                    min: 0,
                    max: 100,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_scatter_particle_sz_active,
                ) {
                    Stack(width: 106, height: 28) {
                        WheelUp => app.step_scatter_particle_size(1.0)
                        WheelDown => app.step_scatter_particle_size(-1.0)
                        Column(gap: 0, width: 106, height: 26, align: center) {
                            Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                Text(content: tr! { "zh-Hans" => "粒子", "zh-Hant" => "粒子", "en" => "Part", "ja" => "粒子", "ko" => "입자" }, style: caption, emphasis: secondary, lines: 1)
                                Spacer
                                Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.scatter_particle_size }, style: code, lines: 1)
                            }
                            scrub_tick_track(pos: draft.scrub_scatter_particle_sz)
                        }
                    }
                } => app.set_scatter_particle_size_pos(draft.scrub_scatter_particle_sz)
                Divider
                Stack(width: 19, height: 26, align: center) {
                    PopoverButton(
                        id: sct_psz_pop_btn,
                        icon: "chevron.down",
                        font_size: 9,
                        label: tr! { "zh-Hans" => "粒子大小预设", "zh-Hant" => "粒子大小預設", "en" => "Particle Size Presets", "ja" => "粒子サイズプリセット", "ko" => "입자 크기 프리셋" },
                        height: 19,
                        prominence: plain,
                        placement: below,
                        presented: draft.scatter_particle_sz_pop_open,
                    ) {
                        Column(gap: 8, padding: 10, width: 224) {
                            NumberInput(
                                id: sct_psz_exact,
                                label: tr! { "zh-Hans" => "粒子大小 (%)", "zh-Hant" => "粒子大小 (%)", "en" => "Particle Size (%)", "ja" => "粒子サイズ (%)", "ko" => "입자 크기 (%)" },
                                value: draft.scatter_particle_sz_input,
                                min: 2,
                                max: 100,
                                step: 1,
                                precision: 0,
                            ) => app.set_scatter_particle_size(draft.scatter_particle_sz_input)
                            Row(gap: 4, align: center) {
                                Button(id: sct_psz_5, label: tr! { "zh-Hans" => "5%", "zh-Hant" => "5%", "en" => "5%", "ja" => "5%", "ko" => "5%" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "5%", "zh-Hant" => "5%", "en" => "5%", "ja" => "5%", "ko" => "5%" }, font_size: 12, lines: 1)
                                } => app.set_scatter_particle_size(5.0)
                                Button(id: sct_psz_12, label: tr! { "zh-Hans" => "12%", "zh-Hant" => "12%", "en" => "12%", "ja" => "12%", "ko" => "12%" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "12%", "zh-Hant" => "12%", "en" => "12%", "ja" => "12%", "ko" => "12%" }, font_size: 12, lines: 1)
                                } => app.set_scatter_particle_size(12.0)
                                Button(id: sct_psz_22, label: tr! { "zh-Hans" => "22%", "zh-Hant" => "22%", "en" => "22%", "ja" => "22%", "ko" => "22%" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "22%", "zh-Hant" => "22%", "en" => "22%", "ja" => "22%", "ko" => "22%" }, font_size: 12, lines: 1)
                                } => app.set_scatter_particle_size(22.0)
                                Button(id: sct_psz_40, label: tr! { "zh-Hans" => "40%", "zh-Hant" => "40%", "en" => "40%", "ja" => "40%", "ko" => "40%" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "40%", "zh-Hant" => "40%", "en" => "40%", "ja" => "40%", "ko" => "40%" }, font_size: 12, lines: 1)
                                } => app.set_scatter_particle_size(40.0)
                                Button(id: sct_psz_70, label: tr! { "zh-Hans" => "70%", "zh-Hant" => "70%", "en" => "70%", "ja" => "70%", "ko" => "70%" }, width: fill, height: 24, variant: sharp_btn) {
                                    Text(content: tr! { "zh-Hans" => "70%", "zh-Hant" => "70%", "en" => "70%", "ja" => "70%", "ko" => "70%" }, font_size: 12, lines: 1)
                                } => app.set_scatter_particle_size(70.0)
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn scatter_density_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_scatter_density_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
                Watch(value: app.tools.scatter_density_pos) => draft.scrub_scatter_density.set(app.tools.scatter_density_pos)
            }
            Swipe(
                id: scrub_sct_density,
                label: tr! { "zh-Hans" => "密度", "zh-Hant" => "密度", "en" => "Density", "ja" => "密度", "ko" => "밀도" },
                value: draft.scrub_scatter_density,
                min: 0,
                max: 100,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.scrub_scatter_density_active,
            ) {
                Column(gap: 0, width: 106, height: 26, align: center) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                        Text(content: tr! { "zh-Hans" => "密度", "zh-Hant" => "密度", "en" => "Dens", "ja" => "密度", "ko" => "밀도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.scatter_density }, style: code, lines: 1)
                    }
                    scrub_tick_track(pos: draft.scrub_scatter_density)
                }
            } => app.set_scatter_density_pos(draft.scrub_scatter_density)
        }
    }
}

#[component]
fn scatter_size_jitter_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_scatter_size_jit_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
                Watch(value: app.tools.scatter_size_jitter_pos) => draft.scrub_scatter_size_jit.set(app.tools.scatter_size_jitter_pos)
            }
            Swipe(
                id: scrub_sct_szjit,
                label: tr! { "zh-Hans" => "大小随机", "zh-Hant" => "大小隨機", "en" => "Size Jitter", "ja" => "サイズランダム", "ko" => "크기 무작위" },
                value: draft.scrub_scatter_size_jit,
                min: 0,
                max: 100,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.scrub_scatter_size_jit_active,
            ) {
                Column(gap: 0, width: 106, height: 26, align: center) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                        Text(content: tr! { "zh-Hans" => "大小随机", "zh-Hant" => "大小隨機", "en" => "Size Jt", "ja" => "サイズ乱", "ko" => "크기 랜덤" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.scatter_size_jitter }, style: code, lines: 1)
                    }
                    scrub_tick_track(pos: draft.scrub_scatter_size_jit)
                }
            } => app.set_scatter_size_jitter_pos(draft.scrub_scatter_size_jit)
        }
    }
}

#[component]
fn scatter_rotation_jitter_control(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_scatter_rot_jit_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
                Watch(value: app.tools.scatter_rotation_jitter_pos) => draft.scrub_scatter_rot_jit.set(app.tools.scatter_rotation_jitter_pos)
            }
            Swipe(
                id: scrub_sct_rotjit,
                label: tr! { "zh-Hans" => "旋转随机", "zh-Hant" => "旋轉隨機", "en" => "Rotation Jitter", "ja" => "回転ランダム", "ko" => "회전 무작위" },
                value: draft.scrub_scatter_rot_jit,
                min: 0,
                max: 100,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.scrub_scatter_rot_jit_active,
            ) {
                Column(gap: 0, width: 106, height: 26, align: center) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                        Text(content: tr! { "zh-Hans" => "旋转随机", "zh-Hant" => "旋轉隨機", "en" => "Rot Jt", "ja" => "回転乱", "ko" => "회전 랜덤" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.scatter_rotation_jitter }, style: code, lines: 1)
                    }
                    scrub_tick_track(pos: draft.scrub_scatter_rot_jit)
                }
            } => app.set_scatter_rotation_jitter_pos(draft.scrub_scatter_rot_jit)
        }
    }
}

#[component]
fn scatter_hue_jitter_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_scatter_hue_jit_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
                Watch(value: app.tools.scatter_hue_jitter_pos) => draft.scrub_scatter_hue_jit.set(app.tools.scatter_hue_jitter_pos)
            }
            Swipe(
                id: scrub_sct_huejit,
                label: tr! { "zh-Hans" => "色相抖动", "zh-Hant" => "色相抖動", "en" => "Hue Jitter", "ja" => "色相ジッター", "ko" => "색조 흔들림" },
                value: draft.scrub_scatter_hue_jit,
                min: 0,
                max: 100,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.scrub_scatter_hue_jit_active,
            ) {
                Column(gap: 0, width: 106, height: 26, align: center) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                        Text(content: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.scatter_hue_jitter }, style: code, lines: 1)
                    }
                    scrub_tick_track(pos: draft.scrub_scatter_hue_jit)
                }
            } => app.set_scatter_hue_jitter_pos(draft.scrub_scatter_hue_jit)
        }
    }
}

#[component]
fn scatter_lightness_jitter_control(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_scatter_light_jit_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
                Watch(value: app.tools.scatter_lightness_jitter_pos) => draft.scrub_scatter_light_jit.set(app.tools.scatter_lightness_jitter_pos)
            }
            Swipe(
                id: scrub_sct_lightjit,
                label: tr! { "zh-Hans" => "明度抖动", "zh-Hant" => "明度抖動", "en" => "Value Jitter", "ja" => "明度ジッター", "ko" => "명도 흔들림" },
                value: draft.scrub_scatter_light_jit,
                min: 0,
                max: 100,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.scrub_scatter_light_jit_active,
            ) {
                Column(gap: 0, width: 106, height: 26, align: center) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                        Text(content: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Val", "ja" => "明度", "ko" => "명도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.scatter_lightness_jitter }, style: code, lines: 1)
                    }
                    scrub_tick_track(pos: draft.scrub_scatter_light_jit)
                }
            } => app.set_scatter_lightness_jitter_pos(draft.scrub_scatter_light_jit)
        }
    }
}

#[component]
fn scatter_opacity_jitter_control(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_scatter_op_jit_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
                Watch(value: app.tools.scatter_opacity_jitter_pos) => draft.scrub_scatter_op_jit.set(app.tools.scatter_opacity_jitter_pos)
            }
            Swipe(
                id: scrub_sct_opjit,
                label: tr! { "zh-Hans" => "透明度随机", "zh-Hant" => "透明度隨機", "en" => "Opacity Jitter", "ja" => "不透明度乱", "ko" => "투명도 랜덤" },
                value: draft.scrub_scatter_op_jit,
                min: 0,
                max: 100,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.scrub_scatter_op_jit_active,
            ) {
                Column(gap: 0, width: 106, height: 26, align: center) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                        Text(content: tr! { "zh-Hans" => "透明度", "zh-Hant" => "透明度", "en" => "Alpha", "ja" => "透明度", "ko" => "투명도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.scatter_opacity_jitter }, style: code, lines: 1)
                    }
                    scrub_tick_track(pos: draft.scrub_scatter_op_jit)
                }
            } => app.set_scatter_opacity_jitter_pos(draft.scrub_scatter_op_jit)
        }
    }
}

#[component]
fn scatter_aspect_ratio_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_scatter_aspect_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
                Watch(value: app.tools.scatter_aspect_ratio_pos) => draft.scrub_scatter_aspect.set(app.tools.scatter_aspect_ratio_pos)
            }
            Swipe(
                id: scrub_sct_aspect,
                label: tr! { "zh-Hans" => "长宽比", "zh-Hant" => "長寬比", "en" => "Aspect", "ja" => "扁平率", "ko" => "종횡비" },
                value: draft.scrub_scatter_aspect,
                min: 0,
                max: 100,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.scrub_scatter_aspect_active,
            ) {
                Column(gap: 0, width: 106, height: 26, align: center) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                        Text(content: tr! { "zh-Hans" => "长宽比", "zh-Hant" => "長寬比", "en" => "Aspect", "ja" => "扁平率", "ko" => "종횡비" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.scatter_aspect_ratio }, style: code, lines: 1)
                    }
                    scrub_tick_track(pos: draft.scrub_scatter_aspect)
                }
            } => app.set_scatter_aspect_ratio_pos(draft.scrub_scatter_aspect)
        }
    }
}

#[component]
fn scatter_angle_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_scatter_angle_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
                Watch(value: app.tools.scatter_angle_pos) => draft.scrub_scatter_angle.set(app.tools.scatter_angle_pos)
            }
            Swipe(
                id: scrub_sct_angle,
                label: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" },
                value: draft.scrub_scatter_angle,
                min: 0,
                max: 100,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.scrub_scatter_angle_active,
            ) {
                Column(gap: 0, width: 106, height: 26, align: center) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                        Text(content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.tools.scatter_angle }, style: code, lines: 1)
                    }
                    scrub_tick_track(pos: draft.scrub_scatter_angle)
                }
            } => app.set_scatter_angle_pos(draft.scrub_scatter_angle)
        }
    }
}

/// Horizontal top bar options for Scatter.
#[component]
pub fn scatter_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            scatter_size_control(app: app)
            scatter_particle_size_control(app: app)
            scatter_density_control(app: app)
            scatter_size_jitter_control(app: app)
            scatter_rotation_jitter_control(app: app)
            scatter_hue_jitter_control(app: app)
            scatter_lightness_jitter_control(app: app)
            PopoverButton(
                id: scatter_detail_pop_btn,
                icon: "assets/icons/settings.svg",
                label: tr! { "zh-Hans" => "散布细节", "zh-Hant" => "散布細節", "en" => "Scatter Details", "ja" => "散布詳細", "ko" => "분산 세부" },
                height: 28,
                prominence: plain,
                placement: below,
                presented: draft.scatter_detail_pop_open,
            ) {
                Column(gap: 6, padding: 10, width: 236) {
                    Flow(gap: 6) {
                        scatter_opacity_jitter_control(app: app)
                        scatter_aspect_ratio_control(app: app)
                        scatter_angle_control(app: app)
                    }
                }
            }
        }
    }
}

/// Docked SAI2/CSP options panel for Scatter.
#[component]
pub fn scatter_options_docked(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            scatter_texture_picker_trigger(app: app)
            Flow(gap: 6) {
                scatter_size_control(app: app)
                scatter_particle_size_control(app: app)
                scatter_density_control(app: app)
                scatter_size_jitter_control(app: app)
                scatter_rotation_jitter_control(app: app)
                scatter_opacity_jitter_control(app: app)
                scatter_hue_jitter_control(app: app)
                scatter_lightness_jitter_control(app: app)
                scatter_aspect_ratio_control(app: app)
                scatter_angle_control(app: app)
            }
        }
    }
}
