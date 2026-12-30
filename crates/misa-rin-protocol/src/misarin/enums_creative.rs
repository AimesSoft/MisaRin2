//! Creative & workflow enums: timelapse, anime pose, HandRef, plugins, and actions.

use bern::prelude::*;

/// Timelapse recording / export resolution preset (max long edge).
#[value]
pub enum TimelapseResolution {
    #[label(tr! { "zh-Hans" => "720p", "zh-Hant" => "720p", "en" => "720p", "ja" => "720p", "ko" => "720p" })]
    P720,
    #[label(tr! { "zh-Hans" => "1080p", "zh-Hant" => "1080p", "en" => "1080p", "ja" => "1080p", "ko" => "1080p" })]
    P1080,
    #[label(tr! { "zh-Hans" => "2K", "zh-Hant" => "2K", "en" => "2K", "ja" => "2K", "ko" => "2K" })]
    K2,
}

/// Current phase of an in-flight timelapse video export.
#[value]
pub enum TimelapseExportStage {
    #[label(tr! { "zh-Hans" => "", "zh-Hant" => "", "en" => "", "ja" => "", "ko" => "" })]
    Idle,
    #[label(tr! { "zh-Hans" => "读取帧流", "zh-Hant" => "讀取影格串流", "en" => "Preparing frames", "ja" => "フレーム読み込み中", "ko" => "프레임 읽는 중" })]
    Preparing,
    #[label(tr! { "zh-Hans" => "编码视频", "zh-Hant" => "編碼影片", "en" => "Encoding video", "ja" => "動画をエンコード中", "ko" => "비디오 인코딩 중" })]
    Encoding,
    #[label(tr! { "zh-Hans" => "封装 MP4", "zh-Hant" => "封裝 MP4", "en" => "Finalizing MP4", "ja" => "MP4 を書き出し中", "ko" => "MP4 마무리 중" })]
    Muxing,
    #[label(tr! { "zh-Hans" => "保存到相册", "zh-Hant" => "儲存至相簿", "en" => "Saving to Photos", "ja" => "写真に保存中", "ko" => "사진에 저장 중" })]
    SavingPhotos,
}

/// Target duration preset when exporting timelapse video.
#[value]
pub enum TimelapseDurationPreset {
    #[label(tr! { "zh-Hans" => "15 秒", "zh-Hant" => "15 秒", "en" => "15s", "ja" => "15秒", "ko" => "15초" })]
    Sec15,
    #[label(tr! { "zh-Hans" => "30 秒", "zh-Hant" => "30 秒", "en" => "30s", "ja" => "30秒", "ko" => "30초" })]
    Sec30,
    #[label(tr! { "zh-Hans" => "60 秒", "zh-Hant" => "60 秒", "en" => "60s", "ja" => "60秒", "ko" => "60초" })]
    Sec60,
    #[label(tr! { "zh-Hans" => "全长", "zh-Hant" => "全長", "en" => "Full", "ja" => "全長", "ko" => "전체" })]
    Full,
}

/// Output video frame aspect ratio.
#[value]
pub enum TimelapseAspectRatio {
    #[label(tr! { "zh-Hans" => "原画幅", "zh-Hant" => "原畫幅", "en" => "Original", "ja" => "原寸比", "ko" => "원본 비율" })]
    Original,
    #[label(tr! { "zh-Hans" => "16:9 横屏", "zh-Hant" => "16:9 橫屏", "en" => "16:9", "ja" => "16:9 横", "ko" => "16:9 가로" })]
    Landscape16x9,
    #[label(tr! { "zh-Hans" => "9:16 竖屏", "zh-Hant" => "9:16 豎屏", "en" => "9:16", "ja" => "9:16 縦", "ko" => "9:16 세로" })]
    Portrait9x16,
}

/// Minimal layer list HUD placement inside exported timelapse video.
#[value]
pub enum TimelapseLayerHudPosition {
    #[label(tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" })]
    Off,
    #[label(tr! { "zh-Hans" => "左侧", "zh-Hant" => "左側", "en" => "Left", "ja" => "左", "ko" => "왼쪽" })]
    Left,
    #[label(tr! { "zh-Hans" => "右侧", "zh-Hant" => "右側", "en" => "Right", "ja" => "右", "ko" => "오른쪽" })]
    Right,
    #[label(tr! { "zh-Hans" => "左上角", "zh-Hant" => "左上角", "en" => "Top Left", "ja" => "左上", "ko" => "좌상단" })]
    TopLeft,
    #[label(tr! { "zh-Hans" => "右上角", "zh-Hant" => "右上角", "en" => "Top Right", "ja" => "右上", "ko" => "우상단" })]
    TopRight,
    #[label(tr! { "zh-Hans" => "左下角", "zh-Hant" => "左下角", "en" => "Bottom Left", "ja" => "左下", "ko" => "좌하단" })]
    BottomLeft,
    #[label(tr! { "zh-Hans" => "右下角", "zh-Hant" => "右下角", "en" => "Bottom Right", "ja" => "右下", "ko" => "우하단" })]
    BottomRight,
}

/// How side-docked layer HUD interacts with canvas framing.
#[value]
pub enum TimelapseLayerHudLayout {
    #[label(tr! { "zh-Hans" => "悬浮叠画", "zh-Hant" => "懸浮疊畫", "en" => "Overlay", "ja" => "オーバーレイ", "ko" => "오버레이" })]
    Overlay,
    #[label(tr! { "zh-Hans" => "外置留白侧栏", "zh-Hant" => "外置留白側欄", "en" => "Sidecar", "ja" => "余白サイドバー", "ko" => "여백 사이드바" })]
    AutoSidecar,
}

/// How many layers the HUD displays at once.
#[value]
pub enum TimelapseLayerHudScope {
    #[label(tr! { "zh-Hans" => "智能聚焦", "zh-Hant" => "智慧聚焦", "en" => "Focused", "ja" => "アクティブ周辺", "ko" => "활성 주변" })]
    Focused,
    #[label(tr! { "zh-Hans" => "完整图层栈", "zh-Hant" => "完整圖層堆疊", "en" => "Full Stack", "ja" => "全レイヤー", "ko" => "전체 레이어" })]
    Full,
}

/// Corner action feed HUD placement inside exported timelapse video.
#[value]
pub enum TimelapseActionHudPosition {
    #[label(tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" })]
    Off,
    #[label(tr! { "zh-Hans" => "左下角", "zh-Hant" => "左下角", "en" => "Bottom Left", "ja" => "左下", "ko" => "좌하단" })]
    BottomLeft,
    #[label(tr! { "zh-Hans" => "右下角", "zh-Hant" => "右下角", "en" => "Bottom Right", "ja" => "右下", "ko" => "우하단" })]
    BottomRight,
    #[label(tr! { "zh-Hans" => "左上角", "zh-Hant" => "左上角", "en" => "Top Left", "ja" => "左上", "ko" => "좌상단" })]
    TopLeft,
    #[label(tr! { "zh-Hans" => "右上角", "zh-Hant" => "右上角", "en" => "Top Right", "ja" => "右上", "ko" => "우상단" })]
    TopRight,
}

/// Anime 3D reference model render mode.
#[value]
pub enum AnimePoseRenderMode {
    #[label(tr! { "zh-Hans" => "赛璐珞", "zh-Hant" => "賽璐珞", "en" => "Cel", "ja" => "セル", "ko" => "셀" })]
    Cel,
    #[label(tr! { "zh-Hans" => "起稿线稿", "zh-Hant" => "起稿線稿", "en" => "Sketch", "ja" => "下描き", "ko" => "스케치" })]
    Sketch,
    #[label(tr! { "zh-Hans" => "素描体积", "zh-Hant" => "素描體積", "en" => "Sculpt", "ja" => "立体灰模", "ko" => "조소" })]
    Sculpt,
    #[label(tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" })]
    Notan,
    #[label(tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" })]
    LineArt,
}

/// Anime 3D reference model lighting environment preset.
#[value]
pub enum AnimePoseLightingPreset {
    #[label(tr! { "zh-Hans" => "太阳自然光", "zh-Hant" => "太陽自然光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" })]
    Sun,
    #[label(tr! { "zh-Hans" => "棚拍柔光", "zh-Hant" => "棚拍柔光", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" })]
    Studio,
    #[label(tr! { "zh-Hans" => "动漫逆光", "zh-Hant" => "動漫逆光", "en" => "Backlight", "ja" => "逆光", "ko" => "역광" })]
    Backlight,
    #[label(tr! { "zh-Hans" => "戏剧顶光", "zh-Hant" => "戲劇頂光", "en" => "Top Drama", "ja" => "トップライト", "ko" => "탑 라이트" })]
    TopDrama,
    #[label(tr! { "zh-Hans" => "月夜冷光", "zh-Hant" => "月夜冷光", "en" => "Moonlight", "ja" => "月明かり", "ko" => "달빛" })]
    Moonlight,
    #[label(tr! { "zh-Hans" => "双色霓虹", "zh-Hant" => "雙色霓虹", "en" => "Neon Dual", "ja" => "ネオン二色", "ko" => "네온 듀얼" })]
    NeonDual,
}

/// Anime 3D reference model camera angle preset.
#[value]
pub enum AnimePoseCameraPreset {
    #[label(tr! { "zh-Hans" => "正面全身", "zh-Hant" => "正面全身", "en" => "Full Front", "ja" => "正面全身", "ko" => "정면 전신" })]
    FrontFull,
    #[label(tr! { "zh-Hans" => "正面特写", "zh-Hant" => "正面特寫", "en" => "Face Front", "ja" => "正面アップ", "ko" => "정면 클로즈업" })]
    FaceFront,
    #[label(tr! { "zh-Hans" => "3/4 侧脸", "zh-Hant" => "3/4 側臉", "en" => "3/4 Face", "ja" => "斜め顔", "ko" => "3/4 측면" })]
    Face34,
    #[label(tr! { "zh-Hans" => "90° 侧颜", "zh-Hant" => "90° 側顏", "en" => "Profile", "ja" => "横顔", "ko" => "옆모습" })]
    FaceProfile,
    #[label(tr! { "zh-Hans" => "大仰视", "zh-Hant" => "大仰視", "en" => "Low Angle", "ja" => "煽り", "ko" => "로우 앵글" })]
    LowAngle,
    #[label(tr! { "zh-Hans" => "大俯视", "zh-Hant" => "大俯視", "en" => "High Angle", "ja" => "俯瞰", "ko" => "하이 앵글" })]
    HighAngle,
    #[label(tr! { "zh-Hans" => "广角冲击", "zh-Hant" => "廣角衝擊", "en" => "Wide Action", "ja" => "広角パース", "ko" => "광각 액션" })]
    WideAction,
}

/// Anime 3D bake output resolution preset.
#[value]
pub enum AnimePoseBakeResolution {
    #[label(tr! { "zh-Hans" => "适配画布", "zh-Hant" => "適配畫布", "en" => "Match Canvas", "ja" => "キャンバス基準", "ko" => "캔버스 맞춤" })]
    Canvas,
    #[label(tr! { "zh-Hans" => "1080 × 1080", "zh-Hant" => "1080 × 1080", "en" => "1080 × 1080", "ja" => "1080 × 1080", "ko" => "1080 × 1080" })]
    Hd1080,
    #[label(tr! { "zh-Hans" => "2048 × 2048", "zh-Hant" => "2048 × 2048", "en" => "2048 × 2048", "ja" => "2048 × 2048", "ko" => "2048 × 2048" })]
    Uhd2k,
}

/// HandRef active studio subject (Hands / Upper Garments / Lower Garments).
#[value]
pub enum HandRefSubject {
    #[label(tr! { "zh-Hans" => "手部", "zh-Hant" => "手部", "en" => "Hands", "ja" => "手", "ko" => "손" })]
    Hands,
    #[label(tr! { "zh-Hans" => "上装", "zh-Hant" => "上裝", "en" => "Upper", "ja" => "上半身", "ko" => "상의" })]
    Upper,
    #[label(tr! { "zh-Hans" => "下装", "zh-Hant" => "下裝", "en" => "Lower", "ja" => "下半身", "ko" => "하의" })]
    Lower,
}

/// HandRef single or dual hands display mode.
#[value]
pub enum HandRefHandsMode {
    #[label(tr! { "zh-Hans" => "单手", "zh-Hant" => "單手", "en" => "Single", "ja" => "片手", "ko" => "한 손" })]
    Single,
    #[label(tr! { "zh-Hans" => "双手", "zh-Hant" => "雙手", "en" => "Both", "ja" => "両手", "ko" => "양손" })]
    Both,
}

/// HandRef anatomical hand side.
#[value]
pub enum HandRefHandSide {
    #[label(tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" })]
    Left,
    #[label(tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" })]
    Right,
}

/// HandRef hand geometry body style.
#[value]
pub enum HandRefHandStyle {
    #[label(tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Realistic", "ja" => "リアル", "ko" => "사실적" })]
    Realistic,
    #[label(tr! { "zh-Hans" => "球关节人偶", "zh-Hant" => "球關節人偶", "en" => "Doll", "ja" => "球体関節", "ko" => "구체관절" })]
    Doll,
    #[label(tr! { "zh-Hans" => "体块分面", "zh-Hant" => "體塊分面", "en" => "Planar", "ja" => "ブロック面", "ko" => "평면 블록" })]
    Planar,
}

/// HandRef shading style.
#[value]
pub enum HandRefShadingMode {
    #[label(tr! { "zh-Hans" => "写实光照", "zh-Hant" => "寫實光照", "en" => "Skin", "ja" => "スキン", "ko" => "스킨" })]
    Skin,
    #[label(tr! { "zh-Hans" => "二分光影", "zh-Hant" => "二分光影", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" })]
    Notan,
    #[label(tr! { "zh-Hans" => "纯净线稿", "zh-Hant" => "純淨線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" })]
    LineArt,
}

/// HandRef upper torso figure proportion.
#[value]
pub enum HandRefUpperFigure {
    #[label(tr! { "zh-Hans" => "男性人台", "zh-Hant" => "男性人台", "en" => "Male", "ja" => "男性トルソー", "ko" => "남성 마네킹" })]
    Male,
    #[label(tr! { "zh-Hans" => "女性人台", "zh-Hant" => "女性人台", "en" => "Female", "ja" => "女性トルソー", "ko" => "여성 마네킹" })]
    Female,
}

/// HandRef garment kind across upper and lower bodies.
#[value]
pub enum HandRefGarmentKind {
    #[label(tr! { "zh-Hans" => "衬衫", "zh-Hant" => "襯衫", "en" => "Shirt", "ja" => "シャツ", "ko" => "셔츠" })]
    Shirt,
    #[label(tr! { "zh-Hans" => "外套", "zh-Hant" => "外套", "en" => "Coat", "ja" => "コート", "ko" => "코트" })]
    Coat,
    #[label(tr! { "zh-Hans" => "羽绒服", "zh-Hant" => "羽絨服", "en" => "Down Jacket", "ja" => "ダウン", "ko" => "패딩" })]
    Down,
    #[label(tr! { "zh-Hans" => "百褶裙", "zh-Hant" => "百褶裙", "en" => "Pleated Skirt", "ja" => "プリーツスカート", "ko" => "플리츠 스커트" })]
    Pleated,
    #[label(tr! { "zh-Hans" => "A字裙", "zh-Hant" => "A字裙", "en" => "Skirt", "ja" => "スカート", "ko" => "스커트" })]
    Skirt,
    #[label(tr! { "zh-Hans" => "长裤", "zh-Hant" => "長褲", "en" => "Trousers", "ja" => "パンツ", "ko" => "바지" })]
    Trousers,
}

/// HandRef shirt fit variant.
#[value]
pub enum HandRefShirtFit {
    #[label(tr! { "zh-Hans" => "修身", "zh-Hant" => "修身", "en" => "Slim", "ja" => "スリム", "ko" => "슬림" })]
    Slim,
    #[label(tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Regular", "ja" => "レギュラー", "ko" => "레귤러" })]
    Regular,
    #[label(tr! { "zh-Hans" => "宽松", "zh-Hant" => "寬鬆", "en" => "Loose", "ja" => "ルーズ", "ko" => "루즈" })]
    Loose,
}

/// HandRef shirt sleeve length.
#[value]
pub enum HandRefShirtSleeve {
    #[label(tr! { "zh-Hans" => "长袖", "zh-Hant" => "長袖", "en" => "Long", "ja" => "長袖", "ko" => "긴팔" })]
    Long,
    #[label(tr! { "zh-Hans" => "短袖", "zh-Hant" => "短袖", "en" => "Short", "ja" => "半袖", "ko" => "반팔" })]
    Short,
}

/// HandRef interactive viewport pointer tool mode.
#[value]
pub enum HandRefViewportTool {
    #[label(tr! { "zh-Hans" => "旋转视角", "zh-Hant" => "旋轉視角", "en" => "Orbit", "ja" => "カメラ回転", "ko" => "카메라 회전" })]
    Orbit,
    #[label(tr! { "zh-Hans" => "拽布褶皱", "zh-Hant" => "拽布褶皺", "en" => "Pull Cloth", "ja" => "布を引っ張る", "ko" => "천 당기기" })]
    PullCloth,
    #[label(tr! { "zh-Hans" => "微调关节", "zh-Hant" => "微調關節", "en" => "Fine-tune Joints", "ja" => "関節微調整", "ko" => "관절 미세조정" })]
    FineTuneJoints,
}

/// HandRef bake output resolution preset.
#[value]
pub enum HandRefBakeResolution {
    #[label(tr! { "zh-Hans" => "512 × 512", "zh-Hant" => "512 × 512", "en" => "512 × 512", "ja" => "512 × 512", "ko" => "512 × 512" })]
    R512,
    #[label(tr! { "zh-Hans" => "1024 × 1024", "zh-Hant" => "1024 × 1024", "en" => "1024 × 1024", "ja" => "1024 × 1024", "ko" => "1024 × 1024" })]
    R1024,
    #[label(tr! { "zh-Hans" => "2048 × 2048", "zh-Hant" => "2048 × 2048", "en" => "2048 × 2048", "ja" => "2048 × 2048", "ko" => "2048 × 2048" })]
    R2048,
}

/// Origin of an external plugin package.
#[value]
pub enum PluginSource {
    #[label(tr! { "zh-Hans" => "预装", "zh-Hant" => "預裝", "en" => "Bundled", "ja" => "標準付属", "ko" => "기본 탑재" })]
    Bundled,
    #[label(tr! { "zh-Hans" => "用户安装", "zh-Hant" => "使用者安裝", "en" => "User Installed", "ja" => "ユーザー追加", "ko" => "사용자 설치" })]
    User,
}

/// Declarative field widget kind inside a generic plugin modal.
#[value]
pub enum PluginModalFieldKind {
    #[label(tr! { "zh-Hans" => "标题", "zh-Hant" => "標題", "en" => "Heading", "ja" => "見出し", "ko" => "제목" })]
    Heading,
    #[label(tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" })]
    Text,
    #[label(tr! { "zh-Hans" => "滑块", "zh-Hant" => "滑桿", "en" => "Slider", "ja" => "スライダー", "ko" => "슬라이더" })]
    Slider,
    #[label(tr! { "zh-Hans" => "开关", "zh-Hant" => "開關", "en" => "Toggle", "ja" => "スイッチ", "ko" => "토글" })]
    Toggle,
    #[label(tr! { "zh-Hans" => "下拉选择", "zh-Hant" => "下拉選單", "en" => "Select", "ja" => "選択", "ko" => "선택" })]
    Select,
    #[label(tr! { "zh-Hans" => "按钮", "zh-Hant" => "按鈕", "en" => "Button", "ja" => "ボタン", "ko" => "버튼" })]
    Button,
}

/// Block kind inside a plugin detail Markdown document (`README.md`).
#[value]
pub enum PluginDetailBlockKind {
    #[label(tr! { "zh-Hans" => "一级标题", "zh-Hant" => "一級標題", "en" => "Heading 1", "ja" => "見出し1", "ko" => "제목 1" })]
    Heading1,
    #[label(tr! { "zh-Hans" => "二级标题", "zh-Hant" => "二級標題", "en" => "Heading 2", "ja" => "見出し2", "ko" => "제목 2" })]
    Heading2,
    #[label(tr! { "zh-Hans" => "三级标题", "zh-Hant" => "三級標題", "en" => "Heading 3", "ja" => "見出し3", "ko" => "제목 3" })]
    Heading3,
    #[label(tr! { "zh-Hans" => "段落", "zh-Hant" => "段落", "en" => "Paragraph", "ja" => "段落", "ko" => "문단" })]
    Paragraph,
    #[label(tr! { "zh-Hans" => "无序列表", "zh-Hant" => "無序清單", "en" => "Bullet", "ja" => "箇条書き", "ko" => "글머리 기호" })]
    Bullet,
    #[label(tr! { "zh-Hans" => "有序列表", "zh-Hant" => "有序清單", "en" => "Ordered", "ja" => "番号付き", "ko" => "번호 목록" })]
    Ordered,
    #[label(tr! { "zh-Hans" => "引用", "zh-Hant" => "引用", "en" => "Quote", "ja" => "引用", "ko" => "인용" })]
    Quote,
    #[label(tr! { "zh-Hans" => "代码块", "zh-Hant" => "程式碼區塊", "en" => "Code", "ja" => "コード", "ko" => "코드" })]
    Code,
    #[label(tr! { "zh-Hans" => "图片", "zh-Hant" => "圖片", "en" => "Image", "ja" => "画像", "ko" => "이미지" })]
    Image,
    #[label(tr! { "zh-Hans" => "链接", "zh-Hant" => "連結", "en" => "Link", "ja" => "リンク", "ko" => "링크" })]
    Link,
    #[label(tr! { "zh-Hans" => "分隔线", "zh-Hant" => "分隔線", "en" => "Divider", "ja" => "区切り線", "ko" => "구분선" })]
    Divider,
}

/// Photoshop-style color tag for an action (shown in Button Mode and options).
#[value]
pub enum ActionLabelColor {
    #[label(tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "None", "ja" => "なし", "ko" => "없음" })]
    None,
    #[label(tr! { "zh-Hans" => "红色", "zh-Hant" => "紅色", "en" => "Red", "ja" => "レッド", "ko" => "빨강" })]
    Red,
    #[label(tr! { "zh-Hans" => "橙色", "zh-Hant" => "橙色", "en" => "Orange", "ja" => "オレンジ", "ko" => "주황" })]
    Orange,
    #[label(tr! { "zh-Hans" => "黄色", "zh-Hant" => "黃色", "en" => "Yellow", "ja" => "イエロー", "ko" => "노랑" })]
    Yellow,
    #[label(tr! { "zh-Hans" => "绿色", "zh-Hant" => "綠色", "en" => "Green", "ja" => "グリーン", "ko" => "초록" })]
    Green,
    #[label(tr! { "zh-Hans" => "蓝色", "zh-Hant" => "藍色", "en" => "Blue", "ja" => "ブルー", "ko" => "파랑" })]
    Blue,
    #[label(tr! { "zh-Hans" => "紫色", "zh-Hant" => "紫色", "en" => "Purple", "ja" => "バイオレット", "ko" => "보라" })]
    Purple,
    #[label(tr! { "zh-Hans" => "灰色", "zh-Hant" => "灰色", "en" => "Gray", "ja" => "グレー", "ko" => "회색" })]
    Gray,
}

/// Action playback speed mode.
#[value]
pub enum ActionPlaybackMode {
    #[label(tr! { "zh-Hans" => "加速", "zh-Hant" => "加速", "en" => "Accelerated", "ja" => "高速", "ko" => "고속" })]
    Accelerated,
    #[label(tr! { "zh-Hans" => "逐步", "zh-Hant" => "逐步", "en" => "Step by Step", "ja" => "ステップバイステップ", "ko" => "단계별" })]
    StepByStep,
    #[label(tr! { "zh-Hans" => "暂停", "zh-Hant" => "暫停", "en" => "Pause For", "ja" => "一時停止", "ko" => "일시 정지" })]
    PauseSeconds,
}

/// Runtime execution status of the action recorder / player / batch runner.
#[value]
pub enum ActionExecutionStatus {
    #[label(tr! { "zh-Hans" => "空闲", "zh-Hant" => "閒置", "en" => "Idle", "ja" => "待機中", "ko" => "대기 중" })]
    Idle,
    #[label(tr! { "zh-Hans" => "正在录制", "zh-Hant" => "正在錄製", "en" => "Recording", "ja" => "記録中", "ko" => "기록 중" })]
    Recording,
    #[label(tr! { "zh-Hans" => "正在播放", "zh-Hant" => "正在播放", "en" => "Playing", "ja" => "再生中", "ko" => "재생 중" })]
    Playing,
    #[label(tr! { "zh-Hans" => "等待对话框确认", "zh-Hant" => "等待對話方塊確認", "en" => "Waiting for Dialog", "ja" => "ダイアログ入力待ち", "ko" => "대화 상자 대기 중" })]
    WaitingDialog,
    #[label(tr! { "zh-Hans" => "已在停止点暂停", "zh-Hant" => "已在停止點暫停", "en" => "Paused at Stop", "ja" => "中止ポイントで一時停止", "ko" => "정지 지점에서 일시 정지됨" })]
    WaitingStop,
    #[label(tr! { "zh-Hans" => "正在执行脚本", "zh-Hant" => "正在執行指令碼", "en" => "Running Script", "ja" => "スクリプト実行中", "ko" => "스크립트 실행 중" })]
    WaitingScript,
    #[label(tr! { "zh-Hans" => "正在批处理", "zh-Hant" => "正在批次處理", "en" => "Batch Running", "ja" => "バッチ処理中", "ko" => "일괄 처리 중" })]
    BatchRunning,
}

/// Batch action input source.
#[value]
pub enum BatchSourceKind {
    #[label(tr! { "zh-Hans" => "文件夹", "zh-Hant" => "資料夾", "en" => "Folder", "ja" => "フォルダー", "ko" => "폴더" })]
    Folder,
    #[label(tr! { "zh-Hans" => "打开的文件", "zh-Hant" => "開啟的檔案", "en" => "Opened Files", "ja" => "開いているファイル", "ko" => "열려 있는 파일" })]
    OpenedFiles,
}

/// Batch action output destination.
#[value]
pub enum BatchDestinationKind {
    #[label(tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "None", "ja" => "なし", "ko" => "없음" })]
    None,
    #[label(tr! { "zh-Hans" => "存储并关闭", "zh-Hant" => "儲存並關閉", "en" => "Save and Close", "ja" => "保存して閉じる", "ko" => "저장 후 닫기" })]
    SaveAndClose,
    #[label(tr! { "zh-Hans" => "文件夹", "zh-Hant" => "資料夾", "en" => "Folder", "ja" => "フォルダー", "ko" => "폴더" })]
    Folder,
}
