use crate::core_state::{CoreState, MOD_ALT, MOD_APPLE_HOST, MOD_CTRL, MOD_META, MOD_SHIFT};
use bern::{CommandError, storage::Store};
use misa_rin_protocol::misarin::{BrushDragBinding, ShortcutEntry, ShortcutKeys, ShortcutPreset};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

struct Binding {
    id: &'static str,
    keys: &'static str,
    labels: [&'static str; 5],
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
    tool_curve_pen, "c", ["曲线笔", "曲線筆", "Curve Brush", "曲線ブラシ", "곡선 브러시"];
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

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ShortcutProfile {
    #[serde(default)]
    pub(crate) preset: StoredShortcutPreset,
    overrides: BTreeMap<String, String>,
    #[serde(with = "StoredDragBinding")]
    pub(crate) drag: BrushDragBinding,
}

impl Default for ShortcutProfile {
    fn default() -> Self {
        Self {
            preset: StoredShortcutPreset::Photoshop,
            overrides: BTreeMap::new(),
            drag: BrushDragBinding::PrimaryAlt,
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
        profile_store(root)
            .read("shortcuts.json")
            .ok()
            .flatten()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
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

    pub(crate) fn entries(&self, locale: &str, query: &str) -> Vec<ShortcutEntry> {
        let query = query.trim().to_lowercase();
        let lang = label_index(locale);
        COMMANDS
            .iter()
            .filter_map(|command| {
                let default_keys = self.default_keys_for(command.id, command.keys);
                let keys = self.keys_for(command.id, command.keys);
                let label = command.labels[lang];
                (label.to_lowercase().contains(&query) || keys.contains(&query)).then(|| {
                    ShortcutEntry {
                        id: command.id.into(),
                        label: label.into(),
                        keys: keys.into(),
                        default_keys: default_keys.into(),
                        modified: keys != default_keys,
                    }
                })
            })
            .collect()
    }

    pub(crate) fn label_for(&self, id: &str, locale: &str) -> Option<&'static str> {
        let lang = label_index(locale);
        COMMANDS
            .iter()
            .find(|cmd| cmd.id == id)
            .map(|cmd| cmd.labels[lang])
    }

    pub(crate) fn search_multilocale(
        &self,
        locale: &str,
        raw_query_lower: &str,
        tokens: &[String],
    ) -> Vec<(i32, ShortcutEntry)> {
        let lang = label_index(locale);
        let mut results: Vec<(i32, usize, ShortcutEntry)> = COMMANDS
            .iter()
            .enumerate()
            .filter_map(|(idx, command)| {
                let default_keys = self.default_keys_for(command.id, command.keys);
                let keys = self.keys_for(command.id, command.keys);
                let keys_lower = keys.to_lowercase();
                let default_keys_lower = default_keys.to_lowercase();
                let local_label = command.labels[lang];
                let local_lower = local_label.to_lowercase();
                let all_labels_lower = command.labels.join(" ").to_lowercase();

                let mut score = 0i32;
                for token in tokens {
                    if local_lower.contains(token.as_str()) {
                        score += 36;
                    } else if all_labels_lower.contains(token.as_str()) {
                        score += 26;
                    } else if keys_lower == token.as_str() || default_keys_lower == token.as_str() {
                        score += 50;
                    } else if token.len() >= 2
                        && (keys_lower.contains(token.as_str())
                            || default_keys_lower.contains(token.as_str()))
                    {
                        score += 24;
                    } else {
                        return None;
                    }
                }

                if local_lower == raw_query_lower || keys_lower == raw_query_lower {
                    score += 100;
                } else if local_lower.starts_with(raw_query_lower) {
                    score += 45;
                } else if local_lower.contains(raw_query_lower) {
                    score += 25;
                }

                Some((
                    score,
                    idx,
                    ShortcutEntry {
                        id: command.id.into(),
                        label: local_label.into(),
                        keys: keys.into(),
                        default_keys: default_keys.into(),
                        modified: keys != default_keys,
                    },
                ))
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
            overrides: BTreeMap::new(),
            drag: BrushDragBinding::PrimaryAlt,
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
        for (id, keys) in &mut profile.overrides {
            if !COMMANDS.iter().any(|cmd| cmd.id == id) {
                return Err(CommandError::new("unknown_shortcut", id.as_str()));
            }
            if !keys.is_empty() {
                *keys = bern::shortcut::parse_shortcut(keys)
                    .map_err(|e| CommandError::new("invalid_shortcut", e))?;
            }
        }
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
    fn all_four_shortcut_presets_are_valid_conflict_free_and_respect_reserved_keys() {
        assert_eq!(COMMANDS.len(), 60, "expected 60 shortcut commands");

        for preset in ALL_PRESETS {
            let profile = ShortcutProfile {
                preset,
                overrides: BTreeMap::new(),
                drag: BrushDragBinding::PrimaryAlt,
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
            overrides: BTreeMap::new(),
            drag: BrushDragBinding::PrimaryAlt,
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
}
