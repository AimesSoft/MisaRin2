//! Shared tool icon and localized tool name components reused across
//! Onboarding, Preferences > Toolbar, and miniature previews.

use bern::prelude::*;
use misa_rin_protocol::misarin::CanvasTool;

/// Monochrome SVG tool glyph at 16pt (used in Toolbar settings rows, preview rail, and onboarding cards).
#[component]
pub fn tool_glyph_icon_16(tool: CanvasTool, muted: bool) -> impl View {
    ui! {
        if muted {
            tool_glyph_icon_16_muted(tool: tool)
        } else {
            tool_glyph_icon_16_primary(tool: tool)
        }
    }
}

/// Monochrome SVG tool glyph at 10pt (used in miniature workspace previews).
#[component]
pub fn tool_glyph_icon_10(tool: CanvasTool) -> impl View {
    ui! {
        match tool {
            CanvasTool::Selection => {
                Label(title: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }, icon: "assets/icons/tool_selection.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Lasso => {
                Label(title: tr! { "zh-Hans" => "套索", "zh-Hant" => "套索", "en" => "Lasso", "ja" => "投げ縄", "ko" => "올가미" }, icon: "assets/icons/tool_lasso.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::MagicWand => {
                Label(title: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" }, icon: "assets/icons/tool_magic_wand.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::SelectionPen => {
                Label(title: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" }, icon: "assets/icons/tool_selection_pen.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::LayerAdjust => {
                Label(title: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Layer Adjust", "ja" => "レイヤー移動", "ko" => "레이어 이동" }, icon: "assets/icons/tool_move.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Crop => {
                Label(title: tr! { "zh-Hans" => "裁剪画布", "zh-Hant" => "裁剪畫布", "en" => "Crop", "ja" => "切り抜き", "ko" => "캔버스 자르기" }, icon: "assets/icons/tool_crop.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Pen => {
                Label(title: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }, icon: "assets/icons/tool_pen.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::PerspectivePen => {
                Label(title: tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Perspective Pen", "ja" => "パースペン", "ko" => "투시 펜" }, icon: "assets/icons/tool_perspective_pen.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Spray => {
                Label(title: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" }, icon: "assets/icons/tool_spray.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Scatter => {
                Label(title: tr! { "zh-Hans" => "散布", "zh-Hant" => "散布", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, icon: "assets/icons/tool_scatter.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Smudge => {
                Label(title: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" }, icon: "assets/icons/tool_smudge.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Grab => {
                Label(title: tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" }, icon: "assets/icons/tool_grab.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Liquify => {
                Label(title: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" }, icon: "assets/icons/tool_liquify.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Eraser => {
                Label(title: tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }, icon: "assets/icons/tool_eraser.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::IntersectEraser => {
                Label(title: tr! { "zh-Hans" => "交叉线橡皮", "zh-Hant" => "交叉線橡皮", "en" => "Intersect Eraser", "ja" => "交差線消しゴム", "ko" => "교차선 지우개" }, icon: "assets/icons/tool_intersect_eraser.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Bucket => {
                Label(title: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }, icon: "assets/icons/tool_bucket.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::EncloseFill => {
                Label(title: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" }, icon: "assets/icons/tool_enclose_fill.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Eyedropper => {
                Label(title: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }, icon: "assets/icons/tool_eyedropper.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::CurvePen => {
                Label(title: tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" }, icon: "assets/icons/tool_curve_pen.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::VectorPen => {
                Label(title: tr! { "zh-Hans" => "钢笔", "zh-Hant" => "鋼筆", "en" => "Pen Tool", "ja" => "ペン", "ko" => "펜 도구" }, icon: "assets/icons/tool_vector_pen.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Shape => {
                Label(title: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }, icon: "assets/icons/tool_shape_rectangle.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Text => {
                Label(title: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }, icon: "assets/icons/tool_text.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Hand => {
                Label(title: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }, icon: "assets/icons/tool_hand.svg", font_size: 10, color: text.primary, display: icon)
            }
            CanvasTool::Rotate => {
                Label(title: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }, icon: "assets/icons/tool_rotate.svg", font_size: 10, color: text.primary, display: icon)
            }
        }
    }
}

#[component]
pub fn tool_glyph_icon_16_primary(tool: CanvasTool) -> impl View {
    ui! {
        match tool {
            CanvasTool::Selection => {
                Label(title: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }, icon: "assets/icons/tool_selection.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Lasso => {
                Label(title: tr! { "zh-Hans" => "套索", "zh-Hant" => "套索", "en" => "Lasso", "ja" => "投げ縄", "ko" => "올가미" }, icon: "assets/icons/tool_lasso.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::MagicWand => {
                Label(title: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" }, icon: "assets/icons/tool_magic_wand.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::SelectionPen => {
                Label(title: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" }, icon: "assets/icons/tool_selection_pen.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::LayerAdjust => {
                Label(title: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Layer Adjust", "ja" => "レイヤー移動", "ko" => "레이어 이동" }, icon: "assets/icons/tool_move.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Crop => {
                Label(title: tr! { "zh-Hans" => "裁剪画布", "zh-Hant" => "裁剪畫布", "en" => "Crop", "ja" => "切り抜き", "ko" => "캔버스 자르기" }, icon: "assets/icons/tool_crop.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Pen => {
                Label(title: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }, icon: "assets/icons/tool_pen.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::PerspectivePen => {
                Label(title: tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Perspective Pen", "ja" => "パースペン", "ko" => "투시 펜" }, icon: "assets/icons/tool_perspective_pen.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Spray => {
                Label(title: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" }, icon: "assets/icons/tool_spray.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Scatter => {
                Label(title: tr! { "zh-Hans" => "散布", "zh-Hant" => "散布", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, icon: "assets/icons/tool_scatter.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Smudge => {
                Label(title: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" }, icon: "assets/icons/tool_smudge.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Grab => {
                Label(title: tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" }, icon: "assets/icons/tool_grab.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Liquify => {
                Label(title: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" }, icon: "assets/icons/tool_liquify.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Eraser => {
                Label(title: tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }, icon: "assets/icons/tool_eraser.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::IntersectEraser => {
                Label(title: tr! { "zh-Hans" => "交叉线橡皮", "zh-Hant" => "交叉線橡皮", "en" => "Intersect Eraser", "ja" => "交差線消しゴム", "ko" => "교차선 지우개" }, icon: "assets/icons/tool_intersect_eraser.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Bucket => {
                Label(title: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }, icon: "assets/icons/tool_bucket.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::EncloseFill => {
                Label(title: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" }, icon: "assets/icons/tool_enclose_fill.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Eyedropper => {
                Label(title: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }, icon: "assets/icons/tool_eyedropper.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::CurvePen => {
                Label(title: tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" }, icon: "assets/icons/tool_curve_pen.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::VectorPen => {
                Label(title: tr! { "zh-Hans" => "钢笔", "zh-Hant" => "鋼筆", "en" => "Pen Tool", "ja" => "ペン", "ko" => "펜 도구" }, icon: "assets/icons/tool_vector_pen.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Shape => {
                Label(title: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }, icon: "assets/icons/tool_shape_rectangle.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Text => {
                Label(title: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }, icon: "assets/icons/tool_text.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Hand => {
                Label(title: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }, icon: "assets/icons/tool_hand.svg", font_size: 16, color: text.primary, display: icon)
            }
            CanvasTool::Rotate => {
                Label(title: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }, icon: "assets/icons/tool_rotate.svg", font_size: 16, color: text.primary, display: icon)
            }
        }
    }
}

#[component]
pub fn tool_glyph_icon_16_muted(tool: CanvasTool) -> impl View {
    ui! {
        match tool {
            CanvasTool::Selection => {
                Label(title: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }, icon: "assets/icons/tool_selection.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Lasso => {
                Label(title: tr! { "zh-Hans" => "套索", "zh-Hant" => "套索", "en" => "Lasso", "ja" => "投げ縄", "ko" => "올가미" }, icon: "assets/icons/tool_lasso.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::MagicWand => {
                Label(title: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" }, icon: "assets/icons/tool_magic_wand.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::SelectionPen => {
                Label(title: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" }, icon: "assets/icons/tool_selection_pen.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::LayerAdjust => {
                Label(title: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Layer Adjust", "ja" => "レイヤー移動", "ko" => "레이어 이동" }, icon: "assets/icons/tool_move.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Crop => {
                Label(title: tr! { "zh-Hans" => "裁剪画布", "zh-Hant" => "裁剪畫布", "en" => "Crop", "ja" => "切り抜き", "ko" => "캔버스 자르기" }, icon: "assets/icons/tool_crop.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Pen => {
                Label(title: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }, icon: "assets/icons/tool_pen.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::PerspectivePen => {
                Label(title: tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Perspective Pen", "ja" => "パースペン", "ko" => "투시 펜" }, icon: "assets/icons/tool_perspective_pen.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Spray => {
                Label(title: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" }, icon: "assets/icons/tool_spray.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Scatter => {
                Label(title: tr! { "zh-Hans" => "散布", "zh-Hant" => "散布", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, icon: "assets/icons/tool_scatter.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Smudge => {
                Label(title: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" }, icon: "assets/icons/tool_smudge.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Grab => {
                Label(title: tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" }, icon: "assets/icons/tool_grab.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Liquify => {
                Label(title: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" }, icon: "assets/icons/tool_liquify.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Eraser => {
                Label(title: tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }, icon: "assets/icons/tool_eraser.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::IntersectEraser => {
                Label(title: tr! { "zh-Hans" => "交叉线橡皮", "zh-Hant" => "交叉線橡皮", "en" => "Intersect Eraser", "ja" => "交差線消しゴム", "ko" => "교차선 지우개" }, icon: "assets/icons/tool_intersect_eraser.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Bucket => {
                Label(title: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }, icon: "assets/icons/tool_bucket.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::EncloseFill => {
                Label(title: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" }, icon: "assets/icons/tool_enclose_fill.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Eyedropper => {
                Label(title: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }, icon: "assets/icons/tool_eyedropper.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::CurvePen => {
                Label(title: tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" }, icon: "assets/icons/tool_curve_pen.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::VectorPen => {
                Label(title: tr! { "zh-Hans" => "钢笔", "zh-Hant" => "鋼筆", "en" => "Pen Tool", "ja" => "ペン", "ko" => "펜 도구" }, icon: "assets/icons/tool_vector_pen.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Shape => {
                Label(title: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }, icon: "assets/icons/tool_shape_rectangle.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Text => {
                Label(title: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }, icon: "assets/icons/tool_text.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Hand => {
                Label(title: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }, icon: "assets/icons/tool_hand.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
            CanvasTool::Rotate => {
                Label(title: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }, icon: "assets/icons/tool_rotate.svg", font_size: 16, color: disabled.foreground, display: icon)
            }
        }
    }
}

/// Localized single-line display name for a `CanvasTool`.
#[component]
pub fn tool_name_text(tool: CanvasTool, muted: bool) -> impl View {
    ui! {
        if muted {
            tool_name_text_muted(tool: tool)
        } else {
            tool_name_text_primary(tool: tool)
        }
    }
}

#[component]
pub fn tool_name_text_primary(tool: CanvasTool) -> impl View {
    ui! {
        match tool {
            CanvasTool::Selection => { Text(content: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }, style: callout, lines: 1) }
            CanvasTool::Lasso => { Text(content: tr! { "zh-Hans" => "套索", "zh-Hant" => "套索", "en" => "Lasso", "ja" => "投げ縄", "ko" => "올가미" }, style: callout, lines: 1) }
            CanvasTool::MagicWand => { Text(content: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" }, style: callout, lines: 1) }
            CanvasTool::SelectionPen => { Text(content: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" }, style: callout, lines: 1) }
            CanvasTool::LayerAdjust => { Text(content: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Layer Adjust", "ja" => "レイヤー移動", "ko" => "레이어 이동" }, style: callout, lines: 1) }
            CanvasTool::Crop => { Text(content: tr! { "zh-Hans" => "裁剪画布", "zh-Hant" => "裁剪畫布", "en" => "Crop", "ja" => "切り抜き", "ko" => "캔버스 자르기" }, style: callout, lines: 1) }
            CanvasTool::Pen => { Text(content: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }, style: callout, lines: 1) }
            CanvasTool::PerspectivePen => { Text(content: tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Perspective Pen", "ja" => "パースペン", "ko" => "투시 펜" }, style: callout, lines: 1) }
            CanvasTool::Spray => { Text(content: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" }, style: callout, lines: 1) }
            CanvasTool::Scatter => { Text(content: tr! { "zh-Hans" => "散布", "zh-Hant" => "散布", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, style: callout, lines: 1) }
            CanvasTool::Smudge => { Text(content: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" }, style: callout, lines: 1) }
            CanvasTool::Grab => { Text(content: tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" }, style: callout, lines: 1) }
            CanvasTool::Liquify => { Text(content: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" }, style: callout, lines: 1) }
            CanvasTool::Eraser => { Text(content: tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }, style: callout, lines: 1) }
            CanvasTool::IntersectEraser => { Text(content: tr! { "zh-Hans" => "交叉线橡皮", "zh-Hant" => "交叉線橡皮", "en" => "Intersect Eraser", "ja" => "交差線消しゴム", "ko" => "교차선 지우개" }, style: callout, lines: 1) }
            CanvasTool::Bucket => { Text(content: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }, style: callout, lines: 1) }
            CanvasTool::EncloseFill => { Text(content: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" }, style: callout, lines: 1) }
            CanvasTool::Eyedropper => { Text(content: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }, style: callout, lines: 1) }
            CanvasTool::CurvePen => { Text(content: tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" }, style: callout, lines: 1) }
            CanvasTool::VectorPen => { Text(content: tr! { "zh-Hans" => "钢笔", "zh-Hant" => "鋼筆", "en" => "Pen Tool", "ja" => "ペン", "ko" => "펜 도구" }, style: callout, lines: 1) }
            CanvasTool::Shape => { Text(content: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }, style: callout, lines: 1) }
            CanvasTool::Text => { Text(content: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }, style: callout, lines: 1) }
            CanvasTool::Hand => { Text(content: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }, style: callout, lines: 1) }
            CanvasTool::Rotate => { Text(content: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }, style: callout, lines: 1) }
        }
    }
}

#[component]
pub fn tool_name_text_muted(tool: CanvasTool) -> impl View {
    ui! {
        match tool {
            CanvasTool::Selection => { Text(content: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Lasso => { Text(content: tr! { "zh-Hans" => "套索", "zh-Hant" => "套索", "en" => "Lasso", "ja" => "投げ縄", "ko" => "올가미" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::MagicWand => { Text(content: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::SelectionPen => { Text(content: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::LayerAdjust => { Text(content: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Layer Adjust", "ja" => "レイヤー移動", "ko" => "레이어 이동" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Crop => { Text(content: tr! { "zh-Hans" => "裁剪画布", "zh-Hant" => "裁剪畫布", "en" => "Crop", "ja" => "切り抜き", "ko" => "캔버스 자르기" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Pen => { Text(content: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::PerspectivePen => { Text(content: tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Perspective Pen", "ja" => "パースペン", "ko" => "투시 펜" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Spray => { Text(content: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Scatter => { Text(content: tr! { "zh-Hans" => "散布", "zh-Hant" => "散布", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Smudge => { Text(content: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Grab => { Text(content: tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Liquify => { Text(content: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Eraser => { Text(content: tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::IntersectEraser => { Text(content: tr! { "zh-Hans" => "交叉线橡皮", "zh-Hant" => "交叉線橡皮", "en" => "Intersect Eraser", "ja" => "交差線消しゴム", "ko" => "교차선 지우개" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Bucket => { Text(content: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::EncloseFill => { Text(content: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Eyedropper => { Text(content: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::CurvePen => { Text(content: tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::VectorPen => { Text(content: tr! { "zh-Hans" => "钢笔", "zh-Hant" => "鋼筆", "en" => "Pen Tool", "ja" => "ペン", "ko" => "펜 도구" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Shape => { Text(content: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Text => { Text(content: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Hand => { Text(content: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }, style: callout, emphasis: secondary, lines: 1) }
            CanvasTool::Rotate => { Text(content: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }, style: callout, emphasis: secondary, lines: 1) }
        }
    }
}
