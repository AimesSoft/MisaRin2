//! Core studio enums: tools, blend modes, filters, 3D bake, dialogs, preferences, and logs.

use bern::prelude::*;

/// Drawing and editing tools.
#[value]
pub enum CanvasTool {
    #[label(tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Layer Adjust", "ja" => "レイヤー移動", "ko" => "레이어 이동" })]
    LayerAdjust,
    #[label(tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" })]
    Pen,
    #[label(tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Perspective Pen", "ja" => "パースペン", "ko" => "투시 펜" })]
    PerspectivePen,
    #[label(tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" })]
    Spray,
    #[label(tr! { "zh-Hans" => "散布", "zh-Hant" => "散布", "en" => "Scatter", "ja" => "散布", "ko" => "분산" })]
    Scatter,
    #[label(tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" })]
    Smudge,
    #[label(tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" })]
    Liquify,
    #[label(tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" })]
    CurvePen,
    #[label(tr! { "zh-Hans" => "钢笔", "zh-Hant" => "鋼筆", "en" => "Pen Tool", "ja" => "ペン", "ko" => "펜 도구" })]
    VectorPen,
    #[label(tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" })]
    Shape,
    #[label(tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" })]
    Eraser,
    #[label(tr! { "zh-Hans" => "交叉线橡皮", "zh-Hant" => "交叉線橡皮", "en" => "Intersect Eraser", "ja" => "交差線消しゴム", "ko" => "교차선 지우개" })]
    IntersectEraser,
    #[label(tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" })]
    Bucket,
    #[label(tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" })]
    EncloseFill,
    #[label(tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" })]
    MagicWand,
    #[label(tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" })]
    Eyedropper,
    #[label(tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" })]
    Selection,
    #[label(tr! { "zh-Hans" => "套索", "zh-Hant" => "套索", "en" => "Lasso", "ja" => "投げ縄", "ko" => "올가미" })]
    Lasso,
    #[label(tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" })]
    SelectionPen,
    #[label(tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" })]
    Text,
    #[label(tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" })]
    Hand,
    #[label(tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" })]
    Rotate,
    #[label(tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" })]
    Grab,
    #[label(tr! { "zh-Hans" => "裁剪画布", "zh-Hant" => "裁剪畫布", "en" => "Crop", "ja" => "切り抜き", "ko" => "캔버스 자르기" })]
    Crop,
}

#[value]
pub enum CropRatio {
    #[label(tr! { "zh-Hans" => "自由", "zh-Hant" => "自由", "en" => "Free", "ja" => "自由", "ko" => "자유" })]
    Free,
    #[label(tr! { "zh-Hans" => "原始比例", "zh-Hant" => "原始比例", "en" => "Original", "ja" => "元の比率", "ko" => "원본 비율" })]
    Original,
    #[label(tr! { "zh-Hans" => "1 : 1", "zh-Hant" => "1 : 1", "en" => "1 : 1", "ja" => "1 : 1", "ko" => "1 : 1" })]
    Square,
    #[label(tr! { "zh-Hans" => "4 : 3", "zh-Hant" => "4 : 3", "en" => "4 : 3", "ja" => "4 : 3", "ko" => "4 : 3" })]
    Photo,
    #[label(tr! { "zh-Hans" => "16 : 9", "zh-Hant" => "16 : 9", "en" => "16 : 9", "ja" => "16 : 9", "ko" => "16 : 9" })]
    Wide,
    #[label(tr! { "zh-Hans" => "自定义", "zh-Hant" => "自訂", "en" => "Custom", "ja" => "カスタム", "ko" => "사용자 지정" })]
    Custom,
}

#[value]
pub enum CropGuide {
    #[label(tr! { "zh-Hans" => "三分法", "zh-Hant" => "三分法", "en" => "Thirds", "ja" => "三分割法", "ko" => "삼분할" })]
    Thirds,
    #[label(tr! { "zh-Hans" => "网格", "zh-Hant" => "格線", "en" => "Grid", "ja" => "グリッド", "ko" => "격자" })]
    Grid,
    #[label(tr! { "zh-Hans" => "黄金比例", "zh-Hant" => "黃金比例", "en" => "Golden ratio", "ja" => "黄金比", "ko" => "황금 비율" })]
    Golden,
    #[label(tr! { "zh-Hans" => "隐藏", "zh-Hant" => "隱藏", "en" => "None", "ja" => "なし", "ko" => "숨기기" })]
    Hidden,
}

/// Workspace dock layout preset.
#[value]
pub enum WorkspaceLayout {
    #[label(tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" })]
    Floating,
    #[label(tr! { "zh-Hans" => "SAI2 布局", "zh-Hant" => "SAI2 版面", "en" => "SAI2", "ja" => "SAI2", "ko" => "SAI2" })]
    Sai2,
    #[label(tr! { "zh-Hans" => "CSP 布局", "zh-Hant" => "CSP 版面", "en" => "CSP", "ja" => "CSP", "ko" => "CSP" })]
    Csp,
}

/// Four-tier brush stroke width slider range.
#[value]
pub enum StrokeSliderRange {
    #[label(tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" })]
    Compact,
    #[label(tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" })]
    Medium,
    #[label(tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" })]
    Full,
    #[label(tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" })]
    Huge,
}

/// Direction or radial operation of the liquify deformation brush.
#[value]
pub enum LiquifyMode {
    #[label(tr! { "zh-Hans" => "推移", "zh-Hant" => "推移", "en" => "Push", "ja" => "移動", "ko" => "밀기" })]
    Push,
    #[label(tr! { "zh-Hans" => "膨胀", "zh-Hant" => "膨脹", "en" => "Expand", "ja" => "膨張", "ko" => "팽창" })]
    Expand,
    #[label(tr! { "zh-Hans" => "收缩", "zh-Hant" => "收縮", "en" => "Pinch", "ja" => "収縮", "ko" => "수축" })]
    Pinch,
    #[label(tr! { "zh-Hans" => "顺时针旋转", "zh-Hant" => "順時針旋轉", "en" => "Twirl Clockwise", "ja" => "時計回り", "ko" => "시계 방향 회전" })]
    TwirlClockwise,
    #[label(tr! { "zh-Hans" => "逆时针旋转", "zh-Hant" => "逆時針旋轉", "en" => "Twirl Counterclockwise", "ja" => "反時計回り", "ko" => "반시계 방향 회전" })]
    TwirlCounterclockwise,
    #[label(tr! { "zh-Hans" => "局部恢复", "zh-Hant" => "局部恢復", "en" => "Restore", "ja" => "部分復元", "ko" => "부분 복원" })]
    Restore,
}

/// Spray tool operating mode (retained for protocol compatibility).
#[value]
pub enum SprayMode {
    #[label(tr! { "zh-Hans" => "柔和喷涂", "zh-Hant" => "柔和噴塗", "en" => "Smudge", "ja" => "ソフトスプレー", "ko" => "부드러운 분사" })]
    Smudge,
    #[label(tr! { "zh-Hans" => "飞溅粒子", "zh-Hant" => "飛濺粒子", "en" => "Splatter", "ja" => "飛沫", "ko" => "흩뿌리기" })]
    Splatter,
}

/// Spray tool texture mode (Solid / Halftone Screentone).
#[value]
pub enum SprayTexture {
    #[label(tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" })]
    Solid,
    #[label(tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" })]
    Screentone,
}

/// Scatter tool texture/stamp mode (Circle / Leaf).
#[value]
pub enum ScatterTexture {
    #[label(tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" })]
    Circle,
    #[label(tr! { "zh-Hans" => "树叶", "zh-Hant" => "樹葉", "en" => "Leaf", "ja" => "葉", "ko" => "나뭇잎" })]
    Leaf,
}

/// Shape tool 4 variants.
#[value]
pub enum ShapeVariant {
    #[label(tr! { "zh-Hans" => "矩形", "zh-Hant" => "矩形", "en" => "Rectangle", "ja" => "長方形", "ko" => "사각형" })]
    Rectangle,
    #[label(tr! { "zh-Hans" => "椭圆", "zh-Hant" => "橢圓", "en" => "Ellipse", "ja" => "楕円", "ko" => "타원" })]
    Ellipse,
    #[label(tr! { "zh-Hans" => "三角形", "zh-Hant" => "三角形", "en" => "Triangle", "ja" => "三角形", "ko" => "삼각형" })]
    Triangle,
    #[label(tr! { "zh-Hans" => "直线", "zh-Hant" => "直線", "en" => "Line", "ja" => "直線", "ko" => "직선" })]
    Line,
}

/// Shape tool drawing origin (corner vs center).
#[value]
pub enum ShapeOrigin {
    #[label(tr! { "zh-Hans" => "左上角", "zh-Hant" => "左上角", "en" => "Top-Left", "ja" => "左上", "ko" => "왼쪽 위" })]
    TopLeft,
    #[label(tr! { "zh-Hans" => "中心", "zh-Hant" => "中心", "en" => "Center", "ja" => "中心", "ko" => "중심" })]
    Center,
}

/// Which regions a freehand fill stroke selects.
#[value]
pub enum EncloseMode {
    #[label(tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose & Fill", "ja" => "囲って塗る", "ko" => "둘러 칠하기" })]
    Enclose,
    #[label(tr! { "zh-Hans" => "穿线涂抹", "zh-Hant" => "穿線塗抹", "en" => "Cross & Fill", "ja" => "なぞって塗る", "ko" => "가로질러 칠하기" })]
    Cross,
}

/// Eligible substrate for enclosed regions, sampled before any paint is written.
#[value]
pub enum EncloseTarget {
    #[label(tr! { "zh-Hans" => "白色和透明", "zh-Hant" => "白色和透明", "en" => "White & transparent", "ja" => "白と透明", "ko" => "흰색 및 투명" })]
    WhiteOrTransparent,
    #[label(tr! { "zh-Hans" => "仅透明", "zh-Hant" => "僅透明", "en" => "Transparent only", "ja" => "透明のみ", "ko" => "투명만" })]
    Transparent,
    #[label(tr! { "zh-Hans" => "仅白色", "zh-Hant" => "僅白色", "en" => "White only", "ja" => "白のみ", "ko" => "흰색만" })]
    White,
}

/// Bucket swallow color-line mode (4 modes).
#[value]
pub enum SwallowColorLineMode {
    #[label(tr! { "zh-Hans" => "全部色线", "zh-Hant" => "全部色線", "en" => "All", "ja" => "全色線", "ko" => "모든 색선" })]
    All,
    #[label(tr! { "zh-Hans" => "红线", "zh-Hant" => "紅線", "en" => "Red", "ja" => "赤線", "ko" => "빨간 선" })]
    Red,
    #[label(tr! { "zh-Hans" => "绿线", "zh-Hant" => "綠線", "en" => "Green", "ja" => "緑線", "ko" => "초록 선" })]
    Green,
    #[label(tr! { "zh-Hans" => "蓝线", "zh-Hant" => "藍線", "en" => "Blue", "ja" => "青線", "ko" => "파란 선" })]
    Blue,
}

/// Bucket fill texture mode (Solid / Screentone / Manga Grid / Plaid).
#[value]
pub enum BucketTexture {
    #[label(tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" })]
    Solid,
    #[label(tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" })]
    Screentone,
    #[label(tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" })]
    MangaGrid,
    #[label(tr! { "zh-Hans" => "格纹", "zh-Hant" => "格紋", "en" => "Plaid", "ja" => "チェック柄", "ko" => "체크 무늬" })]
    Plaid,
}

/// Bucket plaid fill coloring mode.
#[value]
pub enum PlaidColorMode {
    #[label(tr! { "zh-Hans" => "预设配色", "zh-Hant" => "預設配色", "en" => "Preset Colors", "ja" => "プリセット配色", "ko" => "프리셋 색상" })]
    PresetFull,
    #[label(tr! { "zh-Hans" => "透明叠加", "zh-Hant" => "透明疊加", "en" => "Transparent Overlay", "ja" => "透明オーバーレイ", "ko" => "투명 오버레이" })]
    TransparentOverlay,
    #[label(tr! { "zh-Hans" => "前景色派生", "zh-Hant" => "前景色派生", "en" => "Foreground Derived", "ja" => "描画色ベース", "ko" => "전경색 기반" })]
    ForegroundDerived,
}

/// Selection tool 3 shapes.
#[value]
pub enum SelectionShape {
    #[label(tr! { "zh-Hans" => "矩形选区", "zh-Hant" => "矩形選區", "en" => "Rectangle", "ja" => "長方形選択", "ko" => "사각형 선택" })]
    Rectangle,
    #[label(tr! { "zh-Hans" => "椭圆选区", "zh-Hant" => "橢圓選區", "en" => "Ellipse", "ja" => "楕円選択", "ko" => "타원 선택" })]
    Ellipse,
    #[label(tr! { "zh-Hans" => "多边形套索", "zh-Hant" => "多邊形套索", "en" => "Polygon Lasso", "ja" => "折れ線選択", "ko" => "다각형 올가미" })]
    Polygon,
}

/// Selection pen operating mode (paint/add vs erase/subtract).
#[value]
pub enum SelectionPenMode {
    #[label(tr! { "zh-Hans" => "增加选区", "zh-Hant" => "增加選區", "en" => "Add", "ja" => "追加", "ko" => "추가" })]
    Add,
    #[label(tr! { "zh-Hans" => "擦除选区", "zh-Hant" => "擦除選區", "en" => "Erase", "ja" => "消去", "ko" => "지우기" })]
    Erase,
}

/// Photoshop-style vector pen operating mode (Path vs Shape).
#[value]
pub enum VectorPenMode {
    #[label(tr! { "zh-Hans" => "路径", "zh-Hant" => "路徑", "en" => "Path", "ja" => "パス", "ko" => "패스" })]
    Path,
    #[label(tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "シェイプ", "ko" => "모양" })]
    Shape,
}

/// Built-in brush tip base shape.
#[value]
pub enum BrushShapeKind {
    #[label(tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" })]
    Circle,
    #[label(tr! { "zh-Hans" => "三角形", "zh-Hant" => "三角形", "en" => "Triangle", "ja" => "三角形", "ko" => "삼각형" })]
    Triangle,
    #[label(tr! { "zh-Hans" => "方形", "zh-Hant" => "方形", "en" => "Square", "ja" => "四角形", "ko" => "사각형" })]
    Square,
    #[label(tr! { "zh-Hans" => "星形", "zh-Hant" => "星形", "en" => "Star", "ja" => "星形", "ko" => "별형" })]
    Star,
}

/// All 28 layer blend modes (27 classic blend modes + PassThrough for layer groups).
#[value]
pub enum BlendMode {
    #[label(tr! { "zh-Hans" => "正常", "zh-Hant" => "正常", "en" => "Normal", "ja" => "通常", "ko" => "표준" })]
    Normal,
    #[label(tr! { "zh-Hans" => "穿透", "zh-Hant" => "穿透", "en" => "Pass Through", "ja" => "通過", "ko" => "통과" })]
    PassThrough,
    #[label(tr! { "zh-Hans" => "正片叠底", "zh-Hant" => "色彩增值", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" })]
    Multiply,
    #[label(tr! { "zh-Hans" => "溶解", "zh-Hant" => "溶解", "en" => "Dissolve", "ja" => "ディザ合成", "ko" => "디졸브" })]
    Dissolve,
    #[label(tr! { "zh-Hans" => "变暗", "zh-Hant" => "變暗", "en" => "Darken", "ja" => "比較(暗)", "ko" => "어둡게 하기" })]
    Darken,
    #[label(tr! { "zh-Hans" => "颜色加深", "zh-Hant" => "顏色加深", "en" => "Color Burn", "ja" => "焼き込みカラー", "ko" => "색상 번" })]
    ColorBurn,
    #[label(tr! { "zh-Hans" => "线性加深", "zh-Hant" => "線性加深", "en" => "Linear Burn", "ja" => "焼き込み(リニア)", "ko" => "선형 번" })]
    LinearBurn,
    #[label(tr! { "zh-Hans" => "深色", "zh-Hant" => "深色", "en" => "Darker Color", "ja" => "カラー比較(暗)", "ko" => "어두운 색상" })]
    DarkerColor,
    #[label(tr! { "zh-Hans" => "变亮", "zh-Hant" => "變亮", "en" => "Lighten", "ja" => "比較(明)", "ko" => "밝게 하기" })]
    Lighten,
    #[label(tr! { "zh-Hans" => "滤色", "zh-Hant" => "濾色", "en" => "Screen", "ja" => "スクリーン", "ko" => "스크린" })]
    Screen,
    #[label(tr! { "zh-Hans" => "颜色减淡", "zh-Hant" => "加亮顏色", "en" => "Color Dodge", "ja" => "覆い焼きカラー", "ko" => "색상 닷지" })]
    ColorDodge,
    #[label(tr! { "zh-Hans" => "线性减淡", "zh-Hant" => "線性加亮", "en" => "Linear Dodge", "ja" => "覆い焼き(リニア)", "ko" => "선형 닷지" })]
    LinearDodge,
    #[label(tr! { "zh-Hans" => "浅色", "zh-Hant" => "淺色", "en" => "Lighter Color", "ja" => "カラー比較(明)", "ko" => "밝은 색상" })]
    LighterColor,
    #[label(tr! { "zh-Hans" => "叠加", "zh-Hant" => "覆蓋", "en" => "Overlay", "ja" => "オーバーレイ", "ko" => "오버레이" })]
    Overlay,
    #[label(tr! { "zh-Hans" => "柔光", "zh-Hant" => "柔光", "en" => "Soft Light", "ja" => "ソフトライト", "ko" => "소프트 라이트" })]
    SoftLight,
    #[label(tr! { "zh-Hans" => "强光", "zh-Hant" => "實光", "en" => "Hard Light", "ja" => "ハードライト", "ko" => "하드 라이트" })]
    HardLight,
    #[label(tr! { "zh-Hans" => "亮光", "zh-Hant" => "強烈光源", "en" => "Vivid Light", "ja" => "ビビッドライト", "ko" => "비비드 라이트" })]
    VividLight,
    #[label(tr! { "zh-Hans" => "线性光", "zh-Hant" => "線性光源", "en" => "Linear Light", "ja" => "リニアライト", "ko" => "선형 라이트" })]
    LinearLight,
    #[label(tr! { "zh-Hans" => "点光", "zh-Hant" => "點光源", "en" => "Pin Light", "ja" => "ピンライト", "ko" => "핀 라이트" })]
    PinLight,
    #[label(tr! { "zh-Hans" => "实色混合", "zh-Hant" => "實色疊印混合", "en" => "Hard Mix", "ja" => "ハードミックス", "ko" => "하드 혼합" })]
    HardMix,
    #[label(tr! { "zh-Hans" => "差值", "zh-Hant" => "差異化", "en" => "Difference", "ja" => "差の絶対値", "ko" => "차이" })]
    Difference,
    #[label(tr! { "zh-Hans" => "排除", "zh-Hant" => "排除", "en" => "Exclusion", "ja" => "除外", "ko" => "제외" })]
    Exclusion,
    #[label(tr! { "zh-Hans" => "减去", "zh-Hant" => "減去", "en" => "Subtract", "ja" => "減算", "ko" => "빼기" })]
    Subtract,
    #[label(tr! { "zh-Hans" => "划分", "zh-Hant" => "分割", "en" => "Divide", "ja" => "除算", "ko" => "나누기" })]
    Divide,
    #[label(tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" })]
    Hue,
    #[label(tr! { "zh-Hans" => "饱和度", "zh-Hant" => "飽和度", "en" => "Saturation", "ja" => "彩度", "ko" => "채도" })]
    Saturation,
    #[label(tr! { "zh-Hans" => "颜色", "zh-Hant" => "顏色", "en" => "Color", "ja" => "カラー", "ko" => "색상" })]
    Color,
    #[label(tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Luminosity", "ja" => "輝度", "ko" => "광도" })]
    Luminosity,
}

/// All 12 layer filters & adjustments (plus export softening & SVG vectorization in export).
#[value]
pub enum FilterKind {
    #[label(tr! { "zh-Hans" => "边缘柔化", "zh-Hant" => "邊緣柔化", "en" => "Edge Softening", "ja" => "エッジの滑らか化", "ko" => "가장자리 부드럽게" })]
    EdgeSoftening,
    #[label(tr! { "zh-Hans" => "线条收窄", "zh-Hant" => "線條收窄", "en" => "Line Narrow", "ja" => "線幅修正(細く)", "ko" => "선 가늘게" })]
    LineNarrow,
    #[label(tr! { "zh-Hans" => "填色扩展", "zh-Hant" => "填色擴展", "en" => "Fill Expand", "ja" => "塗り拡張", "ko" => "채우기 확장" })]
    FillExpand,
    #[label(tr! { "zh-Hans" => "高斯模糊", "zh-Hant" => "高斯模糊", "en" => "Gaussian Blur", "ja" => "ガウスぼかし", "ko" => "가우시안 블러" })]
    GaussianBlur,
    #[label(tr! { "zh-Hans" => "去除漏色", "zh-Hant" => "去除漏色", "en" => "Leak Removal", "ja" => "塗り残し除去", "ko" => "빈틈 채우기" })]
    LeakRemoval,
    #[label(tr! { "zh-Hans" => "色相/饱和度", "zh-Hant" => "色相/飽和度", "en" => "Hue / Saturation", "ja" => "色相・彩度", "ko" => "색조/채도" })]
    HueSaturation,
    #[label(tr! { "zh-Hans" => "亮度/对比度", "zh-Hant" => "亮度/對比度", "en" => "Brightness / Contrast", "ja" => "明るさ・コントラスト", "ko" => "밝기/대비" })]
    BrightnessContrast,
    #[label(tr! { "zh-Hans" => "色彩范围减色", "zh-Hant" => "色彩範圍減色", "en" => "Color Range", "ja" => "減色", "ko" => "색상 범위 축소" })]
    ColorRange,
    #[label(tr! { "zh-Hans" => "黑白调整", "zh-Hant" => "黑白調整", "en" => "Black & White", "ja" => "白黒調整", "ko" => "흑백 조정" })]
    BlackWhite,
    #[label(tr! { "zh-Hans" => "二值化", "zh-Hant" => "二值化", "en" => "Binarize", "ja" => "二値化", "ko" => "이진화" })]
    Binarize,
    #[label(tr! { "zh-Hans" => "提取线稿（扫描纸绘）", "zh-Hant" => "擷取線稿（掃描紙繪）", "en" => "Extract Line Art (Scan Paper)", "ja" => "線画抽出（紙スキャン）", "ko" => "선화 추출 (스캔 종이)" })]
    ScanPaperDrawing,
    #[label(tr! { "zh-Hans" => "颜色反相", "zh-Hant" => "顏色反相", "en" => "Invert Colors", "ja" => "階調の反転", "ko" => "색상 반전" })]
    Invert,
}

/// Perspective ruler mode.
#[value]
pub enum PerspectiveMode {
    #[label(tr! { "zh-Hans" => "关", "zh-Hant" => "關", "en" => "Off", "ja" => "切", "ko" => "끔" })]
    Off,
    #[label(tr! { "zh-Hans" => "1点", "zh-Hant" => "1點", "en" => "1P", "ja" => "1点", "ko" => "1점" })]
    OnePoint,
    #[label(tr! { "zh-Hans" => "2点", "zh-Hant" => "2點", "en" => "2P", "ja" => "2点", "ko" => "2점" })]
    TwoPoint,
    #[label(tr! { "zh-Hans" => "3点", "zh-Hant" => "3點", "en" => "3P", "ja" => "3点", "ko" => "3점" })]
    ThreePoint,
}

/// Canvas painting symmetry ruler mode.
#[value]
pub enum SymmetryMode {
    #[label(tr! { "zh-Hans" => "关", "zh-Hant" => "關", "en" => "Off", "ja" => "切", "ko" => "끔" })]
    Off,
    #[label(tr! { "zh-Hans" => "垂直对称", "zh-Hant" => "垂直對稱", "en" => "Vertical", "ja" => "左右対称", "ko" => "수직 대칭" })]
    Vertical,
    #[label(tr! { "zh-Hans" => "水平对称", "zh-Hant" => "水平對稱", "en" => "Horizontal", "ja" => "上下対称", "ko" => "수평 대칭" })]
    Horizontal,
    #[label(tr! { "zh-Hans" => "四象限对称", "zh-Hant" => "四象限對稱", "en" => "Both Axes", "ja" => "上下左右対称", "ko" => "상하좌우 대칭" })]
    Both,
    #[label(tr! { "zh-Hans" => "万花筒对称", "zh-Hant" => "萬花筒對稱", "en" => "Radial", "ja" => "放射対称", "ko" => "방사형 대칭" })]
    Radial,
}

/// Four color picker views.
#[value]
pub enum ColorPickerMode {
    #[label(tr! { "zh-Hans" => "色板方框", "zh-Hant" => "色板方框", "en" => "Square", "ja" => "四角", "ko" => "사각형" })]
    Square,
    #[label(tr! { "zh-Hans" => "色环", "zh-Hant" => "色環", "en" => "Wheel", "ja" => "カラーサークル", "ko" => "색상환" })]
    Wheel,
    #[label(tr! { "zh-Hans" => "数值滑块", "zh-Hant" => "數值滑桿", "en" => "Sliders", "ja" => "スライダー", "ko" => "슬라이더" })]
    Sliders,
    #[label(tr! { "zh-Hans" => "色卡面板", "zh-Hant" => "色卡面板", "en" => "Swatches", "ja" => "スウォッチ", "ko" => "견본" })]
    Swatches,
}

/// Manga text alignment.
#[value]
pub enum TextAlign {
    #[label(tr! { "zh-Hans" => "左对齐", "zh-Hant" => "靠左對齊", "en" => "Left", "ja" => "左揃え", "ko" => "왼쪽 맞춤" })]
    Left,
    #[label(tr! { "zh-Hans" => "居中", "zh-Hant" => "置中", "en" => "Center", "ja" => "中央揃え", "ko" => "가운데 맞춤" })]
    Center,
    #[label(tr! { "zh-Hans" => "右对齐", "zh-Hant" => "靠右對齊", "en" => "Right", "ja" => "右揃え", "ko" => "오른쪽 맞춤" })]
    Right,
}

/// Manga text writing orientation.
#[value]
pub enum TextOrientation {
    #[label(tr! { "zh-Hans" => "横排", "zh-Hant" => "橫排", "en" => "Horizontal", "ja" => "横書き", "ko" => "가로쓰기" })]
    Horizontal,
    #[label(tr! { "zh-Hans" => "竖排", "zh-Hant" => "直排", "en" => "Vertical", "ja" => "縦書き", "ko" => "세로쓰기" })]
    Vertical,
}

/// Image resize resampling filter.
#[value]
pub enum ResampleMode {
    #[label(tr! { "zh-Hans" => "最近邻", "zh-Hant" => "最近鄰", "en" => "Nearest", "ja" => "ニアレストネイバー", "ko" => "최근접 이웃" })]
    Nearest,
    #[label(tr! { "zh-Hans" => "双线性", "zh-Hant" => "雙線性", "en" => "Bilinear", "ja" => "バイリニア", "ko" => "이중선형" })]
    Bilinear,
}

/// 9-grid canvas resize anchor.
#[value]
pub enum CanvasAnchor {
    #[label(tr! { "zh-Hans" => "左上", "zh-Hant" => "左上", "en" => "Top Left", "ja" => "左上", "ko" => "좌상단" })]
    TopLeft,
    #[label(tr! { "zh-Hans" => "正上", "zh-Hant" => "正上", "en" => "Top Center", "ja" => "上", "ko" => "상단" })]
    TopCenter,
    #[label(tr! { "zh-Hans" => "右上", "zh-Hant" => "右上", "en" => "Top Right", "ja" => "右上", "ko" => "우상단" })]
    TopRight,
    #[label(tr! { "zh-Hans" => "正左", "zh-Hant" => "正左", "en" => "Middle Left", "ja" => "左", "ko" => "좌측" })]
    MiddleLeft,
    #[label(tr! { "zh-Hans" => "居中", "zh-Hant" => "居中", "en" => "Center", "ja" => "中央", "ko" => "중앙" })]
    Center,
    #[label(tr! { "zh-Hans" => "正右", "zh-Hant" => "正右", "en" => "Middle Right", "ja" => "右", "ko" => "우측" })]
    MiddleRight,
    #[label(tr! { "zh-Hans" => "左下", "zh-Hant" => "左下", "en" => "Bottom Left", "ja" => "左下", "ko" => "좌하단" })]
    BottomLeft,
    #[label(tr! { "zh-Hans" => "正下", "zh-Hant" => "正下", "en" => "Bottom Center", "ja" => "下", "ko" => "하단" })]
    BottomCenter,
    #[label(tr! { "zh-Hans" => "右下", "zh-Hant" => "右下", "en" => "Bottom Right", "ja" => "右下", "ko" => "우하단" })]
    BottomRight,
}

/// Export mode: bitmap or vectorized SVG.
#[value]
pub enum ExportModeKind {
    #[label(tr! { "zh-Hans" => "位图", "zh-Hant" => "點陣圖", "en" => "Bitmap", "ja" => "ビットマップ", "ko" => "비트맵" })]
    Bitmap,
    #[label(tr! { "zh-Hans" => "矢量 SVG", "zh-Hant" => "向量 SVG", "en" => "Vector SVG", "ja" => "ベクター SVG", "ko" => "벡터 SVG" })]
    Vector,
}

/// Bitmap export container format.
#[value]
pub enum BitmapExportFormat {
    #[label(tr! { "zh-Hans" => "PNG", "zh-Hant" => "PNG", "en" => "PNG", "ja" => "PNG", "ko" => "PNG" })]
    Png,
    #[label(tr! { "zh-Hans" => "WebP", "zh-Hant" => "WebP", "en" => "WebP", "ja" => "WebP", "ko" => "WebP" })]
    Webp,
}

/// Palette export file format.
#[value]
pub enum PaletteExportFormat {
    #[label(tr! { "zh-Hans" => "GIMP (.gpl)", "zh-Hant" => "GIMP (.gpl)", "en" => "GIMP (.gpl)", "ja" => "GIMP (.gpl)", "ko" => "GIMP (.gpl)" })]
    Gpl,
    #[label(tr! { "zh-Hans" => "Aseprite (.ase)", "zh-Hant" => "Aseprite (.ase)", "en" => "Aseprite (.ase)", "ja" => "Aseprite (.ase)", "ko" => "Aseprite (.ase)" })]
    Ase,
    #[label(tr! { "zh-Hans" => "Aseprite (.aseprite)", "zh-Hant" => "Aseprite (.aseprite)", "en" => "Aseprite (.aseprite)", "ja" => "Aseprite (.aseprite)", "ko" => "Aseprite (.aseprite)" })]
    Aseprite,
    #[label(tr! { "zh-Hans" => "JSON (.json)", "zh-Hant" => "JSON (.json)", "en" => "JSON (.json)", "ja" => "JSON (.json)", "ko" => "JSON (.json)" })]
    Json,
}

/// Minecraft Bedrock reference model selection.
#[value]
pub enum BedrockModelKind {
    #[label(tr! { "zh-Hans" => "Steve", "zh-Hant" => "Steve", "en" => "Steve", "ja" => "Steve", "ko" => "Steve" })]
    Steve,
    #[label(tr! { "zh-Hans" => "Alex", "zh-Hant" => "Alex", "en" => "Alex", "ja" => "Alex", "ko" => "Alex" })]
    Alex,
    #[label(tr! { "zh-Hans" => "方块", "zh-Hant" => "方塊", "en" => "Cube", "ja" => "ブロック", "ko" => "큐브" })]
    Cube,
    #[label(tr! { "zh-Hans" => "自定义 JSON", "zh-Hant" => "自訂 JSON", "en" => "Custom JSON", "ja" => "カスタム JSON", "ko" => "사용자 JSON" })]
    Custom,
}

/// Bedrock 3D viewport multi-view layout.
#[value]
pub enum BedrockViewMode {
    #[label(tr! { "zh-Hans" => "单视图", "zh-Hant" => "單檢視", "en" => "Single", "ja" => "単一ビュー", "ko" => "단일 뷰" })]
    Single,
    #[label(tr! { "zh-Hans" => "四视图", "zh-Hant" => "四檢視", "en" => "Quad", "ja" => "4画面", "ko" => "4분할 뷰" })]
    Quad,
    #[label(tr! { "zh-Hans" => "六视图", "zh-Hant" => "六檢視", "en" => "Six-View", "ja" => "6画面", "ko" => "6분할 뷰" })]
    SixView,
}

/// Bedrock offline bake renderer preset.
#[value]
pub enum BakePreset {
    #[label(tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Normal", "ja" => "標準", "ko" => "표준" })]
    Normal,
    #[label(tr! { "zh-Hans" => "电影光影", "zh-Hant" => "電影光影", "en" => "Cinematic", "ja" => "シネマティック", "ko" => "시네마틱" })]
    Cinematic,
    #[label(tr! { "zh-Hans" => "Cycles 烘焙", "zh-Hant" => "Cycles 烘焙", "en" => "Cycles", "ja" => "Cycles", "ko" => "Cycles" })]
    Cycles,
}

/// Bedrock offline bake resolution preset.
#[value]
pub enum BakeResolution {
    #[label(tr! { "zh-Hans" => "HD (1280×720)", "zh-Hant" => "HD (1280×720)", "en" => "HD (1280×720)", "ja" => "HD (1280×720)", "ko" => "HD (1280×720)" })]
    Hd,
    #[label(tr! { "zh-Hans" => "FHD (1920×1080)", "zh-Hant" => "FHD (1920×1080)", "en" => "FHD (1920×1080)", "ja" => "FHD (1920×1080)", "ko" => "FHD (1920×1080)" })]
    FullHd,
    #[label(tr! { "zh-Hans" => "QHD (2560×1440)", "zh-Hant" => "QHD (2560×1440)", "en" => "QHD (2560×1440)", "ja" => "QHD (2560×1440)", "ko" => "QHD (2560×1440)" })]
    Qhd,
    #[label(tr! { "zh-Hans" => "4K (3840×2160)", "zh-Hant" => "4K (3840×2160)", "en" => "4K (3840×2160)", "ja" => "4K (3840×2160)", "ko" => "4K (3840×2160)" })]
    Uhd4k,
    #[label(tr! { "zh-Hans" => "自定义", "zh-Hant" => "自訂", "en" => "Custom", "ja" => "カスタム", "ko" => "사용자 지정" })]
    Custom,
}

/// Bedrock progressive path-tracing photography atmosphere preset.
#[value]
pub enum BakeAtmosphere {
    #[label(tr! { "zh-Hans" => "晨曦水镜", "zh-Hant" => "晨曦水鏡", "en" => "Dawn Water", "ja" => "朝焼けの水鏡", "ko" => "새벽 물거울" })]
    DawnWater,
    #[label(tr! { "zh-Hans" => "日落火烧云", "zh-Hant" => "日落火燒雲", "en" => "Sunset Clouds", "ja" => "夕焼け雲", "ko" => "노을 구름" })]
    SunsetClouds,
    #[label(tr! { "zh-Hans" => "月夜微光", "zh-Hant" => "月夜微光", "en" => "Moonlit Night", "ja" => "月夜の微光", "ko" => "달밤의 미광" })]
    MoonlitNight,
    #[label(tr! { "zh-Hans" => "手办棚拍", "zh-Hant" => "公仔棚拍", "en" => "Studio Figure", "ja" => "フィギュア撮影", "ko" => "피규어 스튜디오" })]
    StudioFigure,
    #[label(tr! { "zh-Hans" => "透明精修", "zh-Hant" => "透明精修", "en" => "Transparent Cutout", "ja" => "透過仕上げ", "ko" => "투명 누끼" })]
    TransparentCutout,
}

/// Bedrock physical ground plane material preset.
#[value]
pub enum BakeGroundMaterial {
    #[label(tr! { "zh-Hans" => "浅水镜面", "zh-Hant" => "淺水鏡面", "en" => "Water Mirror", "ja" => "浅瀬の水鏡", "ko" => "얕은 수면 거울" })]
    WaterMirror,
    #[label(tr! { "zh-Hans" => "雨后湿地", "zh-Hant" => "雨後濕地", "en" => "Wet Reflective", "ja" => "雨上がりの路面", "ko" => "젖은 반사 지면" })]
    WetReflective,
    #[label(tr! { "zh-Hans" => "影棚地台", "zh-Hant" => "影棚地台", "en" => "Studio Floor", "ja" => "スタジオ床", "ko" => "스튜디오 바닥" })]
    StudioFloor,
    #[label(tr! { "zh-Hans" => "柔光素面", "zh-Hant" => "柔光素面", "en" => "Matte Ground", "ja" => "マット地面", "ko" => "매트 지면" })]
    MatteGround,
    #[label(tr! { "zh-Hans" => "透明捕影", "zh-Hant" => "透明捕影", "en" => "Transparent Shadow", "ja" => "透過シャドウ", "ko" => "투명 그림자" })]
    TransparentShadow,
}

/// Bedrock offline export & progressive target sample quality preset.
#[value]
pub enum BakeQuality {
    #[label(tr! { "zh-Hans" => "快速 32 spp", "zh-Hant" => "快速 32 spp", "en" => "Fast (32 spp)", "ja" => "高速 32 spp", "ko" => "빠름 32 spp" })]
    Fast,
    #[label(tr! { "zh-Hans" => "标准 64 spp", "zh-Hant" => "標準 64 spp", "en" => "Standard (64 spp)", "ja" => "標準 64 spp", "ko" => "표준 64 spp" })]
    Standard,
    #[label(tr! { "zh-Hans" => "电影 128 spp", "zh-Hant" => "電影 128 spp", "en" => "Cinema (128 spp)", "ja" => "シネマ 128 spp", "ko" => "시네마 128 spp" })]
    Cinema,
    #[label(tr! { "zh-Hans" => "极致 256 spp", "zh-Hant" => "極致 256 spp", "en" => "Ultra (256 spp)", "ja" => "ウルトラ 256 spp", "ko" => "울트라 256 spp" })]
    Ultra,
}

/// Cube 3D Text 7 independent material faces.
#[value]
pub enum CubeMaterialFace {
    #[label(tr! { "zh-Hans" => "正面", "zh-Hant" => "正面", "en" => "Front", "ja" => "前面", "ko" => "앞면" })]
    Front,
    #[label(tr! { "zh-Hans" => "背面", "zh-Hant" => "背面", "en" => "Back", "ja" => "背面", "ko" => "뒷면" })]
    Back,
    #[label(tr! { "zh-Hans" => "顶面", "zh-Hant" => "頂面", "en" => "Up", "ja" => "上面", "ko" => "윗면" })]
    Up,
    #[label(tr! { "zh-Hans" => "底面", "zh-Hant" => "底面", "en" => "Down", "ja" => "下面", "ko" => "아랫면" })]
    Down,
    #[label(tr! { "zh-Hans" => "左侧面", "zh-Hant" => "左側面", "en" => "Left", "ja" => "左面", "ko" => "왼쪽 면" })]
    Left,
    #[label(tr! { "zh-Hans" => "右侧面", "zh-Hant" => "右側面", "en" => "Right", "ja" => "右面", "ko" => "오른쪽 면" })]
    Right,
    #[label(tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Outline", "ja" => "輪郭", "ko" => "외곽선" })]
    Outline,
}

/// Cube 3D Text material fill mode.
#[value]
pub enum CubeMaterialMode {
    #[label(tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Color", "ja" => "単色", "ko" => "단색" })]
    Color,
    #[label(tr! { "zh-Hans" => "渐变", "zh-Hant" => "漸層", "en" => "Gradient", "ja" => "グラデーション", "ko" => "그라데이션" })]
    Gradient,
    #[label(tr! { "zh-Hans" => "贴图", "zh-Hant" => "貼圖", "en" => "Texture", "ja" => "テクスチャ", "ko" => "텍스처" })]
    Texture,
}

/// Cube 3D Text 8 highlight overlay modes.
#[value]
pub enum CubeOverlayKind {
    #[label(tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "None", "ja" => "なし", "ko" => "없음" })]
    None,
    #[label(tr! { "zh-Hans" => "高光", "zh-Hant" => "高光", "en" => "Specular", "ja" => "スペキュラ", "ko" => "스페큘러" })]
    Specular,
    #[label(tr! { "zh-Hans" => "光泽", "zh-Hant" => "光澤", "en" => "Gloss", "ja" => "光沢", "ko" => "광택" })]
    Gloss,
    #[label(tr! { "zh-Hans" => "轮廓光", "zh-Hant" => "輪廓光", "en" => "Rim Light", "ja" => "リムライト", "ko" => "림 라이트" })]
    Rim,
    #[label(tr! { "zh-Hans" => "金属", "zh-Hant" => "金屬", "en" => "Metallic", "ja" => "メタリック", "ko" => "메탈릭" })]
    Metallic,
    #[label(tr! { "zh-Hans" => "霓虹描边", "zh-Hant" => "霓虹描邊", "en" => "Outline Glow", "ja" => "輪郭発光", "ko" => "외곽선 발광" })]
    OutlineGlow,
    #[label(tr! { "zh-Hans" => "渐层扫光", "zh-Hant" => "漸層掃光", "en" => "Gradient Sheen", "ja" => "シマー", "ko" => "그라데이션 광택" })]
    GradientSheen,
    #[label(tr! { "zh-Hans" => "卡通着色", "zh-Hant" => "卡通著色", "en" => "Toon", "ja" => "トゥーン", "ko" => "툰 셰이딩" })]
    Toon,
}

/// Cube 3D Text export formats.
#[value]
pub enum CubeExportFormat {
    #[label(tr! { "zh-Hans" => "PNG 图像", "zh-Hant" => "PNG 圖像", "en" => "PNG Image", "ja" => "PNG 画像", "ko" => "PNG 이미지" })]
    Png,
    #[label(tr! { "zh-Hans" => "GLB 模型", "zh-Hant" => "GLB 模型", "en" => "GLB", "ja" => "GLB", "ko" => "GLB" })]
    Glb,
    #[label(tr! { "zh-Hans" => "glTF 模型", "zh-Hant" => "glTF 模型", "en" => "glTF", "ja" => "glTF", "ko" => "glTF" })]
    Gltf,
    #[label(tr! { "zh-Hans" => "OBJ 模型", "zh-Hant" => "OBJ 模型", "en" => "OBJ", "ja" => "OBJ", "ko" => "OBJ" })]
    Obj,
    #[label(tr! { "zh-Hans" => "STL 模型", "zh-Hant" => "STL 模型", "en" => "STL", "ja" => "STL", "ko" => "STL" })]
    Stl,
}

/// Application language override (5 locales + system).
#[value]
pub enum AppLocale {
    #[label(tr! { "zh-Hans" => "跟随系统", "zh-Hant" => "跟隨系統", "en" => "System", "ja" => "システムに従う", "ko" => "시스템 설정" })]
    System,
    #[label(tr! { "zh-Hans" => "简体中文", "zh-Hant" => "簡體中文", "en" => "Simplified Chinese", "ja" => "簡体字中国語", "ko" => "중국어(간체)" })]
    ZhHans,
    #[label(tr! { "zh-Hans" => "繁體中文", "zh-Hant" => "繁體中文", "en" => "Traditional Chinese", "ja" => "繁体字中国語", "ko" => "중국어(번체)" })]
    ZhHant,
    #[label(tr! { "zh-Hans" => "English", "zh-Hant" => "English", "en" => "English", "ja" => "English", "ko" => "English" })]
    En,
    #[label(tr! { "zh-Hans" => "日本語", "zh-Hant" => "日本語", "en" => "Japanese", "ja" => "日本語", "ko" => "일본어" })]
    Ja,
    #[label(tr! { "zh-Hans" => "한국어", "zh-Hant" => "한국어", "en" => "Korean", "ja" => "韓国語", "ko" => "한국어" })]
    Ko,
}

/// Application theme preference.
#[value]
pub enum AppThemeMode {
    #[label(tr! { "zh-Hans" => "跟随系统", "zh-Hant" => "跟隨系統", "en" => "System", "ja" => "システム", "ko" => "시스템" })]
    System,
    #[label(tr! { "zh-Hans" => "暗房深色", "zh-Hant" => "暗房深色", "en" => "Dark", "ja" => "ダーク", "ko" => "다크" })]
    Dark,
    #[label(tr! { "zh-Hans" => "浅色", "zh-Hant" => "淺色", "en" => "Light", "ja" => "ライト", "ko" => "라이트" })]
    Light,
}

/// Pure-neutral dark theme luminance preset (zero blue tint, R=G=B).
#[value]
pub enum DarkThemeTone {
    #[label(tr! { "zh-Hans" => "深石墨", "zh-Hant" => "深石墨", "en" => "Deep Graphite", "ja" => "ディープグラファイト", "ko" => "딥 그라파이트" })]
    DeepGraphite,
    #[label(tr! { "zh-Hans" => "中深灰", "zh-Hant" => "中深灰", "en" => "Balanced Gray", "ja" => "ミディアムグレー", "ko" => "밸런스 그레이" })]
    BalancedGray,
    #[label(tr! { "zh-Hans" => "柔光灰", "zh-Hant" => "柔光灰", "en" => "Soft Neutral", "ja" => "ソフトグレー", "ko" => "소프트 그레이" })]
    SoftNeutral,
}

/// Viewport canvas scaling / resampling filter mode.
#[value]
pub enum CanvasFilterMode {
    #[label(tr! { "zh-Hans" => "智能", "zh-Hant" => "智慧", "en" => "Smart", "ja" => "スマート", "ko" => "스마트" })]
    Smart,
    #[label(tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "부드럽게" })]
    Smooth,
    #[label(tr! { "zh-Hans" => "最邻近", "zh-Hant" => "最鄰近", "en" => "Nearest", "ja" => "ニアレスト", "ko" => "최근접" })]
    Nearest,
}

/// Exit confirmation strategy when unsaved canvas edits exist.
#[value]
pub enum ExitConfirmMode {
    #[label(tr! { "zh-Hans" => "不询问", "zh-Hant" => "不詢問", "en" => "Never", "ja" => "確認しない", "ko" => "묻지 않음" })]
    Never,
    #[label(tr! { "zh-Hans" => "当前画布未保存时", "zh-Hant" => "目前畫布未儲存時", "en" => "Current Canvas", "ja" => "現在のキャンバス", "ko" => "현재 캔버스" })]
    CurrentCanvas,
    #[label(tr! { "zh-Hans" => "所有画布未保存时", "zh-Hant" => "所有畫布未儲存時", "en" => "All Canvases", "ja" => "すべてのキャンバス", "ko" => "모든 캔버스" })]
    AllCanvases,
}

/// Preference dialog sections.
#[value]
pub enum PreferencesTab {
    #[label(tr! { "zh-Hans" => "常规", "zh-Hant" => "一般", "en" => "General", "ja" => "一般", "ko" => "일반" })]
    General,
    #[label(tr! { "zh-Hans" => "画布", "zh-Hant" => "畫布", "en" => "Canvas", "ja" => "キャンバス", "ko" => "캔버스" })]
    Canvas,
    #[label(tr! { "zh-Hans" => "笔刷与压感", "zh-Hant" => "筆刷與壓感", "en" => "Brush & Stylus", "ja" => "ブラシ・筆圧", "ko" => "브러시 및 필압" })]
    BrushStylus,
    #[label(tr! { "zh-Hans" => "工具栏", "zh-Hant" => "工具列", "en" => "Toolbar", "ja" => "ツールバー", "ko" => "도구 모음" })]
    Toolbar,
    #[label(tr! { "zh-Hans" => "存储与诊断", "zh-Hant" => "儲存與診斷", "en" => "Storage & Diagnostics", "ja" => "ストレージ・診断", "ko" => "저장소 및 진단" })]
    StorageDiagnostics,
    #[label(tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcuts", "ja" => "ショートカット", "ko" => "단축키" })]
    Shortcuts,
    #[label(tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" })]
    RuntimeLogs,
}

/// Concrete searchable preference setting items across all categories.
#[value]
pub enum PreferenceItemId {
    #[label(tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "None", "ja" => "なし", "ko" => "없음" })]
    None,
    #[label(tr! { "zh-Hans" => "界面语言", "zh-Hant" => "介面語言", "en" => "Interface Language", "ja" => "表示言語", "ko" => "표시 언어" })]
    InterfaceLanguage,
    #[label(tr! { "zh-Hans" => "主题模式", "zh-Hant" => "主題模式", "en" => "Theme Mode", "ja" => "テーマモード", "ko" => "테마 모드" })]
    ThemeMode,
    #[label(tr! { "zh-Hans" => "系统动态配色", "zh-Hant" => "系統動態配色", "en" => "System Dynamic Color", "ja" => "システム動的配色", "ko" => "시스템 동적 색상" })]
    SystemDynamicColor,
    #[label(tr! { "zh-Hans" => "深色明度预设", "zh-Hant" => "深色明度預設", "en" => "Dark Preset", "ja" => "ダーク明度", "ko" => "다크 명도 프리셋" })]
    DarkThemeTone,
    #[label(tr! { "zh-Hans" => "深色界面亮度", "zh-Hant" => "深色介面亮度", "en" => "Dark Brightness", "ja" => "ダーク UI 明度", "ko" => "다크 UI 밝기" })]
    DarkBrightness,
    #[label(tr! { "zh-Hans" => "性能与笔迹延迟浮层", "zh-Hant" => "效能與筆跡延遲浮層", "en" => "Performance & Latency HUD", "ja" => "パフォーマンス表示", "ko" => "성능 및 지연 오버레이" })]
    PerfOverlay,
    #[label(tr! { "zh-Hans" => "扩展插件", "zh-Hant" => "擴充外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" })]
    PluginManager,
    #[label(tr! { "zh-Hans" => "常用画幅", "zh-Hant" => "常用畫幅", "en" => "Common Presets", "ja" => "定番サイズ", "ko" => "자주 쓰는 규격" })]
    CanvasPresets,
    #[label(tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" })]
    DefaultCanvasWidth,
    #[label(tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" })]
    DefaultCanvasHeight,
    #[label(tr! { "zh-Hans" => "默认背景", "zh-Hant" => "預設背景", "en" => "Default Background", "ja" => "既定の背景", "ko" => "기본 배경" })]
    DefaultCanvasBackground,
    #[label(tr! { "zh-Hans" => "缩放过滤模式", "zh-Hant" => "縮放過濾模式", "en" => "Scaling Filter", "ja" => "拡大縮小補間", "ko" => "확대/축소 필터" })]
    CanvasFilterMode,
    #[label(tr! { "zh-Hans" => "双联压感校准台", "zh-Hant" => "雙聯筆壓校準台", "en" => "Dual Pressure Workbench", "ja" => "筆圧キャリブレーション台", "ko" => "듀얼 필압 보정 작업대" })]
    PressureLab,
    #[label(tr! { "zh-Hans" => "压感曲线 Gamma", "zh-Hant" => "筆壓曲線 Gamma", "en" => "Pressure Curve Gamma", "ja" => "筆圧カーブ Gamma", "ko" => "필압 커브 Gamma" })]
    PressureCurveGamma,
    #[label(tr! { "zh-Hans" => "启用压感", "zh-Hant" => "啟用筆壓", "en" => "Enable Pressure", "ja" => "筆圧を有効化", "ko" => "필압 사용" })]
    EnablePressure,
    #[label(tr! { "zh-Hans" => "画笔光标跟随压感", "zh-Hant" => "畫筆游標跟隨筆壓", "en" => "Brush Cursor Follows Pressure", "ja" => "ブラシカーソルが筆圧に追従", "ko" => "브러시 커서 필압 추종" })]
    BrushCursorFollowsPressure,
    #[label(tr! { "zh-Hans" => "允许手指触控绘制", "zh-Hant" => "允許手指觸控繪製", "en" => "Finger Touch Drawing", "ja" => "指での描画を許可", "ko" => "손가락 터치 그리기" })]
    FingerTouchDrawing,
    #[label(tr! { "zh-Hans" => "作画时屏蔽界面触控", "zh-Hant" => "作畫時屏蔽介面觸控", "en" => "Block UI Touch While Drawing", "ja" => "描画中UIタッチ無効", "ko" => "그리기 중 UI 터치 차단" })]
    BlockUiTouchWhileDrawing,
    #[label(tr! { "zh-Hans" => "触屏快捷浮钮", "zh-Hant" => "觸控快捷浮鈕", "en" => "Touch Quick Actions", "ja" => "タッチ操作ボタン", "ko" => "터치 빠른 버튼" })]
    TouchActionBar,
    #[label(tr! { "zh-Hans" => "模拟压感", "zh-Hant" => "模擬筆壓", "en" => "Simulate Pressure", "ja" => "疑似筆圧", "ko" => "가상 필압" })]
    SimulatePressure,
    #[label(tr! { "zh-Hans" => "自定义笔尖", "zh-Hant" => "自訂筆尖", "en" => "Custom Brush Tip", "ja" => "カスタム筆先", "ko" => "사용자 지정 브러시 팁" })]
    CustomBrushTip,
    #[label(tr! { "zh-Hans" => "画布拖动调笔刷", "zh-Hant" => "畫布拖曳調筆刷", "en" => "Canvas Brush Resize", "ja" => "ドラッグでブラシサイズ", "ko" => "캔버스 드래그 브러시 조절" })]
    BrushDragResize,
    #[label(tr! { "zh-Hans" => "快捷键方案", "zh-Hant" => "快捷鍵配置", "en" => "Shortcut Profile", "ja" => "ショートカット設定", "ko" => "단축키 프로필" })]
    ShortcutProfileActions,
    #[label(tr! { "zh-Hans" => "快捷键命令", "zh-Hant" => "快捷鍵命令", "en" => "Shortcut Command", "ja" => "ショートカットコマンド", "ko" => "단축키 명령" })]
    ShortcutCommand,
    #[label(tr! { "zh-Hans" => "撤销上限", "zh-Hant" => "還原上限", "en" => "Undo Limit", "ja" => "取り消し上限", "ko" => "실행 취소 한도" })]
    UndoHistoryLimit,
    #[label(tr! { "zh-Hans" => "自动保存清理阈值", "zh-Hant" => "自動儲存清理門檻", "en" => "Autosave Threshold", "ja" => "自動保存しきい値", "ko" => "자동 저장 정리 기준" })]
    AutosaveCleanupThreshold,
    #[label(tr! { "zh-Hans" => "自动保存占用", "zh-Hant" => "自動儲存佔用", "en" => "Autosave Usage", "ja" => "自動保存使用量", "ko" => "자동 저장 용량" })]
    AutosaveStorageUsage,
    #[label(tr! { "zh-Hans" => "手写板诊断", "zh-Hant" => "手寫板診斷", "en" => "Stylus Diagnostics", "ja" => "ペンタブレット診断", "ko" => "태블릿 진단" })]
    StylusDiagnostics,
    #[label(tr! { "zh-Hans" => "渲染诊断", "zh-Hant" => "渲染診斷", "en" => "Rendering Diagnostics", "ja" => "レンダリング診断", "ko" => "렌더링 진단" })]
    RenderDiagnostics,
    #[label(tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" })]
    RuntimeLogs,
    #[label(tr! { "zh-Hans" => "退出时未保存询问", "zh-Hant" => "退出時未儲存詢問", "en" => "Unsaved Exit Prompt", "ja" => "終了時の未保存確認", "ko" => "종료 시 미저장 확인" })]
    ExitConfirmMode,
    #[label(tr! { "zh-Hans" => "显示悬停提示", "zh-Hant" => "顯示懸停提示", "en" => "Show Hover Tooltips", "ja" => "ホバーツールチップを表示", "ko" => "호버 툴팁 표시" })]
    ShowTooltips,
    #[label(tr! { "zh-Hans" => "左侧工具栏", "zh-Hant" => "左側工具列", "en" => "Left Toolbar", "ja" => "左ツールバー", "ko" => "왼쪽 도구 모음" })]
    ToolbarCustomize,
}

/// Runtime log capture & viewer minimum severity level (`bern::logs::Level`).
#[value]
pub enum RuntimeLogLevel {
    #[label(tr! { "zh-Hans" => "Trace", "zh-Hant" => "Trace", "en" => "Trace", "ja" => "Trace", "ko" => "Trace" })]
    Trace,
    #[label(tr! { "zh-Hans" => "Debug", "zh-Hant" => "Debug", "en" => "Debug", "ja" => "Debug", "ko" => "Debug" })]
    Debug,
    #[label(tr! { "zh-Hans" => "Info", "zh-Hant" => "Info", "en" => "Info", "ja" => "Info", "ko" => "Info" })]
    Info,
    #[label(tr! { "zh-Hans" => "Warn", "zh-Hant" => "Warn", "en" => "Warn", "ja" => "Warn", "ko" => "Warn" })]
    Warn,
    #[label(tr! { "zh-Hans" => "Error", "zh-Hant" => "Error", "en" => "Error", "ja" => "Error", "ko" => "Error" })]
    Error,
}

/// One structured entry returned by the read-only `runtime_logs` query.
#[value]
pub struct RuntimeLogEntry {
    pub seq: i64,
    #[content]
    pub time: String,
    pub level: RuntimeLogLevel,
    #[content]
    pub level_label: String,
    #[content]
    pub source: String,
    #[content]
    pub target: String,
    #[content]
    pub message: String,
    #[content]
    pub raw_line: String,
}

/// Filtered snapshot of the in-memory `bern::logs` ring buffer.
#[value]
pub struct RuntimeLogSnapshot {
    pub entries: Vec<RuntimeLogEntry>,
    pub latest_seq: i64,
    pub dropped: i64,
    pub count: i64,
}

/// Apple Pencil double-tap / squeeze configurable action.
#[value]
pub enum PencilAction {
    #[label(tr! { "zh-Hans" => "跟随系统", "zh-Hant" => "跟隨系統", "en" => "System Default", "ja" => "システム設定", "ko" => "시스템 기본값" })]
    Default,
    #[label(tr! { "zh-Hans" => "切换橡皮擦", "zh-Hant" => "切換橡皮擦", "en" => "Switch Eraser", "ja" => "消しゴム切替", "ko" => "지우개 전환" })]
    SwitchEraser,
    #[label(tr! { "zh-Hans" => "切换上一工具", "zh-Hant" => "切換上一工具", "en" => "Switch Previous Tool", "ja" => "前のツールに切替", "ko" => "이전 도구 전환" })]
    SwitchPrevious,
    #[label(tr! { "zh-Hans" => "开关色盘面板", "zh-Hant" => "開關色盤面板", "en" => "Toggle Color Panel", "ja" => "カラーパネル切替", "ko" => "색상 패널 전환" })]
    ToggleColorPanel,
    #[label(tr! { "zh-Hans" => "撤销", "zh-Hant" => "還原", "en" => "Undo", "ja" => "取り消す", "ko" => "실행 취소" })]
    Undo,
    #[label(tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" })]
    Eyedropper,
    #[label(tr! { "zh-Hans" => "无操作", "zh-Hant" => "無操作", "en" => "Ignore", "ja" => "無視", "ko" => "무시" })]
    Ignore,
}

/// All 14 modal dialogs + filter & Bedrock bake dialog routes.
#[value]
pub enum DialogKind {
    #[label(tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "None", "ja" => "なし", "ko" => "없음" })]
    None,
    #[label(tr! { "zh-Hans" => "关于 MisaRin2", "zh-Hant" => "關於 MisaRin2", "en" => "About MisaRin2", "ja" => "MisaRin2 について", "ko" => "MisaRin2 정보" })]
    About,
    #[label(tr! { "zh-Hans" => "新建画布", "zh-Hant" => "新建畫布", "en" => "New Canvas", "ja" => "新規キャンバス", "ko" => "새 캔버스" })]
    NewCanvas,
    #[label(tr! { "zh-Hans" => "修改画布大小", "zh-Hant" => "修改畫布大小", "en" => "Canvas Size", "ja" => "キャンバスサイズ", "ko" => "캔버스 크기" })]
    CanvasSize,
    #[label(tr! { "zh-Hans" => "修改图像大小", "zh-Hant" => "修改圖像大小", "en" => "Image Size", "ja" => "画像解像度", "ko" => "이미지 크기" })]
    ImageSize,
    #[label(tr! { "zh-Hans" => "导出作品", "zh-Hant" => "匯出作品", "en" => "Export", "ja" => "書き出し", "ko" => "내보내기" })]
    Export,
    #[label(tr! { "zh-Hans" => "偏好设置", "zh-Hant" => "偏好設定", "en" => "Preferences", "ja" => "環境設定", "ko" => "환경설정" })]
    Preferences,
    #[label(tr! { "zh-Hans" => "笔刷库管理", "zh-Hant" => "筆刷庫管理", "en" => "Brush Library", "ja" => "ブラシライブラリ", "ko" => "브러시 라이브러리" })]
    BrushLibrary,
    #[label(tr! { "zh-Hans" => "笔刷编辑器", "zh-Hant" => "筆刷編輯器", "en" => "Brush Editor", "ja" => "ブラシエディター", "ko" => "브러시 편집기" })]
    BrushEditor,
    #[label(tr! { "zh-Hans" => "系统字体选择", "zh-Hant" => "系統字體選擇", "en" => "Font Picker", "ja" => "フォント選択", "ko" => "글꼴 선택" })]
    FontPicker,
    #[label(tr! { "zh-Hans" => "3D 艺术字生成器", "zh-Hant" => "3D 藝術字產生器", "en" => "Cube 3D Text", "ja" => "3D テキスト生成", "ko" => "3D 아트 텍스트" })]
    Cube3dText,
    #[label(tr! { "zh-Hans" => "自动保存项目管理", "zh-Hant" => "自動儲存專案管理", "en" => "Autosave Manager", "ja" => "自動保存管理", "ko" => "자동 저장 관리" })]
    AutosaveManager,
    #[label(tr! { "zh-Hans" => "最近项目", "zh-Hant" => "最近專案", "en" => "Recent Projects", "ja" => "最近使った項目", "ko" => "최근 프로젝트" })]
    RecentProjects,
    #[label(tr! { "zh-Hans" => "SVG 栅格化尺寸", "zh-Hant" => "SVG 柵格化尺寸", "en" => "SVG Raster Size", "ja" => "SVG ラスタライズサイズ", "ko" => "SVG 래스터 크기" })]
    SvgRasterSize,
    #[label(tr! { "zh-Hans" => "滤镜预览", "zh-Hant" => "濾鏡預覽", "en" => "Filter Preview", "ja" => "フィルター", "ko" => "필터 미리보기" })]
    Filter,
    #[label(tr! { "zh-Hans" => "Bedrock 3D 离线烘焙", "zh-Hant" => "Bedrock 3D 離線烘焙", "en" => "Bedrock Offline Bake", "ja" => "Bedrock オフラインベイク", "ko" => "Bedrock 오프라인 베이크" })]
    BedrockBake,
    #[label(tr! { "zh-Hans" => "新建动作组", "zh-Hant" => "新增動作組", "en" => "New Action Set", "ja" => "新規アクションセット", "ko" => "새 액션 세트" })]
    NewActionSet,
    #[label(tr! { "zh-Hans" => "新建动作", "zh-Hant" => "新增動作", "en" => "New Action", "ja" => "新規アクション", "ko" => "새 액션" })]
    NewAction,
    #[label(tr! { "zh-Hans" => "动作选项", "zh-Hant" => "動作選項", "en" => "Action Options", "ja" => "アクションオプション", "ko" => "액션 옵션" })]
    ActionOptions,
    #[label(tr! { "zh-Hans" => "播放选项", "zh-Hant" => "播放選項", "en" => "Playback Options", "ja" => "再生オプション", "ko" => "재생 옵션" })]
    ActionPlaybackOptions,
    #[label(tr! { "zh-Hans" => "插入停止", "zh-Hant" => "插入停止", "en" => "Insert Stop", "ja" => "中止を挿入", "ko" => "정지 삽입" })]
    InsertActionStop,
    #[label(tr! { "zh-Hans" => "插入菜单项目", "zh-Hant" => "插入選單項目", "en" => "Insert Menu Item", "ja" => "メニュー項目を挿入", "ko" => "메뉴 항목 삽입" })]
    InsertActionMenuItem,
    #[label(tr! { "zh-Hans" => "插入脚本", "zh-Hant" => "插入指令碼", "en" => "Insert Script", "ja" => "スクリプトを挿入", "ko" => "스크립트 삽입" })]
    InsertActionScript,
    #[label(tr! { "zh-Hans" => "动作停止提示", "zh-Hant" => "動作停止提示", "en" => "Action Stop", "ja" => "アクション中止", "ko" => "액션 정지" })]
    ActionStopPrompt,
    #[label(tr! { "zh-Hans" => "批处理", "zh-Hant" => "批次處理", "en" => "Batch", "ja" => "バッチ", "ko" => "일괄 처리" })]
    BatchProcess,
    #[label(tr! { "zh-Hans" => "插件管理", "zh-Hant" => "外掛管理", "en" => "Plugin Manager", "ja" => "プラグイン管理", "ko" => "플러그인 관리" })]
    PluginManager,
    #[label(tr! { "zh-Hans" => "插件窗口", "zh-Hant" => "外掛視窗", "en" => "Plugin Window", "ja" => "プラグイン画面", "ko" => "플러그인 창" })]
    PluginModal,
    #[label(tr! { "zh-Hans" => "切换动作", "zh-Hant" => "切換動作", "en" => "Bedrock Actions", "ja" => "アクション切替", "ko" => "동작 전환" })]
    BedrockActions,
    #[label(tr! { "zh-Hans" => "二次元人偶与打光参考", "zh-Hant" => "二次元人偶與打光參考", "en" => "Anime Pose & Lighting", "ja" => "アニメポーズ＆ライティング", "ko" => "애니 포즈 및 조명" })]
    AnimePoseStudio,
    #[label(tr! { "zh-Hans" => "手部与服装参考", "zh-Hant" => "手部與服裝參考", "en" => "Hand & Cloth Ref", "ja" => "手・衣装リファレンス", "ko" => "손·의상 레퍼런스" })]
    HandRefStudio,
    #[label(tr! { "zh-Hans" => "作画过程", "zh-Hant" => "作畫過程", "en" => "Timelapse", "ja" => "タイムラプス", "ko" => "타임랩스" })]
    Timelapse,
    #[label(tr! { "zh-Hans" => "欢迎使用 MisaRin2", "zh-Hant" => "歡迎使用 MisaRin2", "en" => "Welcome to MisaRin2", "ja" => "MisaRin2 へようこそ", "ko" => "MisaRin2 시작하기" })]
    Onboarding,
    #[label(tr! { "zh-Hans" => "格纹预设编辑器", "zh-Hant" => "格紋預設編輯器", "en" => "Plaid Preset Editor", "ja" => "チェック柄プリセット編集", "ko" => "체크 무늬 프리셋 편집기" })]
    PlaidPresetEditor,
}
