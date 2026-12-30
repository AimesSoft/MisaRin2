//! 3D Layer V2 Tab 2: Paint & Guides (Symmetry, Paint Sublayers w/ Base Lock, Guides).

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

// ============================================================================
// Tab 2: Paint & Guides (Symmetry + Paint Sublayers w/ Base Lock + Guides)
// ============================================================================

#[component]
pub fn scene3d_tab_paint(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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
