use crate::core_state::{CoreState, MOD_ALT, MOD_APPLE_HOST, MOD_CTRL, MOD_META, MOD_SHIFT};
use bern::{CommandError, storage::Store};
use misa_rin_protocol::misarin::{
    BrushDragBinding, LassoModifier, ShortcutEntry, ShortcutGesture, ShortcutKeys, ShortcutPreset,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

struct Binding {
    id: &'static str,
    keys: &'static str,
    labels: [&'static str; 5],
}

const FIXED_COMMANDS: &[Binding] = &[
    Binding {
        id: "mb_undo",
        keys: "cmd+z",
        labels: ["撤销", "還原", "Undo", "取り消し", "실행 취소"],
    },
    Binding {
        id: "mb_redo",
        keys: "cmd+shift+z",
        labels: ["重做", "重做", "Redo", "やり直し", "다시 실행"],
    },
    Binding {
        id: "mb_reset_view",
        keys: "cmd+0",
        labels: [
            "复位视图",
            "重設檢視",
            "Reset View",
            "表示をリセット",
            "보기 초기화",
        ],
    },
    Binding {
        id: "canvas_pan",
        keys: "Space + drag",
        labels: [
            "临时平移画布",
            "暫時平移畫布",
            "Temporary Canvas Pan",
            "一時的にキャンバスを移動",
            "캔버스 임시 이동",
        ],
    },
    Binding {
        id: "temporary_eyedropper",
        keys: "Alt / Option",
        labels: [
            "临时吸管（视当前工具而定）",
            "暫時滴管（視工具而定）",
            "Temporary Eyedropper (tool dependent)",
            "一時スポイト（ツールによる）",
            "임시 스포이드(도구에 따라 다름)",
        ],
    },
    Binding {
        id: "color_range",
        keys: "",
        labels: [
            "色彩范围",
            "色彩範圍",
            "Color Range",
            "色域指定",
            "색상 범위",
        ],
    },
    Binding {
        id: "delete_pixels",
        keys: "Delete",
        labels: [
            "清除选区内像素（无选区时清除图层）",
            "清除選區內像素（無選區時清除圖層）",
            "Clear Pixels (Layer When No Selection)",
            "ピクセルを消去（選択なしではレイヤー）",
            "픽셀 지우기(선택 영역이 없으면 레이어)",
        ],
    },
];

struct Gesture {
    tools: &'static [&'static str],
    id: &'static str,
    keys: &'static str,
    labels: [&'static str; 5],
}

macro_rules! gestures {
    ($( [$($tool:ident),+] $id:ident, $keys:literal, $labels:expr; )*) => {
        const GESTURES: &[Gesture] = &[$(Gesture {
            tools: &[$(stringify!($tool)),+], id: stringify!($id), keys: $keys, labels: $labels,
        },)*];
    };
}

gestures! {
    [tool_lasso] lasso_add, "", ["加选（拖动时按住）", "加選（拖曳時按住）", "Add to Selection (hold while dragging)", "選択範囲に追加（ドラッグ中に押す）", "선택 영역에 추가(드래그 중 누르기)"];
    [tool_lasso] lasso_subtract, "", ["减选（拖动时按住）", "減選（拖曳時按住）", "Subtract from Selection (hold while dragging)", "選択範囲から除外（ドラッグ中に押す）", "선택 영역에서 빼기(드래그 중 누르기)"];
    [tool_selection, tool_magic_wand] add_selection, "Shift", ["加选", "加選", "Add to Selection", "選択範囲に追加", "선택 영역에 추가"];
    [tool_selection_pen] reverse_selection_pen, "Alt / Option", ["临时切换加选／擦除", "暫時切換加選／擦除", "Temporarily Toggle Add / Erase", "追加と消去を一時切替", "추가 / 지우기 임시 전환"];
    [tool_pen, tool_eraser] draw_line, "Shift + click", ["从上一笔终点画直线", "從上一筆終點畫直線", "Draw Straight Line from Last Endpoint", "前の終点から直線を描く", "이전 끝점에서 직선 그리기"];
    [tool_shape] constrain_shape, "Shift", ["约束形状", "限制形狀", "Constrain Shape", "形状を制約", "도형 제약"];
    [tool_enclose_fill] toggle_enclose, "Shift", ["临时切换围住／穿线", "暫時切換圍住／穿線", "Temporarily Toggle Enclose / Cross", "囲いと交差を一時切替", "둘러싸기 / 교차 임시 전환"];
    [tool_crop] crop_ratio, "Shift", ["保持裁剪比例", "保持裁剪比例", "Constrain Crop Ratio", "切り抜きの比率を維持", "자르기 비율 유지"];
    [tool_crop] crop_center, "Alt / Option", ["从中心裁剪", "從中心裁剪", "Crop From Center", "中心から切り抜く", "중심에서 자르기"];
    [tool_curve_pen] disconnect_curve, "Primary+click", ["断开当前曲线锚点", "斷開目前曲線锚點", "Disconnect Curve Anchor", "曲線アンカーを切断", "곡선 앵커 연결 끊기"];
    [tool_vector_pen] adjust_anchor, "Primary+drag", ["调整锚点", "調整錨點", "Adjust Anchor", "アンカーを調整", "앵커 조정"];
    [tool_vector_pen] convert_handle, "Alt / Option", ["转换锚点／断开手柄", "轉換錨點／斷開控制柄", "Convert Anchor / Break Handles", "アンカー変換・ハンドル分離", "앵커 변환 / 핸들 분리"];
    [tool_vector_pen] path_selection, "Primary+Enter", ["路径转选区", "路徑轉選區", "Convert Path to Selection", "パスを選択範囲に変換", "패스를 선택 영역으로 변환"];
    [tool_vector_pen] path_add_selection, "Primary+Shift+Enter", ["路径加到选区", "路徑加到選區", "Add Path to Selection", "パスを選択範囲に追加", "패스를 선택 영역에 추가"];
    [tool_vector_pen] delete_anchor, "Delete", ["删除锚点", "刪除錨點", "Delete Anchor", "アンカーを削除", "앵커 삭제"];
    [tool_vector_pen] clear_path, "Esc", ["清除路径", "清除路徑", "Clear Path", "パスを消去", "패스 지우기"];
    [tool_vector_pen, tool_crop, mb_free_transform, color_range] confirm, "Enter", ["确认", "確認", "Confirm", "確定", "확인"];
    [tool_curve_pen, tool_crop, mb_free_transform, color_range] cancel, "Esc", ["取消", "取消", "Cancel", "キャンセル", "취소"];
    [color_range] add_sample, "Shift", ["加样", "加樣", "Add Sample", "サンプルを追加", "샘플 추가"];
    [color_range] subtract_sample, "Alt / Option", ["减样", "減樣", "Subtract Sample", "サンプルを除外", "샘플 빼기"];
    [tool_text] submit_text, "Primary+Enter", ["提交文本", "提交文字", "Commit Text", "テキストを確定", "텍스트 적용"];
    [tool_text] cancel_text, "Esc", ["取消文本编辑", "取消文字編輯", "Cancel Text Editing", "テキスト編集をキャンセル", "텍스트 편집 취소"];
    [tool_text] text_bold, "Primary+B", ["粗体", "粗體", "Bold", "太字", "굵게"];
    [tool_text] text_italic, "Primary+I", ["斜体", "斜體", "Italic", "斜体", "기울임꼴"];
    [tool_text] text_underline, "Primary+U", ["下划线", "底線", "Underline", "下線", "밑줄"];
    [tool_text] text_size, "Primary+Shift+, / .", ["调整字号", "調整字級", "Adjust Font Size", "文字サイズを調整", "글자 크기 조정"];
    [tool_text] text_spacing, "Primary+Alt+← / →", ["调整字距", "調整字距", "Adjust Letter Spacing", "字間を調整", "자간 조정"];
    [tool_text] text_line_height, "Primary+Alt+↑ / ↓", ["调整行高", "調整行高", "Adjust Line Height", "行間を調整", "줄 높이 조정"];
}

macro_rules! bindings {
    ($( $id:ident, $keys:literal, $labels:expr; )*) => {
        const COMMANDS: &[Binding] = &[$(Binding { id: stringify!($id), keys: $keys, labels: $labels },)*];
        impl ShortcutProfile {
            pub(crate) fn keys(&self) -> ShortcutKeys {
                ShortcutKeys { $($id: self.keys_for(stringify!($id), $keys).into(),)* }
            }
        }
    };
}

bindings! {
    tool_layer_adjust, "v", ["图层移动", "圖層移動", "Layer Adjust", "レイヤー移動", "레이어 이동"];
    tool_pen, "b", ["画笔", "畫筆", "Pen", "ペン", "펜"];
    tool_perspective_pen, "y", ["透视笔", "透視筆", "Perspective Pen", "パースペン", "투시 펜"];
    tool_spray, "a", ["喷枪", "噴槍", "Spray", "エアブラシ", "에어브러시"];
    tool_scatter, "shift+a", ["散布", "散布", "Scatter", "散布", "분산"];
    tool_smudge, "j", ["涂抹", "塗抹", "Smudge", "指先", "문지르기"];
    tool_grab, "shift+j", ["拖拽", "拖曳", "Grab Warp", "引き伸ばし", "당기기"];
    tool_liquify, "cmd+shift+x", ["液化", "液化", "Liquify", "ゆがみ", "유동화"];
    tool_crop, "c", ["裁剪画布", "裁剪畫布", "Crop", "切り抜き", "캔버스 자르기"];
    tool_curve_pen, "shift+c", ["曲线笔", "曲線筆", "Curve Brush", "曲線ブラシ", "곡선 브러시"];
    tool_vector_pen, "p", ["钢笔", "鋼筆", "Pen Tool", "ペン", "펜 도구"];
    tool_shape, "u", ["形状", "形狀", "Shape", "図形", "도형"];
    tool_eraser, "e", ["橡皮擦", "橡皮擦", "Eraser", "消しゴム", "지우개"];
    tool_intersect_eraser, "shift+e", ["交叉线橡皮", "交叉線橡皮", "Intersect Eraser", "交差線消しゴム", "교차선 지우개"];
    tool_bucket, "g", ["油漆桶", "油漆桶", "Bucket", "塗りつぶし", "채우기"];
    tool_enclose_fill, "shift+g", ["围住涂抹", "圍住塗抹", "Enclose and Fill", "囲って塗る", "에워싸고 칠하기"];
    tool_magic_wand, "w", ["魔棒", "魔棒", "Magic Wand", "自動選択", "자동 선택"];
    tool_eyedropper, "i", ["吸管", "吸管", "Eyedropper", "スポイト", "스포이드"];
    tool_selection, "m", ["选区", "選區", "Selection", "選択範囲", "선택 영역"];
    tool_lasso, "l", ["套索", "套索", "Lasso", "投げ縄", "올가미"];
    tool_selection_pen, "s", ["选区笔", "選區筆", "Selection Pen", "選択ペン", "선택 펜"];
    tool_text, "t", ["文本", "文字", "Text", "テキスト", "텍스트"];
    tool_hand, "h", ["抓手", "抓手", "Hand", "手のひら", "손바닥"];
    tool_rotate, "r", ["旋转视图", "旋轉檢視", "Rotate View", "回転", "화면 회전"];
    brush_smaller, "[", ["缩小笔刷", "縮小筆刷", "Smaller Brush", "ブラシを小さく", "브러시 축소"];
    brush_larger, "]", ["放大笔刷", "放大筆刷", "Larger Brush", "ブラシを大きく", "브러시 확대"];
    pixel_grid, "q", ["像素网格", "像素網格", "Pixel Grid", "ピクセルグリッド", "픽셀 격자"];
    grayscale, "k", ["黑白校色预览", "黑白校色預覽", "Grayscale Proof", "グレースケール校正", "흑백 교정"];
    mirror, "f", ["水平镜像预览", "水平鏡像預覽", "Mirror Preview", "左右反転表示", "좌우 반전 미리보기"];
    swap_colors, "x", ["交换前景色与背景色", "交換前景色與背景色", "Swap Colors", "描画色と背景色を交換", "색상 교체"];
    reset_colors, "d", ["重置前景色与背景色", "重設前景色與背景色", "Reset Colors", "描画色と背景色を初期化", "색상 초기화"];
    mb_prefs, "cmd+,", ["偏好设置…", "偏好設定…", "Preferences…", "環境設定…", "환경설정…"];
    mb_new, "cmd+n", ["新建画布…", "新建畫布…", "New Canvas…", "新規キャンバス…", "새 캔버스…"];
    mb_open, "cmd+o", ["打开文件…", "開啟檔案…", "Open…", "開く…", "열기…"];
    mb_save, "cmd+s", ["保存工程 (.rin)", "儲存專案 (.rin)", "Save (.rin)", "保存 (.rin)", "저장 (.rin)"];
    mb_save_as, "cmd+shift+s", ["另存为 (.rin)…", "另存新檔 (.rin)…", "Save As (.rin)…", "別名で保存 (.rin)…", "다른 이름으로 저장 (.rin)…"];
    mb_export, "cmd+alt+shift+w", ["导出作品…", "匯出作品…", "Export…", "書き出し…", "내보내기…"];
    mb_close_tab, "cmd+w", ["关闭当前标签", "關閉目前分頁", "Close Tab", "タブを閉じる", "탭 닫기"];
    mb_cut, "cmd+x", ["剪切", "剪下", "Cut", "切り取り", "잘라내기"];
    mb_copy, "cmd+c", ["复制", "複製", "Copy", "コピー", "복사"];
    mb_paste, "cmd+v", ["粘贴为新图层", "貼上為新圖層", "Paste as New Layer", "新規レイヤーに貼り付け", "새 레이어로 붙여넣기"];
    mb_free_transform, "cmd+t", ["自由变换", "自由變形", "Free Transform", "自由変形", "자유 변형"];
    mb_add_layer, "cmd+shift+n", ["新建图层", "新建圖層", "New Layer", "新規レイヤー", "새 레이어"];
    mb_dup_layer, "cmd+j", ["复制图层", "複製圖層", "Duplicate Layer", "レイヤー複製", "레이어 복제"];
    mb_merge_down, "cmd+e", ["合并图层", "合併圖層", "Merge Layers", "レイヤーを結合", "레이어 병합"];
    mb_del_layer, "cmd+delete", ["删除图层", "刪除圖層", "Delete Layer", "レイヤーを削除", "레이어 삭제"];
    mb_group_layers, "cmd+g", ["图层编组", "圖層編組", "Group Layers", "レイヤーをグループ化", "레이어 그룹화"];
    mb_ungroup_layers, "cmd+shift+g", ["取消图层编组", "取消圖層編組", "Ungroup Layers", "グループを解除", "레이어 그룹 해제"];
    mb_select_all_layers, "cmd+alt+a", ["全选图层", "全選圖層", "Select All Layers", "すべてのレイヤーを選択", "모든 레이어 선택"];
    mb_deselect_layers, "cmd+alt+shift+d", ["取消多选图层", "取消多選圖層", "Deselect Layers", "レイヤー複数選択を解除", "레이어 다중 선택 해제"];
    mb_layer_select_up, "alt+]", ["选择上一图层", "選取上一圖層", "Select Layer Above", "上のレイヤーを選択", "위 레이어 선택"];
    mb_layer_select_down, "alt+[", ["选择下一图层", "選取下一圖層", "Select Layer Below", "下のレイヤーを選択", "아래 레이어 선택"];
    mb_layer_extend_up, "alt+shift+]", ["向上扩展选择图层", "向上擴展選取圖層", "Extend Selection Up", "上のレイヤーを追加選択", "위 레이어 추가 선택"];
    mb_layer_extend_down, "alt+shift+[", ["向下扩展选择图层", "向下擴展選取圖層", "Extend Selection Down", "下のレイヤーを追加選択", "아래 레이어 추가 선택"];
    mb_sel_all, "cmd+a", ["全选", "全選", "Select All", "すべて選択", "모두 선택"];
    mb_desel, "cmd+d", ["取消选区", "取消選區", "Deselect", "選択を解除", "선택 해제"];
    mb_inv_sel, "cmd+shift+i", ["反选", "反選", "Invert Selection", "選択範囲を反転", "선택 반전"];
    mb_f_scan, "cmd+alt+p", ["提取线稿（扫描纸绘）…", "擷取線稿（掃描紙繪）…", "Extract Line Art (Scan Paper)…", "線画抽出（紙スキャン）…", "선화 추출 (스캔 종이)…"];
    mb_ref_snap, "cmd+shift+r", ["创建参考图像", "建立參考圖像", "Create Reference Image", "参照画像を作成", "레퍼런스 이미지 만들기"];
    mb_ref_file, "cmd+alt+r", ["导入参考图像…", "匯入參考圖像…", "Import Reference Image…", "参照画像を読み込み…", "레퍼런스 이미지 가져오기…"];
    mb_cmd_pal, "cmd+k", ["命令面板…", "命令面板…", "Command Palette…", "コマンドパレット…", "명령 팔레트…"];
}

/// Native canvas, editor and modal bindings that cannot be reassigned.
const RESERVED_SHORTCUTS: &[&str] = &[
    "space",
    "escape",
    "delete",
    "return",
    "tab",
    "cmd+return",
    "cmd+shift+return",
    "cmd+z",
    "cmd+shift+z",
    "cmd+y",
    "cmd+0",
    "cmd+q",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StoredShortcutPreset {
    #[default]
    Photoshop,
    ClipStudioPaint,
    Sai2,
    Krita,
}

impl StoredShortcutPreset {
    pub(crate) fn default_keys(self, id: &str, photoshop_default: &'static str) -> &'static str {
        match self {
            Self::Photoshop => photoshop_default,
            Self::ClipStudioPaint => match id {
                "tool_layer_adjust" => "k",
                "tool_pen" => "p",
                "tool_spray" => "b",
                "tool_scatter" => "shift+b",
                "tool_vector_pen" => "o",
                "grayscale" => "cmd+alt+y",
                _ => photoshop_default,
            },
            Self::Sai2 => match id {
                "tool_pen" => "n",
                "tool_spray" => "b",
                "tool_scatter" => "shift+b",
                "tool_smudge" => "c",
                "tool_crop" => "shift+c",
                "tool_curve_pen" => "q",
                "tool_bucket" => "f",
                "tool_hand" => "o",
                "mirror" => "h",
                "pixel_grid" => "k",
                "grayscale" => "cmd+alt+y",
                _ => photoshop_default,
            },
            Self::Krita => match id {
                "tool_layer_adjust" => "t",
                "tool_vector_pen" => "v",
                "tool_bucket" => "f",
                "tool_eyedropper" => "p",
                "tool_selection" => "cmd+r",
                "tool_text" => "cmd+shift+t",
                "mirror" => "m",
                "mb_desel" => "cmd+shift+a",
                _ => photoshop_default,
            },
        }
    }
}

impl From<ShortcutPreset> for StoredShortcutPreset {
    fn from(preset: ShortcutPreset) -> Self {
        match preset {
            ShortcutPreset::Photoshop => Self::Photoshop,
            ShortcutPreset::ClipStudioPaint => Self::ClipStudioPaint,
            ShortcutPreset::Sai2 => Self::Sai2,
            ShortcutPreset::Krita => Self::Krita,
        }
    }
}

impl From<StoredShortcutPreset> for ShortcutPreset {
    fn from(preset: StoredShortcutPreset) -> Self {
        match preset {
            StoredShortcutPreset::Photoshop => Self::Photoshop,
            StoredShortcutPreset::ClipStudioPaint => Self::ClipStudioPaint,
            StoredShortcutPreset::Sai2 => Self::Sai2,
            StoredShortcutPreset::Krita => Self::Krita,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "BrushDragBinding", rename_all = "snake_case")]
enum StoredDragBinding {
    PrimaryAlt,
    ShiftAlt,
    Disabled,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "LassoModifier", rename_all = "snake_case")]
enum StoredLassoModifier {
    Shift,
    Alt,
    Ctrl,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct LassoBindings {
    #[serde(with = "StoredLassoModifier")]
    pub add: LassoModifier,
    #[serde(with = "StoredLassoModifier")]
    pub subtract: LassoModifier,
}

impl Default for LassoBindings {
    fn default() -> Self {
        Self {
            add: LassoModifier::Shift,
            subtract: LassoModifier::Alt,
        }
    }
}

pub(crate) fn lasso_modifier_bit(modifier: &LassoModifier) -> u32 {
    match modifier {
        LassoModifier::Shift => MOD_SHIFT,
        LassoModifier::Alt => MOD_ALT,
        LassoModifier::Ctrl => MOD_CTRL,
    }
}

pub(crate) fn format_lasso_modifier_label(modifier: &LassoModifier, apple: bool) -> &'static str {
    match modifier {
        LassoModifier::Shift => "Shift",
        LassoModifier::Alt => {
            if apple {
                "⌥ Option"
            } else {
                "Alt"
            }
        }
        LassoModifier::Ctrl => {
            if apple {
                "⌃ Control"
            } else {
                "Ctrl"
            }
        }
    }
}

fn lasso_modifier_search_terms(modifier: &LassoModifier) -> &'static str {
    match modifier {
        LassoModifier::Shift => "shift ⇧",
        LassoModifier::Alt => "alt option opt ⌥",
        LassoModifier::Ctrl => "ctrl control ⌃",
    }
}

pub(crate) fn format_shortcut_display(keys: &str) -> String {
    format_shortcut_display_for_host(keys, cfg!(target_vendor = "apple"))
}

pub(crate) fn format_shortcut_display_for_host(keys: &str, apple: bool) -> String {
    let trimmed = keys.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.eq_ignore_ascii_case("alt / option") {
        return if apple {
            "⌥ Option".to_string()
        } else {
            "Alt".to_string()
        };
    }
    let has_spaced_plus = trimmed.contains(" + ");
    let raw_parts: Vec<&str> = trimmed.split('+').map(str::trim).collect();
    let has_pointer_action = raw_parts
        .iter()
        .any(|p| p.eq_ignore_ascii_case("drag") || p.eq_ignore_ascii_case("click"));
    let spaced_gesture = has_spaced_plus || has_pointer_action;
    let single_part = raw_parts.len() == 1;

    let formatted: Vec<String> = raw_parts
        .iter()
        .map(|&part| match part.to_ascii_lowercase().as_str() {
            "cmd" | "primary" => {
                if apple {
                    "⌘".to_string()
                } else {
                    "Ctrl".to_string()
                }
            }
            "ctrl" | "control" => {
                if apple {
                    if spaced_gesture || single_part {
                        "⌃ Control".to_string()
                    } else {
                        "⌃".to_string()
                    }
                } else {
                    "Ctrl".to_string()
                }
            }
            "alt" | "option" | "alt / option" => {
                if apple {
                    if spaced_gesture || single_part {
                        "⌥ Option".to_string()
                    } else {
                        "⌥".to_string()
                    }
                } else {
                    "Alt".to_string()
                }
            }
            "shift" => {
                if apple {
                    if spaced_gesture || single_part {
                        "Shift".to_string()
                    } else {
                        "⇧".to_string()
                    }
                } else {
                    "Shift".to_string()
                }
            }
            "space" => "Space".to_string(),
            "delete" => "Delete".to_string(),
            "enter" | "return" => "Enter".to_string(),
            "esc" | "escape" => "Esc".to_string(),
            "drag" => "drag".to_string(),
            "click" => "click".to_string(),
            other if other.len() == 1 && other.is_ascii() => other.to_ascii_uppercase(),
            _ => part.to_string(),
        })
        .collect();

    let sep = if spaced_gesture {
        " + "
    } else if apple {
        ""
    } else {
        "+"
    };
    formatted.join(sep)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ShortcutProfile {
    #[serde(default)]
    pub(crate) preset: StoredShortcutPreset,
    overrides: BTreeMap<String, String>,
    #[serde(with = "StoredDragBinding")]
    pub(crate) drag: BrushDragBinding,
    #[serde(default)]
    pub(crate) lasso: LassoBindings,
}

impl Default for ShortcutProfile {
    fn default() -> Self {
        Self {
            preset: StoredShortcutPreset::Photoshop,
            overrides: BTreeMap::new(),
            drag: BrushDragBinding::PrimaryAlt,
            lasso: LassoBindings::default(),
        }
    }
}

fn profile_store(root: &Path) -> Store {
    if cfg!(target_family = "wasm") {
        Store::host()
    } else {
        Store::directory(root)
    }
}

impl ShortcutProfile {
    pub(crate) fn load(root: &Path) -> Self {
        let mut profile: Self = profile_store(root)
            .read("shortcuts.json")
            .ok()
            .flatten()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        profile.preserve_explicit_crop_bindings();
        if profile.lasso.add == profile.lasso.subtract {
            profile.lasso = LassoBindings::default();
        }
        profile
    }

    fn preserve_explicit_crop_bindings(&mut self) {
        // A profile created before Crop may already assign C or Shift+C.
        // Never let new defaults displace the user's explicit bindings.
        for (id, fallback) in [("tool_crop", "c"), ("tool_curve_pen", "shift+c")] {
            let key = self.default_keys_for(id, fallback);
            if !self.overrides.contains_key(id)
                && self
                    .overrides
                    .values()
                    .any(|v| bern::shortcut::same_keys(v, key, cfg!(target_vendor = "apple")))
            {
                self.overrides.insert(id.into(), String::new());
            }
        }
    }

    pub(crate) fn default_keys_for(
        &self,
        id: &str,
        photoshop_default: &'static str,
    ) -> &'static str {
        self.preset.default_keys(id, photoshop_default)
    }

    fn keys_for<'a>(&'a self, id: &str, photoshop_default: &'static str) -> &'a str {
        self.overrides
            .get(id)
            .map(String::as_str)
            .unwrap_or_else(|| self.default_keys_for(id, photoshop_default))
    }

    pub(crate) fn matches_resize(&self, modifiers: u32) -> bool {
        let apple = cfg!(target_vendor = "apple") || (modifiers & MOD_APPLE_HOST) != 0;
        let modifiers = modifiers & !MOD_APPLE_HOST;
        let primary = if apple { MOD_META } else { MOD_CTRL };
        match self.drag {
            BrushDragBinding::PrimaryAlt => modifiers == (primary | MOD_ALT),
            BrushDragBinding::ShiftAlt => modifiers == (MOD_SHIFT | MOD_ALT),
            BrushDragBinding::Disabled => false,
        }
    }

    fn listed_commands() -> impl Iterator<Item = (&'static Binding, bool)> {
        COMMANDS
            .iter()
            .map(|command| (command, true))
            .chain(FIXED_COMMANDS.iter().map(|command| (command, false)))
    }

    fn entry(&self, command: &Binding, editable: bool, lang: usize) -> ShortcutEntry {
        let apple = cfg!(target_vendor = "apple");
        let default_keys = self.default_keys_for(command.id, command.keys);
        let keys = self.keys_for(command.id, command.keys);
        let gestures: Vec<_> = GESTURES
            .iter()
            .filter(|gesture| gesture.tools.contains(&command.id))
            .map(|gesture| {
                let modifier = match gesture.id {
                    "lasso_add" => Some(&self.lasso.add),
                    "lasso_subtract" => Some(&self.lasso.subtract),
                    _ => None,
                };
                let keys = match modifier {
                    Some(m) => format_lasso_modifier_label(m, apple).into(),
                    None => format_shortcut_display_for_host(gesture.keys, apple),
                };
                ShortcutGesture {
                    id: gesture.id.into(),
                    label: gesture.labels[lang].into(),
                    keys,
                }
            })
            .collect();
        let lasso_modified = command.id == "tool_lasso" && self.lasso != LassoBindings::default();
        ShortcutEntry {
            id: command.id.into(),
            label: command.labels[lang].into(),
            keys: if editable {
                keys.into()
            } else {
                format_shortcut_display_for_host(keys, apple)
            },
            default_keys: default_keys.into(),
            modified: editable && (keys != default_keys || lasso_modified),
            editable,
            has_gestures: !gestures.is_empty(),
            gesture_matched: false,
            gestures,
        }
    }

    pub(crate) fn entries(&self, locale: &str, query: &str) -> Vec<ShortcutEntry> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            let lang = label_index(locale);
            return Self::listed_commands()
                .map(|(command, editable)| self.entry(command, editable, lang))
                .collect();
        }
        let tokens = query
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        self.search_multilocale(locale, &query, &tokens)
            .into_iter()
            .map(|(_, entry)| entry)
            .collect()
    }

    pub(crate) fn label_for(&self, id: &str, locale: &str) -> Option<&'static str> {
        let lang = label_index(locale);
        Self::listed_commands()
            .find(|(command, _)| command.id == id)
            .map(|(command, _)| command.labels[lang])
    }

    pub(crate) fn search_multilocale(
        &self,
        locale: &str,
        raw_query_lower: &str,
        tokens: &[String],
    ) -> Vec<(i32, ShortcutEntry)> {
        let lang = label_index(locale);
        let mut results: Vec<(i32, usize, ShortcutEntry)> = Self::listed_commands()
            .enumerate()
            .filter_map(|(idx, (command, editable))| {
                let mut entry = self.entry(command, editable, lang);
                let canonical_keys_lower = self.keys_for(command.id, command.keys).to_lowercase();
                let keys_lower = entry.keys.to_lowercase();
                let local_label = command.labels[lang];
                let local_lower = local_label.to_lowercase();
                let all_labels_lower = command.labels.join(" ").to_lowercase();
                let mut gesture_terms: Vec<&str> = GESTURES
                    .iter()
                    .filter(|gesture| gesture.tools.contains(&command.id))
                    .flat_map(|gesture| {
                        gesture
                            .labels
                            .into_iter()
                            .chain(std::iter::once(gesture.keys))
                    })
                    .chain(entry.gestures.iter().map(|gesture| gesture.keys.as_str()))
                    .collect();
                if command.id == "tool_lasso" {
                    gesture_terms.push(lasso_modifier_search_terms(&self.lasso.add));
                    gesture_terms.push(lasso_modifier_search_terms(&self.lasso.subtract));
                }
                let gesture_labels = gesture_terms.join(" ").to_lowercase();

                let mut score = 0i32;
                let mut gesture_matched = false;
                for token in tokens {
                    let t = token.as_str();
                    let single_ascii = t.len() == 1 && t.is_ascii();
                    let exact_key = keys_lower == t || canonical_keys_lower == t;
                    let key_part_hit = canonical_keys_lower.split('+').any(|part| part.trim() == t);
                    if single_ascii {
                        let local_word_hit = if t.bytes().all(|b| b.is_ascii_alphanumeric()) {
                            local_lower
                                .split(|c: char| !c.is_alphanumeric())
                                .any(|w| w.starts_with(t))
                        } else {
                            local_lower.contains(t)
                        };
                        if exact_key {
                            score += 60;
                        } else if key_part_hit {
                            score += 40;
                        } else if local_word_hit {
                            score += 36;
                        } else {
                            return None;
                        }
                    } else if local_lower.contains(t) {
                        score += 36;
                    } else if all_labels_lower.contains(t) {
                        score += 26;
                    } else if exact_key {
                        score += 50;
                    } else if keys_lower.contains(t) || canonical_keys_lower.contains(t) {
                        score += 24;
                    } else if gesture_labels.contains(t) {
                        score += 20;
                        gesture_matched = true;
                    } else {
                        return None;
                    }
                }

                if local_lower == raw_query_lower
                    || keys_lower == raw_query_lower
                    || canonical_keys_lower == raw_query_lower
                {
                    score += 100;
                } else if local_lower.starts_with(raw_query_lower) {
                    score += 45;
                } else if local_lower.contains(raw_query_lower) {
                    score += 25;
                }

                entry.gesture_matched = gesture_matched;
                Some((score, idx, entry))
            })
            .collect();

        results.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        results
            .into_iter()
            .map(|(score, _, entry)| (score, entry))
            .collect()
    }
}

fn label_index(locale: &str) -> usize {
    match locale {
        "zh-Hans" => 0,
        "zh-Hant" => 1,
        "ja" => 3,
        "ko" => 4,
        _ => 2,
    }
}

impl CoreState {
    pub(crate) fn save_shortcut_profile(
        &mut self,
        profile: ShortcutProfile,
    ) -> Result<(), CommandError> {
        let bytes = serde_json::to_vec(&profile)
            .map_err(|err| CommandError::new("shortcut_profile", err.to_string()))?;
        profile_store(&self.user_data_dir).write("shortcuts.json", &bytes)?;
        self.shortcut_profile = profile;
        self.shortcut_conflict.clear();
        self.shortcut_offer = None;
        Ok(())
    }

    fn shortcut_owner(
        &self,
        profile: &ShortcutProfile,
        keys: &str,
        except: &str,
    ) -> Option<(&'static str, String)> {
        let matches = |other| bern::shortcut::same_keys(keys, other, cfg!(target_vendor = "apple"));
        let lang = label_index(self.effective_locale_tag());
        if let Some(other) = COMMANDS
            .iter()
            .find(|c| c.id != except && matches(profile.keys_for(c.id, c.keys)))
        {
            return Some((other.id, other.labels[lang].to_owned()));
        }
        if let Some(action) = self
            .actions
            .library
            .sets
            .iter()
            .flat_map(|set| &set.actions)
            .find(|a| a.id != except && matches(&a.shortcut))
        {
            return Some(("", action.name.clone()));
        }
        // Native canvas, editor and modal bindings.
        RESERVED_SHORTCUTS
            .iter()
            .copied()
            .find(|key| matches(key))
            .map(|key| ("", key.to_string()))
    }

    pub(crate) fn set_shortcut_preset(
        &mut self,
        preset: ShortcutPreset,
    ) -> Result<(), CommandError> {
        let mut profile = self.shortcut_profile.clone();
        profile.preset = StoredShortcutPreset::from(preset);
        profile.overrides.clear();
        self.save_shortcut_profile(profile)
    }

    pub(crate) fn reset_shortcuts(&mut self) -> Result<(), CommandError> {
        let profile = ShortcutProfile {
            preset: self.shortcut_profile.preset,
            ..ShortcutProfile::default()
        };
        self.save_shortcut_profile(profile)
    }

    pub(crate) fn validate_action_shortcut(
        &self,
        keys: &str,
        action: &str,
    ) -> Result<(), CommandError> {
        if let Some((_, name)) = self.shortcut_owner(&self.shortcut_profile, keys, action) {
            return Err(CommandError::new(
                "shortcut_in_use",
                format!("{keys} · {name}"),
            ));
        }
        Ok(())
    }

    pub(crate) fn reset_shortcut(&mut self, id: &str) -> Result<(), CommandError> {
        let command = COMMANDS
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| CommandError::new("unknown_shortcut", id))?;
        self.shortcut_offer = None;
        let mut profile = self.shortcut_profile.clone();
        let default_keys = profile.default_keys_for(command.id, command.keys);
        if let Some((owner, name)) = self.shortcut_owner(&profile, default_keys, id) {
            self.shortcut_conflict = format!("{default_keys} · {name}");
            if !owner.is_empty() {
                self.shortcut_offer = Some((id.to_string(), default_keys.to_string()));
            }
            return Ok(());
        }
        profile.overrides.remove(id);
        if id == "tool_lasso" {
            profile.lasso = LassoBindings::default();
        }
        self.save_shortcut_profile(profile)
    }

    pub(crate) fn change_shortcut(
        &mut self,
        id: &str,
        keys: &str,
        replace: bool,
    ) -> Result<(), CommandError> {
        let command = COMMANDS
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| CommandError::new("unknown_shortcut", id))?;
        let normalized = if keys.trim().is_empty() {
            String::new()
        } else {
            bern::shortcut::parse_shortcut(keys)
                .map_err(|e| CommandError::new("invalid_shortcut", e))?
        };
        self.shortcut_offer = None;
        let mut profile = self.shortcut_profile.clone();
        if let Some((owner, name)) = self.shortcut_owner(&profile, &normalized, id) {
            if !replace || owner.is_empty() {
                self.shortcut_conflict = format!("{normalized} · {name}");
                if !owner.is_empty() {
                    self.shortcut_offer = Some((id.to_string(), normalized));
                }
                return Ok(());
            }
            profile.overrides.insert(owner.to_string(), String::new());
        }
        let default_keys = profile.default_keys_for(command.id, command.keys);
        if normalized == default_keys {
            profile.overrides.remove(id);
        } else {
            profile.overrides.insert(id.to_string(), normalized);
        }
        self.save_shortcut_profile(profile)
    }

    pub(crate) fn export_shortcuts(&self, path: &str) -> Result<(), CommandError> {
        let json = serde_json::to_vec_pretty(&self.shortcut_profile)
            .map_err(|e| CommandError::new("shortcut_profile", e.to_string()))?;
        crate::file_io::write_bytes(path, &json).map(|_| ())
    }

    pub(crate) fn import_shortcuts(&mut self, path: &str) -> Result<(), CommandError> {
        let bytes = crate::file_io::read_bytes(path)?;
        let mut profile: ShortcutProfile = serde_json::from_slice(&bytes)
            .map_err(|e| CommandError::new("shortcut_profile", e.to_string()))?;
        if profile.lasso.add == profile.lasso.subtract {
            return Err(CommandError::new(
                "invalid_shortcut",
                "lasso add and subtract modifiers must differ",
            ));
        }
        for (id, keys) in &mut profile.overrides {
            if !COMMANDS.iter().any(|cmd| cmd.id == id) {
                return Err(CommandError::new("unknown_shortcut", id.as_str()));
            }
            if !keys.is_empty() {
                *keys = bern::shortcut::parse_shortcut(keys)
                    .map_err(|e| CommandError::new("invalid_shortcut", e))?;
            }
        }
        profile.preserve_explicit_crop_bindings();
        for command in COMMANDS {
            let keys = profile.keys_for(command.id, command.keys);
            if let Some((_, name)) = self.shortcut_owner(&profile, keys, command.id) {
                return Err(CommandError::new(
                    "shortcut_in_use",
                    format!("{keys} · {name}"),
                ));
            }
        }
        self.save_shortcut_profile(profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_PRESETS: [StoredShortcutPreset; 4] = [
        StoredShortcutPreset::Photoshop,
        StoredShortcutPreset::ClipStudioPaint,
        StoredShortcutPreset::Sai2,
        StoredShortcutPreset::Krita,
    ];

    #[test]
    fn gesture_search_returns_editable_parent_and_fixed_commands_remain_read_only() {
        let profile = ShortcutProfile::default();
        let entries = profile.entries("zh-Hans", "套索 减选");
        assert_eq!(entries.len(), 1);
        let lasso = &entries[0];
        assert_eq!(lasso.id, "tool_lasso");
        assert_eq!(lasso.keys, "l");
        assert!(lasso.editable && lasso.has_gestures && lasso.gesture_matched);
        assert_eq!(
            lasso.gestures[1].keys,
            format_lasso_modifier_label(&LassoModifier::Alt, cfg!(target_vendor = "apple"))
        );
        let undo = profile.entries("en", "undo");
        assert_eq!(undo[0].id, "mb_undo");
        assert!(!undo[0].editable);
        assert!(RESERVED_SHORTCUTS.contains(&"cmd+shift+return"));
    }

    #[test]
    fn crop_defaults_do_not_displace_existing_custom_bindings() {
        let mut profile = ShortcutProfile::default();
        profile
            .overrides
            .insert("tool_selection".into(), "c".into());
        profile
            .overrides
            .insert("tool_pen".into(), "shift+c".into());
        profile.preserve_explicit_crop_bindings();
        let keys = profile.keys();
        assert_eq!(keys.tool_selection, "c");
        assert_eq!(keys.tool_pen, "shift+c");
        assert!(keys.tool_curve_pen.is_empty() && keys.tool_crop.is_empty());
    }

    #[test]
    fn all_four_shortcut_presets_are_valid_conflict_free_and_respect_reserved_keys() {
        assert_eq!(COMMANDS.len(), 61, "expected 61 shortcut commands");

        for preset in ALL_PRESETS {
            let profile = ShortcutProfile {
                preset,
                ..ShortcutProfile::default()
            };

            let resolved: Vec<(&'static str, &'static str)> = COMMANDS
                .iter()
                .map(|cmd| (cmd.id, profile.default_keys_for(cmd.id, cmd.keys)))
                .collect();

            assert!(resolved.contains(&("tool_grab", "shift+j")));

            // 1. Every binding parses cleanly via bern::shortcut::parse_shortcut.
            for &(id, keys) in &resolved {
                let parsed = bern::shortcut::parse_shortcut(keys).unwrap_or_else(|err| {
                    panic!("preset {preset:?} command `{id}` has invalid shortcut `{keys}`: {err}")
                });
                assert_eq!(
                    parsed, keys,
                    "preset {preset:?} command `{id}` shortcut `{keys}` should be in canonical form `{parsed}`"
                );
            }

            // 2. Zero internal conflicts and zero reserved-key conflicts on both Apple and non-Apple hosts.
            for apple in [true, false] {
                for (i, &(id_a, keys_a)) in resolved.iter().enumerate() {
                    for &reserved in RESERVED_SHORTCUTS {
                        assert!(
                            !bern::shortcut::same_keys(keys_a, reserved, apple),
                            "preset {preset:?} (apple={apple}) command `{id_a}` (`{keys_a}`) conflicts with reserved `{reserved}`"
                        );
                    }
                    for &(id_b, keys_b) in &resolved[i + 1..] {
                        assert!(
                            !bern::shortcut::same_keys(keys_a, keys_b, apple),
                            "preset {preset:?} (apple={apple}) conflict between `{id_a}` (`{keys_a}`) and `{id_b}` (`{keys_b}`)"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn legacy_shortcuts_json_without_preset_deserializes_to_photoshop() {
        let legacy = br#"{"overrides":{"tool_pen":"k"},"drag":"shift_alt"}"#;
        let profile: ShortcutProfile =
            serde_json::from_slice(legacy).expect("legacy shortcuts.json should deserialize");
        assert_eq!(profile.preset, StoredShortcutPreset::Photoshop);
        assert_eq!(profile.drag, BrushDragBinding::ShiftAlt);
        assert_eq!(profile.keys().tool_pen, "k");
    }

    #[test]
    fn preset_entries_and_modified_flag_follow_active_preset_defaults() {
        let mut profile = ShortcutProfile {
            preset: StoredShortcutPreset::Sai2,
            ..ShortcutProfile::default()
        };
        let entries = profile.entries("en", "");
        let mirror = entries.iter().find(|e| e.id == "mirror").unwrap();
        assert_eq!(mirror.default_keys, "h");
        assert_eq!(mirror.keys, "h");
        assert!(!mirror.modified);

        profile.overrides.insert("mirror".into(), "f".into());
        let entries = profile.entries("en", "");
        let mirror = entries.iter().find(|e| e.id == "mirror").unwrap();
        assert_eq!(mirror.default_keys, "h");
        assert_eq!(mirror.keys, "f");
        assert!(mirror.modified);
    }

    #[test]
    fn format_shortcut_display_preserves_spaced_gestures_and_platform_styles() {
        assert_eq!(
            format_shortcut_display_for_host("Space + drag", true),
            "Space + drag"
        );
        assert_eq!(
            format_shortcut_display_for_host("Space + drag", false),
            "Space + drag"
        );
        assert_eq!(format_shortcut_display_for_host("cmd+z", true), "⌘Z");
        assert_eq!(format_shortcut_display_for_host("cmd+z", false), "Ctrl+Z");
        assert_eq!(format_shortcut_display_for_host("cmd+shift+z", true), "⌘⇧Z");
        assert_eq!(
            format_shortcut_display_for_host("cmd+shift+z", false),
            "Ctrl+Shift+Z"
        );
        assert_eq!(
            format_shortcut_display_for_host("Primary+Alt+← / →", true),
            "⌘⌥← / →"
        );
        assert_eq!(
            format_shortcut_display_for_host("Primary+Alt+← / →", false),
            "Ctrl+Alt+← / →"
        );
        assert_eq!(
            format_shortcut_display_for_host("Primary+drag", true),
            "⌘ + drag"
        );
        assert_eq!(
            format_shortcut_display_for_host("Primary+drag", false),
            "Ctrl + drag"
        );
        assert_eq!(
            format_lasso_modifier_label(&LassoModifier::Ctrl, true),
            "⌃ Control"
        );
        assert_eq!(
            format_lasso_modifier_label(&LassoModifier::Ctrl, false),
            "Ctrl"
        );
    }

    #[test]
    fn load_falls_back_when_lasso_modifiers_collide() {
        let dir = std::env::temp_dir().join(format!(
            "misarin2-shortcut-invalid-lasso-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let bad = br#"{"preset":"photoshop","overrides":{},"drag":"primary_alt","lasso":{"add":"shift","subtract":"shift"}}"#;
        std::fs::write(dir.join("shortcuts.json"), bad).unwrap();
        let loaded = ShortcutProfile::load(&dir);
        assert_eq!(loaded.lasso.add, LassoModifier::Shift);
        assert_eq!(loaded.lasso.subtract, LassoModifier::Alt);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn single_char_search_avoids_gesture_and_english_noise_and_lasso_modified_tracks_bindings() {
        let mut profile = ShortcutProfile::default();
        let l_hits = profile.entries("zh-Hans", "l");
        assert_eq!(l_hits.len(), 1);
        assert_eq!(l_hits[0].id, "tool_lasso");
        assert!(!l_hits[0].gesture_matched);
        assert!(!l_hits[0].modified);

        let b_hits = profile.entries("zh-Hans", "b");
        assert_eq!(b_hits.len(), 1);
        assert_eq!(b_hits[0].id, "tool_pen");
        assert!(!b_hits[0].gesture_matched);

        profile.lasso.subtract = LassoModifier::Ctrl;
        let lasso = profile
            .entries("zh-Hans", "")
            .into_iter()
            .find(|e| e.id == "tool_lasso")
            .unwrap();
        assert!(lasso.modified);
    }
}
