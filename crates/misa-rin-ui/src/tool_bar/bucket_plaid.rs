//! Reusable bucket plaid texture controls shared by the top 34px tool bar and docked SAI2 panel.

use super::{scrub_tick_track, scrub_tick_track_props};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, PlaidColorMode};

/// Plaid preset selector trigger (true-color swatch + active preset name) with 2-column grid popover.
#[component]
pub fn bucket_plaid_preset_control(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: topbar_ctrl_box, height: 28) {
            Row(gap: 0, padding_x: 3, padding_y: 0, height: 26, align: center) {
                Button(
                    id: bkt_plaid_preset_thumb_btn,
                    label: app.tools.bucket_plaid_preset_name,
                    height: 24,
                    variant: swatch_btn,
                ) {
                    Row(gap: 0, padding_x: 2, padding_y: 0, height: 22, align: center) {
                        Stack(variant: plaid_thumb_frame, width: 24, height: 18) {
                            Image(
                                source: app.tools.bucket_plaid_preview,
                                width: 22,
                                height: 16,
                                fit: cover,
                                label: app.tools.bucket_plaid_preset_name,
                            )
                        }
                    }
                } => draft.bucket_plaid_preset_pop_open.toggle()

                PopoverButton(
                    id: bkt_plaid_preset_pop_btn,
                    label: app.tools.bucket_plaid_preset_name,
                    height: 26,
                    prominence: plain,
                    placement: below,
                    presented: draft.bucket_plaid_preset_pop_open,
                ) {
                    bucket_plaid_preset_popover(app: app)
                }
            }
        }
    }
}

/// 2-column visual grid popover of built-in and custom plaid presets + "Custom…" action.
#[component]
pub fn bucket_plaid_preset_popover(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 304) {
            Row(gap: 6, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "格纹预设",
                        "zh-Hant" => "格紋預設",
                        "en" => "Plaid Presets",
                        "ja" => "チェック柄プリセット",
                        "ko" => "체크 무늬 프리셋",
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Button(
                    id: bkt_plaid_open_editor,
                    label: tr! {
                        "zh-Hans" => "自定义…",
                        "zh-Hant" => "自訂…",
                        "en" => "Custom…",
                        "ja" => "カスタム…",
                        "ko" => "사용자 지정…",
                    },
                    height: 24,
                    variant: sharp_btn,
                ) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "自定义…",
                            "zh-Hant" => "自訂…",
                            "en" => "Custom…",
                            "ja" => "カスタム…",
                            "ko" => "사용자 지정…",
                        },
                        font_size: 11,
                        lines: 1,
                    )
                } => app.open_bucket_plaid_editor("")
            }

            Stack(height: 280) {
                ScrollView {
                    Flow(gap: 6) {
                    ForEach(items: app.tools.bucket_plaid_presets, key: id) |item| {
                        if item.id == app.tools.bucket_plaid_preset_id {
                            Stack(variant: plaid_card_active, width: 138) {
                                Column(gap: 3, padding: 4) {
                                    Button(
                                        id: bkt_plaid_card_on,
                                        label: item.name,
                                        width: fill,
                                        variant: swatch_btn,
                                    ) {
                                        Image(
                                            source: item.preview_image,
                                            width: 128,
                                            height: 46,
                                            fit: cover,
                                            label: item.name,
                                        )
                                    } => app.set_bucket_plaid_preset(item.id)
                                    Row(gap: 2, padding_x: 2, height: 20, align: center) {
                                        Button(
                                            id: bkt_plaid_name_on,
                                            label: item.name,
                                            width: fill,
                                            height: 20,
                                            variant: bare_tab_active,
                                        ) {
                                            Text(content: item.name, style: caption, bold: true, lines: 1)
                                        } => app.set_bucket_plaid_preset(item.id)
                                        if item.is_custom {
                                            IconButton(
                                                id: bkt_plaid_edit_on,
                                                icon: "assets/icons/layer_rename.svg",
                                                font_size: 11,
                                                height: 18,
                                                prominence: plain,
                                                label: tr! { "zh-Hans" => "编辑", "zh-Hant" => "編輯", "en" => "Edit", "ja" => "編集", "ko" => "편집" },
                                            ) => app.open_bucket_plaid_editor(item.id)
                                            IconButton(
                                                id: bkt_plaid_del_on,
                                                icon: "assets/icons/trash.svg",
                                                font_size: 11,
                                                height: 18,
                                                prominence: plain,
                                                variant: floating_card_close,
                                                label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                            ) => app.delete_bucket_plaid_custom_preset(item.id)
                                        }
                                    }
                                }
                            }
                        } else {
                            Stack(variant: plaid_card_idle, width: 138) {
                                Column(gap: 3, padding: 4) {
                                    Button(
                                        id: bkt_plaid_card_off,
                                        label: item.name,
                                        width: fill,
                                        variant: swatch_btn,
                                    ) {
                                        Image(
                                            source: item.preview_image,
                                            width: 128,
                                            height: 46,
                                            fit: cover,
                                            label: item.name,
                                        )
                                    } => app.set_bucket_plaid_preset(item.id)
                                    Row(gap: 2, padding_x: 2, height: 20, align: center) {
                                        Button(
                                            id: bkt_plaid_name_off,
                                            label: item.name,
                                            width: fill,
                                            height: 20,
                                            variant: bare_tab_idle,
                                        ) {
                                            Text(content: item.name, style: caption, emphasis: secondary, lines: 1)
                                        } => app.set_bucket_plaid_preset(item.id)
                                        if item.is_custom {
                                            IconButton(
                                                id: bkt_plaid_edit_off,
                                                icon: "assets/icons/layer_rename.svg",
                                                font_size: 11,
                                                height: 18,
                                                prominence: plain,
                                                label: tr! { "zh-Hans" => "编辑", "zh-Hant" => "編輯", "en" => "Edit", "ja" => "編集", "ko" => "편집" },
                                            ) => app.open_bucket_plaid_editor(item.id)
                                            IconButton(
                                                id: bkt_plaid_del_off,
                                                icon: "assets/icons/trash.svg",
                                                font_size: 11,
                                                height: 18,
                                                prominence: plain,
                                                variant: floating_card_close,
                                                label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                            ) => app.delete_bucket_plaid_custom_preset(item.id)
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
}

/// Bucket plaid repeat tile size scrub box (`16..=512 px`) + wheel + exact numeric & quick presets popover.
#[component]
pub fn bucket_plaid_tile_size_control(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 112, height: 28) {
            if draft.scrub_bucket_plaid_tile_size_active {
                Stack(variant: scrub_box_active, width: 112, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 112, height: 28) {}
                Watch(value: app.tools.bucket_plaid_tile_size) => draft.scrub_bucket_plaid_tile_size.set(app.tools.bucket_plaid_tile_size)
            }
            if !draft.bucket_plaid_tile_size_pop_open {
                Watch(value: app.tools.bucket_plaid_tile_size) => draft.bucket_plaid_tile_size_input.set(app.tools.bucket_plaid_tile_size)
            }
            Row(gap: 0, width: 112, height: 28, align: center) {
                Swipe(
                    id: scrub_bkt_plaid_sz,
                    label: tr! { "zh-Hans" => "格距", "zh-Hant" => "格距", "en" => "Tile", "ja" => "柄幅", "ko" => "간격" },
                    value: draft.scrub_bucket_plaid_tile_size,
                    min: 16,
                    max: 512,
                    axis: horizontal,
                    distance: 220,
                    continuous: true,
                    active: draft.scrub_bucket_plaid_tile_size_active,
                ) {
                    Stack(width: 92, height: 28) {
                        WheelUp => app.step_bucket_plaid_tile_size(4.0)
                        WheelDown => app.step_bucket_plaid_tile_size(-4.0)
                        Column(gap: 0, width: 92, height: 26, align: center) {
                            Row(gap: 4, padding_x: 5, padding_y: 0, width: 92, height: 20, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "格距", "zh-Hant" => "格距", "en" => "Tile", "ja" => "柄幅", "ko" => "간격" },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.tools.bucket_plaid_tile_size },
                                    style: code,
                                    lines: 1,
                                )
                            }
                            scrub_tick_track(pos: app.tools.bucket_plaid_tile_size_pos)
                        }
                    }
                } => app.set_bucket_plaid_tile_size(draft.scrub_bucket_plaid_tile_size)
                Divider
                Stack(width: 19, height: 26, align: center) {
                    PopoverButton(
                        id: bkt_plaid_sz_pop_btn,
                        icon: "chevron.down",
                        font_size: 9,
                        label: tr! { "zh-Hans" => "格距预设", "zh-Hant" => "格距預設", "en" => "Tile Size Presets", "ja" => "柄幅プリセット", "ko" => "간격 프리셋" },
                        height: 19,
                        prominence: plain,
                        placement: below,
                        presented: draft.bucket_plaid_tile_size_pop_open,
                    ) {
                        bucket_plaid_tile_size_popover(app: app)
                    }
                }
            }
        }
    }
}

/// Bucket plaid tile size exact numeric input and quick preset buttons (`32 / 64 / 96 / 128 / 192`).
#[component]
pub fn bucket_plaid_tile_size_popover(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 244) {
            NumberInput(
                id: bkt_plaid_sz_exact,
                label: tr! { "zh-Hans" => "格距 (px)", "zh-Hant" => "格距 (px)", "en" => "Tile Size (px)", "ja" => "柄幅 (px)", "ko" => "간격 (px)" },
                value: draft.bucket_plaid_tile_size_input,
                min: 16,
                max: 512,
                step: 4,
                precision: 0,
            ) => app.set_bucket_plaid_tile_size(draft.bucket_plaid_tile_size_input)

            Row(gap: 4, align: center) {
                Button(id: bkt_plaid_sz_32, label: tr! { "zh-Hans" => "32", "zh-Hant" => "32", "en" => "32", "ja" => "32", "ko" => "32" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "32", "zh-Hant" => "32", "en" => "32", "ja" => "32", "ko" => "32" }, font_size: 11, lines: 1)
                } => app.set_bucket_plaid_tile_size(32.0)
                Button(id: bkt_plaid_sz_64, label: tr! { "zh-Hans" => "64", "zh-Hant" => "64", "en" => "64", "ja" => "64", "ko" => "64" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "64", "zh-Hant" => "64", "en" => "64", "ja" => "64", "ko" => "64" }, font_size: 11, lines: 1)
                } => app.set_bucket_plaid_tile_size(64.0)
                Button(id: bkt_plaid_sz_96, label: tr! { "zh-Hans" => "96", "zh-Hant" => "96", "en" => "96", "ja" => "96", "ko" => "96" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "96", "zh-Hant" => "96", "en" => "96", "ja" => "96", "ko" => "96" }, font_size: 11, lines: 1)
                } => app.set_bucket_plaid_tile_size(96.0)
                Button(id: bkt_plaid_sz_128, label: tr! { "zh-Hans" => "128", "zh-Hant" => "128", "en" => "128", "ja" => "128", "ko" => "128" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "128", "zh-Hant" => "128", "en" => "128", "ja" => "128", "ko" => "128" }, font_size: 11, lines: 1)
                } => app.set_bucket_plaid_tile_size(128.0)
                Button(id: bkt_plaid_sz_192, label: tr! { "zh-Hans" => "192", "zh-Hant" => "192", "en" => "192", "ja" => "192", "ko" => "192" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "192", "zh-Hant" => "192", "en" => "192", "ja" => "192", "ko" => "192" }, font_size: 11, lines: 1)
                } => app.set_bucket_plaid_tile_size(192.0)
            }
        }
    }
}

/// Bucket plaid rotation angle scrub box (`-180..=180°`) + wheel + exact numeric & quick presets popover.
#[component]
pub fn bucket_plaid_angle_control(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 104, height: 28) {
            if draft.scrub_bucket_plaid_angle_active {
                Stack(variant: scrub_box_active, width: 104, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 104, height: 28) {}
                Watch(value: app.tools.bucket_plaid_angle_deg) => draft.scrub_bucket_plaid_angle.set(app.tools.bucket_plaid_angle_deg)
            }
            if !draft.bucket_plaid_angle_pop_open {
                Watch(value: app.tools.bucket_plaid_angle_deg) => draft.bucket_plaid_angle_input.set(app.tools.bucket_plaid_angle_deg)
            }
            Row(gap: 0, width: 104, height: 28, align: center) {
                Swipe(
                    id: scrub_bkt_plaid_ang,
                    label: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" },
                    value: draft.scrub_bucket_plaid_angle,
                    min: -180,
                    max: 180,
                    axis: horizontal,
                    distance: 180,
                    continuous: true,
                    active: draft.scrub_bucket_plaid_angle_active,
                ) {
                    Stack(width: 84, height: 28) {
                        WheelUp => app.step_bucket_plaid_angle_deg(5.0)
                        WheelDown => app.step_bucket_plaid_angle_deg(-5.0)
                        Column(gap: 0, width: 84, height: 26, align: center) {
                            Row(gap: 4, padding_x: 5, padding_y: 0, width: 84, height: 20, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.tools.bucket_plaid_angle_deg },
                                    style: code,
                                    lines: 1,
                                )
                            }
                            scrub_tick_track(pos: app.tools.bucket_plaid_angle_pos)
                        }
                    }
                } => app.set_bucket_plaid_angle_deg(draft.scrub_bucket_plaid_angle)
                Divider
                Stack(width: 19, height: 26, align: center) {
                    PopoverButton(
                        id: bkt_plaid_ang_pop_btn,
                        icon: "chevron.down",
                        font_size: 9,
                        label: tr! { "zh-Hans" => "角度预设", "zh-Hant" => "角度預設", "en" => "Angle Presets", "ja" => "角度プリセット", "ko" => "각도 프리셋" },
                        height: 19,
                        prominence: plain,
                        placement: below,
                        presented: draft.bucket_plaid_angle_pop_open,
                    ) {
                        bucket_plaid_angle_popover(app: app)
                    }
                }
            }
        }
    }
}

/// Bucket plaid angle exact numeric input and quick preset buttons (`-30° / -15° / 0° / 15° / 30° / 45°`).
#[component]
pub fn bucket_plaid_angle_popover(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 244) {
            NumberInput(
                id: bkt_plaid_ang_exact,
                label: tr! { "zh-Hans" => "角度 (°)", "zh-Hant" => "角度 (°)", "en" => "Angle (°)", "ja" => "角度 (°)", "ko" => "각도 (°)" },
                value: draft.bucket_plaid_angle_input,
                min: -180,
                max: 180,
                step: 1,
                precision: 0,
            ) => app.set_bucket_plaid_angle_deg(draft.bucket_plaid_angle_input)

            Column(gap: 4) {
                Row(gap: 4, align: center) {
                    Button(id: bkt_plaid_ang_n30, label: tr! { "zh-Hans" => "-30°", "zh-Hant" => "-30°", "en" => "-30°", "ja" => "-30°", "ko" => "-30°" }, width: fill, height: 24, variant: sharp_btn) {
                        Text(content: tr! { "zh-Hans" => "-30°", "zh-Hant" => "-30°", "en" => "-30°", "ja" => "-30°", "ko" => "-30°" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_angle_deg(-30.0)
                    Button(id: bkt_plaid_ang_n15, label: tr! { "zh-Hans" => "-15°", "zh-Hant" => "-15°", "en" => "-15°", "ja" => "-15°", "ko" => "-15°" }, width: fill, height: 24, variant: sharp_btn) {
                        Text(content: tr! { "zh-Hans" => "-15°", "zh-Hant" => "-15°", "en" => "-15°", "ja" => "-15°", "ko" => "-15°" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_angle_deg(-15.0)
                    Button(id: bkt_plaid_ang_0, label: tr! { "zh-Hans" => "0°", "zh-Hant" => "0°", "en" => "0°", "ja" => "0°", "ko" => "0°" }, width: fill, height: 24, variant: sharp_btn) {
                        Text(content: tr! { "zh-Hans" => "0°", "zh-Hant" => "0°", "en" => "0°", "ja" => "0°", "ko" => "0°" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_angle_deg(0.0)
                }
                Row(gap: 4, align: center) {
                    Button(id: bkt_plaid_ang_15, label: tr! { "zh-Hans" => "15°", "zh-Hant" => "15°", "en" => "15°", "ja" => "15°", "ko" => "15°" }, width: fill, height: 24, variant: sharp_btn) {
                        Text(content: tr! { "zh-Hans" => "15°", "zh-Hant" => "15°", "en" => "15°", "ja" => "15°", "ko" => "15°" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_angle_deg(15.0)
                    Button(id: bkt_plaid_ang_30, label: tr! { "zh-Hans" => "30°", "zh-Hant" => "30°", "en" => "30°", "ja" => "30°", "ko" => "30°" }, width: fill, height: 24, variant: sharp_btn) {
                        Text(content: tr! { "zh-Hans" => "30°", "zh-Hant" => "30°", "en" => "30°", "ja" => "30°", "ko" => "30°" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_angle_deg(30.0)
                    Button(id: bkt_plaid_ang_45, label: tr! { "zh-Hans" => "45°", "zh-Hant" => "45°", "en" => "45°", "ja" => "45°", "ko" => "45°" }, width: fill, height: 24, variant: sharp_btn) {
                        Text(content: tr! { "zh-Hans" => "45°", "zh-Hant" => "45°", "en" => "45°", "ja" => "45°", "ko" => "45°" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_angle_deg(45.0)
                }
            }
        }
    }
}

/// Compact 3-way coloring mode segmented switcher (`完整` / `透明` / `前景色`).
#[component]
pub fn bucket_plaid_color_mode_segment(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 26) {
            Row(gap: 0, height: 24, align: center) {
                if app.tools.bucket_plaid_color_mode == PlaidColorMode::PresetFull {
                    Button(
                        id: bkt_plaid_cm_full_on,
                        label: tr! { "zh-Hans" => "完整", "zh-Hant" => "完整", "en" => "Full", "ja" => "標準", "ko" => "전체" },
                        height: 24,
                        variant: pref_seg_active,
                    ) {
                        Text(content: tr! { "zh-Hans" => "完整", "zh-Hant" => "完整", "en" => "Full", "ja" => "標準", "ko" => "전체" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_color_mode(PlaidColorMode::PresetFull)
                } else {
                    Button(
                        id: bkt_plaid_cm_full_off,
                        label: tr! { "zh-Hans" => "完整", "zh-Hant" => "完整", "en" => "Full", "ja" => "標準", "ko" => "전체" },
                        height: 24,
                        variant: pref_seg_idle,
                    ) {
                        Text(content: tr! { "zh-Hans" => "完整", "zh-Hant" => "完整", "en" => "Full", "ja" => "標準", "ko" => "전체" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_color_mode(PlaidColorMode::PresetFull)
                }

                Divider

                if app.tools.bucket_plaid_color_mode == PlaidColorMode::TransparentOverlay {
                    Button(
                        id: bkt_plaid_cm_trans_on,
                        label: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Overlay", "ja" => "透過", "ko" => "투명" },
                        height: 24,
                        variant: pref_seg_active,
                    ) {
                        Text(content: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Overlay", "ja" => "透過", "ko" => "투명" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_color_mode(PlaidColorMode::TransparentOverlay)
                } else {
                    Button(
                        id: bkt_plaid_cm_trans_off,
                        label: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Overlay", "ja" => "透過", "ko" => "투명" },
                        height: 24,
                        variant: pref_seg_idle,
                    ) {
                        Text(content: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Overlay", "ja" => "透過", "ko" => "투명" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_color_mode(PlaidColorMode::TransparentOverlay)
                }

                Divider

                if app.tools.bucket_plaid_color_mode == PlaidColorMode::ForegroundDerived {
                    Button(
                        id: bkt_plaid_cm_fg_on,
                        label: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "FG", "ja" => "描画色", "ko" => "전경색" },
                        height: 24,
                        variant: pref_seg_active,
                    ) {
                        Text(content: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "FG", "ja" => "描画色", "ko" => "전경색" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_color_mode(PlaidColorMode::ForegroundDerived)
                } else {
                    Button(
                        id: bkt_plaid_cm_fg_off,
                        label: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "FG", "ja" => "描画色", "ko" => "전경색" },
                        height: 24,
                        variant: pref_seg_idle,
                    ) {
                        Text(content: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "FG", "ja" => "描画色", "ko" => "전경색" }, font_size: 11, lines: 1)
                    } => app.set_bucket_plaid_color_mode(PlaidColorMode::ForegroundDerived)
                }
            }
        }
    }
}

/// Plaid coloring mode + Twill + Drag-to-Scale controls for the 34px top inline bar.
#[component]
pub fn bucket_plaid_mode_controls(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            bucket_plaid_color_mode_segment(app: app)
            Switch(
                id: bkt_plaid_twill,
                label: tr! { "zh-Hans" => "斜纹", "zh-Hant" => "斜紋", "en" => "Twill", "ja" => "ツイル", "ko" => "능직" },
                checked: app.tools.bucket_plaid_twill,
                style: checkbox,
            ) => app.set_bucket_plaid_twill(app.tools.bucket_plaid_twill)
            Switch(
                id: bkt_plaid_drag_scale,
                label: tr! { "zh-Hans" => "拖拽调格距", "zh-Hant" => "拖曳調格距", "en" => "Drag Scale", "ja" => "ドラッグ拡大", "ko" => "드래그 크기" },
                checked: app.tools.bucket_plaid_drag_scale,
                style: checkbox,
            ) => app.set_bucket_plaid_drag_scale(app.tools.bucket_plaid_drag_scale)
        }
    }
}

/// Docked/flow variant of `bucket_plaid_mode_controls` for the narrow SAI2 left panel.
#[component]
pub fn bucket_plaid_mode_controls_docked(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            bucket_plaid_color_mode_segment(app: app)
            Flow(gap: 8) {
                Switch(
                    id: sai2_bkt_plaid_twill,
                    label: tr! { "zh-Hans" => "斜纹", "zh-Hant" => "斜紋", "en" => "Twill", "ja" => "ツイル", "ko" => "능직" },
                    checked: app.tools.bucket_plaid_twill,
                    style: checkbox,
                ) => app.set_bucket_plaid_twill(app.tools.bucket_plaid_twill)
                Switch(
                    id: sai2_bkt_plaid_drag_scale,
                    label: tr! { "zh-Hans" => "拖拽调格距", "zh-Hant" => "拖曳調格距", "en" => "Drag Scale", "ja" => "ドラッグ拡大", "ko" => "드래그 크기" },
                    checked: app.tools.bucket_plaid_drag_scale,
                    style: checkbox,
                ) => app.set_bucket_plaid_drag_scale(app.tools.bucket_plaid_drag_scale)
            }
        }
    }
}
