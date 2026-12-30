//! Brush Studio preset sidebar, dual masked brush section, and paper pattern section.

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

/// Brush Studio left sidebar: category filter tabs, search bar, and preset list with live stroke previews.
#[component]
pub fn brush_studio_preset_sidebar(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(width: 268, gap: 6) {
            Flow(gap: 4) {
                if draft.brush_list_filter == "all" || draft.brush_list_filter == "" {
                    Button(
                        id: bs_flt_all_on,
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
                        id: bs_flt_all_off,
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
                        id: bs_flt_builtin_on,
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
                        id: bs_flt_builtin_off,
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
                        id: bs_flt_pack_on,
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
                        id: bs_flt_pack_off,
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
                        id: bs_flt_eraser_on,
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
                        id: bs_flt_eraser_off,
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
                        id: bs_flt_smudge_on,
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
                        id: bs_flt_smudge_off,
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
            ScrollView {
                Column(gap: 4) {
                    ForEach(items: app.brushes, key: id) |brush| {
                        if draft.brush_list_filter == "all"
                            || draft.brush_list_filter == ""
                            || (draft.brush_list_filter == "builtin" && brush.is_builtin)
                            || (draft.brush_list_filter == "pack" && (!brush.is_builtin || brush.pack_name != "" || brush.pack_id != ""))
                            || (draft.brush_list_filter == "eraser" && brush.is_eraser)
                            || (draft.brush_list_filter == "smudge" && !brush.is_eraser && brush.smudge_enabled)
                        {
                            if brush.id == app.brush_editor_draft.id {
                                Stack(variant: layer_row_active) {
                                    Row(gap: 2, padding_x: 2, padding_y: 0, align: center) {
                                        Button(
                                            id: bs_card_active,
                                            label: brush.name,
                                            width: fill,
                                            variant: layer_row_body,
                                        ) {
                                            Column(gap: 3, padding_x: 6, padding_y: 6) {
                                                Row(gap: 4, align: center) {
                                                    Text(content: brush.name, style: caption, bold: true, lines: 1)
                                                    if brush.is_eraser {
                                                        Stack(variant: sharp_tag_warning) {
                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                                                    style: caption2,
                                                                    color: status.warning,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    } else if brush.smudge_enabled {
                                                        Stack(variant: sharp_tag_accent) {
                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                                                    style: caption2,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    }
                                                    if brush.is_builtin {
                                                        Stack(variant: sharp_tag) {
                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                                                    style: caption2,
                                                                    emphasis: secondary,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    }
                                                    if brush.is_modified {
                                                        Stack(variant: sharp_tag_accent) {
                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "已改", "zh-Hant" => "已改", "en" => "Mod", "ja" => "変更", "ko" => "수정" },
                                                                    style: caption2,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    }
                                                    Spacer
                                                }
                                                if brush.pack_name != "" {
                                                    Text(content: brush.pack_name, style: caption2, emphasis: secondary, lines: 1)
                                                }
                                                Image(
                                                    source: brush.preview_url,
                                                    width: 204,
                                                    height: 24,
                                                    fit: contain,
                                                    rendering: template,
                                                    label: brush.name,
                                                )
                                            }
                                        } => app.select_brush_for_editing(brush.id)
                                        Column(gap: 2, align: center) {
                                            Tooltip(
                                                content: tr! { "zh-Hans" => "复制笔刷", "zh-Hant" => "複製筆刷", "en" => "Duplicate Brush", "ja" => "複製", "ko" => "복제" },
                                            ) {
                                                IconButton(
                                                    id: bs_dup_active,
                                                    icon: "assets/icons/layer_duplicate.svg",
                                                    font_size: 11,
                                                    height: 22,
                                                    prominence: plain,
                                                    label: tr! { "zh-Hans" => "复制", "zh-Hant" => "複製", "en" => "Duplicate", "ja" => "複製", "ko" => "복제" },
                                                ) => app.duplicate_brush(brush.id)
                                            }
                                            if !brush.is_builtin {
                                                Tooltip(
                                                    content: tr! { "zh-Hans" => "删除自定义笔刷", "zh-Hant" => "刪除自訂筆刷", "en" => "Delete Custom Brush", "ja" => "削除", "ko" => "삭제" },
                                                ) {
                                                    IconButton(
                                                        id: bs_del_active,
                                                        icon: "assets/icons/trash.svg",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                                    ) => app.delete_brush(brush.id)
                                                }
                                            }
                                        }
                                    }
                                }
                            } else {
                                Stack(variant: layer_row) {
                                    Row(gap: 2, padding_x: 2, padding_y: 0, align: center) {
                                        Button(
                                            id: bs_card_idle,
                                            label: brush.name,
                                            width: fill,
                                            variant: layer_row_body,
                                        ) {
                                            Column(gap: 3, padding_x: 6, padding_y: 6) {
                                                Row(gap: 4, align: center) {
                                                    Text(content: brush.name, style: caption, emphasis: secondary, lines: 1)
                                                    if brush.is_eraser {
                                                        Stack(variant: sharp_tag_warning) {
                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                                                    style: caption2,
                                                                    color: status.warning,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    } else if brush.smudge_enabled {
                                                        Stack(variant: sharp_tag_accent) {
                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                                                    style: caption2,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    }
                                                    if brush.is_builtin {
                                                        Stack(variant: sharp_tag) {
                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                                                    style: caption2,
                                                                    emphasis: secondary,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    }
                                                    if brush.is_modified {
                                                        Stack(variant: sharp_tag_accent) {
                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "已改", "zh-Hant" => "已改", "en" => "Mod", "ja" => "変更", "ko" => "수정" },
                                                                    style: caption2,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    }
                                                    Spacer
                                                }
                                                if brush.pack_name != "" {
                                                    Text(content: brush.pack_name, style: caption2, emphasis: secondary, lines: 1)
                                                }
                                                Image(
                                                    source: brush.preview_url,
                                                    width: 204,
                                                    height: 24,
                                                    fit: contain,
                                                    rendering: template,
                                                    label: brush.name,
                                                )
                                            }
                                        } => app.select_brush_for_editing(brush.id)
                                        Column(gap: 2, align: center) {
                                            Tooltip(
                                                content: tr! { "zh-Hans" => "复制笔刷", "zh-Hant" => "複製筆刷", "en" => "Duplicate Brush", "ja" => "複製", "ko" => "복제" },
                                            ) {
                                                IconButton(
                                                    id: bs_dup_idle,
                                                    icon: "assets/icons/layer_duplicate.svg",
                                                    font_size: 11,
                                                    height: 22,
                                                    prominence: plain,
                                                    label: tr! { "zh-Hans" => "复制", "zh-Hant" => "複製", "en" => "Duplicate", "ja" => "複製", "ko" => "복제" },
                                                ) => app.duplicate_brush(brush.id)
                                            }
                                            if !brush.is_builtin {
                                                Tooltip(
                                                    content: tr! { "zh-Hans" => "删除自定义笔刷", "zh-Hant" => "刪除自訂筆刷", "en" => "Delete Custom Brush", "ja" => "削除", "ko" => "삭제" },
                                                ) {
                                                    IconButton(
                                                        id: bs_del_idle,
                                                        icon: "assets/icons/trash.svg",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                                    ) => app.delete_brush(brush.id)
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
}

/// Brush Studio right pane section: Dual/Masked Brush controls.
#[component]
pub fn brush_studio_masked_section(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Section(title: tr! { "zh-Hans" => "双笔尖遮罩", "zh-Hant" => "雙筆尖遮罩", "en" => "Masked Brush", "ja" => "マスクブラシ", "ko" => "마스크 브러시" }) {
            Switch(
                id: be_mask_on,
                label: tr! { "zh-Hans" => "启用双笔尖遮罩", "zh-Hant" => "啟用雙筆尖遮罩", "en" => "Enable Masked Brush", "ja" => "マスクブラシ有効", "ko" => "마스크 브러시 사용" },
                checked: app.brush_editor_draft.masked_brush_enabled,
            ) => app.set_brush_draft_masked_brush(
                app.brush_editor_draft.masked_brush_enabled,
                app.brush_editor_draft.masked_brush_shape,
                app.brush_editor_draft.masked_brush_shape_id,
                app.brush_editor_draft.masked_brush_size_scale,
                app.brush_editor_draft.masked_brush_hardness,
                app.brush_editor_draft.masked_brush_ratio,
                app.brush_editor_draft.masked_brush_rotation,
                app.brush_editor_draft.masked_brush_rotation_jitter,
                app.brush_editor_draft.masked_brush_scatter,
                app.brush_editor_draft.masked_brush_blend_mode,
                app.brush_editor_draft.masked_brush_opacity,
            )
            if app.brush_editor_draft.masked_brush_enabled {
                Picker(
                    id: be_mask_shape_id,
                    label: tr! { "zh-Hans" => "次笔尖素材", "zh-Hant" => "次筆尖素材", "en" => "Mask Tip", "ja" => "マスク先端", "ko" => "마스크 팁" },
                    selected: app.brush_editor_draft.masked_brush_shape_id,
                    items: app.brush_shapes,
                    key: id,
                    item_label: name,
                    style: menu,
                ) => app.set_brush_draft_masked_brush(
                    app.brush_editor_draft.masked_brush_enabled,
                    if app.brush_editor_draft.masked_brush_shape_id == "triangle" { 1 }
                    else if app.brush_editor_draft.masked_brush_shape_id == "square" { 2 }
                    else if app.brush_editor_draft.masked_brush_shape_id == "star" { 3 }
                    else { 0 },
                    app.brush_editor_draft.masked_brush_shape_id,
                    app.brush_editor_draft.masked_brush_size_scale,
                    app.brush_editor_draft.masked_brush_hardness,
                    app.brush_editor_draft.masked_brush_ratio,
                    app.brush_editor_draft.masked_brush_rotation,
                    app.brush_editor_draft.masked_brush_rotation_jitter,
                    app.brush_editor_draft.masked_brush_scatter,
                    app.brush_editor_draft.masked_brush_blend_mode,
                    app.brush_editor_draft.masked_brush_opacity,
                )
                Flow(gap: 4) {
                    ForEach(items: app.brush_shapes, key: id) |sh| {
                        if app.brush_editor_draft.masked_brush_shape_id == sh.id {
                            Stack(variant: layer_row_active, width: 32, height: 32) {
                                Tooltip(
                                    content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: sh.name },
                                ) {
                                    Button(
                                        id: be_mask_tip_on,
                                        label: sh.name,
                                        variant: swatch_btn,
                                    ) {
                                        Image(
                                            source: sh.tip_preview_url,
                                            width: 28,
                                            height: 28,
                                            fit: contain,
                                            rendering: template,
                                            label: sh.name,
                                        )
                                    } => app.set_brush_draft_masked_brush(
                                        app.brush_editor_draft.masked_brush_enabled,
                                        if sh.id == "triangle" { 1 }
                                        else if sh.id == "square" { 2 }
                                        else if sh.id == "star" { 3 }
                                        else { 0 },
                                        sh.id,
                                        app.brush_editor_draft.masked_brush_size_scale,
                                        app.brush_editor_draft.masked_brush_hardness,
                                        app.brush_editor_draft.masked_brush_ratio,
                                        app.brush_editor_draft.masked_brush_rotation,
                                        app.brush_editor_draft.masked_brush_rotation_jitter,
                                        app.brush_editor_draft.masked_brush_scatter,
                                        app.brush_editor_draft.masked_brush_blend_mode,
                                        app.brush_editor_draft.masked_brush_opacity,
                                    )
                                }
                            }
                        } else {
                            Stack(variant: layer_row, width: 32, height: 32) {
                                Tooltip(
                                    content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: sh.name },
                                ) {
                                    Button(
                                        id: be_mask_tip_off,
                                        label: sh.name,
                                        variant: swatch_btn,
                                    ) {
                                        Image(
                                            source: sh.tip_preview_url,
                                            width: 28,
                                            height: 28,
                                            fit: contain,
                                            rendering: template,
                                            label: sh.name,
                                        )
                                    } => app.set_brush_draft_masked_brush(
                                        app.brush_editor_draft.masked_brush_enabled,
                                        if sh.id == "triangle" { 1 }
                                        else if sh.id == "square" { 2 }
                                        else if sh.id == "star" { 3 }
                                        else { 0 },
                                        sh.id,
                                        app.brush_editor_draft.masked_brush_size_scale,
                                        app.brush_editor_draft.masked_brush_hardness,
                                        app.brush_editor_draft.masked_brush_ratio,
                                        app.brush_editor_draft.masked_brush_rotation,
                                        app.brush_editor_draft.masked_brush_rotation_jitter,
                                        app.brush_editor_draft.masked_brush_scatter,
                                        app.brush_editor_draft.masked_brush_blend_mode,
                                        app.brush_editor_draft.masked_brush_opacity,
                                    )
                                }
                            }
                        }
                    }
                }
                Row(gap: 4, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "遮罩混合", "zh-Hant" => "遮罩混合", "en" => "Mask Blend", "ja" => "マスク合成", "ko" => "마스크 혼합" },
                        style: caption,
                        emphasis: secondary,
                    )
                    Spacer
                    if app.brush_editor_draft.masked_brush_blend_mode == 0 {
                        Button(id: be_mb_mul_on, label: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, height: 24, variant: sharp_primary) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 0, app.brush_editor_draft.masked_brush_opacity)
                    } else {
                        Button(id: be_mb_mul_off, label: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, height: 24, variant: sharp_btn) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 0, app.brush_editor_draft.masked_brush_opacity)
                    }
                    if app.brush_editor_draft.masked_brush_blend_mode == 1 {
                        Button(id: be_mb_sub_on, label: tr! { "zh-Hans" => "相减", "zh-Hant" => "相減", "en" => "Subtract", "ja" => "減算", "ko" => "빼기" }, height: 24, variant: sharp_primary) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 1, app.brush_editor_draft.masked_brush_opacity)
                    } else {
                        Button(id: be_mb_sub_off, label: tr! { "zh-Hans" => "相减", "zh-Hant" => "相減", "en" => "Subtract", "ja" => "減算", "ko" => "빼기" }, height: 24, variant: sharp_btn) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 1, app.brush_editor_draft.masked_brush_opacity)
                    }
                    if app.brush_editor_draft.masked_brush_blend_mode == 2 {
                        Button(id: be_mb_drk_on, label: tr! { "zh-Hans" => "变暗", "zh-Hant" => "變暗", "en" => "Darken", "ja" => "比較(暗)", "ko" => "어둡게" }, height: 24, variant: sharp_primary) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 2, app.brush_editor_draft.masked_brush_opacity)
                    } else {
                        Button(id: be_mb_drk_off, label: tr! { "zh-Hans" => "变暗", "zh-Hant" => "變暗", "en" => "Darken", "ja" => "比較(暗)", "ko" => "어둡게" }, height: 24, variant: sharp_btn) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 2, app.brush_editor_draft.masked_brush_opacity)
                    }
                    if app.brush_editor_draft.masked_brush_blend_mode == 3 {
                        Button(id: be_mb_ad_on, label: tr! { "zh-Hans" => "透明变暗", "zh-Hant" => "透明變暗", "en" => "AlphaDarken", "ja" => "透過暗化", "ko" => "알파 어둡게" }, height: 24, variant: sharp_primary) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 3, app.brush_editor_draft.masked_brush_opacity)
                    } else {
                        Button(id: be_mb_ad_off, label: tr! { "zh-Hans" => "透明变暗", "zh-Hant" => "透明變暗", "en" => "AlphaDarken", "ja" => "透過暗化", "ko" => "알파 어둡게" }, height: 24, variant: sharp_btn) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 3, app.brush_editor_draft.masked_brush_opacity)
                    }
                }
                Slider(
                    id: be_mb_scale,
                    label: tr! { "zh-Hans" => "缩放比例", "zh-Hant" => "縮放比例", "en" => "Size Scale", "ja" => "サイズ倍率", "ko" => "크기 비율" },
                    current: app.brush_editor_draft.masked_brush_size_scale,
                    continuous: true,
                    min: 0.05,
                    max: 4.0,
                    step: 0.05,
                ) => app.set_brush_draft_masked_brush(
                    app.brush_editor_draft.masked_brush_enabled,
                    app.brush_editor_draft.masked_brush_shape,
                    app.brush_editor_draft.masked_brush_shape_id,
                    app.brush_editor_draft.masked_brush_size_scale,
                    app.brush_editor_draft.masked_brush_hardness,
                    app.brush_editor_draft.masked_brush_ratio,
                    app.brush_editor_draft.masked_brush_rotation,
                    app.brush_editor_draft.masked_brush_rotation_jitter,
                    app.brush_editor_draft.masked_brush_scatter,
                    app.brush_editor_draft.masked_brush_blend_mode,
                    app.brush_editor_draft.masked_brush_opacity,
                )
                Slider(
                    id: be_mb_opacity,
                    label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" },
                    current: app.brush_editor_draft.masked_brush_opacity,
                    continuous: true,
                    min: 0.0,
                    max: 1.0,
                    step: 0.01,
                ) => app.set_brush_draft_masked_brush(
                    app.brush_editor_draft.masked_brush_enabled,
                    app.brush_editor_draft.masked_brush_shape,
                    app.brush_editor_draft.masked_brush_shape_id,
                    app.brush_editor_draft.masked_brush_size_scale,
                    app.brush_editor_draft.masked_brush_hardness,
                    app.brush_editor_draft.masked_brush_ratio,
                    app.brush_editor_draft.masked_brush_rotation,
                    app.brush_editor_draft.masked_brush_rotation_jitter,
                    app.brush_editor_draft.masked_brush_scatter,
                    app.brush_editor_draft.masked_brush_blend_mode,
                    app.brush_editor_draft.masked_brush_opacity,
                )
                Slider(
                    id: be_mb_hard,
                    label: tr! { "zh-Hans" => "硬度", "zh-Hant" => "硬度", "en" => "Hardness", "ja" => "硬さ", "ko" => "경도" },
                    current: app.brush_editor_draft.masked_brush_hardness,
                    continuous: true,
                    min: 0.0,
                    max: 1.0,
                    step: 0.01,
                ) => app.set_brush_draft_masked_brush(
                    app.brush_editor_draft.masked_brush_enabled,
                    app.brush_editor_draft.masked_brush_shape,
                    app.brush_editor_draft.masked_brush_shape_id,
                    app.brush_editor_draft.masked_brush_size_scale,
                    app.brush_editor_draft.masked_brush_hardness,
                    app.brush_editor_draft.masked_brush_ratio,
                    app.brush_editor_draft.masked_brush_rotation,
                    app.brush_editor_draft.masked_brush_rotation_jitter,
                    app.brush_editor_draft.masked_brush_scatter,
                    app.brush_editor_draft.masked_brush_blend_mode,
                    app.brush_editor_draft.masked_brush_opacity,
                )
                Slider(
                    id: be_mb_ratio,
                    label: tr! { "zh-Hans" => "圆度", "zh-Hant" => "圓度", "en" => "Ratio", "ja" => "比率", "ko" => "비율" },
                    current: app.brush_editor_draft.masked_brush_ratio,
                    continuous: true,
                    min: 0.01,
                    max: 1.0,
                    step: 0.01,
                ) => app.set_brush_draft_masked_brush(
                    app.brush_editor_draft.masked_brush_enabled,
                    app.brush_editor_draft.masked_brush_shape,
                    app.brush_editor_draft.masked_brush_shape_id,
                    app.brush_editor_draft.masked_brush_size_scale,
                    app.brush_editor_draft.masked_brush_hardness,
                    app.brush_editor_draft.masked_brush_ratio,
                    app.brush_editor_draft.masked_brush_rotation,
                    app.brush_editor_draft.masked_brush_rotation_jitter,
                    app.brush_editor_draft.masked_brush_scatter,
                    app.brush_editor_draft.masked_brush_blend_mode,
                    app.brush_editor_draft.masked_brush_opacity,
                )
                Slider(
                    id: be_mb_rot,
                    label: tr! { "zh-Hans" => "基础旋转", "zh-Hant" => "基礎旋轉", "en" => "Rotation", "ja" => "基本回転", "ko" => "기본 회전" },
                    current: app.brush_editor_draft.masked_brush_rotation,
                    continuous: true,
                    min: -180.0,
                    max: 180.0,
                    step: 1.0,
                ) => app.set_brush_draft_masked_brush(
                    app.brush_editor_draft.masked_brush_enabled,
                    app.brush_editor_draft.masked_brush_shape,
                    app.brush_editor_draft.masked_brush_shape_id,
                    app.brush_editor_draft.masked_brush_size_scale,
                    app.brush_editor_draft.masked_brush_hardness,
                    app.brush_editor_draft.masked_brush_ratio,
                    app.brush_editor_draft.masked_brush_rotation,
                    app.brush_editor_draft.masked_brush_rotation_jitter,
                    app.brush_editor_draft.masked_brush_scatter,
                    app.brush_editor_draft.masked_brush_blend_mode,
                    app.brush_editor_draft.masked_brush_opacity,
                )
                Slider(
                    id: be_mb_rot_jit,
                    label: tr! { "zh-Hans" => "旋转抖动", "zh-Hant" => "旋轉抖動", "en" => "Rotation Jitter", "ja" => "回転ジッター", "ko" => "회전 지터" },
                    current: app.brush_editor_draft.masked_brush_rotation_jitter,
                    continuous: true,
                    min: 0.0,
                    max: 1.0,
                    step: 0.01,
                ) => app.set_brush_draft_masked_brush(
                    app.brush_editor_draft.masked_brush_enabled,
                    app.brush_editor_draft.masked_brush_shape,
                    app.brush_editor_draft.masked_brush_shape_id,
                    app.brush_editor_draft.masked_brush_size_scale,
                    app.brush_editor_draft.masked_brush_hardness,
                    app.brush_editor_draft.masked_brush_ratio,
                    app.brush_editor_draft.masked_brush_rotation,
                    app.brush_editor_draft.masked_brush_rotation_jitter,
                    app.brush_editor_draft.masked_brush_scatter,
                    app.brush_editor_draft.masked_brush_blend_mode,
                    app.brush_editor_draft.masked_brush_opacity,
                )
                Slider(
                    id: be_mb_scatter,
                    label: tr! { "zh-Hans" => "散射", "zh-Hant" => "散射", "en" => "Scatter", "ja" => "散布", "ko" => "분산" },
                    current: app.brush_editor_draft.masked_brush_scatter,
                    continuous: true,
                    min: 0.0,
                    max: 2.0,
                    step: 0.02,
                ) => app.set_brush_draft_masked_brush(
                    app.brush_editor_draft.masked_brush_enabled,
                    app.brush_editor_draft.masked_brush_shape,
                    app.brush_editor_draft.masked_brush_shape_id,
                    app.brush_editor_draft.masked_brush_size_scale,
                    app.brush_editor_draft.masked_brush_hardness,
                    app.brush_editor_draft.masked_brush_ratio,
                    app.brush_editor_draft.masked_brush_rotation,
                    app.brush_editor_draft.masked_brush_rotation_jitter,
                    app.brush_editor_draft.masked_brush_scatter,
                    app.brush_editor_draft.masked_brush_blend_mode,
                    app.brush_editor_draft.masked_brush_opacity,
                )
            }
        }
    }
}

/// Brush Studio right pane section: Paper/Pattern Texture controls.
#[component]
pub fn brush_studio_pattern_section(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Section(title: tr! { "zh-Hans" => "纸张纹理", "zh-Hant" => "紙張紋理", "en" => "Pattern Texture", "ja" => "テクスチャ", "ko" => "패턴 텍스처" }) {
            Switch(
                id: be_pat_on,
                label: tr! { "zh-Hans" => "启用纸张纹理", "zh-Hant" => "啟用紙張紋理", "en" => "Enable Pattern", "ja" => "テクスチャ有効", "ko" => "패턴 사용" },
                checked: app.brush_editor_draft.pattern_enabled,
            ) => app.set_brush_draft_pattern(
                app.brush_editor_draft.pattern_enabled,
                app.brush_editor_draft.pattern_id,
                app.brush_editor_draft.pattern_scale,
                app.brush_editor_draft.pattern_strength,
                app.brush_editor_draft.pattern_mode,
                app.brush_editor_draft.pattern_invert,
            )
            if app.brush_editor_draft.pattern_enabled {
                Row(gap: 6, align: center) {
                    Picker(
                        id: be_pat_pick,
                        label: tr! { "zh-Hans" => "纹理预设", "zh-Hant" => "紋理預設", "en" => "Pattern", "ja" => "パターン", "ko" => "패턴" },
                        selected: app.brush_editor_draft.pattern_id,
                        items: app.brush_patterns,
                        key: id,
                        item_label: name,
                        style: menu,
                    ) => app.set_brush_draft_pattern(
                        app.brush_editor_draft.pattern_enabled,
                        app.brush_editor_draft.pattern_id,
                        app.brush_editor_draft.pattern_scale,
                        app.brush_editor_draft.pattern_strength,
                        app.brush_editor_draft.pattern_mode,
                        app.brush_editor_draft.pattern_invert,
                    )
                    Spacer
                    Button(
                        id: be_pat_import,
                        label: tr! { "zh-Hans" => "导入纹理…", "zh-Hant" => "匯入紋理…", "en" => "Import Pattern…", "ja" => "画像読込…", "ko" => "텍스처 가져오기…" },
                        pick: draft.brush_pattern_file,
                        files: "picture",
                        height: 24,
                        variant: sharp_btn,
                    ) => draft.brush_pattern_pick_trigger.add(1)
                }
                Flow(gap: 4) {
                    ForEach(items: app.brush_patterns, key: id) |pat| {
                        if app.brush_editor_draft.pattern_id == pat.id {
                            Stack(variant: layer_row_active) {
                                Button(
                                    id: be_pat_thumb_on,
                                    label: pat.name,
                                    variant: layer_row_body,
                                ) {
                                    Row(gap: 4, padding_x: 4, padding_y: 2, align: center) {
                                        Image(
                                            source: pat.preview_url,
                                            width: 24,
                                            height: 24,
                                            fit: cover,
                                            label: pat.name,
                                        )
                                        Text(content: pat.name, style: caption2, bold: true, lines: 1)
                                    }
                                } => app.set_brush_draft_pattern(
                                    app.brush_editor_draft.pattern_enabled,
                                    pat.id,
                                    app.brush_editor_draft.pattern_scale,
                                    app.brush_editor_draft.pattern_strength,
                                    app.brush_editor_draft.pattern_mode,
                                    app.brush_editor_draft.pattern_invert,
                                )
                            }
                        } else {
                            Stack(variant: layer_row) {
                                Button(
                                    id: be_pat_thumb_off,
                                    label: pat.name,
                                    variant: layer_row_body,
                                ) {
                                    Row(gap: 4, padding_x: 4, padding_y: 2, align: center) {
                                        Image(
                                            source: pat.preview_url,
                                            width: 24,
                                            height: 24,
                                            fit: cover,
                                            label: pat.name,
                                        )
                                        Text(content: pat.name, style: caption2, emphasis: secondary, lines: 1)
                                    }
                                } => app.set_brush_draft_pattern(
                                    app.brush_editor_draft.pattern_enabled,
                                    pat.id,
                                    app.brush_editor_draft.pattern_scale,
                                    app.brush_editor_draft.pattern_strength,
                                    app.brush_editor_draft.pattern_mode,
                                    app.brush_editor_draft.pattern_invert,
                                )
                            }
                        }
                    }
                }
                Row(gap: 4, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "纹理混合", "zh-Hant" => "紋理混合", "en" => "Mode", "ja" => "合成", "ko" => "모드" },
                        style: caption,
                        emphasis: secondary,
                    )
                    Spacer
                    if app.brush_editor_draft.pattern_mode == 0 {
                        Button(id: be_pat_mul_on, label: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, height: 24, variant: sharp_primary) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 0, app.brush_editor_draft.pattern_invert)
                    } else {
                        Button(id: be_pat_mul_off, label: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, height: 24, variant: sharp_btn) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 0, app.brush_editor_draft.pattern_invert)
                    }
                    if app.brush_editor_draft.pattern_mode == 1 {
                        Button(id: be_pat_sub_on, label: tr! { "zh-Hans" => "相减", "zh-Hant" => "相減", "en" => "Subtract", "ja" => "減算", "ko" => "빼기" }, height: 24, variant: sharp_primary) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 1, app.brush_editor_draft.pattern_invert)
                    } else {
                        Button(id: be_pat_sub_off, label: tr! { "zh-Hans" => "相减", "zh-Hant" => "相減", "en" => "Subtract", "ja" => "減算", "ko" => "빼기" }, height: 24, variant: sharp_btn) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 1, app.brush_editor_draft.pattern_invert)
                    }
                    if app.brush_editor_draft.pattern_mode == 2 {
                        Button(id: be_pat_cut_on, label: tr! { "zh-Hans" => "硬截断", "zh-Hant" => "硬截斷", "en" => "Cutoff", "ja" => "カットオフ", "ko" => "컷오프" }, height: 24, variant: sharp_primary) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 2, app.brush_editor_draft.pattern_invert)
                    } else {
                        Button(id: be_pat_cut_off, label: tr! { "zh-Hans" => "硬截断", "zh-Hant" => "硬截斷", "en" => "Cutoff", "ja" => "カットオフ", "ko" => "컷오프" }, height: 24, variant: sharp_btn) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 2, app.brush_editor_draft.pattern_invert)
                    }
                }
                Slider(
                    id: be_pat_scale,
                    label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Scale", "ja" => "拡大率", "ko" => "크기" },
                    current: app.brush_editor_draft.pattern_scale,
                    continuous: true,
                    min: 0.1,
                    max: 10.0,
                    step: 0.05,
                ) => app.set_brush_draft_pattern(
                    app.brush_editor_draft.pattern_enabled,
                    app.brush_editor_draft.pattern_id,
                    app.brush_editor_draft.pattern_scale,
                    app.brush_editor_draft.pattern_strength,
                    app.brush_editor_draft.pattern_mode,
                    app.brush_editor_draft.pattern_invert,
                )
                Slider(
                    id: be_pat_str,
                    label: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" },
                    current: app.brush_editor_draft.pattern_strength,
                    continuous: true,
                    min: 0.0,
                    max: 1.0,
                    step: 0.01,
                ) => app.set_brush_draft_pattern(
                    app.brush_editor_draft.pattern_enabled,
                    app.brush_editor_draft.pattern_id,
                    app.brush_editor_draft.pattern_scale,
                    app.brush_editor_draft.pattern_strength,
                    app.brush_editor_draft.pattern_mode,
                    app.brush_editor_draft.pattern_invert,
                )
                Switch(
                    id: be_pat_inv,
                    label: tr! { "zh-Hans" => "反相", "zh-Hant" => "反相", "en" => "Invert", "ja" => "反転", "ko" => "반전" },
                    checked: app.brush_editor_draft.pattern_invert,
                ) => app.set_brush_draft_pattern(
                    app.brush_editor_draft.pattern_enabled,
                    app.brush_editor_draft.pattern_id,
                    app.brush_editor_draft.pattern_scale,
                    app.brush_editor_draft.pattern_strength,
                    app.brush_editor_draft.pattern_mode,
                    app.brush_editor_draft.pattern_invert,
                )
            }
        }
    }
}
