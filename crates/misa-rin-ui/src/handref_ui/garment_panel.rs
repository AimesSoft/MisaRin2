//! HandRef 服装与人台姿态面板、人台分层关节编辑器与衬衫纽扣行。

use crate::state::{HandRefLowerPart, HandRefUpperPart, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, HandRefGarmentKind, HandRefShirtFit, HandRefShirtSleeve, HandRefSubject,
    HandRefUpperFigure, HandRefViewportTool,
};

// =============================================================================
// 2. 服装与人台姿态面板（对齐 Panel.ts:118-266）
// =============================================================================

#[component]
pub fn handref_garment_pose_panel(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 10) {
            // A. 人台姿势预设 + 分层关节微调（置顶，与视口「调关节」零滚动直连）
            Row(gap: 6, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "人台姿势", "zh-Hant" => "人台姿勢", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
                Spacer
                if app.handref.viewport_tool == HandRefViewportTool::FineTuneJoints {
                    Button(
                        id: hr_tj_gizmo_on,
                        label: tr! { "zh-Hans" => "3D 轴", "zh-Hant" => "3D 軸", "en" => "3D Gizmo", "ja" => "3D軸", "ko" => "3D 축" },
                        height: 22,
                        variant: view_toggle_active,
                    ) {
                        Text(content: tr! { "zh-Hans" => "3D 轴", "zh-Hant" => "3D 軸", "en" => "3D Gizmo", "ja" => "3D軸", "ko" => "3D 축" }, font_size: 11, lines: 1)
                    } => app.host3d_handref_set_viewport_tool(HandRefViewportTool::Orbit)
                } else {
                    Button(
                        id: hr_tj_gizmo_off,
                        label: tr! { "zh-Hans" => "3D 轴", "zh-Hant" => "3D 軸", "en" => "3D Gizmo", "ja" => "3D軸", "ko" => "3D 축" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "3D 轴", "zh-Hant" => "3D 軸", "en" => "3D Gizmo", "ja" => "3D軸", "ko" => "3D 축" }, font_size: 11, lines: 1)
                    } => app.host3d_handref_set_viewport_tool(HandRefViewportTool::FineTuneJoints)
                }
                if draft.handref_torso_joints_open || app.handref.viewport_tool == HandRefViewportTool::FineTuneJoints {
                    if app.handref.viewport_tool != HandRefViewportTool::FineTuneJoints {
                        Button(
                            id: hr_tj_fold_close,
                            label: tr! { "zh-Hans" => "收起微调", "zh-Hant" => "收起微調", "en" => "Hide Joints", "ja" => "関節を閉じる", "ko" => "관절 접기" },
                            height: 22,
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "收起微调", "zh-Hant" => "收起微調", "en" => "Hide Joints", "ja" => "関節を閉じる", "ko" => "관절 접기" }, font_size: 11, lines: 1)
                        } => draft.handref_torso_joints_open.set(false)
                    }
                } else {
                    Button(
                        id: hr_tj_fold_open,
                        label: tr! { "zh-Hans" => "关节微调", "zh-Hant" => "關節微調", "en" => "Joints", "ja" => "関節調整", "ko" => "관절 조정" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "关节微调", "zh-Hant" => "關節微調", "en" => "Joints", "ja" => "関節調整", "ko" => "관절 조정" }, font_size: 11, lines: 1)
                    } => draft.handref_torso_joints_open.set(true)
                }
            }

            Flow(gap: 4) {
                ForEach(items: app.handref.torso_presets, key: id) |p| {
                    if p.id == app.handref.active_torso_preset_id {
                        Button(
                            id: hr_tp_on,
                            label: p.label,
                            variant: view_toggle_active,
                        ) {
                            Text(content: p.label, font_size: 11, lines: 1)
                        } => app.host3d_handref_apply_torso_preset(p.id)
                    } else {
                        Button(
                            id: hr_tp_off,
                            label: p.label,
                            variant: sharp_micro,
                        ) {
                            Text(content: p.label, font_size: 11, lines: 1)
                        } => app.host3d_handref_apply_torso_preset(p.id)
                    }
                }
            }

            if draft.handref_torso_joints_open || app.handref.viewport_tool == HandRefViewportTool::FineTuneJoints {
                handref_torso_joints_editor(app: app)
            }

            Divider

            // B. 服装款式、版型、纽扣/裙长与面料调校
            if app.handref.subject == HandRefSubject::Upper {
                // 上装款式：衬衫 / 大衣 / 羽绒服
                Row(gap: 4, align: center) {
                    if app.handref.upper_kind == HandRefGarmentKind::Shirt {
                        Button(id: hr_uk_shirt_on, label: tr! { "zh-Hans" => "衬衫", "zh-Hant" => "襯衫", "en" => "Shirt", "ja" => "シャツ", "ko" => "셔츠" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "衬衫", "zh-Hant" => "襯衫", "en" => "Shirt", "ja" => "シャツ", "ko" => "셔츠" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Shirt)
                    } else {
                        Button(id: hr_uk_shirt_off, label: tr! { "zh-Hans" => "衬衫", "zh-Hant" => "襯衫", "en" => "Shirt", "ja" => "シャツ", "ko" => "셔츠" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "衬衫", "zh-Hant" => "襯衫", "en" => "Shirt", "ja" => "シャツ", "ko" => "셔츠" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Shirt)
                    }
                    if app.handref.upper_kind == HandRefGarmentKind::Coat {
                        Button(id: hr_uk_coat_on, label: tr! { "zh-Hans" => "大衣", "zh-Hant" => "大衣", "en" => "Coat", "ja" => "コート", "ko" => "코트" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "大衣", "zh-Hant" => "大衣", "en" => "Coat", "ja" => "コート", "ko" => "코트" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Coat)
                    } else {
                        Button(id: hr_uk_coat_off, label: tr! { "zh-Hans" => "大衣", "zh-Hant" => "大衣", "en" => "Coat", "ja" => "コート", "ko" => "코트" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "大衣", "zh-Hant" => "大衣", "en" => "Coat", "ja" => "コート", "ko" => "코트" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Coat)
                    }
                    if app.handref.upper_kind == HandRefGarmentKind::Down {
                        Button(id: hr_uk_down_on, label: tr! { "zh-Hans" => "羽绒服", "zh-Hant" => "羽絨服", "en" => "Down", "ja" => "ダウン", "ko" => "패딩" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "羽绒服", "zh-Hant" => "羽絨服", "en" => "Down", "ja" => "ダウン", "ko" => "패딩" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Down)
                    } else {
                        Button(id: hr_uk_down_off, label: tr! { "zh-Hans" => "羽绒服", "zh-Hant" => "羽絨服", "en" => "Down", "ja" => "ダウン", "ko" => "패딩" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "羽绒服", "zh-Hant" => "羽絨服", "en" => "Down", "ja" => "ダウン", "ko" => "패딩" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Down)
                    }
                }

                // 男款 / 女款
                Row(gap: 4, align: center) {
                    if app.handref.upper_figure == HandRefUpperFigure::Male {
                        Button(id: hr_fig_m_on, label: tr! { "zh-Hans" => "男款", "zh-Hant" => "男款", "en" => "Men's", "ja" => "メンズ", "ko" => "남성" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "男款", "zh-Hant" => "男款", "en" => "Men's", "ja" => "メンズ", "ko" => "남성" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_upper_figure(HandRefUpperFigure::Male)
                    } else {
                        Button(id: hr_fig_m_off, label: tr! { "zh-Hans" => "男款", "zh-Hant" => "男款", "en" => "Men's", "ja" => "メンズ", "ko" => "남성" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "男款", "zh-Hant" => "男款", "en" => "Men's", "ja" => "メンズ", "ko" => "남성" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_upper_figure(HandRefUpperFigure::Male)
                    }
                    if app.handref.upper_figure == HandRefUpperFigure::Female {
                        Button(id: hr_fig_f_on, label: tr! { "zh-Hans" => "女款", "zh-Hant" => "女款", "en" => "Women's", "ja" => "レディース", "ko" => "여성" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "女款", "zh-Hant" => "女款", "en" => "Women's", "ja" => "レディース", "ko" => "여성" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_upper_figure(HandRefUpperFigure::Female)
                    } else {
                        Button(id: hr_fig_f_off, label: tr! { "zh-Hans" => "女款", "zh-Hant" => "女款", "en" => "Women's", "ja" => "レディース", "ko" => "여성" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "女款", "zh-Hant" => "女款", "en" => "Women's", "ja" => "レディース", "ko" => "여성" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_upper_figure(HandRefUpperFigure::Female)
                    }
                }

                // 衬衫专属：版型 + 袖长 + 1–7 纽扣
                if app.handref.upper_kind == HandRefGarmentKind::Shirt {
                    Row(gap: 4, align: center) {
                        if app.handref.shirt_fit == HandRefShirtFit::Slim {
                            Button(id: hr_sf_slim_on, label: tr! { "zh-Hans" => "修身", "zh-Hant" => "修身", "en" => "Slim", "ja" => "スリム", "ko" => "슬림" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "修身", "zh-Hant" => "修身", "en" => "Slim", "ja" => "スリム", "ko" => "슬림" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Slim, app.handref.shirt_sleeve)
                        } else {
                            Button(id: hr_sf_slim_off, label: tr! { "zh-Hans" => "修身", "zh-Hant" => "修身", "en" => "Slim", "ja" => "スリム", "ko" => "슬림" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "修身", "zh-Hant" => "修身", "en" => "Slim", "ja" => "スリム", "ko" => "슬림" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Slim, app.handref.shirt_sleeve)
                        }
                        if app.handref.shirt_fit == HandRefShirtFit::Regular {
                            Button(id: hr_sf_reg_on, label: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Regular", "ja" => "標準", "ko" => "표준" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Regular", "ja" => "標準", "ko" => "표준" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Regular, app.handref.shirt_sleeve)
                        } else {
                            Button(id: hr_sf_reg_off, label: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Regular", "ja" => "標準", "ko" => "표준" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Regular", "ja" => "標準", "ko" => "표준" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Regular, app.handref.shirt_sleeve)
                        }
                        if app.handref.shirt_fit == HandRefShirtFit::Loose {
                            Button(id: hr_sf_loose_on, label: tr! { "zh-Hans" => "宽松", "zh-Hant" => "寬鬆", "en" => "Loose", "ja" => "ゆったり", "ko" => "루즈" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "宽松", "zh-Hant" => "寬鬆", "en" => "Loose", "ja" => "ゆったり", "ko" => "루즈" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Loose, app.handref.shirt_sleeve)
                        } else {
                            Button(id: hr_sf_loose_off, label: tr! { "zh-Hans" => "宽松", "zh-Hant" => "寬鬆", "en" => "Loose", "ja" => "ゆったり", "ko" => "루즈" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "宽松", "zh-Hant" => "寬鬆", "en" => "Loose", "ja" => "ゆったり", "ko" => "루즈" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Loose, app.handref.shirt_sleeve)
                        }
                    }

                    Row(gap: 4, align: center) {
                        if app.handref.shirt_sleeve == HandRefShirtSleeve::Long {
                            Button(id: hr_sl_long_on, label: tr! { "zh-Hans" => "长袖", "zh-Hant" => "長袖", "en" => "Long Sleeve", "ja" => "長袖", "ko" => "긴팔" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "长袖", "zh-Hant" => "長袖", "en" => "Long Sleeve", "ja" => "長袖", "ko" => "긴팔" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(app.handref.shirt_fit, HandRefShirtSleeve::Long)
                        } else {
                            Button(id: hr_sl_long_off, label: tr! { "zh-Hans" => "长袖", "zh-Hant" => "長袖", "en" => "Long Sleeve", "ja" => "長袖", "ko" => "긴팔" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "长袖", "zh-Hant" => "長袖", "en" => "Long Sleeve", "ja" => "長袖", "ko" => "긴팔" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(app.handref.shirt_fit, HandRefShirtSleeve::Long)
                        }
                        if app.handref.shirt_sleeve == HandRefShirtSleeve::Short {
                            Button(id: hr_sl_short_on, label: tr! { "zh-Hans" => "短袖", "zh-Hant" => "短袖", "en" => "Short Sleeve", "ja" => "半袖", "ko" => "반팔" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "短袖", "zh-Hant" => "短袖", "en" => "Short Sleeve", "ja" => "半袖", "ko" => "반팔" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(app.handref.shirt_fit, HandRefShirtSleeve::Short)
                        } else {
                            Button(id: hr_sl_short_off, label: tr! { "zh-Hans" => "短袖", "zh-Hant" => "短袖", "en" => "Short Sleeve", "ja" => "半袖", "ko" => "반팔" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "短袖", "zh-Hant" => "短袖", "en" => "Short Sleeve", "ja" => "半袖", "ko" => "반팔" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(app.handref.shirt_fit, HandRefShirtSleeve::Short)
                        }
                    }

                    Row(gap: 4, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "纽扣", "zh-Hant" => "鈕扣", "en" => "Buttons", "ja" => "ボタン", "ko" => "단추" },
                            style: caption,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Spacer
                        Button(
                            id: hr_sb_all_close,
                            label: tr! { "zh-Hans" => "全扣", "zh-Hant" => "全扣", "en" => "All On", "ja" => "全留め", "ko" => "모두 잠금" },
                            height: 22,
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "全扣", "zh-Hant" => "全扣", "en" => "All On", "ja" => "全留め", "ko" => "모두 잠금" }, font_size: 11, lines: 1)
                        } => app.host3d_handref_set_shirt_unbuttoned_mask(0)
                        Button(
                            id: hr_sb_open_collar,
                            label: tr! { "zh-Hans" => "解领口", "zh-Hant" => "解領口", "en" => "Collar", "ja" => "襟開け", "ko" => "깃 풀기" },
                            height: 22,
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "解领口", "zh-Hant" => "解領口", "en" => "Collar", "ja" => "襟開け", "ko" => "깃 풀기" }, font_size: 11, lines: 1)
                        } => app.host3d_handref_set_shirt_unbuttoned_mask(3)
                        Button(
                            id: hr_sb_all_open,
                            label: tr! { "zh-Hans" => "全解", "zh-Hant" => "全解", "en" => "Open", "ja" => "全開", "ko" => "모두 풀기" },
                            height: 22,
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "全解", "zh-Hant" => "全解", "en" => "Open", "ja" => "全開", "ko" => "모두 풀기" }, font_size: 11, lines: 1)
                        } => app.host3d_handref_set_shirt_unbuttoned_mask(127)
                    }
                    handref_shirt_buttons_row(app: app, mask: app.handref.shirt_unbuttoned_mask)
                }
            } else {
                // 下装款式：百褶裙 / 长裙 / 西裤
                Row(gap: 4, align: center) {
                    if app.handref.lower_kind == HandRefGarmentKind::Pleated {
                        Button(id: hr_lk_pl_on, label: tr! { "zh-Hans" => "百褶裙", "zh-Hant" => "百褶裙", "en" => "Pleated", "ja" => "プリーツ", "ko" => "플리츠" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "百褶裙", "zh-Hant" => "百褶裙", "en" => "Pleated", "ja" => "プリーツ", "ko" => "플리츠" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Pleated)
                    } else {
                        Button(id: hr_lk_pl_off, label: tr! { "zh-Hans" => "百褶裙", "zh-Hant" => "百褶裙", "en" => "Pleated", "ja" => "プリーツ", "ko" => "플리츠" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "百褶裙", "zh-Hant" => "百褶裙", "en" => "Pleated", "ja" => "プリーツ", "ko" => "플리츠" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Pleated)
                    }
                    if app.handref.lower_kind == HandRefGarmentKind::Skirt {
                        Button(id: hr_lk_sk_on, label: tr! { "zh-Hans" => "长裙", "zh-Hant" => "長裙", "en" => "Long Skirt", "ja" => "ロング", "ko" => "롱스커트" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "长裙", "zh-Hant" => "長裙", "en" => "Long Skirt", "ja" => "ロング", "ko" => "롱스커트" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Skirt)
                    } else {
                        Button(id: hr_lk_sk_off, label: tr! { "zh-Hans" => "长裙", "zh-Hant" => "長裙", "en" => "Long Skirt", "ja" => "ロング", "ko" => "롱스커트" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "长裙", "zh-Hant" => "長裙", "en" => "Long Skirt", "ja" => "ロング", "ko" => "롱스커트" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Skirt)
                    }
                    if app.handref.lower_kind == HandRefGarmentKind::Trousers {
                        Button(id: hr_lk_tr_on, label: tr! { "zh-Hans" => "西裤", "zh-Hant" => "西褲", "en" => "Trousers", "ja" => "スラックス", "ko" => "슬랙스" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "西裤", "zh-Hant" => "西褲", "en" => "Trousers", "ja" => "スラックス", "ko" => "슬랙스" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Trousers)
                    } else {
                        Button(id: hr_lk_tr_off, label: tr! { "zh-Hans" => "西裤", "zh-Hant" => "西褲", "en" => "Trousers", "ja" => "スラックス", "ko" => "슬랙스" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "西裤", "zh-Hant" => "西褲", "en" => "Trousers", "ja" => "スラックス", "ko" => "슬랙스" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Trousers)
                    }
                }

                // 百褶裙裙长：绑定整数 pleated_length_int
                if app.handref.lower_kind == HandRefGarmentKind::Pleated {
                    Column(gap: 2) {
                        Row(align: center) {
                            Text(content: tr! { "zh-Hans" => "裙长", "zh-Hant" => "裙長", "en" => "Length", "ja" => "丈", "ko" => "기장" }, style: caption)
                            Spacer
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{cm} cm",
                                    "zh-Hant" => "{cm} cm",
                                    "en" => "{cm} cm",
                                    "ja" => "{cm} cm",
                                    "ko" => "{cm} cm";
                                    cm: app.handref.pleated_length_int
                                },
                                style: code,
                                emphasis: secondary,
                            )
                        }
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "短", "zh-Hant" => "短", "en" => "Short", "ja" => "短", "ko" => "단" }, style: caption2, emphasis: secondary)
                            Slider(
                                id: hr_pleated_len,
                                label: tr! { "zh-Hans" => "裙长", "zh-Hant" => "裙長", "en" => "Length", "ja" => "丈", "ko" => "기장" },
                                label_hidden: true,
                                current: app.handref.pleated_length_cm,
                                continuous: true,
                                min: 30.0,
                                max: 85.0,
                                step: 1.0,
                            ) => app.host3d_handref_set_pleated_length(app.handref.pleated_length_cm)
                            Text(content: tr! { "zh-Hans" => "长", "zh-Hant" => "長", "en" => "Long", "ja" => "長", "ko" => "장" }, style: caption2, emphasis: secondary)
                        }
                    }
                }
            }

            // 面料软硬（对数 log2 -2.0..=2.0，右侧显示 fabric_stiffness_label 如 ×1.00，两端 软/硬）
            Column(gap: 2) {
                Row(align: center) {
                    Text(content: tr! { "zh-Hans" => "面料软硬", "zh-Hant" => "布料軟硬", "en" => "Stiffness", "ja" => "生地の硬さ", "ko" => "원단 강도" }, style: caption)
                    Spacer
                    Text(
                        content: app.handref.fabric_stiffness_label,
                        style: code,
                        emphasis: secondary,
                        lines: 1,
                    )
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "软", "zh-Hant" => "軟", "en" => "Soft", "ja" => "柔", "ko" => "연" }, style: caption2, emphasis: secondary)
                    Slider(
                        id: hr_fab_stiff_log2,
                        label: tr! { "zh-Hans" => "面料软硬", "zh-Hant" => "布料軟硬", "en" => "Stiffness", "ja" => "生地の硬さ", "ko" => "원단 강도" },
                        label_hidden: true,
                        current: app.handref.fabric_stiffness_log2,
                        continuous: true,
                        min: -2.0,
                        max: 2.0,
                        step: 0.05,
                    ) => app.host3d_handref_set_fabric_stiffness_log2(app.handref.fabric_stiffness_log2)
                    Text(content: tr! { "zh-Hans" => "硬", "zh-Hant" => "硬", "en" => "Crisp", "ja" => "硬", "ko" => "경" }, style: caption2, emphasis: secondary)
                }
            }

            // 折痕锐度（右侧显示整数百分比 fabric_sharpness_pct，两端 圆/利）
            Column(gap: 2) {
                Row(align: center) {
                    Text(content: tr! { "zh-Hans" => "折痕锐度", "zh-Hant" => "摺痕銳度", "en" => "Creases", "ja" => "折り目", "ko" => "주름 예리도" }, style: caption)
                    Spacer
                    Text(
                        content: tr! {
                            "zh-Hans" => "{p}%",
                            "zh-Hant" => "{p}%",
                            "en" => "{p}%",
                            "ja" => "{p}%",
                            "ko" => "{p}%";
                            p: app.handref.fabric_sharpness_pct
                        },
                        style: code,
                        emphasis: secondary,
                    )
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "圆", "zh-Hant" => "圓", "en" => "Round", "ja" => "丸", "ko" => "원" }, style: caption2, emphasis: secondary)
                    Slider(
                        id: hr_fab_sharp,
                        label: tr! { "zh-Hans" => "折痕锐度", "zh-Hant" => "摺痕銳度", "en" => "Creases", "ja" => "折り目", "ko" => "주름 예리도" },
                        label_hidden: true,
                        current: app.handref.fabric_sharpness,
                        continuous: true,
                        min: 0.0,
                        max: 1.0,
                        step: 0.02,
                    ) => app.host3d_handref_set_fabric_tuning(app.handref.fabric_stiffness, app.handref.fabric_sharpness)
                    Text(content: tr! { "zh-Hans" => "利", "zh-Hant" => "利", "en" => "Sharp", "ja" => "鋭", "ko" => "예" }, style: caption2, emphasis: secondary)
                }
            }

            // C. 下装风力（wind_speed <= 0.01 时自动隐藏风向与风中定格）
            if app.handref.subject == HandRefSubject::Lower {
                Divider

                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "风速", "zh-Hant" => "風速", "en" => "Wind", "ja" => "風速", "ko" => "풍속" }, style: caption)
                    Text(content: tr! { "zh-Hans" => "无风", "zh-Hant" => "無風", "en" => "Calm", "ja" => "無風", "ko" => "무풍" }, style: caption2, emphasis: secondary)
                    Slider(
                        id: hr_wind_speed,
                        label: tr! { "zh-Hans" => "风速", "zh-Hant" => "風速", "en" => "Wind", "ja" => "風速", "ko" => "풍속" },
                        label_hidden: true,
                        current: app.handref.wind_speed,
                        continuous: true,
                        min: 0.0,
                        max: 6.0,
                        step: 0.1,
                    ) => app.host3d_handref_set_wind(app.handref.wind_speed, app.handref.wind_azimuth_deg, app.handref.wind_held)
                    Text(content: tr! { "zh-Hans" => "强风", "zh-Hant" => "強風", "en" => "Strong", "ja" => "強風", "ko" => "강풍" }, style: caption2, emphasis: secondary)
                }

                if app.handref.wind_speed > 0.01 {
                    Row(gap: 4, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "风向", "zh-Hant" => "風向", "en" => "From", "ja" => "風向", "ko" => "풍향" },
                            style: caption,
                            emphasis: secondary,
                        )
                        if app.handref.wind_azimuth_deg >= -45.0 && app.handref.wind_azimuth_deg < 45.0 {
                            Button(id: hr_wd_f_on, label: tr! { "zh-Hans" => "前", "zh-Hant" => "前", "en" => "Front", "ja" => "前", "ko" => "앞" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "前", "zh-Hant" => "前", "en" => "Front", "ja" => "前", "ko" => "앞" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 0.0, app.handref.wind_held)
                        } else {
                            Button(id: hr_wd_f_off, label: tr! { "zh-Hans" => "前", "zh-Hant" => "前", "en" => "Front", "ja" => "前", "ko" => "앞" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "前", "zh-Hant" => "前", "en" => "Front", "ja" => "前", "ko" => "앞" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 0.0, app.handref.wind_held)
                        }
                        if app.handref.wind_azimuth_deg >= 45.0 && app.handref.wind_azimuth_deg < 135.0 {
                            Button(id: hr_wd_l_on, label: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 90.0, app.handref.wind_held)
                        } else {
                            Button(id: hr_wd_l_off, label: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 90.0, app.handref.wind_held)
                        }
                        if app.handref.wind_azimuth_deg >= 135.0 && app.handref.wind_azimuth_deg < 225.0 {
                            Button(id: hr_wd_b_on, label: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "Back", "ja" => "後", "ko" => "뒤" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "Back", "ja" => "後", "ko" => "뒤" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 180.0, app.handref.wind_held)
                        } else {
                            Button(id: hr_wd_b_off, label: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "Back", "ja" => "後", "ko" => "뒤" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "Back", "ja" => "後", "ko" => "뒤" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 180.0, app.handref.wind_held)
                        }
                        if app.handref.wind_azimuth_deg >= 225.0 || app.handref.wind_azimuth_deg < -45.0 {
                            Button(id: hr_wd_r_on, label: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 270.0, app.handref.wind_held)
                        } else {
                            Button(id: hr_wd_r_off, label: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 270.0, app.handref.wind_held)
                        }
                    }

                    Slider(
                        id: hr_wind_az,
                        label: tr! { "zh-Hans" => "风向角度", "zh-Hant" => "風向角度", "en" => "Wind Angle", "ja" => "風向角", "ko" => "풍향 각도" },
                        label_hidden: true,
                        current: app.handref.wind_azimuth_deg,
                        continuous: true,
                        min: 0.0,
                        max: 360.0,
                        step: 5.0,
                    ) => app.host3d_handref_set_wind(app.handref.wind_speed, app.handref.wind_azimuth_deg, app.handref.wind_held)

                    Switch(
                        id: hr_wind_held,
                        label: tr! { "zh-Hans" => "风中定格", "zh-Hant" => "風中定格", "en" => "Freeze in Wind", "ja" => "風で静止", "ko" => "바람 고정" },
                        checked: app.handref.wind_held,
                        style: checkbox,
                    ) => app.host3d_handref_set_wind(app.handref.wind_speed, app.handref.wind_azimuth_deg, app.handref.wind_held)
                }
            }

            Divider

            // D. 布形存档（placeholder 显示 suggested_archive_name，留空也可一键保存，保存后自动清空输入框刷新下一建议名）
            Watch(value: app.handref.suggested_archive_name) => draft.handref_archive_name.set("")
            Text(
                content: tr! { "zh-Hans" => "布形存档", "zh-Hant" => "布形存檔", "en" => "Folds Archive", "ja" => "褶の保存", "ko" => "주름 저장" },
                style: caption,
                emphasis: secondary,
            )
            Row(gap: 4, align: center) {
                TextInput(
                    id: hr_arch_name,
                    label: tr! { "zh-Hans" => "存档名称", "zh-Hant" => "存檔名稱", "en" => "Save Name", "ja" => "保存名", "ko" => "저장 이름" },
                    label_hidden: true,
                    prompt: tr! {
                        "zh-Hans" => "{s}",
                        "zh-Hant" => "{s}",
                        "en" => "{s}",
                        "ja" => "{s}",
                        "ko" => "{s}";
                        s: app.handref.suggested_archive_name
                    },
                    value: draft.handref_archive_name,
                ) => app.host3d_handref_save_cloth_archive(draft.handref_archive_name)
                Button(
                    id: hr_arch_save,
                    label: tr! { "zh-Hans" => "保存", "zh-Hant" => "儲存", "en" => "Save", "ja" => "保存", "ko" => "저장" },
                    variant: sharp_btn,
                ) => app.host3d_handref_save_cloth_archive(draft.handref_archive_name)
            }
            ForEach(items: app.handref.cloth_archives, key: id) |item| {
                Row(gap: 4, align: center) {
                    Button(
                        id: hr_arch_item_load,
                        label: item.label,
                        width: fill,
                        variant: sharp_micro,
                    ) {
                        Text(content: item.label, font_size: 11, lines: 1)
                    } => app.host3d_handref_load_cloth_archive(item.id)
                    Button(
                        id: hr_arch_item_del,
                        label: tr! { "zh-Hans" => "×", "zh-Hant" => "×", "en" => "×", "ja" => "×", "ko" => "×" },
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "×", "zh-Hant" => "×", "en" => "×", "ja" => "×", "ko" => "×" }, font_size: 11, lines: 1)
                    } => app.host3d_handref_delete_cloth_archive(item.id)
                }
            }
            if app.handref.cloth_archive_status != "" {
                Text(
                    content: app.handref.cloth_archive_status,
                    style: caption2,
                    emphasis: secondary,
                    lines: 1,
                )
            }
        }
    }
}

/// 人台分层关节微调面板（上装：躯干 | 左臂 | 右臂；下装：骨盆 | 左腿 | 右腿），双向联动 3D 视口关节弧线 Gizmo。
#[component]
pub fn handref_torso_joints_editor(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: sharp_tag) {
            Column(gap: 8, padding: 8) {
                if app.handref.subject == HandRefSubject::Upper {
                    // 第一层：躯干 | 左臂 | 右臂
                    Stack(variant: pref_seg_frame) {
                        Row(gap: 0, align: center) {
                            if draft.handref_upper_part == HandRefUpperPart::Trunk {
                                Button(id: hr_up_trunk_on, label: tr! { "zh-Hans" => "躯干", "zh-Hant" => "軀幹", "en" => "Torso", "ja" => "胴体", "ko" => "몸통" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "躯干", "zh-Hant" => "軀幹", "en" => "Torso", "ja" => "胴体", "ko" => "몸통" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::Trunk)
                            } else {
                                Button(id: hr_up_trunk_off, label: tr! { "zh-Hans" => "躯干", "zh-Hant" => "軀幹", "en" => "Torso", "ja" => "胴体", "ko" => "몸통" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "躯干", "zh-Hant" => "軀幹", "en" => "Torso", "ja" => "胴体", "ko" => "몸통" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::Trunk)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_upper_part == HandRefUpperPart::ArmLeft {
                                Button(id: hr_up_arml_on, label: tr! { "zh-Hans" => "左臂", "zh-Hant" => "左臂", "en" => "L Arm", "ja" => "左腕", "ko" => "왼팔" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "左臂", "zh-Hant" => "左臂", "en" => "L Arm", "ja" => "左腕", "ko" => "왼팔" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::ArmLeft)
                            } else {
                                Button(id: hr_up_arml_off, label: tr! { "zh-Hans" => "左臂", "zh-Hant" => "左臂", "en" => "L Arm", "ja" => "左腕", "ko" => "왼팔" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "左臂", "zh-Hant" => "左臂", "en" => "L Arm", "ja" => "左腕", "ko" => "왼팔" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::ArmLeft)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_upper_part == HandRefUpperPart::ArmRight {
                                Button(id: hr_up_armr_on, label: tr! { "zh-Hans" => "右臂", "zh-Hant" => "右臂", "en" => "R Arm", "ja" => "右腕", "ko" => "오른팔" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "右臂", "zh-Hant" => "右臂", "en" => "R Arm", "ja" => "右腕", "ko" => "오른팔" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::ArmRight)
                            } else {
                                Button(id: hr_up_armr_off, label: tr! { "zh-Hans" => "右臂", "zh-Hant" => "右臂", "en" => "R Arm", "ja" => "右腕", "ko" => "오른팔" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "右臂", "zh-Hant" => "右臂", "en" => "R Arm", "ja" => "右腕", "ko" => "오른팔" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::ArmRight)
                            }
                        }
                    }

                    // 第二层：具体关节选择芯片 + 对应自由度滑块
                    match draft.handref_upper_part {
                        HandRefUpperPart::Trunk => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 1, active_joint: app.handref.selected_torso_joint)
                                handref_joint_select_chip(app: app, joint_idx: 2, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.part_id == "trunk" {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                        }
                        HandRefUpperPart::ArmLeft => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 6, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 6 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 7, active_joint: app.handref.selected_torso_joint)
                                handref_joint_select_chip(app: app, joint_idx: 8, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 7 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                        }
                        HandRefUpperPart::ArmRight => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 3, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 3 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 4, active_joint: app.handref.selected_torso_joint)
                                handref_joint_select_chip(app: app, joint_idx: 5, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 4 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                        }
                    }
                } else {
                    // 下装第一层：骨盆 | 左腿 | 右腿
                    Stack(variant: pref_seg_frame) {
                        Row(gap: 0, align: center) {
                            if draft.handref_lower_part == HandRefLowerPart::Pelvis {
                                Button(id: hr_lo_pelv_on, label: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::Pelvis)
                            } else {
                                Button(id: hr_lo_pelv_off, label: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::Pelvis)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_lower_part == HandRefLowerPart::LegLeft {
                                Button(id: hr_lo_legl_on, label: tr! { "zh-Hans" => "左腿", "zh-Hant" => "左腿", "en" => "L Leg", "ja" => "左脚", "ko" => "왼다리" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "左腿", "zh-Hant" => "左腿", "en" => "L Leg", "ja" => "左脚", "ko" => "왼다리" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::LegLeft)
                            } else {
                                Button(id: hr_lo_legl_off, label: tr! { "zh-Hans" => "左腿", "zh-Hant" => "左腿", "en" => "L Leg", "ja" => "左脚", "ko" => "왼다리" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "左腿", "zh-Hant" => "左腿", "en" => "L Leg", "ja" => "左脚", "ko" => "왼다리" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::LegLeft)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_lower_part == HandRefLowerPart::LegRight {
                                Button(id: hr_lo_legr_on, label: tr! { "zh-Hans" => "右腿", "zh-Hant" => "右腿", "en" => "R Leg", "ja" => "右脚", "ko" => "오른다리" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "右腿", "zh-Hant" => "右腿", "en" => "R Leg", "ja" => "右脚", "ko" => "오른다리" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::LegRight)
                            } else {
                                Button(id: hr_lo_legr_off, label: tr! { "zh-Hans" => "右腿", "zh-Hant" => "右腿", "en" => "R Leg", "ja" => "右脚", "ko" => "오른다리" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "右腿", "zh-Hant" => "右腿", "en" => "R Leg", "ja" => "右脚", "ko" => "오른다리" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::LegRight)
                            }
                        }
                    }

                    // 下装第二层：骨盆 / 髋 / 膝 / 踝
                    match draft.handref_lower_part {
                        HandRefLowerPart::Pelvis => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 0, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 0 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                        }
                        HandRefLowerPart::LegLeft => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 13, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 13 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 14, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 14 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 15, active_joint: app.handref.selected_torso_joint)
                                handref_joint_select_chip(app: app, joint_idx: 16, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 15 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                        }
                        HandRefLowerPart::LegRight => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 9, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 9 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 10, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 10 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 11, active_joint: app.handref.selected_torso_joint)
                                handref_joint_select_chip(app: app, joint_idx: 12, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 11 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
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

/// 可点击的人台关节定位标签：点击即选中对应 3D 视口弧线 Gizmo，再次点击取消选中。
#[component]
pub fn handref_joint_select_chip(
    app: misarin::Client,
    joint_idx: i64,
    active_joint: i64,
) -> impl View {
    ui! {
        if joint_idx == 0 {
            if active_joint == 0 {
                Button(id: hr_tjc_0_on, label: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_0_off, label: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(0)
            }
        } else if joint_idx == 1 {
            if active_joint == 1 {
                Button(id: hr_tjc_1_on, label: tr! { "zh-Hans" => "胸椎", "zh-Hant" => "胸椎", "en" => "Chest", "ja" => "胸椎", "ko" => "흉추" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "胸椎", "zh-Hant" => "胸椎", "en" => "Chest", "ja" => "胸椎", "ko" => "흉추" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_1_off, label: tr! { "zh-Hans" => "胸椎", "zh-Hant" => "胸椎", "en" => "Chest", "ja" => "胸椎", "ko" => "흉추" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "胸椎", "zh-Hant" => "胸椎", "en" => "Chest", "ja" => "胸椎", "ko" => "흉추" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(1)
            }
        } else if joint_idx == 2 {
            if active_joint == 2 {
                Button(id: hr_tjc_2_on, label: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_2_off, label: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(2)
            }
        } else if joint_idx == 3 {
            if active_joint == 3 {
                Button(id: hr_tjc_3_on, label: tr! { "zh-Hans" => "右肩", "zh-Hant" => "右肩", "en" => "Shoulder", "ja" => "右肩", "ko" => "어깨" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右肩", "zh-Hant" => "右肩", "en" => "Shoulder", "ja" => "右肩", "ko" => "어깨" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_3_off, label: tr! { "zh-Hans" => "右肩", "zh-Hant" => "右肩", "en" => "Shoulder", "ja" => "右肩", "ko" => "어깨" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右肩", "zh-Hant" => "右肩", "en" => "Shoulder", "ja" => "右肩", "ko" => "어깨" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(3)
            }
        } else if joint_idx == 4 {
            if active_joint == 4 {
                Button(id: hr_tjc_4_on, label: tr! { "zh-Hans" => "右肘", "zh-Hant" => "右肘", "en" => "Elbow", "ja" => "右肘", "ko" => "팔꿈치" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右肘", "zh-Hant" => "右肘", "en" => "Elbow", "ja" => "右肘", "ko" => "팔꿈치" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_4_off, label: tr! { "zh-Hans" => "右肘", "zh-Hant" => "右肘", "en" => "Elbow", "ja" => "右肘", "ko" => "팔꿈치" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右肘", "zh-Hant" => "右肘", "en" => "Elbow", "ja" => "右肘", "ko" => "팔꿈치" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(4)
            }
        } else if joint_idx == 5 {
            if active_joint == 5 {
                Button(id: hr_tjc_5_on, label: tr! { "zh-Hans" => "右腕", "zh-Hant" => "右腕", "en" => "Wrist", "ja" => "右手首", "ko" => "손목" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右腕", "zh-Hant" => "右腕", "en" => "Wrist", "ja" => "右手首", "ko" => "손목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_5_off, label: tr! { "zh-Hans" => "右腕", "zh-Hant" => "右腕", "en" => "Wrist", "ja" => "右手首", "ko" => "손목" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右腕", "zh-Hant" => "右腕", "en" => "Wrist", "ja" => "右手首", "ko" => "손목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(5)
            }
        } else if joint_idx == 6 {
            if active_joint == 6 {
                Button(id: hr_tjc_6_on, label: tr! { "zh-Hans" => "左肩", "zh-Hant" => "左肩", "en" => "Shoulder", "ja" => "左肩", "ko" => "어깨" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左肩", "zh-Hant" => "左肩", "en" => "Shoulder", "ja" => "左肩", "ko" => "어깨" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_6_off, label: tr! { "zh-Hans" => "左肩", "zh-Hant" => "左肩", "en" => "Shoulder", "ja" => "左肩", "ko" => "어깨" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左肩", "zh-Hant" => "左肩", "en" => "Shoulder", "ja" => "左肩", "ko" => "어깨" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(6)
            }
        } else if joint_idx == 7 {
            if active_joint == 7 {
                Button(id: hr_tjc_7_on, label: tr! { "zh-Hans" => "左肘", "zh-Hant" => "左肘", "en" => "Elbow", "ja" => "左肘", "ko" => "팔꿈치" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左肘", "zh-Hant" => "左肘", "en" => "Elbow", "ja" => "左肘", "ko" => "팔꿈치" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_7_off, label: tr! { "zh-Hans" => "左肘", "zh-Hant" => "左肘", "en" => "Elbow", "ja" => "左肘", "ko" => "팔꿈치" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左肘", "zh-Hant" => "左肘", "en" => "Elbow", "ja" => "左肘", "ko" => "팔꿈치" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(7)
            }
        } else if joint_idx == 8 {
            if active_joint == 8 {
                Button(id: hr_tjc_8_on, label: tr! { "zh-Hans" => "左腕", "zh-Hant" => "左腕", "en" => "Wrist", "ja" => "左手首", "ko" => "손목" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左腕", "zh-Hant" => "左腕", "en" => "Wrist", "ja" => "左手首", "ko" => "손목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_8_off, label: tr! { "zh-Hans" => "左腕", "zh-Hant" => "左腕", "en" => "Wrist", "ja" => "左手首", "ko" => "손목" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左腕", "zh-Hant" => "左腕", "en" => "Wrist", "ja" => "左手首", "ko" => "손목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(8)
            }
        } else if joint_idx == 9 {
            if active_joint == 9 {
                Button(id: hr_tjc_9_on, label: tr! { "zh-Hans" => "右髋", "zh-Hant" => "右髖", "en" => "Hip", "ja" => "右股関節", "ko" => "고관절" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右髋", "zh-Hant" => "右髖", "en" => "Hip", "ja" => "右股関節", "ko" => "고관절" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_9_off, label: tr! { "zh-Hans" => "右髋", "zh-Hant" => "右髖", "en" => "Hip", "ja" => "右股関節", "ko" => "고관절" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右髋", "zh-Hant" => "右髖", "en" => "Hip", "ja" => "右股関節", "ko" => "고관절" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(9)
            }
        } else if joint_idx == 10 {
            if active_joint == 10 {
                Button(id: hr_tjc_10_on, label: tr! { "zh-Hans" => "右膝", "zh-Hant" => "右膝", "en" => "Knee", "ja" => "右膝", "ko" => "무릎" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右膝", "zh-Hant" => "右膝", "en" => "Knee", "ja" => "右膝", "ko" => "무릎" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_10_off, label: tr! { "zh-Hans" => "右膝", "zh-Hant" => "右膝", "en" => "Knee", "ja" => "右膝", "ko" => "무릎" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右膝", "zh-Hant" => "右膝", "en" => "Knee", "ja" => "右膝", "ko" => "무릎" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(10)
            }
        } else if joint_idx == 11 {
            if active_joint == 11 {
                Button(id: hr_tjc_11_on, label: tr! { "zh-Hans" => "右踝", "zh-Hant" => "右踝", "en" => "Ankle", "ja" => "右足首", "ko" => "발목" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右踝", "zh-Hant" => "右踝", "en" => "Ankle", "ja" => "右足首", "ko" => "발목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_11_off, label: tr! { "zh-Hans" => "右踝", "zh-Hant" => "右踝", "en" => "Ankle", "ja" => "右足首", "ko" => "발목" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右踝", "zh-Hant" => "右踝", "en" => "Ankle", "ja" => "右足首", "ko" => "발목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(11)
            }
        } else if joint_idx == 13 {
            if active_joint == 13 {
                Button(id: hr_tjc_13_on, label: tr! { "zh-Hans" => "左髋", "zh-Hant" => "左髖", "en" => "Hip", "ja" => "左股関節", "ko" => "고관절" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左髋", "zh-Hant" => "左髖", "en" => "Hip", "ja" => "左股関節", "ko" => "고관절" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_13_off, label: tr! { "zh-Hans" => "左髋", "zh-Hant" => "左髖", "en" => "Hip", "ja" => "左股関節", "ko" => "고관절" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左髋", "zh-Hant" => "左髖", "en" => "Hip", "ja" => "左股関節", "ko" => "고관절" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(13)
            }
        } else if joint_idx == 14 {
            if active_joint == 14 {
                Button(id: hr_tjc_14_on, label: tr! { "zh-Hans" => "左膝", "zh-Hant" => "左膝", "en" => "Knee", "ja" => "左膝", "ko" => "무릎" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左膝", "zh-Hant" => "左膝", "en" => "Knee", "ja" => "左膝", "ko" => "무릎" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_14_off, label: tr! { "zh-Hans" => "左膝", "zh-Hant" => "左膝", "en" => "Knee", "ja" => "左膝", "ko" => "무릎" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左膝", "zh-Hant" => "左膝", "en" => "Knee", "ja" => "左膝", "ko" => "무릎" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(14)
            }
        } else if joint_idx == 15 {
            if active_joint == 15 {
                Button(id: hr_tjc_15_on, label: tr! { "zh-Hans" => "左踝", "zh-Hant" => "左踝", "en" => "Ankle", "ja" => "左足首", "ko" => "발목" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左踝", "zh-Hant" => "左踝", "en" => "Ankle", "ja" => "左足首", "ko" => "발목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_15_off, label: tr! { "zh-Hans" => "左踝", "zh-Hant" => "左踝", "en" => "Ankle", "ja" => "左足首", "ko" => "발목" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左踝", "zh-Hant" => "左踝", "en" => "Ankle", "ja" => "左足首", "ko" => "발목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(15)
            }
        } else {
            if active_joint == joint_idx {
                Button(id: hr_tjc_toe_on, label: tr! { "zh-Hans" => "脚尖", "zh-Hant" => "腳尖", "en" => "Toe", "ja" => "つま先", "ko" => "발끝" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "脚尖", "zh-Hant" => "腳尖", "en" => "Toe", "ja" => "つま先", "ko" => "발끝" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_toe_off, label: tr! { "zh-Hans" => "脚尖", "zh-Hant" => "腳尖", "en" => "Toe", "ja" => "つま先", "ko" => "발끝" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "脚尖", "zh-Hant" => "腳尖", "en" => "Toe", "ja" => "つま先", "ko" => "발끝" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(joint_idx)
            }
        }
    }
}

/// 单个人台关节自由度滑块行（覆盖全部 27 DOF 精确解剖范围与 5 语言文案，右侧绑定 `val_deg_int` 整数 `{d}°`）。
#[component]
pub fn handref_torso_dof_slider_row(
    app: misarin::Client,
    idx: i64,
    val_deg: f64,
    val_deg_int: i64,
) -> impl View {
    ui! {
        Column(gap: 2) {
            Row(align: center) {
                if idx == 0 || idx == 2 || idx == 8 || idx == 13 || idx == 18 || idx == 24 {
                    Text(
                        content: tr! { "zh-Hans" => "弯曲", "zh-Hant" => "彎曲", "en" => "Bend", "ja" => "曲げ", "ko" => "굽힘" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 1 || idx == 3 {
                    Text(
                        content: tr! { "zh-Hans" => "侧弯", "zh-Hant" => "側彎", "en" => "Side Bend", "ja" => "横曲げ", "ko" => "옆굽힘" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 4 {
                    Text(
                        content: tr! { "zh-Hans" => "扭转", "zh-Hant" => "扭轉", "en" => "Twist", "ja" => "ひねり", "ko" => "비틀기" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 5 || idx == 10 || idx == 15 || idx == 21 {
                    Text(
                        content: tr! { "zh-Hans" => "前抬", "zh-Hant" => "前抬", "en" => "Raise Front", "ja" => "前に上げる", "ko" => "앞으로 들기" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 6 || idx == 11 || idx == 16 || idx == 22 {
                    Text(
                        content: tr! { "zh-Hans" => "侧抬", "zh-Hant" => "側抬", "en" => "Raise Side", "ja" => "横に上げる", "ko" => "옆으로 들기" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 7 || idx == 12 || idx == 17 || idx == 20 || idx == 23 || idx == 26 {
                    Text(
                        content: tr! { "zh-Hans" => "内旋", "zh-Hant" => "內旋", "en" => "Inward Turn", "ja" => "内旋", "ko" => "내회전" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 9 || idx == 14 {
                    Text(
                        content: tr! { "zh-Hans" => "旋前", "zh-Hant" => "旋前", "en" => "Pronation", "ja" => "回内", "ko" => "회내" },
                        style: caption,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! { "zh-Hans" => "勾脚", "zh-Hant" => "勾腳", "en" => "Toes Up", "ja" => "つま先上げ", "ko" => "발끝 들기" },
                        style: caption,
                        lines: 1,
                    )
                }
                Spacer
                Text(
                    content: tr! {
                        "zh-Hans" => "{d}°",
                        "zh-Hant" => "{d}°",
                        "en" => "{d}°",
                        "ja" => "{d}°",
                        "ko" => "{d}°";
                        d: val_deg_int
                    },
                    style: code,
                    emphasis: secondary,
                )
            }

            if idx == 0 {
                Slider(id: hr_td_0, label: tr! { "zh-Hans" => "弯曲", "zh-Hant" => "彎曲", "en" => "Bend", "ja" => "曲げ", "ko" => "굽힘" }, label_hidden: true, current: val_deg, continuous: true, min: -40.0, max: 40.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 1 {
                Slider(id: hr_td_1, label: tr! { "zh-Hans" => "侧弯", "zh-Hant" => "側彎", "en" => "Side Bend", "ja" => "横曲げ", "ko" => "옆굽힘" }, label_hidden: true, current: val_deg, continuous: true, min: -25.0, max: 25.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 2 {
                Slider(id: hr_td_2, label: tr! { "zh-Hans" => "弯曲", "zh-Hant" => "彎曲", "en" => "Bend", "ja" => "曲げ", "ko" => "굽힘" }, label_hidden: true, current: val_deg, continuous: true, min: -45.0, max: 75.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 3 {
                Slider(id: hr_td_3, label: tr! { "zh-Hans" => "侧弯", "zh-Hant" => "側彎", "en" => "Side Bend", "ja" => "横曲げ", "ko" => "옆굽힘" }, label_hidden: true, current: val_deg, continuous: true, min: -40.0, max: 40.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 4 {
                Slider(id: hr_td_4, label: tr! { "zh-Hans" => "扭转", "zh-Hant" => "扭轉", "en" => "Twist", "ja" => "ひねり", "ko" => "비틀기" }, label_hidden: true, current: val_deg, continuous: true, min: -60.0, max: 60.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 5 || idx == 10 {
                Slider(id: hr_td_sh_f, label: tr! { "zh-Hans" => "前抬", "zh-Hant" => "前抬", "en" => "Raise Front", "ja" => "前に上げる", "ko" => "앞으로 들기" }, label_hidden: true, current: val_deg, continuous: true, min: -50.0, max: 180.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 6 || idx == 11 {
                Slider(id: hr_td_sh_s, label: tr! { "zh-Hans" => "侧抬", "zh-Hant" => "側抬", "en" => "Raise Side", "ja" => "横に上げる", "ko" => "옆으로 들기" }, label_hidden: true, current: val_deg, continuous: true, min: -20.0, max: 180.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 7 || idx == 12 {
                Slider(id: hr_td_sh_r, label: tr! { "zh-Hans" => "内旋", "zh-Hant" => "內旋", "en" => "Inward Turn", "ja" => "内旋", "ko" => "내회전" }, label_hidden: true, current: val_deg, continuous: true, min: -80.0, max: 80.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 8 || idx == 13 || idx == 18 || idx == 24 {
                Slider(id: hr_td_hinge, label: tr! { "zh-Hans" => "弯曲", "zh-Hant" => "彎曲", "en" => "Bend", "ja" => "曲げ", "ko" => "굽힘" }, label_hidden: true, current: val_deg, continuous: true, min: 0.0, max: 150.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 9 || idx == 14 {
                Slider(id: hr_td_pron, label: tr! { "zh-Hans" => "旋前", "zh-Hant" => "旋前", "en" => "Pronation", "ja" => "回内", "ko" => "회내" }, label_hidden: true, current: val_deg, continuous: true, min: -80.0, max: 90.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 15 || idx == 21 {
                Slider(id: hr_td_hip_f, label: tr! { "zh-Hans" => "前抬", "zh-Hant" => "前抬", "en" => "Raise Front", "ja" => "前に上げる", "ko" => "앞으로 들기" }, label_hidden: true, current: val_deg, continuous: true, min: -35.0, max: 125.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 16 || idx == 22 {
                Slider(id: hr_td_hip_s, label: tr! { "zh-Hans" => "侧抬", "zh-Hant" => "側抬", "en" => "Raise Side", "ja" => "横に上げる", "ko" => "옆으로 들기" }, label_hidden: true, current: val_deg, continuous: true, min: -30.0, max: 70.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 17 || idx == 23 {
                Slider(id: hr_td_hip_r, label: tr! { "zh-Hans" => "内旋", "zh-Hant" => "內旋", "en" => "Inward Turn", "ja" => "内旋", "ko" => "내회전" }, label_hidden: true, current: val_deg, continuous: true, min: -60.0, max: 55.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 19 || idx == 25 {
                Slider(id: hr_td_ank_d, label: tr! { "zh-Hans" => "勾脚", "zh-Hant" => "勾腳", "en" => "Toes Up", "ja" => "つま先上げ", "ko" => "발끝 들기" }, label_hidden: true, current: val_deg, continuous: true, min: -60.0, max: 35.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else {
                Slider(id: hr_td_ank_r, label: tr! { "zh-Hans" => "内旋", "zh-Hant" => "內旋", "en" => "Inward Turn", "ja" => "内旋", "ko" => "내회전" }, label_hidden: true, current: val_deg, continuous: true, min: -15.0, max: 15.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            }
        }
    }
}

/// 单颗衬衫纽扣状态芯片（扣上 = 实心高亮 `view_toggle_active`，解开 = 描边态 `sharp_micro`）。
#[component]
pub fn handref_shirt_button_chip(
    app: misarin::Client,
    btn_idx: i64,
    btn_num: i64,
    unbuttoned: bool,
) -> impl View {
    ui! {
        if unbuttoned {
            Button(
                id: hr_sb_chip_open,
                label: tr! {
                    "zh-Hans" => "{n}",
                    "zh-Hant" => "{n}",
                    "en" => "{n}",
                    "ja" => "{n}",
                    "ko" => "{n}";
                    n: btn_num
                },
                width: fill,
                variant: sharp_micro,
            ) {
                Text(
                    content: tr! {
                        "zh-Hans" => "{n}",
                        "zh-Hant" => "{n}",
                        "en" => "{n}",
                        "ja" => "{n}",
                        "ko" => "{n}";
                        n: btn_num
                    },
                    font_size: 11,
                    lines: 1,
                )
            } => app.host3d_handref_toggle_shirt_button(btn_idx)
        } else {
            Button(
                id: hr_sb_chip_closed,
                label: tr! {
                    "zh-Hans" => "{n}",
                    "zh-Hant" => "{n}",
                    "en" => "{n}",
                    "ja" => "{n}",
                    "ko" => "{n}";
                    n: btn_num
                },
                width: fill,
                variant: view_toggle_active,
            ) {
                Text(
                    content: tr! {
                        "zh-Hans" => "{n}",
                        "zh-Hant" => "{n}",
                        "en" => "{n}",
                        "ja" => "{n}",
                        "ko" => "{n}";
                        n: btn_num
                    },
                    font_size: 11,
                    lines: 1,
                )
            } => app.host3d_handref_toggle_shirt_button(btn_idx)
        }
    }
}

/// 衬衫 1–7 纽扣一排紧凑状态芯片，复用 `handref_shirt_button_chip` 内联组件。
#[component]
pub fn handref_shirt_buttons_row(app: misarin::Client, mask: i64) -> impl View {
    ui! {
        Row(gap: 4, align: center) {
            handref_shirt_button_chip(
                app: app,
                btn_idx: 0,
                btn_num: 1,
                unbuttoned: mask == 1 || mask == 3 || mask == 5 || mask == 7 || mask == 9 || mask == 11 || mask == 13 || mask == 15
                    || mask == 17 || mask == 19 || mask == 21 || mask == 23 || mask == 25 || mask == 27 || mask == 29 || mask == 31
                    || mask == 33 || mask == 35 || mask == 37 || mask == 39 || mask == 41 || mask == 43 || mask == 45 || mask == 47
                    || mask == 49 || mask == 51 || mask == 53 || mask == 55 || mask == 57 || mask == 59 || mask == 61 || mask == 63
                    || mask == 65 || mask == 67 || mask == 69 || mask == 71 || mask == 73 || mask == 75 || mask == 77 || mask == 79
                    || mask == 81 || mask == 83 || mask == 85 || mask == 87 || mask == 89 || mask == 91 || mask == 93 || mask == 95
                    || mask == 97 || mask == 99 || mask == 101 || mask == 103 || mask == 105 || mask == 107 || mask == 109 || mask == 111
                    || mask == 113 || mask == 115 || mask == 117 || mask == 119 || mask == 121 || mask == 123 || mask == 125 || mask == 127,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 1,
                btn_num: 2,
                unbuttoned: (mask >= 2 && mask < 4) || (mask >= 6 && mask < 8) || (mask >= 10 && mask < 12) || (mask >= 14 && mask < 16)
                    || (mask >= 18 && mask < 20) || (mask >= 22 && mask < 24) || (mask >= 26 && mask < 28) || (mask >= 30 && mask < 32)
                    || (mask >= 34 && mask < 36) || (mask >= 38 && mask < 40) || (mask >= 42 && mask < 44) || (mask >= 46 && mask < 48)
                    || (mask >= 50 && mask < 52) || (mask >= 54 && mask < 56) || (mask >= 58 && mask < 60) || (mask >= 62 && mask < 64)
                    || (mask >= 66 && mask < 68) || (mask >= 70 && mask < 72) || (mask >= 74 && mask < 76) || (mask >= 78 && mask < 80)
                    || (mask >= 82 && mask < 84) || (mask >= 86 && mask < 88) || (mask >= 90 && mask < 92) || (mask >= 94 && mask < 96)
                    || (mask >= 98 && mask < 100) || (mask >= 102 && mask < 104) || (mask >= 106 && mask < 108) || (mask >= 110 && mask < 112)
                    || (mask >= 114 && mask < 116) || (mask >= 118 && mask < 120) || (mask >= 122 && mask < 124) || mask >= 126,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 2,
                btn_num: 3,
                unbuttoned: (mask >= 4 && mask < 8) || (mask >= 12 && mask < 16) || (mask >= 20 && mask < 24) || (mask >= 28 && mask < 32)
                    || (mask >= 36 && mask < 40) || (mask >= 44 && mask < 48) || (mask >= 52 && mask < 56) || (mask >= 60 && mask < 64)
                    || (mask >= 68 && mask < 72) || (mask >= 76 && mask < 80) || (mask >= 84 && mask < 88) || (mask >= 92 && mask < 96)
                    || (mask >= 100 && mask < 104) || (mask >= 108 && mask < 112) || (mask >= 116 && mask < 120) || mask >= 124,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 3,
                btn_num: 4,
                unbuttoned: (mask >= 8 && mask < 16) || (mask >= 24 && mask < 32) || (mask >= 40 && mask < 48) || (mask >= 56 && mask < 64)
                    || (mask >= 72 && mask < 80) || (mask >= 88 && mask < 96) || (mask >= 104 && mask < 112) || mask >= 120,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 4,
                btn_num: 5,
                unbuttoned: (mask >= 16 && mask < 32) || (mask >= 48 && mask < 64) || (mask >= 80 && mask < 96) || mask >= 112,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 5,
                btn_num: 6,
                unbuttoned: (mask >= 32 && mask < 64) || mask >= 96,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 6,
                btn_num: 7,
                unbuttoned: mask >= 64,
            )
        }
    }
}
