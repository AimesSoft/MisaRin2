//! Unified Brush Studio modal shell and core attribute editor.

use super::{
    brush_dynamics_editor,
    brush_dynamics_editor_props,
    brush_studio_masked_section,
    brush_studio_masked_section_props,
    brush_studio_pattern_section,
    brush_studio_pattern_section_props,
    brush_studio_preset_sidebar,
    brush_studio_preset_sidebar_props,
};
use crate::plugin_ui::*;
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

/// 7. Unified Brush Studio modal: left brush library with live stroke previews + right studio editor.
#[component]
pub fn brush_studio_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 860, height: 620) {
            Stack(variant: modal_surface) {
                Column(gap: 10, padding: 16) {
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "笔刷工作室",
                                "zh-Hant" => "筆刷工作室",
                                "en" => "Brush Studio",
                                "ja" => "ブラシスタジオ",
                                "ko" => "브러시 스튜디오"
                            },
                            style: headline,
                        )
                        Spacer
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "新建自定义笔刷",
                                "zh-Hant" => "建立自訂筆刷",
                                "en" => "New Custom Brush",
                                "ja" => "新規カスタムブラシ",
                                "ko" => "새 사용자 브러시"
                            },
                        ) {
                            Button(
                                id: bs_new,
                                label: tr! { "zh-Hans" => "新建", "zh-Hant" => "新建", "en" => "New", "ja" => "新規", "ko" => "새로 만들기" },
                                variant: sharp_btn,
                            ) => app.create_new_brush()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "导入 .mrb / .abr / .kpp / .bundle / .myb 笔刷",
                                "zh-Hant" => "匯入 .mrb / .abr / .kpp / .bundle / .myb 筆刷",
                                "en" => "Import .mrb / .abr / .kpp / .bundle / .myb Brush",
                                "ja" => ".mrb / .abr / .kpp / .bundle / .myb ブラシを読み込み",
                                "ko" => ".mrb / .abr / .kpp / .bundle / .myb 브러시 가져오기"
                            },
                        ) {
                            Button(
                                id: bs_import,
                                label: tr! { "zh-Hans" => "导入笔刷…", "zh-Hant" => "匯入筆刷…", "en" => "Import Brush…", "ja" => "ブラシ読込…", "ko" => "브러시 가져오기…" },
                                pick: draft.brush_import_file,
                                files: ".mrb .abr .kpp .bundle .myb",
                                variant: sharp_btn,
                            ) => draft.brush_import_pick_trigger.add(1)
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "导出当前笔刷为 .mrb",
                                "zh-Hant" => "匯出目前筆刷為 .mrb",
                                "en" => "Export Brush as .mrb",
                                "ja" => "選択ブラシを .mrb 書出",
                                "ko" => "브러시를 .mrb로 내보내기"
                            },
                        ) {
                            Button(
                                id: bs_export,
                                label: tr! { "zh-Hans" => "导出 .mrb…", "zh-Hant" => "匯出 .mrb…", "en" => "Export .mrb…", "ja" => ".mrb 書出…", "ko" => ".mrb 내보내기…" },
                                save: draft.export_brush_path,
                                suggested_name: tr! { "zh-Hans" => "brush.mrb", "zh-Hant" => "brush.mrb", "en" => "brush.mrb", "ja" => "brush.mrb", "ko" => "brush.mrb" },
                                variant: sharp_btn,
                            ) => app.export_brush_file(app.brush_editor_draft.id, draft.export_brush_path)
                        }
                    }
                    Divider

                    Row(gap: 12, align: top) {
                        // Left pane: preset list with live stroke previews
                        brush_studio_preset_sidebar(app: app)

                        // Right pane: live stroke preview stage + full 23-attr editor
                        Column(gap: 8) {
                            Stack(height: 108, variant: brush_preview_stage) {
                                if app.brush_editor_draft.snap_to_pixel {
                                    pixel_image_view(
                                        source: app.brush_editor_draft.preview_url,
                                        checker: false,
                                        checker_cell: 4,
                                    )
                                } else {
                                    Image(
                                        source: app.brush_editor_draft.preview_url,
                                        height: 104,
                                        fit: contain,
                                        rendering: template,
                                        label: app.brush_editor_draft.name,
                                    )
                                }
                            }

                            Row(gap: 6, align: center) {
                                Text(content: app.brush_editor_draft.name, style: headline, lines: 1)
                                if app.brush_editor_draft.is_eraser {
                                    Stack(variant: sharp_tag_warning) {
                                        Row(padding_x: 6, padding_y: 2, align: center) {
                                            Text(
                                                content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                                style: caption2,
                                                color: status.warning,
                                                lines: 1,
                                            )
                                        }
                                    }
                                } else if app.brush_editor_draft.smudge_enabled {
                                    Stack(variant: sharp_tag_accent) {
                                        Row(padding_x: 6, padding_y: 2, align: center) {
                                            Text(
                                                content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                                style: caption2,
                                                lines: 1,
                                            )
                                        }
                                    }
                                }
                                if app.brush_editor_draft.is_modified {
                                    Stack(variant: sharp_tag_accent) {
                                        Row(padding_x: 6, padding_y: 2, align: center) {
                                            Text(
                                                content: tr! { "zh-Hans" => "已修改", "zh-Hant" => "已修改", "en" => "Modified", "ja" => "変更済み", "ko" => "수정됨" },
                                                style: caption2,
                                                lines: 1,
                                            )
                                        }
                                    }
                                }
                                Spacer
                                if app.brush_editor_draft.pack_name != "" {
                                    Stack(variant: sharp_tag) {
                                        Row(padding_x: 6, padding_y: 2, align: center) {
                                            Text(
                                                content: app.brush_editor_draft.pack_name,
                                                style: caption2,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                        }
                                    }
                                }
                                if app.brush_editor_draft.is_builtin {
                                    Stack(variant: sharp_tag) {
                                        Row(padding_x: 6, padding_y: 2, align: center) {
                                            Text(
                                                content: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                                style: caption2,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                        }
                                    }
                                }
                            }

                            ScrollView {
                                Form {
                                    Section(title: tr! { "zh-Hans" => "基本信息", "zh-Hant" => "基本資訊", "en" => "Identity", "ja" => "基本情報", "ko" => "기본 정보" }) {
                                        TextInput(
                                            id: be_name,
                                            label: tr! { "zh-Hans" => "名称", "zh-Hant" => "名稱", "en" => "Name", "ja" => "名前", "ko" => "이름" },
                                            current: app.brush_editor_draft.name,
                                        ) => app.set_brush_draft_basic(
                                            app.brush_editor_draft.name,
                                            app.brush_editor_draft.shape,
                                            app.brush_editor_draft.shape_id,
                                            app.brush_editor_draft.author,
                                            app.brush_editor_draft.version,
                                            app.brush_editor_draft.spacing,
                                            app.brush_editor_draft.hardness,
                                            app.brush_editor_draft.flow,
                                            app.brush_editor_draft.scatter,
                                            app.brush_editor_draft.antialias_level,
                                        )
                                        TextInput(
                                            id: be_author,
                                            label: tr! { "zh-Hans" => "作者", "zh-Hant" => "作者", "en" => "Author", "ja" => "作者", "ko" => "작성자" },
                                            current: app.brush_editor_draft.author,
                                        ) => app.set_brush_draft_basic(
                                            app.brush_editor_draft.name,
                                            app.brush_editor_draft.shape,
                                            app.brush_editor_draft.shape_id,
                                            app.brush_editor_draft.author,
                                            app.brush_editor_draft.version,
                                            app.brush_editor_draft.spacing,
                                            app.brush_editor_draft.hardness,
                                            app.brush_editor_draft.flow,
                                            app.brush_editor_draft.scatter,
                                            app.brush_editor_draft.antialias_level,
                                        )
                                        TextInput(
                                            id: be_version,
                                            label: tr! { "zh-Hans" => "版本", "zh-Hant" => "版本", "en" => "Version", "ja" => "バージョン", "ko" => "버전" },
                                            current: app.brush_editor_draft.version,
                                        ) => app.set_brush_draft_basic(
                                            app.brush_editor_draft.name,
                                            app.brush_editor_draft.shape,
                                            app.brush_editor_draft.shape_id,
                                            app.brush_editor_draft.author,
                                            app.brush_editor_draft.version,
                                            app.brush_editor_draft.spacing,
                                            app.brush_editor_draft.hardness,
                                            app.brush_editor_draft.flow,
                                            app.brush_editor_draft.scatter,
                                            app.brush_editor_draft.antialias_level,
                                        )
                                    }

                                    Section(title: tr! { "zh-Hans" => "笔尖与图案", "zh-Hant" => "筆尖與圖案", "en" => "Tip & Pattern", "ja" => "先端とパターン", "ko" => "팁 및 패턴" }) {
                                        Row(gap: 6, align: center) {
                                            if app.brush_editor_draft.shape_id == "circle" {
                                                Button(id: be_geo_circle_on, label: tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" }, height: 24, variant: sharp_toggle_on) => app.select_brush_draft_shape("circle")
                                            } else {
                                                Button(id: be_geo_circle_off, label: tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" }, height: 24, variant: sharp_toggle_off) => app.select_brush_draft_shape("circle")
                                            }
                                            if app.brush_editor_draft.shape_id == "triangle" {
                                                Button(id: be_geo_tri_on, label: tr! { "zh-Hans" => "三角形", "zh-Hant" => "三角形", "en" => "Triangle", "ja" => "三角形", "ko" => "삼각형" }, height: 24, variant: sharp_toggle_on) => app.select_brush_draft_shape("triangle")
                                            } else {
                                                Button(id: be_geo_tri_off, label: tr! { "zh-Hans" => "三角形", "zh-Hant" => "三角形", "en" => "Triangle", "ja" => "三角形", "ko" => "삼각형" }, height: 24, variant: sharp_toggle_off) => app.select_brush_draft_shape("triangle")
                                            }
                                            if app.brush_editor_draft.shape_id == "square" {
                                                Button(id: be_geo_sq_on, label: tr! { "zh-Hans" => "方形", "zh-Hant" => "方形", "en" => "Square", "ja" => "四角形", "ko" => "사각형" }, height: 24, variant: sharp_toggle_on) => app.select_brush_draft_shape("square")
                                            } else {
                                                Button(id: be_geo_sq_off, label: tr! { "zh-Hans" => "方形", "zh-Hant" => "方形", "en" => "Square", "ja" => "四角形", "ko" => "사각형" }, height: 24, variant: sharp_toggle_off) => app.select_brush_draft_shape("square")
                                            }
                                            if app.brush_editor_draft.shape_id == "star" {
                                                Button(id: be_geo_star_on, label: tr! { "zh-Hans" => "星形", "zh-Hant" => "星形", "en" => "Star", "ja" => "星形", "ko" => "별형" }, height: 24, variant: sharp_toggle_on) => app.select_brush_draft_shape("star")
                                            } else {
                                                Button(id: be_geo_star_off, label: tr! { "zh-Hans" => "星形", "zh-Hant" => "星形", "en" => "Star", "ja" => "星形", "ko" => "별형" }, height: 24, variant: sharp_toggle_off) => app.select_brush_draft_shape("star")
                                            }
                                            Spacer
                                            Button(
                                                id: be_import_shape,
                                                label: tr! { "zh-Hans" => "导入笔尖…", "zh-Hant" => "匯入筆尖…", "en" => "Import Tip…", "ja" => "先端読込…", "ko" => "팁 가져오기…" },
                                                pick: draft.brush_shape_file,
                                                files: "picture .svg",
                                                height: 24,
                                                variant: sharp_btn,
                                            ) => draft.brush_shape_pick_trigger.add(1)
                                        }
                                        Picker(
                                            id: be_shape_id,
                                            label: tr! { "zh-Hans" => "笔尖素材", "zh-Hant" => "筆尖素材", "en" => "Tip Asset", "ja" => "先端アセット", "ko" => "팁 에셋" },
                                            selected: app.brush_editor_draft.shape_id,
                                            items: app.brush_shapes,
                                            key: id,
                                            item_label: name,
                                            style: menu,
                                        ) => app.select_brush_draft_shape(app.brush_editor_draft.shape_id)
                                        Flow(gap: 4) {
                                            ForEach(items: app.brush_shapes, key: id) |sh| {
                                                if app.brush_editor_draft.shape_id == sh.id {
                                                    Stack(variant: layer_row_active, width: 32, height: 32) {
                                                        Tooltip(
                                                            content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: sh.name },
                                                        ) {
                                                            Button(
                                                                id: be_tip_thumb_on,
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
                                                            } => app.select_brush_draft_shape(sh.id)
                                                        }
                                                    }
                                                } else {
                                                    Stack(variant: layer_row, width: 32, height: 32) {
                                                        Tooltip(
                                                            content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: sh.name },
                                                        ) {
                                                            Button(
                                                                id: be_tip_thumb_off,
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
                                                            } => app.select_brush_draft_shape(sh.id)
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }

                                    Section(title: tr! { "zh-Hans" => "笔触与手感", "zh-Hant" => "筆觸與手感", "en" => "Stroke & Feel", "ja" => "ストローク", "ko" => "획 및 감도" }) {
                                        Tooltip(
                                            content: tr! { "zh-Hans" => "笔尖间距", "zh-Hant" => "筆尖間距", "en" => "Stamp Spacing", "ja" => "ブラシ間隔", "ko" => "스탬프 간격" },
                                            detail: tr! {
                                                "zh-Hans" => "调节笔尖印章沿路径的步进比例（0.02–2.5）。",
                                                "zh-Hant" => "調節筆尖印章沿路徑的步進比例（0.02–2.5）。",
                                                "en" => "Step ratio between tip stamps along the stroke (0.02–2.5).",
                                                "ja" => "ストローク上のスタンプ間隔比率（0.02〜2.5）を調整します。",
                                                "ko" => "획을 따라 찍히는 팁 스탬프 간격 비율(0.02~2.5)입니다."
                                            },
                                        ) {
                                            Slider(
                                                id: be_spacing,
                                                label: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" },
                                                current: app.brush_editor_draft.spacing,
                                                continuous: true,
                                                min: 0.02,
                                                max: 2.5,
                                                step: 0.01,
                                            ) => app.set_brush_draft_basic(
                                                app.brush_editor_draft.name,
                                                app.brush_editor_draft.shape,
                                                app.brush_editor_draft.shape_id,
                                                app.brush_editor_draft.author,
                                                app.brush_editor_draft.version,
                                                app.brush_editor_draft.spacing,
                                                app.brush_editor_draft.hardness,
                                                app.brush_editor_draft.flow,
                                                app.brush_editor_draft.scatter,
                                                app.brush_editor_draft.antialias_level,
                                            )
                                        }
                                        Tooltip(
                                            content: tr! { "zh-Hans" => "笔尖硬度", "zh-Hant" => "筆尖硬度", "en" => "Tip Hardness", "ja" => "先端の硬さ", "ko" => "팁 경도" },
                                            detail: tr! {
                                                "zh-Hans" => "控制笔触边缘锐利度（0–1）。",
                                                "zh-Hant" => "控制筆觸邊緣銳利度（0–1）。",
                                                "en" => "Control edge falloff sharpness (0–1).",
                                                "ja" => "筆跡エッジの鮮明さ（0〜1）を調整します。",
                                                "ko" => "브러시 가장자리 선명도(0~1)를 조절합니다."
                                            },
                                        ) {
                                            Slider(
                                                id: be_hardness,
                                                label: tr! { "zh-Hans" => "硬度", "zh-Hant" => "硬度", "en" => "Hardness", "ja" => "硬さ", "ko" => "경도" },
                                                current: app.brush_editor_draft.hardness,
                                                continuous: true,
                                                min: 0,
                                                max: 1,
                                                step: 0.01,
                                            ) => app.set_brush_draft_basic(
                                                app.brush_editor_draft.name,
                                                app.brush_editor_draft.shape,
                                                app.brush_editor_draft.shape_id,
                                                app.brush_editor_draft.author,
                                                app.brush_editor_draft.version,
                                                app.brush_editor_draft.spacing,
                                                app.brush_editor_draft.hardness,
                                                app.brush_editor_draft.flow,
                                                app.brush_editor_draft.scatter,
                                                app.brush_editor_draft.antialias_level,
                                            )
                                        }
                                        Tooltip(
                                            content: tr! { "zh-Hans" => "颜料流量", "zh-Hant" => "顏料流量", "en" => "Ink Flow", "ja" => "インク流量", "ko" => "잉크 흐름" },
                                            detail: tr! {
                                                "zh-Hans" => "控制单次印章叠加的颜料浓度（0.01–1）。",
                                                "zh-Hant" => "控制單次印章疊加的顏料濃度（0.01–1）。",
                                                "en" => "Amount of pigment deposited per stamp (0.01–1).",
                                                "ja" => "1 スタンプごとの着色量（0.01〜1）を調整します。",
                                                "ko" => "스탬프당 채색 농도(0.01~1)를 조절합니다."
                                            },
                                        ) {
                                            Slider(
                                                id: be_flow,
                                                label: tr! { "zh-Hans" => "流量", "zh-Hant" => "流量", "en" => "Flow", "ja" => "流量", "ko" => "흐름" },
                                                current: app.brush_editor_draft.flow,
                                                continuous: true,
                                                min: 0.01,
                                                max: 1,
                                                step: 0.01,
                                            ) => app.set_brush_draft_basic(
                                                app.brush_editor_draft.name,
                                                app.brush_editor_draft.shape,
                                                app.brush_editor_draft.shape_id,
                                                app.brush_editor_draft.author,
                                                app.brush_editor_draft.version,
                                                app.brush_editor_draft.spacing,
                                                app.brush_editor_draft.hardness,
                                                app.brush_editor_draft.flow,
                                                app.brush_editor_draft.scatter,
                                                app.brush_editor_draft.antialias_level,
                                            )
                                        }
                                        Tooltip(
                                            content: tr! { "zh-Hans" => "笔触散布", "zh-Hant" => "筆觸散布", "en" => "Stroke Scatter", "ja" => "散布", "ko" => "브러시 분산" },
                                            detail: tr! {
                                                "zh-Hans" => "控制印章沿笔迹法线方向的随机偏移幅度。",
                                                "zh-Hant" => "控制印章沿筆跡法線方向的隨機偏移幅度。",
                                                "en" => "Randomly offset stamps perpendicular to the stroke path.",
                                                "ja" => "ストロークの垂直方向へスタンプをランダム拡散させます。",
                                                "ko" => "획의 수직 방향으로 스탬프를 무작위 분산시킵니다."
                                            },
                                        ) {
                                            Slider(
                                                id: be_scatter,
                                                label: tr! { "zh-Hans" => "散布", "zh-Hant" => "散布", "en" => "Scatter", "ja" => "散布", "ko" => "분산" },
                                                current: app.brush_editor_draft.scatter,
                                                continuous: true,
                                                min: 0,
                                                max: 1,
                                                step: 0.02,
                                            ) => app.set_brush_draft_basic(
                                                app.brush_editor_draft.name,
                                                app.brush_editor_draft.shape,
                                                app.brush_editor_draft.shape_id,
                                                app.brush_editor_draft.author,
                                                app.brush_editor_draft.version,
                                                app.brush_editor_draft.spacing,
                                                app.brush_editor_draft.hardness,
                                                app.brush_editor_draft.flow,
                                                app.brush_editor_draft.scatter,
                                                app.brush_editor_draft.antialias_level,
                                            )
                                        }
                                        Tooltip(
                                            content: tr! { "zh-Hans" => "抗锯齿等级", "zh-Hant" => "抗鋸齒等級", "en" => "Antialias Level", "ja" => "アンチエイリアス強度", "ko" => "안티앨리어싱 강도" },
                                            detail: tr! {
                                                "zh-Hans" => "0 级保留像素硬边，1–9 级逐步平滑边缘。",
                                                "zh-Hant" => "0 級保留像素硬邊，1–9 級逐步平滑邊緣。",
                                                "en" => "0 keeps crisp pixels; 1–9 progressively smooth edges.",
                                                "ja" => "0 でドット絵風の硬い線、1〜9 で滑らかになります。",
                                                "ko" => "0은 픽셀 경계 유지, 1~9는 가장자리를 부드럽게 보정합니다."
                                            },
                                        ) {
                                            Slider(
                                                id: be_aa,
                                                label: tr! { "zh-Hans" => "抗锯齿 (0–9)", "zh-Hant" => "抗鋸齒 (0–9)", "en" => "Antialias (0–9)", "ja" => "アンチエイリアス (0–9)", "ko" => "안티앨리어싱 (0–9)" },
                                                current: app.brush_editor_draft.antialias_level,
                                                continuous: true,
                                                min: 0,
                                                max: 9,
                                                step: 1,
                                            ) => app.set_brush_draft_basic(
                                                app.brush_editor_draft.name,
                                                app.brush_editor_draft.shape,
                                                app.brush_editor_draft.shape_id,
                                                app.brush_editor_draft.author,
                                                app.brush_editor_draft.version,
                                                app.brush_editor_draft.spacing,
                                                app.brush_editor_draft.hardness,
                                                app.brush_editor_draft.flow,
                                                app.brush_editor_draft.scatter,
                                                app.brush_editor_draft.antialias_level,
                                            )
                                        }
                                    }

                                    Section(title: tr! { "zh-Hans" => "旋转与笔锋", "zh-Hant" => "旋轉與筆鋒", "en" => "Rotation & Taper", "ja" => "回転と入り抜き", "ko" => "회전 및 테이퍼" }) {
                                        Switch(
                                            id: be_rand_rot,
                                            label: tr! { "zh-Hans" => "随机旋转", "zh-Hant" => "隨機旋轉", "en" => "Random Rotation", "ja" => "ランダム回転", "ko" => "랜덤 회전" },
                                            checked: app.brush_editor_draft.random_rotation,
                                        ) => app.set_brush_draft_rotation(
                                            app.brush_editor_draft.random_rotation,
                                            app.brush_editor_draft.smooth_rotation,
                                            app.brush_editor_draft.rotation_jitter,
                                            app.brush_editor_draft.snap_to_pixel,
                                        )
                                        Switch(
                                            id: be_smooth_rot,
                                            label: tr! { "zh-Hans" => "平滑跟随方向", "zh-Hant" => "平滑跟隨方向", "en" => "Smooth Rotation", "ja" => "方向追従", "ko" => "부드러운 회전" },
                                            checked: app.brush_editor_draft.smooth_rotation,
                                        ) => app.set_brush_draft_rotation(
                                            app.brush_editor_draft.random_rotation,
                                            app.brush_editor_draft.smooth_rotation,
                                            app.brush_editor_draft.rotation_jitter,
                                            app.brush_editor_draft.snap_to_pixel,
                                        )
                                        Slider(
                                            id: be_rot_jit,
                                            label: tr! { "zh-Hans" => "旋转抖动", "zh-Hant" => "旋轉抖動", "en" => "Rotation Jitter", "ja" => "回転ジッター", "ko" => "회전 지터" },
                                            current: app.brush_editor_draft.rotation_jitter,
                                            continuous: true,
                                            min: 0,
                                            max: 1,
                                            step: 0.01,
                                        ) => app.set_brush_draft_rotation(
                                            app.brush_editor_draft.random_rotation,
                                            app.brush_editor_draft.smooth_rotation,
                                            app.brush_editor_draft.rotation_jitter,
                                            app.brush_editor_draft.snap_to_pixel,
                                        )
                                        Switch(
                                            id: be_snap,
                                            label: tr! { "zh-Hans" => "对齐像素网格", "zh-Hant" => "對齊像素網格", "en" => "Snap to Pixel", "ja" => "ピクセルスナップ", "ko" => "픽셀 스냅" },
                                            checked: app.brush_editor_draft.snap_to_pixel,
                                        ) => app.set_brush_draft_rotation(
                                            app.brush_editor_draft.random_rotation,
                                            app.brush_editor_draft.smooth_rotation,
                                            app.brush_editor_draft.rotation_jitter,
                                            app.brush_editor_draft.snap_to_pixel,
                                        )
                                    }

                                    Section(title: tr! { "zh-Hans" => "笔尖光学与混合", "zh-Hant" => "筆尖光學與混合", "en" => "Tip Optics & Blending", "ja" => "ペン先とブレンド", "ko" => "브러시 팁 및 블렌딩" }) {
                                        Picker(
                                            id: be_blend_mode,
                                            label: tr! { "zh-Hans" => "笔刷混合模式", "zh-Hant" => "筆刷混合模式", "en" => "Brush Blend Mode", "ja" => "ブラシ合成モード", "ko" => "브러시 블렌드 모드" },
                                            selected: app.brush_editor_draft.blend_mode,
                                            style: menu,
                                        ) => app.set_brush_draft_blend_mode(app.brush_editor_draft.blend_mode)
                                        Switch(
                                            id: be_is_eraser,
                                            label: tr! { "zh-Hans" => "作为橡皮擦预设", "zh-Hant" => "作為橡皮擦預設", "en" => "Eraser Preset", "ja" => "消しゴムプリセット", "ko" => "지우개 프리셋" },
                                            checked: app.brush_editor_draft.is_eraser,
                                        ) => app.set_brush_draft_eraser(app.brush_editor_draft.is_eraser)
                                        Switch(
                                            id: be_auto_sp,
                                            label: tr! { "zh-Hans" => "自动间距 (Auto Spacing)", "zh-Hant" => "自動間距 (Auto Spacing)", "en" => "Auto Spacing", "ja" => "自動間隔", "ko" => "자동 간격" },
                                            checked: app.brush_editor_draft.use_auto_spacing,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        if app.brush_editor_draft.use_auto_spacing {
                                            Slider(
                                                id: be_auto_sp_c,
                                                label: tr! { "zh-Hans" => "自动间距系数", "zh-Hant" => "自動間距係數", "en" => "Auto Spacing Coeff", "ja" => "自動間隔係数", "ko" => "자동 간격 계수" },
                                                current: app.brush_editor_draft.auto_spacing_coeff,
                                                continuous: true,
                                                min: 0.1,
                                                max: 3.0,
                                                step: 0.05,
                                            ) => app.set_brush_draft_tip_optics(
                                                app.brush_editor_draft.ratio,
                                                app.brush_editor_draft.hfade,
                                                app.brush_editor_draft.vfade,
                                                app.brush_editor_draft.spikes,
                                                app.brush_editor_draft.density,
                                                app.brush_editor_draft.randomness,
                                                app.brush_editor_draft.use_auto_spacing,
                                                app.brush_editor_draft.auto_spacing_coeff,
                                                app.brush_editor_draft.isotropic_spacing,
                                                app.brush_editor_draft.paint_mode,
                                                app.brush_editor_draft.creamy_alpha_darken,
                                                app.brush_editor_draft.opacity,
                                            )
                                        }
                                        Row(gap: 6, align: center) {
                                            Button(
                                                id: be_mode_wash,
                                                label: tr! { "zh-Hans" => "冲洗 (Wash)", "zh-Hant" => "沖洗 (Wash)", "en" => "Wash", "ja" => "ウォッシュ", "ko" => "워시" },
                                                prominence: standard,
                                            ) => app.set_brush_draft_tip_optics(
                                                app.brush_editor_draft.ratio,
                                                app.brush_editor_draft.hfade,
                                                app.brush_editor_draft.vfade,
                                                app.brush_editor_draft.spikes,
                                                app.brush_editor_draft.density,
                                                app.brush_editor_draft.randomness,
                                                app.brush_editor_draft.use_auto_spacing,
                                                app.brush_editor_draft.auto_spacing_coeff,
                                                app.brush_editor_draft.isotropic_spacing,
                                                0,
                                                app.brush_editor_draft.creamy_alpha_darken,
                                                app.brush_editor_draft.opacity,
                                            )
                                            Button(
                                                id: be_mode_build,
                                                label: tr! { "zh-Hans" => "叠加 (Build Up)", "zh-Hant" => "疊加 (Build Up)", "en" => "Build Up", "ja" => "ビルドアップ", "ko" => "빌드업" },
                                                prominence: standard,
                                            ) => app.set_brush_draft_tip_optics(
                                                app.brush_editor_draft.ratio,
                                                app.brush_editor_draft.hfade,
                                                app.brush_editor_draft.vfade,
                                                app.brush_editor_draft.spikes,
                                                app.brush_editor_draft.density,
                                                app.brush_editor_draft.randomness,
                                                app.brush_editor_draft.use_auto_spacing,
                                                app.brush_editor_draft.auto_spacing_coeff,
                                                app.brush_editor_draft.isotropic_spacing,
                                                1,
                                                app.brush_editor_draft.creamy_alpha_darken,
                                                app.brush_editor_draft.opacity,
                                            )
                                        }
                                        Slider(
                                            id: be_k_opacity,
                                            label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" },
                                            current: app.brush_editor_draft.opacity,
                                            continuous: true,
                                            min: 0.01,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_ratio,
                                            label: tr! { "zh-Hans" => "宽高比 (Ratio)", "zh-Hant" => "寬高比 (Ratio)", "en" => "Aspect Ratio", "ja" => "比率", "ko" => "비율" },
                                            current: app.brush_editor_draft.ratio,
                                            continuous: true,
                                            min: 0.05,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_hfade,
                                            label: tr! { "zh-Hans" => "水平硬度", "zh-Hant" => "水平硬度", "en" => "Horizontal Fade", "ja" => "水平フェード", "ko" => "가로 페이드" },
                                            current: app.brush_editor_draft.hfade,
                                            continuous: true,
                                            min: 0.0,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_vfade,
                                            label: tr! { "zh-Hans" => "垂直硬度", "zh-Hant" => "垂直硬度", "en" => "Vertical Fade", "ja" => "垂直フェード", "ko" => "세로 페이드" },
                                            current: app.brush_editor_draft.vfade,
                                            continuous: true,
                                            min: 0.0,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_spikes,
                                            label: tr! { "zh-Hans" => "尖峰数", "zh-Hant" => "尖峰數", "en" => "Spikes", "ja" => "スパイク", "ko" => "스파이크" },
                                            current: app.brush_editor_draft.spikes,
                                            continuous: true,
                                            min: 2,
                                            max: 20,
                                            step: 1,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_density,
                                            label: tr! { "zh-Hans" => "密度", "zh-Hant" => "密度", "en" => "Density", "ja" => "密度", "ko" => "밀도" },
                                            current: app.brush_editor_draft.density,
                                            continuous: true,
                                            min: 0.05,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_rand,
                                            label: tr! { "zh-Hans" => "随机度", "zh-Hant" => "隨機度", "en" => "Randomness", "ja" => "ランダム性", "ko" => "무작위성" },
                                            current: app.brush_editor_draft.randomness,
                                            continuous: true,
                                            min: 0.0,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                    }

                                    Section(title: tr! { "zh-Hans" => "混色与涂抹 (Color Smudge)", "zh-Hant" => "混色與塗抹 (Color Smudge)", "en" => "Color Smudge", "ja" => "混色・スマッジ (Color Smudge)", "ko" => "혼색 및 문지르기 (Color Smudge)" }) {
                                        Switch(
                                            id: be_smudge_on,
                                            label: tr! { "zh-Hans" => "启用混色涂抹", "zh-Hant" => "啟用混色塗抹", "en" => "Enable Color Smudge", "ja" => "混色スマッジ有効", "ko" => "혼색 문지르기 사용" },
                                            checked: app.brush_editor_draft.smudge_enabled,
                                        ) => app.set_brush_draft_smudge(
                                            app.brush_editor_draft.smudge_enabled,
                                            app.brush_editor_draft.smudge_rate,
                                            app.brush_editor_draft.color_rate,
                                            app.brush_editor_draft.smudge_dulling,
                                            app.brush_editor_draft.smudge_overlay,
                                        )
                                        if app.brush_editor_draft.smudge_enabled {
                                            Slider(
                                                id: be_smudge_rate,
                                                label: tr! { "zh-Hans" => "涂抹强度", "zh-Hant" => "塗抹強度", "en" => "Smudge Rate", "ja" => "混色強度", "ko" => "문지르기 강도" },
                                                current: app.brush_editor_draft.smudge_rate,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_smudge(
                                                app.brush_editor_draft.smudge_enabled,
                                                app.brush_editor_draft.smudge_rate,
                                                app.brush_editor_draft.color_rate,
                                                app.brush_editor_draft.smudge_dulling,
                                                app.brush_editor_draft.smudge_overlay,
                                            )
                                            Slider(
                                                id: be_smudge_color_rate,
                                                label: tr! { "zh-Hans" => "颜料占比", "zh-Hant" => "顏料佔比", "en" => "Color Rate", "ja" => "着色率", "ko" => "안료 비율" },
                                                current: app.brush_editor_draft.color_rate,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_smudge(
                                                app.brush_editor_draft.smudge_enabled,
                                                app.brush_editor_draft.smudge_rate,
                                                app.brush_editor_draft.color_rate,
                                                app.brush_editor_draft.smudge_dulling,
                                                app.brush_editor_draft.smudge_overlay,
                                            )
                                            Switch(
                                                id: be_smudge_dulling,
                                                label: tr! { "zh-Hans" => "失色保形模式", "zh-Hant" => "失色保形模式", "en" => "Dulling Mode", "ja" => "ダリングモード", "ko" => "덜링 모드" },
                                                checked: app.brush_editor_draft.smudge_dulling,
                                            ) => app.set_brush_draft_smudge(
                                                app.brush_editor_draft.smudge_enabled,
                                                app.brush_editor_draft.smudge_rate,
                                                app.brush_editor_draft.color_rate,
                                                app.brush_editor_draft.smudge_dulling,
                                                app.brush_editor_draft.smudge_overlay,
                                            )
                                            Switch(
                                                id: be_smudge_overlay,
                                                label: tr! { "zh-Hans" => "跨图层采色", "zh-Hant" => "跨圖層採色", "en" => "Overlay Mode", "ja" => "レイヤー横断サンプリング", "ko" => "레이어 교차 샘플링" },
                                                checked: app.brush_editor_draft.smudge_overlay,
                                            ) => app.set_brush_draft_smudge(
                                                app.brush_editor_draft.smudge_enabled,
                                                app.brush_editor_draft.smudge_rate,
                                                app.brush_editor_draft.color_rate,
                                                app.brush_editor_draft.smudge_dulling,
                                                app.brush_editor_draft.smudge_overlay,
                                            )
                                        }
                                    }

                                    Section(title: tr! { "zh-Hans" => "动力学与传感器曲线", "zh-Hant" => "動力學與感測器曲線", "en" => "Dynamics & Sensor Curves", "ja" => "ダイナミクスとセンサーカーブ", "ko" => "다이나믹 및 센서 커브" }) {
                                        brush_dynamics_editor(app: app)
                                    }

                                    brush_studio_masked_section(app: app)

                                    brush_studio_pattern_section(app: app)

                                    Section(title: tr! { "zh-Hans" => "色彩抖动", "zh-Hant" => "色彩抖動", "en" => "Color Jitter", "ja" => "カラー揺らぎ", "ko" => "색상 지터" }) {
                                        Switch(
                                            id: be_cj_on,
                                            label: tr! { "zh-Hans" => "启用色彩抖动", "zh-Hant" => "啟用色彩抖動", "en" => "Enable Color Jitter", "ja" => "カラー揺らぎ有効", "ko" => "색상 지터 사용" },
                                            checked: app.brush_editor_draft.color_dynamics_enabled,
                                        ) => app.set_brush_draft_color_jitter(
                                            app.brush_editor_draft.color_dynamics_enabled,
                                            app.brush_editor_draft.hue_jitter,
                                            app.brush_editor_draft.saturation_jitter,
                                            app.brush_editor_draft.value_jitter,
                                        )
                                        if app.brush_editor_draft.color_dynamics_enabled {
                                            Slider(
                                                id: be_cj_hue,
                                                label: tr! { "zh-Hans" => "色相抖动", "zh-Hant" => "色相抖動", "en" => "Hue Jitter", "ja" => "色相揺らぎ", "ko" => "색조 지터" },
                                                current: app.brush_editor_draft.hue_jitter,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_color_jitter(
                                                app.brush_editor_draft.color_dynamics_enabled,
                                                app.brush_editor_draft.hue_jitter,
                                                app.brush_editor_draft.saturation_jitter,
                                                app.brush_editor_draft.value_jitter,
                                            )
                                            Slider(
                                                id: be_cj_sat,
                                                label: tr! { "zh-Hans" => "饱和度抖动", "zh-Hant" => "飽和度抖動", "en" => "Saturation Jitter", "ja" => "彩度揺らぎ", "ko" => "채도 지터" },
                                                current: app.brush_editor_draft.saturation_jitter,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_color_jitter(
                                                app.brush_editor_draft.color_dynamics_enabled,
                                                app.brush_editor_draft.hue_jitter,
                                                app.brush_editor_draft.saturation_jitter,
                                                app.brush_editor_draft.value_jitter,
                                            )
                                            Slider(
                                                id: be_cj_val,
                                                label: tr! { "zh-Hans" => "明度抖动", "zh-Hant" => "明度抖動", "en" => "Value Jitter", "ja" => "明度揺らぎ", "ko" => "명도 지터" },
                                                current: app.brush_editor_draft.value_jitter,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_color_jitter(
                                                app.brush_editor_draft.color_dynamics_enabled,
                                                app.brush_editor_draft.hue_jitter,
                                                app.brush_editor_draft.saturation_jitter,
                                                app.brush_editor_draft.value_jitter,
                                            )
                                        }
                                    }

                                    Section(title: tr! { "zh-Hans" => "中空描边", "zh-Hant" => "中空描邊", "en" => "Hollow Stroke", "ja" => "中抜き線", "ko" => "속빈 선" }) {
                                        Switch(
                                            id: be_hollow,
                                            label: tr! { "zh-Hans" => "启用中空", "zh-Hant" => "啟用中空", "en" => "Hollow Enabled", "ja" => "中抜き有効", "ko" => "속빈 선 사용" },
                                            checked: app.brush_editor_draft.hollow_enabled,
                                        ) => app.set_brush_draft_hollow(
                                            app.brush_editor_draft.hollow_enabled,
                                            app.brush_editor_draft.hollow_ratio,
                                            app.brush_editor_draft.hollow_erase_occluded_parts,
                                        )
                                        if app.brush_editor_draft.hollow_enabled {
                                            Slider(
                                                id: be_hollow_r,
                                                label: tr! { "zh-Hans" => "中空比例", "zh-Hant" => "中空比例", "en" => "Hollow Ratio", "ja" => "中抜き比率", "ko" => "속빈 비율" },
                                                current: app.brush_editor_draft.hollow_ratio,
                                                continuous: true,
                                                min: 0.05,
                                                max: 0.95,
                                                step: 0.01,
                                            ) => app.set_brush_draft_hollow(
                                                app.brush_editor_draft.hollow_enabled,
                                                app.brush_editor_draft.hollow_ratio,
                                                app.brush_editor_draft.hollow_erase_occluded_parts,
                                            )
                                            Tooltip(
                                                content: tr! { "zh-Hans" => "擦除重叠内部", "zh-Hant" => "擦除重疊內部", "en" => "Erase Occluded Parts", "ja" => "重なり内部を消去", "ko" => "겹친 내부 지우기" },
                                                detail: tr! {
                                                    "zh-Hans" => "开启后同图层后画的中空线条会吃掉与下方线条重合的内部，保持清晰遮挡。",
                                                    "zh-Hant" => "開啟後同圖層後畫的中空線條會吃掉與下方線條重合的內部，保持清晰遮擋。",
                                                    "en" => "Let newer hollow strokes punch through overlapping lines on the same layer.",
                                                    "ja" => "同一レイヤーで後から描いた中抜き線が下層の重なりを隠します。",
                                                    "ko" => "같은 레이어에서 나중에 그린 속빈 선이 아래 선의 겹친 내부를 지웁니다."
                                                },
                                            ) {
                                                Switch(
                                                    id: be_hollow_er,
                                                    label: tr! { "zh-Hans" => "擦除重叠内部", "zh-Hant" => "擦除重疊內部", "en" => "Erase Occluded Parts", "ja" => "重なり内部を消去", "ko" => "겹친 내부 지우기" },
                                                    checked: app.brush_editor_draft.hollow_erase_occluded_parts,
                                                ) => app.set_brush_draft_hollow(
                                                    app.brush_editor_draft.hollow_enabled,
                                                    app.brush_editor_draft.hollow_ratio,
                                                    app.brush_editor_draft.hollow_erase_occluded_parts,
                                                )
                                            }
                                        }
                                    }

                                    Section(title: tr! { "zh-Hans" => "网点纸 (Screentone)", "zh-Hant" => "網點紙 (Screentone)", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" }) {
                                        Switch(
                                            id: be_tone_on,
                                            label: tr! { "zh-Hans" => "启用网点", "zh-Hant" => "啟用網點", "en" => "Screentone Enabled", "ja" => "トーン有効", "ko" => "스크린톤 사용" },
                                            checked: app.brush_editor_draft.screentone_enabled,
                                        ) => app.set_brush_draft_screentone(
                                            app.brush_editor_draft.screentone_enabled,
                                            app.brush_editor_draft.screentone_shape,
                                            app.brush_editor_draft.screentone_spacing,
                                            app.brush_editor_draft.screentone_dot_size,
                                            app.brush_editor_draft.screentone_rotation,
                                            app.brush_editor_draft.screentone_softness,
                                        )
                                        if app.brush_editor_draft.screentone_enabled {
                                            Picker(
                                                id: be_tone_shape,
                                                label: tr! { "zh-Hans" => "网点形状", "zh-Hant" => "網點形狀", "en" => "Dot Shape", "ja" => "網点形状", "ko" => "도트 모양" },
                                                selected: app.brush_editor_draft.screentone_shape,
                                                style: segmented,
                                            ) => app.set_brush_draft_screentone(
                                                app.brush_editor_draft.screentone_enabled,
                                                app.brush_editor_draft.screentone_shape,
                                                app.brush_editor_draft.screentone_spacing,
                                                app.brush_editor_draft.screentone_dot_size,
                                                app.brush_editor_draft.screentone_rotation,
                                                app.brush_editor_draft.screentone_softness,
                                            )
                                            Tooltip(
                                                content: tr! { "zh-Hans" => "网点间距", "zh-Hant" => "網點間距", "en" => "Screentone Spacing", "ja" => "網点間隔", "ko" => "망점 간격" },
                                                detail: tr! {
                                                    "zh-Hans" => "控制相邻网点中心的像素距离（2–200 px），数值越小网屏越细腻。",
                                                    "zh-Hant" => "控制相鄰網點中心的像素距離（2–200 px），數值越小網屏越細膩。",
                                                    "en" => "Distance in pixels between halftone cells (2–200 px).",
                                                    "ja" => "隣接する網点中心の距離（2〜200 px）です。",
                                                    "ko" => "인접한 도트 중심 간 픽셀 거리(2~200 px)입니다."
                                                },
                                            ) {
                                                Slider(
                                                    id: be_tone_sp,
                                                    label: tr! { "zh-Hans" => "网点间距", "zh-Hant" => "網點間距", "en" => "Tone Spacing", "ja" => "線数間隔", "ko" => "톤 간격" },
                                                    current: app.brush_editor_draft.screentone_spacing,
                                                    continuous: true,
                                                    min: 2,
                                                    max: 200,
                                                    step: 1,
                                                ) => app.set_brush_draft_screentone(
                                                    app.brush_editor_draft.screentone_enabled,
                                                    app.brush_editor_draft.screentone_shape,
                                                    app.brush_editor_draft.screentone_spacing,
                                                    app.brush_editor_draft.screentone_dot_size,
                                                    app.brush_editor_draft.screentone_rotation,
                                                    app.brush_editor_draft.screentone_softness,
                                                )
                                            }
                                            Slider(
                                                id: be_tone_dot,
                                                label: tr! { "zh-Hans" => "网点大小", "zh-Hant" => "網點大小", "en" => "Dot Size", "ja" => "網点サイズ", "ko" => "도트 크기" },
                                                current: app.brush_editor_draft.screentone_dot_size,
                                                continuous: true,
                                                min: 0.05,
                                                max: 1,
                                                step: 0.01,
                                            ) => app.set_brush_draft_screentone(
                                                app.brush_editor_draft.screentone_enabled,
                                                app.brush_editor_draft.screentone_shape,
                                                app.brush_editor_draft.screentone_spacing,
                                                app.brush_editor_draft.screentone_dot_size,
                                                app.brush_editor_draft.screentone_rotation,
                                                app.brush_editor_draft.screentone_softness,
                                            )
                                            Tooltip(
                                                content: tr! { "zh-Hans" => "网点角度", "zh-Hant" => "網點角度", "en" => "Screentone Angle", "ja" => "網点角度", "ko" => "스크린톤 각도" },
                                                detail: tr! {
                                                    "zh-Hans" => "旋转网点排列倾角（-90°–90°），常用 45° 可减少摩尔纹。",
                                                    "zh-Hant" => "旋轉網點排列傾角（-90°–90°），常用 45° 可減少摩爾紋。",
                                                    "en" => "Rotate the halftone screen grid (-90°–90°); 45° minimizes moiré.",
                                                    "ja" => "トーン格子の回転角（-90°〜90°）です。45° が定番です。",
                                                    "ko" => "망점 격자의 회전 각도(-90°~90°)입니다."
                                                },
                                            ) {
                                                Slider(
                                                    id: be_tone_rot,
                                                    label: tr! { "zh-Hans" => "网点角度", "zh-Hant" => "網點角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" },
                                                    current: app.brush_editor_draft.screentone_rotation,
                                                    continuous: true,
                                                    min: -90,
                                                    max: 90,
                                                    step: 1,
                                                ) => app.set_brush_draft_screentone(
                                                    app.brush_editor_draft.screentone_enabled,
                                                    app.brush_editor_draft.screentone_shape,
                                                    app.brush_editor_draft.screentone_spacing,
                                                    app.brush_editor_draft.screentone_dot_size,
                                                    app.brush_editor_draft.screentone_rotation,
                                                    app.brush_editor_draft.screentone_softness,
                                                )
                                            }
                                            Slider(
                                                id: be_tone_soft,
                                                label: tr! { "zh-Hans" => "网点柔边", "zh-Hant" => "網點柔邊", "en" => "Softness", "ja" => "ぼかし", "ko" => "부드러움" },
                                                current: app.brush_editor_draft.screentone_softness,
                                                continuous: true,
                                                min: 0,
                                                max: 1,
                                                step: 0.01,
                                            ) => app.set_brush_draft_screentone(
                                                app.brush_editor_draft.screentone_enabled,
                                                app.brush_editor_draft.screentone_shape,
                                                app.brush_editor_draft.screentone_spacing,
                                                app.brush_editor_draft.screentone_dot_size,
                                                app.brush_editor_draft.screentone_rotation,
                                                app.brush_editor_draft.screentone_softness,
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }

                    Divider
                    Row(gap: 8, align: center) {
                        if app.brush_editor_draft.is_builtin {
                            Button(
                                id: bs_reset,
                                label: tr! { "zh-Hans" => "恢复默认", "zh-Hant" => "恢復預設", "en" => "Reset Default", "ja" => "初期設定に戻す", "ko" => "기본값 복원" },
                                variant: sharp_btn,
                            ) => app.reset_brush_preset(app.brush_editor_draft.id)
                        }
                        Spacer
                        Button(
                            id: bs_close,
                            label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: bs_save,
                            label: tr! { "zh-Hans" => "保存笔刷", "zh-Hant" => "儲存筆刷", "en" => "Save Brush", "ja" => "保存", "ko" => "저장" },
                            prominence: prominent,
                            variant: sharp_primary,
                        ) => app.save_brush_draft()
                    }
                }
            }
        } => app.close_dialog()
    }
}
