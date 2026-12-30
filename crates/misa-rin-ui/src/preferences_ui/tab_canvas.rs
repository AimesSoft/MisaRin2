//! Preferences Tab 2: Canvas (presets, dimensions, background, filtering).

use super::{
    pref_checker_swatch, pref_checker_swatch_props, pref_scrub_track, pref_scrub_track_props,
};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CanvasFilterMode, PreferenceItemId};

// =============================================================================
// Reusable Concrete Setting Rows — Tab 2: Canvas
// =============================================================================

#[component]
pub fn pref_seg_canvas_presets(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.default_new_width == 1920 && app.preferences.default_new_height == 1080 {
                    Button(
                        id: pref_cvs_1080_on,
                        label: tr! { "zh-Hans" => "1920×1080", "zh-Hant" => "1920×1080", "en" => "1920×1080", "ja" => "1920×1080", "ko" => "1920×1080" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_default_new_canvas(1920, 1080, app.preferences.default_new_bg_argb)
                } else {
                    Button(
                        id: pref_cvs_1080_off,
                        label: tr! { "zh-Hans" => "1920×1080", "zh-Hant" => "1920×1080", "en" => "1920×1080", "ja" => "1920×1080", "ko" => "1920×1080" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_default_new_canvas(1920, 1080, app.preferences.default_new_bg_argb)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.default_new_width == 2480 && app.preferences.default_new_height == 3508 {
                    Button(
                        id: pref_cvs_a4_on,
                        label: tr! { "zh-Hans" => "2480×3508", "zh-Hant" => "2480×3508", "en" => "2480×3508", "ja" => "2480×3508", "ko" => "2480×3508" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_default_new_canvas(2480, 3508, app.preferences.default_new_bg_argb)
                } else {
                    Button(
                        id: pref_cvs_a4_off,
                        label: tr! { "zh-Hans" => "2480×3508", "zh-Hant" => "2480×3508", "en" => "2480×3508", "ja" => "2480×3508", "ko" => "2480×3508" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_default_new_canvas(2480, 3508, app.preferences.default_new_bg_argb)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.default_new_width == 2048 && app.preferences.default_new_height == 2048 {
                    Button(
                        id: pref_cvs_sq_on,
                        label: tr! { "zh-Hans" => "2048×2048", "zh-Hant" => "2048×2048", "en" => "2048×2048", "ja" => "2048×2048", "ko" => "2048×2048" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_default_new_canvas(2048, 2048, app.preferences.default_new_bg_argb)
                } else {
                    Button(
                        id: pref_cvs_sq_off,
                        label: tr! { "zh-Hans" => "2048×2048", "zh-Hant" => "2048×2048", "en" => "2048×2048", "ja" => "2048×2048", "ko" => "2048×2048" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_default_new_canvas(2048, 2048, app.preferences.default_new_bg_argb)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.default_new_width == 3840 && app.preferences.default_new_height == 2160 {
                    Button(
                        id: pref_cvs_4k_on,
                        label: tr! { "zh-Hans" => "3840×2160", "zh-Hant" => "3840×2160", "en" => "3840×2160", "ja" => "3840×2160", "ko" => "3840×2160" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_default_new_canvas(3840, 2160, app.preferences.default_new_bg_argb)
                } else {
                    Button(
                        id: pref_cvs_4k_off,
                        label: tr! { "zh-Hans" => "3840×2160", "zh-Hant" => "3840×2160", "en" => "3840×2160", "ja" => "3840×2160", "ko" => "3840×2160" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_default_new_canvas(3840, 2160, app.preferences.default_new_bg_argb)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_canvas_presets(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::CanvasPresets {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "常用画幅", "zh-Hant" => "常用畫幅", "en" => "Common Presets", "ja" => "定番サイズ", "ko" => "자주 쓰는 규격" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "常用画幅", "zh-Hant" => "常用畫幅", "en" => "Common Presets", "ja" => "定番サイズ", "ko" => "자주 쓰는 규격" },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_canvas_presets(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::CanvasPresets {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "常用画幅", "zh-Hant" => "常用畫幅", "en" => "Common Presets", "ja" => "定番サイズ", "ko" => "자주 쓰는 규격" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "常用画幅", "zh-Hant" => "常用畫幅", "en" => "Common Presets", "ja" => "定番サイズ", "ko" => "자주 쓰는 규격" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_seg_canvas_presets(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_ctrl_canvas_width_track(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 260, height: 28) {
            if draft.pref_width_active {
                Stack(variant: scrub_box_active, width: 260, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 260, height: 28) {}
            }
            Swipe(
                id: pref_def_w_track,
                label: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
                value: draft.pref_width_draft,
                min: 0.0,
                max: 254.0,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.pref_width_active,
            ) {
                Stack(width: 260, height: 28) {
                    Positioned(x: 2, y: 1, width: draft.pref_width_draft, height: 20) {
                        Canvas {
                            Shape(kind: rect, fill: accent, opacity: 0.14)
                        }
                    }
                    Column(gap: 0, width: 258, height: 26, align: center) {
                        Row(gap: 6, padding_x: 8, padding_y: 0, width: 258, height: 18, align: center) {
                            Spacer
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{v} px",
                                    "zh-Hant" => "{v} px",
                                    "en" => "{v} px",
                                    "ja" => "{v} px",
                                    "ko" => "{v} px";
                                    v: app.preferences.default_new_width
                                },
                                style: code,
                                lines: 1,
                            )
                        }
                        pref_scrub_track(pos: draft.pref_width_draft)
                    }
                }
            } => app.set_default_new_width_track_pos(draft.pref_width_draft)
        }
    }
}

#[component]
pub fn pref_ctrl_canvas_width_input(app: misarin::Client) -> impl View {
    ui! {
        NumberInput(
            id: pref_def_w,
            label: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
            label_hidden: true,
            current: app.preferences.default_new_width,
            min: 1,
            max: 16000,
            step: 64,
            precision: 0,
        ) => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, app.preferences.default_new_bg_argb)
    }
}

#[component]
pub fn pref_row_canvas_width(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasWidth {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
                        )
                    }
                }
                Flow(gap: 8) {
                    pref_ctrl_canvas_width_track(app: app)
                    pref_ctrl_canvas_width_input(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasWidth {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    Row(gap: 16, align: center) {
                        pref_ctrl_canvas_width_track(app: app)
                        pref_ctrl_canvas_width_input(app: app)
                    }
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_ctrl_canvas_height_track(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 260, height: 28) {
            if draft.pref_height_active {
                Stack(variant: scrub_box_active, width: 260, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 260, height: 28) {}
            }
            Swipe(
                id: pref_def_h_track,
                label: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
                value: draft.pref_height_draft,
                min: 0.0,
                max: 254.0,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.pref_height_active,
            ) {
                Stack(width: 260, height: 28) {
                    Positioned(x: 2, y: 1, width: draft.pref_height_draft, height: 20) {
                        Canvas {
                            Shape(kind: rect, fill: accent, opacity: 0.14)
                        }
                    }
                    Column(gap: 0, width: 258, height: 26, align: center) {
                        Row(gap: 6, padding_x: 8, padding_y: 0, width: 258, height: 18, align: center) {
                            Spacer
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{v} px",
                                    "zh-Hant" => "{v} px",
                                    "en" => "{v} px",
                                    "ja" => "{v} px",
                                    "ko" => "{v} px";
                                    v: app.preferences.default_new_height
                                },
                                style: code,
                                lines: 1,
                            )
                        }
                        pref_scrub_track(pos: draft.pref_height_draft)
                    }
                }
            } => app.set_default_new_height_track_pos(draft.pref_height_draft)
        }
    }
}

#[component]
pub fn pref_ctrl_canvas_height_input(app: misarin::Client) -> impl View {
    ui! {
        NumberInput(
            id: pref_def_h,
            label: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
            label_hidden: true,
            current: app.preferences.default_new_height,
            min: 1,
            max: 16000,
            step: 64,
            precision: 0,
        ) => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, app.preferences.default_new_bg_argb)
    }
}

#[component]
pub fn pref_row_canvas_height(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasHeight {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
                        )
                    }
                }
                Flow(gap: 8) {
                    pref_ctrl_canvas_height_track(app: app)
                    pref_ctrl_canvas_height_input(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasHeight {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    Row(gap: 16, align: center) {
                        pref_ctrl_canvas_height_track(app: app)
                        pref_ctrl_canvas_height_input(app: app)
                    }
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_seg_canvas_bg(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.default_new_bg_argb == 4294967295 {
                    Button(
                        id: pref_bg_white_on,
                        label: tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" },
                        height: 26,
                        variant: pref_seg_active,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_white, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" }, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4294967295)
                } else {
                    Button(
                        id: pref_bg_white_off,
                        label: tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" },
                        height: 26,
                        variant: pref_seg_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_white, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" }, emphasis: secondary, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4294967295)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}

                if app.preferences.default_new_bg_argb == 0 {
                    Button(
                        id: pref_bg_trans_on,
                        label: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Transparent", "ja" => "透明", "ko" => "투명" },
                        height: 26,
                        variant: pref_seg_active,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            pref_checker_swatch()
                            Text(content: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Transparent", "ja" => "透明", "ko" => "투명" }, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 0)
                } else {
                    Button(
                        id: pref_bg_trans_off,
                        label: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Transparent", "ja" => "透明", "ko" => "투명" },
                        height: 26,
                        variant: pref_seg_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            pref_checker_swatch()
                            Text(content: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Transparent", "ja" => "透明", "ko" => "투명" }, emphasis: secondary, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 0)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}

                if app.preferences.default_new_bg_argb == 4286611584
                    || app.preferences.default_new_bg_argb == 4292401368
                {
                    Button(
                        id: pref_bg_gray_on,
                        label: tr! { "zh-Hans" => "中灰", "zh-Hant" => "中灰", "en" => "Gray", "ja" => "グレー", "ko" => "회색" },
                        height: 26,
                        variant: pref_seg_active,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_gray, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "中灰", "zh-Hant" => "中灰", "en" => "Gray", "ja" => "グレー", "ko" => "회색" }, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4286611584)
                } else {
                    Button(
                        id: pref_bg_gray_off,
                        label: tr! { "zh-Hans" => "中灰", "zh-Hant" => "中灰", "en" => "Gray", "ja" => "グレー", "ko" => "회색" },
                        height: 26,
                        variant: pref_seg_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_gray, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "中灰", "zh-Hant" => "中灰", "en" => "Gray", "ja" => "グレー", "ko" => "회색" }, emphasis: secondary, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4286611584)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}

                if app.preferences.default_new_bg_argb == 4280821800 {
                    Button(
                        id: pref_bg_dark_on,
                        label: tr! { "zh-Hans" => "暗灰", "zh-Hant" => "暗灰", "en" => "Dark Gray", "ja" => "濃灰", "ko" => "어두운 회색" },
                        height: 26,
                        variant: pref_seg_active,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_dark, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "暗灰", "zh-Hant" => "暗灰", "en" => "Dark Gray", "ja" => "濃灰", "ko" => "어두운 회색" }, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4280821800)
                } else {
                    Button(
                        id: pref_bg_dark_off,
                        label: tr! { "zh-Hans" => "暗灰", "zh-Hant" => "暗灰", "en" => "Dark Gray", "ja" => "濃灰", "ko" => "어두운 회색" },
                        height: 26,
                        variant: pref_seg_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_dark, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "暗灰", "zh-Hant" => "暗灰", "en" => "Dark Gray", "ja" => "濃灰", "ko" => "어두운 회색" }, emphasis: secondary, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4280821800)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_canvas_bg(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasBackground {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "默认背景", "zh-Hant" => "預設背景", "en" => "Default Background", "ja" => "既定の背景", "ko" => "기본 배경" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "默认背景", "zh-Hant" => "預設背景", "en" => "Default Background", "ja" => "既定の背景", "ko" => "기본 배경" },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_canvas_bg(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasBackground {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "默认背景", "zh-Hant" => "預設背景", "en" => "Default Background", "ja" => "既定の背景", "ko" => "기본 배경" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "默认背景", "zh-Hant" => "預設背景", "en" => "Default Background", "ja" => "既定の背景", "ko" => "기본 배경" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_seg_canvas_bg(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_seg_canvas_filter(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.canvas_filter_mode == CanvasFilterMode::Smart {
                    Button(
                        id: pref_filter_smart_on,
                        label: tr! { "zh-Hans" => "智能", "zh-Hant" => "智慧", "en" => "Smart", "ja" => "スマート", "ko" => "스마트" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Smart)
                } else {
                    Button(
                        id: pref_filter_smart_off,
                        label: tr! { "zh-Hans" => "智能", "zh-Hant" => "智慧", "en" => "Smart", "ja" => "スマート", "ko" => "스마트" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Smart)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.canvas_filter_mode == CanvasFilterMode::Smooth {
                    Button(
                        id: pref_filter_smooth_on,
                        label: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "부드럽게" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Smooth)
                } else {
                    Button(
                        id: pref_filter_smooth_off,
                        label: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "부드럽게" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Smooth)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.canvas_filter_mode == CanvasFilterMode::Nearest {
                    Button(
                        id: pref_filter_nearest_on,
                        label: tr! { "zh-Hans" => "最邻近", "zh-Hant" => "最鄰近", "en" => "Nearest", "ja" => "ニアレスト", "ko" => "최근접" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Nearest)
                } else {
                    Button(
                        id: pref_filter_nearest_off,
                        label: tr! { "zh-Hans" => "最邻近", "zh-Hant" => "最鄰近", "en" => "Nearest", "ja" => "ニアレスト", "ko" => "최근접" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Nearest)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_canvas_filter(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::CanvasFilterMode {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "缩放过滤模式", "zh-Hant" => "縮放過濾模式", "en" => "Scaling Filter", "ja" => "表示補間モード", "ko" => "스케일링 필터" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "缩放过滤模式", "zh-Hant" => "縮放過濾模式", "en" => "Scaling Filter", "ja" => "表示補間モード", "ko" => "스케일링 필터" },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_canvas_filter(app: app)
                }
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::CanvasFilterMode {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "缩放过滤模式", "zh-Hant" => "縮放過濾模式", "en" => "Scaling Filter", "ja" => "表示補間モード", "ko" => "스케일링 필터" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "缩放过滤模式", "zh-Hant" => "縮放過濾模式", "en" => "Scaling Filter", "ja" => "表示補間モード", "ko" => "스케일링 필터" },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_seg_canvas_filter(app: app)
                Spacer
            }
        }
    }
}

/// Tab 2: Canvas (4 quick presets, Width/Height scrub tracks + exact NumberInput, 4 background swatches, scaling filter).
#[component]
pub fn preferences_canvas_tab(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "默认新建画布",
                        "zh-Hant" => "預設新建畫布",
                        "en" => "Default New Canvas",
                        "ja" => "新規キャンバス既定値",
                        "ko" => "기본 새 캔버스"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
            }
            Divider
            pref_row_canvas_presets(app: app, compact: compact)
            Divider
            pref_row_canvas_width(app: app, compact: compact)
            Divider
            pref_row_canvas_height(app: app, compact: compact)

            Stack(height: 10) {}
            Row(gap: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "画布与渲染",
                        "zh-Hant" => "畫布與渲染",
                        "en" => "Canvas & Rendering",
                        "ja" => "キャンバスと描画",
                        "ko" => "캔버스 및 렌더링"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
            }
            Divider
            pref_row_canvas_bg(app: app, compact: compact)
            Divider
            pref_row_canvas_filter(app: app, compact: compact)
        }
    }
}
