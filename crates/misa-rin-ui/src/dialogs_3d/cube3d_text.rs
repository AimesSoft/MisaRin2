//! Cube 3D Art Text Generator modal (`DialogKind::Cube3dText`).

use crate::plugin_ui::{viewport_3d_host, viewport_3d_host_props};
use crate::state::{Cube3dEditorTab, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CubeExportFormat, CubeMaterialMode};

/// Cube 3D Art Text Generator modal (`DialogKind::Cube3dText`).
#[component]
pub fn cube3d_text_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 920, height: 600) {
            Stack(variant: modal_surface) {
                Column(gap: 10, padding: 14) {
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "3D 艺术字生成器",
                                "zh-Hant" => "3D 藝術字產生器",
                                "en" => "Cube 3D Art Text",
                                "ja" => "3D テキスト生成",
                                "ko" => "3D 아트 텍스트"
                            },
                            style: headline,
                        )
                        Spacer
                        Button(
                            id: c3d_render_top,
                            label: tr! { "zh-Hans" => "刷新预览", "zh-Hant" => "重新整理預覽", "en" => "Refresh", "ja" => "更新", "ko" => "새로고침" },
                            variant: sharp_btn,
                        ) => app.cube3d_render_preview()
                    }
                    Divider

                    Row(gap: 12, align: top) {
                        // Left column: interactive 3D viewport + compact camera strip + object list
                        Stack(width: 390) {
                            Column(gap: 8) {
                                // Compact camera controls (Reset / FOV / Zoom)
                                Row(gap: 8, align: center) {
                                    Button(
                                        id: c3d_cam_reset,
                                        label: tr! { "zh-Hans" => "重置相机", "zh-Hant" => "重設相機", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" },
                                        height: 24,
                                        variant: sharp_micro,
                                    ) => app.host3d_viewport_reset(app.cube3d.viewport_id)

                                    Row(gap: 4, align: center) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "FOV {v}°",
                                                "zh-Hant" => "FOV {v}°",
                                                "en" => "FOV {v}°",
                                                "ja" => "FOV {v}°",
                                                "ko" => "FOV {v}°";
                                                v: app.cube3d.fov_deg
                                            },
                                            style: code,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        Stack(width: 88) {
                                            Slider(
                                                id: c3d_fov,
                                                label: tr! { "zh-Hans" => "FOV (0°=正交)", "zh-Hant" => "FOV (0°=正交)", "en" => "FOV (0°=Ortho)", "ja" => "FOV (0°=正射影)", "ko" => "FOV (0°=직교)" },
                                                label_hidden: true,
                                                current: app.cube3d.fov_deg,
                                                continuous: true,
                                                min: 0.0,
                                                max: 120.0,
                                                step: 1.0,
                                            ) => app.cube3d_set_fov(app.cube3d.fov_deg)
                                        }
                                    }

                                    Spacer

                                    Row(gap: 4, align: center) {
                                        Text(
                                            content: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "ズーム", "ko" => "확대" },
                                            style: caption2,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        Stack(width: 72) {
                                            Slider(
                                                id: c3d_zoom,
                                                label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "ズーム", "ko" => "확대" },
                                                label_hidden: true,
                                                current: app.cube3d.camera_zoom,
                                                continuous: true,
                                                min: 0.3,
                                                max: 5.0,
                                                step: 0.05,
                                            ) => app.cube3d_set_camera(
                                                app.cube3d.camera_yaw_deg,
                                                app.cube3d.camera_pitch_deg,
                                                app.cube3d.camera_zoom,
                                            )
                                        }
                                    }
                                }

                                // Draggable 3D viewport
                                Stack(variant: hud_panel, height: 310) {
                                    viewport_3d_host(
                                        app: app,
                                        vp_id: app.cube3d.viewport_id,
                                        vp_revision: app.cube3d.viewport_revision,
                                        is_six_view: false,
                                        fallback: app.cube3d.preview_url,
                                    )
                                }

                                // Multi-object manager
                                Row(gap: 6, align: center) {
                                    TextInput(
                                        id: c3d_new_txt,
                                        label: tr! { "zh-Hans" => "新增文本", "zh-Hant" => "新增文字", "en" => "New Text", "ja" => "新規テキスト", "ko" => "새 텍스트" },
                                        label_hidden: true,
                                        value: draft.cube3d_new_text,
                                        prompt: tr! { "zh-Hans" => "输入新 3D 文本…", "zh-Hant" => "輸入新 3D 文字…", "en" => "Add 3D text…", "ja" => "新規テキスト…", "ko" => "새 3D 텍스트…" },
                                    ) => app.cube3d_add_object(draft.cube3d_new_text)
                                    Button(
                                        id: c3d_add_obj,
                                        label: tr! { "zh-Hans" => "添加", "zh-Hant" => "新增", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                                        variant: sharp_btn,
                                    ) => app.cube3d_add_object(draft.cube3d_new_text)
                                }

                                ScrollView {
                                    Column(gap: 3) {
                                        ForEach(items: app.cube3d.objects, key: id) |obj| {
                                            if obj.id == app.cube3d.selected_object_id {
                                                Stack(variant: layer_row_active) {
                                                    Row(gap: 6, padding_x: 8, padding_y: 4, align: center) {
                                                        Button(
                                                            id: c3d_sel_obj_on,
                                                            label: obj.content,
                                                            width: fill,
                                                            prominence: plain,
                                                            variant: layer_name_active,
                                                        ) => app.cube3d_select_object(obj.id)
                                                        IconButton(
                                                            id: c3d_del_obj_on,
                                                            icon: "assets/icons/trash.svg",
                                                            font_size: 11,
                                                            prominence: plain,
                                                            variant: sharp_tool,
                                                            label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Remove", "ja" => "削除", "ko" => "삭제" },
                                                        ) => app.cube3d_remove_object(obj.id)
                                                    }
                                                }
                                            } else {
                                                Stack(variant: layer_row) {
                                                    Row(gap: 6, padding_x: 8, padding_y: 4, align: center) {
                                                        Button(
                                                            id: c3d_sel_obj_off,
                                                            label: obj.content,
                                                            width: fill,
                                                            prominence: plain,
                                                            variant: layer_name_idle,
                                                        ) => app.cube3d_select_object(obj.id)
                                                        IconButton(
                                                            id: c3d_del_obj_off,
                                                            icon: "assets/icons/trash.svg",
                                                            font_size: 11,
                                                            prominence: plain,
                                                            variant: sharp_tool,
                                                            label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Remove", "ja" => "削除", "ko" => "삭제" },
                                                        ) => app.cube3d_remove_object(obj.id)
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        Divider

                        // Right column: clean 3-tab segmented inspector (Geometry | Material | Output)
                        Column(gap: 10) {
                            Row(gap: 4, align: center) {
                                if draft.cube3d_tab == Cube3dEditorTab::Geometry {
                                    Button(
                                        id: c3d_tab_geo_on,
                                        label: tr! { "zh-Hans" => "文本与几何", "zh-Hant" => "文字與幾何", "en" => "Text & Geometry", "ja" => "テキスト・形状", "ko" => "텍스트/지오메트리" },
                                        width: fill,
                                        variant: view_toggle_active,
                                    ) => draft.cube3d_tab.set(Cube3dEditorTab::Geometry)
                                } else {
                                    Button(
                                        id: c3d_tab_geo_off,
                                        label: tr! { "zh-Hans" => "文本与几何", "zh-Hant" => "文字與幾何", "en" => "Text & Geometry", "ja" => "テキスト・形状", "ko" => "텍스트/지오메트리" },
                                        width: fill,
                                        variant: sharp_btn,
                                    ) => draft.cube3d_tab.set(Cube3dEditorTab::Geometry)
                                }

                                if draft.cube3d_tab == Cube3dEditorTab::Material {
                                    Button(
                                        id: c3d_tab_mat_on,
                                        label: tr! { "zh-Hans" => "材质与贴图", "zh-Hant" => "材質與貼圖", "en" => "Materials", "ja" => "材質・貼図", "ko" => "재질/텍스처" },
                                        width: fill,
                                        variant: view_toggle_active,
                                    ) => draft.cube3d_tab.set(Cube3dEditorTab::Material)
                                } else {
                                    Button(
                                        id: c3d_tab_mat_off,
                                        label: tr! { "zh-Hans" => "材质与贴图", "zh-Hant" => "材質與貼圖", "en" => "Materials", "ja" => "材質・貼図", "ko" => "재질/텍스처" },
                                        width: fill,
                                        variant: sharp_btn,
                                    ) => draft.cube3d_tab.set(Cube3dEditorTab::Material)
                                }

                                if draft.cube3d_tab == Cube3dEditorTab::Output {
                                    Button(
                                        id: c3d_tab_out_on,
                                        label: tr! { "zh-Hans" => "输出与导出", "zh-Hant" => "輸出與匯出", "en" => "Output & Export", "ja" => "出力・書き出し", "ko" => "출력/내보내기" },
                                        width: fill,
                                        variant: view_toggle_active,
                                    ) => draft.cube3d_tab.set(Cube3dEditorTab::Output)
                                } else {
                                    Button(
                                        id: c3d_tab_out_off,
                                        label: tr! { "zh-Hans" => "输出与导出", "zh-Hant" => "輸出與匯出", "en" => "Output & Export", "ja" => "出力・書き出し", "ko" => "출력/내보내기" },
                                        width: fill,
                                        variant: sharp_btn,
                                    ) => draft.cube3d_tab.set(Cube3dEditorTab::Output)
                                }
                            }

                            ScrollView {
                                Column(gap: 10) {
                                    match draft.cube3d_tab {
                                        Cube3dEditorTab::Geometry => {
                                            Row(gap: 8, align: center) {
                                                TextInput(
                                                    id: c3d_obj_text,
                                                    label: tr! { "zh-Hans" => "内容", "zh-Hant" => "內容", "en" => "Text", "ja" => "文字", "ko" => "내용" },
                                                    current: app.cube3d.active_object.content,
                                                ) => app.cube3d_set_active_text_font(
                                                    app.cube3d.active_object.content,
                                                    app.cube3d.active_object.font_id,
                                                )
                                                Picker(
                                                    id: c3d_obj_font,
                                                    label: tr! { "zh-Hans" => "字体", "zh-Hant" => "字體", "en" => "Font", "ja" => "フォント", "ko" => "글꼴" },
                                                    selected: app.cube3d.active_object.font_id,
                                                    items: app.cube3d.font_items,
                                                    key: name,
                                                    item_label: name,
                                                    style: menu,
                                                ) => app.cube3d_set_active_text_font(
                                                    app.cube3d.active_object.content,
                                                    app.cube3d.active_object.font_id,
                                                )
                                            }
                                            Row(gap: 8, align: center) {
                                                NumberInput(
                                                    id: c3d_sz,
                                                    label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                                    current: app.cube3d.active_object.size,
                                                    min: 0.1,
                                                    max: 10.0,
                                                    step: 0.1,
                                                    precision: 2,
                                                ) => app.cube3d_set_active_geometry(
                                                    app.cube3d.active_object.size,
                                                    app.cube3d.active_object.depth,
                                                    app.cube3d.active_object.outline_width,
                                                    app.cube3d.active_object.letter_spacing,
                                                    app.cube3d.active_object.spacing_width,
                                                    app.cube3d.active_object.overlay,
                                                )
                                                NumberInput(
                                                    id: c3d_dep,
                                                    label: tr! { "zh-Hans" => "厚度", "zh-Hant" => "厚度", "en" => "Depth", "ja" => "厚み", "ko" => "두께" },
                                                    current: app.cube3d.active_object.depth,
                                                    min: 0.05,
                                                    max: 5.0,
                                                    step: 0.05,
                                                    precision: 2,
                                                ) => app.cube3d_set_active_geometry(
                                                    app.cube3d.active_object.size,
                                                    app.cube3d.active_object.depth,
                                                    app.cube3d.active_object.outline_width,
                                                    app.cube3d.active_object.letter_spacing,
                                                    app.cube3d.active_object.spacing_width,
                                                    app.cube3d.active_object.overlay,
                                                )
                                                NumberInput(
                                                    id: c3d_out,
                                                    label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Outline", "ja" => "輪郭", "ko" => "외곽선" },
                                                    current: app.cube3d.active_object.outline_width,
                                                    min: 0.0,
                                                    max: 1.0,
                                                    step: 0.01,
                                                    precision: 2,
                                                ) => app.cube3d_set_active_geometry(
                                                    app.cube3d.active_object.size,
                                                    app.cube3d.active_object.depth,
                                                    app.cube3d.active_object.outline_width,
                                                    app.cube3d.active_object.letter_spacing,
                                                    app.cube3d.active_object.spacing_width,
                                                    app.cube3d.active_object.overlay,
                                                )
                                            }
                                            Row(gap: 8, align: center) {
                                                NumberInput(
                                                    id: c3d_lsp,
                                                    label: tr! { "zh-Hans" => "字距", "zh-Hant" => "字距", "en" => "Spacing", "ja" => "字間", "ko" => "자간" },
                                                    current: app.cube3d.active_object.letter_spacing,
                                                    min: -0.5,
                                                    max: 2.0,
                                                    step: 0.05,
                                                    precision: 2,
                                                ) => app.cube3d_set_active_geometry(
                                                    app.cube3d.active_object.size,
                                                    app.cube3d.active_object.depth,
                                                    app.cube3d.active_object.outline_width,
                                                    app.cube3d.active_object.letter_spacing,
                                                    app.cube3d.active_object.spacing_width,
                                                    app.cube3d.active_object.overlay,
                                                )
                                                NumberInput(
                                                    id: c3d_spw,
                                                    label: tr! { "zh-Hans" => "空格宽", "zh-Hant" => "空格寬", "en" => "Space", "ja" => "空白幅", "ko" => "공백" },
                                                    current: app.cube3d.active_object.spacing_width,
                                                    min: 0.1,
                                                    max: 3.0,
                                                    step: 0.05,
                                                    precision: 2,
                                                ) => app.cube3d_set_active_geometry(
                                                    app.cube3d.active_object.size,
                                                    app.cube3d.active_object.depth,
                                                    app.cube3d.active_object.outline_width,
                                                    app.cube3d.active_object.letter_spacing,
                                                    app.cube3d.active_object.spacing_width,
                                                    app.cube3d.active_object.overlay,
                                                )
                                                Picker(
                                                    id: c3d_ov,
                                                    label: tr! { "zh-Hans" => "高光", "zh-Hant" => "高光", "en" => "Overlay", "ja" => "ハイライト", "ko" => "오버레이" },
                                                    selected: app.cube3d.active_object.overlay,
                                                    style: menu,
                                                ) => app.cube3d_set_active_geometry(
                                                    app.cube3d.active_object.size,
                                                    app.cube3d.active_object.depth,
                                                    app.cube3d.active_object.outline_width,
                                                    app.cube3d.active_object.letter_spacing,
                                                    app.cube3d.active_object.spacing_width,
                                                    app.cube3d.active_object.overlay,
                                                )
                                            }

                                            Divider

                                            Row(gap: 8, align: center) {
                                                NumberInput(
                                                    id: c3d_x,
                                                    label: tr! { "zh-Hans" => "位置 X", "zh-Hant" => "位置 X", "en" => "Pos X", "ja" => "位置 X", "ko" => "위치 X" },
                                                    current: app.cube3d.active_object.x,
                                                    min: -50.0,
                                                    max: 50.0,
                                                    step: 0.5,
                                                    precision: 2,
                                                ) => app.cube3d_set_active_transform(
                                                    app.cube3d.active_object.x,
                                                    app.cube3d.active_object.y,
                                                    app.cube3d.active_object.z,
                                                    app.cube3d.active_object.rot_x,
                                                    app.cube3d.active_object.rot_y,
                                                    app.cube3d.active_object.rot_z,
                                                )
                                                NumberInput(
                                                    id: c3d_y,
                                                    label: tr! { "zh-Hans" => "位置 Y", "zh-Hant" => "位置 Y", "en" => "Pos Y", "ja" => "位置 Y", "ko" => "위치 Y" },
                                                    current: app.cube3d.active_object.y,
                                                    min: -50.0,
                                                    max: 50.0,
                                                    step: 0.5,
                                                    precision: 2,
                                                ) => app.cube3d_set_active_transform(
                                                    app.cube3d.active_object.x,
                                                    app.cube3d.active_object.y,
                                                    app.cube3d.active_object.z,
                                                    app.cube3d.active_object.rot_x,
                                                    app.cube3d.active_object.rot_y,
                                                    app.cube3d.active_object.rot_z,
                                                )
                                                NumberInput(
                                                    id: c3d_z,
                                                    label: tr! { "zh-Hans" => "位置 Z", "zh-Hant" => "位置 Z", "en" => "Pos Z", "ja" => "位置 Z", "ko" => "위치 Z" },
                                                    current: app.cube3d.active_object.z,
                                                    min: -50.0,
                                                    max: 50.0,
                                                    step: 0.5,
                                                    precision: 2,
                                                ) => app.cube3d_set_active_transform(
                                                    app.cube3d.active_object.x,
                                                    app.cube3d.active_object.y,
                                                    app.cube3d.active_object.z,
                                                    app.cube3d.active_object.rot_x,
                                                    app.cube3d.active_object.rot_y,
                                                    app.cube3d.active_object.rot_z,
                                                )
                                            }
                                            Row(gap: 8, align: center) {
                                                NumberInput(
                                                    id: c3d_rx,
                                                    label: tr! { "zh-Hans" => "旋转 X", "zh-Hant" => "旋轉 X", "en" => "Rot X", "ja" => "回転 X", "ko" => "회전 X" },
                                                    current: app.cube3d.active_object.rot_x,
                                                    min: -180.0,
                                                    max: 180.0,
                                                    step: 5.0,
                                                    precision: 1,
                                                ) => app.cube3d_set_active_transform(
                                                    app.cube3d.active_object.x,
                                                    app.cube3d.active_object.y,
                                                    app.cube3d.active_object.z,
                                                    app.cube3d.active_object.rot_x,
                                                    app.cube3d.active_object.rot_y,
                                                    app.cube3d.active_object.rot_z,
                                                )
                                                NumberInput(
                                                    id: c3d_ry,
                                                    label: tr! { "zh-Hans" => "旋转 Y", "zh-Hant" => "旋轉 Y", "en" => "Rot Y", "ja" => "回転 Y", "ko" => "회전 Y" },
                                                    current: app.cube3d.active_object.rot_y,
                                                    min: -180.0,
                                                    max: 180.0,
                                                    step: 5.0,
                                                    precision: 1,
                                                ) => app.cube3d_set_active_transform(
                                                    app.cube3d.active_object.x,
                                                    app.cube3d.active_object.y,
                                                    app.cube3d.active_object.z,
                                                    app.cube3d.active_object.rot_x,
                                                    app.cube3d.active_object.rot_y,
                                                    app.cube3d.active_object.rot_z,
                                                )
                                                NumberInput(
                                                    id: c3d_rz,
                                                    label: tr! { "zh-Hans" => "旋转 Z", "zh-Hant" => "旋轉 Z", "en" => "Rot Z", "ja" => "回転 Z", "ko" => "회전 Z" },
                                                    current: app.cube3d.active_object.rot_z,
                                                    min: -180.0,
                                                    max: 180.0,
                                                    step: 5.0,
                                                    precision: 1,
                                                ) => app.cube3d_set_active_transform(
                                                    app.cube3d.active_object.x,
                                                    app.cube3d.active_object.y,
                                                    app.cube3d.active_object.z,
                                                    app.cube3d.active_object.rot_x,
                                                    app.cube3d.active_object.rot_y,
                                                    app.cube3d.active_object.rot_z,
                                                )
                                            }

                                            Divider

                                            Row(gap: 6, align: center) {
                                                Button(
                                                    id: c3d_ttf,
                                                    label: tr! { "zh-Hans" => "导入字体…", "zh-Hant" => "匯入字體…", "en" => "Import TTF/OTF…", "ja" => "フォント読込…", "ko" => "글꼴 가져오기…" },
                                                    pick: draft.cube3d_ttf_file,
                                                    files: ".ttf .otf",
                                                    variant: sharp_btn,
                                                ) => draft.cube3d_ttf_pick_trigger.add(1)
                                                Spacer
                                            }
                                        }

                                        Cube3dEditorTab::Material => {
                                            Row(gap: 8, align: center) {
                                                Picker(
                                                    id: c3d_face,
                                                    label: tr! { "zh-Hans" => "材质面", "zh-Hant" => "材質面", "en" => "Face", "ja" => "面", "ko" => "면" },
                                                    selected: app.cube3d.active_face,
                                                    style: menu,
                                                ) => app.cube3d_select_material_face(app.cube3d.active_face)

                                                Row(gap: 4, align: center) {
                                                    if app.cube3d.active_face_slot.mode == CubeMaterialMode::Color {
                                                        Button(
                                                            id: c3d_fm_col_on,
                                                            label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Color", "ja" => "単色", "ko" => "단색" },
                                                            variant: view_toggle_active,
                                                        ) => app.cube3d_set_active_face_material(
                                                            app.cube3d.active_face,
                                                            CubeMaterialMode::Color,
                                                            app.cube3d.active_face_slot.color_hex,
                                                            app.cube3d.active_face_slot.gradient_start_hex,
                                                            app.cube3d.active_face_slot.gradient_end_hex,
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.offset,
                                                        )
                                                    } else {
                                                        Button(
                                                            id: c3d_fm_col_off,
                                                            label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Color", "ja" => "単色", "ko" => "단색" },
                                                            variant: sharp_btn,
                                                        ) => app.cube3d_set_active_face_material(
                                                            app.cube3d.active_face,
                                                            CubeMaterialMode::Color,
                                                            app.cube3d.active_face_slot.color_hex,
                                                            app.cube3d.active_face_slot.gradient_start_hex,
                                                            app.cube3d.active_face_slot.gradient_end_hex,
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.offset,
                                                        )
                                                    }

                                                    if app.cube3d.active_face_slot.mode == CubeMaterialMode::Gradient {
                                                        Button(
                                                            id: c3d_fm_grd_on,
                                                            label: tr! { "zh-Hans" => "渐变", "zh-Hant" => "漸層", "en" => "Gradient", "ja" => "グラデ", "ko" => "그라데이션" },
                                                            variant: view_toggle_active,
                                                        ) => app.cube3d_set_active_face_material(
                                                            app.cube3d.active_face,
                                                            CubeMaterialMode::Gradient,
                                                            app.cube3d.active_face_slot.color_hex,
                                                            app.cube3d.active_face_slot.gradient_start_hex,
                                                            app.cube3d.active_face_slot.gradient_end_hex,
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.offset,
                                                        )
                                                    } else {
                                                        Button(
                                                            id: c3d_fm_grd_off,
                                                            label: tr! { "zh-Hans" => "渐变", "zh-Hant" => "漸層", "en" => "Gradient", "ja" => "グラデ", "ko" => "그라데이션" },
                                                            variant: sharp_btn,
                                                        ) => app.cube3d_set_active_face_material(
                                                            app.cube3d.active_face,
                                                            CubeMaterialMode::Gradient,
                                                            app.cube3d.active_face_slot.color_hex,
                                                            app.cube3d.active_face_slot.gradient_start_hex,
                                                            app.cube3d.active_face_slot.gradient_end_hex,
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.offset,
                                                        )
                                                    }

                                                    if app.cube3d.active_face_slot.mode == CubeMaterialMode::Texture {
                                                        Button(
                                                            id: c3d_fm_tex_on,
                                                            label: tr! { "zh-Hans" => "贴图", "zh-Hant" => "貼圖", "en" => "Texture", "ja" => "画像", "ko" => "텍스처" },
                                                            variant: view_toggle_active,
                                                        ) => app.cube3d_set_active_face_material(
                                                            app.cube3d.active_face,
                                                            CubeMaterialMode::Texture,
                                                            app.cube3d.active_face_slot.color_hex,
                                                            app.cube3d.active_face_slot.gradient_start_hex,
                                                            app.cube3d.active_face_slot.gradient_end_hex,
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.offset,
                                                        )
                                                    } else {
                                                        Button(
                                                            id: c3d_fm_tex_off,
                                                            label: tr! { "zh-Hans" => "贴图", "zh-Hant" => "貼圖", "en" => "Texture", "ja" => "画像", "ko" => "텍스처" },
                                                            variant: sharp_btn,
                                                        ) => app.cube3d_set_active_face_material(
                                                            app.cube3d.active_face,
                                                            CubeMaterialMode::Texture,
                                                            app.cube3d.active_face_slot.color_hex,
                                                            app.cube3d.active_face_slot.gradient_start_hex,
                                                            app.cube3d.active_face_slot.gradient_end_hex,
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.offset,
                                                        )
                                                    }
                                                }
                                            }

                                            match app.cube3d.active_face_slot.mode {
                                                CubeMaterialMode::Color => {
                                                    TextInput(
                                                        id: c3d_fcol,
                                                        label: tr! { "zh-Hans" => "颜色 HEX", "zh-Hant" => "顏色 HEX", "en" => "Color HEX", "ja" => "色 HEX", "ko" => "색상 HEX" },
                                                        current: app.cube3d.active_face_slot.color_hex,
                                                    ) => app.cube3d_set_active_face_material(
                                                        app.cube3d.active_face,
                                                        app.cube3d.active_face_slot.mode,
                                                        app.cube3d.active_face_slot.color_hex,
                                                        app.cube3d.active_face_slot.gradient_start_hex,
                                                        app.cube3d.active_face_slot.gradient_end_hex,
                                                        app.cube3d.active_face_slot.repeat,
                                                        app.cube3d.active_face_slot.offset,
                                                    )
                                                }
                                                CubeMaterialMode::Gradient => {
                                                    Row(gap: 8, align: center) {
                                                        TextInput(
                                                            id: c3d_gs,
                                                            label: tr! { "zh-Hans" => "起始色", "zh-Hant" => "起始色", "en" => "Start", "ja" => "開始色", "ko" => "시작색" },
                                                            current: app.cube3d.active_face_slot.gradient_start_hex,
                                                        ) => app.cube3d_set_active_face_material(
                                                            app.cube3d.active_face,
                                                            app.cube3d.active_face_slot.mode,
                                                            app.cube3d.active_face_slot.color_hex,
                                                            app.cube3d.active_face_slot.gradient_start_hex,
                                                            app.cube3d.active_face_slot.gradient_end_hex,
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.offset,
                                                        )
                                                        TextInput(
                                                            id: c3d_ge,
                                                            label: tr! { "zh-Hans" => "结束色", "zh-Hant" => "結束色", "en" => "End", "ja" => "終了色", "ko" => "끝색" },
                                                            current: app.cube3d.active_face_slot.gradient_end_hex,
                                                        ) => app.cube3d_set_active_face_material(
                                                            app.cube3d.active_face,
                                                            app.cube3d.active_face_slot.mode,
                                                            app.cube3d.active_face_slot.color_hex,
                                                            app.cube3d.active_face_slot.gradient_start_hex,
                                                            app.cube3d.active_face_slot.gradient_end_hex,
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.offset,
                                                        )
                                                    }
                                                }
                                                CubeMaterialMode::Texture => {
                                                    Row(gap: 8, align: center) {
                                                        Button(
                                                            id: c3d_pick_tex,
                                                            label: tr! { "zh-Hans" => "选择贴图…", "zh-Hant" => "選擇貼圖…", "en" => "Choose Texture…", "ja" => "テクスチャ選択…", "ko" => "텍스처 선택…" },
                                                            pick: draft.cube3d_texture_file,
                                                            files: "picture",
                                                            variant: sharp_btn,
                                                        ) => draft.cube3d_texture_pick_trigger.add(1)
                                                        if app.cube3d.active_face_slot.texture_path != "" {
                                                            Text(
                                                                content: app.cube3d.active_face_slot.texture_path,
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                    }
                                                    Row(gap: 8, align: center) {
                                                        NumberInput(
                                                            id: c3d_trep,
                                                            label: tr! { "zh-Hans" => "重复 X", "zh-Hant" => "重複 X", "en" => "Repeat X", "ja" => "反復 X", "ko" => "반복 X" },
                                                            current: app.cube3d.active_face_slot.repeat,
                                                            min: 0.005,
                                                            max: 16.0,
                                                            step: 0.05,
                                                            precision: 3,
                                                        ) => app.cube3d_set_active_face_texture_uv(
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.repeat_y,
                                                            app.cube3d.active_face_slot.offset,
                                                            app.cube3d.active_face_slot.offset_y,
                                                        )
                                                        NumberInput(
                                                            id: c3d_trep_y,
                                                            label: tr! { "zh-Hans" => "重复 Y", "zh-Hant" => "重複 Y", "en" => "Repeat Y", "ja" => "反復 Y", "ko" => "반복 Y" },
                                                            current: app.cube3d.active_face_slot.repeat_y,
                                                            min: 0.005,
                                                            max: 16.0,
                                                            step: 0.05,
                                                            precision: 3,
                                                        ) => app.cube3d_set_active_face_texture_uv(
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.repeat_y,
                                                            app.cube3d.active_face_slot.offset,
                                                            app.cube3d.active_face_slot.offset_y,
                                                        )
                                                    }
                                                    Row(gap: 8, align: center) {
                                                        NumberInput(
                                                            id: c3d_toff,
                                                            label: tr! { "zh-Hans" => "偏移 X", "zh-Hant" => "偏移 X", "en" => "Offset X", "ja" => "オフセット X", "ko" => "오프셋 X" },
                                                            current: app.cube3d.active_face_slot.offset,
                                                            min: -10.0,
                                                            max: 10.0,
                                                            step: 0.05,
                                                            precision: 2,
                                                        ) => app.cube3d_set_active_face_texture_uv(
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.repeat_y,
                                                            app.cube3d.active_face_slot.offset,
                                                            app.cube3d.active_face_slot.offset_y,
                                                        )
                                                        NumberInput(
                                                            id: c3d_toff_y,
                                                            label: tr! { "zh-Hans" => "偏移 Y", "zh-Hant" => "偏移 Y", "en" => "Offset Y", "ja" => "オフセット Y", "ko" => "오프셋 Y" },
                                                            current: app.cube3d.active_face_slot.offset_y,
                                                            min: -10.0,
                                                            max: 10.0,
                                                            step: 0.05,
                                                            precision: 2,
                                                        ) => app.cube3d_set_active_face_texture_uv(
                                                            app.cube3d.active_face_slot.repeat,
                                                            app.cube3d.active_face_slot.repeat_y,
                                                            app.cube3d.active_face_slot.offset,
                                                            app.cube3d.active_face_slot.offset_y,
                                                        )
                                                    }
                                                }
                                            }

                                            Divider

                                            // 19 Material presets
                                            Flow(gap: 4) {
                                                Button(id: mp_1, label: tr! { "zh-Hans" => "默认灰白", "zh-Hant" => "預設灰白", "en" => "Default", "ja" => "デフォルト", "ko" => "기본" }, variant: sharp_micro) => app.cube3d_apply_material_preset("default")
                                                Button(id: mp_2, label: tr! { "zh-Hans" => "红渐变", "zh-Hant" => "紅漸層", "en" => "Red", "ja" => "赤", "ko" => "레드" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_red")
                                                Button(id: mp_3, label: tr! { "zh-Hans" => "橙渐变", "zh-Hant" => "橙漸層", "en" => "Orange", "ja" => "橙", "ko" => "오렌지" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_orange")
                                                Button(id: mp_4, label: tr! { "zh-Hans" => "绿渐变", "zh-Hant" => "綠漸層", "en" => "Green", "ja" => "緑", "ko" => "그린" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_green")
                                                Button(id: mp_5, label: tr! { "zh-Hans" => "青渐变", "zh-Hant" => "青漸層", "en" => "Cyan", "ja" => "青緑", "ko" => "시안" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_cyan")
                                                Button(id: mp_6, label: tr! { "zh-Hans" => "蓝渐变", "zh-Hant" => "藍漸層", "en" => "Blue", "ja" => "青", "ko" => "블루" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_blue")
                                                Button(id: mp_7, label: tr! { "zh-Hans" => "紫渐变", "zh-Hant" => "紫漸層", "en" => "Purple", "ja" => "紫", "ko" => "퍼플" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_purple")
                                                Button(id: mp_8, label: tr! { "zh-Hans" => "粉渐变", "zh-Hant" => "粉漸層", "en" => "Pink", "ja" => "ピンク", "ko" => "핑크" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_pink")
                                                Button(id: mp_9, label: tr! { "zh-Hans" => "基岩预览", "zh-Hant" => "基岩預覽", "en" => "Bedrock", "ja" => "Bedrock", "ko" => "베드락" }, variant: sharp_micro) => app.cube3d_apply_material_preset("bedrock_preview")
                                                Button(id: mp_10, label: tr! { "zh-Hans" => "教育版", "zh-Hant" => "教育版", "en" => "Education", "ja" => "教育版", "ko" => "교육용" }, variant: sharp_micro) => app.cube3d_apply_material_preset("education")
                                                Button(id: mp_11, label: tr! { "zh-Hans" => "雪地", "zh-Hant" => "雪地", "en" => "Snow", "ja" => "雪", "ko" => "눈" }, variant: sharp_micro) => app.cube3d_apply_material_preset("snow")
                                                Button(id: mp_12, label: tr! { "zh-Hans" => "樱花", "zh-Hant" => "櫻花", "en" => "Cherry", "ja" => "桜", "ko" => "벚꽃" }, variant: sharp_micro) => app.cube3d_apply_material_preset("cherry")
                                                Button(id: mp_13, label: tr! { "zh-Hans" => "草方块", "zh-Hant" => "草方塊", "en" => "Grass", "ja" => "草", "ko" => "잔디" }, variant: sharp_micro) => app.cube3d_apply_material_preset("grass")
                                                Button(id: mp_14, label: tr! { "zh-Hans" => "大气", "zh-Hant" => "大氣", "en" => "Atmosphere", "ja" => "大気", "ko" => "대기" }, variant: sharp_micro) => app.cube3d_apply_material_preset("atmosphere")
                                                Button(id: mp_15, label: tr! { "zh-Hans" => "冬霜", "zh-Hant" => "冬霜", "en" => "Winter", "ja" => "冬", "ko" => "겨울" }, variant: sharp_micro) => app.cube3d_apply_material_preset("winter")
                                                Button(id: mp_16, label: tr! { "zh-Hans" => "水晶", "zh-Hant" => "水晶", "en" => "Crystal", "ja" => "クリスタル", "ko" => "크리스탈" }, variant: sharp_micro) => app.cube3d_apply_material_preset("crystal")
                                                Button(id: mp_17, label: tr! { "zh-Hans" => "深暗之域", "zh-Hant" => "深暗之域", "en" => "Deep Dark", "ja" => "ディープダーク", "ko" => "딥 다크" }, variant: sharp_micro) => app.cube3d_apply_material_preset("deepdark")
                                                Button(id: mp_18, label: tr! { "zh-Hans" => "裂纹石", "zh-Hant" => "裂紋石", "en" => "Cracked", "ja" => "ひび割れ", "ko" => "균열" }, variant: sharp_micro) => app.cube3d_apply_material_preset("cracked")
                                                Button(id: mp_19, label: tr! { "zh-Hans" => "金块", "zh-Hant" => "金磚", "en" => "Gold", "ja" => "金ブロック", "ko" => "금 블록" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gold")
                                            }

                                            Divider

                                            Flow(gap: 6) {
                                                Button(
                                                    id: c3d_mat_in,
                                                    label: tr! { "zh-Hans" => "导入材质 JSON…", "zh-Hant" => "匯入材質 JSON…", "en" => "Import Material…", "ja" => "マテリアル読込…", "ko" => "재질 가져오기…" },
                                                    pick: draft.cube3d_mat_json_in,
                                                    files: ".json",
                                                    variant: sharp_btn,
                                                ) => draft.cube3d_mat_pick_trigger.add(1)
                                                Button(
                                                    id: c3d_mat_out,
                                                    label: tr! { "zh-Hans" => "导出材质 JSON…", "zh-Hant" => "匯出材質 JSON…", "en" => "Export Material…", "ja" => "マテリアル書出…", "ko" => "재질 내보내기…" },
                                                    save: draft.export_cube3d_json_path,
                                                    suggested_name: tr! { "zh-Hans" => "cube3d_material.json", "zh-Hant" => "cube3d_material.json", "en" => "cube3d_material.json", "ja" => "cube3d_material.json", "ko" => "cube3d_material.json" },
                                                    variant: sharp_btn,
                                                ) => app.cube3d_export_material_json(draft.export_cube3d_json_path)
                                                Button(
                                                    id: c3d_ws_in,
                                                    label: tr! { "zh-Hans" => "导入工作区…", "zh-Hant" => "匯入工作區…", "en" => "Import Workspace…", "ja" => "ワークスペース読込…", "ko" => "작업공간 가져오기…" },
                                                    pick: draft.cube3d_json_in,
                                                    files: ".json",
                                                    variant: sharp_btn,
                                                ) => draft.cube3d_ws_pick_trigger.add(1)
                                                Button(
                                                    id: c3d_ws_out,
                                                    label: tr! { "zh-Hans" => "导出工作区…", "zh-Hant" => "匯出工作區…", "en" => "Export Workspace…", "ja" => "ワークスペース書出…", "ko" => "작업공간 내보내기…" },
                                                    save: draft.export_cube3d_json_path,
                                                    suggested_name: tr! { "zh-Hans" => "cube3d_workspace.json", "zh-Hant" => "cube3d_workspace.json", "en" => "cube3d_workspace.json", "ja" => "cube3d_workspace.json", "ko" => "cube3d_workspace.json" },
                                                    variant: sharp_btn,
                                                ) => app.cube3d_export_workspace_json(draft.export_cube3d_json_path)
                                            }
                                        }

                                        Cube3dEditorTab::Output => {
                                            Row(gap: 8, align: center) {
                                                NumberInput(
                                                    id: c3d_out_w,
                                                    label: tr! { "zh-Hans" => "宽 (px)", "zh-Hant" => "寬 (px)", "en" => "Width", "ja" => "幅", "ko" => "너비" },
                                                    current: app.cube3d.output_width,
                                                    min: 64,
                                                    max: 4096,
                                                    step: 64,
                                                    precision: 0,
                                                ) => app.cube3d_set_output_size(app.cube3d.output_width, app.cube3d.output_height)
                                                NumberInput(
                                                    id: c3d_out_h,
                                                    label: tr! { "zh-Hans" => "高 (px)", "zh-Hant" => "高 (px)", "en" => "Height", "ja" => "高さ", "ko" => "높이" },
                                                    current: app.cube3d.output_height,
                                                    min: 64,
                                                    max: 4096,
                                                    step: 64,
                                                    precision: 0,
                                                ) => app.cube3d_set_output_size(app.cube3d.output_width, app.cube3d.output_height)
                                            }
                                            Row(gap: 12, align: center) {
                                                Switch(
                                                    id: c3d_trans,
                                                    label: tr! { "zh-Hans" => "透明背景", "zh-Hant" => "透明背景", "en" => "Transparent", "ja" => "背景透過", "ko" => "투명 배경" },
                                                    checked: app.cube3d.transparent_bg,
                                                    style: checkbox,
                                                ) => app.cube3d_set_export_flags(
                                                    app.cube3d.transparent_bg,
                                                    app.cube3d.ssaa_2x,
                                                    app.cube3d.trim_transparent,
                                                )
                                                Switch(
                                                    id: c3d_ssaa,
                                                    label: tr! { "zh-Hans" => "2×2 SSAA", "zh-Hant" => "2×2 SSAA", "en" => "2×2 SSAA", "ja" => "2×2 SSAA", "ko" => "2×2 SSAA" },
                                                    checked: app.cube3d.ssaa_2x,
                                                    style: checkbox,
                                                ) => app.cube3d_set_export_flags(
                                                    app.cube3d.transparent_bg,
                                                    app.cube3d.ssaa_2x,
                                                    app.cube3d.trim_transparent,
                                                )
                                                Switch(
                                                    id: c3d_trim,
                                                    label: tr! { "zh-Hans" => "自动裁边", "zh-Hant" => "自動裁邊", "en" => "Trim Alpha", "ja" => "余白切抜", "ko" => "여백 자르기" },
                                                    checked: app.cube3d.trim_transparent,
                                                    style: checkbox,
                                                ) => app.cube3d_set_export_flags(
                                                    app.cube3d.transparent_bg,
                                                    app.cube3d.ssaa_2x,
                                                    app.cube3d.trim_transparent,
                                                )
                                            }

                                            Divider

                                            Row(gap: 4, align: center) {
                                                if app.cube3d.export_format == CubeExportFormat::Png {
                                                    Button(id: c3d_fmt_png_on, label: tr! { "zh-Hans" => "PNG", "zh-Hant" => "PNG", "en" => "PNG", "ja" => "PNG", "ko" => "PNG" }, width: fill, variant: view_toggle_active) => app.cube3d_set_export_format(CubeExportFormat::Png)
                                                } else {
                                                    Button(id: c3d_fmt_png_off, label: tr! { "zh-Hans" => "PNG", "zh-Hant" => "PNG", "en" => "PNG", "ja" => "PNG", "ko" => "PNG" }, width: fill, variant: sharp_btn) => app.cube3d_set_export_format(CubeExportFormat::Png)
                                                }
                                                if app.cube3d.export_format == CubeExportFormat::Glb {
                                                    Button(id: c3d_fmt_glb_on, label: tr! { "zh-Hans" => "GLB", "zh-Hant" => "GLB", "en" => "GLB", "ja" => "GLB", "ko" => "GLB" }, width: fill, variant: view_toggle_active) => app.cube3d_set_export_format(CubeExportFormat::Glb)
                                                } else {
                                                    Button(id: c3d_fmt_glb_off, label: tr! { "zh-Hans" => "GLB", "zh-Hant" => "GLB", "en" => "GLB", "ja" => "GLB", "ko" => "GLB" }, width: fill, variant: sharp_btn) => app.cube3d_set_export_format(CubeExportFormat::Glb)
                                                }
                                                if app.cube3d.export_format == CubeExportFormat::Gltf {
                                                    Button(id: c3d_fmt_gltf_on, label: tr! { "zh-Hans" => "glTF", "zh-Hant" => "glTF", "en" => "glTF", "ja" => "glTF", "ko" => "glTF" }, width: fill, variant: view_toggle_active) => app.cube3d_set_export_format(CubeExportFormat::Gltf)
                                                } else {
                                                    Button(id: c3d_fmt_gltf_off, label: tr! { "zh-Hans" => "glTF", "zh-Hant" => "glTF", "en" => "glTF", "ja" => "glTF", "ko" => "glTF" }, width: fill, variant: sharp_btn) => app.cube3d_set_export_format(CubeExportFormat::Gltf)
                                                }
                                                if app.cube3d.export_format == CubeExportFormat::Obj {
                                                    Button(id: c3d_fmt_obj_on, label: tr! { "zh-Hans" => "OBJ", "zh-Hant" => "OBJ", "en" => "OBJ", "ja" => "OBJ", "ko" => "OBJ" }, width: fill, variant: view_toggle_active) => app.cube3d_set_export_format(CubeExportFormat::Obj)
                                                } else {
                                                    Button(id: c3d_fmt_obj_off, label: tr! { "zh-Hans" => "OBJ", "zh-Hant" => "OBJ", "en" => "OBJ", "ja" => "OBJ", "ko" => "OBJ" }, width: fill, variant: sharp_btn) => app.cube3d_set_export_format(CubeExportFormat::Obj)
                                                }
                                                if app.cube3d.export_format == CubeExportFormat::Stl {
                                                    Button(id: c3d_fmt_stl_on, label: tr! { "zh-Hans" => "STL", "zh-Hant" => "STL", "en" => "STL", "ja" => "STL", "ko" => "STL" }, width: fill, variant: view_toggle_active) => app.cube3d_set_export_format(CubeExportFormat::Stl)
                                                } else {
                                                    Button(id: c3d_fmt_stl_off, label: tr! { "zh-Hans" => "STL", "zh-Hant" => "STL", "en" => "STL", "ja" => "STL", "ko" => "STL" }, width: fill, variant: sharp_btn) => app.cube3d_set_export_format(CubeExportFormat::Stl)
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    Divider
                    Row(gap: 8, align: center) {
                        Spacer
                        Button(
                            id: c3d_close,
                            label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()

                        match app.cube3d.export_format {
                            CubeExportFormat::Png => {
                                Button(
                                    id: c3d_export_png,
                                    label: tr! { "zh-Hans" => "导出 PNG…", "zh-Hant" => "匯出 PNG…", "en" => "Export PNG…", "ja" => "PNG 書出…", "ko" => "PNG 내보내기…" },
                                    save: draft.export_cube3d_path,
                                    suggested_name: tr! { "zh-Hans" => "cube3d_text.png", "zh-Hant" => "cube3d_text.png", "en" => "cube3d_text.png", "ja" => "cube3d_text.png", "ko" => "cube3d_text.png" },
                                    variant: sharp_btn,
                                ) => app.cube3d_export_file(CubeExportFormat::Png, draft.export_cube3d_path)
                            }
                            CubeExportFormat::Glb => {
                                Button(
                                    id: c3d_export_glb,
                                    label: tr! { "zh-Hans" => "导出 GLB…", "zh-Hant" => "匯出 GLB…", "en" => "Export GLB…", "ja" => "GLB 書出…", "ko" => "GLB 내보내기…" },
                                    save: draft.export_cube3d_path,
                                    suggested_name: tr! { "zh-Hans" => "cube3d_text.glb", "zh-Hant" => "cube3d_text.glb", "en" => "cube3d_text.glb", "ja" => "cube3d_text.glb", "ko" => "cube3d_text.glb" },
                                    variant: sharp_btn,
                                ) => app.cube3d_export_file(CubeExportFormat::Glb, draft.export_cube3d_path)
                            }
                            CubeExportFormat::Gltf => {
                                Button(
                                    id: c3d_export_gltf,
                                    label: tr! { "zh-Hans" => "导出 glTF…", "zh-Hant" => "匯出 glTF…", "en" => "Export glTF…", "ja" => "glTF 書出…", "ko" => "glTF 내보내기…" },
                                    save: draft.export_cube3d_path,
                                    suggested_name: tr! { "zh-Hans" => "cube3d_text.gltf", "zh-Hant" => "cube3d_text.gltf", "en" => "cube3d_text.gltf", "ja" => "cube3d_text.gltf", "ko" => "cube3d_text.gltf" },
                                    variant: sharp_btn,
                                ) => app.cube3d_export_file(CubeExportFormat::Gltf, draft.export_cube3d_path)
                            }
                            CubeExportFormat::Obj => {
                                Button(
                                    id: c3d_export_obj,
                                    label: tr! { "zh-Hans" => "导出 OBJ…", "zh-Hant" => "匯出 OBJ…", "en" => "Export OBJ…", "ja" => "OBJ 書出…", "ko" => "OBJ 내보내기…" },
                                    save: draft.export_cube3d_path,
                                    suggested_name: tr! { "zh-Hans" => "cube3d_text.obj", "zh-Hant" => "cube3d_text.obj", "en" => "cube3d_text.obj", "ja" => "cube3d_text.obj", "ko" => "cube3d_text.obj" },
                                    variant: sharp_btn,
                                ) => app.cube3d_export_file(CubeExportFormat::Obj, draft.export_cube3d_path)
                            }
                            CubeExportFormat::Stl => {
                                Button(
                                    id: c3d_export_stl,
                                    label: tr! { "zh-Hans" => "导出 STL…", "zh-Hant" => "匯出 STL…", "en" => "Export STL…", "ja" => "STL 書出…", "ko" => "STL 내보내기…" },
                                    save: draft.export_cube3d_path,
                                    suggested_name: tr! { "zh-Hans" => "cube3d_text.stl", "zh-Hant" => "cube3d_text.stl", "en" => "cube3d_text.stl", "ja" => "cube3d_text.stl", "ko" => "cube3d_text.stl" },
                                    variant: sharp_btn,
                                ) => app.cube3d_export_file(CubeExportFormat::Stl, draft.export_cube3d_path)
                            }
                        }

                        Button(
                            id: c3d_insert_layer,
                            label: tr! { "zh-Hans" => "插入到画布", "zh-Hant" => "插入到畫布", "en" => "Insert to Canvas", "ja" => "キャンバスへ挿入", "ko" => "캔버스에 삽입" },
                            prominence: prominent,
                            variant: sharp_primary,
                        ) => app.cube3d_insert_to_canvas_layer()
                    }
                }
            }
        } => app.close_dialog()
    }
}
