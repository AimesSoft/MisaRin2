//! 3D Studio modals powered by the shared cross-platform interactive `viewport_3d_host`:
//! - `cube3d_text_modal`: Cube 3D Art Text Studio (multi-object, tabbed Geometry / Materials / Output,
//!   7 material faces + custom textures, 18 presets, custom output size, FOV 0°–120°, workspace/material JSON I/O,
//!   insert to canvas & PNG/GLB/glTF/OBJ/STL export)
//! - `bedrock_bake_modal`: Minecraft Bedrock 3D Photography Bake Studio (widescreen 1080×700 modal,
//!   500px live progressive path-traced viewport + one-click atmosphere preset strip, compact top view-mode
//!   & camera toolbar with live sample badge, 3-tab Sky/Material/Model studio console, export PNG & insert to canvas)

use crate::plugin_ui::{viewport_3d_host, viewport_3d_host_props};
use crate::state::{BedrockBakeTab, Cube3dEditorTab, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, BakeAtmosphere, BakePreset, BakeResolution, BedrockViewMode, CubeExportFormat,
    CubeMaterialMode, DialogKind,
};

/// Cube 3D Art Text Generator modal (`DialogKind::Cube3dText`).
#[component]
pub fn cube3d_text_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 920, height: 600, cover: compact) {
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

/// Minecraft Bedrock 3D Photography Bake Studio modal (`DialogKind::BedrockBake`).
/// Left: 500px live progressive ray-traced stage + one-click atmosphere preset strip;
/// Right: 3-tab studio console (Sky & Lighting / Material & Camera / Model & Export).
#[component]
pub fn bedrock_bake_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 1080, height: 700, cover: compact) {
            Stack(variant: modal_surface) {
                // Live 24h daylight cycle timer while dialog is open & animate_time is active
                Timer(
                    interval: 0.1,
                    enabled: app.active_dialog == DialogKind::BedrockBake && app.bedrock.bake.animate_time,
                ) => app.host3d_bedrock_bake_step_time(0.1)

                Column(gap: 10, padding: 14) {
                    // 1. Compact single-row top bar: title + live sample badge | view mode + reset + rerender
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "Bedrock 3D 光影烘焙",
                                "zh-Hant" => "Bedrock 3D 光影烘焙",
                                "en" => "Bedrock 3D Lighting Bake",
                                "ja" => "Bedrock 3D ライティングベイク",
                                "ko" => "Bedrock 3D 라이팅 베이크"
                            },
                            style: headline,
                            lines: 1,
                        )
                        if app.bedrock.bake.preset == BakePreset::Cycles {
                            if app.bedrock.bake.progressive_done {
                                Stack(variant: sharp_tag_success) {
                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "路径追踪 {cur} spp",
                                                "zh-Hant" => "路徑追蹤 {cur} spp",
                                                "en" => "Path Tracing {cur} spp",
                                                "ja" => "パストレ {cur} spp",
                                                "ko" => "패스 트레이싱 {cur} spp";
                                                cur: app.bedrock.bake.current_samples
                                            },
                                            style: caption2,
                                            color: status.success,
                                            lines: 1,
                                        )
                                    }
                                }
                            } else {
                                Stack(variant: sharp_tag_accent) {
                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "收敛中 {cur}/{tgt} spp",
                                                "zh-Hant" => "收斂中 {cur}/{tgt} spp",
                                                "en" => "Converging {cur}/{tgt} spp",
                                                "ja" => "収束中 {cur}/{tgt} spp",
                                                "ko" => "수렴 중 {cur}/{tgt} spp";
                                                cur: app.bedrock.bake.current_samples,
                                                tgt: app.bedrock.bake.target_samples
                                            },
                                            style: caption2,
                                            lines: 1,
                                        )
                                    }
                                }
                            }
                        } else {
                            Stack(variant: sharp_tag) {
                                Row(padding_x: 6, padding_y: 2, align: center) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "{p}",
                                            "zh-Hant" => "{p}",
                                            "en" => "{p}",
                                            "ja" => "{p}",
                                            "ko" => "{p}";
                                            p: app.bedrock.bake.preset
                                        },
                                        style: caption2,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            }
                        }
                        Spacer
                        Row(gap: 2, align: center) {
                            if app.bedrock.bake.view_mode == BedrockViewMode::Single {
                                Button(
                                    id: bk_vm_single_on,
                                    label: tr! { "zh-Hans" => "单视图", "zh-Hant" => "單檢視", "en" => "Single", "ja" => "単一", "ko" => "단일" },
                                    variant: view_toggle_active,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::Single)
                            } else {
                                Button(
                                    id: bk_vm_single_off,
                                    label: tr! { "zh-Hans" => "单视图", "zh-Hant" => "單檢視", "en" => "Single", "ja" => "単一", "ko" => "단일" },
                                    variant: sharp_btn,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::Single)
                            }

                            if app.bedrock.bake.view_mode == BedrockViewMode::Quad {
                                Button(
                                    id: bk_vm_quad_on,
                                    label: tr! { "zh-Hans" => "四视图", "zh-Hant" => "四檢視", "en" => "Quad", "ja" => "4面", "ko" => "4분할" },
                                    variant: view_toggle_active,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::Quad)
                            } else {
                                Button(
                                    id: bk_vm_quad_off,
                                    label: tr! { "zh-Hans" => "四视图", "zh-Hant" => "四檢視", "en" => "Quad", "ja" => "4面", "ko" => "4분할" },
                                    variant: sharp_btn,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::Quad)
                            }

                            if app.bedrock.bake.view_mode == BedrockViewMode::SixView {
                                Button(
                                    id: bk_vm_six_on,
                                    label: tr! { "zh-Hans" => "六视图", "zh-Hant" => "六檢視", "en" => "Six View", "ja" => "6面", "ko" => "6분할" },
                                    variant: view_toggle_active,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::SixView)
                            } else {
                                Button(
                                    id: bk_vm_six_off,
                                    label: tr! { "zh-Hans" => "六视图", "zh-Hant" => "六檢視", "en" => "Six View", "ja" => "6面", "ko" => "6분할" },
                                    variant: sharp_btn,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::SixView)
                            }
                        }
                        Button(
                            id: bk_reset_cam,
                            label: tr! { "zh-Hans" => "复位视角", "zh-Hant" => "重設視角", "en" => "Reset View", "ja" => "視点リセット", "ko" => "시점 초기화" },
                            variant: sharp_btn,
                        ) => app.host3d_viewport_reset(app.bedrock.bake.viewport_id)
                        Button(
                            id: bk_preview_btn,
                            label: tr! { "zh-Hans" => "重新渲染", "zh-Hant" => "重新算圖", "en" => "Re-render", "ja" => "再レンダリング", "ko" => "다시 렌더링" },
                            variant: sharp_btn,
                        ) => app.render_bedrock_bake_preview()
                    }
                    Divider

                    // 2. Main two-column stage + photography console
                    Row(gap: 14, align: top) {
                        // Left: immersive real-time ray-traced stage + one-click atmosphere preset strip
                        Column(gap: 8) {
                            Stack(variant: hud_panel, height: 500) {
                                viewport_3d_host(
                                    app: app,
                                    vp_id: app.bedrock.bake.viewport_id,
                                    vp_revision: app.bedrock.bake.viewport_revision,
                                    is_six_view: app.bedrock.bake.view_mode == BedrockViewMode::SixView,
                                    fallback: app.bedrock.bake.last_baked_url,
                                )
                            }

                            Row(gap: 6, align: center) {
                                if app.bedrock.bake.atmosphere == BakeAtmosphere::DawnWater {
                                    Button(
                                        id: bk_atm_dawn_on,
                                        label: tr! { "zh-Hans" => "晨曦水镜", "zh-Hant" => "晨曦水鏡", "en" => "Dawn Water", "ja" => "朝焼けの水鏡", "ko" => "새벽 물거울" },
                                        width: fill,
                                        variant: sharp_toggle_on,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::DawnWater)
                                } else {
                                    Button(
                                        id: bk_atm_dawn_off,
                                        label: tr! { "zh-Hans" => "晨曦水镜", "zh-Hant" => "晨曦水鏡", "en" => "Dawn Water", "ja" => "朝焼けの水鏡", "ko" => "새벽 물거울" },
                                        width: fill,
                                        variant: sharp_toggle_off,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::DawnWater)
                                }

                                if app.bedrock.bake.atmosphere == BakeAtmosphere::SunsetClouds {
                                    Button(
                                        id: bk_atm_sunset_on,
                                        label: tr! { "zh-Hans" => "日落火烧云", "zh-Hant" => "日落火燒雲", "en" => "Sunset Clouds", "ja" => "夕焼け雲", "ko" => "노을 구름" },
                                        width: fill,
                                        variant: sharp_toggle_on,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::SunsetClouds)
                                } else {
                                    Button(
                                        id: bk_atm_sunset_off,
                                        label: tr! { "zh-Hans" => "日落火烧云", "zh-Hant" => "日落火燒雲", "en" => "Sunset Clouds", "ja" => "夕焼け雲", "ko" => "노을 구름" },
                                        width: fill,
                                        variant: sharp_toggle_off,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::SunsetClouds)
                                }

                                if app.bedrock.bake.atmosphere == BakeAtmosphere::MoonlitNight {
                                    Button(
                                        id: bk_atm_moon_on,
                                        label: tr! { "zh-Hans" => "月夜微光", "zh-Hant" => "月夜微光", "en" => "Moonlit Night", "ja" => "月夜の微光", "ko" => "달밤의 미광" },
                                        width: fill,
                                        variant: sharp_toggle_on,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::MoonlitNight)
                                } else {
                                    Button(
                                        id: bk_atm_moon_off,
                                        label: tr! { "zh-Hans" => "月夜微光", "zh-Hant" => "月夜微光", "en" => "Moonlit Night", "ja" => "月夜の微光", "ko" => "달밤의 미광" },
                                        width: fill,
                                        variant: sharp_toggle_off,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::MoonlitNight)
                                }

                                if app.bedrock.bake.atmosphere == BakeAtmosphere::StudioFigure {
                                    Button(
                                        id: bk_atm_studio_on,
                                        label: tr! { "zh-Hans" => "手办棚拍", "zh-Hant" => "公仔棚拍", "en" => "Studio Figure", "ja" => "フィギュア撮影", "ko" => "피규어 스튜디오" },
                                        width: fill,
                                        variant: sharp_toggle_on,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::StudioFigure)
                                } else {
                                    Button(
                                        id: bk_atm_studio_off,
                                        label: tr! { "zh-Hans" => "手办棚拍", "zh-Hant" => "公仔棚拍", "en" => "Studio Figure", "ja" => "フィギュア撮影", "ko" => "피규어 스튜디오" },
                                        width: fill,
                                        variant: sharp_toggle_off,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::StudioFigure)
                                }

                                if app.bedrock.bake.atmosphere == BakeAtmosphere::TransparentCutout {
                                    Button(
                                        id: bk_atm_cutout_on,
                                        label: tr! { "zh-Hans" => "透明精修", "zh-Hant" => "透明精修", "en" => "Transparent Cutout", "ja" => "透過仕上げ", "ko" => "투명 누끼" },
                                        width: fill,
                                        variant: sharp_toggle_on,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::TransparentCutout)
                                } else {
                                    Button(
                                        id: bk_atm_cutout_off,
                                        label: tr! { "zh-Hans" => "透明精修", "zh-Hant" => "透明精修", "en" => "Transparent Cutout", "ja" => "透過仕上げ", "ko" => "투명 누끼" },
                                        width: fill,
                                        variant: sharp_toggle_off,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::TransparentCutout)
                                }
                            }
                        }

                        Divider

                        // Right: 3-tab photography studio console
                        Stack(width: 344) {
                            Column(gap: 8) {
                                Row(gap: 4, align: center) {
                                    if draft.bedrock_bake_tab == BedrockBakeTab::SkyLighting {
                                        Button(
                                            id: bk_tab_sky_on,
                                            label: tr! { "zh-Hans" => "光影与天空", "zh-Hant" => "光影與天空", "en" => "Sky & Light", "ja" => "光影・空", "ko" => "조명/하늘" },
                                            width: fill,
                                            variant: view_toggle_active,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::SkyLighting)
                                    } else {
                                        Button(
                                            id: bk_tab_sky_off,
                                            label: tr! { "zh-Hans" => "光影与天空", "zh-Hant" => "光影與天空", "en" => "Sky & Light", "ja" => "光影・空", "ko" => "조명/하늘" },
                                            width: fill,
                                            variant: sharp_btn,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::SkyLighting)
                                    }

                                    if draft.bedrock_bake_tab == BedrockBakeTab::MaterialCamera {
                                        Button(
                                            id: bk_tab_mat_on,
                                            label: tr! { "zh-Hans" => "材质与镜头", "zh-Hant" => "材質與鏡頭", "en" => "Material & Lens", "ja" => "材質・カメラ", "ko" => "재질/카메라" },
                                            width: fill,
                                            variant: view_toggle_active,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::MaterialCamera)
                                    } else {
                                        Button(
                                            id: bk_tab_mat_off,
                                            label: tr! { "zh-Hans" => "材质与镜头", "zh-Hant" => "材質與鏡頭", "en" => "Material & Lens", "ja" => "材質・カメラ", "ko" => "재질/카메라" },
                                            width: fill,
                                            variant: sharp_btn,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::MaterialCamera)
                                    }

                                    if draft.bedrock_bake_tab == BedrockBakeTab::ModelExport {
                                        Button(
                                            id: bk_tab_export_on,
                                            label: tr! { "zh-Hans" => "模型与导出", "zh-Hant" => "模型與匯出", "en" => "Model & Export", "ja" => "モデル・出力", "ko" => "모델/내보내기" },
                                            width: fill,
                                            variant: view_toggle_active,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::ModelExport)
                                    } else {
                                        Button(
                                            id: bk_tab_export_off,
                                            label: tr! { "zh-Hans" => "模型与导出", "zh-Hant" => "模型與匯出", "en" => "Model & Export", "ja" => "モデル・出力", "ko" => "모델/내보내기" },
                                            width: fill,
                                            variant: sharp_btn,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::ModelExport)
                                    }
                                }

                                Stack(height: 492) {
                                    ScrollView {
                                        Column(gap: 8) {
                                            match draft.bedrock_bake_tab {
                                                BedrockBakeTab::SkyLighting => {
                                                    Picker(
                                                        id: bk_ground_mat,
                                                        label: tr! { "zh-Hans" => "地面材质", "zh-Hant" => "地面材質", "en" => "Ground", "ja" => "地面材質", "ko" => "지면 재질" },
                                                        selected: app.bedrock.bake.ground_material,
                                                        style: menu,
                                                    ) => app.set_bedrock_bake_studio_params(
                                                        app.bedrock.bake.ground_material,
                                                        app.bedrock.bake.quality,
                                                        app.bedrock.bake.sun_azimuth_deg,
                                                        app.bedrock.bake.cloud_coverage,
                                                        app.bedrock.bake.atmosphere_density,
                                                        app.bedrock.bake.surface_roughness,
                                                        app.bedrock.bake.surface_clearcoat,
                                                        app.bedrock.bake.surface_metallic,
                                                        app.bedrock.bake.edge_bevel,
                                                        app.bedrock.bake.bloom_strength,
                                                        app.bedrock.bake.fov_deg,
                                                        app.bedrock.bake.dof_aperture,
                                                    )

                                                    Row(gap: 10, align: center) {
                                                        Switch(
                                                            id: bk_trans,
                                                            label: tr! { "zh-Hans" => "透明背景", "zh-Hant" => "透明背景", "en" => "Transparent", "ja" => "背景透過", "ko" => "투명 배경" },
                                                            checked: app.bedrock.bake.transparent_bg,
                                                            style: checkbox,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                        Switch(
                                                            id: bk_sky,
                                                            label: tr! { "zh-Hans" => "物理天空", "zh-Hant" => "物理天空", "en" => "Physical Sky", "ja" => "物理空", "ko" => "물리 하늘" },
                                                            checked: app.bedrock.bake.show_sky,
                                                            style: checkbox,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                        Switch(
                                                            id: bk_clouds,
                                                            label: tr! { "zh-Hans" => "体积云层", "zh-Hant" => "體積雲層", "en" => "Clouds", "ja" => "立体雲", "ko" => "볼륨 구름" },
                                                            checked: app.bedrock.bake.show_clouds,
                                                            style: checkbox,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                    }

                                                    Row(gap: 10, align: center) {
                                                        Switch(
                                                            id: bk_ground,
                                                            label: tr! { "zh-Hans" => "地面反射", "zh-Hant" => "地面反射", "en" => "Ground", "ja" => "地面反射", "ko" => "지면 반사" },
                                                            checked: app.bedrock.bake.show_ground,
                                                            style: checkbox,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                        Switch(
                                                            id: bk_animate_time,
                                                            label: tr! { "zh-Hans" => "昼夜循环", "zh-Hant" => "晝夜循環", "en" => "Day-Night Cycle", "ja" => "昼夜サイクル", "ko" => "주야 순환" },
                                                            checked: app.bedrock.bake.animate_time,
                                                            style: checkbox,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                    }

                                                    Divider

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "时间 (0–24h)", "zh-Hant" => "時間 (0–24h)", "en" => "Time (0–24h)", "ja" => "時刻 (0–24h)", "ko" => "시간 (0–24h)" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}h",
                                                                    "zh-Hant" => "{v}h",
                                                                    "en" => "{v}h",
                                                                    "ja" => "{v}h",
                                                                    "ko" => "{v}h";
                                                                    v: app.bedrock.bake.time_hours
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_time,
                                                            label: tr! { "zh-Hans" => "时间 (0–24h)", "zh-Hant" => "時間 (0–24h)", "en" => "Time (0–24h)", "ja" => "時刻 (0–24h)", "ko" => "시간 (0–24h)" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.time_hours,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 24.0,
                                                            step: 0.25,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "太阳方位", "zh-Hant" => "太陽方位", "en" => "Sun Azimuth", "ja" => "太陽方位", "ko" => "태양 방위각" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}°",
                                                                    "zh-Hant" => "{v}°",
                                                                    "en" => "{v}°",
                                                                    "ja" => "{v}°",
                                                                    "ko" => "{v}°";
                                                                    v: app.bedrock.bake.sun_azimuth_deg
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_sun_azimuth,
                                                            label: tr! { "zh-Hans" => "太阳方位", "zh-Hant" => "太陽方位", "en" => "Sun Azimuth", "ja" => "太陽方位", "ko" => "태양 방위각" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.sun_azimuth_deg,
                                                            continuous: true,
                                                            min: -180.0,
                                                            max: 180.0,
                                                            step: 5.0,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "云层覆盖", "zh-Hant" => "雲層覆蓋", "en" => "Cloud Coverage", "ja" => "雲量", "ko" => "구름량" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.cloud_coverage
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_cloud_cov,
                                                            label: tr! { "zh-Hans" => "云层覆盖", "zh-Hant" => "雲層覆蓋", "en" => "Cloud Coverage", "ja" => "雲量", "ko" => "구름량" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.cloud_coverage,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "空气雾感", "zh-Hant" => "空氣霧感", "en" => "Atmosphere Haze", "ja" => "大気ヘイズ", "ko" => "대기 안개" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.atmosphere_density
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_atmo_dens,
                                                            label: tr! { "zh-Hans" => "空气雾感", "zh-Hant" => "空氣霧感", "en" => "Atmosphere Haze", "ja" => "大気ヘイズ", "ko" => "대기 안개" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.atmosphere_density,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }
                                                }

                                                BedrockBakeTab::MaterialCamera => {
                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "表面粗糙度", "zh-Hant" => "表面粗糙度", "en" => "Roughness", "ja" => "表面粗さ", "ko" => "표면 거칠기" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.surface_roughness
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_roughness,
                                                            label: tr! { "zh-Hans" => "表面粗糙度", "zh-Hant" => "表面粗糙度", "en" => "Roughness", "ja" => "表面粗さ", "ko" => "표면 거칠기" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.surface_roughness,
                                                            continuous: true,
                                                            min: 0.05,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "手办清漆光泽", "zh-Hant" => "公仔清漆光澤", "en" => "Clearcoat Gloss", "ja" => "クリアコート光沢", "ko" => "클리어코트 광택" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.surface_clearcoat
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_clearcoat,
                                                            label: tr! { "zh-Hans" => "手办清漆光泽", "zh-Hant" => "公仔清漆光澤", "en" => "Clearcoat Gloss", "ja" => "クリアコート光沢", "ko" => "클리어코트 광택" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.surface_clearcoat,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "金属反射", "zh-Hant" => "金屬反射", "en" => "Metallic", "ja" => "メタリック", "ko" => "금속 반사" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.surface_metallic
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_metallic,
                                                            label: tr! { "zh-Hans" => "金属反射", "zh-Hant" => "金屬反射", "en" => "Metallic", "ja" => "メタリック", "ko" => "금속 반사" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.surface_metallic,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "棱边微倒角", "zh-Hant" => "稜邊微倒角", "en" => "Edge Bevel", "ja" => "エッジベベル", "ko" => "모서리 베벨" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.edge_bevel
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_bevel,
                                                            label: tr! { "zh-Hans" => "棱边微倒角", "zh-Hant" => "稜邊微倒角", "en" => "Edge Bevel", "ja" => "エッジベベル", "ko" => "모서리 베벨" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.edge_bevel,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "高光辉光 Bloom", "zh-Hant" => "高光輝光 Bloom", "en" => "Bloom", "ja" => "ブルーム", "ko" => "블룸" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.bloom_strength
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_bloom,
                                                            label: tr! { "zh-Hans" => "高光辉光 Bloom", "zh-Hant" => "高光輝光 Bloom", "en" => "Bloom", "ja" => "ブルーム", "ko" => "블룸" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.bloom_strength,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Divider

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "镜头焦段 FOV", "zh-Hant" => "鏡頭焦段 FOV", "en" => "Lens FOV", "ja" => "画角 FOV", "ko" => "렌즈 화각 FOV" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}°",
                                                                    "zh-Hant" => "{v}°",
                                                                    "en" => "{v}°",
                                                                    "ja" => "{v}°",
                                                                    "ko" => "{v}°";
                                                                    v: app.bedrock.bake.fov_deg
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_fov,
                                                            label: tr! { "zh-Hans" => "镜头焦段 FOV", "zh-Hant" => "鏡頭焦段 FOV", "en" => "Lens FOV", "ja" => "画角 FOV", "ko" => "렌즈 화각 FOV" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.fov_deg,
                                                            continuous: true,
                                                            min: 18.0,
                                                            max: 75.0,
                                                            step: 1.0,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "景深虚化 DoF", "zh-Hant" => "景深虛化 DoF", "en" => "Depth of Field", "ja" => "被写界深度 DoF", "ko" => "피사계 심도 DoF" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.dof_aperture
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_dof,
                                                            label: tr! { "zh-Hans" => "景深虚化 DoF", "zh-Hant" => "景深虛化 DoF", "en" => "Depth of Field", "ja" => "被写界深度 DoF", "ko" => "피사계 심도 DoF" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.dof_aperture,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "曝光亮度", "zh-Hant" => "曝光亮度", "en" => "Exposure", "ja" => "露出", "ko" => "노출 밝기" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.brightness
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_brightness,
                                                            label: tr! { "zh-Hans" => "曝光亮度", "zh-Hant" => "曝光亮度", "en" => "Exposure", "ja" => "露出", "ko" => "노출 밝기" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.brightness,
                                                            continuous: true,
                                                            min: 0.5,
                                                            max: 2.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "画面对比度", "zh-Hant" => "畫面對比度", "en" => "Contrast", "ja" => "コントラスト", "ko" => "대비" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.contrast
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_contrast,
                                                            label: tr! { "zh-Hans" => "画面对比度", "zh-Hant" => "畫面對比度", "en" => "Contrast", "ja" => "コントラスト", "ko" => "대비" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.contrast,
                                                            continuous: true,
                                                            min: 0.5,
                                                            max: 2.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                    }
                                                }

                                                BedrockBakeTab::ModelExport => {
                                                    Row(gap: 6, align: center) {
                                                        Picker(
                                                            id: bk_model,
                                                            label: tr! { "zh-Hans" => "模型", "zh-Hant" => "模型", "en" => "Model", "ja" => "モデル", "ko" => "모델" },
                                                            selected: app.bedrock.model_kind,
                                                            style: menu,
                                                        ) => app.select_bedrock_model(app.bedrock.model_kind)
                                                        Button(
                                                            id: bk_json,
                                                            label: tr! { "zh-Hans" => "导入 JSON…", "zh-Hant" => "匯入 JSON…", "en" => "Import JSON…", "ja" => "JSON 読込…", "ko" => "JSON 가져오기…" },
                                                            pick: draft.bedrock_json_file,
                                                            files: ".json",
                                                            variant: sharp_btn,
                                                        ) => draft.bedrock_pick_trigger.add(1)
                                                    }

                                                    Divider

                                                    Row(gap: 4, align: center) {
                                                        if app.bedrock.bake.preset == BakePreset::Cycles {
                                                            Button(
                                                                id: bk_pre_cyc_on,
                                                                label: tr! { "zh-Hans" => "路径追踪 (Cycles)", "zh-Hant" => "路徑追蹤 (Cycles)", "en" => "Cycles", "ja" => "Cycles", "ko" => "Cycles" },
                                                                width: fill,
                                                                variant: view_toggle_active,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Cycles,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        } else {
                                                            Button(
                                                                id: bk_pre_cyc_off,
                                                                label: tr! { "zh-Hans" => "路径追踪 (Cycles)", "zh-Hant" => "路徑追蹤 (Cycles)", "en" => "Cycles", "ja" => "Cycles", "ko" => "Cycles" },
                                                                width: fill,
                                                                variant: sharp_btn,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Cycles,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        }

                                                        if app.bedrock.bake.preset == BakePreset::Cinematic {
                                                            Button(
                                                                id: bk_pre_cin_on,
                                                                label: tr! { "zh-Hans" => "电影光影", "zh-Hant" => "電影光影", "en" => "Cinematic", "ja" => "シネマ", "ko" => "시네마틱" },
                                                                width: fill,
                                                                variant: view_toggle_active,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Cinematic,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        } else {
                                                            Button(
                                                                id: bk_pre_cin_off,
                                                                label: tr! { "zh-Hans" => "电影光影", "zh-Hant" => "電影光影", "en" => "Cinematic", "ja" => "シネマ", "ko" => "시네마틱" },
                                                                width: fill,
                                                                variant: sharp_btn,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Cinematic,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        }

                                                        if app.bedrock.bake.preset == BakePreset::Normal {
                                                            Button(
                                                                id: bk_pre_norm_on,
                                                                label: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Standard", "ja" => "標準", "ko" => "표준" },
                                                                width: fill,
                                                                variant: view_toggle_active,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Normal,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        } else {
                                                            Button(
                                                                id: bk_pre_norm_off,
                                                                label: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Standard", "ja" => "標準", "ko" => "표준" },
                                                                width: fill,
                                                                variant: sharp_btn,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Normal,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        }
                                                    }

                                                    Picker(
                                                        id: bk_quality,
                                                        label: tr! { "zh-Hans" => "采样品质", "zh-Hant" => "取樣品質", "en" => "Quality", "ja" => "サンプル品質", "ko" => "샘플 품질" },
                                                        selected: app.bedrock.bake.quality,
                                                        style: menu,
                                                    ) => app.set_bedrock_bake_studio_params(
                                                        app.bedrock.bake.ground_material,
                                                        app.bedrock.bake.quality,
                                                        app.bedrock.bake.sun_azimuth_deg,
                                                        app.bedrock.bake.cloud_coverage,
                                                        app.bedrock.bake.atmosphere_density,
                                                        app.bedrock.bake.surface_roughness,
                                                        app.bedrock.bake.surface_clearcoat,
                                                        app.bedrock.bake.surface_metallic,
                                                        app.bedrock.bake.edge_bevel,
                                                        app.bedrock.bake.bloom_strength,
                                                        app.bedrock.bake.fov_deg,
                                                        app.bedrock.bake.dof_aperture,
                                                    )

                                                    Picker(
                                                        id: bk_res,
                                                        label: tr! { "zh-Hans" => "输出分辨率", "zh-Hant" => "輸出解析度", "en" => "Resolution", "ja" => "出力解像度", "ko" => "출력 해상도" },
                                                        selected: app.bedrock.bake.resolution,
                                                        style: menu,
                                                    ) => app.set_bedrock_bake_params(
                                                        app.bedrock.bake.preset,
                                                        app.bedrock.bake.time_hours,
                                                        app.bedrock.bake.animate_time,
                                                        app.bedrock.bake.show_clouds,
                                                        app.bedrock.bake.show_sky,
                                                        app.bedrock.bake.show_ground,
                                                        app.bedrock.bake.transparent_bg,
                                                        app.bedrock.bake.brightness,
                                                        app.bedrock.bake.contrast,
                                                        app.bedrock.bake.resolution,
                                                        app.bedrock.bake.custom_width,
                                                        app.bedrock.bake.custom_height,
                                                    )

                                                    if app.bedrock.bake.resolution == BakeResolution::Custom {
                                                        Row(gap: 8, align: center) {
                                                            NumberInput(
                                                                id: bk_cw,
                                                                label: tr! { "zh-Hans" => "宽", "zh-Hant" => "寬", "en" => "Width", "ja" => "幅", "ko" => "너비" },
                                                                current: app.bedrock.bake.custom_width,
                                                                min: 64,
                                                                max: 8192,
                                                                step: 64,
                                                                precision: 0,
                                                            ) => app.set_bedrock_bake_params(
                                                                app.bedrock.bake.preset,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                            NumberInput(
                                                                id: bk_ch,
                                                                label: tr! { "zh-Hans" => "高", "zh-Hant" => "高", "en" => "Height", "ja" => "高さ", "ko" => "높이" },
                                                                current: app.bedrock.bake.custom_height,
                                                                min: 64,
                                                                max: 8192,
                                                                step: 64,
                                                                precision: 0,
                                                            ) => app.set_bedrock_bake_params(
                                                                app.bedrock.bake.preset,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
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

                    Divider
                    // 3. Compact footer: output spec summary | Close / Export PNG / Insert to Canvas Layer
                    Row(gap: 8, align: center) {
                        if app.bedrock.bake.resolution == BakeResolution::Custom {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{w}×{h} · {spp} spp",
                                    "zh-Hant" => "{w}×{h} · {spp} spp",
                                    "en" => "{w}×{h} · {spp} spp",
                                    "ja" => "{w}×{h} · {spp} spp",
                                    "ko" => "{w}×{h} · {spp} spp";
                                    w: app.bedrock.bake.custom_width,
                                    h: app.bedrock.bake.custom_height,
                                    spp: app.bedrock.bake.target_samples
                                },
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{res} · {spp} spp",
                                    "zh-Hant" => "{res} · {spp} spp",
                                    "en" => "{res} · {spp} spp",
                                    "ja" => "{res} · {spp} spp",
                                    "ko" => "{res} · {spp} spp";
                                    res: app.bedrock.bake.resolution,
                                    spp: app.bedrock.bake.target_samples
                                },
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                        Spacer
                        Button(
                            id: bk_close,
                            label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: bk_export_png,
                            label: tr! { "zh-Hans" => "导出 PNG…", "zh-Hant" => "匯出 PNG…", "en" => "Export PNG…", "ja" => "PNG 書出…", "ko" => "PNG 내보내기…" },
                            save: draft.export_bedrock_path,
                            suggested_name: tr! { "zh-Hans" => "bedrock_bake.png", "zh-Hant" => "bedrock_bake.png", "en" => "bedrock_bake.png", "ja" => "bedrock_bake.png", "ko" => "bedrock_bake.png" },
                            variant: sharp_btn,
                        ) => app.export_bedrock_bake_png(draft.export_bedrock_path)
                        Button(
                            id: bk_insert_canvas,
                            label: tr! { "zh-Hans" => "插入到画布图层", "zh-Hant" => "插入到畫布圖層", "en" => "Insert to Canvas Layer", "ja" => "キャンバスレイヤーに挿入", "ko" => "캔버스 레이어에 삽입" },
                            prominence: prominent,
                            variant: sharp_primary,
                        ) => app.host3d_bedrock_bake_insert_to_canvas()
                    }
                }
            }
        } => app.close_dialog()
    }
}
