//! Local UI session draft state and UI-only enums for MisaRin2.

use bern::prelude::*;
use misa_rin_protocol::misarin::{
    ActionLabelColor, ActionPlaybackMode, BatchDestinationKind, BatchSourceKind,
    BitmapExportFormat, CanvasAnchor, CubeExportFormat, PaletteExportFormat, ResampleMode,
    WorkspaceLayout,
};

/// Right inspector dock tab (used by iPad collapsible dock).
#[bern::value]
pub enum InspectorTab {
    #[label(tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" })]
    Layers,
    #[label(tr! { "zh-Hans" => "色轮与笔刷", "zh-Hant" => "色輪與筆刷", "en" => "Color & Brush", "ja" => "カラー・ブラシ", "ko" => "색상/브러시" })]
    ColorBrush,
    #[label(tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "레퍼런스" })]
    Reference3d,
    #[label(tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" })]
    Actions,
}

/// Desktop inner dock column switcher (default Studio = Navigator + Color Wheel + Brushes).
#[bern::value]
pub enum DesktopInnerTab {
    #[label(tr! { "zh-Hans" => "画室", "zh-Hant" => "畫室", "en" => "Studio", "ja" => "アトリエ", "ko" => "스튜디오" })]
    Studio,
    #[label(tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "참고" })]
    Reference3d,
    #[label(tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" })]
    Actions,
}

/// Desktop SAI2 studio column single-row switcher (Wheel / Palette / Reference / Actions).
#[bern::value]
pub enum Sai2StudioTab {
    #[label(tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" })]
    Wheel,
    #[label(tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatches", "ja" => "色見本", "ko" => "팔레트" })]
    Palette,
    #[label(tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Ref", "ja" => "資料", "ko" => "참고" })]
    Reference3d,
    #[label(tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" })]
    Actions,
}

/// Tablet (`medium`) left dock switcher for SAI2 workspace (defaults to Wheel/Studio).
#[bern::value]
pub enum Sai2TabletTab {
    #[label(tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" })]
    Studio,
    #[label(tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatches", "ja" => "色見本", "ko" => "팔레트" })]
    Palette,
    #[label(tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" })]
    Layers,
    #[label(tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "참고" })]
    Reference3d,
    #[label(tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" })]
    Actions,
}

/// Desktop left inner dock switcher for CSP workspace (`工具·属性 | 动作`).
#[bern::value]
pub enum CspLeftTab {
    #[label(tr! { "zh-Hans" => "工具·属性", "zh-Hant" => "工具·屬性", "en" => "Tool·Prop", "ja" => "ツール・属性", "ko" => "도구·속성" })]
    Studio,
    #[label(tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" })]
    Actions,
}

/// Compact lower color switcher inside CSP left column (`色轮 | 色板`).
#[bern::value]
pub enum CspColorTab {
    #[label(tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" })]
    Wheel,
    #[label(tr! { "zh-Hans" => "色板", "zh-Hant" => "色板", "en" => "Swatches", "ja" => "色見本", "ko" => "팔레트" })]
    Palette,
}

/// Tablet (`medium`) left dock switcher for CSP workspace (defaults to Sub Tool · Property).
#[bern::value]
pub enum CspTabletTab {
    #[label(tr! { "zh-Hans" => "子工具·属性", "zh-Hant" => "子工具·屬性", "en" => "Sub Tool", "ja" => "サブツール", "ko" => "보조도구" })]
    SubTool,
    #[label(tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" })]
    Layers,
    #[label(tr! { "zh-Hans" => "参考", "zh-Hant" => "參考", "en" => "Reference", "ja" => "資料", "ko" => "참고" })]
    Reference3d,
    #[label(tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" })]
    Actions,
}

/// Compact (iPhone) bottom sheet page.
#[bern::value]
pub enum CompactSheet {
    #[label(tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "None", "ja" => "なし", "ko" => "없음" })]
    None,
    #[label(tr! { "zh-Hans" => "工具参数", "zh-Hant" => "工具參數", "en" => "Tool", "ja" => "ツール設定", "ko" => "도구 설정" })]
    ToolParams,
    #[label(tr! { "zh-Hans" => "颜色", "zh-Hant" => "顏色", "en" => "Color", "ja" => "カラー", "ko" => "색상" })]
    Color,
    #[label(tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" })]
    Layers,
    #[label(tr! { "zh-Hans" => "参考与导航", "zh-Hant" => "參考與導覽", "en" => "Reference", "ja" => "資料・ナビ", "ko" => "참고" })]
    Canvas3d,
    #[label(tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" })]
    Actions,
}

/// New canvas background choice (4 presets matching MisaRin).
#[bern::value]
pub enum NewCanvasBg {
    #[label(tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Transparent", "ja" => "透明", "ko" => "투명" })]
    Transparent,
    #[label(tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" })]
    White,
    #[label(tr! { "zh-Hans" => "纯黑", "zh-Hant" => "純黑", "en" => "Black", "ja" => "黒", "ko" => "검정" })]
    Black,
    #[label(tr! { "zh-Hans" => "中性灰", "zh-Hant" => "中性灰", "en" => "Neutral Gray", "ja" => "グレー", "ko" => "회색" })]
    Gray,
}

/// Command palette category filter for phone & tablet quick command search.
#[bern::value]
pub enum CommandCategory {
    #[label(tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" })]
    All,
    #[label(tr! { "zh-Hans" => "文件与图像", "zh-Hant" => "檔案與圖像", "en" => "File & Image", "ja" => "ファイル・画像", "ko" => "파일/이미지" })]
    FileImage,
    #[label(tr! { "zh-Hans" => "图层与选区", "zh-Hant" => "圖層與選區", "en" => "Layer & Select", "ja" => "レイヤー・選択", "ko" => "레이어/선택" })]
    LayerSelect,
    #[label(tr! { "zh-Hans" => "滤镜与调整", "zh-Hant" => "濾鏡與調整", "en" => "Filters", "ja" => "フィルター", "ko" => "필터" })]
    Filters,
    #[label(tr! { "zh-Hans" => "视图与插件", "zh-Hant" => "檢視與外掛", "en" => "View & Plugins", "ja" => "表示・プラグイン", "ko" => "보기/플러그인" })]
    View3d,
}

/// Right-hand inspector tab inside the Cube 3D Art Text modal.
#[bern::value]
pub enum Cube3dEditorTab {
    #[label(tr! { "zh-Hans" => "文本与几何", "zh-Hant" => "文字與幾何", "en" => "Text & Geometry", "ja" => "テキスト・形状", "ko" => "텍스트/지오메트리" })]
    Geometry,
    #[label(tr! { "zh-Hans" => "材质与贴图", "zh-Hant" => "材質與貼圖", "en" => "Materials", "ja" => "材質・テクスチャ", "ko" => "재질/텍스처" })]
    Material,
    #[label(tr! { "zh-Hans" => "输出与导出", "zh-Hant" => "輸出與匯出", "en" => "Output & Export", "ja" => "出力・書き出し", "ko" => "출력/내보내기" })]
    Output,
}

/// Right-hand inspector tab inside the Bedrock 3D photography bake modal.
#[bern::value]
pub enum BedrockBakeTab {
    #[label(tr! { "zh-Hans" => "光影与天空", "zh-Hant" => "光影與天空", "en" => "Sky & Lighting", "ja" => "光影・空", "ko" => "조명/하늘" })]
    SkyLighting,
    #[label(tr! { "zh-Hans" => "材质与镜头", "zh-Hant" => "材質與鏡頭", "en" => "Material & Camera", "ja" => "材質・カメラ", "ko" => "재질/카메라" })]
    MaterialCamera,
    #[label(tr! { "zh-Hans" => "模型与导出", "zh-Hant" => "模型與匯出", "en" => "Model & Export", "ja" => "モデル・書き出し", "ko" => "모델/내보내기" })]
    ModelExport,
}

/// Right-hand inspector tab inside the Anime Pose & Lighting studio modal.
#[bern::value]
pub enum AnimePoseTab {
    #[label(tr! { "zh-Hans" => "姿势", "zh-Hant" => "姿勢", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" })]
    PoseCamera,
    #[label(tr! { "zh-Hans" => "体型", "zh-Hant" => "體型", "en" => "Body", "ja" => "体型", "ko" => "체형" })]
    Body,
    #[label(tr! { "zh-Hans" => "手部", "zh-Hant" => "手部", "en" => "Hands", "ja" => "手・指", "ko" => "손/손가락" })]
    Hands,
    #[label(tr! { "zh-Hans" => "打光", "zh-Hant" => "打光", "en" => "Lighting", "ja" => "照明", "ko" => "조명" })]
    Lighting,
    #[label(tr! { "zh-Hans" => "烘焙", "zh-Hant" => "烘焙", "en" => "Bake", "ja" => "出力", "ko" => "베이크" })]
    Bake,
}

/// Target hand selection inside the Anime Pose Hands tab.
#[bern::value]
pub enum AnimePoseHandTarget {
    #[label(tr! { "zh-Hans" => "同步双手", "zh-Hant" => "同步雙手", "en" => "Both", "ja" => "両手同期", "ko" => "양손 동기화" })]
    Both,
    #[label(tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" })]
    Left,
    #[label(tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" })]
    Right,
}

/// Right-hand inspector tab inside the HandRef 3D studio modal.
#[bern::value]
pub enum HandRefTab {
    #[label(tr! { "zh-Hans" => "姿态", "zh-Hant" => "姿態", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" })]
    Pose,
    #[label(tr! { "zh-Hans" => "着色与打光", "zh-Hant" => "著色與打光", "en" => "Shading & Light", "ja" => "陰影・照明", "ko" => "음영 및 조명" })]
    ShadingLighting,
}

/// Finger group filter for the 23 hand DOF sliders inside the HandRef studio modal.
#[bern::value]
pub enum HandRefFingerFilter {
    #[label(tr! { "zh-Hans" => "拇指", "zh-Hant" => "拇指", "en" => "Thumb", "ja" => "親指", "ko" => "엄지" })]
    Thumb,
    #[label(tr! { "zh-Hans" => "食指", "zh-Hant" => "食指", "en" => "Index", "ja" => "人差指", "ko" => "검지" })]
    Index,
    #[label(tr! { "zh-Hans" => "中指", "zh-Hant" => "中指", "en" => "Middle", "ja" => "中指", "ko" => "중지" })]
    Middle,
    #[label(tr! { "zh-Hans" => "无名指", "zh-Hant" => "無名指", "en" => "Ring", "ja" => "薬指", "ko" => "약지" })]
    Ring,
    #[label(tr! { "zh-Hans" => "小指", "zh-Hant" => "小指", "en" => "Pinky", "ja" => "小指", "ko" => "새끼" })]
    Pinky,
}

/// Second-level phalanx joint filter under the selected finger inside HandRef.
#[bern::value]
pub enum HandRefFingerJointFilter {
    #[label(tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" })]
    All,
    #[label(tr! { "zh-Hans" => "腕掌", "zh-Hant" => "腕掌", "en" => "CMC", "ja" => "CM", "ko" => "CMC" })]
    Cmc,
    #[label(tr! { "zh-Hans" => "掌指", "zh-Hant" => "掌指", "en" => "MCP", "ja" => "MP", "ko" => "MCP" })]
    Mcp,
    #[label(tr! { "zh-Hans" => "近节", "zh-Hant" => "近節", "en" => "PIP/IP", "ja" => "PIP/IP", "ko" => "PIP/IP" })]
    Pip,
    #[label(tr! { "zh-Hans" => "远节", "zh-Hant" => "遠節", "en" => "DIP", "ja" => "DIP", "ko" => "DIP" })]
    Dip,
}

/// First-level upper-body region selector for HandRef mannequin joint fine-tuning.
#[bern::value]
pub enum HandRefUpperPart {
    #[label(tr! { "zh-Hans" => "躯干", "zh-Hant" => "軀幹", "en" => "Torso", "ja" => "胴体", "ko" => "몸통" })]
    Trunk,
    #[label(tr! { "zh-Hans" => "左臂", "zh-Hant" => "左臂", "en" => "L Arm", "ja" => "左腕", "ko" => "왼팔" })]
    ArmLeft,
    #[label(tr! { "zh-Hans" => "右臂", "zh-Hant" => "右臂", "en" => "R Arm", "ja" => "右腕", "ko" => "오른팔" })]
    ArmRight,
}

/// First-level lower-body region selector for HandRef mannequin joint fine-tuning.
#[bern::value]
pub enum HandRefLowerPart {
    #[label(tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" })]
    Pelvis,
    #[label(tr! { "zh-Hans" => "左腿", "zh-Hant" => "左腿", "en" => "L Leg", "ja" => "左脚", "ko" => "왼다리" })]
    LegLeft,
    #[label(tr! { "zh-Hans" => "右腿", "zh-Hant" => "右腿", "en" => "R Leg", "ja" => "右脚", "ko" => "오른다리" })]
    LegRight,
}

/// Active tab inside the 3D Layer floating workbench panel.
#[bern::value]
pub enum Scene3dTab {
    #[label(tr! { "zh-Hans" => "造型", "zh-Hant" => "造型", "en" => "Sculpt", "ja" => "造形", "ko" => "조형" })]
    Sculpt,
    #[label(tr! { "zh-Hans" => "绘面", "zh-Hant" => "繪面", "en" => "Paint", "ja" => "ペイント", "ko" => "페인트" })]
    Paint,
    #[label(tr! { "zh-Hans" => "光影", "zh-Hant" => "光影", "en" => "Shading", "ja" => "照明", "ko" => "조명" })]
    Shading,
    #[label(tr! { "zh-Hans" => "场景", "zh-Hant" => "場景", "en" => "Scene", "ja" => "シーン", "ko" => "씬" })]
    Scene,
}

/// Active tab inside the Plugin Manager modal.
#[bern::value]
pub enum PluginManagerTab {
    #[label(tr! { "zh-Hans" => "已安装", "zh-Hant" => "已安裝", "en" => "Installed", "ja" => "インストール済み", "ko" => "설치됨" })]
    Installed,
    #[label(tr! { "zh-Hans" => "插件商店", "zh-Hant" => "外掛商店", "en" => "Store", "ja" => "ストア", "ko" => "스토어" })]
    Store,
    #[label(tr! { "zh-Hans" => "上传资源", "zh-Hant" => "上傳資源", "en" => "Upload", "ja" => "素材投稿", "ko" => "리소스 업로드" })]
    Upload,
}

/// Main window session draft shared across the menu bar, workspace, panels, and modals.
#[bern::session]
pub struct StudioDraft {
    // --- File pick / save / drop handles ---
    pub open_file: Option<MediaSource>,
    pub open_pick_trigger: i64,
    pub drop_file: Option<MediaSource>,
    pub drop_pick_trigger: i64,
    pub ref_image_file: Option<MediaSource>,
    pub ref_pick_trigger: i64,
    pub brush_import_file: Option<MediaSource>,
    pub brush_import_pick_trigger: i64,
    pub brush_shape_file: Option<MediaSource>,
    pub brush_shape_pick_trigger: i64,
    pub brush_pattern_file: Option<MediaSource>,
    pub brush_pattern_pick_trigger: i64,
    pub palette_import_file: Option<MediaSource>,
    pub palette_pick_trigger: i64,
    pub bedrock_json_file: Option<MediaSource>,
    pub bedrock_pick_trigger: i64,
    pub plugin_install_file: Option<MediaSource>,
    pub plugin_install_pick_trigger: i64,
    pub plugin_bedrock_import_file: Option<MediaSource>,
    pub plugin_bedrock_import_trigger: i64,
    pub cube3d_ttf_file: Option<MediaSource>,
    pub cube3d_ttf_pick_trigger: i64,
    pub cube3d_json_in: Option<MediaSource>,
    pub cube3d_ws_pick_trigger: i64,
    pub cube3d_mat_json_in: Option<MediaSource>,
    pub cube3d_mat_pick_trigger: i64,
    pub cube3d_texture_file: Option<MediaSource>,
    pub cube3d_texture_pick_trigger: i64,
    pub scene3d_glb_file: Option<MediaSource>,
    pub scene3d_glb_pick_trigger: i64,
    pub scene3d_sublayer_png_file: Option<MediaSource>,
    pub scene3d_sublayer_png_pick_trigger: i64,
    pub scene3d_attach_glb_file: Option<MediaSource>,
    pub scene3d_attach_glb_pick_trigger: i64,
    #[initial("head")]
    pub scene3d_attach_anchor: String,
    pub scene3d_tab: Scene3dTab,
    pub scene3d_template_name: String,
    pub scene3d_pbr_open: bool,
    pub scene3d_selected_node_id: String,
    #[initial(0.0)]
    pub scene3d_quad_orbit_dx: f64,
    #[initial(0.28)]
    pub scene3d_lt_edge_thresh: f64,
    #[initial(0.35)]
    pub scene3d_lt_normal_thresh: f64,
    #[initial(1.5)]
    pub scene3d_lt_line_width: f64,
    #[initial(true)]
    pub scene3d_lt_vector_lines: bool,
    #[initial(true)]
    pub scene3d_lt_extract_tone: bool,
    #[initial(3)]
    pub scene3d_lt_tone_levels: i64,
    #[initial(60.0)]
    pub scene3d_lt_tone_lpi: f64,
    #[initial(45.0)]
    pub scene3d_lt_tone_angle: f64,
    #[initial("circle")]
    pub scene3d_lt_dot_style: String,
    pub pick_trigger: bool,
    pub save_project_path: String,
    pub export_artwork_path: String,
    pub export_timelapse_path: String,
    pub export_psd_path: String,
    pub export_sai2_path: String,
    pub export_brush_path: String,
    pub export_palette_path: String,
    pub export_bedrock_path: String,
    pub export_cube3d_path: String,
    pub export_cube3d_json_path: String,
    pub scene3d_export_sublayer_png_path: String,
    pub drop_hover: bool,

    // --- Workspace shell & adaptive UI state ---
    pub inspector_tab: InspectorTab,
    pub sai2_studio_tab: Sai2StudioTab,
    pub sai2_tablet_tab: Sai2TabletTab,
    pub csp_left_tab: CspLeftTab,
    pub csp_color_tab: CspColorTab,
    pub csp_tablet_tab: CspTabletTab,
    pub desktop_inner_tab: DesktopInnerTab,
    pub color_sliders_open: bool,
    #[initial(true)]
    pub ipad_inspector_open: bool,
    pub compact_sheet: CompactSheet,
    pub compact_all_tools_open: bool,
    pub command_palette_open: bool,
    pub command_query: String,
    pub command_category: CommandCategory,
    #[initial(0.68)]
    pub main_split_ratio: f64,
    #[initial(0.76)]
    pub ipad_split_ratio: f64,
    #[initial(0.30)]
    pub ipad_sai2_split_ratio: f64,
    #[initial(0.30)]
    pub ipad_csp_split_ratio: f64,
    #[initial(0.54)]
    pub right_split_ratio: f64,
    #[initial(0.82)]
    pub sai2_right_split_ratio: f64,
    #[initial(0.10)]
    pub sai2_left_split_ratio: f64,
    #[initial(0.18)]
    pub sai2_outer_split_ratio: f64,
    #[initial(0.56)]
    pub sai2_cols_split_ratio: f64,
    #[initial(0.60)]
    pub sai2_studio_vsplit_ratio: f64,
    #[initial(0.90)]
    pub csp_right_split_ratio: f64,
    #[initial(0.10)]
    pub csp_left_split_ratio: f64,
    pub csp_right_top_tab: DesktopInnerTab,
    pub onboarding_step: i64,
    pub onboarding_stab_draft: i64,
    pub onboarding_stab_active: bool,
    #[initial(3.0)]
    pub onboarding_size_draft: f64,
    pub onboarding_size_active: bool,
    pub palette_dialog_open: bool,
    pub tablet_diag_open: bool,
    pub layer_rename_open: bool,
    pub tab_rename_open: bool,

    // Visible row indices; the floating card's top is in logical points.
    #[initial(-1)]
    pub layer_move_from: i64,
    pub layer_move_position: f64,
    #[initial(-1)]
    pub layer_move_to: i64,
    pub tab_move_from: i64,
    pub tab_move_to: i64,
    pub toolbar_move_from: i64,
    pub toolbar_move_to: i64,

    // --- Color hex / palette ---
    pub color_hex_input: String,
    #[initial(8.0)]
    pub palette_extract_count: f64,
    pub palette_export_format: PaletteExportFormat,
    pub palette_new_name: String,
    pub palette_rename_card_id: String,
    pub palette_rename_text: String,
    pub swatch_category: String,
    pub swatch_group: String,
    pub swatch_tone: String,

    // --- New Canvas dialog draft ---
    #[initial("Untitled")]
    pub new_title: String,
    #[initial(2048.0)]
    pub new_width: f64,
    #[initial(2048.0)]
    pub new_height: f64,
    pub new_bg: NewCanvasBg,
    pub new_workspace_preset: WorkspaceLayout,

    // --- Canvas Size & Image Size dialog drafts ---
    #[initial(2048.0)]
    pub resize_width: f64,
    #[initial(2048.0)]
    pub resize_height: f64,
    pub resize_anchor: CanvasAnchor,
    #[initial(true)]
    pub resize_lock_aspect: bool,
    pub resize_resample: ResampleMode,

    // --- SVG rasterization size draft ---
    #[initial(1024.0)]
    pub svg_raster_size: f64,

    // --- Font picker local search & preview ---
    pub font_search_query: String,
    #[initial(28.0)]
    pub font_preview_size: f64,

    // --- Cube 3D Art Text local add/export controls ---
    pub cube3d_new_text: String,
    pub cube3d_export_format: CubeExportFormat,
    pub cube3d_tab: Cube3dEditorTab,

    // --- Bedrock 3D Bake modal active inspector tab ---
    pub bedrock_bake_tab: BedrockBakeTab,

    // --- Plugin Manager modal active tab, store filter & brush/palette upload draft ---
    pub plugin_manager_tab: PluginManagerTab,
    #[initial("all")]
    pub plugin_store_filter: String,
    #[initial("all")]
    pub brush_list_filter: String,
    #[initial("brush")]
    pub plugin_upload_kind: String,
    pub brush_upload_id: String,
    pub brush_upload_name: String,
    pub brush_upload_author: String,
    #[initial("1.0.0")]
    pub brush_upload_version: String,
    pub brush_upload_description: String,
    #[initial(true)]
    pub brush_upload_use_selected: bool,
    pub brush_upload_source_file: Option<MediaSource>,
    pub brush_upload_source_pick_trigger: i64,
    pub brush_upload_source_path: String,
    #[initial(true)]
    pub palette_upload_use_active: bool,
    pub palette_upload_source_file: Option<MediaSource>,
    pub palette_upload_source_pick_trigger: i64,
    pub palette_upload_source_path: String,
    pub brush_upload_target_dir: String,

    // --- Autosave project manager multi-selection ---
    pub selected_autosaves: Vec<String>,

    // --- Top bar precision scrub tracks & drag-active guards ---
    #[initial(40.0)]
    pub scrub_pen_size: f64,
    pub scrub_pen_size_active: bool,
    #[initial(0.3)]
    pub scrub_stabilizer: f64,
    pub scrub_stabilizer_active: bool,
    #[initial(0.0)]
    #[initial(50.0)]
    pub scrub_eraser_size: f64,
    pub scrub_eraser_size_active: bool,
    #[initial(50.0)]
    pub scrub_spray_size: f64,
    pub scrub_spray_size_active: bool,
    #[initial(100.0)]
    pub scrub_spray_flow: f64,
    pub scrub_spray_flow_active: bool,
    #[initial(0.0)]
    pub scrub_spray_hardness: f64,
    pub scrub_spray_hardness_active: bool,
    #[initial(39.6)]
    pub scrub_spray_tone_spacing: f64,
    pub scrub_spray_tone_spacing_active: bool,
    #[initial(50.0)]
    pub scrub_spray_tone_angle: f64,
    pub scrub_spray_tone_angle_active: bool,
    #[initial(0.0)]
    pub scrub_spray_tone_soft: f64,
    pub scrub_spray_tone_soft_active: bool,
    #[initial(50.0)]
    pub scrub_scatter_size: f64,
    pub scrub_scatter_size_active: bool,
    #[initial(20.4)]
    pub scrub_scatter_particle_sz: f64,
    pub scrub_scatter_particle_sz_active: bool,
    #[initial(44.4)]
    pub scrub_scatter_density: f64,
    pub scrub_scatter_density_active: bool,
    #[initial(60.0)]
    pub scrub_scatter_size_jit: f64,
    pub scrub_scatter_size_jit_active: bool,
    #[initial(100.0)]
    pub scrub_scatter_rot_jit: f64,
    pub scrub_scatter_rot_jit_active: bool,
    #[initial(50.0)]
    pub scrub_scatter_angle: f64,
    pub scrub_scatter_angle_active: bool,
    #[initial(25.0)]
    pub scrub_scatter_op_jit: f64,
    pub scrub_scatter_op_jit_active: bool,
    #[initial(0.0)]
    pub scrub_scatter_hue_jit: f64,
    pub scrub_scatter_hue_jit_active: bool,
    #[initial(0.0)]
    pub scrub_scatter_light_jit: f64,
    pub scrub_scatter_light_jit_active: bool,
    #[initial(100.0)]
    pub scrub_scatter_aspect: f64,
    pub scrub_scatter_aspect_active: bool,
    #[initial(12.0)]
    pub scrub_wand_tol: f64,
    pub scrub_wand_tol_active: bool,
    #[initial(12.0)]
    pub scrub_bucket_tol: f64,
    pub scrub_bucket_tol_active: bool,
    #[initial(0.0)]
    pub scrub_bucket_gap: f64,
    pub scrub_bucket_gap_active: bool,
    #[initial(28.57)]
    pub scrub_bucket_pat_size: f64,
    pub scrub_bucket_pat_size_active: bool,
    #[initial(33.33)]
    pub scrub_bucket_pat_density: f64,
    pub scrub_bucket_pat_density_active: bool,
    #[initial(64.0)]
    pub scrub_bucket_plaid_tile_size: f64,
    pub scrub_bucket_plaid_tile_size_active: bool,
    #[initial(0.0)]
    pub scrub_bucket_plaid_angle: f64,
    pub scrub_bucket_plaid_angle_active: bool,
    #[initial(31.25)]
    pub scrub_enclose_gap: f64,
    pub scrub_enclose_gap_active: bool,
    #[initial(7.84)]
    pub scrub_enclose_tolerance: f64,
    pub scrub_enclose_tolerance_active: bool,
    #[initial(50.0)]
    pub scrub_enclose_expand: f64,
    pub scrub_enclose_expand_active: bool,
    #[initial(35.0)]
    pub scrub_smudge_size: f64,
    pub scrub_smudge_size_active: bool,
    #[initial(0.5)]
    pub scrub_smudge_str: f64,
    pub scrub_smudge_str_active: bool,
    #[initial(0.5)]
    pub scrub_smudge_soft: f64,
    pub scrub_smudge_soft_active: bool,
    #[initial(57.5)]
    pub scrub_grab_size: f64,
    pub scrub_grab_size_active: bool,
    #[initial(35.0)]
    pub scrub_liquify_size: f64,
    pub scrub_liquify_size_active: bool,
    #[initial(0.5)]
    pub scrub_liquify_str: f64,
    pub scrub_liquify_str_active: bool,
    #[initial(0.35)]
    pub scrub_liquify_hard: f64,
    pub scrub_liquify_hard_active: bool,
    #[initial(40.0)]
    pub scrub_sel_pen_size: f64,
    pub scrub_sel_pen_size_active: bool,
    #[initial(100.0)]
    pub scrub_layer_opacity: f64,
    pub scrub_layer_opacity_active: bool,
    #[initial(0.0)]
    pub scrub_view_rotation: f64,
    pub scrub_view_rotation_active: bool,
    #[initial(36.0)]
    pub scrub_text_font_size: f64,
    pub scrub_text_font_size_active: bool,
    #[initial(1.3)]
    pub scrub_text_line_height: f64,
    pub scrub_text_line_height_active: bool,
    #[initial(0.0)]
    pub scrub_text_letter_spacing: f64,
    pub scrub_text_letter_spacing_active: bool,
    #[initial(2.0)]
    pub scrub_text_stroke_width: f64,
    pub scrub_text_stroke_width_active: bool,
    #[initial(0.0)]
    pub scrub_text_rotation: f64,
    pub scrub_text_rotation_active: bool,
    #[initial(0.5)]
    pub scrub_perspective_horizon: f64,
    pub scrub_perspective_horizon_active: bool,
    #[initial(0.0)]
    pub scrub_ft_tx: f64,
    pub scrub_ft_tx_active: bool,
    #[initial(0.0)]
    pub scrub_ft_ty: f64,
    pub scrub_ft_ty_active: bool,
    #[initial(1.0)]
    pub scrub_ft_sx: f64,
    pub scrub_ft_sx_active: bool,
    #[initial(1.0)]
    pub scrub_ft_sy: f64,
    pub scrub_ft_sy_active: bool,
    #[initial(0.0)]
    pub scrub_ft_rot: f64,
    pub scrub_ft_rot_active: bool,
    #[initial(38.0)]
    pub scrub_scene3d_fov: f64,
    pub scrub_scene3d_fov_active: bool,
    #[initial(3.0)]
    pub scrub_scene3d_dist: f64,
    pub scrub_scene3d_dist_active: bool,

    // --- Non-modal filter & Color Range floating panels ---
    pub filter_panel_collapsed: bool,
    pub color_range_panel_collapsed: bool,

    // --- Top bar popovers & exact numeric inputs ---
    pub pen_size_pop_open: bool,
    #[initial(12.0)]
    pub pen_size_input: f64,
    pub eraser_size_pop_open: bool,
    #[initial(24.0)]
    pub eraser_size_input: f64,
    pub spray_size_pop_open: bool,
    #[initial(120.0)]
    pub spray_size_input: f64,
    pub spray_texture_pop_open: bool,
    pub spray_tone_spacing_pop_open: bool,
    #[initial(12.0)]
    pub spray_tone_spacing_input: f64,
    pub spray_tone_angle_pop_open: bool,
    #[initial(45.0)]
    pub spray_tone_angle_input: f64,
    pub scatter_size_pop_open: bool,
    #[initial(120.0)]
    pub scatter_size_input: f64,
    pub scatter_texture_pop_open: bool,
    pub scatter_particle_sz_pop_open: bool,
    #[initial(22.0)]
    pub scatter_particle_sz_input: f64,
    pub scatter_detail_pop_open: bool,
    pub text_size_pop_open: bool,
    #[initial(36.0)]
    pub text_size_input: f64,
    pub text_typo_pop_open: bool,
    pub bkt_aa_pop_open: bool,
    pub bucket_texture_pop_open: bool,
    pub bucket_pat_size_pop_open: bool,
    #[initial(4.0)]
    pub bucket_pat_size_input: f64,
    pub bucket_pat_density_pop_open: bool,
    #[initial(35.0)]
    pub bucket_pat_density_input: f64,
    pub bucket_plaid_preset_pop_open: bool,
    pub bucket_plaid_tile_size_pop_open: bool,
    #[initial(64.0)]
    pub bucket_plaid_tile_size_input: f64,
    pub bucket_plaid_angle_pop_open: bool,
    #[initial(0.0)]
    pub bucket_plaid_angle_input: f64,
    pub enclose_pop_open: bool,
    pub persp_pop_open: bool,
    pub symmetry_pop_open: bool,
    pub brush_pop_open: bool,
    pub brush_curve_text_open: bool,

    // --- Actions panel & dialogs ---
    pub import_actions_file: Option<MediaSource>,
    pub actions_import_pick_trigger: i64,
    pub export_action_set_path: String,
    pub batch_source_folder: Option<MediaSource>,
    pub batch_dest_folder: Option<MediaSource>,
    pub batch_source_folder_path: String,
    pub batch_dest_folder_path: String,
    pub action_step_move_from: i64,
    pub action_step_move_to: i64,
    pub action_set_name: String,
    pub action_name: String,
    pub action_target_set_id: String,
    pub import_shortcut_profile: Option<MediaSource>,
    pub shortcut_import_trigger: i64,
    pub expanded_shortcut_id: String,
    pub shortcut_profile_path: String,
    pub action_shortcut: String,
    pub action_color: ActionLabelColor,
    pub action_playback_mode: ActionPlaybackMode,
    #[initial(1.0)]
    pub action_pause_seconds: f64,
    pub action_stop_message: String,
    #[initial(true)]
    pub action_stop_allow_continue: bool,
    pub action_menu_cmd_id: String,
    pub action_menu_label: String,
    pub action_script_title: String,
    #[initial("await bern.cli(\"misarin.duplicate_layer\", {});")]
    pub action_script_code: String,
    pub batch_set_id: String,
    pub batch_action_id: String,
    pub batch_source_kind: BatchSourceKind,
    pub batch_include_subfolders: bool,
    pub batch_dest_kind: BatchDestinationKind,
    pub batch_export_format: BitmapExportFormat,
    pub batch_prefix: String,
    pub batch_suffix: String,
    pub batch_stop_on_error: bool,
    pub pixel_image_refresh_tick: i64,
    pub anime_pose_tab: AnimePoseTab,
    pub anime_pose_hand_target: AnimePoseHandTarget,
    pub export_anime_pose_path: String,
    pub anime_pose_photo_file: Option<MediaSource>,
    pub anime_pose_photo_pick_trigger: i64,
    pub anime_pose_model_file: Option<MediaSource>,
    pub anime_pose_model_pick_trigger: i64,
    pub anime_pose_save_name: String,

    // --- HandRef 3D Studio modal local drafts ---
    pub handref_tab: HandRefTab,
    pub handref_finger: HandRefFingerFilter,
    pub handref_finger_joint: HandRefFingerJointFilter,
    pub handref_hand_joints_open: bool,
    pub handref_torso_joints_open: bool,
    pub handref_upper_part: HandRefUpperPart,
    pub handref_lower_part: HandRefLowerPart,
    pub handref_light_strength_open: bool,
    pub handref_photo_models_open: bool,
    pub handref_photo_file: Option<MediaSource>,
    pub handref_photo_pick_trigger: i64,
    pub handref_model_file: Option<MediaSource>,
    pub handref_model_pick_trigger: i64,
    pub handref_archive_name: String,
    pub export_handref_path: String,

    // --- Preferences redesign (Direction 1) session drafts ---
    pub pref_diag_entry: String,
    #[initial(0.5)]
    pub pref_brightness_draft: f64,
    pub pref_brightness_active: bool,
    #[initial(1.0)]
    pub pref_gamma_draft: f64,
    pub pref_gamma_active: bool,
    #[initial(30.47)]
    pub pref_width_draft: f64,
    pub pref_width_active: bool,
    #[initial(17.13)]
    pub pref_height_draft: f64,
    pub pref_height_active: bool,
    #[initial(254.0)]
    pub pref_history_draft: f64,
    pub pref_history_active: bool,
    #[initial(20.73)]
    pub pref_autosave_draft: f64,
    pub pref_autosave_active: bool,
    pub pref_custom_tip_name: String,

    // --- Runtime Logs viewer local filter & export draft ---
    pub log_search_keyword: String,
    #[initial(true)]
    pub log_auto_scroll: bool,
    pub log_export_path: String,
}

/// Dedicated per-window session state for the floating Reference Image utility window.
#[bern::session]
pub struct ReferenceWindowDraft {
    pub ref_image_file: Option<MediaSource>,
    pub ref_pick_trigger: i64,
    pub eyedropper_active: bool,
    pub pinned: bool,
}

/// Dedicated per-window session state for the floating Palette utility window.
#[bern::session]
pub struct PaletteWindowDraft {
    pub palette_import_file: Option<MediaSource>,
    pub palette_pick_trigger: i64,
    pub new_palette_open: bool,
    pub new_palette_name: String,
    pub pinned: bool,
}

/// Dedicated per-instance session state for keyed multi-instance 3D floating utility windows.
#[bern::session]
pub struct Floating3dWindowDraft {
    pub pinned: bool,
}
