//! System Font Picker modal and Floating Palette Manager modal.

use crate::AppWindows;
use crate::palette_grid::{palette_card_grid, palette_card_grid_props};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, PaletteExportFormat};

/// 8. System Font Picker modal with real-time search, native lazy list & 3D text linkage.
#[component]
pub fn font_picker_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 520, height: 480) {
            Stack(variant: modal_surface) {
            Column(gap: 10, padding: 18) {
                Row(gap: 8, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "系统字体选择", "zh-Hant" => "系統字體選擇", "en" => "System Fonts", "ja" => "システムフォント", "ko" => "시스템 글꼴" },
                        style: headline,
                    )
                    Spacer
                    Text(
                        content: tr! {
                            "zh-Hans" => "当前字体：{f}",
                            "zh-Hant" => "目前字體：{f}",
                            "en" => "Active Font: {f}",
                            "ja" => "現在のフォント：{f}",
                            "ko" => "현재 글꼴: {f}";
                            f: app.text_tool.font_family
                        },
                        style: caption,
                        emphasis: secondary,
                        lines: 1,
                    )
                }
                Row(gap: 8, align: center) {
                    TextInput(
                        id: fp_search,
                        label: tr! { "zh-Hans" => "搜索字体", "zh-Hant" => "搜尋字體", "en" => "Search Fonts", "ja" => "フォント検索", "ko" => "글꼴 검색" },
                        label_hidden: true,
                        value: draft.font_search_query,
                        prompt: tr! { "zh-Hans" => "输入关键词筛选全部系统字体…", "zh-Hant" => "輸入關鍵字篩選全部系統字體…", "en" => "Filter all system fonts…", "ja" => "キーワードで全フォントを絞り込み…", "ko" => "키워드로 전체 글꼴 검색…" },
                    )
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "预览字号",
                            "zh-Hant" => "預覽字號",
                            "en" => "Preview Font Size",
                            "ja" => "プレビューサイズ",
                            "ko" => "미리보기 글꼴 크기"
                        },
                        detail: tr! {
                            "zh-Hans" => "调整字体列表预览显示的字号大小，便于对比字形细节。",
                            "zh-Hant" => "調整字體清單預覽顯示的字號大小，便於對比字形細節。",
                            "en" => "Adjust the preview point size in the font browser to inspect glyph shapes clearly.",
                            "ja" => "フォント一覧のプレビュー文字サイズを変更し、字形の細部を比較します。",
                            "ko" => "글꼴 목록의 미리보기 크기를 조절해 글자 모양을 자세히 비교합니다."
                        },
                    ) {
                        NumberInput(
                            id: fp_preview_sz,
                            label: tr! { "zh-Hans" => "预览字号", "zh-Hant" => "預覽字號", "en" => "Preview", "ja" => "プレビュー", "ko" => "미리보기" },
                            value: draft.font_preview_size,
                            min: 10,
                            max: 96,
                            step: 2,
                            precision: 0,
                        )
                    }
                }
                ScrollView {
                    Query(
                        id: fp_font_query,
                        query: app.search_fonts(draft.font_search_query),
                        loading: tr! { "zh-Hans" => "正在筛选字体…", "zh-Hant" => "正在篩選字體…", "en" => "Filtering fonts…", "ja" => "フォントを検索中…", "ko" => "글꼴 검색 중…" },
                        empty: tr! { "zh-Hans" => "未找到匹配的系统字体", "zh-Hant" => "找不到相符的系統字體", "en" => "No matching system fonts", "ja" => "一致するフォントがありません", "ko" => "일치하는 시스템 글꼴이 없습니다" },
                        failed: tr! { "zh-Hans" => "字体列表加载失败", "zh-Hant" => "字體清單載入失敗", "en" => "Failed to load fonts", "ja" => "フォント読み込み失敗", "ko" => "글꼴 목록 로드 실패" },
                        icon: "assets/icons/tool_text.svg",
                    ) |fonts| {
                        Column(gap: 4) {
                            ForEach(items: fonts, key: name) |font| {
                                if font.name == app.text_tool.font_family {
                                    Button(
                                        id: fp_font_active,
                                        label: font.name,
                                        width: fill,
                                        prominence: prominent,
                                        variant: sharp_primary,
                                    ) => app.set_text_tool_font(font.name)
                                } else {
                                    Button(
                                        id: fp_font_item,
                                        label: font.name,
                                        width: fill,
                                        variant: sharp_btn,
                                    ) => app.set_text_tool_font(font.name)
                                }
                            }
                        }
                    }
                }
                if draft.font_search_query == "" {
                    Text(
                        content: tr! {
                            "zh-Hans" => "默认展示前 80 项，输入关键词可实时搜索全部系统字体",
                            "zh-Hant" => "預設顯示前 80 項，輸入關鍵字可即時搜尋全部系統字體",
                            "en" => "Showing first 80 fonts; type to search all installed fonts",
                            "ja" => "先頭 80 件を表示中。入力して全システムフォントを検索",
                            "ko" => "상위 80개 글꼴 표시 중, 키워드로 전체 글꼴 검색 가능"
                        },
                        style: caption,
                        emphasis: secondary,
                        lines: 1,
                    )
                }
                Divider
                Row(gap: 8, align: center) {
                    Spacer
                    Button(id: fp_ok, label: tr! { "zh-Hans" => "完成", "zh-Hant" => "完成", "en" => "Done", "ja" => "完了", "ko" => "완료" }, prominence: prominent, variant: sharp_primary) => app.close_dialog()
                }
            }
            }
        } => app.close_dialog()
    }
}

/// 12. Floating Palette Manager modal: canvas color extraction (2–32), new/rename palette,
/// gradient palette, `.gpl`/`.ase`/`.aseprite`/`.json` import & format-accurate export,
/// and interactive dynamic swatch grids.
#[component]
pub fn palette_manager_modal(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Modal(width: 600, height: 560) {
            Stack(variant: modal_surface) {
                Column(gap: 10, padding: 18) {
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "调色盘管理", "zh-Hant" => "調色盤管理", "en" => "Palette Manager", "ja" => "パレット管理", "ko" => "팔레트 관리" },
                            style: headline,
                        )
                        Spacer
                        Button(
                            id: pm_open_float,
                            label: tr! { "zh-Hans" => "浮动调色盘", "zh-Hant" => "浮動調色盤", "en" => "Floating Palette", "ja" => "フローティングパレット", "ko" => "플로팅 팔레트" },
                            icon: "assets/icons/palette.svg",
                            variant: sharp_btn,
                        ) => windows.palette_window.open()
                    }
                    Divider

                    // Canvas extraction row: 4 / 8 / 12 / 16 / 32 presets + custom 2..=32
                    Row(gap: 6, align: center) {
                        Button(id: pm_ex_4, label: tr! { "zh-Hans" => "提色 4", "zh-Hant" => "提色 4", "en" => "Extract 4", "ja" => "4色", "ko" => "4색" }, variant: sharp_btn) => app.extract_palette_from_canvas(4)
                        Button(id: pm_ex_8, label: tr! { "zh-Hans" => "提色 8", "zh-Hant" => "提色 8", "en" => "Extract 8", "ja" => "8色", "ko" => "8색" }, variant: sharp_btn) => app.extract_palette_from_canvas(8)
                        Button(id: pm_ex_12, label: tr! { "zh-Hans" => "提色 12", "zh-Hant" => "提色 12", "en" => "Extract 12", "ja" => "12色", "ko" => "12색" }, variant: sharp_btn) => app.extract_palette_from_canvas(12)
                        Button(id: pm_ex_16, label: tr! { "zh-Hans" => "提色 16", "zh-Hant" => "提色 16", "en" => "Extract 16", "ja" => "16色", "ko" => "16색" }, variant: sharp_btn) => app.extract_palette_from_canvas(16)
                        Button(id: pm_ex_32, label: tr! { "zh-Hans" => "提色 32", "zh-Hant" => "提色 32", "en" => "Extract 32", "ja" => "32色", "ko" => "32색" }, variant: sharp_btn) => app.extract_palette_from_canvas(32)
                        Spacer
                        NumberInput(
                            id: pm_ex_custom_num,
                            label: tr! { "zh-Hans" => "色数", "zh-Hant" => "色數", "en" => "Colors", "ja" => "色数", "ko" => "색상 수" },
                            label_hidden: true,
                            current: app.color.palette_extract_count,
                            min: 2,
                            max: 32,
                            step: 1,
                            precision: 0,
                        ) => app.set_palette_extract_count(app.color.palette_extract_count)
                        Button(
                            id: pm_ex_custom_go,
                            label: tr! { "zh-Hans" => "提色", "zh-Hant" => "提色", "en" => "Extract", "ja" => "抽出", "ko" => "추출" },
                            variant: sharp_btn,
                        ) => app.extract_palette_from_canvas(app.color.palette_extract_count)
                    }

                    // Create new / Gradient / Import / Export Format row
                    Row(gap: 6, align: center) {
                        TextInput(
                            id: pm_new_name,
                            label: tr! { "zh-Hans" => "新建色板名称", "zh-Hant" => "新建色板名稱", "en" => "New Palette Name", "ja" => "新規パレット名", "ko" => "새 팔레트 이름" },
                            label_hidden: true,
                            value: draft.palette_new_name,
                            prompt: tr! { "zh-Hans" => "新色板名称…", "zh-Hant" => "新色板名稱…", "en" => "New palette name…", "ja" => "新規パレット名…", "ko" => "새 팔레트 이름…" },
                        )
                        Button(
                            id: pm_create,
                            label: tr! { "zh-Hans" => "新建", "zh-Hant" => "新建", "en" => "New", "ja" => "新規", "ko" => "신규" },
                            variant: sharp_btn,
                        ) => app.create_palette_card(draft.palette_new_name)
                        Button(
                            id: pm_grad,
                            label: tr! { "zh-Hans" => "主色渐变", "zh-Hant" => "主色漸層", "en" => "Gradient", "ja" => "グラデーション", "ko" => "그라데이션" },
                            variant: sharp_btn,
                        ) => app.generate_gradient_palette()
                        Button(
                            id: pm_import,
                            label: tr! { "zh-Hans" => "导入…", "zh-Hant" => "匯入…", "en" => "Import…", "ja" => "読込…", "ko" => "가져오기…" },
                            pick: draft.palette_import_file,
                            files: ".gpl .ase .aseprite .json",
                            variant: sharp_btn,
                        ) => draft.palette_pick_trigger.add(1)
                        Picker(
                            id: pm_exp_fmt,
                            label: tr! { "zh-Hans" => "导出格式", "zh-Hant" => "匯出格式", "en" => "Export Format", "ja" => "書き出し形式", "ko" => "내보내기 형식" },
                            value: draft.palette_export_format,
                            style: menu,
                            label_hidden: true,
                        )
                    }

                    Divider

                    // Scrollable list of palette cards with full clickable swatch grids
                    ScrollView {
                        Column(gap: 8) {
                            ForEach(items: app.color.palette_cards, key: id) |card| {
                                if card.id == app.color.active_palette_id {
                                    Stack(variant: layer_row_active) {
                                        Column(gap: 6, padding: 8) {
                                            Row(gap: 6, align: center) {
                                                Button(
                                                    id: pm_sel_active,
                                                    label: card.name,
                                                    height: 24,
                                                    variant: layer_name_active,
                                                ) {
                                                    Text(content: card.name, font_size: 11, lines: 1)
                                                } => app.select_palette_card(card.id)
                                                Text(
                                                    content: tr! { "zh-Hans" => "{n} 色", "zh-Hant" => "{n} 色", "en" => "{n}", "ja" => "{n}色", "ko" => "{n}색"; n: card.color_count },
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                                Spacer
                                                Tooltip(content: tr! { "zh-Hans" => "存入当前前景色", "zh-Hant" => "存入目前前景色", "en" => "Add Current Foreground", "ja" => "描画色を追加", "ko" => "현재 전경색 추가" }) {
                                                    IconButton(
                                                        id: pm_add_fg_active,
                                                        icon: "plus",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        variant: sharp_tool,
                                                        label: tr! { "zh-Hans" => "存入前景色", "zh-Hant" => "存入前景色", "en" => "Add Foreground", "ja" => "描画色追加", "ko" => "전경색 추가" },
                                                    ) => app.add_primary_color_to_palette(card.id)
                                                }
                                                Button(
                                                    id: pm_open_win_active,
                                                    label: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "플로팅" },
                                                    height: 24,
                                                    variant: sharp_micro,
                                                ) {
                                                    Text(
                                                        content: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "플로팅" },
                                                        font_size: 11,
                                                        lines: 1,
                                                    )
                                                } => app.open_palette_card(card.id)
                                                Tooltip(content: tr! { "zh-Hans" => "重命名", "zh-Hant" => "重新命名", "en" => "Rename", "ja" => "名前変更", "ko" => "이름 변경" }) {
                                                    IconButton(
                                                        id: pm_rename_active,
                                                        icon: "assets/icons/layer_rename.svg",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        variant: sharp_tool,
                                                        label: tr! { "zh-Hans" => "重命名", "zh-Hant" => "重新命名", "en" => "Rename", "ja" => "名前変更", "ko" => "이름 변경" },
                                                    ) => draft.palette_rename_card_id.set(card.id)
                                                }
                                                match draft.palette_export_format {
                                                    PaletteExportFormat::Gpl => {
                                                        Button(
                                                            id: pm_exp_gpl_a,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 24,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.gpl", "zh-Hant" => "palette.gpl", "en" => "palette.gpl", "ja" => "palette.gpl", "ko" => "palette.gpl" },
                                                            variant: sharp_micro,
                                                        ) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                                font_size: 11,
                                                                lines: 1,
                                                            )
                                                        } => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Ase => {
                                                        Button(
                                                            id: pm_exp_ase_a,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 24,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.ase", "zh-Hant" => "palette.ase", "en" => "palette.ase", "ja" => "palette.ase", "ko" => "palette.ase" },
                                                            variant: sharp_micro,
                                                        ) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                                font_size: 11,
                                                                lines: 1,
                                                            )
                                                        } => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Aseprite => {
                                                        Button(
                                                            id: pm_exp_aseprite_a,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 24,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.aseprite", "zh-Hant" => "palette.aseprite", "en" => "palette.aseprite", "ja" => "palette.aseprite", "ko" => "palette.aseprite" },
                                                            variant: sharp_micro,
                                                        ) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                                font_size: 11,
                                                                lines: 1,
                                                            )
                                                        } => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Json => {
                                                        Button(
                                                            id: pm_exp_json_a,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 24,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.json", "zh-Hant" => "palette.json", "en" => "palette.json", "ja" => "palette.json", "ko" => "palette.json" },
                                                            variant: sharp_micro,
                                                        ) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                                font_size: 11,
                                                                lines: 1,
                                                            )
                                                        } => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                }
                                                if !card.is_builtin {
                                                    IconButton(
                                                        id: pm_del_active,
                                                        icon: "assets/icons/trash.svg",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        variant: sharp_tool,
                                                        label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                                    ) => app.remove_palette_card(card.id)
                                                }
                                            }

                                            if draft.palette_rename_card_id == card.id {
                                                Row(gap: 6, align: center) {
                                                    TextInput(
                                                        id: pm_ren_in_a,
                                                        label: tr! { "zh-Hans" => "新名称", "zh-Hant" => "新名稱", "en" => "New Name", "ja" => "新しい名前", "ko" => "새 이름" },
                                                        label_hidden: true,
                                                        value: draft.palette_rename_text,
                                                        prompt: tr! { "zh-Hans" => "输入新名称…", "zh-Hant" => "輸入新名稱…", "en" => "Enter new name…", "ja" => "新しい名前を入力…", "ko" => "새 이름 입력…" },
                                                    )
                                                    Button(
                                                        id: pm_ren_ok_a,
                                                        label: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "Apply", "ja" => "適用", "ko" => "적용" },
                                                        height: 24,
                                                        variant: sharp_primary,
                                                    ) {
                                                        Text(
                                                            content: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "Apply", "ja" => "適用", "ko" => "적용" },
                                                            font_size: 11,
                                                            lines: 1,
                                                        )
                                                    } => app.rename_palette_card(card.id, draft.palette_rename_text)
                                                    Button(
                                                        id: pm_ren_cancel_a,
                                                        label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                                                        height: 24,
                                                        variant: sharp_micro,
                                                    ) {
                                                        Text(
                                                            content: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                                                            font_size: 11,
                                                            lines: 1,
                                                        )
                                                    } => draft.palette_rename_card_id.set("")
                                                }
                                            }

                                            palette_card_grid(app: app, card: card, size: 20.0)
                                        }
                                    }
                                } else {
                                    Stack(variant: layer_row) {
                                        Column(gap: 6, padding: 8) {
                                            Row(gap: 6, align: center) {
                                                Button(
                                                    id: pm_sel_idle,
                                                    label: card.name,
                                                    height: 24,
                                                    variant: layer_name_idle,
                                                ) {
                                                    Text(content: card.name, font_size: 11, lines: 1)
                                                } => app.select_palette_card(card.id)
                                                Text(
                                                    content: tr! { "zh-Hans" => "{n} 色", "zh-Hant" => "{n} 色", "en" => "{n}", "ja" => "{n}色", "ko" => "{n}색"; n: card.color_count },
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                                Spacer
                                                Tooltip(content: tr! { "zh-Hans" => "存入当前前景色", "zh-Hant" => "存入目前前景色", "en" => "Add Current Foreground", "ja" => "描画色を追加", "ko" => "현재 전경색 추가" }) {
                                                    IconButton(
                                                        id: pm_add_fg_idle,
                                                        icon: "plus",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        variant: sharp_tool,
                                                        label: tr! { "zh-Hans" => "存入前景色", "zh-Hant" => "存入前景色", "en" => "Add Foreground", "ja" => "描画色追加", "ko" => "전경색 추가" },
                                                    ) => app.add_primary_color_to_palette(card.id)
                                                }
                                                Button(
                                                    id: pm_open_win_idle,
                                                    label: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "플로팅" },
                                                    height: 24,
                                                    variant: sharp_micro,
                                                ) {
                                                    Text(
                                                        content: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "플로팅" },
                                                        font_size: 11,
                                                        lines: 1,
                                                    )
                                                } => app.open_palette_card(card.id)
                                                Tooltip(content: tr! { "zh-Hans" => "重命名", "zh-Hant" => "重新命名", "en" => "Rename", "ja" => "名前変更", "ko" => "이름 변경" }) {
                                                    IconButton(
                                                        id: pm_rename_idle,
                                                        icon: "assets/icons/layer_rename.svg",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        variant: sharp_tool,
                                                        label: tr! { "zh-Hans" => "重命名", "zh-Hant" => "重新命名", "en" => "Rename", "ja" => "名前変更", "ko" => "이름 변경" },
                                                    ) => draft.palette_rename_card_id.set(card.id)
                                                }
                                                match draft.palette_export_format {
                                                    PaletteExportFormat::Gpl => {
                                                        Button(
                                                            id: pm_exp_gpl_i,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 24,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.gpl", "zh-Hant" => "palette.gpl", "en" => "palette.gpl", "ja" => "palette.gpl", "ko" => "palette.gpl" },
                                                            variant: sharp_micro,
                                                        ) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                                font_size: 11,
                                                                lines: 1,
                                                            )
                                                        } => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Ase => {
                                                        Button(
                                                            id: pm_exp_ase_i,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 24,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.ase", "zh-Hant" => "palette.ase", "en" => "palette.ase", "ja" => "palette.ase", "ko" => "palette.ase" },
                                                            variant: sharp_micro,
                                                        ) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                                font_size: 11,
                                                                lines: 1,
                                                            )
                                                        } => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Aseprite => {
                                                        Button(
                                                            id: pm_exp_aseprite_i,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 24,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.aseprite", "zh-Hant" => "palette.aseprite", "en" => "palette.aseprite", "ja" => "palette.aseprite", "ko" => "palette.aseprite" },
                                                            variant: sharp_micro,
                                                        ) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                                font_size: 11,
                                                                lines: 1,
                                                            )
                                                        } => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Json => {
                                                        Button(
                                                            id: pm_exp_json_i,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 24,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.json", "zh-Hant" => "palette.json", "en" => "palette.json", "ja" => "palette.json", "ko" => "palette.json" },
                                                            variant: sharp_micro,
                                                        ) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                                font_size: 11,
                                                                lines: 1,
                                                            )
                                                        } => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                }
                                                if !card.is_builtin {
                                                    IconButton(
                                                        id: pm_del_idle,
                                                        icon: "assets/icons/trash.svg",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        variant: sharp_tool,
                                                        label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                                    ) => app.remove_palette_card(card.id)
                                                }
                                            }

                                            if draft.palette_rename_card_id == card.id {
                                                Row(gap: 6, align: center) {
                                                    TextInput(
                                                        id: pm_ren_in_i,
                                                        label: tr! { "zh-Hans" => "新名称", "zh-Hant" => "新名稱", "en" => "New Name", "ja" => "新しい名前", "ko" => "새 이름" },
                                                        label_hidden: true,
                                                        value: draft.palette_rename_text,
                                                        prompt: tr! { "zh-Hans" => "输入新名称…", "zh-Hant" => "輸入新名稱…", "en" => "Enter new name…", "ja" => "新しい名前を入力…", "ko" => "새 이름 입력…" },
                                                    )
                                                    Button(
                                                        id: pm_ren_ok_i,
                                                        label: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "Apply", "ja" => "適用", "ko" => "적용" },
                                                        height: 24,
                                                        variant: sharp_primary,
                                                    ) {
                                                        Text(
                                                            content: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "Apply", "ja" => "適用", "ko" => "적용" },
                                                            font_size: 11,
                                                            lines: 1,
                                                        )
                                                    } => app.rename_palette_card(card.id, draft.palette_rename_text)
                                                    Button(
                                                        id: pm_ren_cancel_i,
                                                        label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                                                        height: 24,
                                                        variant: sharp_micro,
                                                    ) {
                                                        Text(
                                                            content: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                                                            font_size: 11,
                                                            lines: 1,
                                                        )
                                                    } => draft.palette_rename_card_id.set("")
                                                }
                                            }

                                            palette_card_grid(app: app, card: card, size: 20.0)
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
                            id: pm_close,
                            label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => draft.palette_dialog_open.set(false)
                    }
                }
            }
        } => draft.palette_dialog_open.set(false)
    }
}
