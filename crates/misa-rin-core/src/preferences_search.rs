use crate::shortcuts::ShortcutProfile;
use misa_rin_protocol::misarin::{
    PreferenceItemId, PreferenceSearchHit, PreferencesTab, ShortcutEntry,
};

pub(crate) struct PreferenceSearchOutput {
    pub all_hits: Vec<PreferenceSearchHit>,
    pub setting_hits: Vec<PreferenceSearchHit>,
    pub shortcut_entries: Vec<ShortcutEntry>,
}

pub(crate) enum ResolvedPreferenceTarget {
    Setting {
        tab: PreferencesTab,
        item: PreferenceItemId,
    },
    Shortcut {
        shortcut_id: String,
        label: String,
    },
}

struct SettingCatalogEntry {
    id: &'static str,
    item: PreferenceItemId,
    tab: PreferencesTab,
    /// Order: `[zh-Hans, zh-Hant, en, ja, ko]`
    titles: [&'static str; 5],
    /// Option labels, section titles, synonyms, and aliases (lowercase matched).
    keywords: &'static str,
}

const SHORTCUT_ID_PREFIX: &str = "shortcut:";

const TAB_LABELS: [(PreferencesTab, [&str; 5]); 6] = [
    (
        PreferencesTab::General,
        ["常规", "一般", "General", "一般", "일반"],
    ),
    (
        PreferencesTab::Canvas,
        ["画布", "畫布", "Canvas", "キャンバス", "캔버스"],
    ),
    (
        PreferencesTab::BrushStylus,
        [
            "笔刷与压感",
            "筆刷與壓感",
            "Brush & Stylus",
            "ブラシ・筆圧",
            "브러시 및 필압",
        ],
    ),
    (
        PreferencesTab::Shortcuts,
        ["快捷键", "快捷鍵", "Shortcuts", "ショートカット", "단축키"],
    ),
    (
        PreferencesTab::StorageDiagnostics,
        [
            "存储与诊断",
            "儲存與診斷",
            "Storage & Diagnostics",
            "ストレージ・診断",
            "저장소 및 진단",
        ],
    ),
    (
        PreferencesTab::RuntimeLogs,
        [
            "运行日志",
            "執行日誌",
            "Runtime Logs",
            "実行ログ",
            "실행 로그",
        ],
    ),
];

const SETTING_CATALOG: &[SettingCatalogEntry] = &[
    // --- General ---
    SettingCatalogEntry {
        id: "general.language",
        item: PreferenceItemId::InterfaceLanguage,
        tab: PreferencesTab::General,
        titles: [
            "界面语言",
            "介面語言",
            "Interface Language",
            "表示言語",
            "표시 언어",
        ],
        keywords: "语言与外观 語言與外觀 language locale i18n 中文 简体 繁體 英文 english japanese 日本語 korean 한국어 跟随系统 system",
    },
    SettingCatalogEntry {
        id: "general.theme_mode",
        item: PreferenceItemId::ThemeMode,
        tab: PreferencesTab::General,
        titles: [
            "主题模式",
            "主題模式",
            "Theme Mode",
            "テーマモード",
            "테마 모드",
        ],
        keywords: "语言与外观 語言與外觀 跟随系统 跟隨系統 浅色 淺色 深色 暗色 亮色 夜间 日间 配色 外观 theme appearance system light dark mode システム ライト ダーク 시스템 라이트 다크",
    },
    SettingCatalogEntry {
        id: "general.system_dynamic_color",
        item: PreferenceItemId::SystemDynamicColor,
        tab: PreferencesTab::General,
        titles: [
            "系统动态配色",
            "系統動態配色",
            "System Dynamic Color",
            "システム動的配色",
            "시스템 동적 색상",
        ],
        keywords: "语言与外观 語言與外觀 动态配色 動態配色 系统配色 系統配色 主题色 主題色 壁纸 壁紙 暗房 灰阶 material md3 dynamic color wallpaper accent theme system 動的配色 ダイナミックカラー 동적 색상 시스템 색상",
    },
    SettingCatalogEntry {
        id: "general.dark_tone",
        item: PreferenceItemId::DarkThemeTone,
        tab: PreferencesTab::General,
        titles: [
            "深色明度预设",
            "深色明度預設",
            "Dark Preset",
            "ダーク明度",
            "다크 명도 프리셋",
        ],
        keywords: "语言与外观 深石墨 均衡灰 柔光灰 灰阶 灰度 暗色 色调 主题 tone preset deep graphite balanced gray soft neutral 深黒 標準灰 딥 그라파이트 균형 그레이 소프트 그레이",
    },
    SettingCatalogEntry {
        id: "general.dark_brightness",
        item: PreferenceItemId::DarkBrightness,
        tab: PreferencesTab::General,
        titles: [
            "深色界面亮度",
            "深色介面亮度",
            "Dark Brightness",
            "ダーク UI 明度",
            "다크 UI 밝기",
        ],
        keywords: "语言与外观 亮度 明度 曝光 暗度 界面亮度 ui brightness luminance dark",
    },
    SettingCatalogEntry {
        id: "general.exit_confirm_mode",
        item: PreferenceItemId::ExitConfirmMode,
        tab: PreferencesTab::General,
        titles: [
            "退出时未保存询问",
            "退出時未儲存詢問",
            "Unsaved Exit Prompt",
            "終了時の未保存確認",
            "종료 시 미저장 확인",
        ],
        keywords: "应用行为 應用行為 退出 关闭 關閉 未保存 未儲存 询问 詢問 提示 确认 確認 不询问 不詢問 当前画布 目前畫布 所有画布 exit quit close unsaved confirm prompt save never current all canvas 終了 未保存 確認 종료 미저장 확인",
    },
    SettingCatalogEntry {
        id: "general.show_tooltips",
        item: PreferenceItemId::ShowTooltips,
        tab: PreferencesTab::General,
        titles: [
            "显示悬停提示",
            "顯示懸停提示",
            "Show Hover Tooltips",
            "ホバーツールチップを表示",
            "호버 툴팁 표시",
        ],
        keywords: "应用行为 應用行為 悬停 懸停 提示 浮層 浮层 提示卡 提示卡片 显示提示 顯示提示 关闭提示 關閉提示 tooltip tooltips hover hint ホバー ツールチップ 호버 툴팁",
    },
    SettingCatalogEntry {
        id: "general.perf_hud",
        item: PreferenceItemId::PerfOverlay,
        tab: PreferencesTab::General,
        titles: [
            "性能与笔迹延迟浮层",
            "效能與筆跡延遲浮層",
            "Performance & Latency HUD",
            "パフォーマンス表示",
            "성능 및 지연 오버레이",
        ],
        keywords: "性能与扩展 效能與擴充 fps 帧率 幀率 延迟 延遲 监控 浮层 性能 hud performance latency overlay frame",
    },
    SettingCatalogEntry {
        id: "general.plugins",
        item: PreferenceItemId::PluginManager,
        tab: PreferencesTab::General,
        titles: ["扩展插件", "擴充外掛", "Plugins", "プラグイン", "플러그인"],
        keywords: "性能与扩展 效能與擴充 打开插件管理 開啟外掛管理 插件 扩展 外挂 商店 plugin manager extension addon",
    },
    // --- Canvas ---
    SettingCatalogEntry {
        id: "canvas.presets",
        item: PreferenceItemId::CanvasPresets,
        tab: PreferencesTab::Canvas,
        titles: [
            "常用画幅",
            "常用畫幅",
            "Common Presets",
            "定番サイズ",
            "자주 쓰는 규격",
        ],
        keywords: "默认新建画布 預設新建畫布 尺寸 大小 分辨率 1920 1080 2480 3508 a4 2048 3840 2160 4k 1080p fhd size preset resolution default new canvas",
    },
    SettingCatalogEntry {
        id: "canvas.default_width",
        item: PreferenceItemId::DefaultCanvasWidth,
        tab: PreferencesTab::Canvas,
        titles: [
            "默认宽度",
            "預設寬度",
            "Default Width",
            "既定幅",
            "기본 너비",
        ],
        keywords: "默认新建画布 尺寸 像素 宽 px width size default new canvas",
    },
    SettingCatalogEntry {
        id: "canvas.default_height",
        item: PreferenceItemId::DefaultCanvasHeight,
        tab: PreferencesTab::Canvas,
        titles: [
            "默认高度",
            "預設高度",
            "Default Height",
            "既定高さ",
            "기본 높이",
        ],
        keywords: "默认新建画布 尺寸 像素 高 px height size default new canvas",
    },
    SettingCatalogEntry {
        id: "canvas.default_background",
        item: PreferenceItemId::DefaultCanvasBackground,
        tab: PreferencesTab::Canvas,
        titles: [
            "默认背景",
            "預設背景",
            "Default Background",
            "既定の背景",
            "기본 배경",
        ],
        keywords: "画布与渲染 畫布與渲染 纯白 純白 透明 棋盘格 中灰 暗灰 白色 灰色 背景色 alpha transparent checkerboard white gray dark bg background 白 グレー 濃灰 흰색 투명 회색 어두운 회색",
    },
    SettingCatalogEntry {
        id: "canvas.filter_mode",
        item: PreferenceItemId::CanvasFilterMode,
        tab: PreferencesTab::Canvas,
        titles: [
            "缩放过滤模式",
            "縮放過濾模式",
            "Scaling Filter",
            "拡大縮小補間",
            "확대/축소 필터",
        ],
        keywords: "画布与渲染 畫布與渲染 智能 智慧 平滑 最邻近 最鄰近 像素风 像素画 锯齿 抗锯齿 插值 采样 滤波 渲染 smart smooth nearest pixel bilinear sampling filter rendering スマート スムーズ ニアレスト 스마트 부드럽게 최근접",
    },
    // --- Brush & Stylus ---
    SettingCatalogEntry {
        id: "brush.pressure_lab",
        item: PreferenceItemId::PressureLab,
        tab: PreferencesTab::BrushStylus,
        titles: [
            "双联压感校准台",
            "雙聯筆壓校準台",
            "Dual Pressure Workbench",
            "筆圧キャリブレーション台",
            "듀얼 필압 보정 작업대",
        ],
        keywords: "压感曲线 筆壓曲線 试画 試畫 校准 校準 铅笔 鉛筆 赛璐璐 賽璐珞 水墨 轻手 輕手 线性 線性 重手 硬笔 硬筆 笔宽 倾角 壓感 curve gamma test pad pencil cel ink light linear heavy firm tilt calibration workbench",
    },
    SettingCatalogEntry {
        id: "brush.pressure_gamma",
        item: PreferenceItemId::PressureCurveGamma,
        tab: PreferencesTab::BrushStylus,
        titles: [
            "压感曲线 Gamma",
            "筆壓曲線 Gamma",
            "Pressure Curve Gamma",
            "筆圧カーブ Gamma",
            "필압 커브 Gamma",
        ],
        keywords: "压感 筆壓 曲线 曲線 伽马 伽瑪 灵敏度 力度 手感 pressure curve gamma sensitivity stylus pen",
    },
    SettingCatalogEntry {
        id: "brush.enable_pressure",
        item: PreferenceItemId::EnablePressure,
        tab: PreferencesTab::BrushStylus,
        titles: [
            "启用压感",
            "啟用筆壓",
            "Enable Pressure",
            "筆圧を有効化",
            "필압 사용",
        ],
        keywords: "压感 筆壓 数位板 手写笔 开关 enable stylus pen pressure tablet",
    },
    SettingCatalogEntry {
        id: "brush.cursor_follows_pressure",
        item: PreferenceItemId::BrushCursorFollowsPressure,
        tab: PreferencesTab::BrushStylus,
        titles: [
            "画笔光标跟随压感",
            "畫筆游標跟隨筆壓",
            "Brush Cursor Follows Pressure",
            "ブラシカーソルが筆圧に追従",
            "브러시 커서 필압 추종",
        ],
        keywords: "光标 游標 笔刷 筆刷 笔尖 笔压 筆壓 直径 直徑 大小 压力 壓感 跟随 跟隨 实时 即時 圆环 圓環 cursor brush outline ring diameter size pressure follow live",
    },
    SettingCatalogEntry {
        id: "brush.touch_drawing",
        item: PreferenceItemId::FingerTouchDrawing,
        tab: PreferencesTab::BrushStylus,
        titles: [
            "允许手指触控绘制",
            "允許手指觸控繪製",
            "Finger Touch Drawing",
            "指での描画を許可",
            "손가락 터치 그리기",
        ],
        keywords: "手指 触控 觸控 触摸 觸摸 防误触 ipad 平板 finger touch drawing palm rejection",
    },
    SettingCatalogEntry {
        id: "brush.block_ui_touch_while_drawing",
        item: PreferenceItemId::BlockUiTouchWhileDrawing,
        tab: PreferencesTab::BrushStylus,
        titles: [
            "作画时屏蔽界面触控",
            "作畫時屏蔽介面觸控",
            "Block UI Touch While Drawing",
            "描画中UIタッチ無効",
            "그리기 중 UI 터치 차단",
        ],
        keywords: "防误触 误触 手掌 屏蔽 按键 界面 触控 悬停 ipad surface 平板 palm rejection block ui touch hover drawing",
    },
    SettingCatalogEntry {
        id: "brush.touch_action_bar",
        item: PreferenceItemId::TouchActionBar,
        tab: PreferencesTab::BrushStylus,
        titles: [
            "触屏快捷浮钮",
            "觸控快捷浮鈕",
            "Touch Quick Actions",
            "タッチ操作ボタン",
            "터치 빠른 버튼",
        ],
        keywords: "触屏 觸控 触摸 快捷 浮钮 悬浮 按钮 取消选区 多选 曲线笔 钢笔 shift alt ctrl 平板 ipad surface touch floating action bar",
    },
    SettingCatalogEntry {
        id: "brush.simulate_pressure",
        item: PreferenceItemId::SimulatePressure,
        tab: PreferencesTab::BrushStylus,
        titles: [
            "模拟压感",
            "模擬筆壓",
            "Simulate Pressure",
            "疑似筆圧",
            "가상 필압",
        ],
        keywords: "虚拟压感 虛擬筆壓 鼠标压感 滑鼠筆壓 笔锋 筆鋒 尖端 速度 simulate virtual mouse pressure taper",
    },
    SettingCatalogEntry {
        id: "brush.custom_tip",
        item: PreferenceItemId::CustomBrushTip,
        tab: PreferencesTab::BrushStylus,
        titles: [
            "自定义笔尖",
            "自訂筆尖",
            "Custom Brush Tip",
            "カスタム筆先",
            "사용자 지정 브러시 팁",
        ],
        keywords: "导入自定义笔尖 匯入自訂筆尖 笔刷形状 筆刷形狀 svg png 图片 纹理 import custom brush tip shape texture",
    },
    // --- Shortcuts ---
    SettingCatalogEntry {
        id: "shortcuts.brush_drag",
        item: PreferenceItemId::BrushDragResize,
        tab: PreferencesTab::Shortcuts,
        titles: [
            "画布拖动调笔刷",
            "畫布拖曳調筆刷",
            "Canvas Brush Resize",
            "ドラッグでブラシサイズ",
            "캔버스 드래그 브러시 조절",
        ],
        keywords: "快捷键 快捷鍵 拖动 拖曳 笔刷大小 筆刷大小 修饰键 修飾鍵 cmd ctrl alt opt option shift ⌘ ⌥ ⇧ 关闭 brush drag resize modifier shortcut",
    },
    SettingCatalogEntry {
        id: "shortcuts.profile_actions",
        item: PreferenceItemId::ShortcutProfileActions,
        tab: PreferencesTab::Shortcuts,
        titles: [
            "快捷键方案",
            "快捷鍵配置",
            "Shortcut Profile",
            "ショートカット設定",
            "단축키 프로필",
        ],
        keywords: "快捷键 快捷鍵 导入方案 匯入配置 导出方案 匯出配置 恢复默认 恢復預設 键位 热键 熱鍵 json import export reset keymap hotkeys binding",
    },
    // --- Storage & Diagnostics ---
    SettingCatalogEntry {
        id: "storage.history_limit",
        item: PreferenceItemId::UndoHistoryLimit,
        tab: PreferencesTab::StorageDiagnostics,
        titles: [
            "撤销上限",
            "還原上限",
            "Undo Limit",
            "取り消し上限",
            "실행 취소 한도",
        ],
        keywords: "历史与自动保存 歷史與自動儲存 撤销 還原 撤回 重做 历史记录 步数 内存 undo redo history limit steps memory",
    },
    SettingCatalogEntry {
        id: "storage.autosave_threshold",
        item: PreferenceItemId::AutosaveCleanupThreshold,
        tab: PreferencesTab::StorageDiagnostics,
        titles: [
            "自动保存清理阈值",
            "自動儲存清理門檻",
            "Autosave Threshold",
            "自動保存しきい値",
            "자동 저장 정리 기준",
        ],
        keywords: "历史与自动保存 歷史與自動儲存 自动保存 自動儲存 清理 阈值 門檻 磁盘 空间 mb autosave cleanup threshold storage disk",
    },
    SettingCatalogEntry {
        id: "storage.autosave_usage",
        item: PreferenceItemId::AutosaveStorageUsage,
        tab: PreferencesTab::StorageDiagnostics,
        titles: [
            "自动保存占用",
            "自動儲存佔用",
            "Autosave Usage",
            "自動保存使用量",
            "자동 저장 용량",
        ],
        keywords: "历史与自动保存 歷史與自動儲存 立即清理 占用 空間 空间 缓存 清理 autosave usage clean up storage disk space",
    },
    SettingCatalogEntry {
        id: "storage.stylus_diagnostics",
        item: PreferenceItemId::StylusDiagnostics,
        tab: PreferencesTab::StorageDiagnostics,
        titles: [
            "手写板诊断",
            "手寫板診斷",
            "Stylus Diagnostics",
            "ペンタブレット診断",
            "태블릿 진단",
        ],
        keywords: "手写板 数位板 壓感 压感 诊断 診斷 日志 日誌 清空日志 终端 调试 事件 wacom huion xp-pen tablet stylus pen diagnostics log terminal debug",
    },
    SettingCatalogEntry {
        id: "storage.render_diagnostics",
        item: PreferenceItemId::RenderDiagnostics,
        tab: PreferencesTab::StorageDiagnostics,
        titles: [
            "渲染诊断",
            "渲染診斷",
            "Rendering Diagnostics",
            "レンダリング診断",
            "렌더링 진단",
        ],
        keywords: "渲染 诊断 診斷 平台 呈现后端 呈現後端 后端 後端 帧率 幀率 帧间隔 幀間隔 笔迹延迟 筆跡延遲 画布修订 畫布修訂 缩放 縮放 cpu fps gpu metal direct3d d3d11 d2d webgl cairo gsk canvas render rendering presentation backend frame interval latency revision diagnostics debug レンダリング プラットフォーム バックエンド フレームレート 遅延 렌더링 플랫폼 백엔드 프레임 지연",
    },
    // --- Runtime Logs ---
    SettingCatalogEntry {
        id: "runtime.logs",
        item: PreferenceItemId::RuntimeLogs,
        tab: PreferencesTab::RuntimeLogs,
        titles: [
            "运行日志",
            "執行日誌",
            "Runtime Logs",
            "実行ログ",
            "실행 로그",
        ],
        keywords: "运行日志 執行日誌 日志 日誌 调试 除錯 诊断 診斷 错误 錯誤 警告 导出日志 匯出日誌 复制日志 複製日誌 清空日志 runtime log logs console terminal debug trace info warn error export copy diagnostics 実行ログ ログ 診断 デバッグ エラー 警告 書き出し コピー 실행 로그 디버그 오류 경고 내보내기 복사",
    },
];

pub(crate) fn locale_index(locale: &str) -> usize {
    match locale {
        "zh-Hans" => 0,
        "zh-Hant" => 1,
        "ja" => 3,
        "ko" => 4,
        _ => 2,
    }
}

pub(crate) fn tab_label(tab: &PreferencesTab, locale: &str) -> &'static str {
    let idx = locale_index(locale);
    TAB_LABELS
        .iter()
        .find(|(t, _)| t == tab)
        .map(|(_, labels)| labels[idx])
        .unwrap_or("General")
}

fn tab_all_labels_lower(tab: &PreferencesTab) -> String {
    TAB_LABELS
        .iter()
        .find(|(t, _)| t == tab)
        .map(|(_, labels)| labels.join(" ").to_lowercase())
        .unwrap_or_default()
}

pub(crate) fn normalize_query_token(token: &str) -> String {
    token
        .trim()
        .to_lowercase()
        .replace('⌘', "cmd")
        .replace('⌥', "alt")
        .replace('⇧', "shift")
        .replace("ctrl+", "cmd+")
        .replace("option", "alt")
        .replace("opt+", "alt+")
}

fn format_shortcut_display(keys: &str) -> String {
    let apple = cfg!(target_vendor = "apple");
    keys.split('+')
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "cmd" => {
                if apple {
                    "⌘".to_string()
                } else {
                    "Ctrl".to_string()
                }
            }
            "ctrl" => "Ctrl".to_string(),
            "alt" => {
                if apple {
                    "⌥".to_string()
                } else {
                    "Alt".to_string()
                }
            }
            "shift" => {
                if apple {
                    "⇧".to_string()
                } else {
                    "Shift".to_string()
                }
            }
            other if other.len() == 1 => other.to_ascii_uppercase(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join(if apple { "" } else { "+" })
}

fn score_setting(
    entry: &SettingCatalogEntry,
    lang: usize,
    raw_query_lower: &str,
    tokens: &[String],
) -> Option<i32> {
    let local_title = entry.titles[lang].to_lowercase();
    let all_titles = entry.titles.join(" ").to_lowercase();
    let keywords = entry.keywords.to_lowercase();
    let tab_text = tab_all_labels_lower(&entry.tab);

    let mut score = 0i32;

    for token in tokens {
        if local_title.contains(token.as_str()) {
            score += 40;
        } else if all_titles.contains(token.as_str()) {
            score += 30;
        } else if keywords.contains(token.as_str()) {
            score += 20;
        } else if tab_text.contains(token.as_str()) {
            score += 6;
        } else {
            return None;
        }
    }

    if local_title == raw_query_lower {
        score += 120;
    } else if local_title.starts_with(raw_query_lower) {
        score += 60;
    } else if local_title.contains(raw_query_lower) {
        score += 35;
    } else if all_titles.contains(raw_query_lower) {
        score += 25;
    } else if keywords.contains(raw_query_lower) {
        score += 15;
    }

    Some(score)
}

pub(crate) fn search_preferences(
    locale: &str,
    query: &str,
    shortcut_profile: &ShortcutProfile,
) -> PreferenceSearchOutput {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return PreferenceSearchOutput {
            all_hits: Vec::new(),
            setting_hits: Vec::new(),
            shortcut_entries: Vec::new(),
        };
    }

    let lang = locale_index(locale);
    let raw_query_lower = normalize_query_token(trimmed);
    let tokens: Vec<String> = trimmed
        .split_whitespace()
        .map(normalize_query_token)
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return PreferenceSearchOutput {
            all_hits: Vec::new(),
            setting_hits: Vec::new(),
            shortcut_entries: Vec::new(),
        };
    }

    let mut scored_settings: Vec<(i32, usize, PreferenceSearchHit)> = SETTING_CATALOG
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| {
            let score = score_setting(entry, lang, &raw_query_lower, &tokens)?;
            Some((
                score,
                idx,
                PreferenceSearchHit {
                    id: entry.id.to_string(),
                    title: entry.titles[lang].to_string(),
                    category_label: tab_label(&entry.tab, locale).to_string(),
                    tab: entry.tab.clone(),
                    item: entry.item.clone(),
                    shortcut_id: String::new(),
                    show_section_header: false,
                },
            ))
        })
        .collect();

    scored_settings.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    // Group right-pane setting hits by tab (ordered by each tab's best relevance score,
    // then tab order; within each tab ordered by item relevance score) so consecutive hits
    // in the same category share a single section header instead of repeating it per row.
    let mut tab_groups: Vec<(
        i32,
        usize,
        PreferencesTab,
        Vec<(i32, usize, PreferenceSearchHit)>,
    )> = Vec::new();
    for (score, idx, hit) in &scored_settings {
        if let Some(group) = tab_groups.iter_mut().find(|g| g.2 == hit.tab) {
            if *score > group.0 {
                group.0 = *score;
            }
            group.3.push((*score, *idx, hit.clone()));
        } else {
            tab_groups.push((
                *score,
                *idx,
                hit.tab.clone(),
                vec![(*score, *idx, hit.clone())],
            ));
        }
    }
    tab_groups.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut setting_hits: Vec<PreferenceSearchHit> = Vec::with_capacity(scored_settings.len());
    for (_, _, _, mut items) in tab_groups {
        items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (group_idx, (_, _, mut hit)) in items.into_iter().enumerate() {
            hit.show_section_header = group_idx == 0;
            setting_hits.push(hit);
        }
    }

    let scored_shortcuts = shortcut_profile.search_multilocale(locale, &raw_query_lower, &tokens);
    let shortcut_tab_name = tab_label(&PreferencesTab::Shortcuts, locale);
    let shortcut_entries: Vec<ShortcutEntry> = scored_shortcuts
        .iter()
        .map(|(_, entry)| entry.clone())
        .collect();

    // Merge setting hits and shortcut hits by score for the left sidebar quick-reveal list.
    let mut merged: Vec<(i32, usize, PreferenceSearchHit)> =
        Vec::with_capacity(scored_settings.len() + scored_shortcuts.len());
    for (score, idx, hit) in scored_settings {
        merged.push((score, idx, hit));
    }
    let offset = SETTING_CATALOG.len();
    for (idx, (score, entry)) in scored_shortcuts.into_iter().enumerate() {
        let cat_label = if entry.keys.is_empty() {
            shortcut_tab_name.to_string()
        } else {
            format!(
                "{shortcut_tab_name} · {}",
                format_shortcut_display(&entry.keys)
            )
        };
        merged.push((
            score,
            offset + idx,
            PreferenceSearchHit {
                id: format!("{SHORTCUT_ID_PREFIX}{}", entry.id),
                title: entry.label,
                category_label: cat_label,
                tab: PreferencesTab::Shortcuts,
                item: PreferenceItemId::ShortcutCommand,
                shortcut_id: entry.id,
                show_section_header: false,
            },
        ));
    }
    merged.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let all_hits = merged.into_iter().map(|(_, _, hit)| hit).collect();

    PreferenceSearchOutput {
        all_hits,
        setting_hits,
        shortcut_entries,
    }
}

pub(crate) fn resolve_preference_target(
    item_id: &str,
    locale: &str,
    shortcut_profile: &ShortcutProfile,
) -> Option<ResolvedPreferenceTarget> {
    let shortcut_id = if item_id == "shortcuts.lasso_gestures" {
        Some("tool_lasso")
    } else {
        item_id.strip_prefix(SHORTCUT_ID_PREFIX)
    };
    if let Some(cmd_id) = shortcut_id {
        let label = shortcut_profile.label_for(cmd_id, locale)?;
        return Some(ResolvedPreferenceTarget::Shortcut {
            shortcut_id: cmd_id.to_string(),
            label: label.to_string(),
        });
    }
    SETTING_CATALOG
        .iter()
        .find(|entry| entry.id == item_id)
        .map(|entry| ResolvedPreferenceTarget::Setting {
            tab: entry.tab.clone(),
            item: entry.item.clone(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_concrete_settings_by_title_and_options() {
        let profile = ShortcutProfile::default();

        let res = search_preferences("zh-Hans", "透明", &profile);
        assert!(
            res.setting_hits
                .iter()
                .any(|h| h.item == PreferenceItemId::DefaultCanvasBackground),
            "searching '透明' should find DefaultCanvasBackground, got: {:?}",
            res.setting_hits.iter().map(|h| &h.id).collect::<Vec<_>>()
        );

        let res = search_preferences("zh-Hans", "gamma", &profile);
        assert!(
            res.setting_hits
                .iter()
                .any(|h| h.item == PreferenceItemId::PressureCurveGamma)
        );
        assert!(
            res.setting_hits
                .iter()
                .any(|h| h.item == PreferenceItemId::PressureLab)
        );

        let res = search_preferences("zh-Hans", "最邻近", &profile);
        assert_eq!(res.setting_hits.len(), 1);
        assert_eq!(res.setting_hits[0].item, PreferenceItemId::CanvasFilterMode);

        let res = search_preferences("en", "fps", &profile);
        assert!(
            res.setting_hits
                .iter()
                .any(|h| h.item == PreferenceItemId::PerfOverlay)
        );

        let res = search_preferences("zh-Hans", "深色 亮度", &profile);
        assert_eq!(res.setting_hits[0].item, PreferenceItemId::DarkBrightness);

        let res = search_preferences("zh-Hans", "动态配色", &profile);
        assert_eq!(
            res.setting_hits[0].item,
            PreferenceItemId::SystemDynamicColor
        );

        let res = search_preferences("en", "dynamic color", &profile);
        assert_eq!(
            res.setting_hits[0].item,
            PreferenceItemId::SystemDynamicColor
        );

        let res = search_preferences("zh-Hans", "4k", &profile);
        assert!(
            res.setting_hits
                .iter()
                .any(|h| h.item == PreferenceItemId::CanvasPresets)
        );
    }

    #[test]
    fn searches_shortcut_commands_by_name_and_keys() {
        let profile = ShortcutProfile::default();

        let res = search_preferences("zh-Hans", "自由变换", &profile);
        assert!(
            res.shortcut_entries
                .iter()
                .any(|e| e.id == "mb_free_transform")
        );
        assert!(
            res.all_hits
                .iter()
                .any(|h| h.id == "shortcut:mb_free_transform")
        );

        let res = search_preferences("zh-Hans", "cmd+t", &profile);
        assert!(
            res.shortcut_entries
                .iter()
                .any(|e| e.id == "mb_free_transform")
        );

        let res = search_preferences("zh-Hans", "ctrl+t", &profile);
        assert!(
            res.shortcut_entries
                .iter()
                .any(|e| e.id == "mb_free_transform")
        );

        let res = search_preferences("zh-Hans", "油漆桶", &profile);
        assert!(res.shortcut_entries.iter().any(|e| e.id == "tool_bucket"));

        let res = search_preferences("zh-Hans", "[", &profile);
        assert!(res.shortcut_entries.iter().any(|e| e.id == "brush_smaller"));
    }

    #[test]
    fn category_search_still_returns_all_concrete_items_in_category() {
        let profile = ShortcutProfile::default();
        let res = search_preferences("zh-Hans", "画布", &profile);
        let items: Vec<_> = res.setting_hits.iter().map(|h| h.item.clone()).collect();
        assert!(items.contains(&PreferenceItemId::CanvasPresets));
        assert!(items.contains(&PreferenceItemId::DefaultCanvasWidth));
        assert!(items.contains(&PreferenceItemId::DefaultCanvasHeight));
        assert!(items.contains(&PreferenceItemId::DefaultCanvasBackground));
        assert!(items.contains(&PreferenceItemId::CanvasFilterMode));
        // Grouping invariant: each tab appears as one contiguous block with show_section_header
        // true only on the first item of that tab.
        let mut seen_tabs: Vec<PreferencesTab> = Vec::new();
        for (idx, hit) in res.setting_hits.iter().enumerate() {
            let is_new_tab = idx == 0 || res.setting_hits[idx - 1].tab != hit.tab;
            assert_eq!(hit.show_section_header, is_new_tab);
            if is_new_tab {
                assert!(
                    !seen_tabs.contains(&hit.tab),
                    "tab {:?} should be grouped contiguously",
                    hit.tab
                );
                seen_tabs.push(hit.tab.clone());
            }
        }
    }

    #[test]
    fn resolves_both_standard_items_and_shortcuts() {
        let profile = ShortcutProfile::default();
        match resolve_preference_target("brush.simulate_pressure", "zh-Hans", &profile) {
            Some(ResolvedPreferenceTarget::Setting { tab, item }) => {
                assert_eq!(tab, PreferencesTab::BrushStylus);
                assert_eq!(item, PreferenceItemId::SimulatePressure);
            }
            _ => panic!("expected BrushStylus / SimulatePressure"),
        }

        match resolve_preference_target("shortcut:tool_eraser", "zh-Hans", &profile) {
            Some(ResolvedPreferenceTarget::Shortcut { shortcut_id, label }) => {
                assert_eq!(shortcut_id, "tool_eraser");
                assert_eq!(label, "橡皮擦");
            }
            _ => panic!("expected shortcut target"),
        }

        match resolve_preference_target("storage.render_diagnostics", "zh-Hans", &profile) {
            Some(ResolvedPreferenceTarget::Setting { tab, item }) => {
                assert_eq!(tab, PreferencesTab::StorageDiagnostics);
                assert_eq!(item, PreferenceItemId::RenderDiagnostics);
            }
            _ => panic!("expected StorageDiagnostics / RenderDiagnostics"),
        }
    }

    #[test]
    fn searches_render_diagnostics_across_locales_and_keywords() {
        let profile = ShortcutProfile::default();
        for (locale, query) in [
            ("zh-Hans", "渲染诊断"),
            ("en", "render"),
            ("en", "backend"),
            ("en", "fps"),
            ("ja", "レンダリング診断"),
            ("ko", "렌더링 진단"),
        ] {
            let res = search_preferences(locale, query, &profile);
            let hit = res
                .setting_hits
                .iter()
                .find(|h| h.item == PreferenceItemId::RenderDiagnostics);
            assert!(
                hit.is_some(),
                "searching ({locale}, {query:?}) should hit RenderDiagnostics, got: {:?}",
                res.setting_hits.iter().map(|h| &h.id).collect::<Vec<_>>()
            );
            assert_eq!(hit.unwrap().tab, PreferencesTab::StorageDiagnostics);
        }
    }

    #[test]
    fn searches_brush_cursor_follows_pressure_across_locales_and_keywords() {
        let profile = ShortcutProfile::default();
        for (locale, query) in [
            ("zh-Hans", "光标跟随压感"),
            ("zh-Hans", "画笔光标"),
            ("en", "cursor"),
            ("en", "brush outline"),
            ("ja", "筆圧に追従"),
            ("ko", "필압 추종"),
        ] {
            let res = search_preferences(locale, query, &profile);
            let hit = res
                .setting_hits
                .iter()
                .find(|h| h.item == PreferenceItemId::BrushCursorFollowsPressure);
            assert!(
                hit.is_some(),
                "searching ({locale}, {query:?}) should hit BrushCursorFollowsPressure, got: {:?}",
                res.setting_hits.iter().map(|h| &h.id).collect::<Vec<_>>()
            );
            assert_eq!(hit.unwrap().tab, PreferencesTab::BrushStylus);
        }
    }

    #[test]
    fn searches_show_tooltips_across_locales_and_keywords() {
        let profile = ShortcutProfile::default();
        for (locale, query) in [
            ("zh-Hans", "悬停提示"),
            ("zh-Hans", "显示悬停提示"),
            ("en", "tooltip"),
            ("en", "tooltips"),
            ("ja", "ホバーツールチップ"),
            ("ko", "호버 툴팁"),
        ] {
            let res = search_preferences(locale, query, &profile);
            let hit = res
                .setting_hits
                .iter()
                .find(|h| h.item == PreferenceItemId::ShowTooltips);
            assert!(
                hit.is_some(),
                "searching ({locale}, {query:?}) should hit ShowTooltips, got: {:?}",
                res.setting_hits.iter().map(|h| &h.id).collect::<Vec<_>>()
            );
            assert_eq!(hit.unwrap().tab, PreferencesTab::General);
        }

        match resolve_preference_target("general.show_tooltips", "zh-Hans", &profile) {
            Some(ResolvedPreferenceTarget::Setting { tab, item }) => {
                assert_eq!(tab, PreferencesTab::General);
                assert_eq!(item, PreferenceItemId::ShowTooltips);
            }
            _ => panic!("expected General / ShowTooltips"),
        }
    }
}
