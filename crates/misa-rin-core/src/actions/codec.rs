//! Protocol <-> Format enum conversions, filter param codecs, layer target resolution,
//! and stroke/polygon JSON parsing & simplification helpers.

use misa_rin_creative::Point2;
use misa_rin_formats::actions::{
    ActionLabelColor as FormatActionLabelColor, ActionPlaybackMode as FormatActionPlaybackMode,
    LayerTargetRef, RecordedStrokePoint,
};
use misa_rin_protocol::misarin::{
    ActionLabelColor, ActionPlaybackMode, BlendMode, CanvasAnchor, CanvasTool, FilterKind,
    FilterSessionState, ResampleMode, ShapeVariant, TextAlign, TextOrientation,
};
use serde_json::Value;

use crate::document::LiveDocument;

// =============================================================================
// Protocol <-> Format Enum Conversions
// =============================================================================

pub fn label_color_to_protocol(c: FormatActionLabelColor) -> ActionLabelColor {
    match c {
        FormatActionLabelColor::None => ActionLabelColor::None,
        FormatActionLabelColor::Red => ActionLabelColor::Red,
        FormatActionLabelColor::Orange => ActionLabelColor::Orange,
        FormatActionLabelColor::Yellow => ActionLabelColor::Yellow,
        FormatActionLabelColor::Green => ActionLabelColor::Green,
        FormatActionLabelColor::Blue => ActionLabelColor::Blue,
        FormatActionLabelColor::Purple => ActionLabelColor::Purple,
        FormatActionLabelColor::Gray => ActionLabelColor::Gray,
    }
}

pub fn label_color_from_protocol(c: ActionLabelColor) -> FormatActionLabelColor {
    match c {
        ActionLabelColor::None => FormatActionLabelColor::None,
        ActionLabelColor::Red => FormatActionLabelColor::Red,
        ActionLabelColor::Orange => FormatActionLabelColor::Orange,
        ActionLabelColor::Yellow => FormatActionLabelColor::Yellow,
        ActionLabelColor::Green => FormatActionLabelColor::Green,
        ActionLabelColor::Blue => FormatActionLabelColor::Blue,
        ActionLabelColor::Purple => FormatActionLabelColor::Purple,
        ActionLabelColor::Gray => FormatActionLabelColor::Gray,
    }
}

pub fn playback_mode_to_protocol(m: FormatActionPlaybackMode) -> ActionPlaybackMode {
    match m {
        FormatActionPlaybackMode::Accelerated => ActionPlaybackMode::Accelerated,
        FormatActionPlaybackMode::StepByStep => ActionPlaybackMode::StepByStep,
        FormatActionPlaybackMode::PauseSeconds => ActionPlaybackMode::PauseSeconds,
    }
}

pub fn playback_mode_from_protocol(m: ActionPlaybackMode) -> FormatActionPlaybackMode {
    match m {
        ActionPlaybackMode::Accelerated => FormatActionPlaybackMode::Accelerated,
        ActionPlaybackMode::StepByStep => FormatActionPlaybackMode::StepByStep,
        ActionPlaybackMode::PauseSeconds => FormatActionPlaybackMode::PauseSeconds,
    }
}

pub fn filter_kind_name(kind: &FilterKind) -> &'static str {
    match kind {
        FilterKind::EdgeSoftening => "EdgeSoftening",
        FilterKind::LineNarrow => "LineNarrow",
        FilterKind::FillExpand => "FillExpand",
        FilterKind::GaussianBlur => "GaussianBlur",
        FilterKind::LeakRemoval => "LeakRemoval",
        FilterKind::HueSaturation => "HueSaturation",
        FilterKind::BrightnessContrast => "BrightnessContrast",
        FilterKind::ColorRange => "ColorRange",
        FilterKind::BlackWhite => "BlackWhite",
        FilterKind::Binarize => "Binarize",
        FilterKind::ScanPaperDrawing => "ScanPaperDrawing",
        FilterKind::Invert => "Invert",
    }
}

pub fn filter_kind_display_name(kind: &FilterKind) -> &'static str {
    let locale = bern::platform::ui_language();
    crate::i18n::filter_kind_name(kind, &locale)
}

pub fn filter_kind_display_name_localized(kind: &FilterKind, locale_tag: &str) -> &'static str {
    crate::i18n::filter_kind_name(kind, locale_tag)
}

pub fn parse_filter_kind(raw: &str) -> Option<FilterKind> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "edgesoftening" | "edge_softening" => Some(FilterKind::EdgeSoftening),
        "linenarrow" | "line_narrow" => Some(FilterKind::LineNarrow),
        "fillexpand" | "fill_expand" => Some(FilterKind::FillExpand),
        "gaussianblur" | "gaussian_blur" => Some(FilterKind::GaussianBlur),
        "leakremoval" | "leak_removal" => Some(FilterKind::LeakRemoval),
        "huesaturation" | "hue_saturation" => Some(FilterKind::HueSaturation),
        "brightnesscontrast" | "brightness_contrast" => Some(FilterKind::BrightnessContrast),
        "colorrange" | "color_range" => Some(FilterKind::ColorRange),
        "blackwhite" | "black_white" | "blackandwhite" | "black_and_white" => {
            Some(FilterKind::BlackWhite)
        }
        "binarize" => Some(FilterKind::Binarize),
        "scanpaperdrawing" | "scan_paper_drawing" => Some(FilterKind::ScanPaperDrawing),
        "invert" => Some(FilterKind::Invert),
        _ => None,
    }
}

pub fn blend_mode_name(mode: &BlendMode) -> &'static str {
    match mode {
        BlendMode::Normal => "Normal",
        BlendMode::PassThrough => "PassThrough",
        BlendMode::Multiply => "Multiply",
        BlendMode::Dissolve => "Dissolve",
        BlendMode::Darken => "Darken",
        BlendMode::ColorBurn => "ColorBurn",
        BlendMode::LinearBurn => "LinearBurn",
        BlendMode::DarkerColor => "DarkerColor",
        BlendMode::Lighten => "Lighten",
        BlendMode::Screen => "Screen",
        BlendMode::ColorDodge => "ColorDodge",
        BlendMode::LinearDodge => "LinearDodge",
        BlendMode::LighterColor => "LighterColor",
        BlendMode::Overlay => "Overlay",
        BlendMode::SoftLight => "SoftLight",
        BlendMode::HardLight => "HardLight",
        BlendMode::VividLight => "VividLight",
        BlendMode::LinearLight => "LinearLight",
        BlendMode::PinLight => "PinLight",
        BlendMode::HardMix => "HardMix",
        BlendMode::Difference => "Difference",
        BlendMode::Exclusion => "Exclusion",
        BlendMode::Subtract => "Subtract",
        BlendMode::Divide => "Divide",
        BlendMode::Hue => "Hue",
        BlendMode::Saturation => "Saturation",
        BlendMode::Color => "Color",
        BlendMode::Luminosity => "Luminosity",
    }
}

pub fn parse_blend_mode(raw: &str) -> Option<BlendMode> {
    match raw
        .trim()
        .to_ascii_lowercase()
        .replace(['_', '-', ' '], "")
        .as_str()
    {
        "normal" => Some(BlendMode::Normal),
        "passthrough" | "pass" => Some(BlendMode::PassThrough),
        "multiply" | "mul" => Some(BlendMode::Multiply),
        "dissolve" => Some(BlendMode::Dissolve),
        "darken" => Some(BlendMode::Darken),
        "colorburn" => Some(BlendMode::ColorBurn),
        "linearburn" => Some(BlendMode::LinearBurn),
        "darkercolor" => Some(BlendMode::DarkerColor),
        "lighten" => Some(BlendMode::Lighten),
        "screen" => Some(BlendMode::Screen),
        "colordodge" => Some(BlendMode::ColorDodge),
        "lineardodge" => Some(BlendMode::LinearDodge),
        "lightercolor" => Some(BlendMode::LighterColor),
        "overlay" => Some(BlendMode::Overlay),
        "softlight" => Some(BlendMode::SoftLight),
        "hardlight" => Some(BlendMode::HardLight),
        "vividlight" => Some(BlendMode::VividLight),
        "linearlight" => Some(BlendMode::LinearLight),
        "pinlight" => Some(BlendMode::PinLight),
        "hardmix" => Some(BlendMode::HardMix),
        "difference" => Some(BlendMode::Difference),
        "exclusion" => Some(BlendMode::Exclusion),
        "subtract" => Some(BlendMode::Subtract),
        "divide" => Some(BlendMode::Divide),
        "hue" => Some(BlendMode::Hue),
        "saturation" => Some(BlendMode::Saturation),
        "color" => Some(BlendMode::Color),
        "luminosity" => Some(BlendMode::Luminosity),
        _ => None,
    }
}

pub fn canvas_anchor_name(anchor: &CanvasAnchor) -> &'static str {
    match anchor {
        CanvasAnchor::TopLeft => "TopLeft",
        CanvasAnchor::TopCenter => "TopCenter",
        CanvasAnchor::TopRight => "TopRight",
        CanvasAnchor::MiddleLeft => "MiddleLeft",
        CanvasAnchor::Center => "Center",
        CanvasAnchor::MiddleRight => "MiddleRight",
        CanvasAnchor::BottomLeft => "BottomLeft",
        CanvasAnchor::BottomCenter => "BottomCenter",
        CanvasAnchor::BottomRight => "BottomRight",
    }
}

pub fn parse_canvas_anchor(raw: &str) -> CanvasAnchor {
    match raw
        .trim()
        .to_ascii_lowercase()
        .replace(['_', '-', ' '], "")
        .as_str()
    {
        "topleft" => CanvasAnchor::TopLeft,
        "topcenter" | "top" => CanvasAnchor::TopCenter,
        "topright" => CanvasAnchor::TopRight,
        "middleleft" | "left" => CanvasAnchor::MiddleLeft,
        "middleright" | "right" => CanvasAnchor::MiddleRight,
        "bottomleft" => CanvasAnchor::BottomLeft,
        "bottomcenter" | "bottom" => CanvasAnchor::BottomCenter,
        "bottomright" => CanvasAnchor::BottomRight,
        _ => CanvasAnchor::Center,
    }
}

pub fn resample_mode_name(mode: &ResampleMode) -> &'static str {
    match mode {
        ResampleMode::Nearest => "Nearest",
        ResampleMode::Bilinear => "Bilinear",
    }
}

pub fn parse_resample_mode(raw: &str) -> ResampleMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "nearest" | "nearest_neighbor" | "nearestneighbor" => ResampleMode::Nearest,
        _ => ResampleMode::Bilinear,
    }
}

pub fn canvas_tool_name(tool: &CanvasTool) -> &'static str {
    match tool {
        CanvasTool::LayerAdjust => "LayerAdjust",
        CanvasTool::Pen => "Pen",
        CanvasTool::PerspectivePen => "PerspectivePen",
        CanvasTool::Spray => "Spray",
        CanvasTool::Scatter => "Scatter",
        CanvasTool::Smudge => "Smudge",
        CanvasTool::Grab => "Grab",
        CanvasTool::Liquify => "Liquify",
        CanvasTool::Crop => "Crop",
        CanvasTool::CurvePen => "CurvePen",
        CanvasTool::VectorPen => "VectorPen",
        CanvasTool::Shape => "Shape",
        CanvasTool::Eraser => "Eraser",
        CanvasTool::IntersectEraser => "IntersectEraser",
        CanvasTool::Bucket => "Bucket",
        CanvasTool::EncloseFill => "EncloseFill",
        CanvasTool::MagicWand => "MagicWand",
        CanvasTool::Eyedropper => "Eyedropper",
        CanvasTool::Selection => "Selection",
        CanvasTool::Lasso => "Lasso",
        CanvasTool::SelectionPen => "SelectionPen",
        CanvasTool::Text => "Text",
        CanvasTool::Hand => "Hand",
        CanvasTool::Rotate => "Rotate",
    }
}

pub fn parse_canvas_tool(raw: &str) -> Option<CanvasTool> {
    match raw
        .trim()
        .to_ascii_lowercase()
        .replace(['_', '-', ' '], "")
        .as_str()
    {
        "layeradjust" => Some(CanvasTool::LayerAdjust),
        "pen" | "brush" => Some(CanvasTool::Pen),
        "perspectivepen" => Some(CanvasTool::PerspectivePen),
        "spray" | "airbrush" => Some(CanvasTool::Spray),
        "scatter" | "splatter" => Some(CanvasTool::Scatter),
        "smudge" => Some(CanvasTool::Smudge),
        "grab" | "grabwarp" => Some(CanvasTool::Grab),
        "liquify" => Some(CanvasTool::Liquify),
        "crop" => Some(CanvasTool::Crop),
        "curvepen" | "curvebrush" => Some(CanvasTool::CurvePen),
        "vectorpen" | "pentool" | "bezierpen" => Some(CanvasTool::VectorPen),
        "shape" => Some(CanvasTool::Shape),
        "eraser" => Some(CanvasTool::Eraser),
        "intersecteraser" | "vectoreraser" | "lineeraser" => Some(CanvasTool::IntersectEraser),
        "bucket" | "fill" => Some(CanvasTool::Bucket),
        "enclosefill" | "enclose_fill" => Some(CanvasTool::EncloseFill),
        "magicwand" | "wand" => Some(CanvasTool::MagicWand),
        "eyedropper" | "picker" => Some(CanvasTool::Eyedropper),
        "selection" => Some(CanvasTool::Selection),
        "lasso" => Some(CanvasTool::Lasso),
        "selectionpen" => Some(CanvasTool::SelectionPen),
        "text" => Some(CanvasTool::Text),
        "hand" => Some(CanvasTool::Hand),
        "rotate" => Some(CanvasTool::Rotate),
        _ => None,
    }
}

pub fn shape_variant_name(v: &ShapeVariant) -> &'static str {
    match v {
        ShapeVariant::Rectangle => "Rectangle",
        ShapeVariant::Ellipse => "Ellipse",
        ShapeVariant::Triangle => "Triangle",
        ShapeVariant::Line => "Line",
    }
}

pub fn parse_shape_variant(raw: &str) -> ShapeVariant {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ellipse" | "circle" => ShapeVariant::Ellipse,
        "triangle" => ShapeVariant::Triangle,
        "line" => ShapeVariant::Line,
        _ => ShapeVariant::Rectangle,
    }
}

pub fn parse_text_align(raw: &str) -> TextAlign {
    match raw.trim().to_ascii_lowercase().as_str() {
        "center" => TextAlign::Center,
        "right" => TextAlign::Right,
        _ => TextAlign::Left,
    }
}

pub fn parse_text_orientation(raw: &str) -> TextOrientation {
    match raw.trim().to_ascii_lowercase().as_str() {
        "vertical" => TextOrientation::Vertical,
        _ => TextOrientation::Horizontal,
    }
}

// Older actions stored whole pixels in int_param and left p1 at zero.
pub(super) fn morphology_radius(p1: f64, int_param: i64) -> f64 {
    let px = if p1 == 0.0 || !p1.is_finite() {
        int_param as f64
    } else {
        p1
    };
    (px.clamp(0.0, 20.0) * 100.0).round() / 100.0
}

/// Apply scalar parameters shared by live adjustments and action playback.
pub fn apply_scalar_filter_params(
    session: &mut FilterSessionState,
    p1: f64,
    p2: f64,
    p3: f64,
    int_param: i64,
) {
    match session.kind {
        FilterKind::EdgeSoftening => {
            session.edge_softening_level = int_param.clamp(0, 9);
        }
        FilterKind::LineNarrow => {
            session.line_narrow_px = morphology_radius(p1, int_param);
        }
        FilterKind::FillExpand => {
            session.fill_expand_px = morphology_radius(p1, int_param);
        }
        FilterKind::GaussianBlur => {
            session.gaussian_blur_radius = p1.clamp(0.0, 1000.0);
        }
        FilterKind::LeakRemoval => {
            session.leak_removal_px = int_param.clamp(0, 20);
        }
        FilterKind::HueSaturation => {
            session.hue = p1.clamp(-180.0, 180.0);
            session.saturation = p2.clamp(-100.0, 100.0);
            session.lightness = p3.clamp(-100.0, 100.0);
        }
        FilterKind::BrightnessContrast => {
            session.brightness = p1.clamp(-100.0, 100.0);
            session.contrast = p2.clamp(-100.0, 100.0);
        }
        FilterKind::ColorRange => {
            session.color_range_target_colors = int_param.clamp(1, 256);
        }
        FilterKind::BlackWhite | FilterKind::ScanPaperDrawing => {
            let black = p1.clamp(0.0, 99.0);
            let white = p2.clamp(black + 1.0, 100.0);
            session.bw_black = black;
            session.bw_white = white;
            session.bw_midtone = p3.clamp(-100.0, 100.0);
        }
        FilterKind::Binarize => {
            session.binarize_threshold = int_param.clamp(0, 255);
        }
        FilterKind::Invert => {}
    }
}

/// Extract scalar `(p1, p2, p3, int_param)` from a `FilterSessionState` for action recording.
pub fn extract_scalar_filter_params(session: &FilterSessionState) -> (f64, f64, f64, i64) {
    match session.kind {
        FilterKind::EdgeSoftening => (0.0, 0.0, 0.0, session.edge_softening_level),
        FilterKind::LineNarrow => (session.line_narrow_px, 0.0, 0.0, 0),
        FilterKind::FillExpand => (session.fill_expand_px, 0.0, 0.0, 0),
        FilterKind::GaussianBlur => (session.gaussian_blur_radius, 0.0, 0.0, 0),
        FilterKind::LeakRemoval => (0.0, 0.0, 0.0, session.leak_removal_px),
        FilterKind::HueSaturation => (session.hue, session.saturation, session.lightness, 0),
        FilterKind::BrightnessContrast => (session.brightness, session.contrast, 0.0, 0),
        FilterKind::ColorRange => (0.0, 0.0, 0.0, session.color_range_target_colors),
        FilterKind::BlackWhite | FilterKind::ScanPaperDrawing => {
            (session.bw_black, session.bw_white, session.bw_midtone, 0)
        }
        FilterKind::Binarize => (0.0, 0.0, 0.0, session.binarize_threshold),
        FilterKind::Invert => (0.0, 0.0, 0.0, 0),
    }
}

/// Build human-readable summary & detail lines for a recorded filter step.
pub fn describe_filter_step(
    kind: &FilterKind,
    p1: f64,
    p2: f64,
    p3: f64,
    int_param: i64,
) -> (String, String, Vec<String>) {
    let title = filter_kind_display_name(kind).to_string();
    let mut details = vec![format!("滤镜: {}", filter_kind_name(kind))];
    let summary = match kind {
        FilterKind::GaussianBlur => {
            details.push(format!("半径: {p1:.1} px"));
            format!("半径 {p1:.1} px")
        }
        FilterKind::HueSaturation => {
            details.push(format!("色相: {p1:.0}, 饱和度: {p2:.0}, 明度: {p3:.0}"));
            format!("H {p1:.0} / S {p2:.0} / L {p3:.0}")
        }
        FilterKind::BrightnessContrast => {
            details.push(format!("亮度: {p1:.0}, 对比度: {p2:.0}"));
            format!("亮度 {p1:.0}，对比度 {p2:.0}")
        }
        FilterKind::BlackWhite => {
            details.push(format!("黑点: {p1:.0}%, 白点: {p2:.0}%, 中间调: {p3:.0}"));
            format!("黑白 ({p1:.0}% / {p2:.0}%)")
        }
        FilterKind::EdgeSoftening => {
            details.push(format!("强度等级: {int_param}"));
            format!("强度 {int_param}")
        }
        FilterKind::LineNarrow => {
            let px = morphology_radius(p1, int_param);
            details.push(format!("收窄像素: {px:.2} px"));
            format!("{px:.2} px")
        }
        FilterKind::FillExpand => {
            let px = morphology_radius(p1, int_param);
            details.push(format!("扩展像素: {px:.2} px"));
            format!("{px:.2} px")
        }
        FilterKind::LeakRemoval => {
            details.push(format!("去漏色像素: {int_param} px"));
            format!("{int_param} px")
        }
        FilterKind::ColorRange => {
            details.push(format!("目标颜色数: {int_param}"));
            format!("减色至 {int_param} 色")
        }
        FilterKind::Binarize => {
            details.push(format!("阈值: {int_param}"));
            format!("阈值 {int_param}")
        }
        FilterKind::ScanPaperDrawing => {
            details.push(format!("黑点: {p1:.0}%, 白点: {p2:.0}%, 中间调: {p3:.0}"));
            format!("提取线稿 ({p1:.0}% / {p2:.0}%)")
        }
        FilterKind::Invert => "反转 RGB 通道".to_string(),
    };
    (title, summary, details)
}

// =============================================================================
// Relative Layer Target Helpers
// =============================================================================

/// Resolve a recorded `LayerTargetRef` relative to the active document.
pub fn resolve_layer_target_for_recording(doc: &LiveDocument, layer_id: &str) -> LayerTargetRef {
    if layer_id.is_empty() || doc.selected_layer_id == layer_id {
        LayerTargetRef::Active
    } else if let Some(layer) = doc.layers.iter().find(|l| l.id == layer_id) {
        LayerTargetRef::ByName(layer.name.clone())
    } else {
        LayerTargetRef::ById(layer_id.to_string())
    }
}

/// Resolve a `LayerTargetRef` into a concrete layer ID during action playback.
/// Note: `doc.layers` is ordered bottom-to-top (`0` = bottom, `len - 1` = top).
pub fn resolve_layer_id_for_playback(
    doc: &LiveDocument,
    target_ref: &LayerTargetRef,
) -> Option<String> {
    if doc.layers.is_empty() {
        return None;
    }
    match target_ref {
        LayerTargetRef::Active => doc
            .selected_layer()
            .map(|l| l.id.clone())
            .or_else(|| doc.layers.last().map(|l| l.id.clone())),
        LayerTargetRef::ByName(name) => doc
            .layers
            .iter()
            .find(|l| l.name == *name)
            .or_else(|| {
                doc.layers
                    .iter()
                    .find(|l| l.name.eq_ignore_ascii_case(name))
            })
            .map(|l| l.id.clone()),
        LayerTargetRef::Forward => {
            let idx = doc.selected_layer_index().unwrap_or(0);
            let next = (idx + 1).min(doc.layers.len() - 1);
            Some(doc.layers[next].id.clone())
        }
        LayerTargetRef::Backward => {
            let idx = doc.selected_layer_index().unwrap_or(0);
            let prev = idx.saturating_sub(1);
            Some(doc.layers[prev].id.clone())
        }
        LayerTargetRef::Front => doc.layers.last().map(|l| l.id.clone()),
        LayerTargetRef::Back => doc.layers.first().map(|l| l.id.clone()),
        LayerTargetRef::ById(id) => doc
            .layers
            .iter()
            .find(|l| l.id == *id)
            .map(|l| l.id.clone()),
    }
}

pub fn parse_relative_direction(direction: &str) -> Option<LayerTargetRef> {
    match direction.trim().to_ascii_lowercase().as_str() {
        "up" | "forward" | "above" | "next" => Some(LayerTargetRef::Forward),
        "down" | "backward" | "below" | "prev" | "previous" => Some(LayerTargetRef::Backward),
        "top" | "front" | "first" => Some(LayerTargetRef::Front),
        "bottom" | "back" | "last" => Some(LayerTargetRef::Back),
        _ => None,
    }
}

// =============================================================================
// Stroke Point Parsing & Thinning
// =============================================================================

/// Parse `points_json` from either `[[x, y], ...]` / `[[x, y, p], ...]` or
/// `[{"x": ..., "y": ..., "pressure": ...}, ...]`.
pub fn parse_stroke_points_json(points_json: &str) -> Result<Vec<RecordedStrokePoint>, String> {
    let value: Value =
        serde_json::from_str(points_json).map_err(|e| format!("无效的轨迹点 JSON: {e}"))?;
    let Some(arr) = value.as_array() else {
        return Err("轨迹点 JSON 必须为数组".to_string());
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        match item {
            Value::Array(pair) if pair.len() >= 2 => {
                let x = pair[0]
                    .as_f64()
                    .ok_or_else(|| "轨迹点 x 坐标无效".to_string())?;
                let y = pair[1]
                    .as_f64()
                    .ok_or_else(|| "轨迹点 y 坐标无效".to_string())?;
                let pressure = pair
                    .get(2)
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0)
                    .clamp(0.05, 1.0);
                let tilt_x = pair.get(3).and_then(Value::as_f64).unwrap_or(0.0);
                let tilt_y = pair.get(4).and_then(Value::as_f64).unwrap_or(0.0);
                let dt_ms = pair.get(5).and_then(Value::as_f64).unwrap_or(8.0).max(0.0);
                out.push(RecordedStrokePoint {
                    x,
                    y,
                    pressure,
                    tilt_x,
                    tilt_y,
                    dt_ms,
                });
            }
            Value::Object(_) => {
                let pt: RecordedStrokePoint = serde_json::from_value(item.clone())
                    .map_err(|e| format!("解析轨迹点对象失败: {e}"))?;
                out.push(pt);
            }
            _ => {
                return Err("每个轨迹点必须是 [x, y, pressure?] 数组或点对象".to_string());
            }
        }
    }
    Ok(out)
}

/// Parse polygon points JSON (`[[x, y], ...]` or `[{"x": ..., "y": ...}, ...]`).
pub fn parse_polygon_points_json(points_json: &str) -> Result<Vec<Point2>, String> {
    let pts = parse_stroke_points_json(points_json)?;
    Ok(pts.into_iter().map(|p| Point2::new(p.x, p.y)).collect())
}

pub(super) fn uses_timed_samples(tool: &CanvasTool) -> bool {
    matches!(
        tool,
        CanvasTool::Pen
            | CanvasTool::Eraser
            | CanvasTool::IntersectEraser
            | CanvasTool::SelectionPen
            | CanvasTool::Liquify
    )
}

/// Lightweight Douglas-Peucker simplification to keep recorded tool strokes compact
/// while preserving cumulative `dt_ms` across thinned points.
pub(super) fn simplify_stroke_points(
    points: Vec<RecordedStrokePoint>,
    max_points: usize,
) -> Vec<RecordedStrokePoint> {
    if points.len() <= max_points || points.len() <= 2 {
        return points;
    }
    let mut epsilon = 0.75_f64;
    let mut current = points;
    for _ in 0..6 {
        let mut keep = vec![false; current.len()];
        keep[0] = true;
        keep[current.len() - 1] = true;
        dp_mark(&current, 0, current.len() - 1, epsilon, &mut keep);
        let mut thinned = Vec::with_capacity(current.len());
        let mut carried_dt = 0.0_f64;
        for (pt, &k) in current.iter().zip(keep.iter()) {
            if k {
                let mut kept = *pt;
                kept.dt_ms += carried_dt;
                carried_dt = 0.0;
                thinned.push(kept);
            } else {
                carried_dt += pt.dt_ms.max(0.0);
            }
        }
        current = thinned;
        if current.len() <= max_points {
            return current;
        }
        epsilon *= 1.8;
    }
    // Uniform stride cap as final safeguard while keeping endpoints and total duration.
    let stride = (current.len() as f64 / max_points.max(2) as f64).ceil() as usize;
    let mut capped = Vec::with_capacity(max_points);
    let mut carried_dt = 0.0_f64;
    for (i, pt) in current.iter().enumerate() {
        if i == 0 || i + 1 == current.len() || i % stride.max(1) == 0 {
            let mut kept = *pt;
            kept.dt_ms += carried_dt;
            carried_dt = 0.0;
            capped.push(kept);
        } else {
            carried_dt += pt.dt_ms.max(0.0);
        }
    }
    capped
}

fn dp_mark(pts: &[RecordedStrokePoint], start: usize, end: usize, epsilon: f64, keep: &mut [bool]) {
    if end <= start + 1 {
        return;
    }
    let a = pts[start];
    let b = pts[end];
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx * dx + dy * dy;
    let mut best_dist = -1.0_f64;
    let mut best_idx = start;

    for (i, p) in pts.iter().enumerate().take(end).skip(start + 1) {
        let dist = if len_sq <= 1e-12 {
            ((p.x - a.x).powi(2) + (p.y - a.y).powi(2)).sqrt()
        } else {
            let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
            let proj_x = a.x + t * dx;
            let proj_y = a.y + t * dy;
            ((p.x - proj_x).powi(2) + (p.y - proj_y).powi(2)).sqrt()
        };
        if dist > best_dist {
            best_dist = dist;
            best_idx = i;
        }
    }

    if best_dist > epsilon && best_idx > start && best_idx < end {
        keep[best_idx] = true;
        dp_mark(pts, start, best_idx, epsilon, keep);
        dp_mark(pts, best_idx, end, epsilon, keep);
    }
}

// =============================================================================
// Async Waker Adapter for `bern::script::Evaluation`
