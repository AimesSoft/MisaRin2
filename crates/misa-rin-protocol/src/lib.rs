//! MisaRin2 full Bern application protocol (`misarin` v1).
//!
//! Covers 1:1 feature parity with MisaRin:
//! - Multi-tab workspace, 3 layouts (Floating / SAI2 / CSP), panel splits, perf metrics
//! - Drawing and editing tools with their parameters
//! - Full 23+ attribute brush library, editor draft, built-in & custom tips, `.mrb`/`.abr` I/O
//! - Layer stack with all 27 blend modes, clipping masks, locks, thumbnails (`MediaSource`)
//! - Selection mask, 10-handle free transform, canvas/image geometry transforms
//! - All 14 filters & cel algorithms (including real-time Color Range 5-bit quantization)
//! - View transform, pixel grid (`Q`), B&W proof (`K`), mirror (`F`), tile, 1/2/3-point perspective
//! - Color picker (4 modes), cel color lines, recent colors, floating palette cards
//! - Horizontal & vertical manga text tool
//! - Floating reference image cards with canvas snapshot & eyedropper
//! - Minecraft Bedrock 3D reference model (42 poses/animations) & offline Cycles/Cinematic bake
//! - Cube 3D Art Text generator (multi-object, 7 faces, 18 presets, PNG/GLB/glTF/OBJ/STL)
//! - File I/O (`.rin`/`.psd`/`.sai2`/PNG/WebP/SVG), autosave manager, 14 dialogs, v45 preferences

#[bern::protocol(namespace = "misarin", version = 1)]
pub mod misarin {
    use bern::prelude::*;

    // =========================================================================
    // 1. Enums (all UI-visible enums declare 5-language strict labels)
    // =========================================================================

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

    /// Bucket fill texture mode (Solid / Screentone / Manga Grid).
    #[value]
    pub enum BucketTexture {
        #[label(tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" })]
        Solid,
        #[label(tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" })]
        Screentone,
        #[label(tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" })]
        MangaGrid,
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
    }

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

    // =========================================================================
    // 2. Records
    // =========================================================================

    /// Summary of an open document tab.
    #[value]
    pub struct WorkspaceTabSummary {
        #[content]
        pub id: String,
        #[content]
        pub title: String,
        pub width: i64,
        pub height: i64,
        pub dirty: bool,
        #[content]
        pub path: Option<String>,
        pub active: bool,
    }

    /// Dock panel visibility, layout style, and split ratios.
    #[value]
    pub struct WorkspacePanelsState {
        pub layout: WorkspaceLayout,
        pub left_panel_open: bool,
        pub right_panel_open: bool,
        pub color_panel_open: bool,
        pub layer_panel_open: bool,
        pub brush_panel_open: bool,
        pub navigator_open: bool,
        pub reference_panel_open: bool,
        pub reference_open_revision: i64,
        pub palette_open_revision: i64,
        pub command_palette_close_revision: i64,
        pub bedrock_panel_open: bool,
        pub sai2_tool_panel_split: f64,
        pub sai2_layer_panel_width_split: f64,
        pub floating_color_panel_height: f64,
        pub sai2_color_panel_height: f64,
    }

    /// Performance & stroke latency overlay telemetry.
    #[value]
    pub struct PerfMetrics {
        pub enabled: bool,
        /// Canvas paint/render loop rate. This is not the monitor refresh rate.
        pub fps: f64,
        #[content]
        pub render_fps_label: String,
        pub frame_interval_ms: f64,
        /// Legacy single-core CPU percentage (100 = one full logical CPU).
        pub cpu_percent: f64,
        /// Process CPU usage normalized by the online logical CPU count (0-100).
        pub cpu_machine_percent: f64,
        /// Actual presented/composited frames per second when platform feedback is
        /// available; 0 means unavailable.
        pub presented_fps: f64,
        /// Current output refresh rate in Hz; 0 means unavailable.
        pub display_refresh_hz: f64,
        #[content]
        pub cpu_machine_percent_label: String,
        #[content]
        pub presented_fps_label: String,
        #[content]
        pub display_refresh_label: String,
        pub stroke_latency_ms: f64,
        #[content]
        pub stroke_latency_label: String,
        pub canvas_revision: i64,
    }

    /// Rendering platform and native presentation backend identity.
    #[value]
    pub struct RenderDiag {
        /// Platform family (`macOS`, `iOS`, `iPadOS`, `Windows`, `Linux`, `Android`, `Web`).
        #[content]
        pub platform: String,
        /// Active native presentation backend (empty until reported by the canvas surface).
        #[content]
        pub backend: String,
    }

    /// Stable inputs for native canvases, key bindings and tool menus. Bern
    /// observes a whole record, so keep slider values and frame samples out.
    #[value]
    pub struct CanvasControls {
        pub active_tool: CanvasTool,
        pub curve_point_count: i64,
        pub touch_drawing_enabled: bool,
        pub block_ui_touch_while_drawing: bool,
        pub stylus_pressure_enabled: bool,
        pub perf_overlay_enabled: bool,
    }

    /// Display mode for the top-left touch floating quick-action bar on the canvas.
    #[value]
    pub enum TouchActionBarMode {
        #[label(tr! { "zh-Hans" => "自动（触屏）", "zh-Hant" => "自動（觸控）", "en" => "Auto (Touch)", "ja" => "自動（タッチ）", "ko" => "자동(터치)" })]
        Auto,
        #[label(tr! { "zh-Hans" => "始终显示", "zh-Hant" => "始終顯示", "en" => "Always", "ja" => "常に表示", "ko" => "항상 표시" })]
        Always,
        #[label(tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" })]
        Off,
    }

    /// Virtual keyboard modifier toggles exposed to touch/tablet canvas floating buttons.
    #[value]
    pub enum TouchModifierKind {
        #[label(tr! { "zh-Hans" => "Shift", "zh-Hant" => "Shift", "en" => "Shift", "ja" => "Shift", "ko" => "Shift" })]
        Shift,
        #[label(tr! { "zh-Hans" => "Alt", "zh-Hant" => "Alt", "en" => "Alt", "ja" => "Alt", "ko" => "Alt" })]
        Alt,
        #[label(tr! { "zh-Hans" => "Ctrl", "zh-Hant" => "Ctrl", "en" => "Ctrl", "ja" => "Ctrl", "ko" => "Ctrl" })]
        Ctrl,
    }

    /// Lightweight, discrete state for the touch-mode top-left canvas quick-action bar.
    /// Kept isolated from continuous sliders/perf counters so Bern never rebuilds it during strokes.
    #[value]
    pub struct TouchAssistState {
        pub bar_mode: TouchActionBarMode,
        pub shift_active: bool,
        pub alt_active: bool,
        pub ctrl_active: bool,
        pub polygon_selection_point_count: i64,
        pub perspective_pen_has_anchor: bool,
        pub has_brush_line_anchor: bool,
        pub vector_pen_anchor_count: i64,
        pub vector_pen_closed: bool,
        pub has_clipboard: bool,
        pub clipboard_revision: i64,
    }

    /// Displayed diameter of the selected tool. Its readout is sampled on the
    /// display clock, independently of synchronous commands and the CLI state.
    #[value]
    pub struct BrushSizeDisplay {
        pub size: f64,
        pub pos: f64,
        #[content]
        pub label: String,
    }

    /// Non-size settings used alongside a diameter track. Keeping the sliders
    /// out of this record avoids rebuilding sibling controls on each sample.
    #[value]
    pub struct BrushOptions {
        pub global_eraser_mode: bool,
        pub stabilizer_strength: f64,
        pub stabilizer_pct: i64,
        pub streamline_enabled: bool,
        pub simulate_pressure: bool,
        pub spray_mode: SprayMode,
        pub smudge_strength: f64,
        pub smudge_strength_pct: i64,
        pub smudge_softness: f64,
        pub smudge_softness_pct: i64,
        pub liquify_mode: LiquifyMode,
        pub liquify_size_pressure: bool,
        pub liquify_strength_pressure: bool,
        pub liquify_hardness: f64,
        pub liquify_hardness_pct: i64,
        pub liquify_strength: f64,
        pub liquify_strength_pct: i64,
        pub liquify_softness: f64,
        pub liquify_softness_pct: i64,
        pub liquify_mix: f64,
        pub liquify_blend_pct: i64,
        pub selection_shape: SelectionShape,
        pub selection_additive: bool,
        pub lasso_mask_enabled: bool,
        pub selection_pen_mode: SelectionPenMode,
        pub selection_pen_pressure_enabled: bool,
        pub vector_pen_mode: VectorPenMode,
        pub vector_pen_rubber_band: bool,
        pub vector_pen_auto_add_delete: bool,
    }

    /// Complete parameter set for all 17 tools.
    #[value]
    pub struct ToolSettings {
        pub active_tool: CanvasTool,
        pub pen_size: f64,
        #[content]
        pub pen_size_label: String,
        pub pen_size_pos: f64,
        pub pen_slider_range: StrokeSliderRange,
        pub eraser_size: f64,
        #[content]
        pub eraser_size_label: String,
        pub eraser_size_pos: f64,
        pub eraser_slider_range: StrokeSliderRange,
        pub global_eraser_mode: bool,
        pub stabilizer_strength: f64,
        pub stabilizer_pct: i64,
        pub streamline_enabled: bool,
        pub streamline_strength: f64,
        pub streamline_pct: i64,
        pub stylus_pressure_enabled: bool,
        pub stylus_pressure_curve: f64,
        pub brush_cursor_follows_pressure: bool,
        pub eyedropper_ignore_layer_effects: bool,
        pub touch_drawing_enabled: bool,
        pub block_ui_touch_while_drawing: bool,
        pub simulate_pressure: bool,
        pub pen_antialias_level: i64,
        pub spray_size: f64,
        #[content]
        pub spray_size_label: String,
        pub spray_size_pos: f64,
        pub spray_slider_range: StrokeSliderRange,
        pub spray_mode: SprayMode,
        pub spray_texture: SprayTexture,
        pub spray_flow: i64,
        pub spray_flow_pos: f64,
        pub spray_hardness: i64,
        pub spray_hardness_pos: f64,
        pub spray_screentone_spacing: f64,
        pub spray_screentone_spacing_pos: f64,
        #[content]
        pub spray_screentone_spacing_label: String,
        pub spray_screentone_angle: i64,
        pub spray_screentone_angle_value: f64,
        pub spray_screentone_angle_pos: f64,
        pub spray_screentone_softness: i64,
        pub spray_screentone_softness_pos: f64,
        pub spray_texture_preview_url: MediaSource,
        pub spray_solid_preview_url: MediaSource,
        pub spray_screentone_preview_url: MediaSource,
        pub scatter_size: f64,
        #[content]
        pub scatter_size_label: String,
        pub scatter_size_pos: f64,
        pub scatter_slider_range: StrokeSliderRange,
        pub scatter_texture: ScatterTexture,
        pub scatter_particle_size: i64,
        pub scatter_particle_size_value: f64,
        pub scatter_particle_size_pos: f64,
        pub scatter_density: i64,
        pub scatter_density_pos: f64,
        pub scatter_size_jitter: i64,
        pub scatter_size_jitter_pos: f64,
        pub scatter_rotation_jitter: i64,
        pub scatter_rotation_jitter_pos: f64,
        pub scatter_angle: i64,
        pub scatter_angle_pos: f64,
        pub scatter_opacity_jitter: i64,
        pub scatter_opacity_jitter_pos: f64,
        pub scatter_hue_jitter: i64,
        pub scatter_hue_jitter_pos: f64,
        pub scatter_lightness_jitter: i64,
        pub scatter_lightness_jitter_pos: f64,
        pub scatter_aspect_ratio: i64,
        pub scatter_aspect_ratio_pos: f64,
        pub scatter_texture_preview_url: MediaSource,
        pub scatter_circle_preview_url: MediaSource,
        pub scatter_leaf_preview_url: MediaSource,
        pub smudge_size: f64,
        pub smudge_size_pos: f64,
        pub smudge_strength: f64,
        pub smudge_strength_pct: i64,
        pub smudge_softness: f64,
        pub smudge_softness_pct: i64,
        pub liquify_size: f64,
        pub liquify_size_pos: f64,
        pub grab_size: f64,
        pub grab_size_pos: f64,
        pub liquify_mode: LiquifyMode,
        pub liquify_size_pressure: bool,
        pub liquify_strength_pressure: bool,
        pub liquify_hardness: f64,
        pub liquify_hardness_pct: i64,
        pub liquify_strength: f64,
        pub liquify_strength_pct: i64,
        pub liquify_softness: f64,
        pub liquify_softness_pct: i64,
        pub liquify_mix: f64,
        pub liquify_blend_pct: i64,
        pub shape_variant: ShapeVariant,
        pub shape_origin: ShapeOrigin,
        pub shape_filled: bool,
        pub enclose_mode: EncloseMode,
        pub enclose_ignore_exterior: bool,
        pub enclose_target: EncloseTarget,
        pub enclose_tolerance: i64,
        pub enclose_tolerance_pos: f64,
        pub enclose_gap: i64,
        pub enclose_gap_pos: f64,
        pub enclose_expand: i64,
        pub enclose_expand_pos: f64,
        pub enclose_antialias: i64,
        pub enclose_all_layers: bool,
        pub enclose_canvas_edge: bool,
        pub bucket_tolerance: i64,
        pub bucket_tolerance_pos: f64,
        pub bucket_fill_gap: i64,
        pub bucket_gap_pos: f64,
        pub bucket_antialias_level: i64,
        pub bucket_sample_all_layers: bool,
        pub bucket_contiguous: bool,
        pub bucket_swallow_color_line: bool,
        pub bucket_swallow_mode: SwallowColorLineMode,
        pub bucket_texture: BucketTexture,
        pub bucket_pattern_size: f64,
        pub bucket_pattern_size_pos: f64,
        #[content]
        pub bucket_pattern_size_label: String,
        pub bucket_pattern_density: i64,
        pub bucket_pattern_density_value: f64,
        pub bucket_pattern_density_pos: f64,
        pub bucket_texture_preview_url: MediaSource,
        pub bucket_solid_preview_url: MediaSource,
        pub bucket_screentone_preview_url: MediaSource,
        pub bucket_manga_grid_preview_url: MediaSource,
        pub color_line_argb: i64,
        pub magic_wand_tolerance: i64,
        pub wand_tolerance_pos: f64,
        pub selection_shape: SelectionShape,
        pub selection_additive: bool,
        pub lasso_mask_enabled: bool,
        pub selection_pen_mode: SelectionPenMode,
        pub selection_pen_size: f64,
        pub selection_pen_size_pos: f64,
        pub selection_pen_pressure_enabled: bool,
        pub layer_adjust_crop_outside: bool,
        pub curve_point_count: i64,
        pub vector_pen_mode: VectorPenMode,
        pub vector_pen_rubber_band: bool,
        pub vector_pen_auto_add_delete: bool,
        pub vector_pen_anchor_count: i64,
        pub vector_pen_closed: bool,
    }

    /// Complete 23+ attribute brush preset descriptor.
    #[value]
    pub struct BrushPresetInfo {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        pub is_builtin: bool,
        pub shape: BrushShapeKind,
        #[content]
        pub shape_id: String,
        #[content]
        pub author: String,
        #[content]
        pub version: String,
        pub spacing: f64,
        pub hardness: f64,
        pub flow: f64,
        pub scatter: f64,
        pub random_rotation: bool,
        pub smooth_rotation: bool,
        pub rotation_jitter: f64,
        pub antialias_level: i64,
        pub hollow_enabled: bool,
        pub hollow_ratio: f64,
        pub hollow_erase_occluded_parts: bool,
        /// Legacy brush-file metadata, preserved on import and export only.
        pub auto_sharp_taper: bool,
        pub snap_to_pixel: bool,
        pub screentone_enabled: bool,
        pub screentone_spacing: f64,
        pub screentone_dot_size: f64,
        pub screentone_rotation: f64,
        pub screentone_softness: f64,
        pub screentone_shape: BrushShapeKind,
        pub ratio: f64,
        pub hfade: f64,
        pub vfade: f64,
        pub spikes: i64,
        pub density: f64,
        pub randomness: f64,
        pub use_auto_spacing: bool,
        pub auto_spacing_coeff: f64,
        pub isotropic_spacing: bool,
        pub paint_mode: i64,
        pub creamy_alpha_darken: bool,
        pub opacity: f64,
        pub size_dynamics_enabled: bool,
        #[content]
        pub size_curve: String,
        #[content]
        pub size_sensor: String,
        pub opacity_dynamics_enabled: bool,
        #[content]
        pub opacity_curve: String,
        #[content]
        pub opacity_sensor: String,
        pub flow_dynamics_enabled: bool,
        #[content]
        pub flow_curve: String,
        #[content]
        pub flow_sensor: String,
        pub softness_dynamics_enabled: bool,
        #[content]
        pub softness_curve: String,
        #[content]
        pub softness_sensor: String,
        pub rotation_dynamics_enabled: bool,
        #[content]
        pub rotation_curve: String,
        #[content]
        pub rotation_sensor: String,
        pub ratio_dynamics_enabled: bool,
        #[content]
        pub ratio_curve: String,
        #[content]
        pub ratio_sensor: String,
        pub curve_combine_mode: i64,
        pub blend_mode: BlendMode,
        pub masked_brush_enabled: bool,
        pub masked_brush_shape: i64,
        #[content]
        pub masked_brush_shape_id: String,
        pub masked_brush_size_scale: f64,
        pub masked_brush_hardness: f64,
        pub masked_brush_ratio: f64,
        pub masked_brush_rotation: f64,
        pub masked_brush_rotation_jitter: f64,
        pub masked_brush_scatter: f64,
        pub masked_brush_blend_mode: i64,
        pub masked_brush_opacity: f64,
        pub pattern_enabled: bool,
        #[content]
        pub pattern_id: String,
        pub pattern_scale: f64,
        pub pattern_strength: f64,
        pub pattern_mode: i64,
        pub pattern_invert: bool,
        pub spacing_dynamics_enabled: bool,
        #[content]
        pub spacing_curve: String,
        #[content]
        pub spacing_sensor: String,
        pub scatter_dynamics_enabled: bool,
        #[content]
        pub scatter_curve: String,
        #[content]
        pub scatter_sensor: String,
        pub color_dynamics_enabled: bool,
        pub hue_jitter: f64,
        pub saturation_jitter: f64,
        pub value_jitter: f64,
        pub hue_dynamics_enabled: bool,
        #[content]
        pub hue_curve: String,
        #[content]
        pub hue_sensor: String,
        pub saturation_dynamics_enabled: bool,
        #[content]
        pub saturation_curve: String,
        #[content]
        pub saturation_sensor: String,
        pub value_dynamics_enabled: bool,
        #[content]
        pub value_curve: String,
        #[content]
        pub value_sensor: String,
        pub preview_url: MediaSource,
        pub active_preview_url: MediaSource,
        pub is_modified: bool,
        pub is_eraser: bool,
        pub smudge_enabled: bool,
        pub smudge_rate: f64,
        pub color_rate: f64,
        pub smudge_dulling: bool,
        pub smudge_overlay: bool,
        #[content]
        pub source_engine: String,
        #[content]
        pub pack_id: String,
        #[content]
        pub pack_name: String,
    }

    /// Built-in or custom brush tip shape descriptor.
    #[value]
    pub struct BrushShapeInfo {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        pub is_builtin: bool,
        #[content]
        pub file_type: String,
        pub tip_preview_url: MediaSource,
    }

    /// Built-in or custom brush paper pattern texture descriptor.
    #[value]
    pub struct BrushPatternInfo {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        pub is_builtin: bool,
        pub preview_url: MediaSource,
    }

    /// Layer stack item shown in the layers panel.
    #[value]
    pub struct LayerSummary {
        /// Zero-based row in the visible, top-to-bottom layer stack.
        pub stack_index: i64,
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        pub visible: bool,
        /// Effective visibility taking ancestor groups into account.
        pub effective_visible: bool,
        pub opacity: f64,
        pub opacity_pct: i64,
        pub locked: bool,
        /// Effective lock state taking ancestor groups into account.
        pub effective_locked: bool,
        pub alpha_lock: bool,
        pub clipping_mask: bool,
        pub blend_mode: BlendMode,
        pub is_group: bool,
        pub expanded: bool,
        pub depth: i64,
        pub child_count: i64,
        #[content]
        pub parent_id: String,
        pub is_text: bool,
        pub is_3d: bool,
        pub is_vector: bool,
        pub vector_stroke_count: i64,
        pub scene3d_missing_asset: bool,
        pub selected: bool,
        pub is_selection_first: bool,
        pub thumbnail_url: MediaSource,
    }

    /// Summary of a single UV-space 2D paint sublayer inside a 3D layer.
    #[value]
    pub struct Scene3dPaintSublayerSummary {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        pub visible: bool,
        pub opacity: f64,
        pub opacity_pct: i64,
        pub is_active: bool,
        pub locked: bool,
        pub base_locked: bool,
    }

    /// Summary of a camera preset exposed by a 3D layer.
    #[value]
    pub struct Scene3dCameraPresetSummary {
        #[content]
        pub id: String,
        #[content]
        pub label: String,
        pub yaw_deg: f64,
        pub pitch_deg: f64,
        pub fov_deg: f64,
    }

    /// Summary of a saved 3D character template in the local template library.
    #[value]
    pub struct Scene3dTemplateSummary {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        #[content]
        pub asset_display_name: String,
        pub thumb_url: MediaSource,
        #[content]
        pub thumb_path: String,
    }

    /// Summary of a node in the active 3D layer's multi-node scene graph.
    #[value]
    pub struct Scene3dNodeSummary {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        /// `"body_figure"` | `"head"` | `"attachment"`
        #[content]
        pub kind: String,
        /// Parent node id (empty string if root).
        #[content]
        pub parent_id: String,
        /// `"root"` | `"head"` | `"crown"` | `"nose"` | `"left_ear"` | `"right_ear"` | `"neck"` | `"bone:<name>"`
        #[content]
        pub attach_anchor: String,
        pub visible: bool,
        pub tx: f64,
        pub ty: f64,
        pub tz: f64,
        pub rx_deg: f64,
        pub ry_deg: f64,
        pub rz_deg: f64,
        pub sx: f64,
        pub sy: f64,
        pub sz: f64,
    }

    /// Summary of a switchable 3D model variant exposed by a 3D plugin.
    #[value]
    pub struct Scene3dModelOption {
        #[content]
        pub id: String,
        #[content]
        pub label: String,
        #[content]
        pub asset_rel_path: String,
        #[content]
        pub meta_rel_path: String,
        pub active: bool,
    }

    /// Mirrored state of the currently active 3D layer (for canvas floating HUD & controls).
    #[value]
    pub struct ActiveScene3dState {
        pub active: bool,
        #[content]
        pub layer_id: String,
        #[content]
        pub asset_display_name: String,
        #[content]
        pub asset_rel_path: String,
        pub has_model_switcher: bool,
        pub model_options: Vec<Scene3dModelOption>,
        pub missing_asset: bool,
        #[content]
        pub missing_plugin_id: String,
        pub orbit_mode: bool,
        pub has_view_morphs: bool,
        pub has_style_morphs: bool,
        pub has_feature_morphs: bool,
        pub yaw_deg: f64,
        pub pitch_deg: f64,
        pub roll_deg: f64,
        pub fov_deg: f64,
        pub distance: f64,
        pub pan_x: f64,
        pub pan_y: f64,
        pub model_scale: f64,
        pub manga_perspective: f64,
        /// `0=Cel, 1=Sketch, 2=Sculpt, 3=Shaded, 4=Gouraud, 5=Phong, 6=Realistic, 7=Notan, 8=LineArt`
        pub shading_mode: i64,
        /// `"cel"|"sketch"|"sculpt"|"shaded"|"gouraud"|"phong"|"realistic"|"notan"|"lineart"`
        #[content]
        pub shading_mode_name: String,
        pub light_preset: i64,
        pub light_azimuth_deg: f64,
        pub light_elevation_deg: f64,
        pub key_light_enabled: bool,
        #[content]
        pub key_light_color: String,
        pub key_light_intensity: f64,
        pub fill_light_enabled: bool,
        pub fill_light_azimuth_deg: f64,
        pub fill_light_elevation_deg: f64,
        #[content]
        pub fill_light_color: String,
        pub fill_light_intensity: f64,
        pub cast_shadows: bool,
        pub shadow_softness: f64,
        pub shadow_strength: f64,
        #[content]
        pub mat_base_color: String,
        pub mat_opacity: f64,
        pub mat_roughness: f64,
        pub mat_metallic: f64,
        #[content]
        pub mat_glow_color: String,
        pub mat_glow_strength: f64,
        pub mat_ao_strength: f64,
        pub mat_normal_strength: f64,
        pub show_outline: bool,
        pub outline_width: f64,
        pub notan_threshold: f64,
        pub line_width: f64,
        pub line_threshold_deg: f64,
        pub line_shade: bool,
        pub toon_steps: i64,
        pub show_base_texture: bool,
        pub show_shading: bool,
        pub view_morph_enabled: bool,
        pub view_morph_strength: f64,
        pub guide_mode: i64,
        pub guide_opacity: f64,
        pub guide_opacity_pct: i64,
        pub guide_above_paint: bool,
        pub guide_show_center_line: bool,
        pub guide_show_plane_break: bool,
        pub guide_show_neck_planes: bool,
        pub symmetry_x: bool,
        pub panel_expanded: bool,
        // --- Face Mixer (9 styles + limit) ---
        pub mix_realistic: f64,
        pub mix_manga_soft: f64,
        pub mix_manga_hard: f64,
        pub mix_anime_soft: f64,
        pub mix_anime_hard: f64,
        pub mix_toon_soft: f64,
        pub mix_tough: f64,
        pub mix_chibi: f64,
        pub limit_face_mixer: bool,
        // --- 7-part Facial Features + Independent Head/Neck Direction ---
        /// `"head"|"direction"|"eyebrows"|"eyes"|"nose"|"mouth"|"ears"|"neck"`
        #[content]
        pub selected_feature_part: String,
        /// `"both"|"left"|"right"`
        #[content]
        pub selected_feature_side: String,
        /// Active part+side scalar sliders (0..6 values depending on `selected_feature_part`).
        pub feat_v0: f64,
        pub feat_v1: f64,
        pub feat_v2: f64,
        pub feat_v3: f64,
        pub feat_v4: f64,
        pub feat_v5: f64,
        pub head_scale_x: f64,
        pub head_scale_y: f64,
        pub head_scale_z: f64,
        pub head_dir_tilt_deg: f64,
        pub head_dir_angle_deg: f64,
        pub head_dir_side_tilt_deg: f64,
        #[content]
        pub facial_features_json: String,
        // --- Quad View (All Sides View) ---
        pub quad_view_open: bool,
        pub quad_view_version: i64,
        pub quad_view_current_url: MediaSource,
        pub quad_view_front_url: MediaSource,
        pub quad_view_side_url: MediaSource,
        pub quad_view_top_url: MediaSource,
        // --- Canvas 3D Gizmo ---
        /// `"none"|"rotate"|"scale"|"translate"`
        #[content]
        pub gizmo_mode: String,
        // --- Multi-Node Scene Graph & Body Figure Attachment ---
        pub attached_to_body_figure: bool,
        pub show_parent_figure_head: bool,
        pub nodes: Vec<Scene3dNodeSummary>,
        // --- Character Templates ---
        pub templates: Vec<Scene3dTemplateSummary>,
        // --- Paint Sublayers & Camera Presets ---
        #[content]
        pub active_paint_layer_id: String,
        pub paint_layers: Vec<Scene3dPaintSublayerSummary>,
        pub camera_presets: Vec<Scene3dCameraPresetSummary>,
    }

    /// Photoshop-aligned Color Range selection source mode.
    #[value]
    pub enum ColorRangeSelectMode {
        #[label(tr! { "zh-Hans" => "取样颜色", "zh-Hant" => "取樣顏色", "en" => "Sampled Colors", "ja" => "指定色域", "ko" => "샘플링된 색상" })]
        SampledColors,
        #[label(tr! { "zh-Hans" => "红色", "zh-Hant" => "紅色", "en" => "Reds", "ja" => "レッド系", "ko" => "빨강 계열" })]
        Reds,
        #[label(tr! { "zh-Hans" => "黄色", "zh-Hant" => "黃色", "en" => "Yellows", "ja" => "イエロー系", "ko" => "노랑 계열" })]
        Yellows,
        #[label(tr! { "zh-Hans" => "绿色", "zh-Hant" => "綠色", "en" => "Greens", "ja" => "グリーン系", "ko" => "녹색 계열" })]
        Greens,
        #[label(tr! { "zh-Hans" => "青色", "zh-Hant" => "青色", "en" => "Cyans", "ja" => "シアン系", "ko" => "시안 계열" })]
        Cyans,
        #[label(tr! { "zh-Hans" => "蓝色", "zh-Hant" => "藍色", "en" => "Blues", "ja" => "ブルー系", "ko" => "파랑 계열" })]
        Blues,
        #[label(tr! { "zh-Hans" => "洋红", "zh-Hant" => "洋紅", "en" => "Magentas", "ja" => "マゼンタ系", "ko" => "마젠타 계열" })]
        Magentas,
        #[label(tr! { "zh-Hans" => "高光", "zh-Hant" => "亮部", "en" => "Highlights", "ja" => "ハイライト", "ko" => "밝은 영역" })]
        Highlights,
        #[label(tr! { "zh-Hans" => "中间调", "zh-Hant" => "中間調", "en" => "Midtones", "ja" => "中間調", "ko" => "중간 영역" })]
        Midtones,
        #[label(tr! { "zh-Hans" => "阴影", "zh-Hant" => "陰影", "en" => "Shadows", "ja" => "シャドウ", "ko" => "어두운 영역" })]
        Shadows,
        #[label(tr! { "zh-Hans" => "肤色", "zh-Hant" => "膚色", "en" => "Skin Tones", "ja" => "スキントーン", "ko" => "피부 톤" })]
        SkinTones,
    }

    /// Eyedropper interaction mode while Color Range session is active.
    #[value]
    pub enum ColorRangeEyedropperMode {
        #[label(tr! { "zh-Hans" => "取样", "zh-Hant" => "取樣", "en" => "Sample", "ja" => "スポイト", "ko" => "샘플" })]
        Sample,
        #[label(tr! { "zh-Hans" => "添加到取样", "zh-Hant" => "加入取樣", "en" => "Add to Sample", "ja" => "色を追加", "ko" => "샘플에 추가" })]
        Add,
        #[label(tr! { "zh-Hans" => "从取样中减去", "zh-Hant" => "從取樣中減去", "en" => "Subtract from Sample", "ja" => "色を削除", "ko" => "샘플에서 빼기" })]
        Subtract,
    }

    /// Live canvas overlay preview mode while Color Range session is active.
    #[value]
    pub enum ColorRangePreviewMode {
        #[label(tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "None", "ja" => "なし", "ko" => "없음" })]
        None,
        #[label(tr! { "zh-Hans" => "灰度", "zh-Hant" => "灰階", "en" => "Grayscale", "ja" => "グレースケール", "ko" => "회색 음영" })]
        Grayscale,
        #[label(tr! { "zh-Hans" => "黑色杂边", "zh-Hant" => "黑色雜邊", "en" => "Black Matte", "ja" => "黒マット", "ko" => "검정 매트" })]
        BlackMatte,
        #[label(tr! { "zh-Hans" => "白色杂边", "zh-Hant" => "白色雜邊", "en" => "White Matte", "ja" => "白マット", "ko" => "흰색 매트" })]
        WhiteMatte,
        #[label(tr! { "zh-Hans" => "快速蒙版", "zh-Hant" => "快速遮色片", "en" => "Quick Mask", "ja" => "クイックマスク", "ko" => "빠른 마스크" })]
        QuickMask,
    }

    /// Embedded preview thumbnail mode inside the Color Range dialog.
    #[value]
    pub enum ColorRangeThumbView {
        #[label(tr! { "zh-Hans" => "选择范围", "zh-Hant" => "選擇範圍", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" })]
        Selection,
        #[label(tr! { "zh-Hans" => "图像", "zh-Hant" => "影像", "en" => "Image", "ja" => "画像", "ko" => "이미지" })]
        Image,
    }

    /// Active selection mask summary.
    #[value]
    pub struct SelectionState {
        pub has_selection: bool,
        pub bounds_x: i64,
        pub bounds_y: i64,
        pub bounds_w: i64,
        pub bounds_h: i64,
    }

    /// 10-handle free transform interactive state.
    #[value]
    pub struct FreeTransformViewState {
        pub active: bool,
        pub translate_x: f64,
        pub translate_y: f64,
        pub scale_x: f64,
        pub scale_y: f64,
        pub rotation_deg: f64,
        #[content]
        pub active_handle: String,
    }

    /// Real-time filter preview session parameters.
    #[value]
    pub struct FilterSessionState {
        pub active: bool,
        pub kind: FilterKind,
        pub edge_softening_level: i64,
        pub line_narrow_px: f64,
        pub fill_expand_px: f64,
        pub gaussian_blur_radius: f64,
        pub leak_removal_px: i64,
        pub hue: f64,
        pub saturation: f64,
        pub lightness: f64,
        pub brightness: f64,
        pub contrast: f64,
        pub bw_black: f64,
        pub bw_white: f64,
        pub bw_midtone: f64,
        pub binarize_threshold: i64,
        pub color_range_current_colors: i64,
        pub color_range_target_colors: i64,
        pub is_preview_pending: bool,
    }

    /// Interactive Photoshop-aligned Color Range selection session state.
    #[value]
    pub struct ColorRangeSessionState {
        pub active: bool,
        pub select_mode: ColorRangeSelectMode,
        pub eyedropper_mode: ColorRangeEyedropperMode,
        pub fuzziness: i64,
        pub localized_clusters: bool,
        pub localized_range: i64,
        pub range_min: i64,
        pub range_max: i64,
        pub invert: bool,
        pub preview_mode: ColorRangePreviewMode,
        pub thumb_view: ColorRangeThumbView,
        pub preview_url: MediaSource,
        pub sample_count: i64,
        pub subtract_count: i64,
        #[content]
        pub active_sample_hex: String,
        pub selected_percent: i64,
    }

    /// Canvas viewport transform & display proof toggles.
    #[value]
    pub struct ViewTransformState {
        pub zoom: f64,
        pub zoom_pos: f64,
        pub zoom_pct: i64,
        pub pan_x: f64,
        pub pan_y: f64,
        pub rotation_deg: f64,
        pub rotation_deg_int: i64,
        pub pixel_grid_visible: bool,
        pub black_white_preview: bool,
        pub mirror_preview: bool,
        pub tile_preview: bool,
        pub navigator_thumbnail_url: MediaSource,
    }

    /// 1/2/3-point perspective ruler state.
    #[value]
    pub struct PerspectiveState {
        pub mode: PerspectiveMode,
        pub enabled: bool,
        pub visible: bool,
        pub horizon_y: f64,
        pub vp1_x: f64,
        pub vp1_y: f64,
        pub vp2_x: f64,
        pub vp2_y: f64,
        pub vp3_x: f64,
        pub vp3_y: f64,
        pub snap_tolerance_deg: f64,
    }

    /// Canvas painting symmetry ruler state.
    #[value]
    pub struct SymmetryState {
        pub mode: SymmetryMode,
        pub enabled: bool,
        pub visible: bool,
        pub axis_x: f64,
        pub axis_y: f64,
        pub radial_count: i64,
    }

    /// Structured swatch entry with deterministic cached PNG image URL.
    #[value]
    pub struct PaletteSwatchInfo {
        #[content]
        pub id: String,
        pub index: i64,
        pub argb: i64,
        #[content]
        pub hex: String,
        #[content]
        pub name: String,
        #[content]
        pub category: String,
        #[content]
        pub group: String,
        #[content]
        pub tone: String,
        #[content]
        pub tone_label: String,
        #[content]
        pub tooltip: String,
        pub image_url: MediaSource,
    }

    #[value]
    pub struct PaletteCategoryInfo {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
    }

    /// A single set of related shades, retaining the source palette indices.
    #[value]
    pub struct PaletteGroupInfo {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        pub swatches: Vec<PaletteSwatchInfo>,
    }

    /// Floating swatch palette card.
    #[value]
    pub struct PaletteCardInfo {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        pub is_builtin: bool,
        #[content]
        pub pack_id: String,
        pub color_count: i64,
        pub colors_argb: Vec<i64>,
        pub colors_hex: Vec<String>,
        pub swatches: Vec<PaletteSwatchInfo>,
        pub has_groups: bool,
        pub categories: Vec<PaletteCategoryInfo>,
        #[content]
        pub selected_category: String,
        pub groups: Vec<PaletteGroupInfo>,
        pub show_tone_header: bool,
        pub editing_swatch: Option<PaletteSwatchInfo>,
        pub pos_x: f64,
        pub pos_y: f64,
    }

    /// Primary/secondary colors, picker mode, cel lines, recent colors & palette cards.
    #[value]
    pub struct ColorState {
        pub primary_argb: i64,
        #[content]
        pub primary_hex: String,
        pub primary_r: i64,
        pub primary_g: i64,
        pub primary_b: i64,
        pub primary_a: i64,
        pub primary_h: f64,
        pub primary_s: f64,
        pub primary_v: f64,
        pub secondary_argb: i64,
        #[content]
        pub secondary_hex: String,
        pub picker_mode: ColorPickerMode,
        pub cel_red_argb: i64,
        pub cel_blue_argb: i64,
        pub cel_green_argb: i64,
        pub recent_colors_argb: Vec<i64>,
        pub recent_colors_hex: Vec<String>,
        pub recent_swatches: Vec<PaletteSwatchInfo>,
        pub palette_revision: i64,
        pub palette_cards: Vec<PaletteCardInfo>,
        #[content]
        pub active_palette_id: String,
        #[content]
        pub active_palette_name: String,
        pub active_palette_is_builtin: bool,
        pub active_palette_color_count: i64,
        pub active_palette_swatches: Vec<PaletteSwatchInfo>,
        pub palette_tones: Vec<PaletteCategoryInfo>,
        pub palette_extract_count: i64,
    }

    /// Simple named option item for `Picker` / `ForEach` lists (e.g. font families).
    #[value]
    pub struct NamedOption {
        #[content]
        pub name: String,
    }

    /// Single searchable item returned by the Command Palette query.
    #[value]
    pub struct CommandPaletteEntry {
        #[content]
        pub id: String,
        #[content]
        pub title: String,
        #[content]
        pub category: String,
        #[content]
        pub shortcut: String,
        pub enabled: bool,
        #[content]
        pub special_kind: String,
    }

    /// Horizontal & vertical manga text tool state.
    #[value]
    pub struct TextToolState {
        pub session_active: bool,
        pub session_seq: i64,
        #[content]
        pub editing_layer_id: Option<String>,
        #[content]
        pub text: String,
        pub origin_x: f64,
        pub origin_y: f64,
        #[content]
        pub font_family: String,
        pub font_size: f64,
        pub line_height: f64,
        pub letter_spacing: f64,
        pub align: TextAlign,
        pub orientation: TextOrientation,
        pub antialias: bool,
        pub stroke_enabled: bool,
        pub stroke_width: f64,
        pub stroke_color_argb: i64,
        pub bold: bool,
        pub italic: bool,
        pub underline: bool,
        pub strikethrough: bool,
        pub rotation_deg: f64,
        pub box_width: Option<f64>,
        pub box_height: Option<f64>,
        pub is_box_mode: bool,
        pub can_undo: bool,
        pub can_redo: bool,
        pub has_preedit: bool,
        pub available_fonts: Vec<String>,
        pub font_items: Vec<NamedOption>,
    }

    /// Floating reference image card.
    #[value]
    pub struct ReferenceCardInfo {
        #[content]
        pub id: String,
        #[content]
        pub title: String,
        pub image_url: MediaSource,
        pub img_width: i64,
        pub img_height: i64,
        pub revision: i64,
        pub pos_x: f64,
        pub pos_y: f64,
        pub width: f64,
        pub height: f64,
        pub zoom: f64,
        pub pan_x: f64,
        pub pan_y: f64,
    }

    /// Bedrock pose / loop animation entry.
    #[value]
    pub struct BedrockAnimationInfo {
        #[content]
        pub name: String,
        #[content]
        pub display_name: String,
        pub is_dynamic: bool,
        pub length_sec: f64,
    }

    /// Bedrock offline bake modal configuration & output.
    #[value]
    pub struct BedrockBakeState {
        pub preset: BakePreset,
        pub time_hours: f64,
        pub animate_time: bool,
        pub show_clouds: bool,
        pub show_sky: bool,
        pub show_ground: bool,
        pub transparent_bg: bool,
        pub brightness: f64,
        pub contrast: f64,
        pub resolution: BakeResolution,
        pub custom_width: i64,
        pub custom_height: i64,
        pub last_baked_url: MediaSource,
        #[content]
        pub last_export_path: Option<String>,
        #[content]
        pub card_id: String,
        #[content]
        pub viewport_id: String,
        pub viewport_revision: i64,
        pub view_mode: BedrockViewMode,
        pub atmosphere: BakeAtmosphere,
        pub ground_material: BakeGroundMaterial,
        pub quality: BakeQuality,
        pub sun_azimuth_deg: f64,
        pub cloud_coverage: f64,
        pub atmosphere_density: f64,
        pub surface_roughness: f64,
        pub surface_clearcoat: f64,
        pub surface_metallic: f64,
        pub edge_bevel: f64,
        pub bloom_strength: f64,
        pub fov_deg: f64,
        pub dof_aperture: f64,
        pub current_samples: i64,
        pub target_samples: i64,
        pub progressive_done: bool,
    }

    /// Bedrock pose / loop animation selector modal state.
    #[value]
    pub struct BedrockActionsModalState {
        #[content]
        pub card_id: String,
        #[content]
        pub viewport_id: String,
        pub viewport_revision: i64,
        pub preview_url: MediaSource,
        #[content]
        pub search: String,
        #[content]
        pub category: String,
        #[content]
        pub selected_animation: String,
        pub filtered_animations: Vec<BedrockAnimationInfo>,
    }

    /// Minecraft Bedrock 3D reference model state.
    #[value]
    pub struct BedrockState {
        pub model_kind: BedrockModelKind,
        #[content]
        pub model_name: String,
        #[content]
        pub active_animation: String,
        pub animations: Vec<BedrockAnimationInfo>,
        pub playing: bool,
        pub anim_time_sec: f64,
        pub yaw_deg: f64,
        pub pitch_deg: f64,
        pub zoom: f64,
        pub view_mode: BedrockViewMode,
        pub preview_url: MediaSource,
        pub bake: BedrockBakeState,
    }

    /// Built-in fixed pose entry for the Anime Pose 3D plugin.
    #[value]
    pub struct AnimePosePresetInfo {
        #[content]
        pub id: String,
        #[content]
        pub label: String,
    }

    /// Per-hand articulated finger pose state (5 finger curls + spread + thumb opposition).
    #[value]
    pub struct AnimeHandPoseState {
        #[content]
        pub preset_id: String,
        pub thumb_curl: f64,
        pub index_curl: f64,
        pub middle_curl: f64,
        pub ring_curl: f64,
        pub pinky_curl: f64,
        pub spread: f64,
        pub thumb_oppose: f64,
    }

    /// Generic extensible body morph slider exposed by the model GLB / meta.json.
    #[value]
    pub struct AnimeBodyMorphSlider {
        #[content]
        pub id: String,
        #[content]
        pub label: String,
        pub min: f64,
        pub max: f64,
        pub value: f64,
        pub default_value: f64,
    }

    /// Anime 3D reference model & lighting studio state.
    #[value]
    pub struct AnimePoseState {
        pub model_loaded: bool,
        #[content]
        pub active_card_id: String,
        #[content]
        pub pose_id: String,
        #[content]
        pub pose_label: String,
        pub poses: Vec<AnimePosePresetInfo>,
        pub hand_presets: Vec<AnimePosePresetInfo>,
        pub left_hand: AnimeHandPoseState,
        pub right_hand: AnimeHandPoseState,
        pub bust_presets: Vec<AnimePosePresetInfo>,
        #[content]
        pub bust_preset: String,
        pub bust_size: f64,
        pub bust_gravity: f64,
        pub bust_cleavage: f64,
        pub has_extra_body_morphs: bool,
        pub body_morphs: Vec<AnimeBodyMorphSlider>,
        pub camera_preset: AnimePoseCameraPreset,
        pub yaw_deg: f64,
        pub pitch_deg: f64,
        pub roll_deg: f64,
        pub zoom: f64,
        pub fov_deg: f64,
        pub render_mode: AnimePoseRenderMode,
        pub lighting_preset: AnimePoseLightingPreset,
        pub sun_time_hours: f64,
        #[content]
        pub sun_time_label: String,
        pub sun_azimuth_offset_deg: f64,
        pub light_azimuth_deg: f64,
        pub light_elevation_deg: f64,
        pub follow_camera_light: bool,
        pub ambient_strength: f64,
        pub rim_strength: f64,
        pub cel_threshold: f64,
        pub anime_correct_enabled: bool,
        pub anime_correct_strength: f64,
        pub show_outline: bool,
        pub outline_width: f64,
        pub notan_threshold: f64,
        pub line_width: f64,
        pub line_threshold_deg: f64,
        pub line_shade: bool,
        pub toon_steps: i64,
        pub show_face_guides: bool,
        pub show_body_guides: bool,
        pub show_texture: bool,
        pub bake_transparent_bg: bool,
        pub bake_resolution: AnimePoseBakeResolution,
        pub studio_viewport_revision: i64,
        pub studio_viewport_url: MediaSource,
        pub bake_busy: bool,
        #[content]
        pub bake_status: String,
        // --- IK/FK Gizmo, Undo/Redo & Macro Controls ---
        pub show_gizmo: bool,
        pub camera_pan_mode: bool,
        pub pin_feet: bool,
        pub symmetry_mode: bool,
        pub can_undo_pose: bool,
        pub can_redo_pose: bool,
        pub is_custom_pose: bool,
        pub macro_contrapposto: f64,
        pub macro_torso_arch: f64,
        // --- Selected Bone Fine-Tuning ---
        pub selected_bone_index: i64,
        #[content]
        pub selected_bone_label: String,
        pub selected_bone_has_x: bool,
        #[content]
        pub selected_bone_x_label: String,
        pub selected_bone_x_min: f64,
        pub selected_bone_x_max: f64,
        pub selected_bone_x_deg: f64,
        pub selected_bone_has_y: bool,
        #[content]
        pub selected_bone_y_label: String,
        pub selected_bone_y_min: f64,
        pub selected_bone_y_max: f64,
        pub selected_bone_y_deg: f64,
        pub selected_bone_has_z: bool,
        #[content]
        pub selected_bone_z_label: String,
        pub selected_bone_z_min: f64,
        pub selected_bone_z_max: f64,
        pub selected_bone_z_deg: f64,
        pub selected_limb_has_pole: bool,
        #[content]
        pub selected_limb_pole_label: String,
        pub selected_limb_pole_deg: f64,
        // --- Custom Saved Pose Library ---
        pub custom_poses: Vec<AnimePosePresetInfo>,
        // --- Reference Photo AI Pose Fitting & Onion-Skin Overlay ---
        pub has_pose_model: bool,
        pub has_hand_model_linked: bool,
        pub downloading_pose_model: bool,
        pub download_pose_progress: f64,
        pub download_pose_progress_pct: i64,
        pub photo_fitting: bool,
        #[content]
        pub photo_status: String,
        pub photo_align_camera: bool,
        pub has_ref_image: bool,
        pub show_ref_overlay: bool,
        pub ref_overlay_opacity: f64,
    }

    /// HandRef single hand articulation DOF slider (one of 23 anatomical DOFs).
    #[value]
    pub struct HandRefDofSlider {
        pub index: i64,
        #[content]
        pub finger: String,
        #[content]
        pub joint_id: String,
        #[content]
        pub joint_label: String,
        #[content]
        pub dof_label: String,
        #[content]
        pub label: String,
        pub min_deg: f64,
        pub max_deg: f64,
        pub value_deg: f64,
        pub value_deg_int: i64,
    }

    /// HandRef single torso articulation DOF slider (one of 27 torso DOFs for fine-tuning).
    #[value]
    pub struct HandRefTorsoDofSlider {
        pub index: i64,
        #[content]
        pub part_id: String,
        #[content]
        pub part_label: String,
        pub joint_index: i64,
        #[content]
        pub joint_label: String,
        #[content]
        pub label: String,
        pub min_deg: f64,
        pub max_deg: f64,
        pub value_deg: f64,
        pub value_deg_int: i64,
    }

    /// HandRef preset list item (hand gesture presets or torso pose presets).
    #[value]
    pub struct HandRefPresetItem {
        #[content]
        pub id: String,
        #[content]
        pub label: String,
    }

    /// HandRef 3D Hands, Photo Pose Fitting & Garment Cloth Studio state.
    #[value]
    pub struct HandRefState {
        pub model_loaded: bool,
        #[content]
        pub active_card_id: String,
        // Viewport
        pub studio_viewport_revision: i64,
        pub studio_viewport_url: MediaSource,
        #[content]
        pub active_cloth_backend: String,
        // Subject & interaction
        pub subject: HandRefSubject,
        pub viewport_tool: HandRefViewportTool,
        #[content]
        pub busy_status: String,
        #[content]
        pub error_message: String,
        // Hands (M1)
        pub hands_mode: HandRefHandsMode,
        pub single_side: HandRefHandSide,
        pub edit_side: HandRefHandSide,
        pub hand_style: HandRefHandStyle,
        pub boniness: f64,
        #[content]
        pub active_hand_preset_id: String,
        pub hand_presets: Vec<HandRefPresetItem>,
        pub hand_dof_sliders: Vec<HandRefDofSlider>,
        // Photo hand pose external models (M2 / A2)
        #[content]
        pub models_dir: String,
        pub has_task_model: bool,
        pub has_pose_prior: bool,
        pub has_order_model: bool,
        pub downloading_model: bool,
        pub download_progress: f64,
        pub photo_fitting: bool,
        #[content]
        pub photo_status: String,
        // Garment & torso (M3)
        pub upper_figure: HandRefUpperFigure,
        pub upper_kind: HandRefGarmentKind,
        pub lower_kind: HandRefGarmentKind,
        pub shirt_fit: HandRefShirtFit,
        pub shirt_sleeve: HandRefShirtSleeve,
        pub shirt_unbuttoned_mask: i64,
        pub pleated_length_cm: f64,
        pub pleated_length_int: i64,
        pub fabric_stiffness: f64,
        pub fabric_stiffness_log2: f64,
        #[content]
        pub fabric_stiffness_label: String,
        pub fabric_sharpness: f64,
        pub fabric_sharpness_pct: i64,
        pub wind_speed: f64,
        pub wind_azimuth_deg: f64,
        pub wind_held: bool,
        #[content]
        pub active_torso_preset_id: String,
        pub torso_presets: Vec<HandRefPresetItem>,
        pub selected_torso_joint: i64,
        pub torso_dof_sliders: Vec<HandRefTorsoDofSlider>,
        pub cloth_archive_names: Vec<String>,
        pub cloth_archives: Vec<HandRefPresetItem>,
        #[content]
        pub suggested_archive_name: String,
        #[content]
        pub cloth_archive_status: String,
        pub cloth_sim_running: bool,
        // Shading & lighting
        pub shading_mode: HandRefShadingMode,
        pub skin_tone_index: i64,
        pub bg_index: i64,
        pub notan_threshold: f64,
        pub toon_steps: i64,
        pub line_width: f64,
        pub line_threshold_deg: f64,
        pub line_shade: bool,
        #[content]
        pub light_preset_id: String,
        pub light_azimuth_deg: f64,
        pub light_elevation_deg: f64,
        pub light_intensity: f64,
        pub light_ambient: f64,
        pub light_rim: f64,
        pub camera_fov_deg: f64,
        // Bake output (A1: default bake_include_bg = false -> transparent background)
        pub bake_resolution: HandRefBakeResolution,
        pub bake_include_bg: bool,
    }

    /// Cube 3D Text single material face slot.
    #[value]
    pub struct CubeMaterialSlotState {
        pub mode: CubeMaterialMode,
        #[content]
        pub color_hex: String,
        #[content]
        pub gradient_start_hex: String,
        #[content]
        pub gradient_end_hex: String,
        pub repeat: f64,
        pub repeat_y: f64,
        pub offset: f64,
        pub offset_y: f64,
        #[content]
        pub texture_path: String,
    }

    /// Cube 3D Text single 3D text object.
    #[value]
    pub struct CubeTextObjectState {
        #[content]
        pub id: String,
        #[content]
        pub content: String,
        #[content]
        pub font_id: String,
        pub size: f64,
        pub depth: f64,
        pub x: f64,
        pub y: f64,
        pub z: f64,
        pub rot_x: f64,
        pub rot_y: f64,
        pub rot_z: f64,
        pub outline_width: f64,
        pub letter_spacing: f64,
        pub spacing_width: f64,
        pub overlay: CubeOverlayKind,
        pub front: CubeMaterialSlotState,
        pub back: CubeMaterialSlotState,
        pub up: CubeMaterialSlotState,
        pub down: CubeMaterialSlotState,
        pub left: CubeMaterialSlotState,
        pub right: CubeMaterialSlotState,
        pub outline: CubeMaterialSlotState,
    }

    /// Cube 3D Art Text generator workspace state.
    #[value]
    pub struct Cube3dTextState {
        pub objects: Vec<CubeTextObjectState>,
        #[content]
        pub selected_object_id: String,
        /// Active selected 3D text object mirrored for direct bidirectional UI binding.
        pub active_object: CubeTextObjectState,
        /// Currently edited material face on the active object.
        pub active_face: CubeMaterialFace,
        /// Active face material slot mirrored for direct bidirectional UI binding.
        pub active_face_slot: CubeMaterialSlotState,
        #[content]
        pub global_font_id: String,
        pub available_fonts: Vec<String>,
        pub font_items: Vec<NamedOption>,
        pub material_presets: Vec<String>,
        #[content]
        pub selected_material_preset: String,
        pub camera_yaw_deg: f64,
        pub camera_pitch_deg: f64,
        pub camera_zoom: f64,
        pub transparent_bg: bool,
        pub ssaa_2x: bool,
        pub trim_transparent: bool,
        pub preview_url: MediaSource,
        #[content]
        pub viewport_id: String,
        pub viewport_revision: i64,
        pub output_width: i64,
        pub output_height: i64,
        pub fov_deg: f64,
        pub export_format: CubeExportFormat,
        #[content]
        pub suggested_export_name: String,
    }

    /// New Canvas modal category filter.
    #[value]
    pub enum NewCanvasCategory {
        #[label(tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" })]
        All,
        #[label(tr! { "zh-Hans" => "方形", "zh-Hant" => "方形", "en" => "Square", "ja" => "正方形", "ko" => "정사각형" })]
        Square,
        #[label(tr! { "zh-Hans" => "屏幕", "zh-Hant" => "螢幕", "en" => "Screen", "ja" => "画面", "ko" => "화면" })]
        Screen,
        #[label(tr! { "zh-Hans" => "印刷", "zh-Hant" => "印刷", "en" => "Print", "ja" => "印刷", "ko" => "인쇄" })]
        Print,
        #[label(tr! { "zh-Hans" => "像素", "zh-Hant" => "像素", "en" => "Pixel", "ja" => "ピクセル", "ko" => "픽셀" })]
        Pixel,
    }

    /// Single preset row in the New Canvas modal list.
    #[value]
    pub struct NewCanvasPresetItem {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        #[content]
        pub size_label: String,
        pub width: i64,
        pub height: i64,
        pub thumb_width: f64,
        pub thumb_height: f64,
        pub selected: bool,
        pub divider_after: bool,
    }

    /// Live New Canvas dialog draft & computed aspect-ratio preview geometry.
    #[value]
    pub struct NewCanvasState {
        pub category: NewCanvasCategory,
        #[content]
        pub title: String,
        pub width: i64,
        pub height: i64,
        pub background_argb: i64,
        pub lock_aspect: bool,
        pub clipboard_width: i64,
        pub clipboard_height: i64,
        #[content]
        pub selected_preset_id: String,
        pub preview_x: f64,
        pub preview_y: f64,
        pub preview_width: f64,
        pub preview_height: f64,
        #[content]
        pub preview_meta: String,
        pub checker_preview_url: MediaSource,
        pub presets: Vec<NewCanvasPresetItem>,
    }

    /// Artwork export dialog options.
    #[value]
    pub struct ExportDialogState {
        pub mode: ExportModeKind,
        pub bitmap_format: BitmapExportFormat,
        pub width: i64,
        pub height: i64,
        pub scale: f64,
        pub resample: ResampleMode,
        pub webp_lossless: bool,
        pub webp_quality: i64,
        pub edge_softening_enabled: bool,
        pub edge_softening_level: i64,
        pub vector_max_colors: i64,
        pub vector_simplify_epsilon: f64,
    }

    /// Stored `.rin` project entry for recent projects & autosave manager.
    #[value]
    pub struct ProjectRecordInfo {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        #[content]
        pub path: String,
        pub width: i64,
        pub height: i64,
        pub file_size_bytes: i64,
        pub updated_at_micros: i64,
        pub preview_url: MediaSource,
    }

    #[value]
    pub struct ShortcutKeys {
        #[content]
        pub tool_layer_adjust: String,
        #[content]
        pub tool_pen: String,
        #[content]
        pub tool_perspective_pen: String,
        #[content]
        pub tool_spray: String,
        #[content]
        pub tool_scatter: String,
        #[content]
        pub tool_smudge: String,
        #[content]
        pub tool_grab: String,
        #[content]
        pub tool_liquify: String,
        #[content]
        pub tool_curve_pen: String,
        #[content]
        pub tool_vector_pen: String,
        #[content]
        pub tool_shape: String,
        #[content]
        pub tool_eraser: String,
        #[content]
        pub tool_intersect_eraser: String,
        #[content]
        pub tool_bucket: String,
        #[content]
        pub tool_enclose_fill: String,
        #[content]
        pub tool_magic_wand: String,
        #[content]
        pub tool_eyedropper: String,
        #[content]
        pub tool_selection: String,
        #[content]
        pub tool_lasso: String,
        #[content]
        pub tool_selection_pen: String,
        #[content]
        pub tool_text: String,
        #[content]
        pub tool_hand: String,
        #[content]
        pub tool_rotate: String,
        #[content]
        pub brush_smaller: String,
        #[content]
        pub brush_larger: String,
        #[content]
        pub pixel_grid: String,
        #[content]
        pub grayscale: String,
        #[content]
        pub mirror: String,
        #[content]
        pub swap_colors: String,
        #[content]
        pub reset_colors: String,
        #[content]
        pub mb_prefs: String,
        #[content]
        pub mb_new: String,
        #[content]
        pub mb_open: String,
        #[content]
        pub mb_save: String,
        #[content]
        pub mb_save_as: String,
        #[content]
        pub mb_export: String,
        #[content]
        pub mb_close_tab: String,
        #[content]
        pub mb_cut: String,
        #[content]
        pub mb_copy: String,
        #[content]
        pub mb_paste: String,
        #[content]
        pub mb_free_transform: String,
        #[content]
        pub mb_add_layer: String,
        #[content]
        pub mb_dup_layer: String,
        #[content]
        pub mb_merge_down: String,
        #[content]
        pub mb_del_layer: String,
        #[content]
        pub mb_group_layers: String,
        #[content]
        pub mb_ungroup_layers: String,
        #[content]
        pub mb_select_all_layers: String,
        #[content]
        pub mb_deselect_layers: String,
        #[content]
        pub mb_layer_select_up: String,
        #[content]
        pub mb_layer_select_down: String,
        #[content]
        pub mb_layer_extend_up: String,
        #[content]
        pub mb_layer_extend_down: String,
        #[content]
        pub mb_sel_all: String,
        #[content]
        pub mb_desel: String,
        #[content]
        pub mb_inv_sel: String,
        #[content]
        pub mb_f_scan: String,
        #[content]
        pub mb_ref_snap: String,
        #[content]
        pub mb_ref_file: String,
        #[content]
        pub mb_cmd_pal: String,
    }

    #[value]
    pub struct ShortcutEntry {
        #[content]
        pub id: String,
        #[content]
        pub label: String,
        #[content]
        pub keys: String,
        #[content]
        pub default_keys: String,
        pub modified: bool,
    }

    /// Built-in keyboard shortcut scheme preset.
    #[value]
    pub enum ShortcutPreset {
        #[label(tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" })]
        Photoshop,
        #[label(tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" })]
        ClipStudioPaint,
        #[label(tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" })]
        Sai2,
        #[label(tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" })]
        Krita,
    }

    /// Optional feature module toggles controlled by preferences & first-run onboarding.
    #[value]
    pub struct OptionalFeaturesState {
        pub streamline: bool,
        pub virtual_pressure: bool,
        pub palette_area: bool,
        pub favorite_brushes_area: bool,
        pub plugins: bool,
        pub photos_export: bool,
    }

    #[value]
    pub enum BrushDragBinding {
        #[label(tr! { "zh-Hans" => "⌘ + ⌥ (Mac) / Ctrl + Alt", "zh-Hant" => "⌘ + ⌥ (Mac) / Ctrl + Alt", "en" => "⌘ + ⌥ (Mac) / Ctrl + Alt", "ja" => "⌘ + ⌥ (Mac) / Ctrl + Alt", "ko" => "⌘ + ⌥ (Mac) / Ctrl + Alt" })]
        PrimaryAlt,
        #[label(tr! { "zh-Hans" => "Shift + Alt / Option", "zh-Hant" => "Shift + Alt / Option", "en" => "Shift + Alt / Option", "ja" => "Shift + Alt / Option", "ko" => "Shift + Alt / Option" })]
        ShiftAlt,
        #[label(tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" })]
        Disabled,
    }

    /// Single entry inside the stylus diagnostics log terminal.
    #[value]
    pub struct StylusDiagRow {
        #[content]
        pub id: String,
        #[content]
        pub text: String,
    }

    /// A single matched concrete preference item or shortcut command from global preferences search.
    #[value]
    pub struct PreferenceSearchHit {
        #[content]
        pub id: String,
        #[content]
        pub title: String,
        #[content]
        pub category_label: String,
        pub tab: PreferencesTab,
        pub item: PreferenceItemId,
        #[content]
        pub shortcut_id: String,
        pub show_section_header: bool,
    }

    /// Persistent application preferences (v45).
    #[value]
    pub struct PreferencesState {
        pub active_tab: PreferencesTab,
        #[content]
        pub search_query: String,
        pub search_active: bool,
        pub search_hits: Vec<PreferenceSearchHit>,
        pub search_setting_hits: Vec<PreferenceSearchHit>,
        pub search_shortcut_entries: Vec<ShortcutEntry>,
        pub search_hit_count: i64,
        pub search_shortcut_count: i64,
        pub highlighted_item: PreferenceItemId,
        #[content]
        pub highlighted_shortcut_id: String,
        pub highlight_seq: i64,
        pub shortcut_entries: Vec<ShortcutEntry>,
        #[content]
        pub shortcut_query: String,
        #[content]
        pub shortcut_conflict: String,
        pub brush_drag: BrushDragBinding,
        #[content]
        pub brush_drag_primary_label: String,
        #[content]
        pub brush_drag_shift_label: String,
        pub can_reassign_shortcut: bool,
        pub locale: AppLocale,
        pub theme: AppThemeMode,
        pub use_system_dynamic_color: bool,
        pub dark_tone: DarkThemeTone,
        pub dark_brightness: f64,
        pub dark_brightness_track_pos: f64,
        pub pressure_gamma_track_pos: f64,
        pub canvas_filter_mode: CanvasFilterMode,
        pub canvas_filter_mode_code: i64,
        #[content]
        pub runtime_palette_json: String,
        pub history_limit: i64,
        pub history_limit_track_pos: f64,
        pub autosave_cleanup_threshold_mb: i64,
        pub autosave_threshold_track_pos: f64,
        pub autosave_total_bytes: i64,
        #[content]
        pub autosave_usage_label: String,
        pub default_new_width: i64,
        pub default_new_width_track_pos: f64,
        pub default_new_height: i64,
        pub default_new_height_track_pos: f64,
        pub default_new_bg_argb: i64,
        pub stylus_diagnostics_log: Vec<String>,
        pub stylus_diagnostics_rows: Vec<StylusDiagRow>,
        pub stylus_diagnostics_count: i64,
        /// Auto-enable timelapse recording for newly created canvases.
        pub timelapse_auto_record: bool,
        /// Default timelapse recording resolution preset.
        pub timelapse_default_resolution: TimelapseResolution,
        /// Whether saving `.rin` projects embeds the timelapse bundle into the file by default.
        pub timelapse_embed_in_rin: bool,
        /// Exit confirmation strategy when unsaved canvas changes exist.
        pub exit_confirm_mode: ExitConfirmMode,
        /// Whether hover tooltip cards are shown across the UI.
        pub show_tooltips: bool,
    }

    /// Dual-track timelapse recording, live HUD preview, and video export state for the active document.
    #[value]
    pub struct TimelapseState {
        pub recording_enabled: bool,
        pub record_resolution: TimelapseResolution,
        pub embed_in_rin: bool,
        pub total_frames: i64,
        pub filtered_frames: i64,
        pub storage_bytes: i64,
        #[content]
        pub storage_label: String,
        pub duration_preset: TimelapseDurationPreset,
        pub export_resolution: TimelapseResolution,
        pub aspect_ratio: TimelapseAspectRatio,
        pub filter_undo: bool,
        pub layer_hud_position: TimelapseLayerHudPosition,
        pub layer_hud_layout: TimelapseLayerHudLayout,
        pub layer_hud_scope: TimelapseLayerHudScope,
        pub layer_hud_opacity: f64,
        pub action_hud_position: TimelapseActionHudPosition,
        pub preview_playing: bool,
        pub preview_frame_pos: i64,
        pub preview_progress: f64,
        pub preview_can_step_prev: bool,
        pub preview_can_step_next: bool,
        pub preview_speed: f64,
        #[content]
        pub preview_speed_label: String,
        #[content]
        pub preview_time_label: String,
        #[content]
        pub preview_frame_label: String,
        #[content]
        pub layer_hud_opacity_label: String,
        pub preview_url: MediaSource,
        pub preview_revision: i64,
        pub exporting: bool,
        pub export_stage: TimelapseExportStage,
        pub export_progress: f64,
        pub export_rail_width: f64,
        pub export_current_frame: i64,
        pub export_total_frames: i64,
        pub export_percent: i64,
        #[content]
        pub export_status: String,
        #[content]
        pub last_error: String,
    }

    /// Summary of a single recorded or inserted step inside an action.
    #[value]
    pub struct ActionStepSummary {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        #[content]
        pub summary: String,
        #[content]
        pub details: String,
        pub enabled: bool,
        pub modal_control: bool,
        pub has_dialog: bool,
        pub expanded: bool,
        pub is_playing: bool,
        #[content]
        pub kind_tag: String,
        #[content]
        pub stop_message: String,
        pub stop_allow_continue: bool,
        #[content]
        pub script_code: String,
    }

    /// Summary of a single action within an action set.
    #[value]
    pub struct ActionItemSummary {
        #[content]
        pub id: String,
        #[content]
        pub set_id: String,
        #[content]
        pub name: String,
        pub color: ActionLabelColor,
        #[content]
        pub shortcut: String,
        pub enabled: bool,
        pub expanded: bool,
        pub modal_state: i64,
        pub step_count: i64,
        pub is_recording: bool,
        pub is_playing: bool,
        pub steps: Vec<ActionStepSummary>,
    }

    /// Summary of a Photoshop-style action set (folder of actions).
    #[value]
    pub struct ActionSetSummary {
        #[content]
        pub id: String,
        #[content]
        pub name: String,
        pub expanded: bool,
        pub action_count: i64,
        pub actions: Vec<ActionItemSummary>,
    }

    /// Bound function-key shortcut entry for dynamic UI shortcut registration.
    #[value]
    pub struct ActionShortcutSlot {
        #[content]
        pub action_id: String,
        #[content]
        pub shortcut: String,
    }

    /// Dialog parameter prefill when action playback pauses on a step with modal control enabled.
    #[value]
    pub struct ActionModalPrefill {
        pub revision: i64,
        pub active: bool,
        pub dialog: DialogKind,
        #[content]
        pub title: String,
        pub width: i64,
        pub height: i64,
        pub anchor: CanvasAnchor,
        pub resample: ResampleMode,
        pub background_argb: i64,
        pub export_mode: ExportModeKind,
        pub export_format: BitmapExportFormat,
    }

    /// Active "Insert Stop" prompt state while action playback is paused at a stop step.
    #[value]
    pub struct ActionStopPromptState {
        pub active: bool,
        #[content]
        pub action_name: String,
        #[content]
        pub message: String,
        pub allow_continue: bool,
    }

    /// Batch action execution progress and report state.
    #[value]
    pub struct BatchProcessState {
        pub running: bool,
        pub total_files: i64,
        pub processed_files: i64,
        pub failed_files: i64,
        #[content]
        pub current_file: String,
        #[content]
        pub last_report: String,
        #[content]
        pub last_error: String,
    }

    /// Complete Photoshop-style Actions panel, recording, playback, scripting & batch state.
    #[value]
    pub struct ActionsState {
        pub sets: Vec<ActionSetSummary>,
        #[content]
        pub selected_set_id: String,
        #[content]
        pub selected_action_id: String,
        #[content]
        pub selected_step_id: String,
        pub status: ActionExecutionStatus,
        #[content]
        pub recording_action_id: String,
        #[content]
        pub playing_action_id: String,
        #[content]
        pub playing_step_id: String,
        pub button_mode: bool,
        pub allow_tool_recording: bool,
        pub playback_mode: ActionPlaybackMode,
        pub pause_seconds: f64,
        pub panel_open_revision: i64,
        pub shortcut_slots: Vec<ActionShortcutSlot>,
        pub modal_prefill: ActionModalPrefill,
        pub stop_prompt: ActionStopPromptState,
        pub batch: BatchProcessState,
        #[content]
        pub status_message: String,
        #[content]
        pub last_error: String,
    }

    /// Menu item declared by an external plugin manifest.
    #[value]
    pub struct PluginMenuEntryState {
        #[content]
        pub id: String,
        #[content]
        pub plugin_id: String,
        #[content]
        pub action_id: String,
        #[content]
        pub label: String,
        #[content]
        pub submenu: String,
        #[content]
        pub target_menu: String,
    }

    /// Discovered external plugin package metadata & runtime status.
    #[value]
    pub struct PluginInfoState {
        #[content]
        pub id: String,
        #[content]
        pub title: String,
        #[content]
        pub description: String,
        #[content]
        pub version: String,
        #[content]
        pub author: String,
        pub icon_url: MediaSource,
        pub enabled: bool,
        pub source: PluginSource,
        pub permissions: Vec<String>,
        pub menus: Vec<PluginMenuEntryState>,
        pub has_error: bool,
        #[content]
        pub error_message: String,
        #[content]
        pub kind: String,
        #[content]
        pub brush_format: String,
        pub brush_count: i64,
        #[content]
        pub palette_format: String,
        pub color_count: i64,
        #[content]
        pub license: String,
        #[content]
        pub min_host_version: String,
        #[content]
        pub repository_url: String,
    }

    /// Header action button inside a floating plugin card.
    #[value]
    pub struct FloatingCardActionState {
        #[content]
        pub id: String,
        #[content]
        pub label: String,
        #[content]
        pub icon: String,
        pub active: bool,
        pub enabled: bool,
    }

    /// Canvas-embedded draggable floating card owned by an external plugin.
    #[value]
    pub struct FloatingCardState {
        #[content]
        pub id: String,
        #[content]
        pub plugin_id: String,
        #[content]
        pub title: String,
        #[content]
        pub subtitle: String,
        pub x: f64,
        pub y: f64,
        pub width: f64,
        pub height: f64,
        pub z_order: i64,
        #[content]
        pub viewport_id: String,
        pub viewport_revision: i64,
        pub viewport_url: MediaSource,
        pub show_zoom_slider: bool,
        pub zoom: f64,
        pub zoom_min: f64,
        pub zoom_max: f64,
        pub show_six_view_labels: bool,
        pub actions: Vec<FloatingCardActionState>,
    }

    /// Single declarative input/control field inside a generic plugin modal.
    #[value]
    pub struct PluginModalFieldState {
        #[content]
        pub id: String,
        pub kind: PluginModalFieldKind,
        #[content]
        pub label: String,
        #[content]
        pub value_text: String,
        pub value_num: f64,
        pub min_num: f64,
        pub max_num: f64,
        pub value_bool: bool,
        pub options: Vec<String>,
    }

    /// Generic data-driven plugin modal dialog state.
    #[value]
    pub struct PluginModalState {
        pub active: bool,
        #[content]
        pub plugin_id: String,
        #[content]
        pub modal_id: String,
        #[content]
        pub title: String,
        #[content]
        pub description: String,
        #[content]
        pub viewport_id: String,
        pub viewport_revision: i64,
        pub viewport_url: MediaSource,
        pub fields: Vec<PluginModalFieldState>,
        #[content]
        pub primary_action_id: String,
        #[content]
        pub primary_action_label: String,
    }

    /// Single plugin entry listed in the online plugin store.
    #[value]
    pub struct PluginStoreItemState {
        #[content]
        pub id: String,
        #[content]
        pub title: String,
        #[content]
        pub description: String,
        #[content]
        pub version: String,
        #[content]
        pub author: String,
        #[content]
        pub category: String,
        pub size_bytes: i64,
        #[content]
        pub size_label: String,
        pub icon_url: MediaSource,
        pub installed: bool,
        #[content]
        pub installed_version: String,
        pub update_available: bool,
        pub installing: bool,
        #[content]
        pub error_message: String,
        #[content]
        pub kind: String,
        #[content]
        pub brush_format: String,
        pub brush_count: i64,
        #[content]
        pub palette_format: String,
        pub color_count: i64,
        #[content]
        pub license: String,
        #[content]
        pub min_host_version: String,
        #[content]
        pub repository_url: String,
        pub permissions: Vec<String>,
    }

    /// Single screenshot or animated GIF entry in the plugin detail gallery.
    #[value]
    pub struct PluginDetailMediaState {
        #[content]
        pub id: String,
        #[content]
        pub caption: String,
        pub index: i64,
        pub is_gif: bool,
        pub loading: bool,
        pub failed: bool,
        pub frame_count: i64,
        pub image_url: MediaSource,
    }

    /// Single parsed Markdown block rendered inside the plugin detail window.
    #[value]
    pub struct PluginDetailBlockState {
        #[content]
        pub id: String,
        pub kind: PluginDetailBlockKind,
        #[content]
        pub text: String,
        #[content]
        pub meta: String,
        #[content]
        pub link_url: String,
        pub image_url: MediaSource,
        pub is_gif: bool,
        pub image_loading: bool,
    }

    /// Full plugin/brush-pack detail snapshot displayed in the dedicated `plugin_detail_window`.
    #[value]
    pub struct PluginDetailState {
        #[content]
        pub plugin_id: String,
        #[content]
        pub title: String,
        #[content]
        pub version: String,
        #[content]
        pub installed_version: String,
        #[content]
        pub author: String,
        #[content]
        pub description: String,
        #[content]
        pub kind: String,
        #[content]
        pub category: String,
        #[content]
        pub brush_format: String,
        pub brush_count: i64,
        #[content]
        pub palette_format: String,
        pub color_count: i64,
        #[content]
        pub license: String,
        #[content]
        pub min_host_version: String,
        #[content]
        pub size_label: String,
        pub size_bytes: i64,
        #[content]
        pub sha256: String,
        pub platforms: Vec<NamedOption>,
        pub has_platforms: bool,
        pub permissions: Vec<NamedOption>,
        pub has_permissions: bool,
        #[content]
        pub repository_url: String,
        #[content]
        pub homepage_url: String,
        #[content]
        pub readme_path: String,
        pub installed: bool,
        pub enabled: bool,
        pub installing: bool,
        pub update_available: bool,
        pub source: PluginSource,
        pub has_store_entry: bool,
        #[content]
        pub error_message: String,
        pub menus: Vec<PluginMenuEntryState>,
        pub has_menus: bool,
        pub icon_url: MediaSource,
        pub loading_readme: bool,
        #[content]
        pub readme_error: String,
        pub has_readme_blocks: bool,
        pub blocks: Vec<PluginDetailBlockState>,
        pub media: Vec<PluginDetailMediaState>,
        pub has_media: bool,
        pub has_multiple_media: bool,
        pub selected_media_index: i64,
        pub selected_media_url: MediaSource,
        #[content]
        pub selected_media_caption: String,
        pub selected_media_is_gif: bool,
        pub selected_media_loading: bool,
        pub selected_media_failed: bool,
        pub selected_media_frame_count: i64,
        pub gif_playing: bool,
        pub has_playing_gif: bool,
    }

    /// External plugins registry, online store catalog, dynamic menus, floating cards & active generic modal.
    #[value]
    pub struct PluginsState {
        pub items: Vec<PluginInfoState>,
        pub enabled_menus: Vec<PluginMenuEntryState>,
        pub has_installed_plugins: bool,
        pub has_store_items: bool,
        pub has_menu_file: bool,
        pub has_menu_edit: bool,
        pub has_menu_image: bool,
        pub has_menu_layer: bool,
        pub has_menu_select: bool,
        pub has_menu_filter: bool,
        pub has_menu_tools: bool,
        pub has_menu_text: bool,
        pub has_menu_palette: bool,
        pub has_menu_reference: bool,
        pub has_menu_view: bool,
        pub has_menu_workspace: bool,
        pub has_menu_window: bool,
        pub floating_cards: Vec<FloatingCardState>,
        pub active_modal: PluginModalState,
        #[content]
        pub last_notice: String,
        pub store_items: Vec<PluginStoreItemState>,
        pub store_loading: bool,
        pub store_loaded: bool,
        #[content]
        pub store_error: String,
        pub brush_upload_busy: bool,
        #[content]
        pub brush_upload_status: String,
        #[content]
        pub brush_upload_error: String,
        #[content]
        pub brush_upload_output_path: String,
        pub detail_open_revision: i64,
        pub detail: PluginDetailState,
    }

    // =========================================================================
    // 3. Application State
    // =========================================================================

    /// Frozen cursor-adjacent Darkroom Split-Cell HUD shown when a disallowed pixel
    /// operation is attempted on an editable text layer (Direction A).
    #[value]
    pub struct TextLayerGuardState {
        pub visible: bool,
        pub x: f64,
        pub y: f64,
        pub width: f64,
        pub height: f64,
        pub flipped_left: bool,
        pub notch_x: f64,
        pub progress_width: f64,
        #[content]
        pub layer_id: String,
    }

    /// Live Apple Pencil & stylus telemetry, hover pose, and interaction preferences.
    #[value]
    pub struct StylusTelemetry {
        pub hover_active: bool,
        pub hover_x: f64,
        pub hover_y: f64,
        pub hover_z: f64,
        pub hover_tilt_x: f64,
        pub hover_tilt_y: f64,
        pub hover_altitude_deg: f64,
        pub hover_azimuth_deg: f64,
        pub hover_barrel_rotation_deg: f64,
        #[content]
        pub last_kind: String,
        #[content]
        pub last_device: String,
        pub last_raw_pressure: f64,
        pub last_mapped_pressure: f64,
        pub last_tilt_x: f64,
        pub last_tilt_y: f64,
        pub last_altitude_deg: f64,
        pub last_azimuth_deg: f64,
        pub last_barrel_rotation_deg: f64,
        pub last_timestamp_ms: f64,
        pub sample_count: i64,
        #[content]
        pub last_interaction: String,
        pub squeeze_active: bool,
        pub double_tap_action: PencilAction,
        pub squeeze_action: PencilAction,
        pub hover_preview_enabled: bool,
    }

    #[state]
    pub struct State {
        /// Active document display name.
        #[content]
        pub document_title: String,
        /// Suggested default filename when saving/saving-as a `.rin` project.
        #[content]
        pub suggested_save_rin_name: String,
        /// Suggested default filename when exporting raster/vector artwork (`.png` / `.webp` / `.svg`).
        #[content]
        pub suggested_export_artwork_name: String,
        /// Suggested default filename when exporting a Photoshop `.psd` document.
        #[content]
        pub suggested_export_psd_name: String,
        /// Suggested default filename when exporting a PaintTool SAI2 `.sai2` document.
        #[content]
        pub suggested_export_sai2_name: String,
        /// Active canvas width in pixels.
        pub canvas_width: i64,
        /// Active canvas height in pixels.
        pub canvas_height: i64,
        /// Whether the Rust painting engine has been initialized.
        pub engine_ready: bool,
        /// Whether the app is running on macOS (`cfg!(target_os = "macos")`).
        /// Used by the desktop shell to lift the document tab strip into the macOS traffic-light bar
        /// while keeping the native horizontal `MenuBar` on Windows / Linux.
        pub is_macos: bool,
        /// Whether this running build exposes a local `SKILL.md` for external AI assistants.
        pub external_ai_available: bool,
        /// Brief feedback shown inside the About dialog after copying the external AI prompt.
        #[content]
        pub external_ai_copy_notice: String,
        /// Active document tab id.
        #[content]
        pub active_tab_id: String,
        /// All open document tabs.
        pub tabs: Vec<WorkspaceTabSummary>,
        /// Whether closing/quitting the main window should ask to save unsaved canvas changes.
        pub should_confirm_exit: bool,
        /// Localized confirmation heading shown when closing/quitting with unsaved changes.
        #[content]
        pub exit_confirm_message: String,
        /// Undo / redo availability and counts.
        pub can_undo: bool,
        pub can_redo: bool,
        pub undo_count: i64,
        pub redo_count: i64,
        /// Latest status bar notice.
        #[content]
        pub status_notice: String,
        /// Cursor-adjacent frozen warning & quick-rasterize HUD for editable text layers.
        pub text_layer_guard: TextLayerGuardState,
        /// Active modal dialog route.
        pub active_dialog: DialogKind,
        /// SVG rasterization longest-edge pixels when importing SVG.
        pub svg_raster_size_px: i64,
        #[content]
        pub pending_svg_path: Option<String>,
        /// Workspace panels, layout & split ratios.
        pub panels: WorkspacePanelsState,
        /// Performance & stroke latency telemetry.
        pub perf: PerfMetrics,
        /// Render diagnostics panel strings.
        pub render_diag: RenderDiag,
        /// Observed separately so FPS updates never invalidate native canvas props.
        pub canvas_revision: i64,
        pub canvas_controls: CanvasControls,
        pub brush_size_display: BrushSizeDisplay,
        pub brush_options: BrushOptions,
        /// All 17 tools & full tool settings.
        pub tools: ToolSettings,
        /// Brush library presets (10 built-in + custom).
        pub brushes: Vec<BrushPresetInfo>,
        #[content]
        pub selected_brush_id: String,
        #[content]
        pub selected_brush_name: String,
        pub selected_brush_preview_url: MediaSource,
        /// Brush editor live draft (23+ attributes).
        pub brush_editor_draft: BrushPresetInfo,
        /// Active dynamic curve channel currently selected in Brush Studio (`"size"`, `"opacity"`, etc.).
        #[content]
        pub brush_editor_curve_channel: String,
        /// Built-in (4) + custom brush tip shapes.
        pub brush_shapes: Vec<BrushShapeInfo>,
        /// Built-in (6) + custom brush paper pattern textures.
        pub brush_patterns: Vec<BrushPatternInfo>,
        pub layer_count: i64,
        /// Active document layer stack (top to bottom).
        pub layers: Vec<LayerSummary>,
        #[content]
        pub selected_layer_id: String,
        /// All currently selected layer ids (bottom-to-top document order, always contains `selected_layer_id`).
        #[content]
        pub selected_layer_ids: Vec<String>,
        /// Number of currently selected layers (`>= 1` when document has layers).
        pub selected_layer_count: i64,
        /// True when two or more layers are selected simultaneously.
        pub has_multi_layer_selection: bool,
        /// True when the current selection can be merged (merge selected if multi, merge down if single).
        pub can_merge_selected_layers: bool,
        /// True when the current selection can be deleted while keeping at least one layer.
        pub can_delete_selected_layers: bool,
        /// True when the current selection can be grouped into a new folder.
        pub can_group_selected_layers: bool,
        /// True when the active/selected layers contain at least one group that can be ungrouped.
        pub can_ungroup_active_layer: bool,
        /// True when the document contains at least one layer group.
        pub has_layer_groups: bool,
        /// Mirrored active layer properties for persistent declarative UI binding
        /// (avoids `ForEach + if` teardown/rebuild of top controls on layer selection change).
        pub has_active_layer: bool,
        #[content]
        pub active_layer_id: String,
        #[content]
        pub active_layer_name: String,
        pub active_layer_blend_mode: BlendMode,
        pub active_layer_opacity: f64,
        pub active_layer_opacity_pct: i64,
        pub active_layer_clipping_mask: bool,
        pub active_layer_locked: bool,
        pub active_layer_alpha_lock: bool,
        pub active_layer_is_group: bool,
        pub active_layer_is_text: bool,
        pub active_layer_is_3d: bool,
        /// Active 3D layer state mirrored for floating toolbar & inspector controls.
        pub active_scene3d: ActiveScene3dState,
        /// Active selection state.
        pub selection: SelectionState,
        /// Touch-mode contextual quick-action bar & virtual modifier state.
        pub touch_assist: TouchAssistState,
        /// Active 10-handle free transform state.
        pub free_transform: FreeTransformViewState,
        /// Real-time filter preview session.
        pub filter_session: FilterSessionState,
        /// Interactive Color Range selection session.
        pub color_range_session: ColorRangeSessionState,
        /// Canvas view transform & display modes.
        pub view: ViewTransformState,
        /// 1/2/3-point perspective ruler state.
        pub perspective: PerspectiveState,
        /// Canvas symmetry ruler state.
        pub symmetry: SymmetryState,
        /// Primary/secondary colors, picker mode, cel lines & floating palettes.
        pub color: ColorState,
        /// Horizontal & vertical manga text tool state.
        pub text_tool: TextToolState,
        /// Floating reference image cards.
        pub reference_cards: Vec<ReferenceCardInfo>,
        /// Total count of open reference image cards (drives conditional multi-card tab strip).
        pub reference_card_count: i64,
        /// Active reference image card id shown in the floating Reference Image window.
        #[content]
        pub active_reference_id: String,
        /// Mirrored active reference image properties for direct declarative UI binding.
        pub active_reference_zoom: f64,
        pub active_reference_pan_x: f64,
        pub active_reference_pan_y: f64,
        pub active_reference_revision: i64,
        pub active_reference_width: i64,
        pub active_reference_height: i64,
        pub active_reference_image_url: MediaSource,
        /// Minecraft Bedrock 3D reference model & offline bake state.
        pub bedrock: BedrockState,
        /// Cube 3D Art Text generator state.
        pub cube3d: Cube3dTextState,
        /// Live New Canvas dialog draft & preview geometry.
        pub new_canvas: NewCanvasState,
        /// Export artwork dialog options.
        pub export_options: ExportDialogState,
        /// Recent projects index.
        pub recent_projects: Vec<ProjectRecordInfo>,
        /// Autosave manager list.
        pub autosave_projects: Vec<ProjectRecordInfo>,
        /// v45 preferences & stylus diagnostics.
        pub preferences: PreferencesState,
        pub keymap: ShortcutKeys,
        /// Active keyboard shortcut preset scheme.
        pub shortcut_preset: ShortcutPreset,
        /// Optional feature module toggles.
        pub features: OptionalFeaturesState,
        /// Whether first-run onboarding has been completed or skipped.
        pub onboarding_completed: bool,
        /// Photoshop-style Actions panel, recording, playback, scripting & batch state.
        pub actions: ActionsState,
        /// External plugins runtime, dynamic menus, floating cards & declarative plugin modal state.
        pub plugins: PluginsState,
        /// Bedrock pose/animation picker modal state.
        pub bedrock_actions: BedrockActionsModalState,
        /// Anime 3D reference model & lighting studio state.
        pub anime_pose: AnimePoseState,
        /// HandRef 3D hands, photo pose fitting & garment cloth studio state.
        pub handref: HandRefState,
        /// Live Apple Pencil & stylus telemetry, hover pose, and interaction preferences.
        pub stylus_telemetry: StylusTelemetry,
        /// Dual-track canvas timelapse recording, preview, and configurable HUD export state.
        pub timelapse: TimelapseState,
        /// Monotonic revision counter for the `bern::logs` buffer (drives query refresh).
        pub runtime_log_revision: i64,
        /// Active minimum capture level of `bern::logs`.
        pub runtime_log_level: RuntimeLogLevel,
        /// Brief feedback shown in the Runtime Logs view after copy/export/clear.
        #[content]
        pub runtime_log_notice: String,
    }

    // =========================================================================
    // 4. Commands
    // =========================================================================

    #[commands]
    pub trait Commands {
        // --- Workspace, Tabs & Dialogs ---
        /// Create a blank canvas tab with requested pixel dimensions.
        fn new_canvas(&mut self, width: i64, height: i64) -> Result<(), CommandError>;
        /// Create a named canvas tab with custom background ARGB.
        fn new_canvas_with_options(
            &mut self,
            title: String,
            width: i64,
            height: i64,
            background_argb: i64,
        ) -> Result<(), CommandError>;
        /// Switch New Canvas modal preset category filter.
        #[idempotent]
        fn set_new_canvas_category(
            &mut self,
            category: NewCanvasCategory,
        ) -> Result<(), CommandError>;
        /// Update New Canvas modal document title draft.
        #[idempotent]
        fn set_new_canvas_title(&mut self, title: String) -> Result<(), CommandError>;
        /// Select a New Canvas preset without immediately creating the canvas.
        #[idempotent]
        fn select_new_canvas_preset(
            &mut self,
            preset_id: String,
            width: i64,
            height: i64,
        ) -> Result<(), CommandError>;
        /// Update New Canvas modal draft width (respecting aspect ratio lock).
        #[idempotent]
        fn set_new_canvas_width(&mut self, width: i64) -> Result<(), CommandError>;
        /// Update New Canvas modal draft height (respecting aspect ratio lock).
        #[idempotent]
        fn set_new_canvas_height(&mut self, height: i64) -> Result<(), CommandError>;
        /// Swap New Canvas modal draft width and height bidirectionally.
        fn swap_new_canvas_dimensions(&mut self) -> Result<(), CommandError>;
        /// Toggle New Canvas modal aspect ratio lock.
        fn toggle_new_canvas_lock_aspect(&mut self) -> Result<(), CommandError>;
        /// Select New Canvas modal initial background ARGB fill.
        #[idempotent]
        fn set_new_canvas_background(&mut self, background_argb: i64) -> Result<(), CommandError>;
        /// Create a new canvas using the current New Canvas modal draft state.
        fn confirm_new_canvas(&mut self) -> Result<(), CommandError>;
        /// Activate an open document tab by id.
        fn switch_tab(&mut self, tab_id: String) -> Result<(), CommandError>;
        /// Close an open document tab by id.
        fn close_tab(&mut self, tab_id: String) -> Result<(), CommandError>;
        /// Reorder tabs from one index to another.
        fn reorder_tabs(&mut self, from_index: i64, to_index: i64) -> Result<(), CommandError>;
        /// Switch workspace layout style (Floating / SAI2 / CSP).
        #[idempotent]
        fn set_workspace_layout(&mut self, layout: WorkspaceLayout) -> Result<(), CommandError>;
        /// Toggle a named dock panel (`left`, `right`, `color`, `layer`, `brush`, `navigator`, `reference`, `bedrock`).
        fn toggle_panel(&mut self, panel_id: String) -> Result<(), CommandError>;
        /// Update workspace dock split ratios.
        #[idempotent]
        fn set_panel_splits(
            &mut self,
            sai2_tool_split: f64,
            sai2_layer_split: f64,
            floating_color_height: f64,
            sai2_color_height: f64,
        ) -> Result<(), CommandError>;
        /// Open one of the 14+ application dialogs.
        #[idempotent]
        fn open_dialog(&mut self, dialog: DialogKind) -> Result<(), CommandError>;
        /// Close the active dialog.
        #[idempotent]
        fn close_dialog(&mut self) -> Result<(), CommandError>;
        /// Mark first-run onboarding as completed and close the onboarding dialog.
        #[idempotent]
        fn complete_onboarding(&mut self) -> Result<(), CommandError>;
        /// Skip first-run onboarding, persist completion, and close the onboarding dialog.
        #[idempotent]
        fn skip_onboarding(&mut self) -> Result<(), CommandError>;
        /// Open the onboarding guide dialog manually.
        #[idempotent]
        fn open_onboarding(&mut self) -> Result<(), CommandError>;
        /// Enable or disable an optional feature module (`streamline`, `virtual_pressure`, `palette_area`, `favorite_brushes_area`, `plugins`).
        #[idempotent]
        fn set_optional_feature(
            &mut self,
            feature: String,
            enabled: bool,
        ) -> Result<(), CommandError>;
        /// Apply an optional features preset (`minimal`, `standard`, `all`).
        #[idempotent]
        fn apply_optional_features_preset(&mut self, preset: String) -> Result<(), CommandError>;
        /// Toggle the performance & stroke latency HUD overlay.
        #[idempotent]
        fn set_perf_overlay(&mut self, enabled: bool) -> Result<(), CommandError>;

        // --- Undo / Redo ---
        /// Undo the last history step on the active document.
        fn undo(&mut self) -> Result<(), CommandError>;
        /// Redo the next history step on the active document.
        fn redo(&mut self) -> Result<(), CommandError>;

        // --- 17 Tools & Full Parameters ---
        /// Select the active canvas tool.
        #[idempotent]
        fn select_tool(&mut self, tool: CanvasTool) -> Result<(), CommandError>;
        /// Set pen diameter (1–5000 px).
        #[idempotent]
        fn set_pen_size(&mut self, size: f64) -> Result<(), CommandError>;
        /// Set pen diameter from normalized logarithmic slider position (`0.0..=100.0`).
        #[idempotent]
        fn set_pen_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;

        /// Continuous diameter track input. The corresponding size command commits on release.
        fn preview_brush_size_pos(
            &mut self,
            tool: CanvasTool,
            pos: f64,
        ) -> Result<(), CommandError>;
        /// Increment or decrement pen diameter by `delta` px within the active slider range.
        fn step_brush_preset(&mut self, larger: bool) -> Result<(), CommandError>;
        fn set_shortcut_query(&mut self, query: String) -> Result<(), CommandError>;
        fn set_shortcut(&mut self, id: String, keys: String) -> Result<(), CommandError>;
        fn reassign_shortcut(&mut self) -> Result<(), CommandError>;
        fn import_shortcuts(&mut self, path: String) -> Result<(), CommandError>;
        fn export_shortcuts(&mut self, path: String) -> Result<(), CommandError>;
        fn reset_shortcuts(&mut self) -> Result<(), CommandError>;
        /// Switch active keyboard shortcut preset (resets custom overrides).
        #[idempotent]
        fn set_shortcut_preset(&mut self, preset: ShortcutPreset) -> Result<(), CommandError>;
        fn set_brush_drag(&mut self, gesture: BrushDragBinding) -> Result<(), CommandError>;
        fn step_pen_size(&mut self, delta: f64) -> Result<(), CommandError>;
        /// Cycle pen stroke slider range (Compact -> Medium -> Full -> Huge).
        fn cycle_pen_slider_range(&mut self) -> Result<(), CommandError>;
        /// Set pen stroke slider range explicitly.
        #[idempotent]
        fn set_pen_slider_range(&mut self, range: StrokeSliderRange) -> Result<(), CommandError>;
        /// Set independent eraser diameter (1–5000 px).
        #[idempotent]
        fn set_eraser_size(&mut self, size: f64) -> Result<(), CommandError>;
        /// Set eraser diameter from normalized logarithmic slider position (`0.0..=100.0`).
        #[idempotent]
        fn set_eraser_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Increment or decrement eraser diameter by `delta` px within the active slider range.
        fn step_eraser_size(&mut self, delta: f64) -> Result<(), CommandError>;
        /// Set eraser stroke slider range.
        #[idempotent]
        fn set_eraser_slider_range(&mut self, range: StrokeSliderRange)
        -> Result<(), CommandError>;
        /// Toggle global brush-as-eraser mode.
        #[idempotent]
        fn set_global_eraser_mode(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Set stroke stabilizer strength (0.0–1.0).
        #[idempotent]
        fn set_stabilizer_strength(&mut self, strength: f64) -> Result<(), CommandError>;
        /// Set stroke stabilizer strength from percentage (`0.0..=100.0`).
        #[idempotent]
        fn set_stabilizer_pct(&mut self, pct: f64) -> Result<(), CommandError>;
        /// Increment or decrement stabilizer strength by `delta` percentage points (also accepts `0..1` ratio deltas).
        fn step_stabilizer(&mut self, delta: f64) -> Result<(), CommandError>;
        /// Enable live stroke fitting and transient tip prediction.
        #[idempotent]
        fn set_streamline_enabled(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Legacy strength setting. Any positive strength enables streamline.
        #[idempotent]
        fn set_streamline_strength(&mut self, strength: f64) -> Result<(), CommandError>;
        /// Set streamline smoothing strength from percentage (`0.0..=100.0`).
        #[idempotent]
        fn set_streamline_pct(&mut self, pct: f64) -> Result<(), CommandError>;
        /// Increment or decrement streamline strength by `delta` percentage points (also accepts `0..1` ratio deltas).
        fn step_streamline(&mut self, delta: f64) -> Result<(), CommandError>;
        /// Configure stylus pressure enablement and response curve (0.25–3.2).
        #[idempotent]
        fn set_stylus_pressure(&mut self, enabled: bool, curve: f64) -> Result<(), CommandError>;
        /// Enable or disable finger touch drawing.
        #[idempotent]
        fn set_touch_drawing(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Block finger/palm touch interaction on non-canvas UI while drawing or hovering stylus over the canvas.
        #[idempotent]
        fn set_block_ui_touch_while_drawing(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Use pointer motion and dwell time to generate pen pressure for mouse and touch.
        #[idempotent]
        fn set_simulate_pressure(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Set pen antialias level (0–9).
        #[idempotent]
        fn set_pen_antialias_level(&mut self, level: i64) -> Result<(), CommandError>;
        /// Set spray size (1–5000), slider range, and mode (smudge/splatter).
        #[idempotent]
        fn set_spray_params(
            &mut self,
            size: f64,
            range: StrokeSliderRange,
            mode: SprayMode,
        ) -> Result<(), CommandError>;
        /// Set spray diameter from normalized logarithmic slider position (`0.0..=100.0`).
        #[idempotent]
        fn set_spray_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Increment or decrement spray diameter by `delta` px within the active slider range.
        fn step_spray_size(&mut self, delta: f64) -> Result<(), CommandError>;
        /// Set spray texture mode (Solid / Screentone).
        #[idempotent]
        fn set_spray_texture(&mut self, texture: SprayTexture) -> Result<(), CommandError>;
        /// Set spray flow percentage from normalized slider position (`0.0..=100.0`, `1..=100`).
        #[idempotent]
        fn set_spray_flow_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set spray hardness percentage from normalized slider position (`0.0..=100.0`, `0..=100`).
        #[idempotent]
        fn set_spray_hardness_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set spray screentone spacing in px (`4.0..=64.0`).
        #[idempotent]
        fn set_spray_screentone_spacing(&mut self, spacing: f64) -> Result<(), CommandError>;
        /// Set spray screentone spacing from normalized logarithmic position (`0.0..=100.0`).
        #[idempotent]
        fn set_spray_screentone_spacing_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Step spray screentone spacing by mouse wheel delta.
        #[idempotent]
        fn step_spray_screentone_spacing(&mut self, delta: f64) -> Result<(), CommandError>;
        /// Set spray screentone angle in degrees (`0..=90`).
        #[idempotent]
        fn set_spray_screentone_angle(&mut self, angle: f64) -> Result<(), CommandError>;
        /// Set spray screentone angle from normalized slider position (`0.0..=100.0`, `0..=90`).
        #[idempotent]
        fn set_spray_screentone_angle_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Step spray screentone angle by mouse wheel delta.
        #[idempotent]
        fn step_spray_screentone_angle(&mut self, delta: f64) -> Result<(), CommandError>;
        /// Set spray screentone dot softness from normalized slider position (`0.0..=100.0`, `0..=100`).
        #[idempotent]
        fn set_spray_screentone_softness_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set scatter diameter (1–5000) and slider range.
        #[idempotent]
        fn set_scatter_params(
            &mut self,
            size: f64,
            range: StrokeSliderRange,
        ) -> Result<(), CommandError>;
        /// Set scatter diameter from normalized logarithmic slider position (`0.0..=100.0`).
        #[idempotent]
        fn set_scatter_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Increment or decrement scatter diameter by `delta` px within the active slider range.
        fn step_scatter_size(&mut self, delta: f64) -> Result<(), CommandError>;
        /// Set scatter texture stamp (Circle / Leaf).
        #[idempotent]
        fn set_scatter_texture(&mut self, texture: ScatterTexture) -> Result<(), CommandError>;
        /// Set scatter particle size percentage (`2..=100`).
        #[idempotent]
        fn set_scatter_particle_size(&mut self, pct: f64) -> Result<(), CommandError>;
        /// Set scatter particle size from normalized slider position (`0.0..=100.0`, `2..=100`).
        #[idempotent]
        fn set_scatter_particle_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Step scatter particle size percentage by mouse wheel delta.
        #[idempotent]
        fn step_scatter_particle_size(&mut self, delta: f64) -> Result<(), CommandError>;
        /// Set scatter density from normalized slider position (`0.0..=100.0`, `1..=100`).
        #[idempotent]
        fn set_scatter_density_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set scatter size jitter from normalized slider position (`0.0..=100.0`, `0..=100`).
        #[idempotent]
        fn set_scatter_size_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set scatter rotation jitter from normalized slider position (`0.0..=100.0`, `0..=100`).
        #[idempotent]
        fn set_scatter_rotation_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set scatter base angle from normalized slider position (`0.0..=100.0`, `-180..=180`).
        #[idempotent]
        fn set_scatter_angle_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set scatter opacity jitter from normalized slider position (`0.0..=100.0`, `0..=100`).
        #[idempotent]
        fn set_scatter_opacity_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set scatter hue jitter from normalized slider position (`0.0..=100.0`, `0..=100`).
        #[idempotent]
        fn set_scatter_hue_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set scatter lightness jitter from normalized slider position (`0.0..=100.0`, `0..=100`).
        #[idempotent]
        fn set_scatter_lightness_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set scatter aspect ratio from normalized slider position (`0.0..=100.0`, `20..=100`).
        #[idempotent]
        fn set_scatter_aspect_ratio_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set smudge size (8–500), strength (0–1), softness (0–1).
        #[idempotent]
        fn set_smudge_params(
            &mut self,
            size: f64,
            strength: f64,
            softness: f64,
        ) -> Result<(), CommandError>;
        /// Set smudge diameter from normalized logarithmic slider position (`0.0..=100.0`, `8..=500`).
        #[idempotent]
        fn set_smudge_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set smudge strength from percentage (`0.0..=100.0`).
        #[idempotent]
        fn set_smudge_strength_pct(&mut self, pct: f64) -> Result<(), CommandError>;
        /// Set smudge softness from percentage (`0.0..=100.0`).
        #[idempotent]
        fn set_smudge_softness_pct(&mut self, pct: f64) -> Result<(), CommandError>;
        /// Set the independent grab diameter from its logarithmic slider position.
        #[idempotent]
        fn set_grab_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Discard a live grab without changing document history.
        fn cancel_grab(&mut self) -> Result<(), CommandError>;
        /// Switch the deformation without baking the current displacement field.
        #[idempotent]
        fn set_liquify_mode(&mut self, mode: LiquifyMode) -> Result<(), CommandError>;
        /// Apply pressure to diameter and strength independently.
        #[idempotent]
        fn set_liquify_pressure(&mut self, size: bool, strength: bool) -> Result<(), CommandError>;
        /// Hardness is the inverse of the legacy softness preference.
        #[idempotent]
        fn set_liquify_hardness(&mut self, hardness: f64) -> Result<(), CommandError>;
        /// Set liquify size (8–500), strength (0–1), softness (0–1), mix (0–1).
        #[idempotent]
        fn set_liquify_params(
            &mut self,
            size: f64,
            strength: f64,
            softness: f64,
            mix: f64,
        ) -> Result<(), CommandError>;
        /// Set liquify diameter from normalized logarithmic slider position (`0.0..=100.0`, `8..=500`).
        #[idempotent]
        fn set_liquify_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set liquify strength from percentage (`0.0..=100.0`).
        #[idempotent]
        fn set_liquify_strength_pct(&mut self, pct: f64) -> Result<(), CommandError>;
        /// Set liquify softness from percentage (`0.0..=100.0`).
        #[idempotent]
        fn set_liquify_softness_pct(&mut self, pct: f64) -> Result<(), CommandError>;
        /// Set liquify blend/mix from percentage (`0.0..=100.0`).
        #[idempotent]
        fn set_liquify_blend_pct(&mut self, pct: f64) -> Result<(), CommandError>;
        /// Set shape variant and solid fill toggle.
        #[idempotent]
        fn set_shape_params(
            &mut self,
            variant: ShapeVariant,
            filled: bool,
        ) -> Result<(), CommandError>;
        /// Set shape tool drawing origin (top-left corner vs center).
        #[idempotent]
        fn set_shape_origin(&mut self, origin: ShapeOrigin) -> Result<(), CommandError>;
        /// Independent settings shared by both freehand fill modes.
        #[idempotent]
        fn set_enclose_mode(&mut self, mode: EncloseMode) -> Result<(), CommandError>;
        #[idempotent]
        fn set_enclose_ignore_exterior(&mut self, enabled: bool) -> Result<(), CommandError>;
        #[idempotent]
        fn set_enclose_target(&mut self, target: EncloseTarget) -> Result<(), CommandError>;
        #[idempotent]
        fn set_enclose_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_enclose_gap_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_enclose_expand_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_enclose_antialias(&mut self, level: i64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_enclose_all_layers(&mut self, enabled: bool) -> Result<(), CommandError>;
        #[idempotent]
        fn set_enclose_canvas_edge(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Set bucket fill full parameters.
        #[idempotent]
        fn set_bucket_params(
            &mut self,
            tolerance: i64,
            fill_gap: i64,
            antialias_level: i64,
            sample_all_layers: bool,
            contiguous: bool,
            swallow_color_line: bool,
            swallow_mode: SwallowColorLineMode,
        ) -> Result<(), CommandError>;
        /// Set bucket tolerance from normalized slider position (`0.0..=100.0`, `0..=255`).
        #[idempotent]
        fn set_bucket_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set bucket fill gap from normalized slider position (`0.0..=100.0`, `0..=64`).
        #[idempotent]
        fn set_bucket_gap_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set bucket fill texture mode (Solid / Screentone / MangaGrid).
        #[idempotent]
        fn set_bucket_texture(&mut self, texture: BucketTexture) -> Result<(), CommandError>;
        /// Set bucket pattern single-element size in px (`1.0..=128.0`).
        #[idempotent]
        fn set_bucket_pattern_size(&mut self, size: f64) -> Result<(), CommandError>;
        /// Set bucket pattern single-element size from normalized logarithmic position (`0.0..=100.0`).
        #[idempotent]
        fn set_bucket_pattern_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Step bucket pattern single-element size by mouse wheel delta.
        #[idempotent]
        fn step_bucket_pattern_size(&mut self, delta: f64) -> Result<(), CommandError>;
        /// Set bucket pattern density percentage (`5.0..=95.0`).
        #[idempotent]
        fn set_bucket_pattern_density(&mut self, density: f64) -> Result<(), CommandError>;
        /// Set bucket pattern density from normalized slider position (`0.0..=100.0`, `5..=95`).
        #[idempotent]
        fn set_bucket_pattern_density_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Step bucket pattern density percentage by mouse wheel delta.
        #[idempotent]
        fn step_bucket_pattern_density(&mut self, delta: f64) -> Result<(), CommandError>;
        /// Set magic wand tolerance (0–255).
        #[idempotent]
        fn set_magic_wand_tolerance(&mut self, tolerance: i64) -> Result<(), CommandError>;
        /// Set magic wand tolerance from normalized slider position (`0.0..=100.0`, `0..=255`).
        #[idempotent]
        fn set_wand_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set selection tool shape, additive toggle, and selection pen diameter.
        #[idempotent]
        fn set_selection_params(
            &mut self,
            shape: SelectionShape,
            additive: bool,
            selection_pen_size: f64,
        ) -> Result<(), CommandError>;
        /// Toggle additive (multi-select) selection mode without touching other tool parameters.
        #[idempotent]
        fn set_selection_additive(&mut self, additive: bool) -> Result<(), CommandError>;
        /// Commit an in-progress polygon selection (>= 3 vertices) into the active selection mask.
        fn polygon_selection_commit(&mut self) -> Result<(), CommandError>;
        /// Remove the most recently placed vertex of an in-progress polygon selection.
        fn polygon_selection_undo_point(&mut self) -> Result<(), CommandError>;
        /// Cancel an in-progress polygon selection without modifying the current selection mask.
        fn polygon_selection_cancel(&mut self) -> Result<(), CommandError>;
        /// Cancel the pending 1st start anchor of the Perspective Pen tool.
        fn perspective_pen_clear_anchor(&mut self) -> Result<(), CommandError>;
        /// Configure display policy for the touch-mode top-left canvas quick-action bar.
        #[idempotent]
        fn set_touch_action_bar_mode(
            &mut self,
            mode: TouchActionBarMode,
        ) -> Result<(), CommandError>;
        /// Toggle a virtual keyboard modifier (`Shift` / `Alt` / `Ctrl`) for touch/tablet drawing.
        #[idempotent]
        fn set_touch_modifier(
            &mut self,
            modifier: TouchModifierKind,
            active: bool,
        ) -> Result<(), CommandError>;
        /// Clear all active virtual touch keyboard modifiers.
        #[idempotent]
        fn clear_touch_modifiers(&mut self) -> Result<(), CommandError>;
        /// Smart touch eyedropper action: sample immediately at the active hover cursor when
        /// hovering inside the canvas, otherwise toggle a single-shot eyedropper (virtual Alt)
        /// that disarms automatically after one canvas pick.
        fn touch_eyedropper_trigger(&mut self) -> Result<(), CommandError>;
        /// Set selection pen diameter from normalized logarithmic slider position (`0.0..=100.0`, `1..=500`).
        #[idempotent]
        fn set_selection_pen_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        /// Set selection pen mode (Add vs Erase).
        #[idempotent]
        fn set_selection_pen_mode(&mut self, mode: SelectionPenMode) -> Result<(), CommandError>;
        /// Toggle pressure sensitivity for the selection pen tool.
        #[idempotent]
        fn set_selection_pen_pressure_enabled(&mut self, enabled: bool)
        -> Result<(), CommandError>;
        /// Toggle semi-transparent selection mask preview/overlay for the lasso tool.
        #[idempotent]
        fn set_lasso_mask_enabled(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Toggle whether the brush cursor ring follows the live pressure-driven
        /// brush diameter during a stroke (off keeps the fixed maximum diameter).
        #[idempotent]
        fn set_brush_cursor_follows_pressure(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Toggle whether the eyedropper samples raw layer pixels ignoring blend modes,
        /// layer opacity, and clipping masks.
        #[idempotent]
        fn set_eyedropper_ignore_layer_effects(
            &mut self,
            enabled: bool,
        ) -> Result<(), CommandError>;
        /// Set whether layer move crops pixels pushed outside canvas bounds.
        #[idempotent]
        fn set_layer_adjust_crop_outside(&mut self, crop: bool) -> Result<(), CommandError>;
        /// Append a control point to the active curve brush path.
        fn curve_pen_add_point(
            &mut self,
            x: f64,
            y: f64,
            pressure: f64,
        ) -> Result<(), CommandError>;
        /// Stroke the active curve brush path onto the selected layer with the active brush.
        fn curve_pen_commit(&mut self) -> Result<(), CommandError>;
        /// Clear the active curve brush path without stroking.
        fn curve_pen_clear(&mut self) -> Result<(), CommandError>;
        /// Configure Photoshop-style vector pen mode and options.
        #[idempotent]
        fn set_vector_pen_params(
            &mut self,
            mode: VectorPenMode,
            rubber_band: bool,
            auto_add_delete: bool,
        ) -> Result<(), CommandError>;
        /// Convert the active vector pen path into a canvas selection (Cmd/Ctrl + Enter).
        fn vector_pen_make_selection(&mut self, additive: bool) -> Result<(), CommandError>;
        /// Stroke the active vector pen path onto the selected layer with the active brush.
        fn vector_pen_stroke_path(&mut self) -> Result<(), CommandError>;
        /// Fill the active vector pen path onto the selected layer with the primary color.
        fn vector_pen_fill_path(&mut self) -> Result<(), CommandError>;
        /// Confirm/commit the active vector pen path (Enter key: in Shape mode fills & clears; in Path mode finishes open session).
        fn vector_pen_commit(&mut self) -> Result<(), CommandError>;
        /// Delete the selected (or last) anchor of the active vector pen path (Backspace / Delete).
        fn vector_pen_delete_anchor(&mut self) -> Result<(), CommandError>;
        /// Clear the active vector pen path (Esc).
        fn vector_pen_clear(&mut self) -> Result<(), CommandError>;

        // --- Brush Library & 23-Attribute Editor ---
        /// Select a brush preset by id.
        #[idempotent]
        fn select_brush(&mut self, brush_id: String) -> Result<(), CommandError>;
        /// Load a brush preset into the editor draft and open BrushEditor.
        fn begin_edit_brush(&mut self, brush_id: String) -> Result<(), CommandError>;
        /// Switch the brush preset currently loaded in the Brush Studio editor without closing it.
        #[idempotent]
        fn select_brush_for_editing(&mut self, brush_id: String) -> Result<(), CommandError>;
        /// Create a new blank custom brush preset and load it in the editor.
        fn create_new_brush(&mut self) -> Result<(), CommandError>;
        /// Reset a brush preset (built-in or saved custom) back to its base defaults.
        fn reset_brush_preset(&mut self, brush_id: String) -> Result<(), CommandError>;
        /// Select a tip shape asset in the brush editor draft and sync base geometry.
        #[idempotent]
        fn select_brush_draft_shape(&mut self, shape_id: String) -> Result<(), CommandError>;
        /// Update the 23+ attributes in the brush editor draft.
        #[idempotent]
        fn update_brush_draft(&mut self, draft: BrushPresetInfo) -> Result<(), CommandError>;
        /// Set brush editor basic tip & stroke attributes (name, shape, shape_id, author, version, spacing, hardness, flow, scatter, antialias).
        #[idempotent]
        fn set_brush_draft_basic(
            &mut self,
            name: String,
            shape: BrushShapeKind,
            shape_id: String,
            author: String,
            version: String,
            spacing: f64,
            hardness: f64,
            flow: f64,
            scatter: f64,
            antialias_level: i64,
        ) -> Result<(), CommandError>;
        /// Set brush editor rotation and pixel-snap attributes.
        #[idempotent]
        fn set_brush_draft_rotation(
            &mut self,
            random_rotation: bool,
            smooth_rotation: bool,
            rotation_jitter: f64,
            snap_to_pixel: bool,
        ) -> Result<(), CommandError>;
        /// Set brush editor hollow-stroke attributes.
        #[idempotent]
        fn set_brush_draft_hollow(
            &mut self,
            hollow_enabled: bool,
            hollow_ratio: f64,
            hollow_erase_occluded_parts: bool,
        ) -> Result<(), CommandError>;
        /// Set brush editor screentone attributes.
        #[idempotent]
        fn set_brush_draft_screentone(
            &mut self,
            screentone_enabled: bool,
            screentone_shape: BrushShapeKind,
            screentone_spacing: f64,
            screentone_dot_size: f64,
            screentone_rotation: f64,
            screentone_softness: f64,
        ) -> Result<(), CommandError>;
        /// Set brush tip optics, auto-spacing, and painting mode attributes on the brush draft.
        #[idempotent]
        fn set_brush_draft_tip_optics(
            &mut self,
            ratio: f64,
            hfade: f64,
            vfade: f64,
            spikes: i64,
            density: f64,
            randomness: f64,
            use_auto_spacing: bool,
            auto_spacing_coeff: f64,
            isotropic_spacing: bool,
            paint_mode: i64,
            creamy_alpha_darken: bool,
            opacity: f64,
        ) -> Result<(), CommandError>;
        /// Set a dynamic sensor channel (`size`, `opacity`, `flow`, `softness`, `rotation`, `ratio`, `spacing`, `scatter`, `hue`, `saturation`, `value`) on the brush draft.
        #[idempotent]
        fn set_brush_draft_dynamics_channel(
            &mut self,
            channel: String,
            enabled: bool,
            curve: String,
            sensor: String,
            combine_mode: i64,
        ) -> Result<(), CommandError>;
        /// Set per-brush compositing blend mode on the brush editor draft.
        #[idempotent]
        fn set_brush_draft_blend_mode(&mut self, mode: BlendMode) -> Result<(), CommandError>;
        /// Set Masked Brush (dual-tip dynamic mask) attributes on the brush editor draft.
        #[allow(clippy::too_many_arguments)]
        #[idempotent]
        fn set_brush_draft_masked_brush(
            &mut self,
            enabled: bool,
            shape: i64,
            shape_id: String,
            size_scale: f64,
            hardness: f64,
            ratio: f64,
            rotation: f64,
            rotation_jitter: f64,
            scatter: f64,
            blend_mode: i64,
            opacity: f64,
        ) -> Result<(), CommandError>;
        /// Set Pattern paper texture attributes on the brush editor draft.
        #[idempotent]
        fn set_brush_draft_pattern(
            &mut self,
            enabled: bool,
            pattern_id: String,
            scale: f64,
            strength: f64,
            mode: i64,
            invert: bool,
        ) -> Result<(), CommandError>;
        /// Set HSV color jitter dynamics attributes on the brush editor draft.
        #[idempotent]
        fn set_brush_draft_color_jitter(
            &mut self,
            enabled: bool,
            hue_jitter: f64,
            saturation_jitter: f64,
            value_jitter: f64,
        ) -> Result<(), CommandError>;
        /// Toggle whether the brush editor draft operates as an eraser preset.
        #[idempotent]
        fn set_brush_draft_eraser(&mut self, is_eraser: bool) -> Result<(), CommandError>;
        /// Set Color Smudge engine parameters on the brush editor draft.
        #[idempotent]
        fn set_brush_draft_smudge(
            &mut self,
            enabled: bool,
            smudge_rate: f64,
            color_rate: f64,
            dulling: bool,
            overlay: bool,
        ) -> Result<(), CommandError>;
        /// Select the active curve channel tab in Brush Studio (`"size"`, `"opacity"`, etc.).
        #[idempotent]
        fn set_brush_editor_curve_channel(&mut self, channel: String) -> Result<(), CommandError>;
        /// Save the brush editor draft back into the brush library.
        fn save_brush_draft(&mut self) -> Result<(), CommandError>;
        /// Duplicate an existing brush preset.
        fn duplicate_brush(&mut self, brush_id: String) -> Result<(), CommandError>;
        /// Delete a user-defined brush preset.
        fn delete_brush(&mut self, brush_id: String) -> Result<(), CommandError>;
        /// Import a `.mrb`, `.abr`, or `.kpp` brush file from disk.
        fn import_brush_file(&mut self, path: String) -> Result<(), CommandError>;
        /// Export a brush preset to a `.mrb` file on disk.
        fn export_brush_file(&mut self, brush_id: String, path: String)
        -> Result<(), CommandError>;
        /// Import a custom `.svg` or `.png` brush tip shape.
        fn import_brush_shape_file(&mut self, path: String) -> Result<(), CommandError>;
        /// Import a custom grayscale paper pattern texture image from disk.
        fn import_brush_pattern_file(&mut self, path: String) -> Result<(), CommandError>;

        // --- Layer System (27 Blend Modes) ---
        /// Add a new transparent layer above the currently selected layer.
        fn add_layer(&mut self) -> Result<(), CommandError>;
        /// Delete a layer by id.
        fn delete_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Duplicate a layer by id.
        fn duplicate_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Merge the given layer down into the layer below it.
        fn merge_layer_down(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Rasterize a vector text layer into plain bitmap pixels.
        fn rasterize_text_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Rasterize the active text layer directly from the cursor-adjacent guard HUD and dismiss it.
        fn rasterize_text_layer_from_guard(&mut self) -> Result<(), CommandError>;
        /// Dismiss the cursor-adjacent text layer guard HUD.
        #[idempotent]
        fn dismiss_text_layer_guard(&mut self) -> Result<(), CommandError>;
        /// Pause or resume the auto-dismiss countdown when the pointer hovers the guard HUD.
        #[idempotent]
        fn set_text_layer_guard_hovered(&mut self, hovered: bool) -> Result<(), CommandError>;
        /// Select the active painting layer.
        #[idempotent]
        fn select_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Toggle a layer in/out of the multi-layer selection (Cmd/Ctrl+click).
        #[idempotent]
        fn select_layer_toggle(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Select a contiguous range of layers from the selection anchor to `layer_id` (Shift+click).
        #[idempotent]
        fn select_layer_range(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Prepare layer selection before opening a row context menu (keeps multi-selection if already selected).
        #[idempotent]
        fn select_layer_for_context(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Add `layer_id` into the current multi-layer selection without clearing existing selection.
        #[idempotent]
        fn select_layer_add(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Mark `layer_id` as the first (anchor) layer for range multi-selection.
        #[idempotent]
        fn select_layer_as_first(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Select the contiguous visible range from the current first (anchor) layer to `layer_id`.
        #[idempotent]
        fn select_layer_as_last(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Remove `layer_id` from the current multi-layer selection (keeping at least one layer selected).
        #[idempotent]
        fn deselect_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Select all layers in the active document.
        #[idempotent]
        fn select_all_layers(&mut self) -> Result<(), CommandError>;
        /// Collapse multi-layer selection back to only the primary active layer.
        #[idempotent]
        fn deselect_multi_layers(&mut self) -> Result<(), CommandError>;
        /// Move or extend layer selection vertically (`delta > 0` up, `delta < 0` down).
        #[idempotent]
        fn select_layer_step(&mut self, delta: i64, extend: bool) -> Result<(), CommandError>;
        /// Create a new empty layer group (folder).
        fn add_layer_group(&mut self) -> Result<(), CommandError>;
        /// Wrap all currently selected layers into a new layer group.
        fn group_selected_layers(&mut self) -> Result<(), CommandError>;
        /// Dissolve a layer group while keeping all its children in place.
        fn ungroup_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Dissolve all selected layer groups (or the active layer's parent group).
        fn ungroup_selected_layers(&mut self) -> Result<(), CommandError>;
        /// Expand or collapse a layer group in the layer panel.
        #[idempotent]
        fn toggle_layer_group_expanded(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Move `layer_id` (or the current selection if `layer_id` is selected) out of its parent group.
        fn move_layer_out_of_group(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Context-menu duplicate: duplicates all selected layers if `layer_id` is part of a multi-selection, else `layer_id`.
        fn context_duplicate_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Context-menu merge: merges selected layers if `layer_id` is part of a multi-selection, else merges `layer_id` (or flattens group).
        fn context_merge_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Context-menu delete: deletes selected layers if `layer_id` is part of a multi-selection, else deletes `layer_id`.
        fn context_delete_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Context-menu group: groups selected layers if `layer_id` is part of a multi-selection, else wraps `layer_id` in a new group.
        fn context_group_layers(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Context-menu ungroup: ungroups `layer_id` (or selected groups if `layer_id` is part of a multi-selection).
        fn context_ungroup_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Context-menu visibility toggle.
        #[idempotent]
        fn context_set_layer_visibility(
            &mut self,
            layer_id: String,
            visible: bool,
        ) -> Result<(), CommandError>;
        /// Context-menu lock toggle.
        #[idempotent]
        fn context_set_layer_locked(
            &mut self,
            layer_id: String,
            locked: bool,
        ) -> Result<(), CommandError>;
        /// Context-menu alpha lock toggle.
        #[idempotent]
        fn context_set_layer_alpha_lock(
            &mut self,
            layer_id: String,
            alpha_lock: bool,
        ) -> Result<(), CommandError>;
        /// Context-menu clipping mask toggle.
        #[idempotent]
        fn context_set_layer_clipping_mask(
            &mut self,
            layer_id: String,
            clipping: bool,
        ) -> Result<(), CommandError>;
        /// Context-menu fill with primary color.
        fn context_fill_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Context-menu clear layer pixels.
        fn context_clear_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Duplicate all currently selected layers.
        fn duplicate_selected_layers(&mut self) -> Result<(), CommandError>;
        /// Merge selected layers into one (or merge down when only one layer is selected).
        fn merge_selected_layers(&mut self) -> Result<(), CommandError>;
        /// Delete all currently selected layers (always keeping at least one layer).
        fn delete_selected_layers(&mut self) -> Result<(), CommandError>;
        /// Clear pixels across all selected unlocked raster layers.
        fn clear_selected_layers(&mut self) -> Result<(), CommandError>;
        /// Fill all selected unlocked raster layers with the primary color.
        fn fill_selected_layers(&mut self) -> Result<(), CommandError>;
        /// Set visibility on all currently selected layers in one undoable step.
        #[idempotent]
        fn set_selected_layers_visibility(&mut self, visible: bool) -> Result<(), CommandError>;
        /// Set lock state on all currently selected layers in one undoable step.
        #[idempotent]
        fn set_selected_layers_locked(&mut self, locked: bool) -> Result<(), CommandError>;
        /// Set alpha lock on all currently selected layers in one undoable step.
        #[idempotent]
        fn set_selected_layers_alpha_lock(&mut self, alpha_lock: bool) -> Result<(), CommandError>;
        /// Set clipping mask on all currently selected layers in one undoable step.
        #[idempotent]
        fn set_selected_layers_clipping_mask(&mut self, clipping: bool)
        -> Result<(), CommandError>;
        /// Rename a layer.
        fn rename_layer(&mut self, layer_id: String, name: String) -> Result<(), CommandError>;
        /// Reorder layers from one stack index to another.
        fn reorder_layer(&mut self, from_index: i64, to_index: i64) -> Result<(), CommandError>;
        /// Clear all pixels in the selected layer (or inside active selection).
        fn clear_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Fill the selected layer (or active selection) with the primary color.
        fn fill_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Toggle or set layer visibility.
        #[idempotent]
        fn set_layer_visibility(
            &mut self,
            layer_id: String,
            visible: bool,
        ) -> Result<(), CommandError>;
        /// Set layer opacity (0.0–1.0).
        #[idempotent]
        fn set_layer_opacity(&mut self, layer_id: String, opacity: f64)
        -> Result<(), CommandError>;
        /// Set layer opacity from percentage (`0.0..=100.0`).
        #[idempotent]
        fn set_layer_opacity_pct(&mut self, layer_id: String, pct: f64)
        -> Result<(), CommandError>;
        /// Preview layer opacity percentage (`0.0..=100.0`) during continuous slider drag without pushing undo yet.
        #[idempotent]
        fn preview_layer_opacity_pct(
            &mut self,
            layer_id: String,
            pct: f64,
        ) -> Result<(), CommandError>;
        /// Commit a layer opacity drag transaction as a single lightweight undo entry when changed.
        fn commit_layer_opacity_pct(
            &mut self,
            layer_id: String,
            pct: f64,
        ) -> Result<(), CommandError>;
        /// Set one of the 27 blend modes on a layer.
        #[idempotent]
        fn set_layer_blend_mode(
            &mut self,
            layer_id: String,
            mode: BlendMode,
        ) -> Result<(), CommandError>;
        /// Toggle clipping mask on a layer.
        #[idempotent]
        fn set_layer_clipping_mask(
            &mut self,
            layer_id: String,
            clipping: bool,
        ) -> Result<(), CommandError>;
        /// Lock or unlock a layer.
        #[idempotent]
        fn set_layer_locked(&mut self, layer_id: String, locked: bool) -> Result<(), CommandError>;
        /// Lock or unlock transparent pixels (alpha lock) on a layer.
        #[idempotent]
        fn set_layer_alpha_lock(
            &mut self,
            layer_id: String,
            alpha_lock: bool,
        ) -> Result<(), CommandError>;

        // --- Selection & Clipboard ---
        /// Select the entire canvas.
        fn select_all(&mut self) -> Result<(), CommandError>;
        /// Clear the active selection.
        fn deselect(&mut self) -> Result<(), CommandError>;
        /// Invert the active selection mask.
        fn invert_selection(&mut self) -> Result<(), CommandError>;
        /// Select all pixels across the canvas matching the current selection's color(s),
        /// automatically including anti-aliased / feathered fringes.
        fn select_similar_color_with_fringe(&mut self) -> Result<(), CommandError>;
        /// Open the interactive Color Range selection dialog & live canvas eyedropper session.
        fn begin_color_range_selection(&mut self) -> Result<(), CommandError>;
        /// Update live Color Range selection parameters and refresh mask preview.
        #[idempotent]
        #[allow(clippy::too_many_arguments)]
        fn update_color_range_selection(
            &mut self,
            select_mode: ColorRangeSelectMode,
            eyedropper_mode: ColorRangeEyedropperMode,
            fuzziness: i64,
            localized_clusters: bool,
            localized_range: i64,
            range_min: i64,
            range_max: i64,
            invert: bool,
            preview_mode: ColorRangePreviewMode,
            thumb_view: ColorRangeThumbView,
        ) -> Result<(), CommandError>;
        /// Reset Color Range parameters and sampled color points to defaults.
        fn reset_color_range_selection(&mut self) -> Result<(), CommandError>;
        /// Commit the live Color Range preview mask as the document's selection.
        fn commit_color_range_selection(&mut self) -> Result<(), CommandError>;
        /// Cancel the active Color Range session and restore the previous selection.
        fn cancel_color_range_selection(&mut self) -> Result<(), CommandError>;
        /// Delete pixels inside the active selection on the selected layer.
        fn delete_selection_pixels(&mut self) -> Result<(), CommandError>;
        /// Cut the selected pixels into the system and internal clipboard.
        fn cut_selection(&mut self) -> Result<(), CommandError>;
        /// Copy the selected pixels (or full active layer) into the system and internal clipboard.
        fn copy_selection(&mut self) -> Result<(), CommandError>;
        /// Paste clipboard pixels as a new layer.
        fn paste_as_new_layer(&mut self) -> Result<(), CommandError>;
        /// Create a new canvas document sized to the clipboard image and place the image on it.
        fn new_canvas_from_clipboard(&mut self) -> Result<(), CommandError>;
        /// Refresh lightweight system clipboard image availability state (for touch HUD visibility).
        #[idempotent]
        fn refresh_clipboard_state(&mut self) -> Result<(), CommandError>;
        /// Import an image file or clipboard PNG bytes as a new layer.
        fn import_clipboard_image(&mut self, path_or_uri: String) -> Result<(), CommandError>;
        /// Export current selection or composite to a PNG file for system clipboard handoff.
        fn export_clipboard_image(&mut self, output_path: String) -> Result<(), CommandError>;

        // --- Free Transform (10 Handles) & Canvas Geometry ---
        /// Enter interactive 10-handle free transform mode on the selected layer.
        fn begin_free_transform(&mut self) -> Result<(), CommandError>;
        /// Update free transform translation, scale (0.02–64x), and rotation degrees.
        #[idempotent]
        fn update_free_transform(
            &mut self,
            translate_x: f64,
            translate_y: f64,
            scale_x: f64,
            scale_y: f64,
            rotation_deg: f64,
        ) -> Result<(), CommandError>;
        /// Reset free transform to identity.
        fn reset_free_transform(&mut self) -> Result<(), CommandError>;
        /// Commit free transform onto the layer pixels.
        fn apply_free_transform(&mut self) -> Result<(), CommandError>;
        /// Commit free transform onto the layer pixels (alias for Enter confirm).
        fn commit_free_transform(&mut self) -> Result<(), CommandError>;
        /// Cancel free transform and restore original layer pixels.
        fn cancel_free_transform(&mut self) -> Result<(), CommandError>;
        /// Rotate entire canvas 90 degrees clockwise.
        fn rotate_canvas_90_cw(&mut self) -> Result<(), CommandError>;
        /// Rotate entire canvas 90 degrees counter-clockwise.
        fn rotate_canvas_90_ccw(&mut self) -> Result<(), CommandError>;
        /// Rotate entire canvas 180 degrees.
        fn rotate_canvas_180(&mut self) -> Result<(), CommandError>;
        /// Flip entire canvas horizontally.
        fn flip_canvas_horizontal(&mut self) -> Result<(), CommandError>;
        /// Flip entire canvas vertically.
        fn flip_canvas_vertical(&mut self) -> Result<(), CommandError>;
        /// Resample image to new pixel dimensions (Nearest or Bilinear).
        fn resize_image(
            &mut self,
            width: i64,
            height: i64,
            resample: ResampleMode,
        ) -> Result<(), CommandError>;
        /// Expand or crop canvas bounds using the 9-grid anchor.
        fn resize_canvas(
            &mut self,
            width: i64,
            height: i64,
            anchor: CanvasAnchor,
        ) -> Result<(), CommandError>;

        // --- 14 Filters & Cel Algorithms ---
        /// Start a real-time preview session for one of the 12 layer filters.
        fn begin_filter(&mut self, kind: FilterKind) -> Result<(), CommandError>;
        /// Update filter parameters and immediately re-render live preview on the layer.
        #[idempotent]
        fn update_filter_params(&mut self, session: FilterSessionState)
        -> Result<(), CommandError>;
        /// Set scalar filter parameters and immediately re-render live preview.
        /// LineNarrow and FillExpand use `p1` for the radius in px (legacy: `int_param`).
        #[idempotent]
        fn set_filter_params(
            &mut self,
            p1: f64,
            p2: f64,
            p3: f64,
            int_param: i64,
        ) -> Result<(), CommandError>;
        /// Commit the active filter preview to undo history.
        fn commit_filter(&mut self) -> Result<(), CommandError>;
        /// Cancel the active filter preview and restore original layer pixels.
        fn cancel_filter(&mut self) -> Result<(), CommandError>;
        /// Apply color inversion immediately to the selected layer.
        fn apply_invert_immediately(&mut self) -> Result<(), CommandError>;

        // --- View & Perspective Ruler ---
        #[idempotent]
        fn set_view_zoom(&mut self, zoom: f64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_view_zoom_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_view_pan(&mut self, pan_x: f64, pan_y: f64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_view_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError>;
        fn reset_view(&mut self) -> Result<(), CommandError>;
        fn toggle_pixel_grid(&mut self) -> Result<(), CommandError>;
        fn toggle_black_white_preview(&mut self) -> Result<(), CommandError>;
        fn toggle_mirror_preview(&mut self) -> Result<(), CommandError>;
        fn toggle_tile_preview(&mut self) -> Result<(), CommandError>;
        #[idempotent]
        fn set_perspective_mode(&mut self, mode: PerspectiveMode) -> Result<(), CommandError>;
        fn toggle_perspective_visible(&mut self) -> Result<(), CommandError>;
        #[idempotent]
        fn set_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError>;
        /// Preview perspective horizon height (`0.0..=1.0`) during continuous slider drag without pushing undo yet.
        #[idempotent]
        fn preview_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError>;
        /// Commit a perspective horizon drag transaction as a single lightweight undo entry when changed.
        fn commit_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError>;
        /// Move vanishing point `index` (1, 2, or 3) to `(x, y)`.
        #[idempotent]
        fn set_perspective_vp(&mut self, index: i64, x: f64, y: f64) -> Result<(), CommandError>;
        fn reset_perspective(&mut self) -> Result<(), CommandError>;
        /// Set canvas symmetry ruler mode (`Off`, `Vertical`, `Horizontal`, `Both`, `Radial`).
        #[idempotent]
        fn set_symmetry_mode(&mut self, mode: SymmetryMode) -> Result<(), CommandError>;
        /// Toggle visibility of the canvas symmetry guide overlay.
        fn toggle_symmetry_visible(&mut self) -> Result<(), CommandError>;
        /// Move the canvas symmetry center/axis to canvas coordinates `(x, y)`.
        #[idempotent]
        fn set_symmetry_axis(&mut self, x: f64, y: f64) -> Result<(), CommandError>;
        /// Set radial symmetry fold count (e.g. `2..=16`).
        #[idempotent]
        fn set_symmetry_radial_count(&mut self, count: i64) -> Result<(), CommandError>;
        /// Reset symmetry axis to canvas center and mode to defaults.
        fn reset_symmetry(&mut self) -> Result<(), CommandError>;

        // --- Color, Picker & Floating Palettes ---
        #[idempotent]
        fn set_primary_color_argb(&mut self, argb: i64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_primary_color_hsv(
            &mut self,
            h: f64,
            s: f64,
            v: f64,
            alpha: i64,
        ) -> Result<(), CommandError>;
        #[idempotent]
        fn set_primary_color_hex(&mut self, hex: String) -> Result<(), CommandError>;
        #[idempotent]
        fn set_secondary_color_argb(&mut self, argb: i64) -> Result<(), CommandError>;
        fn swap_primary_secondary_colors(&mut self) -> Result<(), CommandError>;
        /// Reset primary color to `#141416`, secondary color to `#FFFFFF`, and disable transparent brush mode.
        fn reset_default_colors(&mut self) -> Result<(), CommandError>;
        #[idempotent]
        fn set_color_picker_mode(&mut self, mode: ColorPickerMode) -> Result<(), CommandError>;
        /// Select one of the cel color line presets (`0` = red, `1` = blue, `2` = green).
        #[idempotent]
        fn select_cel_color_line(&mut self, preset_index: i64) -> Result<(), CommandError>;
        /// Create a new custom palette card, select it, persist, and reveal the floating palette window.
        fn create_palette_card(&mut self, name: String) -> Result<(), CommandError>;
        /// Rename an existing palette card and persist.
        fn rename_palette_card(
            &mut self,
            card_id: String,
            name: String,
        ) -> Result<(), CommandError>;
        /// Select an existing palette card as the active palette.
        #[idempotent]
        fn select_palette_card(&mut self, card_id: String) -> Result<(), CommandError>;
        /// Change which sets are visible without changing the flat palette order.
        #[idempotent]
        fn select_palette_category(
            &mut self,
            card_id: String,
            category_id: String,
        ) -> Result<(), CommandError>;
        /// An empty swatch ID closes the editor without saving.
        #[idempotent]
        fn edit_palette_swatch(
            &mut self,
            card_id: String,
            swatch_id: String,
        ) -> Result<(), CommandError>;
        fn set_palette_swatch_group(
            &mut self,
            card_id: String,
            swatch_id: String,
            category: String,
            group: String,
            tone: String,
        ) -> Result<(), CommandError>;
        /// Select an existing palette card and reveal the floating palette utility window.
        #[idempotent]
        fn open_palette_card(&mut self, card_id: String) -> Result<(), CommandError>;
        /// Append the current primary color into a palette card (or active palette if `card_id` is empty).
        fn add_primary_color_to_palette(&mut self, card_id: String) -> Result<(), CommandError>;
        /// Append an arbitrary ARGB color into a palette card (or active palette if `card_id` is empty).
        fn add_color_to_palette(&mut self, card_id: String, argb: i64) -> Result<(), CommandError>;
        /// Remove the swatch at `index` from a palette card (or active palette if `card_id` is empty).
        fn remove_color_from_palette(
            &mut self,
            card_id: String,
            index: i64,
        ) -> Result<(), CommandError>;
        /// Set desired color count (2–32) for custom canvas palette extraction.
        #[idempotent]
        fn set_palette_extract_count(&mut self, color_count: i64) -> Result<(), CommandError>;
        /// Extract 2–32 dominant colors from the active canvas into a floating palette card.
        fn extract_palette_from_canvas(&mut self, color_count: i64) -> Result<(), CommandError>;
        /// Generate a gradient swatch card from the current primary color.
        fn generate_gradient_palette(&mut self) -> Result<(), CommandError>;
        /// Import a `.gpl` / `.ase` / `.aseprite` / `.json` palette file.
        fn import_palette_file(&mut self, path: String) -> Result<(), CommandError>;
        /// Export a floating palette card to `.gpl` / `.ase` / `.aseprite` / `.json`.
        fn export_palette_file(
            &mut self,
            card_id: String,
            format: PaletteExportFormat,
            path: String,
        ) -> Result<(), CommandError>;
        fn remove_palette_card(&mut self, card_id: String) -> Result<(), CommandError>;
        #[idempotent]
        fn move_palette_card(
            &mut self,
            card_id: String,
            x: f64,
            y: f64,
        ) -> Result<(), CommandError>;

        // --- Manga Horizontal / Vertical Text Tool ---
        #[idempotent]
        fn update_text_tool(&mut self, draft: TextToolState) -> Result<(), CommandError>;
        /// Set manga text content and font family.
        #[idempotent]
        fn set_text_tool_content(
            &mut self,
            text: String,
            font_family: String,
        ) -> Result<(), CommandError>;
        /// Set manga text layout, orientation, antialias and stroke parameters.
        #[idempotent]
        fn set_text_tool_style(
            &mut self,
            font_size: f64,
            line_height: f64,
            letter_spacing: f64,
            align: TextAlign,
            orientation: TextOrientation,
            antialias: bool,
            stroke_enabled: bool,
            stroke_color_argb: i64,
            stroke_width: f64,
        ) -> Result<(), CommandError>;
        /// Preview manga text style parameters during continuous slider drag without pushing duplicate local undo entries.
        #[idempotent]
        fn preview_text_tool_style(
            &mut self,
            font_size: f64,
            line_height: f64,
            letter_spacing: f64,
            align: TextAlign,
            orientation: TextOrientation,
            antialias: bool,
            stroke_enabled: bool,
            stroke_color_argb: i64,
            stroke_width: f64,
        ) -> Result<(), CommandError>;
        /// Commit a text tool style drag transaction as a single local undo entry when changed.
        fn commit_text_tool_style(
            &mut self,
            font_size: f64,
            line_height: f64,
            letter_spacing: f64,
            align: TextAlign,
            orientation: TextOrientation,
            antialias: bool,
            stroke_enabled: bool,
            stroke_color_argb: i64,
            stroke_width: f64,
        ) -> Result<(), CommandError>;
        /// Set active text tool font family.
        #[idempotent]
        fn set_text_tool_font(&mut self, font_family: String) -> Result<(), CommandError>;
        /// Set active text tool bold, italic, underline, and strikethrough decorations.
        #[idempotent]
        fn set_text_tool_decorations(
            &mut self,
            bold: bool,
            italic: bool,
            underline: bool,
            strikethrough: bool,
        ) -> Result<(), CommandError>;
        /// Set active text tool rotation angle in degrees.
        #[idempotent]
        fn set_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError>;
        /// Preview active text tool rotation angle during continuous slider drag without pushing duplicate local undo entries.
        #[idempotent]
        fn preview_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError>;
        /// Commit an active text tool rotation drag transaction as a single local undo entry when changed.
        fn commit_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError>;
        /// Set active text tool color (synced with primary color) as ARGB.
        #[idempotent]
        fn set_text_tool_color(&mut self, argb: i64) -> Result<(), CommandError>;
        /// Toggle active text session between point text and area text box mode.
        fn toggle_text_box_mode(&mut self) -> Result<(), CommandError>;
        /// Create a new editable text layer or update the currently edited text layer.
        fn create_or_update_text_layer(&mut self) -> Result<(), CommandError>;
        /// Commit the active live text preview session onto the canvas (cancels silently if empty).
        fn commit_text_session(&mut self) -> Result<(), CommandError>;
        /// Cancel the active live text preview session and restore the original layer pixels.
        fn cancel_text_session(&mut self) -> Result<(), CommandError>;
        /// Load an existing text layer into the text tool for re-editing.
        fn edit_text_layer(&mut self, layer_id: String) -> Result<(), CommandError>;

        // --- Floating Reference Image Cards ---
        /// Snapshot the current composite canvas into a new floating reference card.
        fn add_reference_from_canvas(&mut self) -> Result<(), CommandError>;
        /// Import a local image file as a floating reference card.
        fn import_reference_image(&mut self, path: String) -> Result<(), CommandError>;
        /// Select the active reference image card (and reveal the floating reference window).
        #[idempotent]
        fn select_reference_card(&mut self, card_id: String) -> Result<(), CommandError>;
        /// Multiply a reference card's zoom by `factor` (clamped to `0.35..=8.0`).
        #[idempotent]
        fn zoom_reference_card(&mut self, card_id: String, factor: f64)
        -> Result<(), CommandError>;
        /// Reset a reference card's viewport transform (`zoom = 1.0, pan_x = 0.0, pan_y = 0.0`).
        #[idempotent]
        fn reset_reference_card_view(&mut self, card_id: String) -> Result<(), CommandError>;
        /// Move, resize, zoom or pan a floating reference card.
        #[idempotent]
        fn update_reference_card(
            &mut self,
            card_id: String,
            pos_x: f64,
            pos_y: f64,
            width: f64,
            height: f64,
            zoom: f64,
            pan_x: f64,
            pan_y: f64,
        ) -> Result<(), CommandError>;
        fn close_reference_card(&mut self, card_id: String) -> Result<(), CommandError>;
        /// Preview-sample a pixel color from a floating reference card at normalized `(u, v)` in `0..=1`
        /// without recording it in recent colors.
        #[idempotent]
        fn eyedrop_reference_preview(
            &mut self,
            card_id: String,
            u: f64,
            v: f64,
        ) -> Result<(), CommandError>;
        /// Sample a pixel color from a floating reference card at normalized `(u, v)` in `0..=1`,
        /// committing it to the primary color and recent colors.
        fn eyedrop_reference_card(
            &mut self,
            card_id: String,
            u: f64,
            v: f64,
        ) -> Result<(), CommandError>;

        // --- Minecraft Bedrock 3D Reference Model & Offline Bake ---
        fn select_bedrock_model(&mut self, kind: BedrockModelKind) -> Result<(), CommandError>;
        fn import_bedrock_model_json(&mut self, path: String) -> Result<(), CommandError>;
        fn select_bedrock_animation(&mut self, animation_name: String) -> Result<(), CommandError>;
        #[idempotent]
        fn set_bedrock_playback(
            &mut self,
            playing: bool,
            time_sec: f64,
        ) -> Result<(), CommandError>;
        fn step_bedrock_animation(&mut self, delta_sec: f64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_bedrock_camera(
            &mut self,
            yaw_deg: f64,
            pitch_deg: f64,
            zoom: f64,
        ) -> Result<(), CommandError>;
        #[idempotent]
        fn set_bedrock_view_mode(&mut self, mode: BedrockViewMode) -> Result<(), CommandError>;
        #[idempotent]
        fn update_bedrock_bake_options(
            &mut self,
            bake: BedrockBakeState,
        ) -> Result<(), CommandError>;
        /// Set scalar Bedrock 3D offline bake options (preset, 24h time, clouds/sky/ground/transparent, brightness/contrast, resolution).
        #[idempotent]
        fn set_bedrock_bake_params(
            &mut self,
            preset: BakePreset,
            time_hours: f64,
            animate_time: bool,
            show_clouds: bool,
            show_sky: bool,
            show_ground: bool,
            transparent_bg: bool,
            brightness: f64,
            contrast: f64,
            resolution: BakeResolution,
            custom_width: i64,
            custom_height: i64,
        ) -> Result<(), CommandError>;
        /// Render an offline bake preview using `BedrockRenderer::bake_render`.
        fn render_bedrock_bake_preview(&mut self) -> Result<(), CommandError>;
        /// Bake at configured resolution (up to 8192px) and export PNG to disk.
        fn export_bedrock_bake_png(&mut self, output_path: String) -> Result<(), CommandError>;
        /// Apply a one-click photography atmosphere preset and refresh the progressive bake preview.
        #[idempotent]
        fn apply_bedrock_bake_atmosphere(
            &mut self,
            atmosphere: BakeAtmosphere,
        ) -> Result<(), CommandError>;
        /// Set physical studio parameters (ground material, quality, sun azimuth, clouds, atmosphere, surface PBR, bevel, bloom, lens FOV & DOF).
        #[idempotent]
        fn set_bedrock_bake_studio_params(
            &mut self,
            ground_material: BakeGroundMaterial,
            quality: BakeQuality,
            sun_azimuth_deg: f64,
            cloud_coverage: f64,
            atmosphere_density: f64,
            surface_roughness: f64,
            surface_clearcoat: f64,
            surface_metallic: f64,
            edge_bevel: f64,
            bloom_strength: f64,
            fov_deg: f64,
            dof_aperture: f64,
        ) -> Result<(), CommandError>;

        // --- 3D Art Text Generator (Cube 3D Text) ---
        fn cube3d_add_object(&mut self, content: String) -> Result<(), CommandError>;
        fn cube3d_remove_object(&mut self, object_id: String) -> Result<(), CommandError>;
        #[idempotent]
        fn cube3d_select_object(&mut self, object_id: String) -> Result<(), CommandError>;
        #[idempotent]
        fn cube3d_update_object(&mut self, object: CubeTextObjectState)
        -> Result<(), CommandError>;
        #[idempotent]
        fn cube3d_update_material_face(
            &mut self,
            object_id: String,
            face: CubeMaterialFace,
            slot: CubeMaterialSlotState,
        ) -> Result<(), CommandError>;
        /// Set active Cube 3D text object's text content and font id.
        #[idempotent]
        fn cube3d_set_active_text_font(
            &mut self,
            content: String,
            font_id: String,
        ) -> Result<(), CommandError>;
        /// Set active Cube 3D text object's size, depth, outline, spacing and highlight overlay.
        #[idempotent]
        fn cube3d_set_active_geometry(
            &mut self,
            size: f64,
            depth: f64,
            outline_width: f64,
            letter_spacing: f64,
            spacing_width: f64,
            overlay: CubeOverlayKind,
        ) -> Result<(), CommandError>;
        /// Set active Cube 3D text object's 3D position and rotation (degrees).
        #[idempotent]
        fn cube3d_set_active_transform(
            &mut self,
            x: f64,
            y: f64,
            z: f64,
            rot_x: f64,
            rot_y: f64,
            rot_z: f64,
        ) -> Result<(), CommandError>;
        /// Select which of the 7 material faces is currently being edited in the UI.
        #[idempotent]
        fn cube3d_select_material_face(
            &mut self,
            face: CubeMaterialFace,
        ) -> Result<(), CommandError>;
        /// Update the active material face's fill mode, color, gradient stops, texture repeat & offset.
        #[idempotent]
        fn cube3d_set_active_face_material(
            &mut self,
            face: CubeMaterialFace,
            mode: CubeMaterialMode,
            color_hex: String,
            gradient_start_hex: String,
            gradient_end_hex: String,
            repeat: f64,
            offset: f64,
        ) -> Result<(), CommandError>;
        /// Update the active material face's full 4-axis texture UV repeat & offset.
        #[idempotent]
        fn cube3d_set_active_face_texture_uv(
            &mut self,
            repeat_x: f64,
            repeat_y: f64,
            offset_x: f64,
            offset_y: f64,
        ) -> Result<(), CommandError>;
        fn cube3d_apply_material_preset(&mut self, preset_name: String)
        -> Result<(), CommandError>;
        #[idempotent]
        fn cube3d_set_camera(
            &mut self,
            yaw_deg: f64,
            pitch_deg: f64,
            zoom: f64,
        ) -> Result<(), CommandError>;
        #[idempotent]
        fn cube3d_set_export_flags(
            &mut self,
            transparent_bg: bool,
            ssaa_2x: bool,
            trim_transparent: bool,
        ) -> Result<(), CommandError>;
        /// Convert a `.ttf`/`.otf` font file into Cube 3D Text font JSON and select it.
        fn cube3d_convert_ttf_font(&mut self, path: String) -> Result<(), CommandError>;
        /// Re-render the Cube 3D Text preview image into `cube3d.preview_url`.
        fn cube3d_render_preview(&mut self) -> Result<(), CommandError>;
        /// Rasterize the Cube 3D Text scene and insert it as a new layer on the active canvas.
        fn cube3d_insert_to_canvas_layer(&mut self) -> Result<(), CommandError>;
        /// Export Cube 3D Text as PNG, GLB, glTF, OBJ, or STL.
        fn cube3d_export_file(
            &mut self,
            format: CubeExportFormat,
            output_path: String,
        ) -> Result<(), CommandError>;
        fn cube3d_export_workspace_json(&mut self, output_path: String)
        -> Result<(), CommandError>;
        fn cube3d_import_workspace_json(&mut self, input_path: String) -> Result<(), CommandError>;
        fn cube3d_export_material_json(&mut self, output_path: String) -> Result<(), CommandError>;
        fn cube3d_import_material_json(&mut self, input_path: String) -> Result<(), CommandError>;

        // --- File I/O, Project Management & Autosave ---
        /// Save active document as `.rin` v9 (to current path or autosave dir).
        fn save_project(&mut self) -> Result<(), CommandError>;
        /// Save unsaved canvas(es) targeted by the configured `exit_confirm_mode` before closing/quitting.
        fn save_before_exit(&mut self) -> Result<(), CommandError>;
        /// Save active document as `.rin` v9 to a specific path.
        fn save_project_as(&mut self, path: String) -> Result<(), CommandError>;
        /// Open `.rin`, `.psd`, `.sai2`, PNG/JPG/BMP/GIF/WebP, or SVG file.
        fn open_file(&mut self, path: String) -> Result<(), CommandError>;
        /// Handle one or more files dropped onto the application window.
        fn drop_files(&mut self, paths: Vec<String>) -> Result<(), CommandError>;
        /// Confirm SVG rasterization longest-edge size and import pending SVG.
        fn confirm_svg_raster_import(&mut self, raster_size_px: i64) -> Result<(), CommandError>;
        /// Update export dialog options.
        #[idempotent]
        fn update_export_options(&mut self, options: ExportDialogState)
        -> Result<(), CommandError>;
        /// Set scalar artwork export options (bitmap/vector mode, format, scale, resample, WebP quality/lossless, edge softening 0–9, SVG colors & simplify ε).
        #[idempotent]
        fn set_export_params(
            &mut self,
            mode: ExportModeKind,
            bitmap_format: BitmapExportFormat,
            scale: f64,
            resample: ResampleMode,
            webp_lossless: bool,
            webp_quality: i64,
            edge_softening_enabled: bool,
            edge_softening_level: i64,
            vector_max_colors: i64,
            vector_simplify_epsilon: f64,
        ) -> Result<(), CommandError>;
        /// Export artwork as PNG, WebP (lossy/lossless + 0–9 softening), or vectorized SVG.
        fn export_artwork(&mut self, output_path: String) -> Result<(), CommandError>;
        /// Export artwork directly into the device photo library (iOS / Android).
        fn export_artwork_to_photos(&mut self) -> Result<(), CommandError>;
        /// Export active document as multi-layer `.psd` (8BPS).
        fn export_psd(&mut self, output_path: String) -> Result<(), CommandError>;
        /// Export active document as `.sai2`.
        fn export_sai2(&mut self, output_path: String) -> Result<(), CommandError>;
        /// Trigger an immediate `.rin` autosave and threshold cleanup check.
        fn trigger_autosave(&mut self) -> Result<(), CommandError>;
        /// Reload recent projects and autosave project lists from disk.
        fn refresh_projects(&mut self) -> Result<(), CommandError>;
        /// Batch-delete selected autosave `.rin` project files.
        fn delete_autosave_projects(&mut self, paths: Vec<String>) -> Result<(), CommandError>;
        /// Run autosave storage cleanup using the configured MB threshold.
        fn cleanup_autosaves(&mut self) -> Result<(), CommandError>;
        /// Reveal a recent or autosave project file in the OS file manager.
        fn reveal_project(&mut self, path_or_id: String) -> Result<(), CommandError>;

        // --- Preferences (v45) ---
        #[idempotent]
        fn set_preferences_tab(&mut self, tab: PreferencesTab) -> Result<(), CommandError>;
        #[idempotent]
        fn set_preferences_search_query(&mut self, query: String) -> Result<(), CommandError>;
        #[idempotent]
        fn reveal_preference_item(&mut self, item_id: String) -> Result<(), CommandError>;
        #[idempotent]
        fn set_locale(&mut self, locale: AppLocale) -> Result<(), CommandError>;
        #[idempotent]
        fn set_theme_mode(&mut self, theme: AppThemeMode) -> Result<(), CommandError>;
        #[idempotent]
        fn set_use_system_dynamic_color(&mut self, enabled: bool) -> Result<(), CommandError>;
        #[idempotent]
        fn set_dark_theme_tone(&mut self, tone: DarkThemeTone) -> Result<(), CommandError>;
        #[idempotent]
        fn set_dark_brightness(&mut self, brightness: f64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_canvas_filter_mode(&mut self, mode: CanvasFilterMode) -> Result<(), CommandError>;
        #[idempotent]
        fn set_exit_confirm_mode(&mut self, mode: ExitConfirmMode) -> Result<(), CommandError>;
        #[idempotent]
        fn set_show_tooltips(&mut self, enabled: bool) -> Result<(), CommandError>;
        #[idempotent]
        fn set_history_limit(&mut self, limit: i64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_history_limit_track_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_autosave_cleanup_threshold(&mut self, threshold_mb: i64)
        -> Result<(), CommandError>;
        #[idempotent]
        fn set_autosave_cleanup_threshold_track_pos(
            &mut self,
            pos: f64,
        ) -> Result<(), CommandError>;
        #[idempotent]
        fn set_default_new_canvas(
            &mut self,
            width: i64,
            height: i64,
            bg_argb: i64,
        ) -> Result<(), CommandError>;
        #[idempotent]
        fn set_default_new_width_track_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        #[idempotent]
        fn set_default_new_height_track_pos(&mut self, pos: f64) -> Result<(), CommandError>;
        fn clear_stylus_diagnostics(&mut self) -> Result<(), CommandError>;
        /// Append a non-empty stylus diagnostic event entry (capped at 64 entries with length truncation).
        fn append_stylus_diagnostic(&mut self, entry: String) -> Result<(), CommandError>;
        /// Copy a plain-text rendering diagnostics summary to the system clipboard.
        fn copy_render_diagnostics(&mut self) -> Result<(), CommandError>;
        /// Change the active minimum capture level of `bern::logs`.
        #[idempotent]
        fn set_runtime_log_level(&mut self, level: RuntimeLogLevel) -> Result<(), CommandError>;
        /// Clear the in-memory `bern::logs` ring buffer.
        fn clear_runtime_logs(&mut self) -> Result<(), CommandError>;
        /// Copy filtered runtime logs as UTC timestamped plain text to the system clipboard.
        fn copy_runtime_logs(
            &mut self,
            level: RuntimeLogLevel,
            keyword: String,
            limit: i64,
        ) -> Result<(), CommandError>;
        /// Copy a single formatted runtime log line to the system clipboard.
        fn copy_runtime_log_line(&mut self, line: String) -> Result<(), CommandError>;
        /// Export filtered runtime logs as UTF-8 plain text to a file/SAF/download target.
        fn export_runtime_logs(
            &mut self,
            path: String,
            level: RuntimeLogLevel,
            keyword: String,
            limit: i64,
        ) -> Result<(), CommandError>;
        /// Copy the localized external AI handoff prompt pointing to this build's `SKILL.md`.
        fn copy_external_ai_prompt(&mut self) -> Result<(), CommandError>;
        fn reset_preferences_to_default(&mut self) -> Result<(), CommandError>;
        /// Close the Preferences dialog and roll back all changes made since it was opened.
        fn cancel_preferences(&mut self) -> Result<(), CommandError>;

        // --- Track B: Canvas Tool & Atomic Edit CLI Commands ---
        /// Execute a bucket flood-fill directly at canvas pixel `(x, y)` with explicit parameters.
        fn canvas_bucket_fill(
            &mut self,
            x: i64,
            y: i64,
            tolerance: i64,
            fill_gap: i64,
            antialias_level: i64,
            sample_all_layers: bool,
            contiguous: bool,
            swallow_color_line: bool,
        ) -> Result<(), CommandError>;
        /// Execute a magic wand selection at canvas pixel `(x, y)`.
        fn canvas_magic_wand(
            &mut self,
            x: i64,
            y: i64,
            tolerance: i64,
            additive: bool,
        ) -> Result<(), CommandError>;
        /// Sample the composite canvas pixel color at `(x, y)` into the primary color.
        fn canvas_eyedropper(&mut self, x: i64, y: i64) -> Result<(), CommandError>;
        /// Create a rectangular or elliptical selection from `(x1, y1)` to `(x2, y2)`.
        fn canvas_select_rect(
            &mut self,
            x1: f64,
            y1: f64,
            x2: f64,
            y2: f64,
            ellipse: bool,
            additive: bool,
        ) -> Result<(), CommandError>;
        /// Fill regions enclosed or crossed by a path in canvas coordinates.
        fn canvas_enclose_fill(&mut self, points_json: String) -> Result<(), CommandError>;
        /// Create a polygon lasso selection from a JSON array of `[x, y]` points.
        fn canvas_select_polygon(
            &mut self,
            points_json: String,
            additive: bool,
        ) -> Result<(), CommandError>;
        /// Draw a geometric shape directly onto the active layer.
        fn canvas_draw_shape(
            &mut self,
            variant: ShapeVariant,
            filled: bool,
            x1: f64,
            y1: f64,
            x2: f64,
            y2: f64,
            stroke_width: f64,
            shift_constrained: bool,
        ) -> Result<(), CommandError>;
        /// Replay a recorded pointer stroke (`points_json` of `[x, y, pressure]` points) onto the active layer.
        fn canvas_replay_stroke(
            &mut self,
            tool: CanvasTool,
            points_json: String,
            brush_size: f64,
            opacity: f64,
            erase: bool,
        ) -> Result<(), CommandError>;
        /// Select a layer relative to the active layer (`"up"`, `"down"`, `"top"`, `"bottom"`).
        fn select_relative_layer(&mut self, direction: String) -> Result<(), CommandError>;
        /// Select the first layer matching `name`.
        fn select_layer_by_name(&mut self, name: String) -> Result<(), CommandError>;
        /// Apply a layer filter directly with explicit parameters without entering an interactive preview session.
        fn apply_filter_direct(
            &mut self,
            kind: FilterKind,
            p1: f64,
            p2: f64,
            p3: f64,
            int_param: i64,
        ) -> Result<(), CommandError>;
        /// Apply a free transform directly to the active layer without entering an interactive transform session.
        fn apply_free_transform_direct(
            &mut self,
            translate_x: f64,
            translate_y: f64,
            scale_x: f64,
            scale_y: f64,
            rotation_deg: f64,
        ) -> Result<(), CommandError>;

        // --- Photoshop-Style Actions, Recording, Playback, Scripting & Batch ---
        /// Reveal and focus the Actions panel (increments `actions.panel_open_revision`).
        fn open_actions_panel(&mut self) -> Result<(), CommandError>;
        /// Select an action set by id.
        #[idempotent]
        fn select_action_set(&mut self, set_id: String) -> Result<(), CommandError>;
        /// Select an action by id.
        #[idempotent]
        fn select_action(&mut self, action_id: String) -> Result<(), CommandError>;
        /// Select a specific step inside an action.
        #[idempotent]
        fn select_action_step(
            &mut self,
            action_id: String,
            step_id: String,
        ) -> Result<(), CommandError>;
        /// Expand or collapse an action set in the Actions tree.
        fn toggle_action_set_expanded(&mut self, set_id: String) -> Result<(), CommandError>;
        /// Expand or collapse an action in the Actions tree.
        fn toggle_action_expanded(&mut self, action_id: String) -> Result<(), CommandError>;
        /// Expand or collapse a step's parameter details in the Actions tree.
        fn toggle_action_step_expanded(
            &mut self,
            action_id: String,
            step_id: String,
        ) -> Result<(), CommandError>;
        /// Create a new action set.
        fn create_action_set(&mut self, name: String) -> Result<(), CommandError>;
        /// Rename an existing action set.
        fn rename_action_set(&mut self, set_id: String, name: String) -> Result<(), CommandError>;
        /// Delete an action set and all of its actions.
        fn delete_action_set(&mut self, set_id: String) -> Result<(), CommandError>;
        /// Duplicate an action set with all of its actions and steps.
        fn duplicate_action_set(&mut self, set_id: String) -> Result<(), CommandError>;
        /// Create a new action inside `set_id` and optionally begin recording immediately.
        fn create_action(
            &mut self,
            set_id: String,
            name: String,
            shortcut: String,
            color: ActionLabelColor,
            start_recording: bool,
        ) -> Result<(), CommandError>;
        /// Update an action's name, function-key shortcut, and label color.
        fn update_action_options(
            &mut self,
            action_id: String,
            name: String,
            shortcut: String,
            color: ActionLabelColor,
        ) -> Result<(), CommandError>;
        /// Delete an action by id.
        fn delete_action(&mut self, action_id: String) -> Result<(), CommandError>;
        /// Duplicate an action and all of its steps.
        fn duplicate_action(&mut self, action_id: String) -> Result<(), CommandError>;
        /// Toggle whether an action is enabled (cascades to its steps).
        fn toggle_action_enabled(&mut self, action_id: String) -> Result<(), CommandError>;
        /// Toggle modal dialog control for all dialog-capable steps in an action.
        fn toggle_action_modal_control(&mut self, action_id: String) -> Result<(), CommandError>;
        /// Toggle whether an individual action step is enabled.
        fn toggle_action_step_enabled(
            &mut self,
            action_id: String,
            step_id: String,
        ) -> Result<(), CommandError>;
        /// Toggle modal dialog pause for an individual action step.
        fn toggle_action_step_modal_control(
            &mut self,
            action_id: String,
            step_id: String,
        ) -> Result<(), CommandError>;
        /// Delete a step from an action.
        fn delete_action_step(
            &mut self,
            action_id: String,
            step_id: String,
        ) -> Result<(), CommandError>;
        /// Duplicate a step inside an action.
        fn duplicate_action_step(
            &mut self,
            action_id: String,
            step_id: String,
        ) -> Result<(), CommandError>;
        /// Reorder a step within an action from `from_index` to `to_index`.
        fn reorder_action_step(
            &mut self,
            action_id: String,
            from_index: i64,
            to_index: i64,
        ) -> Result<(), CommandError>;
        /// Begin recording subsequent commands (and strokes if enabled) into `action_id`.
        fn start_action_recording(&mut self, action_id: String) -> Result<(), CommandError>;
        /// Stop active action recording.
        fn stop_action_recording(&mut self) -> Result<(), CommandError>;
        /// Enable or disable recording canvas tool strokes during action recording.
        #[idempotent]
        fn set_allow_tool_recording(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Switch the Actions panel between list mode and Photoshop-style Button Mode.
        #[idempotent]
        fn set_actions_button_mode(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Configure action playback speed mode and per-step pause duration in seconds.
        #[idempotent]
        fn set_action_playback_options(
            &mut self,
            mode: ActionPlaybackMode,
            pause_seconds: f64,
        ) -> Result<(), CommandError>;
        /// Play an entire action from its first enabled step.
        fn play_action(&mut self, action_id: String) -> Result<(), CommandError>;
        /// Play an action starting from a specific step.
        fn play_action_from_step(
            &mut self,
            action_id: String,
            step_id: String,
        ) -> Result<(), CommandError>;
        /// Play the currently selected action (or from the currently selected step).
        fn play_selected_action(&mut self) -> Result<(), CommandError>;
        /// Stop an in-progress action playback.
        fn stop_action_playback(&mut self) -> Result<(), CommandError>;
        /// Resume action playback after a stop step prompt.
        fn continue_action_after_stop(&mut self) -> Result<(), CommandError>;
        /// Abort action playback at a stop step prompt.
        fn abort_action_at_stop(&mut self) -> Result<(), CommandError>;
        /// Insert a Photoshop-style Stop step into the active action.
        fn insert_action_stop(
            &mut self,
            message: String,
            allow_continue: bool,
        ) -> Result<(), CommandError>;
        /// Insert a menu/command item step into the active action.
        fn insert_action_menu_item(
            &mut self,
            command_id: String,
            label: String,
        ) -> Result<(), CommandError>;
        /// Insert an in-process JavaScript (`bern.cli`) script step into the active action.
        fn insert_action_script(&mut self, title: String, code: String)
        -> Result<(), CommandError>;
        /// Update message and allow-continue flag on an existing Stop step.
        fn update_action_step_stop(
            &mut self,
            action_id: String,
            step_id: String,
            message: String,
            allow_continue: bool,
        ) -> Result<(), CommandError>;
        /// Update title and JavaScript code on an existing Script step.
        fn update_action_step_script(
            &mut self,
            action_id: String,
            step_id: String,
            title: String,
            code: String,
        ) -> Result<(), CommandError>;
        /// Import a `.mra` or Photoshop `.atn` actions file from disk.
        fn import_actions_file(&mut self, path: String) -> Result<(), CommandError>;
        /// Export an action set to `.mra` (or `.atn` if supported) on disk.
        fn export_action_set(
            &mut self,
            set_id: String,
            output_path: String,
        ) -> Result<(), CommandError>;
        /// Reset built-in default actions.
        fn reset_default_actions(&mut self) -> Result<(), CommandError>;
        /// Remove all action sets and actions.
        fn clear_all_actions(&mut self) -> Result<(), CommandError>;
        /// Run a Photoshop-style batch action across a folder or all open documents.
        fn run_batch_action(
            &mut self,
            set_id: String,
            action_id: String,
            source_kind: BatchSourceKind,
            source_folder: String,
            include_subfolders: bool,
            dest_kind: BatchDestinationKind,
            dest_folder: String,
            export_format: BitmapExportFormat,
            file_prefix: String,
            file_suffix: String,
            stop_on_error: bool,
        ) -> Result<(), CommandError>;
        /// Cancel an in-progress batch action run.
        fn cancel_batch_action(&mut self) -> Result<(), CommandError>;

        // --- External Plugins Runtime & Declarative Plugin UI ---
        /// Rescan installed plugin directories and refresh plugin metadata & icons.
        fn refresh_plugins(&mut self) -> Result<(), CommandError>;
        /// Fetch the online plugin store catalog (with official China mirror fallback).
        fn refresh_plugin_store(&mut self) -> Result<(), CommandError>;
        /// Download and install (or update) a `.msr` plugin from the online plugin store.
        fn install_store_plugin(&mut self, plugin_id: String) -> Result<(), CommandError>;
        /// Enable or disable an external plugin by id (persists to `plugins_state.json`).
        #[idempotent]
        fn set_plugin_enabled(
            &mut self,
            plugin_id: String,
            enabled: bool,
        ) -> Result<(), CommandError>;
        /// Install a third-party external plugin from a `.msr`/`.zip`/`.mrplugin` archive or a directory containing `pack.json`/`plugin.json`.
        fn install_plugin_from_path(&mut self, path: String) -> Result<(), CommandError>;
        /// Uninstall a user-installed external plugin by id (bundled plugins cannot be uninstalled).
        fn uninstall_plugin(&mut self, plugin_id: String) -> Result<(), CommandError>;
        /// Open the dedicated plugin detail window for an installed or store plugin and fetch its README/media.
        fn open_plugin_detail(&mut self, plugin_id: String) -> Result<(), CommandError>;
        /// Reload the currently open plugin detail README and media assets.
        fn refresh_plugin_detail(&mut self) -> Result<(), CommandError>;
        /// Select a screenshot or GIF preview in the plugin detail media gallery.
        #[idempotent]
        fn select_plugin_detail_media(&mut self, index: i64) -> Result<(), CommandError>;
        /// Pause or resume animated GIF playback in the plugin detail window.
        fn toggle_plugin_detail_gif_playing(&mut self) -> Result<(), CommandError>;
        /// Advance animated GIF timers inside the plugin detail window by `dt_ms` milliseconds.
        #[idempotent]
        fn plugin_detail_tick_gif(&mut self, dt_ms: i64) -> Result<(), CommandError>;
        /// Open an `https://` URL (such as a plugin's GitHub repository or link) in the system browser.
        fn open_external_url(&mut self, url: String) -> Result<(), CommandError>;
        /// Package and upload (or export) a MisaRin2 or external `.kpp`/`.bundle` brush pack to a plugin repository, upload endpoint, or output directory.
        #[allow(clippy::too_many_arguments)]
        fn upload_brush_to_plugin_repo(
            &mut self,
            id: String,
            name: String,
            author: String,
            version: String,
            description: String,
            source_path: String,
            use_selected_brush: bool,
            repo_or_output_dir: String,
        ) -> Result<(), CommandError>;
        /// Package and upload (or export) a MisaRin2 active palette or external `.json`/`.gpl`/`.ase` color palette pack to a plugin repository, upload endpoint, or output directory.
        #[allow(clippy::too_many_arguments)]
        fn upload_palette_to_plugin_repo(
            &mut self,
            id: String,
            name: String,
            author: String,
            version: String,
            description: String,
            source_path: String,
            use_active_palette: bool,
            repo_or_output_dir: String,
        ) -> Result<(), CommandError>;
        /// Invoke a plugin menu action inside that plugin's isolated JS runtime (`onMenuAction`).
        fn invoke_plugin_menu(
            &mut self,
            plugin_id: String,
            action_id: String,
            payload_json: String,
        ) -> Result<(), CommandError>;

        /// Open or replace a canvas-embedded floating card owned by an external plugin.
        #[allow(clippy::too_many_arguments)]
        fn plugin_open_floating_card(
            &mut self,
            plugin_id: String,
            card_id: String,
            title: String,
            subtitle: String,
            width: f64,
            height: f64,
            viewport_id: String,
            show_zoom_slider: bool,
            zoom: f64,
            zoom_min: f64,
            zoom_max: f64,
            show_six_view_labels: bool,
            actions_json: String,
        ) -> Result<(), CommandError>;
        /// Update mutable display properties of an open floating card.
        #[idempotent]
        fn plugin_update_floating_card(
            &mut self,
            card_id: String,
            title: String,
            subtitle: String,
            zoom: f64,
            show_six_view_labels: bool,
            actions_json: String,
        ) -> Result<(), CommandError>;
        /// Close a floating card and release its associated 3D viewport resources.
        fn plugin_close_floating_card(&mut self, card_id: String) -> Result<(), CommandError>;
        /// Raise a floating card to the top of the z-order stack.
        #[idempotent]
        fn plugin_focus_floating_card(&mut self, card_id: String) -> Result<(), CommandError>;
        /// Translate a floating card's canvas-stage position by `(dx, dy)` logical pixels.
        #[idempotent]
        fn plugin_move_floating_card(
            &mut self,
            card_id: String,
            dx: f64,
            dy: f64,
        ) -> Result<(), CommandError>;
        /// Set the zoom slider value on a floating card (and sync its bound 3D scene camera).
        #[idempotent]
        fn plugin_set_floating_card_zoom(
            &mut self,
            card_id: String,
            zoom: f64,
        ) -> Result<(), CommandError>;
        /// Dispatch a header button click on a floating card back to its owning plugin (`onCardAction`).
        fn plugin_card_action(
            &mut self,
            card_id: String,
            action_id: String,
        ) -> Result<(), CommandError>;

        /// Open a generic declarative plugin modal dialog (`DialogKind::PluginModal`).
        #[allow(clippy::too_many_arguments)]
        fn plugin_open_modal(
            &mut self,
            plugin_id: String,
            modal_id: String,
            title: String,
            description: String,
            viewport_id: String,
            fields_json: String,
            primary_action_id: String,
            primary_action_label: String,
        ) -> Result<(), CommandError>;
        /// Update a field value inside the active generic plugin modal.
        #[idempotent]
        fn plugin_modal_set_field(
            &mut self,
            field_id: String,
            value_text: String,
            value_num: f64,
            value_bool: bool,
        ) -> Result<(), CommandError>;
        /// Trigger a button/primary action inside the active generic plugin modal (`onModalAction`).
        fn plugin_modal_action(&mut self, action_id: String) -> Result<(), CommandError>;

        // --- Host 3D High-Performance Primitives (consumed by external plugins via `bern.cli`) ---
        /// Open a new multi-instance Bedrock 3D floating card (Steve / Alex / Cube / Custom JSON).
        fn host3d_open_bedrock_card(
            &mut self,
            model_kind: BedrockModelKind,
            import_json_path: String,
        ) -> Result<(), CommandError>;
        /// Force-refresh the active canvas skin texture onto a Bedrock 3D floating card.
        fn host3d_bedrock_card_refresh_texture(
            &mut self,
            card_id: String,
        ) -> Result<(), CommandError>;
        /// Reset a Bedrock 3D floating card's camera (yaw, pitch, zoom).
        fn host3d_bedrock_card_reset_camera(&mut self, card_id: String)
        -> Result<(), CommandError>;
        /// Toggle Single <-> SixView mode on a Bedrock 3D floating card.
        fn host3d_bedrock_card_toggle_six_view(
            &mut self,
            card_id: String,
        ) -> Result<(), CommandError>;
        /// Open the Bedrock pose/animation picker modal (`DialogKind::BedrockActions`) bound to `card_id`.
        fn host3d_bedrock_card_open_actions(&mut self, card_id: String)
        -> Result<(), CommandError>;
        /// Filter Bedrock animations by search query and category (`"all"` | `"static"` | `"dynamic"`).
        #[idempotent]
        fn host3d_bedrock_actions_set_filter(
            &mut self,
            search: String,
            category: String,
        ) -> Result<(), CommandError>;
        /// Select a Bedrock pose/animation in the actions modal (applies to preview and bound card).
        fn host3d_bedrock_actions_select(
            &mut self,
            animation_name: String,
        ) -> Result<(), CommandError>;
        /// Open the Bedrock offline bake modal (`DialogKind::BedrockBake`) synchronized from `card_id`.
        fn host3d_bedrock_card_open_bake(&mut self, card_id: String) -> Result<(), CommandError>;
        /// Step time-of-day (hours) or animation time during bake preview playback.
        fn host3d_bedrock_bake_step_time(&mut self, delta_sec: f64) -> Result<(), CommandError>;
        /// Asynchronously bake at configured resolution and insert the resulting image as a new layer on the active canvas.
        fn host3d_bedrock_bake_insert_to_canvas(&mut self) -> Result<(), CommandError>;
        /// Orbit any active 3D viewport (`bedrock:card:<id>`, `bedrock:actions`, `bedrock:bake`, `cube3d:preview`).
        #[idempotent]
        fn host3d_viewport_orbit(
            &mut self,
            viewport_id: String,
            dyaw_deg: f64,
            dpitch_deg: f64,
        ) -> Result<(), CommandError>;
        /// Pan any active 3D viewport camera in screen plane by normalized viewport fractions (`+x` right, `+y` down).
        #[idempotent]
        fn host3d_viewport_pan(
            &mut self,
            viewport_id: String,
            dx_norm: f64,
            dy_norm: f64,
        ) -> Result<(), CommandError>;
        /// Roll (rotate in-plane) any active 3D viewport camera clockwise by `droll_deg` degrees.
        #[idempotent]
        fn host3d_viewport_roll(
            &mut self,
            viewport_id: String,
            droll_deg: f64,
        ) -> Result<(), CommandError>;
        /// Zoom any active 3D viewport by multiplicative `factor`.
        #[idempotent]
        fn host3d_viewport_zoom(
            &mut self,
            viewport_id: String,
            factor: f64,
        ) -> Result<(), CommandError>;
        /// Reset camera transform of any active 3D viewport.
        fn host3d_viewport_reset(&mut self, viewport_id: String) -> Result<(), CommandError>;
        /// Open the Cube 3D Art Text generator modal (`DialogKind::Cube3dText`) and schedule its 3D viewport render.
        fn host3d_open_cube3d_modal(&mut self) -> Result<(), CommandError>;
        /// Set custom PNG/canvas output resolution for Cube 3D Art Text (clamped to `64..=4096`).
        #[idempotent]
        fn cube3d_set_output_size(&mut self, width: i64, height: i64) -> Result<(), CommandError>;
        /// Set perspective FOV in degrees for Cube 3D Art Text (`0.0` = orthographic, `1.0..=120.0` = perspective).
        #[idempotent]
        fn cube3d_set_fov(&mut self, fov_deg: f64) -> Result<(), CommandError>;
        /// Set preferred export format and update `suggested_export_name` extension accordingly.
        #[idempotent]
        fn cube3d_set_export_format(
            &mut self,
            format: CubeExportFormat,
        ) -> Result<(), CommandError>;
        /// Set custom image texture file path on the currently active Cube 3D material face and switch mode to `Texture`.
        fn cube3d_set_active_face_texture_path(&mut self, path: String)
        -> Result<(), CommandError>;

        // --- Anime Pose & Lighting 3D Reference Plugin Host Primitives ---
        /// Open a floating 3D preview card for the Anime Pose reference model.
        fn host3d_open_anime_pose_card(&mut self) -> Result<(), CommandError>;
        /// Open the Anime Pose & Lighting reference studio modal (`DialogKind::AnimePoseStudio`).
        fn host3d_open_anime_pose_studio(&mut self) -> Result<(), CommandError>;
        /// Open the Anime Pose studio modal synchronized from a floating card.
        fn host3d_anime_pose_card_open_studio(
            &mut self,
            card_id: String,
        ) -> Result<(), CommandError>;
        /// Cycle to the next built-in pose on an Anime Pose floating card.
        fn host3d_anime_pose_card_next_pose(&mut self, card_id: String)
        -> Result<(), CommandError>;
        /// Reset camera of an Anime Pose floating card.
        fn host3d_anime_pose_card_reset_camera(
            &mut self,
            card_id: String,
        ) -> Result<(), CommandError>;
        /// Switch to a built-in pose by ID from `AnimePoseState::poses`.
        fn host3d_anime_pose_set_pose(&mut self, pose_id: String) -> Result<(), CommandError>;
        /// Apply a built-in hand gesture preset to `"left"`, `"right"`, or `"both"` hands.
        #[idempotent]
        fn host3d_anime_pose_set_hand_preset(
            &mut self,
            side: String,
            preset_id: String,
        ) -> Result<(), CommandError>;
        /// Adjust articulated 5-finger curls, spread, and thumb opposition for `"left"`, `"right"`, or `"both"`.
        #[idempotent]
        fn host3d_anime_pose_set_hand_fingers(
            &mut self,
            side: String,
            thumb_curl: f64,
            index_curl: f64,
            middle_curl: f64,
            ring_curl: f64,
            pinky_curl: f64,
            spread: f64,
            thumb_oppose: f64,
        ) -> Result<(), CommandError>;
        /// Apply a built-in bust preset (`flat`, `petite`, `standard`, `full`, `voluptuous`, `exaggerated`).
        #[idempotent]
        fn host3d_anime_pose_set_bust_preset(
            &mut self,
            preset_id: String,
        ) -> Result<(), CommandError>;
        /// Adjust bust size (-1..2), gravity/support feel (0..1), and cleavage gather/spread (-1..1).
        #[idempotent]
        fn host3d_anime_pose_set_bust_params(
            &mut self,
            bust_size: f64,
            bust_gravity: f64,
            bust_cleavage: f64,
        ) -> Result<(), CommandError>;
        /// Adjust an extensible generic body morph slider by its morph id.
        #[idempotent]
        fn host3d_anime_pose_set_body_morph(
            &mut self,
            morph_id: String,
            value: f64,
        ) -> Result<(), CommandError>;
        /// Reset bust and all extensible body morphs back to default neutral values.
        #[idempotent]
        fn host3d_anime_pose_reset_body_shape(&mut self) -> Result<(), CommandError>;
        /// Switch camera to a built-in angle preset.
        fn host3d_anime_pose_set_camera_preset(
            &mut self,
            preset: AnimePoseCameraPreset,
        ) -> Result<(), CommandError>;
        /// Switch active lighting preset (`Sun`, `Studio`, `Backlight`, `TopDrama`, `Moonlight`, `NeonDual`).
        fn host3d_anime_pose_set_lighting_preset(
            &mut self,
            preset: AnimePoseLightingPreset,
        ) -> Result<(), CommandError>;
        /// Switch render mode (`Cel`, `Sketch`, `Sculpt`, `Notan`, `LineArt`).
        #[idempotent]
        fn host3d_anime_pose_set_render_mode(
            &mut self,
            mode: AnimePoseRenderMode,
        ) -> Result<(), CommandError>;
        /// Update stylized Notan & LineArt shading parameters.
        #[idempotent]
        fn host3d_anime_pose_set_stylized_params(
            &mut self,
            notan_threshold: f64,
            line_width: f64,
            line_threshold_deg: f64,
            line_shade: bool,
            toon_steps: i64,
        ) -> Result<(), CommandError>;
        /// Update lighting & camera parameters (including Sun time of day, azimuth/elevation, ambient, rim, FOV).
        #[idempotent]
        fn host3d_anime_pose_set_studio_params(
            &mut self,
            sun_time_hours: f64,
            sun_azimuth_offset_deg: f64,
            light_azimuth_deg: f64,
            light_elevation_deg: f64,
            follow_camera_light: bool,
            ambient_strength: f64,
            rim_strength: f64,
            cel_threshold: f64,
            fov_deg: f64,
        ) -> Result<(), CommandError>;
        /// Update anime view-correction, outline, guide lines and texture flags.
        #[idempotent]
        fn host3d_anime_pose_set_display_flags(
            &mut self,
            anime_correct_enabled: bool,
            anime_correct_strength: f64,
            show_outline: bool,
            outline_width: f64,
            show_face_guides: bool,
            show_body_guides: bool,
            show_texture: bool,
        ) -> Result<(), CommandError>;
        /// Update bake options (transparent background & output resolution preset).
        #[idempotent]
        fn host3d_anime_pose_set_bake_options(
            &mut self,
            transparent_bg: bool,
            resolution: AnimePoseBakeResolution,
        ) -> Result<(), CommandError>;
        /// Bake the current Anime Pose 3D view and insert it as a new layer on the active canvas.
        fn host3d_anime_pose_bake_insert_to_canvas(&mut self) -> Result<(), CommandError>;
        /// Export the baked Anime Pose 3D view to a PNG file path.
        fn host3d_anime_pose_export_png(&mut self, path: String) -> Result<(), CommandError>;
        /// Configure interactive viewport gizmo visibility, feet ground-pinning, and left/right symmetry.
        #[idempotent]
        fn host3d_anime_pose_set_gizmo_options(
            &mut self,
            show_gizmo: bool,
            pin_feet: bool,
            symmetry_mode: bool,
        ) -> Result<(), CommandError>;
        /// Toggle left-drag camera pan mode in the Anime Pose studio viewport.
        #[idempotent]
        fn host3d_anime_pose_set_camera_pan_mode(
            &mut self,
            enabled: bool,
        ) -> Result<(), CommandError>;
        /// Set in-plane camera roll angle in degrees (`-180..=180`, clockwise positive) in the Anime Pose studio.
        #[idempotent]
        fn host3d_anime_pose_set_camera_roll(&mut self, roll_deg: f64) -> Result<(), CommandError>;
        /// Select one of the 19 control bones (`0..19`, or `-1` to clear selection).
        fn host3d_anime_pose_select_bone(&mut self, bone_index: i64) -> Result<(), CommandError>;
        /// Set single anatomical Euler axis (`0=X, 1=Y, 2=Z`) in degrees on the currently selected bone.
        #[idempotent]
        fn host3d_anime_pose_set_selected_bone_axis(
            &mut self,
            axis: i64,
            deg: f64,
        ) -> Result<(), CommandError>;
        /// Adjust elbow/knee pole opening angle (`-120..=120` deg) for the currently selected limb while keeping wrist/ankle pinned.
        #[idempotent]
        fn host3d_anime_pose_set_selected_limb_pole(
            &mut self,
            pole_deg: f64,
        ) -> Result<(), CommandError>;
        /// Undo the last pose modification in the Anime Pose studio (64-step stack).
        fn host3d_anime_pose_undo(&mut self) -> Result<(), CommandError>;
        /// Redo the last undone pose modification in the Anime Pose studio.
        fn host3d_anime_pose_redo(&mut self) -> Result<(), CommandError>;
        /// Turn neck (30%) and head (70%) naturally toward the active studio camera.
        fn host3d_anime_pose_look_at_camera(&mut self) -> Result<(), CommandError>;
        /// Mirror-flip the entire pose horizontally (left <-> right).
        fn host3d_anime_pose_flip_horizontal(&mut self) -> Result<(), CommandError>;
        /// Copy one side's arm, leg, and hand pose onto the opposite side (`left_to_right`).
        fn host3d_anime_pose_mirror_side(
            &mut self,
            left_to_right: bool,
        ) -> Result<(), CommandError>;
        /// Reset a body region (`"all"`, `"selected"`, `"torso"`, `"left_arm"`, `"right_arm"`, `"legs"`).
        fn host3d_anime_pose_reset_part(&mut self, part: String) -> Result<(), CommandError>;
        /// Apply non-drifting contrapposto weight-shift S-curve macro (`-100..=100`).
        #[idempotent]
        fn host3d_anime_pose_set_macro_contrapposto(
            &mut self,
            val: f64,
        ) -> Result<(), CommandError>;
        /// Apply non-drifting torso arch / forward hunch macro (`-100..=100`).
        #[idempotent]
        fn host3d_anime_pose_set_macro_torso_arch(&mut self, val: f64) -> Result<(), CommandError>;
        /// Save the current custom pose into `<user_data_dir>/plugins/anime_pose/poses/custom_poses.json`.
        fn host3d_anime_pose_save_custom_pose(&mut self, name: String) -> Result<(), CommandError>;
        /// Apply a saved custom pose by its id.
        fn host3d_anime_pose_apply_custom_pose(&mut self, id: String) -> Result<(), CommandError>;
        /// Delete a saved custom pose by its id.
        fn host3d_anime_pose_delete_custom_pose(&mut self, id: String) -> Result<(), CommandError>;
        /// Download official Apache-2.0 MediaPipe `pose_landmarker_full.task` in the background.
        fn host3d_anime_pose_download_pose_model(&mut self) -> Result<(), CommandError>;
        /// Import an offline `pose_landmarker_*.task` (or `.task.gzip`) model file.
        fn host3d_anime_pose_import_pose_model(&mut self, path: String)
        -> Result<(), CommandError>;
        /// Detect and fit full-body (+ optional hands) 3D pose from a local reference image path.
        fn host3d_anime_pose_fit_photo_path(&mut self, path: String) -> Result<(), CommandError>;
        /// Detect and fit full-body (+ optional hands) 3D pose from the system/app clipboard image.
        fn host3d_anime_pose_fit_photo_clipboard(&mut self) -> Result<(), CommandError>;
        /// Update reference photo camera alignment and viewport onion-skin overlay options.
        #[idempotent]
        fn host3d_anime_pose_set_photo_options(
            &mut self,
            align_camera: bool,
            show_ref_overlay: bool,
            ref_overlay_opacity: f64,
        ) -> Result<(), CommandError>;
        /// Clear the active reference image overlay from the Anime Pose studio viewport.
        fn host3d_anime_pose_clear_ref_image(&mut self) -> Result<(), CommandError>;
        /// Synchronize the current studio full-body pose & body shape onto the active 3D layer's `BodyFigure`.
        fn host3d_anime_pose_apply_to_scene3d(&mut self) -> Result<(), CommandError>;

        // --- HandRef 3D Hands, Photo Pose & Garment Cloth Host Primitives ---
        /// Open the HandRef studio modal with no arguments (retaining current subject).
        fn host3d_open_handref_studio(&mut self) -> Result<(), CommandError>;
        /// Open an interactive HandRef floating card with no arguments (inheriting current subject).
        fn host3d_open_handref_card(&mut self) -> Result<(), CommandError>;
        /// Open the HandRef studio modal (`DialogKind::HandRefStudio`); optional `subject` (`""`, `"hands"`, `"upper"`, `"lower"`).
        fn host3d_handref_open_studio(&mut self, subject: String) -> Result<(), CommandError>;
        /// Open an independent interactive HandRef floating card inheriting current studio state (multi-instance).
        fn host3d_handref_open_card(&mut self, subject: String) -> Result<(), CommandError>;
        /// Select a torso joint (`0..17`, or `-1` to deselect) for fine-tuning sliders & gizmo arcs.
        #[idempotent]
        fn host3d_handref_select_torso_joint(
            &mut self,
            joint_index: i64,
        ) -> Result<(), CommandError>;
        /// Adjust a single torso articulation DOF angle (`index: 0..27`, `value_deg` in degrees).
        #[idempotent]
        fn host3d_handref_set_torso_dof(
            &mut self,
            index: i64,
            value_deg: f64,
        ) -> Result<(), CommandError>;
        /// Cycle shading mode (Skin -> Notan -> LineArt) inside a HandRef floating card.
        fn host3d_handref_card_cycle_shading(
            &mut self,
            card_id: String,
        ) -> Result<(), CommandError>;
        /// Sync a HandRef floating card snapshot back into the HandRef studio modal and open it.
        fn host3d_handref_card_open_studio(&mut self, card_id: String) -> Result<(), CommandError>;
        /// Bake a HandRef floating card view and insert it into the active canvas as a new layer.
        fn host3d_handref_card_bake_to_canvas(
            &mut self,
            card_id: String,
        ) -> Result<(), CommandError>;
        /// Switch active HandRef subject (`Hands`, `Upper`, `Lower`).
        fn host3d_handref_set_subject(
            &mut self,
            subject: HandRefSubject,
        ) -> Result<(), CommandError>;
        /// Switch interactive pointer tool (`Orbit`, `PullCloth`, `FineTuneJoints`).
        #[idempotent]
        fn host3d_handref_set_viewport_tool(
            &mut self,
            tool: HandRefViewportTool,
        ) -> Result<(), CommandError>;
        /// Apply a HandRef camera view preset (`front`, `back-34`, `back`, `palm`, `thumb`, `pinky`).
        #[idempotent]
        fn host3d_handref_set_camera_view_preset(
            &mut self,
            preset_id: String,
        ) -> Result<(), CommandError>;
        /// Adjust camera FOV with Hitchcock dolly compensation (8..100 deg).
        #[idempotent]
        fn host3d_handref_set_camera_fov(&mut self, fov_deg: f64) -> Result<(), CommandError>;
        /// Switch single vs dual hands display mode.
        #[idempotent]
        fn host3d_handref_set_hands_mode(
            &mut self,
            mode: HandRefHandsMode,
        ) -> Result<(), CommandError>;
        /// Switch which anatomical side is shown in single-hand mode.
        #[idempotent]
        fn host3d_handref_set_single_side(
            &mut self,
            side: HandRefHandSide,
        ) -> Result<(), CommandError>;
        /// Switch which hand side is edited by presets and the 23 DOF sliders.
        #[idempotent]
        fn host3d_handref_set_edit_side(
            &mut self,
            side: HandRefHandSide,
        ) -> Result<(), CommandError>;
        /// Switch hand geometry style (`Realistic`, `Doll`, `Planar`).
        #[idempotent]
        fn host3d_handref_set_hand_style(
            &mut self,
            style: HandRefHandStyle,
        ) -> Result<(), CommandError>;
        /// Adjust realistic hand boniness morph weight (`0.0..=1.0`).
        #[idempotent]
        fn host3d_handref_set_boniness(&mut self, boniness: f64) -> Result<(), CommandError>;
        /// Apply one of the 16 built-in hand gesture presets to the active edit hand.
        #[idempotent]
        fn host3d_handref_apply_hand_preset(
            &mut self,
            preset_id: String,
        ) -> Result<(), CommandError>;
        /// Adjust a single hand DOF angle (`index: 0..23`, `value_deg` in degrees).
        #[idempotent]
        fn host3d_handref_set_hand_dof(
            &mut self,
            index: i64,
            value_deg: f64,
        ) -> Result<(), CommandError>;
        /// Reset the active edit hand back to neutral relaxed pose and clear photo placement.
        #[idempotent]
        fn host3d_handref_reset_hand_pose(&mut self) -> Result<(), CommandError>;
        /// Mirror the active edit hand's 23 joint angles to the opposite hand.
        #[idempotent]
        fn host3d_handref_mirror_hand_pose(&mut self) -> Result<(), CommandError>;
        /// Rescan external photo-fitting model directory (`<user_data_dir>/plugins/handref/models`).
        fn host3d_handref_refresh_models(&mut self) -> Result<(), CommandError>;
        /// Download the open-source Apache-2.0 MediaPipe `hand_landmarker.task` model in background.
        fn host3d_handref_download_task_model(&mut self) -> Result<(), CommandError>;
        /// Create (if needed) and reveal the external HandRef models directory in the OS file manager.
        fn host3d_handref_open_models_dir(&mut self) -> Result<(), CommandError>;
        /// Validate and import an external `.task`, `posePrior.json`, or `orderModel.json` file.
        fn host3d_handref_import_model_file(&mut self, path: String) -> Result<(), CommandError>;
        /// Detect and fit 1 or 2 hand poses from a local image file path in background.
        fn host3d_handref_fit_photo_path(&mut self, path: String) -> Result<(), CommandError>;
        /// Detect and fit 1 or 2 hand poses from the current clipboard image in background.
        fn host3d_handref_fit_photo_clipboard(&mut self) -> Result<(), CommandError>;
        /// Switch upper-body torso figure (`Male`, `Female`).
        #[idempotent]
        fn host3d_handref_set_upper_figure(
            &mut self,
            figure: HandRefUpperFigure,
        ) -> Result<(), CommandError>;
        /// Switch active garment kind (`Shirt`, `Coat`, `Down`, `Pleated`, `Skirt`, `Trousers`).
        #[idempotent]
        fn host3d_handref_set_garment_kind(
            &mut self,
            kind: HandRefGarmentKind,
        ) -> Result<(), CommandError>;
        /// Update shirt fit (`Slim`/`Regular`/`Loose`) and sleeve length (`Long`/`Short`).
        #[idempotent]
        fn host3d_handref_set_shirt_options(
            &mut self,
            fit: HandRefShirtFit,
            sleeve: HandRefShirtSleeve,
        ) -> Result<(), CommandError>;
        /// Toggle one of the 7 shirt buttons (`index: 0..7`).
        fn host3d_handref_toggle_shirt_button(&mut self, index: i64) -> Result<(), CommandError>;
        /// Set the full 7-bit unbuttoned bitmask (`0..=127`).
        #[idempotent]
        fn host3d_handref_set_shirt_unbuttoned_mask(
            &mut self,
            mask: i64,
        ) -> Result<(), CommandError>;
        /// Set pleated skirt length in centimeters (`30..=85`).
        #[idempotent]
        fn host3d_handref_set_pleated_length(&mut self, length_cm: f64)
        -> Result<(), CommandError>;
        /// Update fabric stiffness (`0.25..=4.0`) and crease sharpness (`0.0..=1.0`).
        #[idempotent]
        fn host3d_handref_set_fabric_tuning(
            &mut self,
            stiffness: f64,
            sharpness: f64,
        ) -> Result<(), CommandError>;
        /// Update fabric stiffness on a symmetric log2 scale (`-2.0..=2.0`, corresponding to `×0.25..=×4.00`).
        #[idempotent]
        fn host3d_handref_set_fabric_stiffness_log2(
            &mut self,
            log2_val: f64,
        ) -> Result<(), CommandError>;
        /// Update lower-garment wind speed (`0..=6`), azimuth degrees, and wind-hold freeze toggle.
        #[idempotent]
        fn host3d_handref_set_wind(
            &mut self,
            speed: f64,
            azimuth_deg: f64,
            held: bool,
        ) -> Result<(), CommandError>;
        /// Apply an upper or lower torso preset pose (`stand`, `akimbo`, `sit`, `squat`, etc.).
        #[idempotent]
        fn host3d_handref_apply_torso_preset(
            &mut self,
            preset_id: String,
        ) -> Result<(), CommandError>;
        /// Rebuild and re-drape the active garment from rest pattern.
        fn host3d_handref_redrape_cloth(&mut self) -> Result<(), CommandError>;
        /// Toggle background cloth physics stepping on/off.
        #[idempotent]
        fn host3d_handref_set_cloth_sim_running(
            &mut self,
            running: bool,
        ) -> Result<(), CommandError>;
        /// Advance cloth physics synchronously by `frames` steps (1..=60).
        fn host3d_handref_step_cloth(&mut self, frames: i64) -> Result<(), CommandError>;
        /// Save the current draped garment state as a named archive.
        fn host3d_handref_save_cloth_archive(&mut self, name: String) -> Result<(), CommandError>;
        /// Load a previously saved named garment archive.
        fn host3d_handref_load_cloth_archive(&mut self, name: String) -> Result<(), CommandError>;
        /// Delete a named garment archive.
        fn host3d_handref_delete_cloth_archive(&mut self, name: String)
        -> Result<(), CommandError>;
        /// Switch HandRef shading mode (`Skin`, `Notan`, `LineArt`).
        #[idempotent]
        fn host3d_handref_set_shading_mode(
            &mut self,
            mode: HandRefShadingMode,
        ) -> Result<(), CommandError>;
        /// Update skin tone index, viewport background index, Notan threshold, and LineArt parameters.
        #[allow(clippy::too_many_arguments)]
        #[idempotent]
        fn host3d_handref_set_shading_params(
            &mut self,
            skin_tone_index: i64,
            bg_index: i64,
            notan_threshold: f64,
            toon_steps: i64,
            line_width: f64,
            line_threshold_deg: f64,
            line_shade: bool,
        ) -> Result<(), CommandError>;
        /// Apply one of the 6 HandRef lighting presets (`rembrandt`, `side`, `front`, `top`, `under`, `back`).
        #[idempotent]
        fn host3d_handref_apply_light_preset(
            &mut self,
            preset_id: String,
        ) -> Result<(), CommandError>;
        /// Adjust custom light direction, intensity, ambient, and rim strength.
        #[idempotent]
        fn host3d_handref_set_light_params(
            &mut self,
            azimuth_deg: f64,
            elevation_deg: f64,
            intensity: f64,
            ambient: f64,
            rim: f64,
        ) -> Result<(), CommandError>;
        /// Update bake resolution (`R512`, `R1024`, `R2048`) and whether to include opaque background (`false` = transparent).
        #[idempotent]
        fn host3d_handref_set_bake_options(
            &mut self,
            resolution: HandRefBakeResolution,
            include_bg: bool,
        ) -> Result<(), CommandError>;
        /// Bake the current HandRef studio view and insert it into the active canvas as a new layer.
        fn host3d_handref_bake_to_canvas(&mut self) -> Result<(), CommandError>;
        /// Render the current HandRef studio view and add it to the Reference panel as a reference image card.
        fn host3d_handref_add_as_reference(&mut self) -> Result<(), CommandError>;
        /// Export the baked HandRef studio view to a PNG file path.
        fn host3d_handref_export_png(&mut self, path: String) -> Result<(), CommandError>;

        // --- Apple Pencil / Stylus Live Simulation & Preferences ---
        /// Dispatch a real-time pointer / stylus / hover event through the full painting pipeline.
        #[allow(clippy::too_many_arguments)]
        fn stylus_pointer_event(
            &mut self,
            kind: String,
            x: f64,
            y: f64,
            pressure: f64,
            tilt_x: f64,
            tilt_y: f64,
            barrel_rotation_deg: f64,
            hover_z: f64,
            altitude_deg: f64,
            azimuth_deg: f64,
            device: String,
            modifiers: i64,
            timestamp_ms: f64,
        ) -> Result<(), CommandError>;
        /// Simulate a complete stylus/touch stroke from a JSON sample array through the real pointer pipeline.
        fn stylus_simulate_stroke(
            &mut self,
            samples_json: String,
            device: String,
            respect_palm_rejection: bool,
        ) -> Result<(), CommandError>;
        /// Dispatch an Apple Pencil double-tap or Pro squeeze interaction event with optional hover pose.
        #[allow(clippy::too_many_arguments)]
        fn stylus_pencil_interaction(
            &mut self,
            interaction: String,
            preferred_action: String,
            x: f64,
            y: f64,
            hover_z: f64,
            altitude_deg: f64,
            azimuth_deg: f64,
            barrel_rotation_deg: f64,
        ) -> Result<(), CommandError>;
        /// Dispatch a canvas multi-touch gesture (pinch/pan/rotate, two-finger tap undo, three-finger tap redo, two-finger flick reset).
        #[allow(clippy::too_many_arguments)]
        fn canvas_gesture(
            &mut self,
            gesture: String,
            scale: f64,
            rotation_deg: f64,
            dx: f64,
            dy: f64,
            focal_dx: f64,
            focal_dy: f64,
        ) -> Result<(), CommandError>;
        /// Configure Apple Pencil double-tap/squeeze actions, hover preview, and pencil-only drawing mode.
        #[idempotent]
        fn set_apple_pencil_prefs(
            &mut self,
            double_tap_action: PencilAction,
            squeeze_action: PencilAction,
            hover_preview_enabled: bool,
            pencil_only_drawing: bool,
        ) -> Result<(), CommandError>;

        // --- Universal 3D Layer & Full-Brush 3D Projection Painting ---
        /// Import a local `.glb` file as a new 3D layer (embedding GLB bytes into `.rin`).
        fn import_glb_as_3d_layer(&mut self, path: String) -> Result<(), CommandError>;
        /// Insert a 3D layer from an installed plugin's `assets/` directory or VFS.
        fn scene3d_insert_layer_from_plugin(
            &mut self,
            plugin_id: String,
            asset_rel_path: String,
            meta_rel_path: String,
            layer_name: String,
        ) -> Result<(), CommandError>;
        /// Hot-swap the active 3D layer's primary model to another `.glb` asset within the same plugin.
        fn scene3d_switch_plugin_model(
            &mut self,
            asset_rel_path: String,
            meta_rel_path: String,
        ) -> Result<(), CommandError>;
        /// Toggle 3D floating toolbar orbit mode (`true` = orbit/pan/zoom camera, `false` = paint).
        #[idempotent]
        fn scene3d_set_orbit_mode(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Toggle expanded detail / paint-sublayer drawer on the 3D floating toolbar.
        #[idempotent]
        fn scene3d_toggle_panel_expanded(&mut self) -> Result<(), CommandError>;
        /// Apply a built-in (`front`/`three_quarter`/`profile`/`low_angle`/`high_angle`/`reset`) or custom camera preset.
        fn scene3d_apply_camera_preset(&mut self, preset_id: String) -> Result<(), CommandError>;
        /// Preview 3D camera transform interactively without pushing an Undo entry.
        #[allow(clippy::too_many_arguments)]
        #[idempotent]
        fn scene3d_preview_camera(
            &mut self,
            yaw_deg: f64,
            pitch_deg: f64,
            roll_deg: f64,
            fov_deg: f64,
            distance: f64,
            pan_x: f64,
            pan_y: f64,
        ) -> Result<(), CommandError>;
        /// Commit 3D camera transform and push a single Undo entry.
        #[allow(clippy::too_many_arguments)]
        fn scene3d_commit_camera(
            &mut self,
            yaw_deg: f64,
            pitch_deg: f64,
            roll_deg: f64,
            fov_deg: f64,
            distance: f64,
            pan_x: f64,
            pan_y: f64,
        ) -> Result<(), CommandError>;
        /// Set 3D shading mode (`0=Cel, 1=Sketch, 2=Sculpt, 3=Shaded, 4=Gouraud, 5=Phong, 6=Realistic, 7=Notan, 8=LineArt`).
        fn scene3d_set_shading_mode(&mut self, mode: i64) -> Result<(), CommandError>;
        /// Set 3D lighting preset (`0..=5`).
        fn scene3d_set_light_preset(&mut self, preset: i64) -> Result<(), CommandError>;
        /// Set custom 3D light azimuth and elevation angles (degrees).
        fn scene3d_set_light_angles(
            &mut self,
            azimuth_deg: f64,
            elevation_deg: f64,
        ) -> Result<(), CommandError>;
        /// Toggle inverted-hull outline and configure its width.
        fn scene3d_set_outline(&mut self, enabled: bool, width: f64) -> Result<(), CommandError>;
        /// Toggle showing the model's base color texture.
        fn scene3d_set_base_texture(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Toggle 3D lighting and shading (turn off for a flat unshaded model).
        fn scene3d_set_shading(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Toggle anime view-dependent morph correction and configure its strength.
        fn scene3d_set_view_morph(
            &mut self,
            enabled: bool,
            strength: f64,
        ) -> Result<(), CommandError>;
        /// Configure 3D guide overlay (`0=Off, 1=StructureLines, 2=ColorPlanes, 3=Both`), opacity and order.
        fn scene3d_set_guide(
            &mut self,
            mode: i64,
            opacity: f64,
            above_paint: bool,
        ) -> Result<(), CommandError>;
        /// Toggle 3D model-space X-axis symmetry painting.
        fn scene3d_set_symmetry_x(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Synchronize the document's 1/2/3-point perspective ruler from the active 3D layer's camera.
        fn scene3d_sync_perspective_guide(&mut self) -> Result<(), CommandError>;
        /// Rasterize a 3D layer into a regular pixel layer (undoable).
        fn scene3d_rasterize_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
        /// Add a new empty UV paint sublayer to the active 3D layer.
        fn scene3d_add_paint_sublayer(&mut self, name: String) -> Result<(), CommandError>;
        /// Select an existing UV paint sublayer on the active 3D layer.
        fn scene3d_select_paint_sublayer(
            &mut self,
            sublayer_id: String,
        ) -> Result<(), CommandError>;
        /// Toggle visibility of a UV paint sublayer on the active 3D layer.
        fn scene3d_toggle_paint_sublayer_visible(
            &mut self,
            sublayer_id: String,
        ) -> Result<(), CommandError>;
        /// Set opacity (`0.0..=1.0`) of a UV paint sublayer on the active 3D layer.
        fn scene3d_set_paint_sublayer_opacity(
            &mut self,
            sublayer_id: String,
            opacity: f64,
        ) -> Result<(), CommandError>;
        /// Rename a UV paint sublayer on the active 3D layer.
        fn scene3d_rename_paint_sublayer(
            &mut self,
            sublayer_id: String,
            name: String,
        ) -> Result<(), CommandError>;
        /// Clear all pixels in a UV paint sublayer on the active 3D layer.
        fn scene3d_clear_paint_sublayer(&mut self, sublayer_id: String)
        -> Result<(), CommandError>;
        /// Delete a UV paint sublayer (keeping at least one sublayer).
        fn scene3d_delete_paint_sublayer(
            &mut self,
            sublayer_id: String,
        ) -> Result<(), CommandError>;
        /// Export a UV paint sublayer as a transparent PNG file.
        fn scene3d_export_paint_sublayer_png(
            &mut self,
            sublayer_id: String,
            path: String,
        ) -> Result<(), CommandError>;
        /// Import a PNG file as a new UV paint sublayer on the active 3D layer.
        fn scene3d_import_paint_sublayer_png(&mut self, path: String) -> Result<(), CommandError>;
        /// Lock or unlock a UV paint sublayer on the active 3D layer.
        fn scene3d_set_paint_sublayer_locked(
            &mut self,
            sublayer_id: String,
            locked: bool,
        ) -> Result<(), CommandError>;

        // --- 3D Head V2: Face Mixer (9 styles + limit) ---
        /// Update Face Mixer style weights and optional normalization limit (`commit = false` for live preview).
        #[allow(clippy::too_many_arguments)]
        fn scene3d_set_face_mixer(
            &mut self,
            realistic: f64,
            manga_soft: f64,
            manga_hard: f64,
            anime_soft: f64,
            anime_hard: f64,
            toon_soft: f64,
            tough: f64,
            chibi: f64,
            limit_face_mixer: bool,
            commit: bool,
        ) -> Result<(), CommandError>;
        /// Apply one of the 9 built-in Face Mixer style presets (`"basic"` or any of the 8 styles).
        fn scene3d_apply_style_preset(&mut self, preset_id: String) -> Result<(), CommandError>;
        /// Reset all Face Mixer style weights back to the `"basic"` baseline.
        fn scene3d_reset_face_mixer(&mut self) -> Result<(), CommandError>;

        // --- 3D Head V2: 7-Part Facial Features & Independent Head/Neck Direction ---
        /// Select active facial feature part (`head|direction|eyebrows|eyes|nose|mouth|ears|neck`) and side (`both|left|right`).
        #[idempotent]
        fn scene3d_select_feature_part(
            &mut self,
            part: String,
            side: String,
        ) -> Result<(), CommandError>;
        /// Set a single facial feature parameter (`commit = false` previews interactively; `commit = true` commits Undo + full G-Buffer).
        fn scene3d_set_facial_feature(
            &mut self,
            part: String,
            side: String,
            param: String,
            value: f64,
            commit: bool,
        ) -> Result<(), CommandError>;
        /// Reset a facial feature part (or `"all"`) on the given side (`"both"|"left"|"right"`).
        fn scene3d_reset_facial_feature(
            &mut self,
            part: String,
            side: String,
        ) -> Result<(), CommandError>;
        /// Set non-uniform 3D head scale (`sx, sy, sz`).
        fn scene3d_set_head_scale_xyz(
            &mut self,
            sx: f64,
            sy: f64,
            sz: f64,
            commit: bool,
        ) -> Result<(), CommandError>;
        /// Set independent head/neck rotation (`tilt`, `angle`, `side_tilt` in degrees).
        fn scene3d_set_head_direction(
            &mut self,
            tilt: f64,
            angle: f64,
            side_tilt: f64,
            commit: bool,
        ) -> Result<(), CommandError>;

        // --- 3D Head V2: Shaders, Dual Lights, Self-Shadows, PBR Material, Manga Perspective & Guides ---
        /// Set 3D shading mode by name (`cel|gouraud|phong|realistic|sketch|sculpt|shaded|notan|lineart`).
        fn scene3d_set_shading_mode_name(&mut self, mode: String) -> Result<(), CommandError>;
        /// Configure stylized Notan & LineArt shading parameters (`commit = false` previews interactively).
        #[allow(clippy::too_many_arguments)]
        fn scene3d_set_stylized_params(
            &mut self,
            notan_threshold: f64,
            line_width: f64,
            line_threshold_deg: f64,
            line_shade: bool,
            toon_steps: i64,
            commit: bool,
        ) -> Result<(), CommandError>;
        /// Set manga perspective intensity (`0.0..=1.0`).
        fn scene3d_set_manga_perspective(
            &mut self,
            strength: f64,
            commit: bool,
        ) -> Result<(), CommandError>;
        /// Configure key directional light (`enabled`, hex color `"#RRGGBB"`, `intensity`).
        fn scene3d_set_key_light(
            &mut self,
            enabled: bool,
            color_hex: String,
            intensity: f64,
            commit: bool,
        ) -> Result<(), CommandError>;
        /// Configure fill directional light (`enabled`, `azimuth_deg`, `elevation_deg`, hex color, `intensity`).
        fn scene3d_set_fill_light(
            &mut self,
            enabled: bool,
            azimuth_deg: f64,
            elevation_deg: f64,
            color_hex: String,
            intensity: f64,
            commit: bool,
        ) -> Result<(), CommandError>;
        /// Configure 512x512 orthographic self-shadow map (`enabled`, `softness`, `strength`).
        fn scene3d_set_shadows(
            &mut self,
            enabled: bool,
            softness: f64,
            strength: f64,
            commit: bool,
        ) -> Result<(), CommandError>;
        /// Configure PBR / general material overrides (`base_color_hex`, `opacity`, `roughness`, `metallic`, `glow_color_hex`, `glow_strength`, `ao_strength`, `normal_strength`).
        #[allow(clippy::too_many_arguments)]
        fn scene3d_set_material(
            &mut self,
            base_color_hex: String,
            opacity: f64,
            roughness: f64,
            metallic: f64,
            glow_color_hex: String,
            glow_strength: f64,
            ao_strength: f64,
            normal_strength: f64,
            commit: bool,
        ) -> Result<(), CommandError>;
        /// Configure guide sub-toggles (`show_center_line`, `show_plane_break`, `show_neck_planes`).
        fn scene3d_set_guide_options(
            &mut self,
            show_center_line: bool,
            show_plane_break: bool,
            show_neck_planes: bool,
        ) -> Result<(), CommandError>;

        // --- 3D Head V2: Character Template Library ---
        /// Save the active 3D layer's params, asset reference, composited base paint, and 256x256 thumbnail as a reusable character template.
        fn scene3d_save_template(&mut self, name: String) -> Result<(), CommandError>;
        /// Refresh the list of saved 3D character templates from local storage.
        #[idempotent]
        fn scene3d_list_templates(&mut self) -> Result<(), CommandError>;
        /// Load a saved character template (locking its base paint sublayer and adding a fresh editable top sublayer).
        fn scene3d_load_template(
            &mut self,
            template_id: String,
            insert_as_new_layer: bool,
        ) -> Result<(), CommandError>;
        /// Delete a saved character template by id.
        fn scene3d_delete_template(&mut self, template_id: String) -> Result<(), CommandError>;

        // --- 3D Head V2: Quad View (All Sides View) ---
        /// Open or close the synchronized 4-pane All Sides View panel.
        #[idempotent]
        fn scene3d_set_quad_view_open(&mut self, open: bool) -> Result<(), CommandError>;
        /// Re-render all 4 panes of the All Sides View panel.
        #[idempotent]
        fn scene3d_refresh_quad_view(&mut self) -> Result<(), CommandError>;
        /// Orbit the main 3D camera by dragging inside one of the 4 quad-view panes (`current|front|side|top`).
        #[idempotent]
        fn scene3d_quad_view_orbit(
            &mut self,
            pane: String,
            dx: f64,
            dy: f64,
        ) -> Result<(), CommandError>;

        // --- 3D Head V2: Canvas 3D Gizmo ---
        /// Set canvas 3D Gizmo interaction mode (`"none"|"rotate"|"scale"|"translate"`).
        #[idempotent]
        fn scene3d_set_gizmo_mode(&mut self, mode: String) -> Result<(), CommandError>;

        // --- 3D Head V2: Multi-Node Scene Graph & Body Figure Attachment ---
        /// Attach the active 3D head layer as a child of the installed `anime-pose-3d` full-body figure (or a custom `.glb` path).
        fn scene3d_attach_body_figure(
            &mut self,
            hide_figure_head: bool,
            custom_glb_path: String,
        ) -> Result<(), CommandError>;
        /// Detach the active 3D head layer from its parent full-body figure.
        fn scene3d_detach_body_figure(&mut self) -> Result<(), CommandError>;
        /// Toggle whether the parent body figure's original head mesh remains visible.
        fn scene3d_set_show_parent_figure_head(&mut self, show: bool) -> Result<(), CommandError>;
        /// Attach an external `.glb` accessory (glasses, hat, hair ornament, etc.) to a head/body anchor (`head|crown|nose|left_ear|right_ear|neck|root`).
        fn scene3d_add_attachment_glb(
            &mut self,
            path: String,
            name: String,
            anchor: String,
        ) -> Result<(), CommandError>;
        /// Update local TRS transform of a scene graph attachment node (`commit = false` previews interactively).
        #[allow(clippy::too_many_arguments)]
        fn scene3d_update_attachment_transform(
            &mut self,
            node_id: String,
            tx: f64,
            ty: f64,
            tz: f64,
            rx: f64,
            ry: f64,
            rz: f64,
            sx: f64,
            sy: f64,
            sz: f64,
            commit: bool,
        ) -> Result<(), CommandError>;
        /// Toggle visibility of a scene graph attachment node.
        fn scene3d_set_attachment_visible(
            &mut self,
            node_id: String,
            visible: bool,
        ) -> Result<(), CommandError>;
        /// Remove a scene graph attachment node by id.
        fn scene3d_remove_attachment(&mut self, node_id: String) -> Result<(), CommandError>;

        // --- 3D Head V2: One-Click G-Buffer LT Conversion (Line & Tone) ---
        /// Extract line art (vector + raster) and halftone comic tones from the active 3D layer's G-Buffer into new layers above it (undoable).
        #[allow(clippy::too_many_arguments)]
        fn scene3d_convert_lt(
            &mut self,
            edge_threshold: f64,
            normal_threshold: f64,
            line_width: f64,
            extract_vector_lines: bool,
            extract_tone: bool,
            tone_levels: i64,
            tone_lpi: f64,
            tone_angle_deg: f64,
            tone_dot_style: String,
        ) -> Result<(), CommandError>;

        // --- Dual-Track Timelapse Recording, Live HUD Preview & Video Export ---
        /// Toggle timelapse recording for the active document.
        #[idempotent]
        fn set_timelapse_recording(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Set recording resolution preset for the active document's timelapse stream.
        #[idempotent]
        fn set_timelapse_record_resolution(
            &mut self,
            resolution: TimelapseResolution,
        ) -> Result<(), CommandError>;
        /// Toggle embedding the timelapse bundle into `.rin` on project save for the active document.
        #[idempotent]
        fn set_timelapse_embed_in_rin(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Clear recorded timelapse frames and metadata for the active document.
        fn clear_timelapse(&mut self) -> Result<(), CommandError>;
        /// Open the timelapse preview & export dialog and render the current preview frame.
        fn open_timelapse_dialog(&mut self) -> Result<(), CommandError>;
        /// Configure target duration preset for timelapse video export.
        #[idempotent]
        fn set_timelapse_duration(
            &mut self,
            preset: TimelapseDurationPreset,
        ) -> Result<(), CommandError>;
        /// Configure export resolution preset for timelapse video export.
        #[idempotent]
        fn set_timelapse_export_resolution(
            &mut self,
            resolution: TimelapseResolution,
        ) -> Result<(), CommandError>;
        /// Configure output video aspect ratio (Original / 16:9 / 9:16).
        #[idempotent]
        fn set_timelapse_aspect_ratio(
            &mut self,
            ratio: TimelapseAspectRatio,
        ) -> Result<(), CommandError>;
        /// Toggle automatic filtering of undone frames during preview and export.
        #[idempotent]
        fn set_timelapse_filter_undo(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Configure minimal layer list HUD placement, layout, scope, and opacity.
        #[idempotent]
        fn set_timelapse_layer_hud(
            &mut self,
            position: TimelapseLayerHudPosition,
            layout: TimelapseLayerHudLayout,
            scope: TimelapseLayerHudScope,
            opacity: f64,
        ) -> Result<(), CommandError>;
        /// Configure corner action notification HUD placement.
        #[idempotent]
        fn set_timelapse_action_hud(
            &mut self,
            position: TimelapseActionHudPosition,
        ) -> Result<(), CommandError>;
        /// Seek live timelapse preview to normalized progress `0.0..=1.0`.
        #[idempotent]
        fn timelapse_preview_seek(&mut self, progress: f64) -> Result<(), CommandError>;
        /// Step live timelapse preview by a signed frame delta (e.g. `-1` / `+1`) and pause playback.
        fn timelapse_preview_step(&mut self, delta: i64) -> Result<(), CommandError>;
        /// Toggle live timelapse preview playback inside the dialog.
        fn timelapse_preview_toggle_play(&mut self) -> Result<(), CommandError>;
        /// Advance live timelapse preview playback by one UI timer tick (~30 fps).
        fn timelapse_preview_tick(&mut self) -> Result<(), CommandError>;
        /// Cycle live timelapse preview playback speed (`1x -> 2x -> 4x -> 0.5x -> 1x`).
        fn timelapse_preview_cycle_speed(&mut self) -> Result<(), CommandError>;
        /// Export the active document's timelapse as MP4 video with configured HUD overlays.
        fn export_timelapse_video(&mut self, path: String) -> Result<(), CommandError>;
        /// Export the active document's timelapse as MP4 video directly to the system photo library.
        fn export_timelapse_to_photos(&mut self) -> Result<(), CommandError>;
        /// Global preference: auto-enable timelapse recording on new canvases.
        #[idempotent]
        fn set_pref_timelapse_auto_record(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Global preference: default timelapse recording resolution preset.
        #[idempotent]
        fn set_pref_timelapse_default_resolution(
            &mut self,
            resolution: TimelapseResolution,
        ) -> Result<(), CommandError>;
        /// Global preference: embed timelapse bundle into `.rin` on save by default.
        #[idempotent]
        fn set_pref_timelapse_embed_in_rin(&mut self, enabled: bool) -> Result<(), CommandError>;
        /// Execute a command palette entry by its stable command id and signal the modal to close.
        fn execute_command_palette_item(&mut self, command_id: String) -> Result<(), CommandError>;
    }

    #[queries]
    pub trait Queries {
        /// Search installed system fonts by case-insensitive substring; returns a bounded list
        /// (always including the active font when the query is empty) so FontPicker stays instant.
        #[reads(text_tool)]
        fn search_fonts(&self, query: String, answer: Answer<Vec<NamedOption>>);
        /// Search all built-in studio commands, tools, filters, and enabled plugin menu actions.
        #[reads(
            preferences,
            features,
            plugins,
            active_layer_is_3d,
            active_scene3d,
            keymap,
            can_undo,
            can_redo,
            selection
        )]
        fn search_commands(&self, query: String, answer: Answer<Vec<CommandPaletteEntry>>);
        /// Query the in-memory `bern::logs` ring buffer by level, keyword, and tail limit.
        #[reads(runtime_log_revision, runtime_log_level)]
        fn runtime_logs(
            &self,
            level: RuntimeLogLevel,
            keyword: String,
            limit: i64,
            answer: Answer<RuntimeLogSnapshot>,
        );
    }
}
