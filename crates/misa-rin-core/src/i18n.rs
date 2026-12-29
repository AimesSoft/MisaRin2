//! Centralized 5-language (`zh-Hans`, `zh-Hant`, `en`, `ja`, `ko`) engine localization.
//!
//! Static UI strings in `misa-rin-ui` are enforced at compile time by Bern's `tr!` macro.
//! Dynamic runtime strings generated inside `misa-rin-core` (default canvas/layer names,
//! built-in palette swatches, 3D reference poses/animations/buttons, filter names,
//! action defaults, and status/error notices) route through this module so every message
//! supports all 5 locales exhaustively.

use misa_rin_protocol::misarin::FilterKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    ZhHans,
    ZhHant,
    En,
    Ja,
    Ko,
}

impl Locale {
    pub const ALL: [Locale; 5] = [
        Locale::ZhHans,
        Locale::ZhHant,
        Locale::En,
        Locale::Ja,
        Locale::Ko,
    ];

    pub fn from_tag(tag: &str) -> Self {
        let norm = tag.trim().replace('-', "_").to_ascii_lowercase();
        if norm.starts_with("zh_hant")
            || norm.starts_with("zh_tw")
            || norm.starts_with("zh_hk")
            || norm.starts_with("zh_mo")
        {
            Self::ZhHant
        } else if norm.starts_with("zh") {
            Self::ZhHans
        } else if norm.starts_with("ja") {
            Self::Ja
        } else if norm.starts_with("ko") {
            Self::Ko
        } else if norm.starts_with("en") {
            Self::En
        } else {
            Self::ZhHans
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::ZhHans => "zh-Hans",
            Self::ZhHant => "zh-Hant",
            Self::En => "en",
            Self::Ja => "ja",
            Self::Ko => "ko",
        }
    }

    #[inline]
    pub fn pick(
        self,
        zh_hans: &'static str,
        zh_hant: &'static str,
        en: &'static str,
        ja: &'static str,
        ko: &'static str,
    ) -> &'static str {
        match self {
            Self::ZhHans => zh_hans,
            Self::ZhHant => zh_hant,
            Self::En => en,
            Self::Ja => ja,
            Self::Ko => ko,
        }
    }
}

#[inline]
pub fn t5(
    locale_tag: &str,
    zh_hans: &'static str,
    zh_hant: &'static str,
    en: &'static str,
    ja: &'static str,
    ko: &'static str,
) -> &'static str {
    Locale::from_tag(locale_tag).pick(zh_hans, zh_hant, en, ja, ko)
}

// =============================================================================
// Canvas & Layer default names (generated at creation time in the active locale)
// =============================================================================

pub fn untitled_canvas_title(locale_tag: &str, index: usize) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("未命名画布 {index}"),
        Locale::ZhHant => format!("未命名畫布 {index}"),
        Locale::En => format!("Untitled Canvas {index}"),
        Locale::Ja => format!("名称未設定キャンバス {index}"),
        Locale::Ko => format!("제목 없는 캔버스 {index}"),
    }
}

pub fn default_background_layer_name(locale_tag: &str) -> &'static str {
    t5(locale_tag, "背景", "背景", "Background", "背景", "배경")
}

pub fn default_layer_name(locale_tag: &str, index: usize) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("图层 {index}"),
        Locale::ZhHant => format!("圖層 {index}"),
        Locale::En => format!("Layer {index}"),
        Locale::Ja => format!("レイヤー {index}"),
        Locale::Ko => format!("레이어 {index}"),
    }
}

pub fn default_layer_group_name(locale_tag: &str, index: usize) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("组 {index}"),
        Locale::ZhHant => format!("群組 {index}"),
        Locale::En => format!("Group {index}"),
        Locale::Ja => format!("グループ {index}"),
        Locale::Ko => format!("그룹 {index}"),
    }
}

pub fn layer_copy_name(locale_tag: &str, base: &str) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("{base} 副本"),
        Locale::ZhHant => format!("{base} 副本"),
        Locale::En => format!("{base} Copy"),
        Locale::Ja => format!("{base} コピー"),
        Locale::Ko => format!("{base} 사본"),
    }
}

pub fn pasted_layer_name(locale_tag: &str, index: usize) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("粘贴图层 {index}"),
        Locale::ZhHant => format!("貼上圖層 {index}"),
        Locale::En => format!("Pasted Layer {index}"),
        Locale::Ja => format!("貼り付けレイヤー {index}"),
        Locale::Ko => format!("붙여넣은 레이어 {index}"),
    }
}

pub fn clipboard_canvas_title(locale_tag: &str, index: usize) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("剪贴板画布 {index}"),
        Locale::ZhHant => format!("剪貼簿畫布 {index}"),
        Locale::En => format!("Clipboard Canvas {index}"),
        Locale::Ja => format!("クリップボードキャンバス {index}"),
        Locale::Ko => format!("클립보드 캔버스 {index}"),
    }
}

pub fn notice_clipboard_empty(locale_tag: &str) -> String {
    t5(
        locale_tag,
        "剪贴板中没有图像",
        "剪貼簿中沒有圖像",
        "No image in clipboard",
        "クリップボードに画像がありません",
        "클립보드에 이미지가 없습니다",
    )
    .to_string()
}

pub fn notice_new_canvas_from_clipboard(locale_tag: &str, width: u32, height: u32) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("已从剪贴板创建新画布 ({width} × {height})"),
        Locale::ZhHant => format!("已從剪貼簿建立新畫布 ({width} × {height})"),
        Locale::En => format!("Created new canvas from clipboard ({width} × {height})"),
        Locale::Ja => format!("クリップボードから新規キャンバスを作成しました ({width} × {height})"),
        Locale::Ko => format!("클립보드에서 새 캔버스를 만들었습니다 ({width} × {height})"),
    }
}

pub fn merged_layer_name(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "合并图层",
        "合併圖層",
        "Merged Layer",
        "結合レイヤー",
        "병합된 레이어",
    )
}

pub fn text_layer_default_name(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "文本图层",
        "文字圖層",
        "Text Layer",
        "テキストレイヤー",
        "텍스트 레이어",
    )
}

pub fn text_layer_titled_name(locale_tag: &str, preview: &str) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("文本: {preview}"),
        Locale::ZhHant => format!("文字: {preview}"),
        Locale::En => format!("Text: {preview}"),
        Locale::Ja => format!("テキスト: {preview}"),
        Locale::Ko => format!("텍스트: {preview}"),
    }
}

pub fn bedrock_bake_layer_name(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "Bedrock 3D 烘焙",
        "Bedrock 3D 烘焙",
        "Bedrock 3D Bake",
        "Bedrock 3D ベイク",
        "Bedrock 3D 베이크",
    )
}

pub fn anime_pose_layer_name(locale_tag: &str, pose_label: &str) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("二次元人偶 · {pose_label}"),
        Locale::ZhHant => format!("二次元人偶 · {pose_label}"),
        Locale::En => format!("Anime Figure · {pose_label}"),
        Locale::Ja => format!("アニメ素体 · {pose_label}"),
        Locale::Ko => format!("애니메 피규어 · {pose_label}"),
    }
}

pub fn handref_layer_name(locale_tag: &str, detail: &str) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("手部服装参考 · {detail}"),
        Locale::ZhHant => format!("手部服裝參考 · {detail}"),
        Locale::En => format!("HandRef · {detail}"),
        Locale::Ja => format!("手・衣装参考 · {detail}"),
        Locale::Ko => format!("HandRef · {detail}"),
    }
}

pub fn imported_image_layer_name(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "导入图像",
        "匯入影像",
        "Imported Image",
        "読み込み画像",
        "가져온 이미지",
    )
}

pub fn new_brush_default_name(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "新建笔刷",
        "新增筆刷",
        "New Brush",
        "新規ブラシ",
        "새 브러시",
    )
}

// =============================================================================
// Filter display names
// =============================================================================

pub fn filter_kind_name(kind: &FilterKind, locale_tag: &str) -> &'static str {
    let loc = Locale::from_tag(locale_tag);
    match kind {
        FilterKind::EdgeSoftening => loc.pick(
            "边缘柔化",
            "邊緣柔化",
            "Edge Softening",
            "エッジのぼかし",
            "가장자리 부드럽게",
        ),
        FilterKind::LineNarrow => loc.pick(
            "线条收窄",
            "線條收窄",
            "Line Narrowing",
            "線幅修正（細く）",
            "선 가늘게",
        ),
        FilterKind::FillExpand => loc.pick(
            "填色扩展",
            "填色擴展",
            "Fill Expansion",
            "塗り拡張",
            "채우기 확장",
        ),
        FilterKind::GaussianBlur => loc.pick(
            "高斯模糊",
            "高斯模糊",
            "Gaussian Blur",
            "ガウスぼかし",
            "가우시안 블러",
        ),
        FilterKind::LeakRemoval => loc.pick(
            "去除漏色",
            "去除漏色",
            "Leak Removal",
            "塗り残し除去",
            "색 번짐 제거",
        ),
        FilterKind::HueSaturation => loc.pick(
            "色相 / 饱和度",
            "色相 / 飽和度",
            "Hue / Saturation",
            "色相・彩度",
            "색조 / 채도",
        ),
        FilterKind::BrightnessContrast => loc.pick(
            "亮度 / 对比度",
            "亮度 / 對比度",
            "Brightness / Contrast",
            "明るさ・コントラスト",
            "밝기 / 대비",
        ),
        FilterKind::ColorRange => loc.pick(
            "色彩范围减色",
            "色彩範圍減色",
            "Color Range Posterize",
            "色域ポスタリゼーション",
            "색상 범위 포스터화",
        ),
        FilterKind::BlackWhite => loc.pick(
            "黑白调整",
            "黑白調整",
            "Black & White",
            "白黒調整",
            "흑백 조정",
        ),
        FilterKind::Binarize => loc.pick("二值化", "二值化", "Binarize", "2値化", "이진화"),
        FilterKind::ScanPaperDrawing => loc.pick(
            "提取线稿（扫描纸绘）",
            "提取線稿（掃描紙繪）",
            "Extract Line Art (Scan)",
            "線画抽出（紙スキャン）",
            "선화 추출 (스캔)",
        ),
        FilterKind::Invert => loc.pick(
            "颜色反相",
            "顏色反相",
            "Invert Colors",
            "階調の反転",
            "색상 반전",
        ),
    }
}

// =============================================================================
// Built-in palette cards & swatches
// =============================================================================

pub fn builtin_palette_card_name(id: &str, fallback: &str, locale_tag: &str) -> String {
    let loc = Locale::from_tag(locale_tag);
    match id {
        "builtin_basic" => loc
            .pick(
                "基础常用色",
                "基礎常用色",
                "Basic Colors",
                "基本カラー",
                "기본 색상",
            )
            .to_string(),
        "builtin_skin" => loc
            .pick(
                "人物肤色",
                "人物膚色",
                "Skin Tones",
                "肌色パレット",
                "인물 피부톤",
            )
            .to_string(),
        "builtin_cel_rgb" => loc
            .pick(
                "赛璐璐色线",
                "賽璐璐色線",
                "Cel Line Colors",
                "セル色トレス",
                "셀 선화 색상",
            )
            .to_string(),
        "builtin_grayscale" => loc
            .pick(
                "灰度阶",
                "灰階",
                "Grayscale",
                "グレースケール",
                "그레이스케일",
            )
            .to_string(),
        _ => fallback.to_string(),
    }
}

pub fn builtin_palette_swatch_name(
    card_id: &str,
    swatch_idx: usize,
    fallback: &str,
    locale_tag: &str,
) -> String {
    let loc = Locale::from_tag(locale_tag);
    match card_id {
        "builtin_basic" => match swatch_idx {
            0 => loc.pick("墨黑", "墨黑", "Ink Black", "墨黒", "먹검정"),
            1 => loc.pick("炭灰", "炭灰", "Charcoal", "チャコール", "차콜 그레이"),
            2 => loc.pick(
                "银灰",
                "銀灰",
                "Silver Gray",
                "シルバーグレー",
                "실버 그레이",
            ),
            3 => loc.pick(
                "纸白",
                "紙白",
                "Paper White",
                "ペーパーホワイト",
                "종이 흰색",
            ),
            4 => loc.pick("朱红", "朱紅", "Vermilion", "朱赤", "주홍"),
            5 => loc.pick("橘橙", "橘橙", "Tangerine", "オレンジ", "오렌지"),
            6 => loc.pick(
                "明黄",
                "明黃",
                "Bright Yellow",
                "ブライトイエロー",
                "밝은 노랑",
            ),
            7 => loc.pick("嫩绿", "嫩綠", "Lime Green", "ライムグリーン", "연두"),
            8 => loc.pick("翠绿", "翠綠", "Emerald", "エメラルド", "에메랄드"),
            9 => loc.pick("青碧", "青碧", "Teal", "ティール", "청록"),
            10 => loc.pick("天蓝", "天藍", "Sky Blue", "スカイブルー", "하늘색"),
            11 => loc.pick(
                "钴蓝",
                "鈷藍",
                "Cobalt Blue",
                "コバルトブルー",
                "코발트 블루",
            ),
            12 => loc.pick("靛紫", "靛紫", "Indigo", "インディゴ", "인디고"),
            13 => loc.pick("紫罗兰", "紫羅蘭", "Violet", "バイオレット", "바이올렛"),
            14 => loc.pick("玫粉", "玫粉", "Rose Pink", "ローズピンク", "로즈 핑크"),
            15 => loc.pick(
                "暖棕",
                "暖棕",
                "Warm Brown",
                "ウォームブラウン",
                "따뜻한 갈색",
            ),
            _ => return fallback.to_string(),
        }
        .to_string(),
        "builtin_skin" => match swatch_idx {
            0 => loc.pick(
                "瓷白高光",
                "瓷白高光",
                "Porcelain Highlight",
                "磁器ハイライト",
                "도자기 하이라이트",
            ),
            1 => loc.pick(
                "浅象牙",
                "淺象牙",
                "Light Ivory",
                "ライトアイボリー",
                "밝은 아이보리",
            ),
            2 => loc.pick(
                "暖白肤",
                "暖白膚",
                "Warm Fair",
                "ウォームフェア",
                "따뜻한 밝은 피부",
            ),
            3 => loc.pick(
                "自然肤",
                "自然膚",
                "Natural Skin",
                "ナチュラル肌",
                "자연 피부",
            ),
            4 => loc.pick(
                "腮红粉",
                "腮紅粉",
                "Blush Pink",
                "チークピンク",
                "블러셔 핑크",
            ),
            5 => loc.pick(
                "暖影一",
                "暖影一",
                "Warm Shadow 1",
                "暖色影 1",
                "따뜻한 그림자 1",
            ),
            6 => loc.pick(
                "暖影二",
                "暖影二",
                "Warm Shadow 2",
                "暖色影 2",
                "따뜻한 그림자 2",
            ),
            7 => loc.pick("玫瑰影", "玫瑰影", "Rose Shadow", "ローズ影", "로즈 그림자"),
            8 => loc.pick("小麦肤", "小麥膚", "Tan Skin", "小麦肌", "밀빛 피부"),
            9 => loc.pick(
                "健康棕",
                "健康棕",
                "Warm Bronze",
                "ヘルシーブラウン",
                "브론즈 피부",
            ),
            10 => loc.pick(
                "深肤影",
                "深膚影",
                "Deep Skin Shadow",
                "濃い肌影",
                "깊은 피부 그림자",
            ),
            11 => loc.pick(
                "深褐暗部",
                "深褐暗部",
                "Deep Umber Shadow",
                "濃茶アンバー影",
                "짙은 갈색 암부",
            ),
            _ => return fallback.to_string(),
        }
        .to_string(),
        "builtin_cel_rgb" => match swatch_idx {
            0 => loc.pick("赛璐璐红", "賽璐璐紅", "Cel Red", "セル赤", "셀 레드"),
            1 => loc.pick("赛璐璐绿", "賽璐璐綠", "Cel Green", "セル緑", "셀 그린"),
            2 => loc.pick("赛璐璐蓝", "賽璐璐藍", "Cel Blue", "セル青", "셀 블루"),
            _ => return fallback.to_string(),
        }
        .to_string(),
        _ => fallback.to_string(),
    }
}

// =============================================================================
// 3D floating card titles, buttons, Bedrock animations & Anime poses
// =============================================================================

pub fn floating_card_action_label(action_id: &str, fallback: &str, locale_tag: &str) -> String {
    let loc = Locale::from_tag(locale_tag);
    match action_id {
        "actions" => loc.pick("动作", "動作", "Actions", "アクション", "동작"),
        "studio" | "open_studio" => loc.pick("工作台", "工作台", "Studio", "スタジオ", "스튜디오"),
        "cycle_shading" => loc.pick("着色", "著色", "Shading", "シェーディング", "셰이딩"),
        "next_pose" => loc.pick("切姿势", "切姿勢", "Next Pose", "次のポーズ", "다음 포즈"),
        "refresh_texture" => loc.pick(
            "刷新贴图",
            "重新整理貼圖",
            "Refresh Texture",
            "テクスチャ更新",
            "텍스처 새로고침",
        ),
        "reset_camera" => loc.pick(
            "复位视角",
            "重設視角",
            "Reset Camera",
            "カメラリセット",
            "카메라 초기화",
        ),
        "bake" => loc.pick("烘焙", "烘焙", "Bake", "ベイク", "베이크"),
        "toggle_six_view" => loc.pick("六视图", "六視圖", "Six Views", "六面図", "6면도"),
        "close" => loc.pick("关闭", "關閉", "Close", "閉じる", "닫기"),
        _ => return fallback.to_string(),
    }
    .to_string()
}

pub fn bedrock_model_title(kind: &str, locale_tag: &str) -> &'static str {
    let loc = Locale::from_tag(locale_tag);
    match kind {
        "steve" => loc.pick(
            "Steve 模型",
            "Steve 模型",
            "Steve Model",
            "Steve モデル",
            "Steve 모델",
        ),
        "alex" => loc.pick(
            "Alex 模型",
            "Alex 模型",
            "Alex Model",
            "Alex モデル",
            "Alex 모델",
        ),
        "cube" => loc.pick(
            "方块模型",
            "方塊模型",
            "Cube Model",
            "ブロックモデル",
            "큐브 모델",
        ),
        _ => loc.pick(
            "自定义模型",
            "自訂模型",
            "Custom Model",
            "カスタムモデル",
            "사용자 모델",
        ),
    }
}

pub fn bedrock_no_animation_label(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "无动作",
        "無動作",
        "No Pose",
        "ポーズなし",
        "동작 없음",
    )
}

pub fn anime_pose_card_title(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "二次元人偶参考",
        "二次元人偶參考",
        "Anime Figure Ref",
        "アニメ素体リファレンス",
        "애니메 피규어 참고",
    )
}

pub fn handref_card_title(
    subject: &misa_rin_protocol::misarin::HandRefSubject,
    locale_tag: &str,
) -> &'static str {
    use misa_rin_protocol::misarin::HandRefSubject;
    let loc = Locale::from_tag(locale_tag);
    match subject {
        HandRefSubject::Hands => loc.pick(
            "手部 3D 参考",
            "手部 3D 參考",
            "Hand 3D Ref",
            "手 3D リファレンス",
            "손 3D 참고",
        ),
        HandRefSubject::Upper => loc.pick(
            "上装褶皱参考",
            "上裝褶皺參考",
            "Upper Garment Ref",
            "上半身衣装参考",
            "상의 주름 참고",
        ),
        HandRefSubject::Lower => loc.pick(
            "下装褶皱参考",
            "下裝褶皺參考",
            "Lower Garment Ref",
            "下半身衣装参考",
            "하의 주름 참고",
        ),
    }
}

pub fn handref_shading_label(
    mode: &misa_rin_protocol::misarin::HandRefShadingMode,
    locale_tag: &str,
) -> &'static str {
    use misa_rin_protocol::misarin::HandRefShadingMode;
    let loc = Locale::from_tag(locale_tag);
    match mode {
        HandRefShadingMode::Skin => loc.pick("写实光照", "寫實光照", "Skin", "スキン", "스킨"),
        HandRefShadingMode::Notan => {
            loc.pick("二分光影", "二分光影", "Notan", "二階調", "이분명암")
        }
        HandRefShadingMode::LineArt => loc.pick("纯净线稿", "純淨線稿", "Line Art", "線画", "선화"),
    }
}

pub fn handref_torso_preset_name(preset_id: &str, locale_tag: &str) -> &'static str {
    let loc = Locale::from_tag(locale_tag);
    match preset_id.trim() {
        "stand" => loc.pick("自然站姿", "自然站姿", "Stand", "立ち", "서기"),
        "akimbo" => loc.pick("叉腰", "叉腰", "Akimbo", "腰に手", "허리에 손"),
        "hold" => loc.pick("双臂怀抱", "雙臂懷抱", "Hold", "抱える", "안기"),
        "reach" => loc.pick("伸手前探", "伸手前探", "Reach", "手を伸ばす", "손 뻗기"),
        "raise" => loc.pick("高举手臂", "高舉手臂", "Raise", "腕を上げる", "팔 들기"),
        "twist" => loc.pick("转体扭腰", "轉體扭腰", "Twist", "ひねり", "몸 비틀기"),
        "upright" => loc.pick("直立站姿", "直立站姿", "Upright", "直立", "직립"),
        "sit" => loc.pick("正坐", "正坐", "Sit", "座り", "앉기"),
        "kneesTogether" => loc.pick(
            "并膝坐",
            "並膝坐",
            "Knees Together",
            "膝閉じ座り",
            "무릎 모으기",
        ),
        "squat" => loc.pick("蹲姿", "蹲姿", "Squat", "しゃがみ", "쪼그리기"),
        "wSit" => loc.pick("鸭子坐", "鴨子坐", "W-Sit", "ぺたん座り", "W자 앉기"),
        "seiza" => loc.pick("跪坐", "跪坐", "Seiza", "正座", "무릎 꿇기"),
        _ => loc.pick("自定义", "自訂", "Custom", "カスタム", "사용자 지정"),
    }
}

pub fn cube3d_card_title(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "3D 艺术字",
        "3D 藝術字",
        "3D Typography",
        "3D タイポグラフィ",
        "3D 타이포그래피",
    )
}

pub fn anime_pose_name(pose_id: &str, locale_tag: &str) -> Option<&'static str> {
    let loc = Locale::from_tag(locale_tag);
    let label = match pose_id.trim() {
        "stand_natural" => loc.pick(
            "自然站姿",
            "自然站姿",
            "Natural Stand",
            "自然立ち",
            "자연스러운 서기",
        ),
        "hands_on_hips" => loc.pick(
            "叉腰立绘",
            "叉腰立繪",
            "Hands on Hips",
            "腰に手",
            "허리에 손",
        ),
        "look_back" => loc.pick(
            "回眸侧看",
            "回眸側看",
            "Look Back",
            "振り返り",
            "뒤돌아보기",
        ),
        "reach_camera" => loc.pick(
            "向镜头伸手",
            "向鏡頭伸手",
            "Reach Camera",
            "カメラへ手を伸ばす",
            "카메라로 손 뻗기",
        ),
        "sit_cute" => loc.pick(
            "坐姿托腮",
            "坐姿托腮",
            "Cute Sit",
            "頬杖座り",
            "턱 괴고 앉기",
        ),
        "jump_dynamic" => loc.pick(
            "轻盈跳跃",
            "輕盈跳躍",
            "Dynamic Jump",
            "軽やかジャンプ",
            "가벼운 점프",
        ),
        "lean_forward" => loc.pick(
            "俯身贴近",
            "俯身貼近",
            "Lean Forward",
            "前傾ポーズ",
            "앞으로 숙이기",
        ),
        "bend_over" => loc.pick(
            "俯身前倾",
            "俯身前傾",
            "Deep Bend",
            "深い前屈",
            "깊게 숙이기",
        ),
        "stretch_back" => loc.pick(
            "后仰伸懒腰",
            "後仰伸懶腰",
            "Back Stretch",
            "背伸び",
            "기지개 펴기",
        ),
        "t_pose" => loc.pick(
            "标准 A-Pose",
            "標準 A-Pose",
            "Standard A-Pose",
            "標準 Aポーズ",
            "표준 A-포즈",
        ),
        _ => return None,
    };
    Some(label)
}

pub fn anime_bust_preset_name(preset_id: &str, locale_tag: &str) -> Option<&'static str> {
    let loc = Locale::from_tag(locale_tag);
    let label = match preset_id.trim() {
        "flat" => loc.pick("平胸", "平胸", "Flat", "フラット", "슬림"),
        "petite" => loc.pick("纤细", "纖細", "Petite", "控えめ", "아담"),
        "standard" => loc.pick("标准", "標準", "Standard", "標準", "표준"),
        "full" => loc.pick("丰满", "豐滿", "Full", "豊満", "풍만"),
        "voluptuous" => loc.pick("夸张巨乳", "誇張巨乳", "Voluptuous", "グラマー", "글래머"),
        "exaggerated" => loc.pick("超乳", "超乳", "Exaggerated", "超乳", "초거유"),
        _ => return None,
    };
    Some(label)
}

pub fn anime_body_morph_name(morph_id: &str, locale_tag: &str) -> Option<&'static str> {
    let loc = Locale::from_tag(locale_tag);
    let label = match morph_id.trim() {
        "waist_size" => loc.pick("腰围", "腰圍", "Waist Size", "ウエスト", "허리 둘레"),
        "hip_width" => loc.pick("臀宽", "臀寬", "Hip Width", "ヒップ幅", "골반 너비"),
        "thigh_thickness" => loc.pick(
            "大腿粗细",
            "大腿粗細",
            "Thigh Thickness",
            "太ももの太さ",
            "허벅지 굵기",
        ),
        "calf_thickness" => loc.pick(
            "小腿粗细",
            "小腿粗細",
            "Calf Thickness",
            "ふくらはぎの太さ",
            "종아리 굵기",
        ),
        _ => return None,
    };
    Some(label)
}

pub fn format_sun_time_localized(hours: f64, locale_tag: &str) -> String {
    let h_clamped = hours.clamp(5.0, 20.0);
    let hh = h_clamped.floor() as u32;
    let mm = (((h_clamped - hh as f64) * 60.0).round() as u32).min(59);
    let loc = Locale::from_tag(locale_tag);
    let period = if h_clamped < 7.5 {
        loc.pick("晨曦", "晨曦", "Dawn", "夜明け", "새벽")
    } else if h_clamped < 11.5 {
        loc.pick("上午", "上午", "Morning", "午前", "오전")
    } else if h_clamped < 14.5 {
        loc.pick("正午", "正午", "Noon", "正午", "정오")
    } else if h_clamped < 16.8 {
        loc.pick("午后", "午後", "Afternoon", "午後", "오후")
    } else if h_clamped < 19.0 {
        loc.pick("日落", "日落", "Sunset", "夕暮れ", "노을")
    } else {
        loc.pick("暮光", "暮光", "Twilight", "薄暮", "황혼")
    };
    format!("{hh:02}:{mm:02} · {period}")
}

/// 5-language lookup for all 42 built-in Minecraft Bedrock poses & animations.
pub fn bedrock_builtin_animation_name(
    raw_id: &str,
    locale_tag: &str,
) -> Option<(&'static str, u32)> {
    let loc = Locale::from_tag(locale_tag);
    let (label, order) = match raw_id.trim() {
        // 28 static poses (0..=27)
        "animation.dfsteve_armor.default_pose" => {
            (loc.pick("站立", "站立", "Standing", "立ち", "서기"), 0)
        }
        "animation.dfsteve_armor.kawaii" => (loc.pick("坐", "坐", "Sitting", "座り", "앉기"), 1),
        "animation.dfsteve_armor.solemn_pose" => {
            (loc.pick("肃立", "肅立", "Solemn", "直立", "차렷"), 2)
        }
        "animation.dfsteve_armor.brandish_pose" => (
            loc.pick("挥舞", "揮舞", "Brandish", "振りかざし", "휘두르기"),
            3,
        ),
        "animation.dfsteve_armor.honor_pose" => {
            (loc.pick("荣耀", "榮耀", "Honor", "敬意", "영예"), 4)
        }
        "animation.dfsteve_armor.entertain_pose" => {
            (loc.pick("拥抱", "擁抱", "Hug", "ハグ", "포옹"), 5)
        }
        "animation.dfsteve_armor.salute_pose" => {
            (loc.pick("欢迎", "歡迎", "Welcome", "歓迎", "환영"), 6)
        }
        "animation.dfsteve_armor.zombie_pose" => {
            (loc.pick("僵尸", "殭屍", "Zombie", "ゾンビ", "좀비"), 7)
        }
        "animation.dfsteve_armor.cancan_a_pose" => (
            loc.pick("康康舞 A", "康康舞 A", "Can-Can A", "カンカン A", "캉캉 A"),
            8,
        ),
        "animation.dfsteve_armor.cancan_b_pose" => (
            loc.pick("康康舞 B", "康康舞 B", "Can-Can B", "カンカン B", "캉캉 B"),
            9,
        ),
        "animation.dfsteve_armor.hero_pose" => {
            (loc.pick("英雄", "英雄", "Hero", "ヒーロー", "영웅"), 10)
        }
        "animation.dfsteve_armor.athena_pose" => (
            loc.pick("雅典娜", "雅典娜", "Athena", "アテナ", "아테나"),
            11,
        ),
        "animation.dfsteve_armor.wiggle" => (
            loc.pick("立正", "立正", "Attention", "気をつけ", "부동자세"),
            12,
        ),
        "animation.dfsteve_armor.riposte_pose" => (
            loc.pick("耍酷", "耍酷", "Cool Pose", "キメポーズ", "멋짐 포즈"),
            13,
        ),
        "animation.dfsteve_armor.qitao_pose" => (
            loc.pick("卖萌", "賣萌", "Cute Pose", "あざとい", "귀여운 포즈"),
            14,
        ),
        "animation.dfsteve_armor.hello_pose" => (
            loc.pick("打招呼", "打招呼", "Wave Hello", "あいさつ", "인사"),
            15,
        ),
        "animation.dfsteve_armor.jojo_pose" => (
            loc.pick(
                "JOJO 立",
                "JOJO 立",
                "JOJO Pose",
                "ジョジョ立ち",
                "죠죠 포즈",
            ),
            16,
        ),
        "animation.dfsteve_armor.dontstop_pose" => (
            loc.pick(
                "不要停下来",
                "不要停下來",
                "Don't Stop",
                "止まるんじゃねえぞ",
                "멈추지 마",
            ),
            17,
        ),
        "animation.dfsteve_armor.bata_pose" => (
            loc.pick(
                "异议！！",
                "異議！！",
                "Objection!!",
                "異議あり！！",
                "이의 있음!!",
            ),
            18,
        ),
        "animation.dfsteve_armor.sneak_pose" => (
            loc.pick("潜行", "潛行", "Sneak", "スニーク", "웅크리기"),
            19,
        ),
        "animation.dfsteve_armor.sleep_pose" => {
            (loc.pick("睡觉", "睡覺", "Sleep", "睡眠", "수면"), 20)
        }
        "animation.dfsteve_armor.sleep2_pose" => (
            loc.pick("侧躺", "側躺", "Side Lie", "横寝", "옆으로 눕기"),
            21,
        ),
        "animation.dfsteve_armor.houbunjump_pose" => (
            loc.pick(
                "芳文跳",
                "芳文跳",
                "Kirara Jump",
                "きららジャンプ",
                "키라라 점프",
            ),
            22,
        ),
        "animation.dfsteve_armor.yee_pose" => (
            loc.pick(
                "四脚着地",
                "四腳著地",
                "All Fours",
                "四つん這い",
                "네 발 자세",
            ),
            23,
        ),
        "animation.dfsteve_armor.run_pose" => (
            loc.pick("奔跑", "奔跑", "Sprint Pose", "ダッシュ", "달리기 포즈"),
            24,
        ),
        "animation.dfsteve_armor.saber_pose" => {
            (loc.pick("拔剑", "拔劍", "Draw Sword", "抜刀", "발도"), 25)
        }
        "animation.dfsteve_armor.dame" => (loc.pick("拦截", "攔截", "Block", "制止", "제지"), 26),
        "animation.dfsteve_armor.down" => (
            loc.pick(
                "后仰撑地",
                "後仰撐地",
                "Lean Back",
                "仰け反り",
                "뒤로 젖히기",
            ),
            27,
        ),
        // 14 loop animations (100..=113)
        "animation.dfsteve_armor.move" => {
            (loc.pick("奔跑", "奔跑", "Run Loop", "走る", "달리기"), 100)
        }
        "animation.dfsteve_armor.stop" => {
            (loc.pick("立正", "立正", "Idle Loop", "待機", "대기"), 101)
        }
        "animation.armor.swim" => (loc.pick("游泳", "游泳", "Swim", "泳ぐ", "수영"), 102),
        "animation.armor.shoot" => (loc.pick("射击", "射擊", "Aim & Shoot", "射撃", "사격"), 103),
        "animation.dfsteve_armor.anime_sneak" => (
            loc.pick("潜行", "潛行", "Sneak Walk", "スニーク歩行", "웅크려 걷기"),
            104,
        ),
        "animation.dfsteve_armor.anime_eat" => (
            loc.pick("吃东西", "吃東西", "Eating", "食べる", "먹기"),
            105,
        ),
        "animation.dfsteve_armor.anime_omedetou" => {
            (loc.pick("鼓掌", "鼓掌", "Clapping", "拍手", "박수"), 106)
        }
        "animation.dfsteve_armor.anime_agree" => (
            loc.pick("点头", "點頭", "Nodding", "うなずく", "끄덕이기"),
            107,
        ),
        "animation.dfsteve_armor.anime_disagree" => (
            loc.pick("摇头", "搖頭", "Head Shake", "首を振る", "고개 젓기"),
            108,
        ),
        "animation.dfsteve_armor.anime_loop" => (
            loc.pick("大风车", "大風車", "Windmill", "風車回転", "풍차 돌기"),
            109,
        ),
        "animation.dfsteve_armor.anime_hunbunjump" => (
            loc.pick(
                "芳文跳",
                "芳文跳",
                "Kirara Jump Loop",
                "きららジャンプ",
                "키라라 점프",
            ),
            110,
        ),
        "animation.dfsteve_armor.anime_nani" => (
            loc.pick("上下转", "上下轉", "Vertical Flip", "縦回転", "상하 회전"),
            111,
        ),
        "animation.dfsteve_armor.anime_nani2" => (
            loc.pick("左右转", "左右轉", "Horizontal Spin", "横回転", "좌우 회전"),
            112,
        ),
        "animation.dfsteve_armor.anime_head" => (
            loc.pick("分头行动", "分頭行動", "Head Spin", "首回転", "머리 회전"),
            113,
        ),
        _ => return None,
    };
    Some((label, order))
}

// =============================================================================
// Actions & common notices
// =============================================================================

pub fn default_action_set_name(locale_tag: &str, index: usize) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("动作组 {index}"),
        Locale::ZhHant => format!("動作組 {index}"),
        Locale::En => format!("Action Set {index}"),
        Locale::Ja => format!("アクションセット {index}"),
        Locale::Ko => format!("액션 세트 {index}"),
    }
}

pub fn default_action_name(locale_tag: &str, index: usize) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("动作 {index}"),
        Locale::ZhHant => format!("動作 {index}"),
        Locale::En => format!("Action {index}"),
        Locale::Ja => format!("アクション {index}"),
        Locale::Ko => format!("액션 {index}"),
    }
}

pub fn builtin_action_set_name(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "默认动作",
        "預設動作",
        "Default Actions",
        "デフォルトアクション",
        "기본 액션",
    )
}

pub fn builtin_action_name(action_id: &str, fallback: &str, locale_tag: &str) -> String {
    let loc = Locale::from_tag(locale_tag);
    match action_id {
        "builtin_soft_glow" => loc.pick(
            "柔和柔光",
            "柔和柔光",
            "Soft Glow",
            "ソフトグロウ",
            "부드러운 글로우",
        ),
        "builtin_bw_contrast" => loc.pick(
            "黑白高反差",
            "黑白高反差",
            "B&W High Contrast",
            "白黒ハイコントラスト",
            "흑백 고대비",
        ),
        "builtin_lineart_extract" => loc.pick(
            "一键提取线稿",
            "一鍵提取線稿",
            "Extract Line Art",
            "ワンクリック線画抽出",
            "원클릭 선화 추출",
        ),
        "builtin_cel_prep" => loc.pick(
            "赛璐璐起稿",
            "賽璐璐起稿",
            "Cel Prep",
            "セル下準備",
            "셀 밑작업",
        ),
        _ => return fallback.to_string(),
    }
    .to_string()
}

pub fn notice_new_canvas_created(locale_tag: &str, w: u32, h: u32) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("已新建画布 ({w}×{h})"),
        Locale::ZhHant => format!("已新建畫布 ({w}×{h})"),
        Locale::En => format!("Created canvas ({w}×{h})"),
        Locale::Ja => format!("新規キャンバスを作成しました ({w}×{h})"),
        Locale::Ko => format!("새 캔버스를 만들었습니다 ({w}×{h})"),
    }
}

pub fn notice_text_layer_rasterize_required(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "当前为文本图层，请先栅格化图层后再绘制",
        "目前為文字圖層，請先點陣化圖層後再繪製",
        "This is a text layer. Rasterize it before painting.",
        "テキストレイヤーです。描画前にラスタライズしてください。",
        "텍스트 레이어입니다. 그리기 전에 래스터화하세요.",
    )
}

pub fn notice_layer_locked(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "当前图层已锁定，无法编辑",
        "目前圖層已鎖定，無法編輯",
        "The active layer is locked.",
        "現在のレイヤーはロックされています。",
        "현재 레이어가 잠겨 있어 편집할 수 없습니다.",
    )
}

pub fn err_keep_at_least_one_layer(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "至少需要保留一个图层",
        "至少需要保留一個圖層",
        "At least one layer must remain.",
        "少なくとも1つのレイヤーが必要です。",
        "최소 하나의 레이어가 필요합니다.",
    )
}

pub fn err_cannot_merge_bottom_layer(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "最底层无法向下合并",
        "最底層無法向下合併",
        "Cannot merge down from the bottom layer.",
        "最下位レイヤーは下に結合できません。",
        "최하위 레이어는 아래로 병합할 수 없습니다.",
    )
}

pub fn notice_transform_applied(locale_tag: &str) -> &'static str {
    t5(
        locale_tag,
        "已应用自由变换",
        "已套用自由變形",
        "Free transform applied",
        "自由変形を適用しました",
        "자유 변형을 적용했습니다",
    )
}

pub fn notice_baked_to_layer(locale_tag: &str, name: &str) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("已烘焙至画布图层「{name}」"),
        Locale::ZhHant => format!("已烘焙至畫布圖層「{name}」"),
        Locale::En => format!("Baked to layer \"{name}\""),
        Locale::Ja => format!("レイヤー「{name}」にベイクしました"),
        Locale::Ko => format!("레이어 \"{name}\"에 베이크했습니다"),
    }
}

pub fn notice_inserted_to_layer(locale_tag: &str, name: &str) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("已插入画布图层「{name}」"),
        Locale::ZhHant => format!("已插入畫布圖層「{name}」"),
        Locale::En => format!("Inserted layer \"{name}\""),
        Locale::Ja => format!("レイヤー「{name}」を挿入しました"),
        Locale::Ko => format!("레이어 \"{name}\"을(를) 삽입했습니다"),
    }
}

pub fn notice_opened_project(locale_tag: &str, title: &str) -> String {
    match Locale::from_tag(locale_tag) {
        Locale::ZhHans => format!("已打开工程: {title}"),
        Locale::ZhHant => format!("已開啟專案: {title}"),
        Locale::En => format!("Opened project: {title}"),
        Locale::Ja => format!("プロジェクトを開きました: {title}"),
        Locale::Ko => format!("프로젝트 열림: {title}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_five_locales_produce_valid_default_names() {
        for loc in Locale::ALL {
            let tag = loc.tag();
            assert!(!untitled_canvas_title(tag, 1).is_empty());
            assert!(!default_background_layer_name(tag).is_empty());
            assert!(!default_layer_name(tag, 2).is_empty());
            assert!(!layer_copy_name(tag, "A").is_empty());
            assert!(!pasted_layer_name(tag, 3).is_empty());
            assert!(!merged_layer_name(tag).is_empty());
            assert!(!text_layer_default_name(tag).is_empty());
            assert!(!new_brush_default_name(tag).is_empty());
            assert!(!format_sun_time_localized(10.5, tag).is_empty());
            assert!(anime_pose_name("stand_natural", tag).is_some());
            assert!(
                bedrock_builtin_animation_name("animation.dfsteve_armor.default_pose", tag)
                    .is_some()
            );
            assert!(!builtin_palette_swatch_name("builtin_basic", 0, "x", tag).is_empty());
            assert!(!builtin_palette_swatch_name("builtin_skin", 0, "x", tag).is_empty());
        }
        assert_eq!(default_background_layer_name("en"), "Background");
        assert_eq!(default_layer_name("en", 2), "Layer 2");
        assert_eq!(untitled_canvas_title("en", 1), "Untitled Canvas 1");
        assert_eq!(default_layer_name("ja", 2), "レイヤー 2");
        assert_eq!(default_layer_name("ko", 2), "레이어 2");
        assert_eq!(default_layer_name("zh-Hant", 2), "圖層 2");
    }
}
