//! 3D Layer V2 Tab 4: Scene & LT (Body Figure Binding, GLB Attachments, One-Click LT).

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

// ============================================================================
// Tab 4: Scene & LT (Body Figure Binding + GLB Attachments + One-Click LT)
// ============================================================================

#[component]
pub fn scene3d_tab_scene(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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
