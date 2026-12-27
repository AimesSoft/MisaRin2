//! New Canvas modal (Direction 1 — Left Preset List + Right Clean Preview & Compact 3-Row Form).
//!
//! Layout (`940 × 660`, matching Preferences modal size, no top-right close X button):
//! - Header (`38px`): title only.
//! - Left column (`310px`): 5 category filters (`All / Square / Screen / Print / Pixel`) + spacious
//!   single-column preset list (`42px` rows, `4px` gap, `body` font size). Selecting a preset
//!   populates the draft and live preview without creating immediately.
//! - Right column (`629px`): clean darkroom aspect/background preview well (`356px`) + 3-row
//!   form (`Title`, `Width ⇄ Height + Aspect Lock`, `Background`) using readable `body` labels.
//! - Footer (`44px`): right-aligned `Cancel` and `Create`.

use crate::preferences_ui::{pref_checker_swatch, pref_checker_swatch_props};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, NewCanvasCategory};

/// Main New Canvas modal (`940 × 660`, same footprint as Preferences).
#[component]
pub fn new_canvas_modal(app: misarin::Client) -> impl View {
    ui! {
        Modal(width: 940, height: 660, cover: compact) {
            Stack(variant: pref_modal_shell, width: 940, height: 660) {
                Column(gap: 0, width: 940, height: 660) {
                    // Header (38px, matching Preferences title bar, no top-right X)
                    Stack(variant: pref_header_bar, width: 940, height: 38, align: leading) {
                        Row(padding_x: 16, width: 940, height: 38, align: center) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "新建画布",
                                    "zh-Hant" => "新建畫布",
                                    "en" => "New Canvas",
                                    "ja" => "新規キャンバス",
                                    "ko" => "새 캔버스"
                                },
                                style: headline,
                                lines: 1,
                            )
                            Spacer
                        }
                    }

                    Stack(variant: pref_rule_line, width: 940, height: 1) {}

                    // Main Two-Column Body (576px, matching Preferences body height)
                    Row(gap: 0, width: 940, height: 576, align: top) {
                        nc_preset_sidebar(app: app)
                        Stack(variant: pref_rule_line, width: 1, height: 576) {}
                        nc_detail_column(app: app)
                    }

                    Stack(variant: pref_rule_line, width: 940, height: 1) {}

                    // Footer (44px, matching Preferences footer bar, right Cancel + Create)
                    Stack(variant: pref_footer_bar, width: 940, height: 44, align: center) {
                        Row(gap: 10, padding_x: 16, width: 940, height: 44, align: center) {
                            Spacer
                            Button(
                                id: nc_cancel,
                                label: tr! {
                                    "zh-Hans" => "取消",
                                    "zh-Hant" => "取消",
                                    "en" => "Cancel",
                                    "ja" => "キャンセル",
                                    "ko" => "취소"
                                },
                                role: cancel,
                                variant: sharp_btn,
                            ) => app.close_dialog()
                            Button(
                                id: nc_create,
                                label: tr! {
                                    "zh-Hans" => "创建",
                                    "zh-Hant" => "建立",
                                    "en" => "Create",
                                    "ja" => "作成",
                                    "ko" => "만들기"
                                },
                                prominence: prominent,
                                variant: sharp_primary,
                            ) => app.confirm_new_canvas()
                        }
                    }
                }
            }
        } => app.close_dialog()
    }
}

/// Left column (`310 × 576`): 5 category tabs + spacious single-column preset list.
#[component]
pub fn nc_preset_sidebar(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_sidebar_bg, width: 310, height: 576, align: top) {
            Column(gap: 0, width: 310, height: 576) {
                // Category filter bar (42px, 62px × 5)
                Row(gap: 0, width: 310, height: 42, align: center) {
                    nc_cat_all(app: app)
                    nc_cat_square(app: app)
                    nc_cat_screen(app: app)
                    nc_cat_print(app: app)
                    nc_cat_pixel(app: app)
                }

                Stack(variant: pref_rule_line, width: 310, height: 1) {}

                // Spacious single-column preset list with aspect-accurate canvas graphic + text (533px)
                Stack(width: 310, height: 533, align: top) {
                    ScrollView {
                        Column(gap: 4, padding_y: 8, width: 310) {
                            ForEach(items: app.new_canvas.presets, key: id) |preset| {
                                if preset.selected {
                                    Stack(variant: nc_preset_row_active, width: 310, height: 56, align: leading) {
                                        Button(
                                            id: nc_preset_sel,
                                            label: preset.name,
                                            width: fill,
                                            height: 56,
                                            variant: nc_preset_btn,
                                        ) {
                                            Row(gap: 0, width: 310, height: 56, align: center) {
                                                Stack(variant: active_accent_line, width: 3, height: 56) {}
                                                Row(gap: 14, padding_x: 14, width: 307, height: 56, align: center) {
                                                    Stack(variant: nc_thumb_slot, width: 42, height: 38, align: center) {
                                                        Stack(
                                                            variant: nc_thumb_paper_active,
                                                            width: preset.thumb_width,
                                                            height: preset.thumb_height,
                                                        ) {}
                                                    }
                                                    Column(gap: 3, align: leading) {
                                                        Text(content: preset.name, style: body, bold: true, lines: 1)
                                                        Text(content: preset.size_label, style: code, emphasis: secondary, lines: 1)
                                                    }
                                                    Spacer
                                                }
                                            }
                                        } => app.select_new_canvas_preset(preset.id, preset.width, preset.height)
                                    }
                                } else {
                                    Stack(variant: nc_preset_row_idle, width: 310, height: 56, align: leading) {
                                        Button(
                                            id: nc_preset_row,
                                            label: preset.name,
                                            width: fill,
                                            height: 56,
                                            variant: nc_preset_btn,
                                        ) {
                                            Row(gap: 0, width: 310, height: 56, align: center) {
                                                Stack(width: 3, height: 56) {}
                                                Row(gap: 14, padding_x: 14, width: 307, height: 56, align: center) {
                                                    Stack(variant: nc_thumb_slot, width: 42, height: 38, align: center) {
                                                        Stack(
                                                            variant: nc_thumb_paper_idle,
                                                            width: preset.thumb_width,
                                                            height: preset.thumb_height,
                                                        ) {}
                                                    }
                                                    Column(gap: 3, align: leading) {
                                                        Text(content: preset.name, style: body, lines: 1)
                                                        Text(content: preset.size_label, style: code, emphasis: secondary, lines: 1)
                                                    }
                                                    Spacer
                                                }
                                            }
                                        } => app.select_new_canvas_preset(preset.id, preset.width, preset.height)
                                    }
                                }
                                if preset.divider_after {
                                    Row(padding_x: 16, padding_y: 4, width: 310) {
                                        Stack(variant: pref_rule_line, width: 278, height: 1) {}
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

/// Right column (`629 × 576`): clean aspect/background preview well + readable 3-row form.
#[component]
pub fn nc_detail_column(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_content_bg, width: 629, height: 576, align: top) {
            Column(gap: 0, width: 629, height: 576) {
                // Clean preview well (629 × 356)
                Stack(variant: nc_preview_well, width: 629, height: 356) {
                    Positioned(
                        x: app.new_canvas.preview_x,
                        y: app.new_canvas.preview_y,
                        width: app.new_canvas.preview_width,
                        height: app.new_canvas.preview_height,
                    ) {
                        if app.new_canvas.background_argb == 0 {
                            Image(
                                source: app.new_canvas.checker_preview_url,
                                width: app.new_canvas.preview_width,
                                height: app.new_canvas.preview_height,
                                fit: fill,
                                label: tr! {
                                    "zh-Hans" => "画布比例预览",
                                    "zh-Hant" => "畫布比例預覽",
                                    "en" => "Canvas Aspect Preview",
                                    "ja" => "キャンバス比率プレビュー",
                                    "ko" => "캔버스 비율 미리보기"
                                },
                            )
                        } else if app.new_canvas.background_argb == 4294967295 {
                            Stack(
                                variant: nc_paper_white,
                                width: app.new_canvas.preview_width,
                                height: app.new_canvas.preview_height,
                            ) {}
                        } else if app.new_canvas.background_argb == 4286611584 {
                            Stack(
                                variant: nc_paper_gray,
                                width: app.new_canvas.preview_width,
                                height: app.new_canvas.preview_height,
                            ) {}
                        } else if app.new_canvas.background_argb == 4278190080 {
                            Stack(
                                variant: nc_paper_black,
                                width: app.new_canvas.preview_width,
                                height: app.new_canvas.preview_height,
                            ) {}
                        } else {
                            Stack(
                                variant: nc_paper_dark_gray,
                                width: app.new_canvas.preview_width,
                                height: app.new_canvas.preview_height,
                            ) {}
                        }
                    }

                    // Quiet single-line dimension & ratio caption at bottom-right
                    Positioned(x: 16, y: 328, width: 597, height: 20) {
                        Row(width: 597, height: 20, align: center) {
                            Spacer
                            Text(
                                content: app.new_canvas.preview_meta,
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                    }
                }

                Stack(variant: pref_rule_line, width: 629, height: 1) {}

                // Compact 3-row form (629 × 219); Row 2 wraps cleanly when Steppers need more width (e.g. iPadOS)
                Column(gap: 14, padding_x: 28, padding_y: 16, width: 629, height: 219) {
                    // Row 1: Title
                    Row(gap: 14, width: 573, height: 36, align: center) {
                        Stack(width: 56, align: leading) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "名称",
                                    "zh-Hant" => "名稱",
                                    "en" => "Name",
                                    "ja" => "名前",
                                    "ko" => "이름"
                                },
                                style: body,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                        Stack(width: 503, height: 36, align: leading) {
                            TextInput(
                                id: nc_title,
                                label: tr! {
                                    "zh-Hans" => "名称",
                                    "zh-Hant" => "名稱",
                                    "en" => "Name",
                                    "ja" => "名前",
                                    "ko" => "이름"
                                },
                                label_hidden: true,
                                current: app.new_canvas.title,
                                prompt: tr! {
                                    "zh-Hans" => "未命名画布",
                                    "zh-Hant" => "未命名畫布",
                                    "en" => "Untitled Canvas",
                                    "ja" => "名称未設定",
                                    "ko" => "제목 없는 캔버스"
                                },
                            ) => app.set_new_canvas_title(app.new_canvas.title)
                        }
                    }

                    // Row 2: Dimensions (Width ⇄ Height + Lock Aspect; auto-wraps cleanly on iPadOS)
                    Row(gap: 14, width: 573, align: top) {
                        Stack(width: 56, height: 36, align: leading) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "尺寸",
                                    "zh-Hant" => "尺寸",
                                    "en" => "Size",
                                    "ja" => "サイズ",
                                    "ko" => "크기"
                                },
                                style: body,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                        Stack(width: 503, align: leading) {
                            Flow(gap: 10) {
                                Row(gap: 8, height: 36, align: center) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "宽",
                                            "zh-Hant" => "寬",
                                            "en" => "W",
                                            "ja" => "幅",
                                            "ko" => "너비"
                                        },
                                        style: body,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                    NumberInput(
                                        id: nc_w,
                                        label: tr! {
                                            "zh-Hans" => "宽度",
                                            "zh-Hant" => "寬度",
                                            "en" => "Width",
                                            "ja" => "幅",
                                            "ko" => "너비"
                                        },
                                        label_hidden: true,
                                        current: app.new_canvas.width,
                                        min: 1,
                                        max: 16000,
                                        step: 16,
                                        precision: 0,
                                    ) => app.set_new_canvas_width(app.new_canvas.width)
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "px",
                                            "zh-Hant" => "px",
                                            "en" => "px",
                                            "ja" => "px",
                                            "ko" => "px"
                                        },
                                        style: code,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                                Stack(width: 36, height: 36, align: center) {
                                    IconButton(
                                        id: nc_swap,
                                        icon: "assets/icons/swap.svg",
                                        height: 34,
                                        variant: nc_icon_btn,
                                        label: tr! {
                                            "zh-Hans" => "互换宽高",
                                            "zh-Hant" => "互換寬高",
                                            "en" => "Swap Dimensions",
                                            "ja" => "幅と高さを入替",
                                            "ko" => "가로/세로 바꾸기"
                                        },
                                    ) => app.swap_new_canvas_dimensions()
                                }
                                Row(gap: 8, height: 36, align: center) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "高",
                                            "zh-Hant" => "高",
                                            "en" => "H",
                                            "ja" => "高",
                                            "ko" => "높이"
                                        },
                                        style: body,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                    NumberInput(
                                        id: nc_h,
                                        label: tr! {
                                            "zh-Hans" => "高度",
                                            "zh-Hant" => "高度",
                                            "en" => "Height",
                                            "ja" => "高さ",
                                            "ko" => "높이"
                                        },
                                        label_hidden: true,
                                        current: app.new_canvas.height,
                                        min: 1,
                                        max: 16000,
                                        step: 16,
                                        precision: 0,
                                    ) => app.set_new_canvas_height(app.new_canvas.height)
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "px",
                                            "zh-Hant" => "px",
                                            "en" => "px",
                                            "ja" => "px",
                                            "ko" => "px"
                                        },
                                        style: code,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                                Stack(width: 36, height: 36, align: center) {
                                    if app.new_canvas.lock_aspect {
                                        IconButton(
                                            id: nc_lock_on,
                                            icon: "assets/icons/lock.svg",
                                            height: 34,
                                            variant: nc_icon_btn_active,
                                            label: tr! {
                                                "zh-Hans" => "锁定比例",
                                                "zh-Hant" => "鎖定比例",
                                                "en" => "Lock Aspect Ratio",
                                                "ja" => "縦横比を固定",
                                                "ko" => "비율 잠금"
                                            },
                                        ) => app.toggle_new_canvas_lock_aspect()
                                    } else {
                                        IconButton(
                                            id: nc_lock_off,
                                            icon: "assets/icons/lock.svg",
                                            height: 34,
                                            variant: nc_icon_btn,
                                            label: tr! {
                                                "zh-Hans" => "锁定比例",
                                                "zh-Hant" => "鎖定比例",
                                                "en" => "Lock Aspect Ratio",
                                                "ja" => "縦横比を固定",
                                                "ko" => "비율 잠금"
                                            },
                                        ) => app.toggle_new_canvas_lock_aspect()
                                    }
                                }
                            }
                        }
                    }

                    // Row 3: Background (Transparent / White / Gray / Black)
                    Row(gap: 14, width: 573, height: 36, align: center) {
                        Stack(width: 56, align: leading) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "背景",
                                    "zh-Hant" => "背景",
                                    "en" => "Paper",
                                    "ja" => "背景",
                                    "ko" => "배경"
                                },
                                style: body,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                        Stack(variant: pref_seg_frame, width: 503, height: 36) {
                            Row(gap: 0, width: 501, height: 34, align: center) {
                                nc_bg_opt_transparent(app: app)
                                Stack(variant: pref_rule_line, width: 1, height: 34) {}
                                nc_bg_opt_white(app: app)
                                Stack(variant: pref_rule_line, width: 1, height: 34) {}
                                nc_bg_opt_gray(app: app)
                                Stack(variant: pref_rule_line, width: 1, height: 34) {}
                                nc_bg_opt_black(app: app)
                            }
                        }
                    }
                }
            }
        }
    }
}

// =============================================================================
// Background Segmented Options (125 + 1 + 125 + 1 + 124 + 1 + 124 = 501px)
// =============================================================================

#[component]
fn nc_bg_opt_transparent(app: misarin::Client) -> impl View {
    ui! {
        Stack(width: 125, height: 34) {
            if app.new_canvas.background_argb == 0 {
                Button(
                    id: nc_bg_transparent_on,
                    label: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Clear", "ja" => "透明", "ko" => "투명" },
                    width: fill,
                    height: 34,
                    variant: nc_bg_opt_active,
                ) {
                    Row(gap: 8, width: 125, height: 34, align: center) {
                        Spacer
                        pref_checker_swatch()
                        Text(content: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Clear", "ja" => "透明", "ko" => "투명" }, style: body, bold: true, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_background(0)
            } else {
                Button(
                    id: nc_bg_transparent_off,
                    label: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Clear", "ja" => "透明", "ko" => "투명" },
                    width: fill,
                    height: 34,
                    variant: nc_bg_opt_idle,
                ) {
                    Row(gap: 8, width: 125, height: 34, align: center) {
                        Spacer
                        pref_checker_swatch()
                        Text(content: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Clear", "ja" => "透明", "ko" => "투명" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_background(0)
            }
        }
    }
}

#[component]
fn nc_bg_opt_white(app: misarin::Client) -> impl View {
    ui! {
        Stack(width: 125, height: 34) {
            if app.new_canvas.background_argb == 4294967295 {
                Button(
                    id: nc_bg_white_on,
                    label: tr! { "zh-Hans" => "白色", "zh-Hant" => "白色", "en" => "White", "ja" => "白", "ko" => "흰색" },
                    width: fill,
                    height: 34,
                    variant: nc_bg_opt_active,
                ) {
                    Row(gap: 8, width: 125, height: 34, align: center) {
                        Spacer
                        Stack(variant: pref_swatch_white, width: 12, height: 12) {}
                        Text(content: tr! { "zh-Hans" => "白色", "zh-Hant" => "白色", "en" => "White", "ja" => "白", "ko" => "흰색" }, style: body, bold: true, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_background(4294967295)
            } else {
                Button(
                    id: nc_bg_white_off,
                    label: tr! { "zh-Hans" => "白色", "zh-Hant" => "白色", "en" => "White", "ja" => "白", "ko" => "흰색" },
                    width: fill,
                    height: 34,
                    variant: nc_bg_opt_idle,
                ) {
                    Row(gap: 8, width: 125, height: 34, align: center) {
                        Spacer
                        Stack(variant: pref_swatch_white, width: 12, height: 12) {}
                        Text(content: tr! { "zh-Hans" => "白色", "zh-Hant" => "白色", "en" => "White", "ja" => "白", "ko" => "흰색" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_background(4294967295)
            }
        }
    }
}

#[component]
fn nc_bg_opt_gray(app: misarin::Client) -> impl View {
    ui! {
        Stack(width: 124, height: 34) {
            if app.new_canvas.background_argb == 4286611584 {
                Button(
                    id: nc_bg_gray_on,
                    label: tr! { "zh-Hans" => "灰色", "zh-Hant" => "灰色", "en" => "Gray", "ja" => "灰", "ko" => "회색" },
                    width: fill,
                    height: 34,
                    variant: nc_bg_opt_active,
                ) {
                    Row(gap: 8, width: 124, height: 34, align: center) {
                        Spacer
                        Stack(variant: pref_swatch_gray, width: 12, height: 12) {}
                        Text(content: tr! { "zh-Hans" => "灰色", "zh-Hant" => "灰色", "en" => "Gray", "ja" => "灰", "ko" => "회색" }, style: body, bold: true, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_background(4286611584)
            } else {
                Button(
                    id: nc_bg_gray_off,
                    label: tr! { "zh-Hans" => "灰色", "zh-Hant" => "灰色", "en" => "Gray", "ja" => "灰", "ko" => "회색" },
                    width: fill,
                    height: 34,
                    variant: nc_bg_opt_idle,
                ) {
                    Row(gap: 8, width: 124, height: 34, align: center) {
                        Spacer
                        Stack(variant: pref_swatch_gray, width: 12, height: 12) {}
                        Text(content: tr! { "zh-Hans" => "灰色", "zh-Hant" => "灰色", "en" => "Gray", "ja" => "灰", "ko" => "회색" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_background(4286611584)
            }
        }
    }
}

#[component]
fn nc_bg_opt_black(app: misarin::Client) -> impl View {
    ui! {
        Stack(width: 124, height: 34) {
            if app.new_canvas.background_argb == 4278190080 {
                Button(
                    id: nc_bg_black_on,
                    label: tr! { "zh-Hans" => "黑色", "zh-Hant" => "黑色", "en" => "Black", "ja" => "黒", "ko" => "검정" },
                    width: fill,
                    height: 34,
                    variant: nc_bg_opt_active,
                ) {
                    Row(gap: 8, width: 124, height: 34, align: center) {
                        Spacer
                        Stack(variant: nc_swatch_black, width: 12, height: 12) {}
                        Text(content: tr! { "zh-Hans" => "黑色", "zh-Hant" => "黑色", "en" => "Black", "ja" => "黒", "ko" => "검정" }, style: body, bold: true, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_background(4278190080)
            } else {
                Button(
                    id: nc_bg_black_off,
                    label: tr! { "zh-Hans" => "黑色", "zh-Hant" => "黑色", "en" => "Black", "ja" => "黒", "ko" => "검정" },
                    width: fill,
                    height: 34,
                    variant: nc_bg_opt_idle,
                ) {
                    Row(gap: 8, width: 124, height: 34, align: center) {
                        Spacer
                        Stack(variant: nc_swatch_black, width: 12, height: 12) {}
                        Text(content: tr! { "zh-Hans" => "黑色", "zh-Hant" => "黑色", "en" => "Black", "ja" => "黒", "ko" => "검정" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_background(4278190080)
            }
        }
    }
}

// =============================================================================
// Category Tabs (310px total: 62 × 5, full 42px height with 2px bottom accent)
// =============================================================================

#[component]
fn nc_cat_all(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0, width: 62, height: 42) {
            if app.new_canvas.category == NewCanvasCategory::All {
                Button(
                    id: nc_cat_all_on,
                    label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "전체" },
                    width: fill,
                    height: 40,
                    variant: nc_cat_active,
                ) {
                    Row(width: 62, height: 40, align: center) {
                        Spacer
                        Text(content: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "전체" }, style: body, bold: true, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_category(NewCanvasCategory::All)
                Stack(variant: active_accent_line, width: 62, height: 2) {}
            } else {
                Button(
                    id: nc_cat_all_off,
                    label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "전체" },
                    width: fill,
                    height: 40,
                    variant: nc_cat_idle,
                ) {
                    Row(width: 62, height: 40, align: center) {
                        Spacer
                        Text(content: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "전체" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_category(NewCanvasCategory::All)
                Stack(width: 62, height: 2) {}
            }
        }
    }
}

#[component]
fn nc_cat_square(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0, width: 62, height: 42) {
            if app.new_canvas.category == NewCanvasCategory::Square {
                Button(
                    id: nc_cat_square_on,
                    label: tr! { "zh-Hans" => "方形", "zh-Hant" => "方形", "en" => "Sq", "ja" => "正方", "ko" => "정방" },
                    width: fill,
                    height: 40,
                    variant: nc_cat_active,
                ) {
                    Row(width: 62, height: 40, align: center) {
                        Spacer
                        Text(content: tr! { "zh-Hans" => "方形", "zh-Hant" => "方形", "en" => "Sq", "ja" => "正方", "ko" => "정방" }, style: body, bold: true, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_category(NewCanvasCategory::Square)
                Stack(variant: active_accent_line, width: 62, height: 2) {}
            } else {
                Button(
                    id: nc_cat_square_off,
                    label: tr! { "zh-Hans" => "方形", "zh-Hant" => "方形", "en" => "Sq", "ja" => "正方", "ko" => "정방" },
                    width: fill,
                    height: 40,
                    variant: nc_cat_idle,
                ) {
                    Row(width: 62, height: 40, align: center) {
                        Spacer
                        Text(content: tr! { "zh-Hans" => "方形", "zh-Hant" => "方形", "en" => "Sq", "ja" => "正方", "ko" => "정방" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_category(NewCanvasCategory::Square)
                Stack(width: 62, height: 2) {}
            }
        }
    }
}

#[component]
fn nc_cat_screen(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0, width: 62, height: 42) {
            if app.new_canvas.category == NewCanvasCategory::Screen {
                Button(
                    id: nc_cat_screen_on,
                    label: tr! { "zh-Hans" => "屏幕", "zh-Hant" => "螢幕", "en" => "Screen", "ja" => "画面", "ko" => "화면" },
                    width: fill,
                    height: 40,
                    variant: nc_cat_active,
                ) {
                    Row(width: 62, height: 40, align: center) {
                        Spacer
                        Text(content: tr! { "zh-Hans" => "屏幕", "zh-Hant" => "螢幕", "en" => "Screen", "ja" => "画面", "ko" => "화면" }, style: body, bold: true, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_category(NewCanvasCategory::Screen)
                Stack(variant: active_accent_line, width: 62, height: 2) {}
            } else {
                Button(
                    id: nc_cat_screen_off,
                    label: tr! { "zh-Hans" => "屏幕", "zh-Hant" => "螢幕", "en" => "Screen", "ja" => "画面", "ko" => "화면" },
                    width: fill,
                    height: 40,
                    variant: nc_cat_idle,
                ) {
                    Row(width: 62, height: 40, align: center) {
                        Spacer
                        Text(content: tr! { "zh-Hans" => "屏幕", "zh-Hant" => "螢幕", "en" => "Screen", "ja" => "画面", "ko" => "화면" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_category(NewCanvasCategory::Screen)
                Stack(width: 62, height: 2) {}
            }
        }
    }
}

#[component]
fn nc_cat_print(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0, width: 62, height: 42) {
            if app.new_canvas.category == NewCanvasCategory::Print {
                Button(
                    id: nc_cat_print_on,
                    label: tr! { "zh-Hans" => "印刷", "zh-Hant" => "印刷", "en" => "Print", "ja" => "印刷", "ko" => "인쇄" },
                    width: fill,
                    height: 40,
                    variant: nc_cat_active,
                ) {
                    Row(width: 62, height: 40, align: center) {
                        Spacer
                        Text(content: tr! { "zh-Hans" => "印刷", "zh-Hant" => "印刷", "en" => "Print", "ja" => "印刷", "ko" => "인쇄" }, style: body, bold: true, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_category(NewCanvasCategory::Print)
                Stack(variant: active_accent_line, width: 62, height: 2) {}
            } else {
                Button(
                    id: nc_cat_print_off,
                    label: tr! { "zh-Hans" => "印刷", "zh-Hant" => "印刷", "en" => "Print", "ja" => "印刷", "ko" => "인쇄" },
                    width: fill,
                    height: 40,
                    variant: nc_cat_idle,
                ) {
                    Row(width: 62, height: 40, align: center) {
                        Spacer
                        Text(content: tr! { "zh-Hans" => "印刷", "zh-Hant" => "印刷", "en" => "Print", "ja" => "印刷", "ko" => "인쇄" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_category(NewCanvasCategory::Print)
                Stack(width: 62, height: 2) {}
            }
        }
    }
}

#[component]
fn nc_cat_pixel(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0, width: 62, height: 42) {
            if app.new_canvas.category == NewCanvasCategory::Pixel {
                Button(
                    id: nc_cat_pixel_on,
                    label: tr! { "zh-Hans" => "像素", "zh-Hant" => "像素", "en" => "Pixel", "ja" => "ドット", "ko" => "픽셀" },
                    width: fill,
                    height: 40,
                    variant: nc_cat_active,
                ) {
                    Row(width: 62, height: 40, align: center) {
                        Spacer
                        Text(content: tr! { "zh-Hans" => "像素", "zh-Hant" => "像素", "en" => "Pixel", "ja" => "ドット", "ko" => "픽셀" }, style: body, bold: true, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_category(NewCanvasCategory::Pixel)
                Stack(variant: active_accent_line, width: 62, height: 2) {}
            } else {
                Button(
                    id: nc_cat_pixel_off,
                    label: tr! { "zh-Hans" => "像素", "zh-Hant" => "像素", "en" => "Pixel", "ja" => "ドット", "ko" => "픽셀" },
                    width: fill,
                    height: 40,
                    variant: nc_cat_idle,
                ) {
                    Row(width: 62, height: 40, align: center) {
                        Spacer
                        Text(content: tr! { "zh-Hans" => "像素", "zh-Hant" => "像素", "en" => "Pixel", "ja" => "ドット", "ko" => "픽셀" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                    }
                } => app.set_new_canvas_category(NewCanvasCategory::Pixel)
                Stack(width: 62, height: 2) {}
            }
        }
    }
}
