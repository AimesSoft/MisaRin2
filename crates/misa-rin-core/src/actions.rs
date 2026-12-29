//! Photoshop-grade Actions runtime for MisaRin2:
//! - Persistent action library (`user_data_dir/actions/actions_library.json` on Native,
//!   `bern::storage::Store::host()` on WASM) + `.mra` / `.json` / Photoshop `.atn` I/O
//! - Non-reentrant command & tool-stroke recorder with relative layer target resolution
//! - Deadlock-free async playback state machine (Accelerated / StepByStep / PauseSeconds,
//!   Modal Control dialog pauses, Insert Stop prompts, `bern::script` JS steps via `bern.cli`,
//!   and non-blocking `bern::script::host::dispatch_cli` fallback)
//! - Photoshop-style Batch processor (`OpenedFiles` and `Folder` sources; `None` / `SaveAndClose` /
//!   `Folder` destinations)

use std::collections::HashSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context as TaskContext, Poll, Wake, Waker as StdWaker};
use std::time::Duration;

use bern::CommandError;
use misa_rin_creative::Point2;
use misa_rin_formats::{
    actions::{
        ActionDef, ActionLabelColor as FormatActionLabelColor, ActionLibrary,
        ActionPlaybackMode as FormatActionPlaybackMode, ActionSet, ActionStep, ActionStepKind,
        LayerTargetRef, RecordedStrokePoint, default_action_library, export_action_set_json,
        import_action_sets_from_json, parse_action_library_json, serialize_action_library_json,
    },
    atn::parse_atn_bytes,
    blend::blend_argb,
    export::{
        BitmapFormat, ExportMode, ExportOptions, ResampleFilter, export_document,
        import_image_as_document,
    },
    preferences::{SprayMode as PrefSprayMode, round_stroke_width, round_stroke_width_clamped},
    psd_export::export_psd_bytes,
    rin::{self, CanvasTextData as RinTextData, now_micros},
};
use misa_rin_protocol::misarin::{
    ActionExecutionStatus, ActionItemSummary, ActionLabelColor, ActionModalPrefill,
    ActionPlaybackMode, ActionSetSummary, ActionShortcutSlot, ActionStepSummary,
    ActionStopPromptState, ActionsState, BatchDestinationKind, BatchProcessState, BatchSourceKind,
    BitmapExportFormat, BlendMode, CanvasAnchor, CanvasTool, DialogKind, ExportModeKind,
    FilterKind, FilterSessionState, ResampleMode, SelectionPenMode, ShapeVariant, TextAlign,
    TextOrientation,
};
use serde_json::{Map, Value, json};

use crate::{
    clock::MonotonicInstant,
    core_state::{
        CoreState, DEVICE_MOUSE, DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP,
        bucket_texture_from_action_tag, bucket_texture_kind_from_pref, normalize_opaque_color_argb,
        parse_hex_argb, swallow_mode_from_pref,
    },
    document::{
        LiveDocument, LiveLayer, blend_to_rin, mix_selected_argb, text_align_to_rin,
        text_orientation_to_rin,
    },
    file_io, mem_images, native_bridge,
};

#[cfg(target_family = "wasm")]
const WASM_ACTIONS_STORAGE_KEY: &str = "actions_library.json";

static ACTION_ID_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_action_uid(prefix: &str) -> String {
    let seq = ACTION_ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{}_{seq}", now_micros())
}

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
fn morphology_radius(p1: f64, int_param: i64) -> f64 {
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

fn uses_timed_samples(tool: &CanvasTool) -> bool {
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
fn simplify_stroke_points(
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
// =============================================================================

struct EngineWakeAdapter {
    waker: Option<bern::wake::Waker>,
}

impl Wake for EngineWakeAdapter {
    fn wake(self: Arc<Self>) {
        if let Some(ref w) = self.waker {
            w.wake();
        }
        native_bridge::wake_ui();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        if let Some(ref w) = self.waker {
            w.wake();
        }
        native_bridge::wake_ui();
    }
}

fn make_engine_std_waker() -> StdWaker {
    StdWaker::from(Arc::new(EngineWakeAdapter {
        waker: bern::wake::waker(),
    }))
}

// =============================================================================
// Runtime State Machine Types
// =============================================================================

#[derive(Debug, Clone, PartialEq)]
pub enum WaitingDialogTarget {
    Filter(FilterKind),
    FreeTransform,
    Dialog(DialogKind),
}

pub struct PendingCliDispatch {
    pub target: String,
    pub result: Arc<Mutex<Option<std::result::Result<Value, bern::script::CliError>>>>,
}

pub enum PlaybackPhase {
    Running,
    WaitingTimer {
        resume_at: Option<MonotonicInstant>,
    },
    WaitingDialog {
        target: WaitingDialogTarget,
    },
    WaitingStop,
    WaitingScript {
        title: String,
        eval: bern::script::Evaluation,
    },
    WaitingCli {
        pending: PendingCliDispatch,
    },
}

pub struct ActivePlayback {
    pub action_id: String,
    pub action_name: String,
    pub steps: Vec<ActionStep>,
    pub next_index: usize,
    pub current_step_id: Option<String>,
    pub phase: PlaybackPhase,
}

#[derive(Debug, Clone)]
pub enum BatchTarget {
    OpenTab {
        tab_id: String,
        display_name: String,
    },
    File {
        url: String,
        display_name: String,
    },
}

#[derive(Debug, Clone)]
pub struct ActiveBatch {
    pub action_id: String,
    pub action_name: String,
    pub items: Vec<BatchTarget>,
    pub current_index: usize,
    pub opened_temp_tab_id: Option<String>,
    pub current_source_url: Option<String>,
    pub dest_kind: BatchDestinationKind,
    pub dest_folder: String,
    pub export_format: BitmapExportFormat,
    pub file_prefix: String,
    pub file_suffix: String,
    pub stop_on_error: bool,
    pub processed_files: i64,
    pub failed_files: i64,
    pub errors: Vec<String>,
    pub original_active_tab_id: Option<String>,
}

/// Additional brush/tool fidelity metadata captured alongside a `BrushStroke`.
#[derive(Debug, Clone, Default)]
pub struct StrokeRecordMeta {
    pub brush_id: Option<String>,
    pub stabilizer_strength: Option<f64>,
    pub stabilizer_curve: Option<u8>,
    pub streamline_strength: Option<f64>,
    pub spray_mode: Option<String>,
    pub smudge_strength: Option<f64>,
    pub smudge_softness: Option<f64>,
    pub liquify_strength: Option<f64>,
    pub liquify_softness: Option<f64>,
    pub liquify_mix: Option<f64>,
    pub liquify_options: Option<misa_rin_formats::preferences::LiquifyOptions>,
}

#[derive(Debug, Clone)]
pub struct InProgressStrokeCapture {
    pub tool: CanvasTool,
    pub color_argb: u32,
    pub brush_size: f64,
    pub opacity: f64,
    pub hardness: f64,
    pub erase: bool,
    pub meta: StrokeRecordMeta,
    pub last_timestamp_ms: f64,
    pub points: Vec<RecordedStrokePoint>,
}

/// Complete Actions runtime stored inside `CoreState`.
pub struct ActionsRuntime {
    pub storage_path: PathBuf,
    pub library: ActionLibrary,
    pub selected_set_id: String,
    pub selected_action_id: String,
    pub selected_step_id: String,
    pub is_recording: bool,
    pub recording_action_id: String,
    pub is_replaying: bool,
    /// Flow and curve revision apply only to the recorded down packet.
    /// A paused action can still accept live input.
    pub(crate) replay_smoothing: Option<(bool, u8)>,
    pub active_playback: Option<ActivePlayback>,
    pub active_batch: Option<ActiveBatch>,
    pub panel_open_revision: i64,
    pub mutation_revision: u64,
    /// Monotonic counter bumped on every `save()` so `protocol_state_fingerprint()`
    /// never misses in-place library mutations (reorders, renames, toggles, script edits).
    save_revision: AtomicU64,
    /// Deferred persistence flag set while recording steps so rapid canvas strokes
    /// never block pointer-up with repeated full-library disk writes.
    dirty_recording_save: AtomicBool,
    #[cfg(test)]
    save_write_count: AtomicU64,
    pub modal_prefill: ActionModalPrefill,
    pub stop_prompt: ActionStopPromptState,
    pub batch_state: BatchProcessState,
    pub status_message: String,
    pub last_error: String,
    pub stroke_capture: Option<InProgressStrokeCapture>,
    /// Lazily-created persistent `bern::script::Context` wrapped in `Mutex` so `ActionsRuntime`
    /// remains `Send + Sync` across all targets (including Boa `mpsc::Sender`).
    script_context: Mutex<Option<bern::script::Context>>,
}

impl Drop for ActionsRuntime {
    fn drop(&mut self) {
        self.flush_pending_recording_save();
    }
}

impl ActionsRuntime {
    pub fn load(user_data_dir: &Path) -> Self {
        let storage_path = user_data_dir.join("actions").join("actions_library.json");
        let library = Self::load_library_from_storage(&storage_path);
        let mut rt = Self {
            storage_path,
            library,
            selected_set_id: String::new(),
            selected_action_id: String::new(),
            selected_step_id: String::new(),
            is_recording: false,
            recording_action_id: String::new(),
            is_replaying: false,
            replay_smoothing: None,
            active_playback: None,
            active_batch: None,
            panel_open_revision: 0,
            mutation_revision: 0,
            save_revision: AtomicU64::new(0),
            dirty_recording_save: AtomicBool::new(false),
            #[cfg(test)]
            save_write_count: AtomicU64::new(0),
            modal_prefill: default_modal_prefill(),
            stop_prompt: ActionStopPromptState {
                active: false,
                action_name: String::new(),
                message: String::new(),
                allow_continue: true,
            },
            batch_state: BatchProcessState {
                running: false,
                total_files: 0,
                processed_files: 0,
                failed_files: 0,
                current_file: String::new(),
                last_report: String::new(),
                last_error: String::new(),
            },
            status_message: String::new(),
            last_error: String::new(),
            stroke_capture: None,
            script_context: Mutex::new(None),
        };
        rt.ensure_valid_selection();
        rt
    }

    fn load_library_from_storage(storage_path: &Path) -> ActionLibrary {
        #[cfg(not(target_family = "wasm"))]
        {
            if let Ok(bytes) = std::fs::read(storage_path) {
                if !bytes.iter().all(|b| b.is_ascii_whitespace()) {
                    if let Ok(lib) = parse_action_library_json(&bytes) {
                        return lib;
                    }
                }
            }
            default_action_library()
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = storage_path;
            let store = bern::storage::Store::host();
            if let Ok(Some(bytes)) = store.read(WASM_ACTIONS_STORAGE_KEY) {
                if !bytes.iter().all(|b| b.is_ascii_whitespace()) {
                    if let Ok(lib) = parse_action_library_json(&bytes) {
                        return lib;
                    }
                }
            }
            default_action_library()
        }
    }

    pub fn save(&self) {
        self.save_revision.fetch_add(1, Ordering::Relaxed);
        self.dirty_recording_save.store(false, Ordering::Release);
        let Ok(bytes) = serialize_action_library_json(&self.library) else {
            return;
        };
        #[cfg(test)]
        self.save_write_count.fetch_add(1, Ordering::Relaxed);
        #[cfg(not(target_family = "wasm"))]
        {
            if let Some(parent) = self.storage_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&self.storage_path, &bytes);
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = bern::storage::Store::host().write(WASM_ACTIONS_STORAGE_KEY, &bytes);
        }
    }

    /// Flush deferred recording steps to disk if any were buffered during active recording.
    pub fn flush_pending_recording_save(&self) {
        if self.dirty_recording_save.swap(false, Ordering::AcqRel) {
            self.save();
        }
    }

    #[inline]
    pub fn is_recording_active(&self) -> bool {
        self.is_recording && !self.is_replaying && !self.recording_action_id.is_empty()
    }

    #[inline]
    pub fn is_tool_recording_active(&self) -> bool {
        self.is_recording_active() && self.library.allow_tool_recording
    }

    pub fn ensure_valid_selection(&mut self) {
        if self.library.sets.is_empty() {
            self.selected_set_id.clear();
            self.selected_action_id.clear();
            self.selected_step_id.clear();
            return;
        }
        if !self
            .library
            .sets
            .iter()
            .any(|s| s.id == self.selected_set_id)
        {
            self.selected_set_id = self.library.sets[0].id.clone();
        }
        let action_exists = self.find_action(&self.selected_action_id).is_some();
        if !action_exists {
            self.selected_action_id = self
                .library
                .sets
                .iter()
                .find(|s| s.id == self.selected_set_id)
                .and_then(|s| s.actions.first())
                .or_else(|| self.library.sets.iter().find_map(|s| s.actions.first()))
                .map(|a| a.id.clone())
                .unwrap_or_default();
            self.selected_step_id.clear();
        }
        if !self.selected_step_id.is_empty() {
            let step_exists = self
                .find_action(&self.selected_action_id)
                .is_some_and(|a| a.steps.iter().any(|st| st.id == self.selected_step_id));
            if !step_exists {
                self.selected_step_id.clear();
            }
        }
    }

    pub fn find_set(&self, set_id: &str) -> Option<&ActionSet> {
        self.library.sets.iter().find(|s| s.id == set_id)
    }

    pub fn find_set_mut(&mut self, set_id: &str) -> Option<&mut ActionSet> {
        self.library.sets.iter_mut().find(|s| s.id == set_id)
    }

    pub fn find_action(&self, action_id: &str) -> Option<&ActionDef> {
        self.library
            .sets
            .iter()
            .find_map(|s| s.actions.iter().find(|a| a.id == action_id))
    }

    pub fn find_action_mut(&mut self, action_id: &str) -> Option<&mut ActionDef> {
        self.library
            .sets
            .iter_mut()
            .find_map(|s| s.actions.iter_mut().find(|a| a.id == action_id))
    }

    pub fn find_set_id_for_action(&self, action_id: &str) -> Option<String> {
        self.library.sets.iter().find_map(|s| {
            s.actions
                .iter()
                .any(|a| a.id == action_id)
                .then(|| s.id.clone())
        })
    }

    /// Map internal runtime + library state to the Bern protocol `ActionsState` snapshot.
    pub fn build_protocol_state(&self) -> ActionsState {
        let playing_action_id = self
            .active_playback
            .as_ref()
            .map(|p| p.action_id.clone())
            .unwrap_or_default();
        let playing_step_id = self
            .active_playback
            .as_ref()
            .and_then(|p| p.current_step_id.clone())
            .unwrap_or_default();

        let mut shortcut_slots = Vec::new();
        let mut sets = Vec::with_capacity(self.library.sets.len());

        for set in &self.library.sets {
            let mut actions = Vec::with_capacity(set.actions.len());
            for action in &set.actions {
                if !action.shortcut.trim().is_empty() {
                    shortcut_slots.push(ActionShortcutSlot {
                        action_id: action.id.clone(),
                        shortcut: action.shortcut.trim().to_string(),
                    });
                }

                let mut dialog_steps = 0usize;
                let mut modal_on_steps = 0usize;
                // Only serialize full step rows when the action is expanded (or tiny <= 32 steps).
                // Collapsed large AI-generated actions (hundreds/thousands of steps) skip step cloning
                // entirely while keeping `step_count` and `modal_state` 100% accurate.
                let emit_steps = (set.expanded && action.expanded) || action.steps.len() <= 32;
                let mut steps = if emit_steps {
                    Vec::with_capacity(action.steps.len())
                } else {
                    Vec::new()
                };

                for step in &action.steps {
                    if step.has_dialog {
                        dialog_steps += 1;
                        if step.modal_control {
                            modal_on_steps += 1;
                        }
                    }
                    if !emit_steps {
                        continue;
                    }
                    let (kind_tag, stop_message, stop_allow_continue) = match &step.kind {
                        ActionStepKind::Command { .. } => {
                            ("command".to_string(), String::new(), true)
                        }
                        ActionStepKind::Stop {
                            message,
                            allow_continue,
                        } => ("stop".to_string(), message.clone(), *allow_continue),
                        ActionStepKind::MenuItem { .. } => {
                            ("menu_item".to_string(), String::new(), true)
                        }
                        ActionStepKind::Script { .. } => {
                            ("script".to_string(), String::new(), true)
                        }
                        ActionStepKind::BrushStroke { .. } => {
                            ("brush_stroke".to_string(), String::new(), true)
                        }
                        ActionStepKind::UnsupportedImported { .. } => {
                            ("unsupported".to_string(), String::new(), true)
                        }
                    };
                    // Avoid joining huge multi-line details for collapsed steps; keep a 1-char marker
                    // only when summary is empty so the disclosure triangle remains visible.
                    let details = if step.expanded {
                        step.detail_lines.join("\n")
                    } else if step.summary.is_empty() && !step.detail_lines.is_empty() {
                        " ".to_string()
                    } else {
                        String::new()
                    };
                    steps.push(ActionStepSummary {
                        id: step.id.clone(),
                        name: step.name.clone(),
                        summary: step.summary.clone(),
                        details,
                        enabled: step.enabled,
                        modal_control: step.modal_control,
                        has_dialog: step.has_dialog,
                        expanded: step.expanded,
                        is_playing: playing_action_id == action.id && playing_step_id == step.id,
                        kind_tag,
                        stop_message,
                        stop_allow_continue,
                        // Never ship raw JS script bodies across UI FFI on every state update.
                        script_code: String::new(),
                    });
                }

                let modal_state = if dialog_steps == 0 || modal_on_steps == 0 {
                    0
                } else if modal_on_steps == dialog_steps {
                    2
                } else {
                    1
                };

                actions.push(ActionItemSummary {
                    id: action.id.clone(),
                    set_id: set.id.clone(),
                    name: action.name.clone(),
                    color: label_color_to_protocol(action.color),
                    shortcut: action.shortcut.clone(),
                    enabled: action.enabled,
                    expanded: action.expanded,
                    modal_state,
                    step_count: action.steps.len() as i64,
                    is_recording: self.is_recording && self.recording_action_id == action.id,
                    is_playing: playing_action_id == action.id,
                    steps,
                });
            }

            sets.push(ActionSetSummary {
                id: set.id.clone(),
                name: set.name.clone(),
                expanded: set.expanded,
                action_count: set.actions.len() as i64,
                actions,
            });
        }

        let status = match self.active_playback.as_ref().map(|p| &p.phase) {
            Some(PlaybackPhase::WaitingDialog { .. }) => ActionExecutionStatus::WaitingDialog,
            Some(PlaybackPhase::WaitingStop) => ActionExecutionStatus::WaitingStop,
            Some(PlaybackPhase::WaitingScript { .. }) | Some(PlaybackPhase::WaitingCli { .. }) => {
                ActionExecutionStatus::WaitingScript
            }
            Some(_) => {
                if self.active_batch.is_some() {
                    ActionExecutionStatus::BatchRunning
                } else {
                    ActionExecutionStatus::Playing
                }
            }
            None => {
                if self.active_batch.is_some() {
                    ActionExecutionStatus::BatchRunning
                } else if self.is_recording {
                    ActionExecutionStatus::Recording
                } else {
                    ActionExecutionStatus::Idle
                }
            }
        };

        ActionsState {
            sets,
            selected_set_id: self.selected_set_id.clone(),
            selected_action_id: self.selected_action_id.clone(),
            selected_step_id: self.selected_step_id.clone(),
            status,
            recording_action_id: if self.is_recording {
                self.recording_action_id.clone()
            } else {
                String::new()
            },
            playing_action_id,
            playing_step_id,
            button_mode: self.library.button_mode,
            allow_tool_recording: self.library.allow_tool_recording,
            playback_mode: playback_mode_to_protocol(self.library.playback_options.mode),
            pause_seconds: self.library.playback_options.pause_seconds,
            panel_open_revision: self.panel_open_revision,
            shortcut_slots,
            modal_prefill: self.modal_prefill.clone(),
            stop_prompt: self.stop_prompt.clone(),
            batch: self.batch_state.clone(),
            status_message: self.status_message.clone(),
            last_error: self.last_error.clone(),
        }
    }

    /// Zero-allocation placeholder `ActionsState` used by `std::mem::replace` when
    /// moving an unchanged `ActionsState` from the previous snapshot into the next.
    pub fn empty_protocol_state() -> ActionsState {
        ActionsState {
            sets: Vec::new(),
            selected_set_id: String::new(),
            selected_action_id: String::new(),
            selected_step_id: String::new(),
            status: ActionExecutionStatus::Idle,
            recording_action_id: String::new(),
            playing_action_id: String::new(),
            playing_step_id: String::new(),
            button_mode: false,
            allow_tool_recording: false,
            playback_mode: ActionPlaybackMode::Accelerated,
            pause_seconds: 0.0,
            panel_open_revision: 0,
            shortcut_slots: Vec::new(),
            modal_prefill: default_modal_prefill(),
            stop_prompt: ActionStopPromptState {
                active: false,
                action_name: String::new(),
                message: String::new(),
                allow_continue: true,
            },
            batch: BatchProcessState {
                running: false,
                total_files: 0,
                processed_files: 0,
                failed_files: 0,
                current_file: String::new(),
                last_report: String::new(),
                last_error: String::new(),
            },
            status_message: String::new(),
            last_error: String::new(),
        }
    }

    /// Fast O(sets + actions) fingerprint of everything projected into `ActionsState`.
    /// Lets `CoreState::build_protocol_state_reusing` reuse `prev.actions` in O(1) whenever
    /// unrelated canvas/tool/hover/perf ticks occur.
    pub fn protocol_state_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.mutation_revision.hash(&mut h);
        self.save_revision.load(Ordering::Relaxed).hash(&mut h);
        self.selected_set_id.hash(&mut h);
        self.selected_action_id.hash(&mut h);
        self.selected_step_id.hash(&mut h);
        self.is_recording.hash(&mut h);
        self.recording_action_id.hash(&mut h);
        self.is_replaying.hash(&mut h);
        self.panel_open_revision.hash(&mut h);
        self.status_message.hash(&mut h);
        self.last_error.hash(&mut h);
        self.library.button_mode.hash(&mut h);
        self.library.allow_tool_recording.hash(&mut h);
        (self.library.playback_options.mode as u8).hash(&mut h);
        self.library
            .playback_options
            .pause_seconds
            .to_bits()
            .hash(&mut h);
        if let Some(pb) = &self.active_playback {
            1u8.hash(&mut h);
            pb.action_id.hash(&mut h);
            pb.current_step_id.hash(&mut h);
            let phase_tag: u8 = match &pb.phase {
                PlaybackPhase::Running => 1,
                PlaybackPhase::WaitingTimer { .. } => 2,
                PlaybackPhase::WaitingDialog { .. } => 3,
                PlaybackPhase::WaitingStop => 4,
                PlaybackPhase::WaitingScript { .. } => 5,
                PlaybackPhase::WaitingCli { .. } => 6,
            };
            phase_tag.hash(&mut h);
        } else {
            0u8.hash(&mut h);
        }
        self.active_batch.is_some().hash(&mut h);
        self.batch_state.running.hash(&mut h);
        self.batch_state.total_files.hash(&mut h);
        self.batch_state.processed_files.hash(&mut h);
        self.batch_state.failed_files.hash(&mut h);
        self.batch_state.current_file.hash(&mut h);
        self.batch_state.last_report.hash(&mut h);
        self.batch_state.last_error.hash(&mut h);
        self.modal_prefill.revision.hash(&mut h);
        self.modal_prefill.active.hash(&mut h);
        std::mem::discriminant(&self.modal_prefill.dialog).hash(&mut h);
        self.stop_prompt.active.hash(&mut h);
        self.stop_prompt.action_name.hash(&mut h);
        self.stop_prompt.message.hash(&mut h);
        self.stop_prompt.allow_continue.hash(&mut h);
        self.library.sets.len().hash(&mut h);
        for s in &self.library.sets {
            s.id.hash(&mut h);
            s.expanded.hash(&mut h);
            s.actions.len().hash(&mut h);
            for a in &s.actions {
                a.id.hash(&mut h);
                a.expanded.hash(&mut h);
                a.enabled.hash(&mut h);
                a.steps.len().hash(&mut h);
            }
        }
        h.finish().max(1)
    }

    // =========================================================================
    // CRUD & Panel Management
    // =========================================================================

    pub fn open_panel(&mut self) {
        self.panel_open_revision = self.panel_open_revision.saturating_add(1);
    }

    pub fn select_set(&mut self, set_id: &str) -> Result<(), String> {
        let set = self
            .find_set(set_id)
            .ok_or_else(|| format!("未找到动作组: {set_id}"))?;
        let first_action = set
            .actions
            .first()
            .map(|a| a.id.clone())
            .unwrap_or_default();
        self.selected_set_id = set_id.to_string();
        if !self
            .find_set(set_id)
            .is_some_and(|s| s.actions.iter().any(|a| a.id == self.selected_action_id))
        {
            self.selected_action_id = first_action;
            self.selected_step_id.clear();
        }
        Ok(())
    }

    pub fn select_action(&mut self, action_id: &str) -> Result<(), String> {
        let set_id = self
            .find_set_id_for_action(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        self.selected_set_id = set_id;
        self.selected_action_id = action_id.to_string();
        self.selected_step_id.clear();
        Ok(())
    }

    pub fn select_step(&mut self, action_id: &str, step_id: &str) -> Result<(), String> {
        let set_id = self
            .find_set_id_for_action(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        let exists = self
            .find_action(action_id)
            .is_some_and(|a| a.steps.iter().any(|s| s.id == step_id));
        if !exists {
            return Err(format!("未找到动作步骤: {step_id}"));
        }
        self.selected_set_id = set_id;
        self.selected_action_id = action_id.to_string();
        self.selected_step_id = step_id.to_string();
        Ok(())
    }

    pub fn toggle_set_expanded(&mut self, set_id: &str) -> Result<(), String> {
        let set = self
            .find_set_mut(set_id)
            .ok_or_else(|| format!("未找到动作组: {set_id}"))?;
        set.expanded = !set.expanded;
        self.save();
        Ok(())
    }

    pub fn toggle_action_expanded(&mut self, action_id: &str) -> Result<(), String> {
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        act.expanded = !act.expanded;
        self.save();
        Ok(())
    }

    pub fn toggle_step_expanded(&mut self, action_id: &str, step_id: &str) -> Result<(), String> {
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        let step = act
            .steps
            .iter_mut()
            .find(|s| s.id == step_id)
            .ok_or_else(|| format!("未找到动作步骤: {step_id}"))?;
        step.expanded = !step.expanded;
        self.save();
        Ok(())
    }

    pub fn create_set(&mut self, name: &str) -> String {
        let trimmed = name.trim();
        let locale = bern::platform::ui_language();
        let final_name = if trimmed.is_empty() {
            crate::i18n::default_action_set_name(&locale, self.library.sets.len() + 1)
        } else {
            trimmed.to_string()
        };
        let id = next_action_uid("set");
        self.library.sets.push(ActionSet {
            id: id.clone(),
            name: final_name.clone(),
            expanded: true,
            actions: Vec::new(),
        });
        self.selected_set_id = id.clone();
        self.selected_action_id.clear();
        self.selected_step_id.clear();
        self.status_message = format!("已新建动作组: {final_name}");
        self.last_error.clear();
        self.save();
        id
    }

    pub fn rename_set(&mut self, set_id: &str, name: &str) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("动作组名称不能为空".to_string());
        }
        let set = self
            .find_set_mut(set_id)
            .ok_or_else(|| format!("未找到动作组: {set_id}"))?;
        set.name = trimmed.to_string();
        self.status_message = format!("已重命名动作组为: {trimmed}");
        self.save();
        Ok(())
    }

    pub fn delete_set(&mut self, set_id: &str) -> Result<(), String> {
        let pos = self
            .library
            .sets
            .iter()
            .position(|s| s.id == set_id)
            .ok_or_else(|| format!("未找到动作组: {set_id}"))?;
        if self.is_recording
            && self.library.sets[pos]
                .actions
                .iter()
                .any(|a| a.id == self.recording_action_id)
        {
            self.stop_recording();
        }
        let removed = self.library.sets.remove(pos);
        self.ensure_valid_selection();
        self.status_message = format!("已删除动作组: {}", removed.name);
        self.save();
        Ok(())
    }

    pub fn duplicate_set(&mut self, set_id: &str) -> Result<String, String> {
        let pos = self
            .library
            .sets
            .iter()
            .position(|s| s.id == set_id)
            .ok_or_else(|| format!("未找到动作组: {set_id}"))?;
        let mut copy = self.library.sets[pos].clone();
        let locale = bern::platform::ui_language();
        copy.id = next_action_uid("set");
        copy.name = crate::i18n::layer_copy_name(&locale, &copy.name);
        for act in &mut copy.actions {
            act.id = next_action_uid("act");
            act.shortcut.clear();
            for st in &mut act.steps {
                st.id = next_action_uid("stp");
            }
        }
        let new_id = copy.id.clone();
        let first_action = copy
            .actions
            .first()
            .map(|a| a.id.clone())
            .unwrap_or_default();
        self.library.sets.insert(pos + 1, copy);
        self.selected_set_id = new_id.clone();
        self.selected_action_id = first_action;
        self.selected_step_id.clear();
        self.save();
        Ok(new_id)
    }

    pub fn create_action(
        &mut self,
        set_id: &str,
        name: &str,
        shortcut: &str,
        color: ActionLabelColor,
        start_recording: bool,
    ) -> Result<String, String> {
        let target_set_id = if !set_id.trim().is_empty() && self.find_set(set_id).is_some() {
            set_id.to_string()
        } else if !self.selected_set_id.is_empty() && self.find_set(&self.selected_set_id).is_some()
        {
            self.selected_set_id.clone()
        } else if let Some(first) = self.library.sets.first() {
            first.id.clone()
        } else {
            self.create_set("我的动作")
        };

        let existing_count = self
            .find_set(&target_set_id)
            .map(|s| s.actions.len())
            .unwrap_or(0);
        let trimmed = name.trim();
        let final_name = if trimmed.is_empty() {
            format!("动作 {}", existing_count + 1)
        } else {
            trimmed.to_string()
        };
        let id = next_action_uid("act");
        let new_action = ActionDef {
            id: id.clone(),
            name: final_name.clone(),
            color: label_color_from_protocol(color),
            shortcut: shortcut.trim().to_string(),
            enabled: true,
            expanded: true,
            steps: Vec::new(),
        };
        if let Some(set) = self.find_set_mut(&target_set_id) {
            set.expanded = true;
            set.actions.push(new_action);
        }
        self.selected_set_id = target_set_id;
        self.selected_action_id = id.clone();
        self.selected_step_id.clear();
        self.last_error.clear();
        if start_recording {
            self.is_recording = true;
            self.recording_action_id = id.clone();
            self.status_message = format!("正在录制动作: {final_name}");
        } else {
            self.status_message = format!("已新建动作: {final_name}");
        }
        self.save();
        Ok(id)
    }

    pub fn update_action_options(
        &mut self,
        action_id: &str,
        name: &str,
        shortcut: &str,
        color: ActionLabelColor,
    ) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("动作名称不能为空".to_string());
        }
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        act.name = trimmed.to_string();
        act.shortcut = shortcut.trim().to_string();
        act.color = label_color_from_protocol(color);
        self.status_message = format!("已更新动作选项: {trimmed}");
        self.save();
        Ok(())
    }

    pub fn delete_action(&mut self, action_id: &str) -> Result<(), String> {
        if self.is_recording && self.recording_action_id == action_id {
            self.stop_recording();
        }
        for set in &mut self.library.sets {
            if let Some(pos) = set.actions.iter().position(|a| a.id == action_id) {
                let removed = set.actions.remove(pos);
                self.ensure_valid_selection();
                self.status_message = format!("已删除动作: {}", removed.name);
                self.save();
                return Ok(());
            }
        }
        Err(format!("未找到动作: {action_id}"))
    }

    pub fn duplicate_action(&mut self, action_id: &str) -> Result<String, String> {
        for set in &mut self.library.sets {
            if let Some(pos) = set.actions.iter().position(|a| a.id == action_id) {
                let mut copy = set.actions[pos].clone();
                let locale = bern::platform::ui_language();
                copy.id = next_action_uid("act");
                copy.name = crate::i18n::layer_copy_name(&locale, &copy.name);
                copy.shortcut.clear();
                for st in &mut copy.steps {
                    st.id = next_action_uid("stp");
                }
                let new_id = copy.id.clone();
                let set_id = set.id.clone();
                set.actions.insert(pos + 1, copy);
                self.selected_set_id = set_id;
                self.selected_action_id = new_id.clone();
                self.selected_step_id.clear();
                self.save();
                return Ok(new_id);
            }
        }
        Err(format!("未找到动作: {action_id}"))
    }

    pub fn toggle_action_enabled(&mut self, action_id: &str) -> Result<(), String> {
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        let next = !act.enabled;
        act.enabled = next;
        for step in &mut act.steps {
            if !matches!(step.kind, ActionStepKind::UnsupportedImported { .. }) {
                step.enabled = next;
            }
        }
        self.save();
        Ok(())
    }

    pub fn toggle_action_modal_control(&mut self, action_id: &str) -> Result<(), String> {
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        let any_dialog_off = act.steps.iter().any(|s| s.has_dialog && !s.modal_control);
        for step in &mut act.steps {
            if step.has_dialog {
                step.modal_control = any_dialog_off;
            }
        }
        self.save();
        Ok(())
    }

    pub fn toggle_step_enabled(&mut self, action_id: &str, step_id: &str) -> Result<(), String> {
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        let step = act
            .steps
            .iter_mut()
            .find(|s| s.id == step_id)
            .ok_or_else(|| format!("未找到动作步骤: {step_id}"))?;
        step.enabled = !step.enabled;
        act.enabled = act.steps.iter().any(|s| s.enabled);
        self.save();
        Ok(())
    }

    pub fn toggle_step_modal_control(
        &mut self,
        action_id: &str,
        step_id: &str,
    ) -> Result<(), String> {
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        let step = act
            .steps
            .iter_mut()
            .find(|s| s.id == step_id)
            .ok_or_else(|| format!("未找到动作步骤: {step_id}"))?;
        if step.has_dialog {
            step.modal_control = !step.modal_control;
            self.save();
        }
        Ok(())
    }

    pub fn delete_step(&mut self, action_id: &str, step_id: &str) -> Result<(), String> {
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        let pos = act
            .steps
            .iter()
            .position(|s| s.id == step_id)
            .ok_or_else(|| format!("未找到动作步骤: {step_id}"))?;
        act.steps.remove(pos);
        if self.selected_step_id == step_id {
            self.selected_step_id.clear();
        }
        self.save();
        Ok(())
    }

    pub fn duplicate_step(&mut self, action_id: &str, step_id: &str) -> Result<String, String> {
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        let pos = act
            .steps
            .iter()
            .position(|s| s.id == step_id)
            .ok_or_else(|| format!("未找到动作步骤: {step_id}"))?;
        let mut copy = act.steps[pos].clone();
        copy.id = next_action_uid("stp");
        let new_id = copy.id.clone();
        act.steps.insert(pos + 1, copy);
        self.selected_action_id = action_id.to_string();
        self.selected_step_id = new_id.clone();
        self.save();
        Ok(new_id)
    }

    pub fn reorder_step(
        &mut self,
        action_id: &str,
        from_index: i64,
        to_index: i64,
    ) -> Result<(), String> {
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        let len = act.steps.len();
        if from_index < 0 || to_index < 0 || from_index as usize >= len || to_index as usize >= len
        {
            return Err("步骤索引越界".to_string());
        }
        if from_index == to_index {
            return Ok(());
        }
        let step = act.steps.remove(from_index as usize);
        act.steps.insert(to_index as usize, step);
        self.save();
        Ok(())
    }

    pub fn start_recording(&mut self, action_id: &str) -> Result<(), String> {
        let target_id = if !action_id.trim().is_empty() {
            action_id.to_string()
        } else if !self.selected_action_id.is_empty() {
            self.selected_action_id.clone()
        } else {
            return Err("请先选择或新建一个动作".to_string());
        };
        let (set_id, name) = {
            let set_id = self
                .find_set_id_for_action(&target_id)
                .ok_or_else(|| format!("未找到动作: {target_id}"))?;
            let name = self
                .find_action(&target_id)
                .map(|a| a.name.clone())
                .unwrap_or_default();
            (set_id, name)
        };
        self.flush_pending_recording_save();
        self.selected_set_id = set_id;
        self.selected_action_id = target_id.clone();
        self.is_recording = true;
        self.recording_action_id = target_id;
        self.stroke_capture = None;
        self.status_message = format!("正在录制动作: {name}");
        self.last_error.clear();
        self.mutation_revision = self.mutation_revision.wrapping_add(1);
        Ok(())
    }

    pub fn stop_recording(&mut self) {
        if self.is_recording {
            self.is_recording = false;
            self.recording_action_id.clear();
            self.stroke_capture = None;
            self.status_message = "已停止动作录制".to_string();
            self.mutation_revision = self.mutation_revision.wrapping_add(1);
            self.save();
        } else {
            self.flush_pending_recording_save();
        }
    }

    pub fn set_allow_tool_recording(&mut self, enabled: bool) {
        self.library.allow_tool_recording = enabled;
        if !enabled {
            self.stroke_capture = None;
        }
        self.mutation_revision = self.mutation_revision.wrapping_add(1);
        self.save();
    }

    pub fn set_button_mode(&mut self, enabled: bool) {
        self.library.button_mode = enabled;
        self.save();
    }

    pub fn set_playback_options(&mut self, mode: ActionPlaybackMode, pause_seconds: f64) {
        self.library.playback_options.mode = playback_mode_from_protocol(mode);
        self.library.playback_options.pause_seconds = if pause_seconds.is_finite() {
            pause_seconds.clamp(0.0, 60.0)
        } else {
            1.0
        };
        self.save();
    }

    pub fn insert_stop_step(
        &mut self,
        message: String,
        allow_continue: bool,
    ) -> Result<String, String> {
        let target_action_id = self.resolve_insert_target_action_id()?;
        let summary = if message.trim().is_empty() {
            if allow_continue {
                "暂停并允许继续".to_string()
            } else {
                "在此处停止回放".to_string()
            }
        } else {
            message.trim().to_string()
        };
        let mut details = Vec::new();
        if !message.trim().is_empty() {
            details.push(format!("提示消息: {}", message.trim()));
        }
        details.push(format!(
            "允许继续: {}",
            if allow_continue { "是" } else { "否" }
        ));
        let step = ActionStep {
            id: next_action_uid("stp"),
            name: "停止".to_string(),
            summary,
            detail_lines: details,
            enabled: true,
            modal_control: false,
            has_dialog: true,
            expanded: false,
            kind: ActionStepKind::Stop {
                message,
                allow_continue,
            },
        };
        let id = self.insert_step_into_action(&target_action_id, step)?;
        self.status_message = "已插入停止步骤".to_string();
        self.save();
        Ok(id)
    }

    pub fn insert_menu_item_step(
        &mut self,
        command_id: String,
        label: String,
    ) -> Result<String, String> {
        let cmd = command_id.trim();
        if cmd.is_empty() {
            return Err("命令 ID 不能为空".to_string());
        }
        let target_action_id = self.resolve_insert_target_action_id()?;
        let display_label = if label.trim().is_empty() {
            cmd.to_string()
        } else {
            label.trim().to_string()
        };
        let step = ActionStep {
            id: next_action_uid("stp"),
            name: format!("菜单项目: {display_label}"),
            summary: cmd.to_string(),
            detail_lines: vec![format!("命令 ID: {cmd}"), format!("标签: {display_label}")],
            enabled: true,
            modal_control: false,
            has_dialog: false,
            expanded: false,
            kind: ActionStepKind::MenuItem {
                command_id: cmd.to_string(),
                label: display_label,
            },
        };
        let id = self.insert_step_into_action(&target_action_id, step)?;
        self.status_message = format!("已插入菜单项目: {cmd}");
        self.save();
        Ok(id)
    }

    pub fn insert_script_step(&mut self, title: String, code: String) -> Result<String, String> {
        if code.trim().is_empty() {
            return Err("脚本代码不能为空".to_string());
        }
        let target_action_id = self.resolve_insert_target_action_id()?;
        let display_title = if title.trim().is_empty() {
            "JS 脚本".to_string()
        } else {
            title.trim().to_string()
        };
        let line_count = code.lines().count();
        let step = ActionStep {
            id: next_action_uid("stp"),
            name: display_title.clone(),
            summary: format!("JavaScript ({line_count} 行)"),
            detail_lines: vec![
                format!("脚本标题: {display_title}"),
                format!("代码行数: {line_count}"),
            ],
            enabled: true,
            modal_control: false,
            has_dialog: false,
            expanded: false,
            kind: ActionStepKind::Script {
                title: display_title,
                code,
            },
        };
        let id = self.insert_step_into_action(&target_action_id, step)?;
        self.status_message = "已插入 JS 脚本步骤".to_string();
        self.save();
        Ok(id)
    }

    pub fn update_step_stop(
        &mut self,
        action_id: &str,
        step_id: &str,
        message: String,
        allow_continue: bool,
    ) -> Result<(), String> {
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        let step = act
            .steps
            .iter_mut()
            .find(|s| s.id == step_id)
            .ok_or_else(|| format!("未找到动作步骤: {step_id}"))?;
        let summary = if message.trim().is_empty() {
            if allow_continue {
                "暂停并允许继续".to_string()
            } else {
                "在此处停止回放".to_string()
            }
        } else {
            message.trim().to_string()
        };
        let mut details = Vec::new();
        if !message.trim().is_empty() {
            details.push(format!("提示消息: {}", message.trim()));
        }
        details.push(format!(
            "允许继续: {}",
            if allow_continue { "是" } else { "否" }
        ));
        step.summary = summary;
        step.detail_lines = details;
        step.kind = ActionStepKind::Stop {
            message,
            allow_continue,
        };
        self.save();
        Ok(())
    }

    pub fn update_step_script(
        &mut self,
        action_id: &str,
        step_id: &str,
        title: String,
        code: String,
    ) -> Result<(), String> {
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        let step = act
            .steps
            .iter_mut()
            .find(|s| s.id == step_id)
            .ok_or_else(|| format!("未找到动作步骤: {step_id}"))?;
        let display_title = if title.trim().is_empty() {
            "JS 脚本".to_string()
        } else {
            title.trim().to_string()
        };
        let line_count = code.lines().count();
        step.name = display_title.clone();
        step.summary = format!("JavaScript ({line_count} 行)");
        step.detail_lines = vec![
            format!("脚本标题: {display_title}"),
            format!("代码行数: {line_count}"),
        ];
        step.kind = ActionStepKind::Script {
            title: display_title,
            code,
        };
        self.save();
        Ok(())
    }

    pub fn import_bytes(
        &mut self,
        bytes: &[u8],
        ext_lower: &str,
        fallback_name: Option<&str>,
    ) -> Result<usize, String> {
        let mut sets = if ext_lower == "atn" {
            let mut set = parse_atn_bytes(bytes).map_err(|e| e.to_string())?;
            if set.name == "Imported Photoshop Actions" {
                if let Some(name) = fallback_name {
                    let stem = Path::new(name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(name)
                        .trim();
                    if !stem.is_empty() {
                        set.name = stem.to_string();
                    }
                }
            }
            vec![set]
        } else {
            import_action_sets_from_json(bytes).map_err(|e| e.to_string())?
        };

        if sets.is_empty() {
            return Err("动作文件中未包含任何动作组".to_string());
        }

        // Deduplicate IDs against existing library sets/actions/steps.
        let mut used_set_ids: HashSet<String> =
            self.library.sets.iter().map(|s| s.id.clone()).collect();
        let mut used_action_ids: HashSet<String> = self
            .library
            .sets
            .iter()
            .flat_map(|s| s.actions.iter().map(|a| a.id.clone()))
            .collect();
        let mut used_step_ids: HashSet<String> = self
            .library
            .sets
            .iter()
            .flat_map(|s| {
                s.actions
                    .iter()
                    .flat_map(|a| a.steps.iter().map(|st| st.id.clone()))
            })
            .collect();

        for set in &mut sets {
            if set.id.trim().is_empty() || !used_set_ids.insert(set.id.clone()) {
                set.id = next_action_uid("set");
                used_set_ids.insert(set.id.clone());
            }
            for act in &mut set.actions {
                if act.id.trim().is_empty() || !used_action_ids.insert(act.id.clone()) {
                    act.id = next_action_uid("act");
                    used_action_ids.insert(act.id.clone());
                }
                for st in &mut act.steps {
                    if st.id.trim().is_empty() || !used_step_ids.insert(st.id.clone()) {
                        st.id = next_action_uid("stp");
                        used_step_ids.insert(st.id.clone());
                    }
                }
            }
        }

        let first_set_id = sets[0].id.clone();
        let first_action_id = sets[0]
            .actions
            .first()
            .map(|a| a.id.clone())
            .unwrap_or_default();
        let imported_count = sets.len();
        self.library.sets.extend(sets);
        self.selected_set_id = first_set_id;
        self.selected_action_id = first_action_id;
        self.selected_step_id.clear();
        self.status_message = format!("已导入 {imported_count} 个动作组");
        self.last_error.clear();
        self.save();
        Ok(imported_count)
    }

    pub fn export_set_bytes(&self, set_id: &str) -> Result<(String, Vec<u8>), String> {
        let target_id = if !set_id.trim().is_empty() {
            set_id
        } else {
            &self.selected_set_id
        };
        let set = self
            .find_set(target_id)
            .ok_or_else(|| format!("未找到动作组: {target_id}"))?;
        let bytes = export_action_set_json(set).map_err(|e| e.to_string())?;
        Ok((set.name.clone(), bytes))
    }

    pub fn reset_default_actions(&mut self) {
        self.stop_recording();
        let default_lib = default_action_library();
        self.library.sets = default_lib.sets;
        self.ensure_valid_selection();
        self.status_message = "已复位内置默认动作".to_string();
        self.last_error.clear();
        self.save();
    }

    pub fn clear_all_actions(&mut self) {
        self.stop_recording();
        self.library.sets.clear();
        self.ensure_valid_selection();
        self.status_message = "已清空所有动作".to_string();
        self.last_error.clear();
        self.save();
    }

    // =========================================================================
    // Recorder
    // =========================================================================

    fn resolve_insert_target_action_id(&self) -> Result<String, String> {
        if self.is_recording && !self.recording_action_id.is_empty() {
            return Ok(self.recording_action_id.clone());
        }
        if !self.selected_action_id.is_empty()
            && self.find_action(&self.selected_action_id).is_some()
        {
            return Ok(self.selected_action_id.clone());
        }
        Err("请先选择一个动作后再插入步骤".to_string())
    }

    fn insert_step_into_action(
        &mut self,
        action_id: &str,
        step: ActionStep,
    ) -> Result<String, String> {
        let step_id = step.id.clone();
        let selected_match =
            self.selected_action_id == action_id && !self.selected_step_id.is_empty();
        let selected_step_id = self.selected_step_id.clone();
        let act = self
            .find_action_mut(action_id)
            .ok_or_else(|| format!("未找到动作: {action_id}"))?;
        if selected_match {
            if let Some(pos) = act.steps.iter().position(|s| s.id == selected_step_id) {
                act.steps.insert(pos + 1, step);
            } else {
                act.steps.push(step);
            }
        } else {
            act.steps.push(step);
        }
        act.expanded = true;
        self.selected_action_id = action_id.to_string();
        self.selected_step_id = step_id.clone();
        self.mutation_revision = self.mutation_revision.wrapping_add(1);
        Ok(step_id)
    }

    /// Record a protocol command step into the active recording action (ignored if not recording or
    /// currently replaying an action/script).
    #[allow(clippy::too_many_arguments)]
    pub fn record_command(
        &mut self,
        target: impl Into<String>,
        params: Value,
        layer_target: Option<LayerTargetRef>,
        name: impl Into<String>,
        summary: impl Into<String>,
        detail_lines: Vec<String>,
        has_dialog: bool,
    ) {
        if !self.is_recording_active() {
            return;
        }
        let action_id = self.recording_action_id.clone();
        let step = ActionStep {
            id: next_action_uid("stp"),
            name: name.into(),
            summary: summary.into(),
            detail_lines,
            enabled: true,
            modal_control: false,
            has_dialog,
            expanded: false,
            kind: ActionStepKind::Command {
                target: target.into(),
                params,
                layer_target,
            },
        };
        if self.insert_step_into_action(&action_id, step).is_ok() {
            // Defer disk persistence until recording stops (or runtime drops) so rapid canvas
            // strokes incur zero disk I/O on pointer-up and avoid O(N^2) serialization.
            self.dirty_recording_save.store(true, Ordering::Release);
        }
    }

    /// Record a single pen/eraser/spray/smudge/grab/liquify/selection-pen stroke (when `allow_tool_recording` is on).
    #[allow(clippy::too_many_arguments)]
    pub fn record_brush_stroke(
        &mut self,
        tool: &CanvasTool,
        points: Vec<RecordedStrokePoint>,
        color_argb: u32,
        brush_size: f64,
        opacity: f64,
        hardness: f64,
        erase: bool,
    ) {
        self.record_brush_stroke_with_meta(
            tool,
            points,
            color_argb,
            brush_size,
            opacity,
            hardness,
            erase,
            StrokeRecordMeta::default(),
        );
    }

    /// Record a single canvas drawing stroke with full brush/tool fidelity metadata.
    #[allow(clippy::too_many_arguments)]
    pub fn record_brush_stroke_with_meta(
        &mut self,
        tool: &CanvasTool,
        points: Vec<RecordedStrokePoint>,
        color_argb: u32,
        brush_size: f64,
        opacity: f64,
        hardness: f64,
        erase: bool,
        meta: StrokeRecordMeta,
    ) {
        if !self.is_tool_recording_active() || points.is_empty() {
            return;
        }
        let raw_count = points.len();
        // Freehand smoothing uses timed samples. Geometry-only thinning can
        // collapse a straight pressure ramp to just its two endpoints.
        let points = if uses_timed_samples(tool) {
            points
        } else {
            simplify_stroke_points(points, 256)
        };
        let tool_name = canvas_tool_name(tool).to_string();
        let action_id = self.recording_action_id.clone();
        let mut detail_lines = vec![
            format!("工具: {tool_name}"),
            format!("采样点: {}（原始 {raw_count}）", points.len()),
            format!("笔刷直径: {brush_size:.1} px"),
            format!("擦除模式: {}", if erase { "是" } else { "否" }),
        ];
        if let Some(bid) = meta.brush_id.as_deref() {
            detail_lines.push(format!("笔刷预设: {bid}"));
        }
        let step = ActionStep {
            id: next_action_uid("stp"),
            name: format!("绘制笔触 ({tool_name})"),
            summary: format!("{} 个点 · {:.1} px", points.len(), brush_size),
            detail_lines,
            enabled: true,
            modal_control: false,
            has_dialog: false,
            expanded: false,
            kind: ActionStepKind::BrushStroke {
                tool: tool_name,
                points,
                color_argb,
                brush_size,
                opacity: opacity.clamp(0.0, 1.0),
                hardness: hardness.clamp(0.0, 1.0),
                erase,
                brush_id: meta.brush_id,
                stabilizer_strength: meta.stabilizer_strength,
                stabilizer_curve: meta.stabilizer_curve,
                streamline_strength: meta.streamline_strength,
                spray_mode: meta.spray_mode,
                smudge_strength: meta.smudge_strength,
                smudge_softness: meta.smudge_softness,
                liquify_strength: meta.liquify_strength,
                liquify_softness: meta.liquify_softness,
                liquify_mix: meta.liquify_mix,
                liquify_options: meta.liquify_options,
            },
        };
        if self.insert_step_into_action(&action_id, step).is_ok() {
            // Defer disk persistence until recording stops (or runtime drops) so rapid canvas
            // strokes incur zero disk I/O on pointer-up and avoid O(N^2) serialization.
            self.dirty_recording_save.store(true, Ordering::Release);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn begin_stroke_capture(
        &mut self,
        tool: CanvasTool,
        color_argb: u32,
        brush_size: f64,
        opacity: f64,
        hardness: f64,
        erase: bool,
        meta: StrokeRecordMeta,
        first_point: RecordedStrokePoint,
        timestamp_ms: f64,
    ) {
        if !self.is_tool_recording_active() {
            return;
        }
        self.stroke_capture = Some(InProgressStrokeCapture {
            tool,
            color_argb,
            brush_size,
            opacity,
            hardness,
            erase,
            meta,
            last_timestamp_ms: timestamp_ms,
            points: vec![first_point],
        });
    }

    pub fn push_stroke_capture_point(
        &mut self,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        timestamp_ms: f64,
    ) {
        let Some(cap) = self.stroke_capture.as_mut() else {
            return;
        };
        if let Some(last) = cap.points.last() {
            let dx = x - last.x;
            let dy = y - last.y;
            // Preserve subpixel movement and pressure-only changes for the
            // freehand fit. An unchanged lift need not add a duplicate move.
            let redundant = if uses_timed_samples(&cap.tool) {
                dx == 0.0
                    && dy == 0.0
                    && pressure == last.pressure
                    && tilt_x == last.tilt_x
                    && tilt_y == last.tilt_y
            } else {
                dx * dx + dy * dy < 0.25 && (pressure - last.pressure).abs() < 0.001
            };
            if redundant {
                return;
            }
        }
        let dt_ms = (timestamp_ms - cap.last_timestamp_ms).max(0.0);
        cap.last_timestamp_ms = timestamp_ms;
        cap.points.push(RecordedStrokePoint {
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            dt_ms,
        });
    }

    /// Accumulate stationary spray dwell time during `handle_spray_tick` without bloating
    /// the recorded point list.
    pub fn push_spray_dwell_point(&mut self, x: f64, y: f64, pressure: f64, timestamp_ms: f64) {
        let Some(cap) = self.stroke_capture.as_mut() else {
            return;
        };
        if !matches!(cap.tool, CanvasTool::Spray | CanvasTool::Scatter) {
            return;
        }
        let dt_ms = if timestamp_ms.is_finite() && cap.last_timestamp_ms.is_finite() {
            (timestamp_ms - cap.last_timestamp_ms).clamp(0.0, 200.0)
        } else {
            16.0
        };
        if dt_ms <= 0.0 {
            return;
        }
        cap.last_timestamp_ms = timestamp_ms;
        // Coalesce consecutive stationary dwell ticks at the same position into one point's `dt_ms`.
        let len = cap.points.len();
        if len >= 2 {
            let prev = cap.points[len - 2];
            let last = &mut cap.points[len - 1];
            let d_prev = (last.x - prev.x).powi(2) + (last.y - prev.y).powi(2);
            let d_cur = (x - last.x).powi(2) + (y - last.y).powi(2);
            if d_prev < 0.25 && d_cur < 0.25 && (pressure - last.pressure).abs() < 0.02 {
                last.dt_ms += dt_ms;
                return;
            }
        }
        cap.points.push(RecordedStrokePoint {
            x,
            y,
            pressure,
            tilt_x: 0.0,
            tilt_y: 0.0,
            dt_ms,
        });
    }

    pub fn finish_stroke_capture(&mut self, end_pos: Option<Point2>) {
        let Some(mut cap) = self.stroke_capture.take() else {
            return;
        };
        if let Some(end) = end_pos {
            if let Some(last) = cap.points.last() {
                let dx = end.x - last.x;
                let dy = end.y - last.y;
                if cap.tool == CanvasTool::Grab || dx * dx + dy * dy >= 0.25 {
                    cap.points.push(RecordedStrokePoint {
                        x: end.x,
                        y: end.y,
                        pressure: last.pressure,
                        tilt_x: last.tilt_x,
                        tilt_y: last.tilt_y,
                        dt_ms: 4.0,
                    });
                }
            }
        }
        self.record_brush_stroke_with_meta(
            &cap.tool,
            cap.points,
            cap.color_argb,
            cap.brush_size,
            cap.opacity,
            cap.hardness,
            cap.erase,
            cap.meta,
        );
    }

    pub fn cancel_stroke_capture(&mut self) {
        self.stroke_capture = None;
    }

    // =========================================================================
    // Playback & Batch Control Triggers
    // =========================================================================

    pub fn clear_modal_prefill(&mut self) {
        self.modal_prefill.active = false;
    }

    pub fn clear_stop_prompt(&mut self) {
        self.stop_prompt.active = false;
        self.stop_prompt.action_name.clear();
        self.stop_prompt.message.clear();
    }

    pub fn stop_playback(&mut self) {
        self.active_playback = None;
        self.clear_modal_prefill();
        self.clear_stop_prompt();
        if self.active_batch.is_none() {
            self.is_replaying = false;
        }
        self.status_message = "已停止动作播放".to_string();
    }

    pub fn cancel_batch(&mut self) {
        self.active_playback = None;
        self.active_batch = None;
        self.is_replaying = false;
        self.clear_modal_prefill();
        self.clear_stop_prompt();
        self.batch_state.running = false;
        self.batch_state.current_file.clear();
        self.batch_state.last_report = "批处理已取消".to_string();
        self.status_message = "已取消批处理".to_string();
    }

    /// Check if playback is waiting for a matching modal confirmation, and advance its step index.
    pub fn on_dialog_confirmed(&mut self, expected: WaitingDialogTarget) -> bool {
        let matches_wait = matches!(
            self.active_playback.as_ref().map(|p| &p.phase),
            Some(PlaybackPhase::WaitingDialog { target }) if *target == expected
        );
        if !matches_wait {
            return false;
        }
        self.clear_modal_prefill();
        if let Some(pb) = self.active_playback.as_mut() {
            pb.next_index += 1;
            pb.phase = PlaybackPhase::Running;
        }
        true
    }

    /// Check if playback is waiting on a modal dialog / filter / transform and abort when user cancels.
    pub fn on_dialog_cancelled(&mut self, expected: Option<WaitingDialogTarget>) -> bool {
        let should_abort = match (self.active_playback.as_ref().map(|p| &p.phase), expected) {
            (Some(PlaybackPhase::WaitingDialog { target }), Some(exp)) => *target == exp,
            (Some(PlaybackPhase::WaitingDialog { .. }), None) => true,
            (Some(PlaybackPhase::WaitingStop), None) => true,
            _ => false,
        };
        if !should_abort {
            return false;
        }
        self.active_playback = None;
        self.clear_modal_prefill();
        self.clear_stop_prompt();
        if self.active_batch.is_some() {
            self.active_batch = None;
            self.batch_state.running = false;
            self.batch_state.current_file.clear();
            self.batch_state.last_report = "用户取消了对话框，批处理已中止".to_string();
        }
        self.is_replaying = false;
        self.status_message = "用户取消了对话框，动作播放已中止".to_string();
        true
    }

    fn eval_js_script(&self, wrapped_code: String) -> Result<bern::script::Evaluation, String> {
        let mut guard = self
            .script_context
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.is_none() {
            let policy = bern::script::CliPolicy::allow_all().with_timeout_ms(30_000);
            let ctx = bern::script::Context::with_policy(policy)
                .map_err(|e| format!("无法初始化 JS 脚本引擎: {e}"))?;
            *guard = Some(ctx);
        }
        let ctx = guard.as_ref().expect("script context initialized");
        Ok(ctx.eval(wrapped_code))
    }
}

fn default_modal_prefill() -> ActionModalPrefill {
    ActionModalPrefill {
        revision: 0,
        active: false,
        dialog: DialogKind::None,
        title: String::new(),
        width: 1920,
        height: 1080,
        anchor: CanvasAnchor::Center,
        resample: ResampleMode::Bilinear,
        background_argb: 0xFFFF_FFFFu32 as i64,
        export_mode: ExportModeKind::Bitmap,
        export_format: BitmapExportFormat::Png,
    }
}

// =============================================================================
// Public Engine Entry Points (operate on `&mut CoreState`)
// =============================================================================

/// Start playing `action_id` from `start_step_id` (or the first enabled step if `None`).
pub fn start_action_playback(
    core: &mut CoreState,
    action_id: &str,
    start_step_id: Option<&str>,
) -> Result<(), CommandError> {
    if core.actions.is_recording {
        core.actions.stop_recording();
    }
    let action = core
        .actions
        .find_action(action_id)
        .cloned()
        .ok_or_else(|| CommandError::new("not_found", format!("未找到动作: {action_id}")))?;
    let start_index = if let Some(sid) = start_step_id {
        if sid.trim().is_empty() {
            0
        } else {
            action
                .steps
                .iter()
                .position(|s| s.id == sid)
                .ok_or_else(|| CommandError::new("not_found", format!("未找到动作步骤: {sid}")))?
        }
    } else {
        0
    };

    if let Some(set_id) = core.actions.find_set_id_for_action(action_id) {
        core.actions.selected_set_id = set_id;
    }
    core.actions.selected_action_id = action.id.clone();
    core.actions.last_error.clear();
    core.actions.clear_modal_prefill();
    core.actions.clear_stop_prompt();
    core.actions.is_replaying = true;
    core.actions.status_message = format!("正在播放动作: {}", action.name);
    core.actions.active_playback = Some(ActivePlayback {
        action_id: action.id,
        action_name: action.name,
        steps: action.steps,
        next_index: start_index,
        current_step_id: None,
        phase: PlaybackPhase::Running,
    });

    advance_actions(core);
    Ok(())
}

/// Resume playback after an `ActionStepKind::Stop` prompt.
pub fn continue_action_after_stop(core: &mut CoreState) -> Result<(), CommandError> {
    let is_waiting = matches!(
        core.actions.active_playback.as_ref().map(|p| &p.phase),
        Some(PlaybackPhase::WaitingStop)
    );
    if !is_waiting {
        return Err(CommandError::new(
            "invalid_state",
            "当前未处于动作停止暂停状态",
        ));
    }
    let allow = core.actions.stop_prompt.allow_continue;
    if core.active_dialog == DialogKind::ActionStopPrompt {
        core.active_dialog = DialogKind::None;
    }
    core.actions.clear_stop_prompt();
    if !allow {
        abort_action_at_stop(core)?;
        return Ok(());
    }
    if let Some(pb) = core.actions.active_playback.as_mut() {
        pb.next_index += 1;
        pb.phase = PlaybackPhase::Running;
    }
    advance_actions(core);
    Ok(())
}

/// Abort playback (and any active batch) at an `ActionStepKind::Stop` prompt.
pub fn abort_action_at_stop(core: &mut CoreState) -> Result<(), CommandError> {
    if core.active_dialog == DialogKind::ActionStopPrompt {
        core.active_dialog = DialogKind::None;
    }
    core.actions.clear_stop_prompt();
    core.actions.active_playback = None;
    if core.actions.active_batch.is_some() {
        core.actions.cancel_batch();
    } else {
        core.actions.is_replaying = false;
        core.actions.status_message = "动作已在停止点中止".to_string();
    }
    Ok(())
}

/// Start a Photoshop-style batch action run.
#[allow(clippy::too_many_arguments)]
pub fn start_batch_action(
    core: &mut CoreState,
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
) -> Result<(), CommandError> {
    if core.actions.is_recording {
        core.actions.stop_recording();
    }
    let action = if !set_id.trim().is_empty() {
        core.actions
            .find_set(&set_id)
            .and_then(|s| s.actions.iter().find(|a| a.id == action_id))
            .or_else(|| core.actions.find_action(&action_id))
            .cloned()
    } else {
        core.actions.find_action(&action_id).cloned()
    }
    .ok_or_else(|| CommandError::new("not_found", format!("未找到批处理动作: {action_id}")))?;

    let items: Vec<BatchTarget> = match source_kind {
        BatchSourceKind::OpenedFiles => core
            .documents
            .iter()
            .map(|d| BatchTarget::OpenTab {
                tab_id: d.id.clone(),
                display_name: d.title.clone(),
            })
            .collect(),
        BatchSourceKind::Folder => {
            let trimmed = source_folder.trim();
            if trimmed.is_empty() {
                return Err(CommandError::invalid_params("批处理源文件夹不能为空"));
            }
            let folder_url = if file_io::is_url_target(trimmed) {
                trimmed.to_string()
            } else {
                #[cfg(not(target_family = "wasm"))]
                {
                    let p = Path::new(trimmed);
                    if !p.is_dir() {
                        return Err(CommandError::new(
                            "not_a_folder",
                            format!("源文件夹不存在: {trimmed}"),
                        ));
                    }
                    bern::resources::file_url(p)
                }
                #[cfg(target_family = "wasm")]
                {
                    trimmed.to_string()
                }
            };

            let mut entries = if include_subfolders {
                bern::files::walk(&folder_url, |e| !e.name.starts_with('.'))?
            } else {
                bern::files::list(&folder_url)?
            };
            entries.sort_by(|a, b| a.path.cmp(&b.path));
            entries
                .into_iter()
                .filter(|e| !e.folder && is_batch_supported_extension(&e.name))
                .map(|e| BatchTarget::File {
                    url: e.url,
                    display_name: e.name,
                })
                .collect()
        }
    };

    if dest_kind == BatchDestinationKind::Folder {
        let trimmed_dest = dest_folder.trim();
        if trimmed_dest.is_empty() {
            return Err(CommandError::invalid_params("批处理目标文件夹不能为空"));
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let local_dest =
                bern::files::file_path(trimmed_dest).unwrap_or_else(|| PathBuf::from(trimmed_dest));
            std::fs::create_dir_all(&local_dest)
                .map_err(|e| CommandError::new("io_error", format!("无法创建目标文件夹: {e}")))?;
        }
    }

    if items.is_empty() {
        core.actions.batch_state = BatchProcessState {
            running: false,
            total_files: 0,
            processed_files: 0,
            failed_files: 0,
            current_file: String::new(),
            last_report: "批处理结束：未找到可处理的文件".to_string(),
            last_error: String::new(),
        };
        core.status_notice = "批处理未找到可处理的文件".to_string();
        return Ok(());
    }

    let original_active_tab_id = Some(core.active_doc().id.clone());
    let total_files = items.len() as i64;
    core.actions.last_error.clear();
    core.actions.active_playback = None;
    core.actions.is_replaying = true;
    core.actions.batch_state = BatchProcessState {
        running: true,
        total_files,
        processed_files: 0,
        failed_files: 0,
        current_file: String::new(),
        last_report: String::new(),
        last_error: String::new(),
    };
    core.actions.active_batch = Some(ActiveBatch {
        action_id: action.id,
        action_name: action.name,
        items,
        current_index: 0,
        opened_temp_tab_id: None,
        current_source_url: None,
        dest_kind,
        dest_folder,
        export_format,
        file_prefix,
        file_suffix,
        stop_on_error,
        processed_files: 0,
        failed_files: 0,
        errors: Vec::new(),
        original_active_tab_id,
    });
    if core.active_dialog == DialogKind::BatchProcess {
        core.active_dialog = DialogKind::None;
    }

    advance_actions(core);
    Ok(())
}

fn is_batch_supported_extension(file_name: &str) -> bool {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "bmp"
            | "gif"
            | "tif"
            | "tiff"
            | "rin"
            | "psd"
            | "sai2"
            | "svg"
    )
}

/// Drive the action playback & batch state machines forward without monopolizing `CORE_MUTEX`.
/// Returns `true` if any action/document/batch state changed (so `wake()` should publish UI).
pub fn advance_actions(core: &mut CoreState) -> bool {
    let mut changed = false;
    // In interactive app runtime (`waker().is_some()`), cap each `Accelerated` tick to ~16 ms
    // so multi-hundred-step AI drawing actions release `CORE_MUTEX` regularly and never freeze
    // the macOS/Windows/Linux/Web main UI thread; in headless unit tests (`waker().is_none()`),
    // execute to completion synchronously.
    let has_runtime_waker = bern::wake::waker().is_some();
    let slice_start = MonotonicInstant::now();
    let mut steps_in_slice: usize = 0;

    loop {
        // 1. Poll / advance active playback if present.
        if core.actions.active_playback.is_some() {
            let poll_action = {
                let pb = core.actions.active_playback.as_mut().unwrap();
                match &mut pb.phase {
                    PlaybackPhase::WaitingDialog { .. } | PlaybackPhase::WaitingStop => {
                        return changed;
                    }
                    PlaybackPhase::WaitingTimer { resume_at } => {
                        if resume_at.is_some_and(|t| MonotonicInstant::now() < t) {
                            return changed;
                        }
                        pb.phase = PlaybackPhase::Running;
                        changed = true;
                        PollAction::ContinueLoop
                    }
                    PlaybackPhase::WaitingScript { title, eval } => match eval.try_result() {
                        None => return changed,
                        Some(Ok(_)) => {
                            pb.next_index += 1;
                            pb.phase = PlaybackPhase::Running;
                            changed = true;
                            PollAction::PostStepPacing
                        }
                        Some(Err(err)) => {
                            let msg = format!("JS 脚本执行失败 ({title}): {err}");
                            PollAction::FailPlayback(msg)
                        }
                    },
                    PlaybackPhase::WaitingCli { pending } => {
                        let res = pending
                            .result
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .take();
                        match res {
                            None => return changed,
                            Some(Ok(_)) => {
                                pb.next_index += 1;
                                pb.phase = PlaybackPhase::Running;
                                changed = true;
                                PollAction::PostStepPacing
                            }
                            Some(Err(err)) => {
                                let msg = format!("菜单命令执行失败 ({}): {err}", pending.target);
                                PollAction::FailPlayback(msg)
                            }
                        }
                    }
                    PlaybackPhase::Running => PollAction::RunNextStep,
                }
            };

            match poll_action {
                PollAction::ContinueLoop => continue,
                PollAction::PostStepPacing => {
                    if apply_post_step_pacing(core, has_runtime_waker, slice_start, steps_in_slice)
                    {
                        return true;
                    }
                    continue;
                }
                PollAction::FailPlayback(err_msg) => {
                    handle_playback_failure(core, err_msg);
                    changed = true;
                    continue;
                }
                PollAction::RunNextStep => {
                    // Find next enabled step.
                    let step_opt = {
                        let pb = core.actions.active_playback.as_mut().unwrap();
                        while pb.next_index < pb.steps.len() && !pb.steps[pb.next_index].enabled {
                            pb.next_index += 1;
                        }
                        if pb.next_index >= pb.steps.len() {
                            None
                        } else {
                            let step = pb.steps[pb.next_index].clone();
                            pb.current_step_id = Some(step.id.clone());
                            Some((pb.action_name.clone(), step))
                        }
                    };

                    let Some((action_name, step)) = step_opt else {
                        // Action finished!
                        handle_playback_finished(core);
                        changed = true;
                        continue;
                    };

                    changed = true;
                    match execute_single_step(core, &action_name, &step) {
                        StepOutcome::Completed => {
                            steps_in_slice += 1;
                            if let Some(pb) = core.actions.active_playback.as_mut() {
                                pb.next_index += 1;
                            }
                            if apply_post_step_pacing(
                                core,
                                has_runtime_waker,
                                slice_start,
                                steps_in_slice,
                            ) {
                                return true;
                            }
                        }
                        StepOutcome::Suspended(new_phase) => {
                            if let Some(pb) = core.actions.active_playback.as_mut() {
                                pb.phase = new_phase;
                            }
                            return true;
                        }
                        StepOutcome::Failed(err_msg) => {
                            handle_playback_failure(core, err_msg);
                        }
                    }
                    continue;
                }
            }
        }

        // 2. No active playback: if a batch run is active, start the next batch item.
        if core.actions.active_batch.is_some() {
            let started_or_done = advance_batch_queue(core);
            changed |= started_or_done;
            if core.actions.active_playback.is_some() || core.actions.active_batch.is_some() {
                continue;
            }
        }

        break;
    }

    changed
}

enum PollAction {
    ContinueLoop,
    PostStepPacing,
    RunNextStep,
    FailPlayback(String),
}

enum StepOutcome {
    Completed,
    Suspended(PlaybackPhase),
    Failed(String),
}

/// Single reusable background timer for paced / time-sliced action playback.
/// Coalesces deadlines and avoids spawning one OS thread per action step.
#[cfg(not(target_family = "wasm"))]
fn schedule_playback_wake_after(dur: Duration) {
    use std::sync::{Condvar, OnceLock};
    struct PlaybackTimerState {
        deadline: Option<MonotonicInstant>,
        waker: Option<bern::wake::Waker>,
    }
    static TIMER: OnceLock<Arc<(Mutex<PlaybackTimerState>, Condvar)>> = OnceLock::new();
    let pair = TIMER.get_or_init(|| {
        let state = Arc::new((
            Mutex::new(PlaybackTimerState {
                deadline: None,
                waker: None,
            }),
            Condvar::new(),
        ));
        let worker = Arc::clone(&state);
        let _ = std::thread::Builder::new()
            .name("misarin-action-timer".into())
            .spawn(move || {
                let (lock, cv) = &*worker;
                let mut guard = lock.lock().unwrap_or_else(|p| p.into_inner());
                loop {
                    let Some(target) = guard.deadline else {
                        guard = cv.wait(guard).unwrap_or_else(|p| p.into_inner());
                        continue;
                    };
                    let now = MonotonicInstant::now();
                    if target > now {
                        let wait = target.saturating_duration_since(now);
                        let (g, _) = cv
                            .wait_timeout(guard, wait)
                            .unwrap_or_else(|p| p.into_inner());
                        guard = g;
                        continue;
                    }
                    guard.deadline = None;
                    let w = guard.waker.take();
                    drop(guard);
                    if let Some(waker) = w {
                        waker.wake();
                    } else {
                        native_bridge::wake_ui();
                    }
                    guard = lock.lock().unwrap_or_else(|p| p.into_inner());
                }
            });
        state
    });

    let target = MonotonicInstant::now() + dur;
    let (lock, cv) = &**pair;
    let mut guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    guard.waker = bern::wake::waker();
    guard.deadline = Some(match guard.deadline {
        Some(existing) => existing.min(target),
        None => target,
    });
    cv.notify_one();
}

/// Apply `Accelerated` time-slicing, `StepByStep` frame pacing, or `PauseSeconds` delay.
/// Returns `true` if the state machine should pause and yield to `wake()`.
fn apply_post_step_pacing(
    core: &mut CoreState,
    has_runtime_waker: bool,
    slice_start: MonotonicInstant,
    steps_in_slice: usize,
) -> bool {
    let has_more_steps = core.actions.active_playback.as_ref().is_some_and(|pb| {
        pb.steps[pb.next_index.min(pb.steps.len())..]
            .iter()
            .any(|s| s.enabled)
    });
    if !has_more_steps {
        return false;
    }
    match core.actions.library.playback_options.mode {
        FormatActionPlaybackMode::Accelerated => {
            // Yield cleanly after ~16 ms per slice in live app runtime so `CORE_MUTEX` is
            // released for Metal/SwiftUI frame presentation and the user can cancel anytime.
            if has_runtime_waker
                && steps_in_slice > 0
                && slice_start.elapsed() >= Duration::from_millis(16)
            {
                let delay = Duration::from_millis(4);
                if let Some(pb) = core.actions.active_playback.as_mut() {
                    pb.phase = PlaybackPhase::WaitingTimer {
                        resume_at: Some(MonotonicInstant::now() + delay),
                    };
                }
                #[cfg(not(target_family = "wasm"))]
                schedule_playback_wake_after(delay);
                #[cfg(target_family = "wasm")]
                if let Some(w) = bern::wake::waker() {
                    w.wake();
                }
                return true;
            }
            false
        }
        FormatActionPlaybackMode::StepByStep => {
            if has_runtime_waker {
                // Pace at ~1 display frame (16 ms) with a single coalesced wake instead of
                // 0 ms double-wake spinning that backlogs hundreds of MainActor UI diffs.
                let delay = Duration::from_millis(16);
                if let Some(pb) = core.actions.active_playback.as_mut() {
                    pb.phase = PlaybackPhase::WaitingTimer {
                        resume_at: Some(MonotonicInstant::now() + delay),
                    };
                }
                #[cfg(not(target_family = "wasm"))]
                schedule_playback_wake_after(delay);
                #[cfg(target_family = "wasm")]
                if let Some(w) = bern::wake::waker() {
                    w.wake();
                }
            } else if let Some(pb) = core.actions.active_playback.as_mut() {
                pb.phase = PlaybackPhase::WaitingTimer { resume_at: None };
            }
            true
        }
        FormatActionPlaybackMode::PauseSeconds => {
            let secs = core
                .actions
                .library
                .playback_options
                .pause_seconds
                .clamp(0.0, 60.0);
            if secs <= 0.001 {
                return false;
            }
            let dur = Duration::from_secs_f64(secs);
            let resume_at = MonotonicInstant::now() + dur;
            if let Some(pb) = core.actions.active_playback.as_mut() {
                pb.phase = PlaybackPhase::WaitingTimer {
                    resume_at: Some(resume_at),
                };
            }
            #[cfg(not(target_family = "wasm"))]
            schedule_playback_wake_after(dur);
            #[cfg(target_family = "wasm")]
            if let Some(w) = bern::wake::waker() {
                w.wake();
            }
            true
        }
    }
}

fn handle_playback_finished(core: &mut CoreState) {
    let finished_name = core
        .actions
        .active_playback
        .take()
        .map(|pb| pb.action_name)
        .unwrap_or_default();
    core.actions.clear_modal_prefill();
    core.actions.clear_stop_prompt();

    if core.actions.active_batch.is_some() {
        finalize_current_batch_item(core, Ok(()));
    } else {
        core.actions.is_replaying = false;
        core.actions.status_message = format!("动作播放完成: {finished_name}");
        core.status_notice = format!("动作播放完成: {finished_name}");
        // Perform a single consolidated thumbnail refresh + timelapse commit once playback finishes.
        core.schedule_thumbnail_refresh();
        core.capture_active_timelapse_commit(
            0,
            None,
            Some(crate::timelapse::make_simple_action_event(
                misa_rin_formats::timelapse::TimelapseActionCategory::Canvas,
                "动作播放完成",
                finished_name.as_str(),
                "action:finish",
            )),
            true,
        );
    }
}

fn handle_playback_failure(core: &mut CoreState, err_msg: String) {
    core.actions.active_playback = None;
    core.actions.clear_modal_prefill();
    core.actions.clear_stop_prompt();
    core.actions.last_error = err_msg.clone();
    core.actions.status_message = format!("动作执行出错: {err_msg}");
    core.status_notice = format!("动作执行出错: {err_msg}");

    if core.actions.active_batch.is_some() {
        finalize_current_batch_item(core, Err(err_msg));
    } else {
        core.actions.is_replaying = false;
    }
}

fn advance_batch_queue(core: &mut CoreState) -> bool {
    let Some(batch_snapshot) = core.actions.active_batch.clone() else {
        return false;
    };
    if batch_snapshot.current_index >= batch_snapshot.items.len() {
        // All items done!
        let processed = batch_snapshot.processed_files;
        let failed = batch_snapshot.failed_files;
        let total = batch_snapshot.items.len();
        let report = format!(
            "批处理「{}」完成：成功 {processed} / 共 {total} 个文件，失败 {failed} 个",
            batch_snapshot.action_name
        );
        if let Some(orig_id) = batch_snapshot.original_active_tab_id {
            if let Some(pos) = core.documents.iter().position(|d| d.id == orig_id) {
                core.active_doc_index = pos;
            }
        }
        core.actions.active_batch = None;
        core.actions.is_replaying = false;
        core.actions.batch_state.running = false;
        core.actions.batch_state.processed_files = processed;
        core.actions.batch_state.failed_files = failed;
        core.actions.batch_state.current_file.clear();
        core.actions.batch_state.last_report = report.clone();
        core.actions.status_message = report.clone();
        core.status_notice = report;
        return true;
    }

    let item = batch_snapshot.items[batch_snapshot.current_index].clone();
    let display_name = match &item {
        BatchTarget::OpenTab { display_name, .. } | BatchTarget::File { display_name, .. } => {
            display_name.clone()
        }
    };
    core.actions.batch_state.current_file = display_name.clone();

    let open_res: Result<(Option<String>, Option<String>), String> = match &item {
        BatchTarget::OpenTab { tab_id, .. } => {
            if let Some(pos) = core.documents.iter().position(|d| d.id == *tab_id) {
                core.active_doc_index = pos;
                let path = core.active_doc().path.clone();
                Ok((None, path))
            } else {
                Err(format!("标签页已关闭: {display_name}"))
            }
        }
        BatchTarget::File { url, .. } => open_batch_file_into_core(core, url)
            .map(|()| (Some(core.active_doc().id.clone()), Some(url.clone())))
            .map_err(|e| e.message),
    };

    match open_res {
        Ok((temp_tab_id, source_url)) => {
            if let Some(b) = core.actions.active_batch.as_mut() {
                b.opened_temp_tab_id = temp_tab_id;
                b.current_source_url = source_url;
            }
            let action = match core.actions.find_action(&batch_snapshot.action_id).cloned() {
                Some(a) => a,
                None => {
                    finalize_current_batch_item(
                        core,
                        Err(format!("未找到动作: {}", batch_snapshot.action_id)),
                    );
                    return true;
                }
            };
            core.actions.active_playback = Some(ActivePlayback {
                action_id: action.id,
                action_name: action.name,
                steps: action.steps,
                next_index: 0,
                current_step_id: None,
                phase: PlaybackPhase::Running,
            });
            true
        }
        Err(err_msg) => {
            finalize_current_batch_item(core, Err(err_msg));
            true
        }
    }
}

fn open_batch_file_into_core(core: &mut CoreState, path_str: &str) -> Result<(), CommandError> {
    let ext = file_io::extension_lower(path_str);
    if ext == "svg" {
        let bytes = file_io::read_bytes(path_str)?;
        let display_name = file_io::display_name(path_str);
        let stem = Path::new(&display_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("SVG");
        let project = import_image_as_document(
            &bytes,
            Some(stem),
            Some(core.svg_raster_size_px.clamp(16, 16384) as u32),
            false,
        )
        .map_err(|e| CommandError::new("svg_import_failed", e.to_string()))?;
        let mut doc = LiveDocument::from_project_document(project);
        doc.path = Some(path_str.to_string());
        core.documents.push(doc);
        core.active_doc_index = core.documents.len() - 1;
        return Ok(());
    }
    crate::engine::MisaRinEngine::open_file_into_core(core, path_str)?;
    if core.active_doc().path.is_none() {
        core.active_doc_mut().path = Some(path_str.to_string());
    }
    Ok(())
}

fn finalize_current_batch_item(core: &mut CoreState, play_res: Result<(), String>) {
    let Some(batch_info) = core.actions.active_batch.clone() else {
        return;
    };
    let current_item = batch_info.items.get(batch_info.current_index).cloned();
    let display_name = current_item
        .as_ref()
        .map(|it| match it {
            BatchTarget::OpenTab { display_name, .. } | BatchTarget::File { display_name, .. } => {
                display_name.clone()
            }
        })
        .unwrap_or_else(|| "untitled".to_string());

    let mut item_result = play_res;

    if item_result.is_ok() {
        item_result = match batch_info.dest_kind {
            BatchDestinationKind::None => Ok(()),
            BatchDestinationKind::SaveAndClose => {
                let save_res =
                    save_batch_current_doc(core, batch_info.current_source_url.as_deref());
                close_batch_tab_if_needed(core, batch_info.opened_temp_tab_id.as_deref(), true);
                save_res
            }
            BatchDestinationKind::Folder => {
                let save_res = export_batch_current_doc_to_folder(
                    core,
                    &display_name,
                    &batch_info.dest_folder,
                    batch_info.export_format.clone(),
                    &batch_info.file_prefix,
                    &batch_info.file_suffix,
                );
                close_batch_tab_if_needed(core, batch_info.opened_temp_tab_id.as_deref(), false);
                save_res
            }
        };
    } else {
        // Close temporary tab on error so we don't leak tabs across large folders.
        close_batch_tab_if_needed(core, batch_info.opened_temp_tab_id.as_deref(), false);
    }

    let should_stop = if let Some(b) = core.actions.active_batch.as_mut() {
        b.opened_temp_tab_id = None;
        b.current_source_url = None;
        b.current_index += 1;
        match item_result {
            Ok(()) => {
                b.processed_files += 1;
                core.actions.batch_state.processed_files = b.processed_files;
                false
            }
            Err(err) => {
                b.failed_files += 1;
                b.errors.push(format!("{display_name}: {err}"));
                core.actions.batch_state.failed_files = b.failed_files;
                core.actions.batch_state.last_error = format!("{display_name}: {err}");
                b.stop_on_error
            }
        }
    } else {
        false
    };

    if should_stop {
        if let Some(b) = core.actions.active_batch.take() {
            let report = format!(
                "批处理遇错中止：已成功 {} 个，失败 {} 个（最后错误: {}）",
                b.processed_files, b.failed_files, core.actions.batch_state.last_error
            );
            core.actions.batch_state.running = false;
            core.actions.batch_state.current_file.clear();
            core.actions.batch_state.last_report = report.clone();
            core.actions.is_replaying = false;
            core.actions.status_message = report.clone();
            core.status_notice = report;
        }
    }
}

fn save_batch_current_doc(core: &mut CoreState, source_url: Option<&str>) -> Result<(), String> {
    let target = source_url
        .map(ToString::to_string)
        .or_else(|| core.active_doc().path.clone());

    if let Some(ref target_str) = target {
        let ext = file_io::extension_lower(target_str);
        if ext == "rin" {
            let project = core.active_doc_mut().to_project_document();
            let bytes = rin::encode(&project).map_err(|e| e.to_string())?;
            file_io::write_bytes(target_str, &bytes).map_err(|e| e.message)?;
            core.active_doc_mut().mark_saved();
            return Ok(());
        }
        let bitmap_format = if ext == "webp" {
            BitmapFormat::Webp
        } else {
            BitmapFormat::Png
        };
        let project = core.active_doc_mut().export_document_view();
        let opts = ExportOptions {
            mode: ExportMode::Bitmap,
            width: Some(project.settings.width.round().max(1.0) as u32),
            height: Some(project.settings.height.round().max(1.0) as u32),
            scale: 1.0,
            bitmap_format,
            resample: ResampleFilter::Bilinear,
            webp_lossless: false,
            webp_quality: 90,
            edge_softening_enabled: false,
            edge_softening_level: 0,
            vector_max_colors: 8,
            vector_simplify_epsilon: 1.2,
        };
        let bytes = export_document(&project, &opts).map_err(|e| e.to_string())?;
        file_io::write_bytes(target_str, &bytes).map_err(|e| e.message)?;
        core.active_doc_mut().mark_saved();
        return Ok(());
    }

    // Fallback for unsaved open tab: save into project store.
    let project = core.active_doc_mut().to_project_document();
    #[cfg(not(target_family = "wasm"))]
    {
        let saved = core
            .project_store
            .save_document(&project)
            .map_err(|e| e.to_string())?;
        let doc = core.active_doc_mut();
        doc.path = saved.path;
        doc.mark_saved();
        Ok(())
    }
    #[cfg(target_family = "wasm")]
    {
        let bytes = rin::encode(&project).map_err(|e| e.to_string())?;
        let stem = core.suggested_document_stem_at(core.active_doc_index);
        let dl = file_io::download_target(&stem, "rin");
        file_io::write_bytes(&dl, &bytes).map_err(|e| e.message)?;
        core.active_doc_mut().mark_saved();
        Ok(())
    }
}

fn export_batch_current_doc_to_folder(
    core: &mut CoreState,
    display_name: &str,
    dest_folder: &str,
    export_format: BitmapExportFormat,
    prefix: &str,
    suffix: &str,
) -> Result<(), String> {
    let project = core.active_doc_mut().export_document_view();
    let stem = Path::new(display_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&project.name);
    let (bitmap_format, ext) = match export_format {
        BitmapExportFormat::Png => (BitmapFormat::Png, "png"),
        BitmapExportFormat::Webp => (BitmapFormat::Webp, "webp"),
    };
    let file_name = format!("{prefix}{stem}{suffix}.{ext}");
    let out_target = if let Some(local_dir) = bern::files::file_path(dest_folder) {
        local_dir.join(&file_name).to_string_lossy().into_owned()
    } else if file_io::is_url_target(dest_folder) {
        format!("{}/{}", dest_folder.trim_end_matches('/'), file_name)
    } else {
        Path::new(dest_folder)
            .join(&file_name)
            .to_string_lossy()
            .into_owned()
    };

    let opts = ExportOptions {
        mode: ExportMode::Bitmap,
        width: Some(project.settings.width.round().max(1.0) as u32),
        height: Some(project.settings.height.round().max(1.0) as u32),
        scale: 1.0,
        bitmap_format,
        resample: ResampleFilter::Bilinear,
        webp_lossless: false,
        webp_quality: 90,
        edge_softening_enabled: false,
        edge_softening_level: 0,
        vector_max_colors: 8,
        vector_simplify_epsilon: 1.2,
    };
    let bytes = export_document(&project, &opts).map_err(|e| e.to_string())?;
    let target = file_io::normalize_download_ext(&out_target, ext);
    file_io::write_bytes(&target, &bytes).map_err(|e| e.message)?;
    Ok(())
}

fn close_batch_tab_if_needed(
    core: &mut CoreState,
    temp_tab_id: Option<&str>,
    close_open_tab: bool,
) {
    let target_id = if let Some(tid) = temp_tab_id {
        Some(tid.to_string())
    } else if close_open_tab && core.documents.len() > 1 {
        Some(core.active_doc().id.clone())
    } else {
        None
    };
    let Some(id) = target_id else {
        return;
    };
    if let Some(pos) = core.documents.iter().position(|d| d.id == id) {
        if core.documents.len() > 1 {
            core.freeze_reference_cards_for_doc(&id);
            core.invalidate_filter_jobs();
            core.documents.remove(pos);
            if core.active_doc_index >= core.documents.len() {
                core.active_doc_index = core.documents.len() - 1;
            }
        }
    }
}

// =============================================================================
// Single Step Execution
// =============================================================================

fn execute_single_step(core: &mut CoreState, action_name: &str, step: &ActionStep) -> StepOutcome {
    match &step.kind {
        ActionStepKind::Stop {
            message,
            allow_continue,
        } => {
            core.actions.stop_prompt = ActionStopPromptState {
                active: true,
                action_name: action_name.to_string(),
                message: message.clone(),
                allow_continue: *allow_continue,
            };
            core.active_dialog = DialogKind::ActionStopPrompt;
            core.actions.status_message = format!("已在停止点暂停: {}", step.name);
            StepOutcome::Suspended(PlaybackPhase::WaitingStop)
        }
        ActionStepKind::Command {
            target,
            params,
            layer_target,
        } => {
            if step.modal_control && step.has_dialog {
                if let Some(suspended) =
                    try_enter_modal_dialog(core, target, params, layer_target.as_ref())
                {
                    return suspended;
                }
            }
            match execute_action_command(core, target, params, layer_target.as_ref()) {
                CommandExecOutcome::Completed => StepOutcome::Completed,
                CommandExecOutcome::PendingCli(pending) => {
                    StepOutcome::Suspended(PlaybackPhase::WaitingCli { pending })
                }
                CommandExecOutcome::Failed(err) => StepOutcome::Failed(err),
            }
        }
        ActionStepKind::MenuItem { command_id, .. } => {
            let empty = Value::Object(Map::new());
            match execute_action_command(core, command_id, &empty, None) {
                CommandExecOutcome::Completed => StepOutcome::Completed,
                CommandExecOutcome::PendingCli(pending) => {
                    StepOutcome::Suspended(PlaybackPhase::WaitingCli { pending })
                }
                CommandExecOutcome::Failed(err) => StepOutcome::Failed(err),
            }
        }
        ActionStepKind::Script { title, code } => {
            let wrapped = format!("(async () => {{\n{code}\n}})()");
            let mut eval = match core.actions.eval_js_script(wrapped) {
                Ok(e) => e,
                Err(err) => return StepOutcome::Failed(err),
            };
            let waker = make_engine_std_waker();
            let mut cx = TaskContext::from_waker(&waker);
            match Pin::new(&mut eval).poll(&mut cx) {
                Poll::Ready(Ok(_)) => StepOutcome::Completed,
                Poll::Ready(Err(err)) => {
                    StepOutcome::Failed(format!("JS 脚本执行失败 ({title}): {err}"))
                }
                Poll::Pending => StepOutcome::Suspended(PlaybackPhase::WaitingScript {
                    title: title.clone(),
                    eval,
                }),
            }
        }
        ActionStepKind::BrushStroke {
            tool,
            points,
            color_argb,
            brush_size,
            opacity,
            erase,
            brush_id,
            stabilizer_strength,
            stabilizer_curve,
            streamline_strength,
            spray_mode,
            smudge_strength,
            smudge_softness,
            liquify_strength,
            liquify_softness,
            liquify_mix,
            liquify_options,
            ..
        } => {
            let parsed_tool = parse_canvas_tool(tool).unwrap_or(CanvasTool::Pen);
            let meta = StrokeRecordMeta {
                brush_id: brush_id.clone(),
                stabilizer_strength: *stabilizer_strength,
                stabilizer_curve: *stabilizer_curve,
                streamline_strength: *streamline_strength,
                spray_mode: spray_mode.clone(),
                smudge_strength: *smudge_strength,
                smudge_softness: *smudge_softness,
                liquify_strength: *liquify_strength,
                liquify_softness: *liquify_softness,
                liquify_mix: *liquify_mix,
                liquify_options: *liquify_options,
            };
            match core.replay_brush_stroke_with_meta(
                parsed_tool,
                points,
                Some(*color_argb),
                *brush_size,
                *opacity,
                *erase,
                &meta,
            ) {
                Ok(()) => StepOutcome::Completed,
                Err(err) => StepOutcome::Failed(err),
            }
        }
        ActionStepKind::UnsupportedImported {
            ps_event, ps_name, ..
        } => {
            core.actions.status_message =
                format!("已跳过未映射的 Photoshop 步骤: {ps_name} ({ps_event})");
            StepOutcome::Completed
        }
    }
}

/// If `step.modal_control && step.has_dialog`, prefill and open the corresponding dialog/preview
/// bar, suspending playback in `PlaybackPhase::WaitingDialog`.
fn try_enter_modal_dialog(
    core: &mut CoreState,
    target: &str,
    params: &Value,
    layer_target: Option<&LayerTargetRef>,
) -> Option<StepOutcome> {
    match target {
        "misarin.apply_filter_direct" => {
            let kind_str = params.get("kind").and_then(Value::as_str).unwrap_or("");
            let kind = parse_filter_kind(kind_str)?;
            if kind == FilterKind::Invert {
                return None;
            }
            if let Some(lt) = layer_target {
                if let Some(lid) = resolve_layer_id_for_playback(core.active_doc(), lt) {
                    core.active_doc_mut().selected_layer_id = lid;
                    core.active_doc_mut().invalidate_tier_cache();
                }
            }
            if let Err(err) = core.begin_filter_async(kind.clone()) {
                return Some(StepOutcome::Failed(err));
            }
            let (p1, p2, p3, int_param) = extract_filter_params_from_json(&kind, params);
            if let Some(mut session) = core
                .active_doc()
                .filter_backup
                .as_ref()
                .map(|b| b.session.clone())
            {
                apply_scalar_filter_params(&mut session, p1, p2, p3, int_param);
                if let Err(err) = core.schedule_filter_preview(session) {
                    return Some(StepOutcome::Failed(err));
                }
            }
            core.active_dialog = DialogKind::None;
            core.actions.status_message =
                format!("等待滤镜确认: {}", filter_kind_display_name(&kind));
            Some(StepOutcome::Suspended(PlaybackPhase::WaitingDialog {
                target: WaitingDialogTarget::Filter(kind),
            }))
        }
        "misarin.apply_free_transform_direct" => {
            if let Some(lt) = layer_target {
                if let Some(lid) = resolve_layer_id_for_playback(core.active_doc(), lt) {
                    core.active_doc_mut().selected_layer_id = lid;
                    core.active_doc_mut().invalidate_tier_cache();
                }
            }
            if let Err(err) = core.active_doc_mut().begin_free_transform() {
                return Some(StepOutcome::Failed(err));
            }
            let tx = params
                .get("translate_x")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let ty = params
                .get("translate_y")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let sx = params.get("scale_x").and_then(Value::as_f64).unwrap_or(1.0);
            let sy = params.get("scale_y").and_then(Value::as_f64).unwrap_or(1.0);
            let rot = params
                .get("rotation_deg")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            if let Err(err) = core
                .active_doc_mut()
                .update_free_transform(tx, ty, sx, sy, rot)
            {
                return Some(StepOutcome::Failed(err));
            }
            core.actions.status_message = "等待自由变换确认".to_string();
            Some(StepOutcome::Suspended(PlaybackPhase::WaitingDialog {
                target: WaitingDialogTarget::FreeTransform,
            }))
        }
        "misarin.new_canvas_with_options" => {
            let title = params
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let width = params
                .get("width")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.new_canvas_width as i64)
                .clamp(1, 16000);
            let height = params
                .get("height")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.new_canvas_height as i64)
                .clamp(1, 16000);
            let bg = params
                .get("background_argb")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.new_canvas_background_color as i64);

            core.prefs.new_canvas_width = width.clamp(1, u16::MAX as i64) as u16;
            core.prefs.new_canvas_height = height.clamp(1, u16::MAX as i64) as u16;
            core.prefs.new_canvas_background_color = bg as u32;

            core.actions.modal_prefill.revision =
                core.actions.modal_prefill.revision.saturating_add(1);
            core.actions.modal_prefill.active = true;
            core.actions.modal_prefill.dialog = DialogKind::NewCanvas;
            core.actions.modal_prefill.title = title;
            core.actions.modal_prefill.width = width;
            core.actions.modal_prefill.height = height;
            core.actions.modal_prefill.background_argb = bg;
            core.active_dialog = DialogKind::NewCanvas;
            core.actions.status_message = "等待「新建画布」对话框确认".to_string();
            Some(StepOutcome::Suspended(PlaybackPhase::WaitingDialog {
                target: WaitingDialogTarget::Dialog(DialogKind::NewCanvas),
            }))
        }
        "misarin.resize_canvas" => {
            let (cur_w, cur_h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            let (width, height) = resolve_canvas_resize_dims(cur_w, cur_h, params);
            let anchor = params
                .get("anchor")
                .and_then(Value::as_str)
                .map(parse_canvas_anchor)
                .unwrap_or(CanvasAnchor::Center);

            core.actions.modal_prefill.revision =
                core.actions.modal_prefill.revision.saturating_add(1);
            core.actions.modal_prefill.active = true;
            core.actions.modal_prefill.dialog = DialogKind::CanvasSize;
            core.actions.modal_prefill.width = width;
            core.actions.modal_prefill.height = height;
            core.actions.modal_prefill.anchor = anchor;
            core.active_dialog = DialogKind::CanvasSize;
            core.actions.status_message = "等待「画布大小」对话框确认".to_string();
            Some(StepOutcome::Suspended(PlaybackPhase::WaitingDialog {
                target: WaitingDialogTarget::Dialog(DialogKind::CanvasSize),
            }))
        }
        "misarin.resize_image" => {
            let (cur_w, cur_h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            let (width, height) = resolve_image_resize_dims(cur_w, cur_h, params);
            let resample = params
                .get("resample")
                .and_then(Value::as_str)
                .map(parse_resample_mode)
                .unwrap_or(ResampleMode::Bilinear);

            core.actions.modal_prefill.revision =
                core.actions.modal_prefill.revision.saturating_add(1);
            core.actions.modal_prefill.active = true;
            core.actions.modal_prefill.dialog = DialogKind::ImageSize;
            core.actions.modal_prefill.width = width;
            core.actions.modal_prefill.height = height;
            core.actions.modal_prefill.resample = resample;
            core.active_dialog = DialogKind::ImageSize;
            core.actions.status_message = "等待「图像大小」对话框确认".to_string();
            Some(StepOutcome::Suspended(PlaybackPhase::WaitingDialog {
                target: WaitingDialogTarget::Dialog(DialogKind::ImageSize),
            }))
        }
        "misarin.export_artwork" => {
            let export_mode = match params
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("Bitmap")
                .to_ascii_lowercase()
                .as_str()
            {
                "vector" | "svg" => ExportModeKind::Vector,
                _ => ExportModeKind::Bitmap,
            };
            let export_format = match params
                .get("bitmap_format")
                .and_then(Value::as_str)
                .unwrap_or("Png")
                .to_ascii_lowercase()
                .as_str()
            {
                "webp" => BitmapExportFormat::Webp,
                _ => BitmapExportFormat::Png,
            };
            core.export_options.mode = export_mode.clone();
            core.export_options.bitmap_format = export_format.clone();
            if let Some(w) = params.get("width").and_then(Value::as_i64) {
                core.export_options.width = w.clamp(1, 16000);
            }
            if let Some(h) = params.get("height").and_then(Value::as_i64) {
                core.export_options.height = h.clamp(1, 16000);
            }

            core.actions.modal_prefill.revision =
                core.actions.modal_prefill.revision.saturating_add(1);
            core.actions.modal_prefill.active = true;
            core.actions.modal_prefill.dialog = DialogKind::Export;
            core.actions.modal_prefill.export_mode = export_mode;
            core.actions.modal_prefill.export_format = export_format;
            core.actions.modal_prefill.width = core.export_options.width;
            core.actions.modal_prefill.height = core.export_options.height;
            core.active_dialog = DialogKind::Export;
            core.actions.status_message = "等待「导出作品」对话框确认".to_string();
            Some(StepOutcome::Suspended(PlaybackPhase::WaitingDialog {
                target: WaitingDialogTarget::Dialog(DialogKind::Export),
            }))
        }
        _ => None,
    }
}

fn extract_filter_params_from_json(kind: &FilterKind, params: &Value) -> (f64, f64, f64, i64) {
    let mut p1 = params.get("p1").and_then(Value::as_f64);
    let mut p2 = params.get("p2").and_then(Value::as_f64);
    let mut p3 = params.get("p3").and_then(Value::as_f64);
    let int_param = params.get("int_param").and_then(Value::as_i64).unwrap_or(0);

    match kind {
        FilterKind::BrightnessContrast => {
            if p1.is_none() {
                if let Some(b) = params.get("brightness").and_then(Value::as_f64) {
                    p1 = Some(if b.abs() <= 1.0 { b * 100.0 } else { b });
                }
            }
            if p2.is_none() {
                if let Some(c) = params.get("contrast").and_then(Value::as_f64) {
                    p2 = Some(if c.abs() <= 1.0 { c * 100.0 } else { c });
                }
            }
        }
        FilterKind::HueSaturation => {
            if p1.is_none() {
                p1 = params.get("hue").and_then(Value::as_f64);
            }
            if p2.is_none() {
                p2 = params.get("saturation").and_then(Value::as_f64);
            }
            if p3.is_none() {
                p3 = params.get("lightness").and_then(Value::as_f64);
            }
        }
        FilterKind::GaussianBlur | FilterKind::LineNarrow | FilterKind::FillExpand => {
            if p1.is_none() {
                p1 = params.get("radius").and_then(Value::as_f64);
            }
        }
        FilterKind::BlackWhite => {
            if p1.is_none() {
                p1 = Some(
                    params
                        .get("bw_black")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0),
                );
            }
            if p2.is_none() {
                p2 = Some(
                    params
                        .get("bw_white")
                        .and_then(Value::as_f64)
                        .unwrap_or(100.0),
                );
            }
            if p3.is_none() {
                p3 = Some(
                    params
                        .get("bw_midtone")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0),
                );
            }
        }
        _ => {}
    }

    (
        p1.unwrap_or(0.0),
        p2.unwrap_or(0.0),
        p3.unwrap_or(0.0),
        int_param,
    )
}

fn resolve_image_resize_dims(cur_w: i64, cur_h: i64, params: &Value) -> (i64, i64) {
    let explicit_w = params.get("width").and_then(Value::as_i64);
    let explicit_h = params.get("height").and_then(Value::as_i64);
    let pct_w = params.get("width_percent").and_then(Value::as_f64);
    let pct_h = params.get("height_percent").and_then(Value::as_f64);

    let w_opt = explicit_w.or_else(|| pct_w.map(|p| ((cur_w as f64) * p / 100.0).round() as i64));
    let h_opt = explicit_h.or_else(|| pct_h.map(|p| ((cur_h as f64) * p / 100.0).round() as i64));

    let (w, h) = match (w_opt, h_opt) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => {
            let ratio = (cur_h.max(1) as f64) / (cur_w.max(1) as f64);
            (w, ((w as f64) * ratio).round() as i64)
        }
        (None, Some(h)) => {
            let ratio = (cur_w.max(1) as f64) / (cur_h.max(1) as f64);
            (((h as f64) * ratio).round() as i64, h)
        }
        (None, None) => (cur_w, cur_h),
    };
    (w.clamp(1, 16000), h.clamp(1, 16000))
}

fn resolve_canvas_resize_dims(cur_w: i64, cur_h: i64, params: &Value) -> (i64, i64) {
    let relative = params
        .get("relative")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let raw_w = params.get("width").and_then(Value::as_i64);
    let raw_h = params.get("height").and_then(Value::as_i64);
    let (w, h) = if relative {
        (cur_w + raw_w.unwrap_or(0), cur_h + raw_h.unwrap_or(0))
    } else {
        (raw_w.unwrap_or(cur_w), raw_h.unwrap_or(cur_h))
    };
    (w.clamp(1, 16000), h.clamp(1, 16000))
}

// =============================================================================
// Direct In-Engine Command Dispatcher + Non-Blocking CLI Fallback
// =============================================================================

pub enum CommandExecOutcome {
    Completed,
    PendingCli(PendingCliDispatch),
    Failed(String),
}

fn resolve_step_layer_id(
    core: &CoreState,
    params: &Value,
    layer_target: Option<&LayerTargetRef>,
) -> Option<String> {
    if let Some(lt) = layer_target {
        if let Some(id) = resolve_layer_id_for_playback(core.active_doc(), lt) {
            return Some(id);
        }
    }
    if let Some(raw_id) = params.get("layer_id").and_then(Value::as_str) {
        if !raw_id.is_empty() && core.active_doc().layer_index(raw_id).is_some() {
            return Some(raw_id.to_string());
        }
    }
    resolve_layer_id_for_playback(core.active_doc(), &LayerTargetRef::Active)
}

pub fn execute_action_command(
    core: &mut CoreState,
    target: &str,
    params: &Value,
    layer_target: Option<&LayerTargetRef>,
) -> CommandExecOutcome {
    if matches!(
        target,
        "misarin.select_all"
            | "misarin.deselect"
            | "misarin.invert_selection"
            | "misarin.select_similar_color_with_fringe"
            | "misarin.delete_selection_pixels"
            | "misarin.cut_selection"
            | "misarin.paste_as_new_layer"
            | "misarin.paste_selection"
            | "misarin.clear_selection_pixels"
            | "misarin.clear_layer"
            | "misarin.fill_layer"
            | "misarin.fill_selection"
            | "misarin.canvas_translate_layer"
            | "misarin.canvas_translate_selection"
    ) && let Err(e) = core.require_committed_selection()
    {
        return CommandExecOutcome::Failed(e.message);
    }
    let limit = core.prefs.history_limit as usize;
    match target {
        // --- Layers ---
        "misarin.add_layer" => {
            let custom_name = params
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let locale = core.effective_locale_tag();
            let doc = core.active_doc_mut();
            doc.push_undo(limit);
            let insert_at = doc
                .selected_layer_index()
                .map(|i| i + 1)
                .unwrap_or(doc.layers.len());
            let name = custom_name
                .unwrap_or_else(|| crate::i18n::default_layer_name(locale, doc.layers.len() + 1));
            let layer = LiveLayer::blank(name, doc.width, doc.height);
            let new_id = layer.id.clone();
            doc.layers.insert(insert_at, layer);
            doc.refresh_layer_thumbnail(insert_at);
            doc.selected_layer_id = new_id;
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.duplicate_layer" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let custom_name = params
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let locale = core.effective_locale_tag();
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            doc.push_undo(limit);
            let mut copy = doc.layers[idx].clone();
            copy.id = misa_rin_formats::rin::generate_layer_id();
            copy.name =
                custom_name.unwrap_or_else(|| crate::i18n::layer_copy_name(locale, &copy.name));
            copy.thumb_dirty = true;
            let new_id = copy.id.clone();
            doc.layers.insert(idx + 1, copy);
            doc.selected_layer_id = new_id;
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.delete_layer" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if core.text_tool.editing_layer_id.as_deref() == Some(layer_id.as_str()) {
                core.cancel_text_session();
            }
            let doc = core.active_doc_mut();
            if doc.layers.len() <= 1 {
                return CommandExecOutcome::Failed("至少需要保留一个图层".to_string());
            }
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            doc.push_undo(limit);
            let removed = doc.layers.remove(idx);
            mem_images::remove_slot(&format!("layer/{}/{}", doc.id, removed.id));
            if doc.selected_layer_id == removed.id {
                let next_idx = idx.saturating_sub(1).min(doc.layers.len() - 1);
                doc.selected_layer_id = doc.layers[next_idx].id.clone();
            }
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.merge_layer_down" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if idx == 0 {
                return CommandExecOutcome::Failed("最底层无法向下合并".to_string());
            }
            if doc.layers[idx].locked || doc.layers[idx - 1].locked {
                return CommandExecOutcome::Failed("锁定图层无法合并".to_string());
            }
            doc.push_undo(limit);
            let upper = doc.layers.remove(idx);
            let lower = &mut doc.layers[idx - 1];
            let mode = blend_to_rin(upper.blend_mode);
            let op = upper.opacity.clamp(0.0, 1.0);
            for (i, dst_px) in lower.pixels_mut().iter_mut().enumerate() {
                let src = upper.pixels.get(i).copied().unwrap_or(0);
                let src_a = ((src >> 24) & 0xff) as f64;
                if src_a <= 0.0 || !upper.visible {
                    continue;
                }
                let mut eff = op;
                if upper.clipping_mask {
                    let dst_a = ((*dst_px >> 24) & 0xff) as f64;
                    if dst_a <= 0.0 {
                        continue;
                    }
                    eff *= dst_a / 255.0;
                }
                let eff_a = (src_a * eff).round().clamp(0.0, 255.0) as u32;
                if eff_a == 0 {
                    continue;
                }
                let eff_src = (eff_a << 24) | (src & 0x00FF_FFFF);
                *dst_px = blend_argb(*dst_px, eff_src, mode, i);
            }
            lower.text = None;
            lower.text_box_size = None;
            lower.overflow = None;
            lower.thumb_dirty = true;
            doc.selected_layer_id = lower.id.clone();
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.flatten_layers" => {
            let locale = core.effective_locale_tag();
            let doc = core.active_doc_mut();
            if doc.layers.len() <= 1 {
                return CommandExecOutcome::Completed;
            }
            doc.push_undo(limit);
            let composited = doc.composite_argb();
            let mut flat = LiveLayer::blank(
                crate::i18n::merged_layer_name(locale),
                doc.width,
                doc.height,
            );
            flat.set_pixels_arc(Arc::new(composited));
            flat.thumb_dirty = true;
            let new_id = flat.id.clone();
            doc.layers = vec![flat];
            doc.selected_layer_id = new_id;
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.set_layer_opacity"
        | "misarin.set_layer_opacity_pct"
        | "misarin.commit_layer_opacity_pct" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let opacity = if let Some(v) = params.get("opacity").and_then(Value::as_f64) {
                if v > 1.0 {
                    (v / 100.0).clamp(0.0, 1.0)
                } else {
                    v.clamp(0.0, 1.0)
                }
            } else if let Some(pct) = params.get("pct").and_then(Value::as_f64) {
                (pct / 100.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if (doc.layers[idx].opacity - opacity).abs() > 1e-6 {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].opacity = opacity;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.mark_layer_opacity_changed(&layer_id, true);
                doc.sync_dirty_from_revision();
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.set_layer_blend_mode" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let mode = params
                .get("mode")
                .and_then(Value::as_str)
                .and_then(parse_blend_mode)
                .unwrap_or(BlendMode::Normal);
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].blend_mode != mode {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].blend_mode = mode;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.mark_changed(true);
                doc.sync_dirty_from_revision();
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.set_layer_visibility" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let visible = params
                .get("visible")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].visible != visible {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].visible = visible;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.mark_changed(true);
                doc.sync_dirty_from_revision();
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.set_layer_clipping_mask" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let clipping = params
                .get("clipping")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].clipping_mask != clipping {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].clipping_mask = clipping;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.mark_changed(true);
                doc.sync_dirty_from_revision();
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.set_layer_locked" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let locked = params
                .get("locked")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].locked != locked {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].locked = locked;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.revision = doc.revision.saturating_add(1);
                doc.updated_at_micros = now_micros();
            }
            CommandExecOutcome::Completed
        }
        "misarin.rename_layer" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() {
                return CommandExecOutcome::Failed("图层名称不能为空".to_string());
            }
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].name != name {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].name = name;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.revision = doc.revision.saturating_add(1);
                doc.updated_at_micros = now_micros();
            }
            CommandExecOutcome::Completed
        }
        "misarin.select_layer" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let doc = core.active_doc_mut();
            if doc.selected_layer_id != layer_id {
                doc.selected_layer_id = layer_id;
                doc.invalidate_tier_cache();
            }
            CommandExecOutcome::Completed
        }
        "misarin.select_relative_layer" => {
            let dir_ref = layer_target.cloned().or_else(|| {
                params
                    .get("direction")
                    .and_then(Value::as_str)
                    .and_then(parse_relative_direction)
            });
            let Some(target_ref) = dir_ref else {
                return CommandExecOutcome::Failed("无效的相对图层方向".to_string());
            };
            let Some(lid) = resolve_layer_id_for_playback(core.active_doc(), &target_ref) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let doc = core.active_doc_mut();
            if doc.selected_layer_id != lid {
                doc.selected_layer_id = lid;
                doc.invalidate_tier_cache();
            }
            CommandExecOutcome::Completed
        }
        "misarin.select_layer_by_name" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let Some(lid) = resolve_layer_id_for_playback(
                core.active_doc(),
                &LayerTargetRef::ByName(name.to_string()),
            ) else {
                return CommandExecOutcome::Failed(format!("未找到名为 \"{name}\" 的图层"));
            };
            let doc = core.active_doc_mut();
            if doc.selected_layer_id != lid {
                doc.selected_layer_id = lid;
                doc.invalidate_tier_cache();
            }
            CommandExecOutcome::Completed
        }
        "misarin.reorder_layer" => {
            let from_index = params
                .get("from_index")
                .and_then(Value::as_i64)
                .unwrap_or(-1);
            let to_index = params.get("to_index").and_then(Value::as_i64).unwrap_or(-1);
            let doc = core.active_doc_mut();
            let len = doc.layers.len();
            if from_index < 0
                || to_index < 0
                || from_index as usize >= len
                || to_index as usize >= len
            {
                return CommandExecOutcome::Failed("图层重排索引越界".to_string());
            }
            if from_index != to_index {
                let doc_from = len - 1 - from_index as usize;
                let doc_to = len - 1 - to_index as usize;
                doc.push_undo(limit);
                let layer = doc.layers.remove(doc_from);
                doc.layers.insert(doc_to, layer);
                doc.mark_changed(true);
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.clear_layer"
        | "misarin.delete_selection_pixels"
        | "misarin.clear_selection_pixels" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].locked {
                return CommandExecOutcome::Failed("图层已锁定".to_string());
            }
            doc.push_undo(limit);
            doc.fill_layer_selection(idx, 0);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.fill_layer" | "misarin.fill_selection" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let color = params
                .get("argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .unwrap_or(core.prefs.primary_color);
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].locked {
                return CommandExecOutcome::Failed("图层已锁定".to_string());
            }
            doc.push_undo(limit);
            doc.fill_layer_selection(idx, color);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.rasterize_text_layer" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].text.is_some() {
                doc.push_undo(limit);
                doc.layers[idx].text = None;
                doc.layers[idx].text_box_size = None;
                doc.layers[idx].thumb_dirty = true;
                doc.mark_changed(true);
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }

        // --- Filters ---
        "misarin.apply_filter_direct" => {
            if let Some(lt) = layer_target {
                if let Some(lid) = resolve_layer_id_for_playback(core.active_doc(), lt) {
                    core.active_doc_mut().selected_layer_id = lid;
                    core.active_doc_mut().invalidate_tier_cache();
                }
            }
            let kind_str = params.get("kind").and_then(Value::as_str).unwrap_or("");
            if let Some(kind) = parse_filter_kind(kind_str) {
                let (p1, p2, p3, int_param) = extract_filter_params_from_json(&kind, params);
                match core.apply_filter_direct_sync(kind, p1, p2, p3, int_param) {
                    Ok(()) => CommandExecOutcome::Completed,
                    Err(e) => CommandExecOutcome::Failed(e),
                }
            } else if kind_str.eq_ignore_ascii_case("Sharpen") {
                let amount = params.get("p1").and_then(Value::as_f64).unwrap_or(50.0);
                match apply_inline_sharpen(core, amount, limit) {
                    Ok(()) => CommandExecOutcome::Completed,
                    Err(e) => CommandExecOutcome::Failed(e),
                }
            } else if kind_str.eq_ignore_ascii_case("Noise") {
                let amount = params.get("p1").and_then(Value::as_f64).unwrap_or(10.0);
                let mono = params
                    .get("monochromatic")
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| {
                        params.get("int_param").and_then(Value::as_i64).unwrap_or(0) != 0
                    });
                match apply_inline_noise(core, amount, mono, limit) {
                    Ok(()) => CommandExecOutcome::Completed,
                    Err(e) => CommandExecOutcome::Failed(e),
                }
            } else {
                CommandExecOutcome::Failed(format!("未知滤镜类型: {kind_str}"))
            }
        }
        "misarin.apply_invert_immediately" => {
            match core.apply_filter_direct_sync(FilterKind::Invert, 0.0, 0.0, 0.0, 0) {
                Ok(()) => CommandExecOutcome::Completed,
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }

        // --- Transforms & Canvas Geometry ---
        "misarin.apply_free_transform_direct" => {
            if let Some(lt) = layer_target {
                if let Some(lid) = resolve_layer_id_for_playback(core.active_doc(), lt) {
                    core.active_doc_mut().selected_layer_id = lid;
                    core.active_doc_mut().invalidate_tier_cache();
                }
            }
            let tx = params
                .get("translate_x")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let ty = params
                .get("translate_y")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let sx = params.get("scale_x").and_then(Value::as_f64).unwrap_or(1.0);
            let sy = params.get("scale_y").and_then(Value::as_f64).unwrap_or(1.0);
            let rot = params
                .get("rotation_deg")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            match core.apply_free_transform_direct_sync(tx, ty, sx, sy, rot) {
                Ok(()) => CommandExecOutcome::Completed,
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.resize_image" => {
            let (cur_w, cur_h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            let (width, height) = resolve_image_resize_dims(cur_w, cur_h, params);
            let resample = params
                .get("resample")
                .and_then(Value::as_str)
                .map(parse_resample_mode)
                .unwrap_or(ResampleMode::Bilinear);
            core.cancel_incompatible_canvas_previews();
            match core
                .active_doc_mut()
                .resize_image(width as u32, height as u32, resample, limit)
            {
                Ok(()) => {
                    core.export_options.width = width;
                    core.export_options.height = height;
                    core.schedule_thumbnail_refresh();
                    CommandExecOutcome::Completed
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.resize_canvas" => {
            let (cur_w, cur_h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            let (width, height) = resolve_canvas_resize_dims(cur_w, cur_h, params);
            let anchor = params
                .get("anchor")
                .and_then(Value::as_str)
                .map(parse_canvas_anchor)
                .unwrap_or(CanvasAnchor::Center);
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut()
                .resize_canvas(width as u32, height as u32, anchor, limit);
            core.export_options.width = width;
            core.export_options.height = height;
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.rotate_canvas_90_cw" => {
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut().rotate_90(true, limit);
            let (w, h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            core.export_options.width = w;
            core.export_options.height = h;
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.rotate_canvas_90_ccw" => {
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut().rotate_90(false, limit);
            let (w, h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            core.export_options.width = w;
            core.export_options.height = h;
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.rotate_canvas_180" => {
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut().rotate_180(limit);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.flip_canvas_horizontal" => {
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut().flip_horizontal(limit);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.flip_canvas_vertical" => {
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut().flip_vertical(limit);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.new_canvas_with_options" | "misarin.new_canvas" => {
            let width = params
                .get("width")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.new_canvas_width as i64)
                .clamp(1, 16000);
            let height = params
                .get("height")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.new_canvas_height as i64)
                .clamp(1, 16000);
            let bg = params
                .get("background_argb")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.new_canvas_background_color as i64);
            let locale = core.effective_locale_tag();
            let title = params
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| {
                    crate::i18n::untitled_canvas_title(locale, core.documents.len() + 1)
                });
            let doc =
                LiveDocument::new_localized(title, width as u32, height as u32, bg as u32, locale);
            core.documents.push(doc);
            core.active_doc_index = core.documents.len() - 1;
            core.export_options.width = width;
            core.export_options.height = height;
            CommandExecOutcome::Completed
        }

        // --- Selection & Clipboard ---
        "misarin.select_all" => {
            core.active_doc_mut().select_all(limit);
            CommandExecOutcome::Completed
        }
        "misarin.deselect" => {
            let doc = core.active_doc_mut();
            if doc.selection_mask.is_some() {
                let before = doc.selection_mask.clone();
                doc.push_selection_undo(before, limit);
            }
            doc.set_selection_mask_owned(None);
            doc.selection_preview = None;
            doc.polygon_selection_points.clear();
            doc.mark_overlay_changed();
            CommandExecOutcome::Completed
        }
        "misarin.invert_selection" => {
            core.active_doc_mut().invert_selection(limit);
            CommandExecOutcome::Completed
        }
        "misarin.select_similar_color_with_fringe" => {
            let tol = params
                .get("tolerance")
                .and_then(|v| v.as_u64())
                .map(|v| v.min(255) as u8)
                .unwrap_or(core.prefs.magic_wand_tolerance);
            core.active_doc_mut()
                .apply_select_similar_color_with_fringe(tol, limit);
            CommandExecOutcome::Completed
        }
        "misarin.copy_selection" => match core.copy_selection_to_clipboard() {
            Ok(_) => CommandExecOutcome::Completed,
            Err(e) => CommandExecOutcome::Failed(e.message),
        },
        "misarin.cut_selection" => {
            match execute_action_command(core, "misarin.copy_selection", params, layer_target) {
                CommandExecOutcome::Completed => execute_action_command(
                    core,
                    "misarin.delete_selection_pixels",
                    params,
                    layer_target,
                ),
                other => other,
            }
        }
        "misarin.paste_as_new_layer" | "misarin.paste_selection" => {
            match core.paste_clipboard_as_new_layer() {
                Ok(_) => CommandExecOutcome::Completed,
                Err(e) => CommandExecOutcome::Failed(e.message),
            }
        }
        "misarin.new_canvas_from_clipboard" => match core.create_new_canvas_from_clipboard() {
            Ok(_) => CommandExecOutcome::Completed,
            Err(e) => CommandExecOutcome::Failed(e.message),
        },

        // --- Color & Tools ---
        "misarin.set_primary_color_argb" => {
            let argb = params
                .get("argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .or_else(|| {
                    params
                        .get("hex")
                        .and_then(Value::as_str)
                        .and_then(parse_hex_argb)
                })
                .unwrap_or(0xFF00_0000);
            core.set_primary_color(argb);
            CommandExecOutcome::Completed
        }
        "misarin.set_secondary_color_argb" => {
            let argb = params
                .get("argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .or_else(|| {
                    params
                        .get("hex")
                        .and_then(Value::as_str)
                        .and_then(parse_hex_argb)
                })
                .unwrap_or(0xFFFF_FFFF);
            core.secondary_color_argb = argb;
            CommandExecOutcome::Completed
        }
        "misarin.set_primary_color_hex" => {
            let hex = params
                .get("hex")
                .and_then(Value::as_str)
                .unwrap_or("#000000");
            if let Some(argb) = parse_hex_argb(hex) {
                core.set_primary_color(argb);
                CommandExecOutcome::Completed
            } else {
                CommandExecOutcome::Failed(format!("无效 HEX 颜色值: {hex}"))
            }
        }
        "misarin.set_primary_color_hsv" => {
            let h = params.get("h").and_then(Value::as_f64).unwrap_or(0.0);
            let s = params.get("s").and_then(Value::as_f64).unwrap_or(0.0);
            let v = params.get("v").and_then(Value::as_f64).unwrap_or(0.0);
            let alpha = params.get("alpha").and_then(Value::as_i64).unwrap_or(255);
            core.set_primary_color_hsv_live(h, s, v, alpha);
            CommandExecOutcome::Completed
        }
        "misarin.swap_primary_secondary_colors" | "misarin.swap_colors" => {
            let prev_primary = core.prefs.primary_color;
            let prev_secondary = core.secondary_color_argb;
            core.secondary_color_argb = prev_primary;
            core.set_primary_color(prev_secondary);
            CommandExecOutcome::Completed
        }
        "misarin.reset_default_colors" => {
            core.secondary_color_argb = 0xFFFF_FFFF;
            core.prefs.brush_tools_eraser_mode = false;
            core.set_primary_color(0xFF14_1416);
            CommandExecOutcome::Completed
        }
        "misarin.select_tool" => {
            let tool = params
                .get("tool")
                .and_then(Value::as_str)
                .and_then(parse_canvas_tool)
                .unwrap_or(CanvasTool::Pen);
            if tool != CanvasTool::Eraser {
                core.previous_non_eraser_tool = tool.clone();
            }
            core.active_tool = tool;
            core.active_doc_mut().mark_overlay_changed();
            CommandExecOutcome::Completed
        }
        "misarin.set_pen_size" => {
            let size = params.get("size").and_then(Value::as_f64).unwrap_or(16.0);
            core.prefs.pen_stroke_width = round_stroke_width(size);
            core.save_preferences_best_effort();
            CommandExecOutcome::Completed
        }
        "misarin.select_brush" | "misarin.set_brush_preset" => {
            let brush_id = params
                .get("brush_id")
                .or_else(|| params.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if !brush_id.is_empty() {
                core.brush_library.select_preset(brush_id);
            }
            CommandExecOutcome::Completed
        }

        // --- Track B Canvas Tools ---
        "misarin.canvas_enclose_fill" => {
            let points = match parse_polygon_points_json(
                params
                    .get("points_json")
                    .and_then(Value::as_str)
                    .unwrap_or("[]"),
            ) {
                Ok(points) => points,
                Err(e) => return CommandExecOutcome::Failed(e),
            };
            let settings = match params.get("settings") {
                Some(v) => match serde_json::from_value(v.clone()) {
                    Ok(s) => s,
                    Err(e) => return CommandExecOutcome::Failed(e.to_string()),
                },
                // Legacy enclose commands predate open strokes.
                None => misa_rin_formats::preferences::EncloseFillPreferences {
                    mode: misa_rin_formats::preferences::EncloseMode::Enclose,
                    ..core.prefs.enclose
                },
            };
            let color = params
                .get("color_argb")
                .and_then(Value::as_u64)
                .map(|c| c as u32)
                .unwrap_or(core.prefs.primary_color);
            if core
                .active_doc_mut()
                .apply_enclose_fill(&points, color, settings, limit)
            {
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.canvas_bucket_fill" => {
            let x = params.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
            let y = params.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
            let tolerance = params
                .get("tolerance")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.bucket_tolerance as i64) as i32;
            let fill_gap = params
                .get("fill_gap")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.bucket_fill_gap as i64) as i32;
            let antialias_level = params
                .get("antialias_level")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.bucket_antialias_level as i64)
                as i32;
            let sample_all_layers = params
                .get("sample_all_layers")
                .and_then(Value::as_bool)
                .unwrap_or(core.prefs.bucket_sample_all_layers);
            let contiguous = params
                .get("contiguous")
                .and_then(Value::as_bool)
                .unwrap_or(core.prefs.bucket_contiguous);
            let swallow_color_line = params
                .get("swallow_color_line")
                .and_then(Value::as_bool)
                .unwrap_or(core.prefs.bucket_swallow_color_line);
            let erase = params.get("erase").and_then(Value::as_bool);
            let color = if erase == Some(true) {
                0
            } else {
                params
                    .get("color_argb")
                    .and_then(Value::as_i64)
                    .map(|raw| {
                        if raw == 0 {
                            0
                        } else {
                            normalize_opaque_color_argb(raw)
                        }
                    })
                    .unwrap_or_else(|| {
                        if erase.is_none() && core.prefs.brush_tools_eraser_mode {
                            0
                        } else {
                            core.prefs.primary_color
                        }
                    })
            };
            let swallow_mode = swallow_mode_from_pref(core.prefs.bucket_swallow_color_line_mode);
            let pattern = match params.get("texture").and_then(Value::as_str) {
                Some(tag) => {
                    let pref = bucket_texture_from_action_tag(tag);
                    let elem_size = params
                        .get("pattern_size")
                        .and_then(Value::as_f64)
                        .unwrap_or(core.prefs.bucket_pattern_size)
                        as f32;
                    let density = params
                        .get("pattern_density")
                        .and_then(Value::as_i64)
                        .unwrap_or(core.prefs.bucket_pattern_density as i64)
                        as f32;
                    misa_rin_engine::api::bucket_fill::BucketPattern::new(
                        bucket_texture_kind_from_pref(pref),
                        elem_size,
                        density,
                    )
                }
                None => misa_rin_engine::api::bucket_fill::BucketPattern::SOLID,
            };
            let changed = core.active_doc_mut().apply_bucket_fill_with_pattern(
                x,
                y,
                color,
                tolerance,
                fill_gap,
                antialias_level,
                sample_all_layers,
                contiguous,
                swallow_color_line,
                swallow_mode,
                pattern,
                limit,
            );
            if changed {
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.canvas_magic_wand" => {
            let x = params.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
            let y = params.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
            let tolerance = params
                .get("tolerance")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.magic_wand_tolerance as i64)
                as i32;
            let additive = params
                .get("additive")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            core.active_doc_mut()
                .apply_magic_wand(x, y, tolerance, additive, limit);
            CommandExecOutcome::Completed
        }
        "misarin.canvas_eyedropper" => {
            let x = params.get("x").and_then(Value::as_i64).unwrap_or(0);
            let y = params.get("y").and_then(Value::as_i64).unwrap_or(0);
            let _ = core.sample_eyedropper_at_coords(x as i32, y as i32);
            CommandExecOutcome::Completed
        }
        "misarin.canvas_select_rect" => {
            let x1 = params.get("x1").and_then(Value::as_f64).unwrap_or(0.0);
            let y1 = params.get("y1").and_then(Value::as_f64).unwrap_or(0.0);
            let x2 = params.get("x2").and_then(Value::as_f64).unwrap_or(0.0);
            let y2 = params.get("y2").and_then(Value::as_f64).unwrap_or(0.0);
            let ellipse = params
                .get("ellipse")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let additive = params
                .get("additive")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let doc = core.active_doc_mut();
            let before = doc.selection_mask.clone();
            doc.push_selection_undo(before, limit);
            doc.set_selection_rect(Point2::new(x1, y1), Point2::new(x2, y2), ellipse, additive);
            CommandExecOutcome::Completed
        }
        "misarin.canvas_select_polygon" => {
            let points_json = params
                .get("points_json")
                .and_then(Value::as_str)
                .unwrap_or("[]");
            let additive = params
                .get("additive")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match parse_polygon_points_json(points_json) {
                Ok(pts) => {
                    if pts.len() >= 3 {
                        let doc = core.active_doc_mut();
                        let before = doc.selection_mask.clone();
                        doc.push_selection_undo(before, limit);
                        doc.set_selection_polygon(&pts, additive);
                    }
                    CommandExecOutcome::Completed
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.canvas_draw_shape" => {
            let variant = params
                .get("variant")
                .and_then(Value::as_str)
                .map(parse_shape_variant)
                .unwrap_or(ShapeVariant::Rectangle);
            let filled = params
                .get("filled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let x1 = params.get("x1").and_then(Value::as_f64).unwrap_or(0.0);
            let y1 = params.get("y1").and_then(Value::as_f64).unwrap_or(0.0);
            let x2 = params.get("x2").and_then(Value::as_f64).unwrap_or(0.0);
            let y2 = params.get("y2").and_then(Value::as_f64).unwrap_or(0.0);
            let stroke_width = params
                .get("stroke_width")
                .and_then(Value::as_f64)
                .unwrap_or(core.prefs.pen_stroke_width);
            let shift_constrained = params
                .get("shift_constrained")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let color = params
                .get("color_argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .unwrap_or(core.prefs.primary_color);
            let erase = params
                .get("erase")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let ok = core.apply_shape_with_brush(
                variant,
                filled,
                Point2::new(x1, y1),
                Point2::new(x2, y2),
                stroke_width,
                color,
                erase,
                shift_constrained,
                limit,
                0.0,
            );
            if ok {
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.canvas_translate_layer" | "misarin.canvas_translate_selection" => {
            let dx = params.get("dx").and_then(Value::as_i64).unwrap_or(0) as i32;
            let dy = params.get("dy").and_then(Value::as_i64).unwrap_or(0) as i32;
            let crop_outside = params
                .get("crop_outside")
                .and_then(Value::as_bool)
                .unwrap_or(core.prefs.layer_adjust_crop_outside);
            if dx == 0 && dy == 0 {
                return CommandExecOutcome::Completed;
            }
            let Some(lid) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if core
                .active_doc()
                .layer_index(&lid)
                .is_some_and(|i| core.active_doc().layers[i].locked)
            {
                return CommandExecOutcome::Failed("当前图层已锁定，无法移动".to_string());
            }
            // Preserve the scope of a recording even when the current
            // document has a different selection (or none at all).
            let doc = core.active_doc_mut();
            if target == "misarin.canvas_translate_selection" {
                if doc.selection_mask.is_none()
                    || !doc.begin_layer_adjust_preview(&lid, crop_outside)
                {
                    return CommandExecOutcome::Failed("当前图层没有可移动的选区内容".into());
                }
            } else if !doc.begin_whole_layers_adjust_preview(&[lid], crop_outside) {
                return CommandExecOutcome::Failed("目标图层无法移动".into());
            }
            doc.update_layer_adjust_preview(dx, dy);
            if doc.commit_layer_adjust_preview(limit) {
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.canvas_stroke_polyline" => {
            let points_json = params
                .get("points_json")
                .and_then(Value::as_str)
                .unwrap_or("[]");
            let stroke_width = params
                .get("stroke_width")
                .and_then(Value::as_f64)
                .unwrap_or(core.prefs.pen_stroke_width);
            let color = params
                .get("color_argb")
                .and_then(Value::as_i64)
                .map(|c| c as u32)
                .unwrap_or(core.prefs.primary_color);
            let erase = params
                .get("erase")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let brush_id = params.get("brush_id").and_then(Value::as_str);
            let prev_brush = core.brush_library.selected_id().to_string();
            let switched =
                brush_id.is_some_and(|bid| core.brush_library.select_preset_transient(bid));
            let preset = core.effective_brush_preset();
            if switched {
                core.brush_library.select_preset_transient(&prev_brush);
            }
            match parse_polygon_points_json(points_json) {
                Ok(pts) => {
                    if core.active_doc_mut().stroke_polyline_points(
                        &pts,
                        stroke_width,
                        color,
                        &preset,
                        erase,
                        limit,
                    ) {
                        core.schedule_thumbnail_refresh();
                    }
                    CommandExecOutcome::Completed
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.canvas_fill_polygon" => {
            let points_json = params
                .get("points_json")
                .and_then(Value::as_str)
                .unwrap_or("[]");
            let stroke_width = params
                .get("stroke_width")
                .and_then(Value::as_f64)
                .unwrap_or(core.prefs.pen_stroke_width);
            let color = params
                .get("color_argb")
                .and_then(Value::as_i64)
                .map(|c| c as u32)
                .unwrap_or(core.prefs.primary_color);
            let erase = params
                .get("erase")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let brush_id = params.get("brush_id").and_then(Value::as_str);
            let prev_brush = core.brush_library.selected_id().to_string();
            let switched =
                brush_id.is_some_and(|bid| core.brush_library.select_preset_transient(bid));
            let preset = core.effective_brush_preset();
            if switched {
                core.brush_library.select_preset_transient(&prev_brush);
            }
            match parse_polygon_points_json(points_json) {
                Ok(pts) => {
                    if core.active_doc_mut().fill_polygon_points(
                        &pts,
                        stroke_width,
                        color,
                        &preset,
                        erase,
                        limit,
                    ) {
                        core.schedule_thumbnail_refresh();
                    }
                    CommandExecOutcome::Completed
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.canvas_replay_stroke" => {
            let tool = params
                .get("tool")
                .and_then(Value::as_str)
                .and_then(parse_canvas_tool)
                .unwrap_or(CanvasTool::Pen);
            let points_json = params
                .get("points_json")
                .and_then(Value::as_str)
                .unwrap_or("[]");
            let brush_size = params
                .get("brush_size")
                .and_then(Value::as_f64)
                .unwrap_or(core.prefs.pen_stroke_width);
            let opacity = params.get("opacity").and_then(Value::as_f64).unwrap_or(1.0);
            let erase = params
                .get("erase")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let color = params
                .get("color_argb")
                .and_then(Value::as_i64)
                .map(|c| c as u32);
            match parse_stroke_points_json(points_json) {
                Ok(pts) => {
                    match core.replay_brush_stroke(tool, &pts, color, brush_size, opacity, erase) {
                        Ok(()) => CommandExecOutcome::Completed,
                        Err(e) => CommandExecOutcome::Failed(e),
                    }
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.create_or_update_text_layer" => {
            let text = params
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or(&core.text_tool.text)
                .to_string();
            if text.trim().is_empty() {
                return CommandExecOutcome::Completed;
            }
            let origin_x = params
                .get("origin_x")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.origin_x);
            let origin_y = params
                .get("origin_y")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.origin_y);
            let font_family = params
                .get("font_family")
                .and_then(Value::as_str)
                .unwrap_or(&core.text_tool.font_family)
                .to_string();
            let font_size = params
                .get("font_size")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.font_size);
            let line_height = params
                .get("line_height")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.line_height);
            let letter_spacing = params
                .get("letter_spacing")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.letter_spacing);
            let align = params
                .get("align")
                .and_then(Value::as_str)
                .map(parse_text_align)
                .unwrap_or_else(|| core.text_tool.align.clone());
            let orientation = params
                .get("orientation")
                .and_then(Value::as_str)
                .map(parse_text_orientation)
                .unwrap_or_else(|| core.text_tool.orientation.clone());
            let antialias = params
                .get("antialias")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.antialias);
            let stroke_enabled = params
                .get("stroke_enabled")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.stroke_enabled);
            let stroke_width = params
                .get("stroke_width")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.stroke_width);
            let stroke_color_argb = params
                .get("stroke_color_argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .unwrap_or(core.text_tool.stroke_color_argb as u32);
            let color_argb = params
                .get("color_argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .unwrap_or(core.prefs.primary_color);
            let bold = params
                .get("bold")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.bold);
            let italic = params
                .get("italic")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.italic);
            let underline = params
                .get("underline")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.underline);
            let strikethrough = params
                .get("strikethrough")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.strikethrough);
            let rotation_deg = params
                .get("rotation_deg")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.rotation_deg);
            let box_width = params.get("box_width").and_then(Value::as_f64);
            let box_height = params.get("box_height").and_then(Value::as_f64);

            let td = RinTextData {
                text: text.clone(),
                origin_x: origin_x as f32,
                origin_y: origin_y as f32,
                font_size: font_size as f32,
                line_height: line_height as f32,
                letter_spacing: letter_spacing as f32,
                font_family,
                color: color_argb,
                align: text_align_to_rin(align),
                orientation: text_orientation_to_rin(orientation),
                antialias,
                stroke_enabled,
                stroke_width: stroke_width as f32,
                stroke_color: stroke_color_argb,
                bold,
                italic,
                underline,
                strikethrough,
                rotation_deg: rotation_deg as f32,
                max_width: box_width.map(|v| v as f32),
                box_height: box_height.map(|v| v as f32),
            };

            let active_idx = core
                .active_doc_index
                .min(core.documents.len().saturating_sub(1));
            let title_preview: String = text.chars().take(12).collect();
            let layer_name = format!("文本: {title_preview}");
            let target_id = {
                let doc = &mut core.documents[active_idx];
                doc.push_undo(limit);
                let layer = LiveLayer::blank(layer_name, doc.width, doc.height);
                let id = layer.id.clone();
                let insert_at = doc
                    .selected_layer_index()
                    .map(|i| (i + 1).min(doc.layers.len()))
                    .unwrap_or(doc.layers.len());
                doc.layers.insert(insert_at, layer);
                doc.selected_layer_id = id.clone();
                doc.invalidate_tier_cache();
                id
            };
            let text_engine = &mut core.text_engine;
            let doc = &mut core.documents[active_idx];
            match doc.render_text_into_layer(text_engine, &target_id, td) {
                Ok(()) => {
                    core.schedule_thumbnail_refresh();
                    CommandExecOutcome::Completed
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }

        // --- Export & Save ---
        "misarin.export_artwork" => {
            let output_path = params
                .get("output_path")
                .and_then(Value::as_str)
                .unwrap_or("");
            if output_path.trim().is_empty() {
                return CommandExecOutcome::Failed("导出路径为空".to_string());
            }
            let project = core.active_doc_mut().export_document_view();
            let eo = &core.export_options;
            let opts = ExportOptions {
                mode: match eo.mode {
                    ExportModeKind::Bitmap => ExportMode::Bitmap,
                    ExportModeKind::Vector => ExportMode::Vector,
                },
                width: (eo.width > 0).then_some(eo.width as u32),
                height: (eo.height > 0).then_some(eo.height as u32),
                scale: eo.scale.clamp(0.1, 8.0),
                bitmap_format: match eo.bitmap_format {
                    BitmapExportFormat::Png => BitmapFormat::Png,
                    BitmapExportFormat::Webp => BitmapFormat::Webp,
                },
                resample: match eo.resample {
                    ResampleMode::Nearest => ResampleFilter::Nearest,
                    ResampleMode::Bilinear => ResampleFilter::Bilinear,
                },
                webp_lossless: eo.webp_lossless,
                webp_quality: eo.webp_quality.clamp(1, 100) as u8,
                edge_softening_enabled: eo.edge_softening_enabled,
                edge_softening_level: eo.edge_softening_level.clamp(0, 9) as u32,
                vector_max_colors: eo.vector_max_colors.clamp(2, 16) as usize,
                vector_simplify_epsilon: eo.vector_simplify_epsilon.clamp(0.5, 4.0),
            };
            let ext = match opts.mode {
                ExportMode::Vector => "svg",
                ExportMode::Bitmap => match opts.bitmap_format {
                    BitmapFormat::Png => "png",
                    BitmapFormat::Webp => "webp",
                },
            };
            let bytes = match export_document(&project, &opts) {
                Ok(b) => b,
                Err(e) => return CommandExecOutcome::Failed(e.to_string()),
            };
            let normalized = file_io::normalize_download_ext(output_path, ext);
            match file_io::write_bytes(&normalized, &bytes) {
                Ok(_) => CommandExecOutcome::Completed,
                Err(e) => CommandExecOutcome::Failed(e.message),
            }
        }
        "misarin.export_psd" => {
            let output_path = params
                .get("output_path")
                .and_then(Value::as_str)
                .unwrap_or("");
            if output_path.trim().is_empty() {
                return CommandExecOutcome::Failed("PSD 导出路径为空".to_string());
            }
            let project = core.active_doc_mut().export_document_view();
            let bytes = match export_psd_bytes(&project) {
                Ok(b) => b,
                Err(e) => return CommandExecOutcome::Failed(e.to_string()),
            };
            let normalized = file_io::normalize_download_ext(output_path, "psd");
            match file_io::write_bytes(&normalized, &bytes) {
                Ok(_) => CommandExecOutcome::Completed,
                Err(e) => CommandExecOutcome::Failed(e.message),
            }
        }
        "misarin.save_project" => match save_batch_current_doc(core, None) {
            Ok(()) => CommandExecOutcome::Completed,
            Err(e) => CommandExecOutcome::Failed(e),
        },

        // --- Non-blocking fallback through `bern::script::host::dispatch_cli` ---
        other => dispatch_cli_nonblocking(other, params),
    }
}

fn dispatch_cli_nonblocking(target: &str, params: &Value) -> CommandExecOutcome {
    let map = params.as_object().cloned().unwrap_or_default();
    let input = bern::script::CliInput::Command {
        target: target.to_string(),
        params: map,
        session: None,
    };
    let policy = Arc::new(bern::script::CliPolicy::allow_all().with_timeout_ms(30_000));
    let slot: Arc<Mutex<Option<std::result::Result<Value, bern::script::CliError>>>> =
        Arc::new(Mutex::new(None));
    let slot_cb = Arc::clone(&slot);
    let waker = bern::wake::waker();

    bern::script::host::dispatch_cli(
        input,
        policy,
        Box::new(move |res| {
            *slot_cb.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(res);
            if let Some(ref w) = waker {
                w.wake();
            }
            native_bridge::wake_ui();
        }),
    );

    // If the CLI host answered synchronously (e.g., unavailable in headless unit tests), settle now.
    let immediate = slot
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .take();
    match immediate {
        Some(Ok(_)) => CommandExecOutcome::Completed,
        Some(Err(err)) => CommandExecOutcome::Failed(format!("命令 {target} 执行失败: {err}")),
        None => CommandExecOutcome::PendingCli(PendingCliDispatch {
            target: target.to_string(),
            result: slot,
        }),
    }
}

// =============================================================================
// Lightweight Inline Sharpen / Noise (for imported Photoshop .atn steps)
// =============================================================================

fn apply_inline_sharpen(core: &mut CoreState, amount_pct: f64, limit: usize) -> Result<(), String> {
    let doc = core.active_doc_mut();
    let Some(idx) = doc.selected_layer_index() else {
        return Err("没有选中的图层".to_string());
    };
    if doc.layers[idx].locked {
        return Err("图层已锁定".to_string());
    }
    let w = doc.width as usize;
    let h = doc.height as usize;
    if w == 0 || h == 0 {
        return Ok(());
    }
    doc.push_undo(limit);
    let src = (*doc.layers[idx].pixels).clone();
    let mask = doc.selection_mask.clone();
    let strength = (amount_pct / 100.0).clamp(0.0, 5.0) as f32;
    let dst = doc.layers[idx].pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let coverage = mask
                .as_deref()
                .map_or(255, |m| m.get(i).copied().unwrap_or(0));
            if coverage == 0 {
                continue;
            }
            let c = src[i];
            let a = c & 0xFF00_0000;
            if a == 0 {
                continue;
            }
            let mut sum_r = 0.0f32;
            let mut sum_g = 0.0f32;
            let mut sum_b = 0.0f32;
            let mut count = 0.0f32;
            for dy in -1i32..=1 {
                let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                for dx in -1i32..=1 {
                    let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let px = src[ny * w + nx];
                    sum_r += ((px >> 16) & 0xff) as f32;
                    sum_g += ((px >> 8) & 0xff) as f32;
                    sum_b += (px & 0xff) as f32;
                    count += 1.0;
                }
            }
            let cr = ((c >> 16) & 0xff) as f32;
            let cg = ((c >> 8) & 0xff) as f32;
            let cb = (c & 0xff) as f32;
            let nr = (cr + (cr - sum_r / count) * strength)
                .round()
                .clamp(0.0, 255.0) as u32;
            let ng = (cg + (cg - sum_g / count) * strength)
                .round()
                .clamp(0.0, 255.0) as u32;
            let nb = (cb + (cb - sum_b / count) * strength)
                .round()
                .clamp(0.0, 255.0) as u32;
            dst[i] = mix_selected_argb(c, a | (nr << 16) | (ng << 8) | nb, coverage);
        }
    }
    doc.layers[idx].thumb_dirty = true;
    doc.mark_changed(true);
    core.schedule_thumbnail_refresh();
    Ok(())
}

fn apply_inline_noise(
    core: &mut CoreState,
    amount_pct: f64,
    monochromatic: bool,
    limit: usize,
) -> Result<(), String> {
    let doc = core.active_doc_mut();
    let Some(idx) = doc.selected_layer_index() else {
        return Err("没有选中的图层".to_string());
    };
    if doc.layers[idx].locked {
        return Err("图层已锁定".to_string());
    }
    doc.push_undo(limit);
    let mask = doc.selection_mask.clone();
    let amp = (amount_pct.clamp(0.0, 400.0) / 100.0 * 128.0) as f32;
    let dst = doc.layers[idx].pixels_mut();
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_unit = || -> f32 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let v = (seed & 0xFFFF) as f32 / 32767.5 - 1.0;
        v
    };
    for (i, px) in dst.iter_mut().enumerate() {
        let coverage = mask
            .as_deref()
            .map_or(255, |m| m.get(i).copied().unwrap_or(0));
        if coverage == 0 {
            continue;
        }
        let a = *px & 0xFF00_0000;
        if a == 0 {
            continue;
        }
        let r = ((*px >> 16) & 0xff) as f32;
        let g = ((*px >> 8) & 0xff) as f32;
        let b = (*px & 0xff) as f32;
        let (dr, dg, db) = if monochromatic {
            let n = next_unit() * amp;
            (n, n, n)
        } else {
            (next_unit() * amp, next_unit() * amp, next_unit() * amp)
        };
        let nr = (r + dr).round().clamp(0.0, 255.0) as u32;
        let ng = (g + dg).round().clamp(0.0, 255.0) as u32;
        let nb = (b + db).round().clamp(0.0, 255.0) as u32;
        *px = mix_selected_argb(*px, a | (nr << 16) | (ng << 8) | nb, coverage);
    }
    doc.layers[idx].thumb_dirty = true;
    doc.mark_changed(true);
    core.schedule_thumbnail_refresh();
    Ok(())
}

// =============================================================================
// CoreState Helper Methods for Atomic Direct Execution & Stroke Replay
// =============================================================================

impl CoreState {
    /// Apply a filter synchronously at 100% full resolution with a single clean Undo entry.
    pub fn apply_filter_direct_sync(
        &mut self,
        kind: FilterKind,
        p1: f64,
        p2: f64,
        p3: f64,
        int_param: i64,
    ) -> Result<(), String> {
        self.invalidate_filter_jobs();
        if kind == FilterKind::Invert {
            let limit = self.prefs.history_limit as usize;
            self.active_doc_mut().begin_filter(FilterKind::Invert)?;
            if self.active_doc_mut().commit_filter(limit) {
                self.schedule_thumbnail_refresh();
            }
            return Ok(());
        }
        let mut session = self.active_doc_mut().begin_filter_session(kind)?;
        apply_scalar_filter_params(&mut session, p1, p2, p3, int_param);
        if let Some(backup) = self.active_doc_mut().filter_backup.as_mut() {
            backup.session = session;
            backup.preview_is_full_res = false;
        }
        self.commit_active_filter();
        Ok(())
    }

    /// Interactive previews temporarily own both the layer and the
    /// selection. A separate edit must never record this transient mask.
    pub(crate) fn require_committed_selection(&self) -> Result<(), CommandError> {
        if self.active_doc().free_transform.is_some() {
            Err(CommandError::new(
                "transform_active",
                "请先确认或取消当前的自由变换",
            ))
        } else if self.active_doc().layer_adjust_preview.is_some() {
            Err(CommandError::new("move_active", "请先结束当前的移动"))
        } else {
            Ok(())
        }
    }

    /// Apply a free transform synchronously with a single clean Undo entry.
    pub fn apply_free_transform_direct_sync(
        &mut self,
        translate_x: f64,
        translate_y: f64,
        scale_x: f64,
        scale_y: f64,
        rotation_deg: f64,
    ) -> Result<(), String> {
        let limit = self.prefs.history_limit as usize;
        self.active_doc_mut().begin_free_transform()?;
        if let Err(e) = self.active_doc_mut().update_free_transform(
            translate_x,
            translate_y,
            scale_x,
            scale_y,
            rotation_deg,
        ) {
            self.active_doc_mut().cancel_free_transform();
            return Err(e);
        }
        if self.active_doc_mut().apply_free_transform(limit) {
            self.schedule_thumbnail_refresh();
        }
        Ok(())
    }

    /// Sample pixel color at `(x, y)` into primary color (or eraser mode if transparent),
    /// honoring the `eyedropper_ignore_layer_effects` preference.
    pub fn sample_eyedropper_at_coords(&mut self, x: i32, y: i32) -> bool {
        let doc = self.active_doc();
        if x < 0 || y < 0 || x >= doc.width as i32 || y >= doc.height as i32 {
            return false;
        }
        let argb = doc.sample_eyedropper_argb(x, y, self.prefs.eyedropper_ignore_layer_effects);
        let alpha = (argb >> 24) & 0xff;
        if alpha == 0 {
            self.prefs.brush_tools_eraser_mode = true;
            self.status_notice = "已吸取透明像素，切换为透明擦除模式".to_string();
            self.save_preferences_best_effort();
            return true;
        }
        self.prefs.brush_tools_eraser_mode = false;
        self.set_primary_color(0xFF00_0000 | (argb & 0x00FF_FFFF));
        true
    }

    /// Replay a recorded pointer stroke without polluting user tool/color/brush settings
    /// and producing exactly 1 Undo entry.
    pub fn replay_brush_stroke(
        &mut self,
        tool: CanvasTool,
        points: &[RecordedStrokePoint],
        color_argb: Option<u32>,
        brush_size: f64,
        opacity: f64,
        erase: bool,
    ) -> Result<(), String> {
        self.replay_brush_stroke_with_meta(
            tool,
            points,
            color_argb,
            brush_size,
            opacity,
            erase,
            &StrokeRecordMeta::default(),
        )
    }

    /// Replay a recorded pointer stroke with full brush/tool fidelity metadata.
    #[allow(clippy::too_many_arguments)]
    pub fn replay_brush_stroke_with_meta(
        &mut self,
        tool: CanvasTool,
        points: &[RecordedStrokePoint],
        color_argb: Option<u32>,
        brush_size: f64,
        opacity: f64,
        erase: bool,
        meta: &StrokeRecordMeta,
    ) -> Result<(), String> {
        if points.is_empty() {
            return Ok(());
        }
        // Snapshot user tool state.
        let prev_tool = self.active_tool.clone();
        let prev_color = self.prefs.primary_color;
        let prev_pen_size = self.prefs.pen_stroke_width;
        let prev_eraser_size = self.prefs.eraser_stroke_width;
        let prev_spray_size = self.prefs.spray_stroke_width;
        let prev_spray_texture = self.prefs.spray_texture;
        let prev_scatter_size = self.prefs.scatter_stroke_width;
        let prev_scatter_texture = self.prefs.scatter_texture;
        let prev_smudge_size = self.prefs.smudge_stroke_width;
        let prev_grab_size = self.prefs.grab_stroke_width;
        let prev_liquify_size = self.prefs.liquify_stroke_width;
        let prev_selection_pen_size = self.selection_pen_size;
        let prev_selection_pen_mode = self.selection_pen_mode.clone();
        let prev_selection_pressure = self.prefs.selection_pen_pressure_enabled;
        let prev_global_erase = self.prefs.brush_tools_eraser_mode;
        let prev_stylus_pressure = self.prefs.stylus_pressure_enabled;
        let prev_sim_pressure = self.prefs.simulate_pen_pressure;
        let prev_stab = self.prefs.stroke_stabilizer_strength;
        let prev_spray_mode = self.prefs.spray_mode;
        let prev_smudge_strength = self.prefs.smudge_strength;
        let prev_smudge_softness = self.prefs.smudge_softness;
        let prev_liquify_strength = self.prefs.liquify_strength;
        let prev_liquify_softness = self.prefs.liquify_softness;
        let prev_liquify_mix = self.prefs.liquify_mix;
        let prev_liquify_options = self.prefs.liquify_options;
        let prev_brush_id = self.brush_library.selected_id().to_string();
        let prev_aa = self.prefs.pen_antialias_level;
        let prev_replaying = self.actions.is_replaying;

        let replay_tool = if tool == CanvasTool::Spray
            && meta
                .spray_mode
                .as_deref()
                .is_some_and(|m| m.eq_ignore_ascii_case("splatter"))
        {
            CanvasTool::Scatter
        } else {
            tool.clone()
        };
        self.actions.is_replaying = true;
        self.active_tool = replay_tool.clone();
        self.prefs.brush_tools_eraser_mode = if tool == CanvasTool::SelectionPen {
            false
        } else {
            erase
        };
        self.prefs.stroke_stabilizer_strength =
            meta.stabilizer_strength.unwrap_or(0.0).clamp(0.0, 1.0);
        self.prefs.stylus_pressure_enabled = true;
        self.prefs.simulate_pen_pressure = false;

        let switched_brush = meta
            .brush_id
            .as_deref()
            .is_some_and(|bid| self.brush_library.select_preset_transient(bid));
        if switched_brush {
            let preset = self.active_brush_preset();
            self.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
        }
        if let Some(mode_str) = meta.spray_mode.as_deref() {
            match mode_str.trim().to_ascii_lowercase().as_str() {
                "smudge" => {
                    self.prefs.spray_mode = PrefSprayMode::Smudge;
                    self.prefs.spray_texture =
                        misa_rin_formats::preferences::SprayTexturePreference::Solid;
                }
                "screentone" => {
                    self.prefs.spray_mode = PrefSprayMode::Smudge;
                    self.prefs.spray_texture =
                        misa_rin_formats::preferences::SprayTexturePreference::Screentone;
                }
                "scatter_leaf" => {
                    self.prefs.scatter_texture =
                        misa_rin_formats::preferences::ScatterTexturePreference::Leaf;
                }
                "scatter_circle" => {
                    self.prefs.scatter_texture =
                        misa_rin_formats::preferences::ScatterTexturePreference::Circle;
                }
                _ => {
                    self.prefs.spray_mode = PrefSprayMode::Splatter;
                }
            }
        }
        if let Some(s) = meta.smudge_strength {
            self.prefs.smudge_strength = s.clamp(0.0, 1.0);
        }
        if let Some(s) = meta.smudge_softness {
            self.prefs.smudge_softness = s.clamp(0.0, 1.0);
        }
        if let Some(s) = meta.liquify_strength {
            self.prefs.liquify_strength = s.clamp(0.0, 1.0);
        }
        if let Some(s) = meta.liquify_softness {
            self.prefs.liquify_softness = s.clamp(0.0, 1.0);
        }
        self.prefs.liquify_options = meta.liquify_options.unwrap_or_default();
        if let Some(m) = meta.liquify_mix {
            self.prefs.liquify_mix = m.clamp(0.0, 1.0);
        }

        let base_color = color_argb.unwrap_or(prev_color);
        let alpha_u32 = if opacity < 0.999 {
            (opacity.clamp(0.0, 1.0) * 255.0).round() as u32
        } else {
            let existing_a = (base_color >> 24) & 0xff;
            if existing_a == 0 { 0xff } else { existing_a }
        };
        self.prefs.primary_color = (alpha_u32 << 24) | (base_color & 0x00FF_FFFF);

        match replay_tool {
            CanvasTool::Eraser | CanvasTool::IntersectEraser => {
                self.prefs.eraser_stroke_width = round_stroke_width(brush_size);
            }
            CanvasTool::Spray => {
                self.prefs.spray_stroke_width = round_stroke_width(brush_size);
            }
            CanvasTool::Scatter => {
                self.prefs.scatter_stroke_width = round_stroke_width(brush_size);
            }
            CanvasTool::Smudge => {
                self.prefs.smudge_stroke_width = round_stroke_width_clamped(brush_size, 8.0, 500.0);
            }
            CanvasTool::Grab => {
                self.prefs.grab_stroke_width = round_stroke_width_clamped(brush_size, 8.0, 500.0);
            }
            CanvasTool::Liquify => {
                self.prefs.liquify_stroke_width =
                    round_stroke_width_clamped(brush_size, 8.0, 500.0);
            }
            CanvasTool::SelectionPen => {
                self.selection_pen_size = round_stroke_width(brush_size);
                // Recorded samples already reflect the recording-time pressure toggle.
                self.prefs.selection_pen_pressure_enabled = true;
                self.selection_pen_mode = if erase {
                    SelectionPenMode::Erase
                } else {
                    SelectionPenMode::Add
                };
            }
            _ => {
                self.prefs.pen_stroke_width = round_stroke_width(brush_size);
            }
        }

        let has_pressure = points.iter().any(|p| (p.pressure - 1.0).abs() > 1e-3);
        let device = if has_pressure {
            DEVICE_STYLUS
        } else {
            DEVICE_MOUSE
        };
        let is_splatter_spray = replay_tool == CanvasTool::Scatter;

        let mut ts = 0.0_f64;
        let first = points[0];
        // A recorded stroke carries the actual flow used when drawn. Keep both
        // the user's optional-feature switch and their saved strength untouched.
        let previous = self.actions.replay_smoothing.replace((
            meta.streamline_strength.unwrap_or(0.0) > 0.0,
            meta.stabilizer_curve.unwrap_or(0),
        ));
        let _ = self.handle_pointer_event_detailed(
            POINTER_DOWN,
            first.x,
            first.y,
            first.pressure,
            first.tilt_x,
            first.tilt_y,
            device,
            0,
            ts,
        );
        self.actions.replay_smoothing = previous;
        // Match live stabilization at high report rates, including coalesced
        // timestamps. Untimed legacy strokes and other tools retain the 4 ms floor.
        let timed_brush = uses_timed_samples(&tool)
            && points[1..]
                .iter()
                .any(|p| p.dt_ms.is_finite() && p.dt_ms > 0.0);
        let min_dt = if timed_brush { 0.0 } else { 4.0 };
        for pt in points.iter().skip(1) {
            let step_dt = pt.dt_ms.max(min_dt);
            if is_splatter_spray {
                // Step stationary / slow spray intervals through `handle_spray_tick` (<= 32ms chunks)
                // so held-down splatter sprays faithfully reproduce particle buildup.
                let mut remaining = step_dt;
                while remaining > 32.0 {
                    ts += 32.0;
                    remaining -= 32.0;
                    let _ = self.handle_spray_tick(ts);
                }
                ts += remaining;
                let _ = self.handle_spray_tick(ts);
            } else {
                ts += step_dt;
            }
            let _ = self.handle_pointer_event_detailed(
                POINTER_MOVE,
                pt.x,
                pt.y,
                pt.pressure,
                pt.tilt_x,
                pt.tilt_y,
                device,
                0,
                ts,
            );
        }
        let last = points[points.len() - 1];
        ts += 4.0;
        let _ = self.handle_pointer_event_detailed(
            POINTER_UP,
            last.x,
            last.y,
            last.pressure,
            last.tilt_x,
            last.tilt_y,
            device,
            0,
            ts,
        );

        // Restore user tool state.
        if switched_brush {
            self.brush_library.select_preset_transient(&prev_brush_id);
        }
        self.prefs.pen_antialias_level = prev_aa;
        self.active_tool = prev_tool;
        self.prefs.primary_color = prev_color;
        self.prefs.pen_stroke_width = prev_pen_size;
        self.prefs.eraser_stroke_width = prev_eraser_size;
        self.prefs.spray_stroke_width = prev_spray_size;
        self.prefs.spray_texture = prev_spray_texture;
        self.prefs.scatter_stroke_width = prev_scatter_size;
        self.prefs.scatter_texture = prev_scatter_texture;
        self.prefs.smudge_stroke_width = prev_smudge_size;
        self.prefs.grab_stroke_width = prev_grab_size;
        self.prefs.liquify_stroke_width = prev_liquify_size;
        self.selection_pen_size = prev_selection_pen_size;
        self.selection_pen_mode = prev_selection_pen_mode;
        self.prefs.selection_pen_pressure_enabled = prev_selection_pressure;
        self.prefs.brush_tools_eraser_mode = prev_global_erase;
        self.prefs.stylus_pressure_enabled = prev_stylus_pressure;
        self.prefs.simulate_pen_pressure = prev_sim_pressure;
        self.prefs.stroke_stabilizer_strength = prev_stab;
        self.prefs.spray_mode = prev_spray_mode;
        self.prefs.smudge_strength = prev_smudge_strength;
        self.prefs.smudge_softness = prev_smudge_softness;
        self.prefs.liquify_strength = prev_liquify_strength;
        self.prefs.liquify_softness = prev_liquify_softness;
        self.prefs.liquify_mix = prev_liquify_mix;
        self.prefs.liquify_options = prev_liquify_options;
        self.actions.is_replaying = prev_replaying;
        Ok(())
    }

    /// Record a text-layer creation/commit step into the active recording action.
    pub fn record_text_layer_step(&mut self, td: &RinTextData) {
        if !self.actions.is_recording_active() {
            return;
        }
        let preview: String = td.text.chars().take(20).collect();
        self.actions.record_command(
            "misarin.create_or_update_text_layer",
            json!({
                "text": td.text,
                "origin_x": td.origin_x,
                "origin_y": td.origin_y,
                "font_family": td.font_family,
                "font_size": td.font_size,
                "line_height": td.line_height,
                "letter_spacing": td.letter_spacing,
                "align": format!("{:?}", td.align),
                "orientation": format!("{:?}", td.orientation),
                "antialias": td.antialias,
                "stroke_enabled": td.stroke_enabled,
                "stroke_width": td.stroke_width,
                "stroke_color_argb": td.stroke_color as i64,
                "color_argb": td.color as i64,
                "bold": td.bold,
                "italic": td.italic,
                "underline": td.underline,
                "strikethrough": td.strikethrough,
                "rotation_deg": td.rotation_deg,
                "box_width": td.max_width,
                "box_height": td.box_height,
            }),
            None,
            "创建文本图层",
            format!("文本 \"{preview}\""),
            vec![
                format!("内容: {}", td.text),
                format!("字号: {:.1} px", td.font_size),
                format!("位置: ({:.1}, {:.1})", td.origin_x, td.origin_y),
            ],
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::MisaRinEngine;
    use misa_rin_formats::export::encode_png_rgba;
    use misa_rin_protocol::misarin::{Commands, Engine};

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "misarin2_actions_test_{tag}_{}_{}",
            std::process::id(),
            next_action_uid("dir")
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn write_solid_png(path: &Path, w: u32, h: u32, rgba: [u8; 4]) {
        let mut buf = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            buf.extend_from_slice(&rgba);
        }
        let png = encode_png_rgba(&buf, w, h).expect("encode png");
        std::fs::write(path, png).expect("write png");
    }

    /// Build a minimal valid Photoshop v16 `.atn` binary containing an action with:
    /// 1. Duplicate Layer (`Dplc`)
    /// 2. Invert (`Invr`)
    /// 3. Set Layer Opacity 50% (`setd`)
    fn build_synthetic_atn_bytes() -> Vec<u8> {
        let mut buf = Vec::new();
        let push_u16 = |b: &mut Vec<u8>, v: u16| b.extend_from_slice(&v.to_be_bytes());
        let push_u32 = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_be_bytes());
        let push_i32 = |b: &mut Vec<u8>, v: i32| b.extend_from_slice(&v.to_be_bytes());
        let push_f64 = |b: &mut Vec<u8>, v: f64| b.extend_from_slice(&v.to_be_bytes());
        let push_unicode = |b: &mut Vec<u8>, s: &str| {
            let units: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
            push_u32(b, units.len() as u32);
            for u in units {
                push_u16(b, u);
            }
        };
        let push_len_ascii = |b: &mut Vec<u8>, s: &str| {
            push_u32(b, s.len() as u32);
            b.extend_from_slice(s.as_bytes());
        };
        let push_string_id = |b: &mut Vec<u8>, id: &str| {
            if id.len() == 4 {
                push_u32(b, 0);
                b.extend_from_slice(id.as_bytes());
            } else {
                push_u32(b, id.len() as u32);
                b.extend_from_slice(id.as_bytes());
            }
        };

        // Header: v16, set name "Synthetic PS Pack", expanded = true, 1 action
        push_u32(&mut buf, 16);
        push_unicode(&mut buf, "Synthetic PS Pack");
        buf.push(1);
        push_u32(&mut buf, 1);

        // Action 1: F2, shift=false, cmd=false, color=Green(4), name="PS Duplicate & Invert", 3 items
        push_u16(&mut buf, 2);
        buf.push(0);
        buf.push(0);
        push_u16(&mut buf, 4);
        push_unicode(&mut buf, "PS Duplicate & Invert");
        buf.push(1);
        push_u32(&mut buf, 3);

        // Item 1: Dplc (no descriptor)
        buf.extend_from_slice(&[0, 1, 0, 0]);
        buf.extend_from_slice(b"long");
        buf.extend_from_slice(b"Dplc");
        push_len_ascii(&mut buf, "Duplicate");
        push_i32(&mut buf, 0);

        // Item 2: Invr (no descriptor)
        buf.extend_from_slice(&[0, 1, 0, 0]);
        buf.extend_from_slice(b"long");
        buf.extend_from_slice(b"Invr");
        push_len_ascii(&mut buf, "Invert");
        push_i32(&mut buf, 0);

        // Item 3: setd Opct 50% on target layer
        buf.extend_from_slice(&[0, 1, 0, 0]);
        buf.extend_from_slice(b"long");
        buf.extend_from_slice(b"setd");
        push_len_ascii(&mut buf, "Set");
        push_i32(&mut buf, -1); // has descriptor
        push_unicode(&mut buf, "");
        push_string_id(&mut buf, "setd");
        push_u32(&mut buf, 2);
        // null -> obj [Enmr Lyr  Ordn Trgt]
        push_string_id(&mut buf, "null");
        buf.extend_from_slice(b"obj ");
        push_u32(&mut buf, 1);
        buf.extend_from_slice(b"Enmr");
        push_unicode(&mut buf, "");
        push_string_id(&mut buf, "Lyr ");
        push_string_id(&mut buf, "Ordn");
        push_string_id(&mut buf, "Trgt");
        // T    -> Objc Lyr  { Opct: UntF #Prc 50.0 }
        push_string_id(&mut buf, "T   ");
        buf.extend_from_slice(b"Objc");
        push_unicode(&mut buf, "Layer");
        push_string_id(&mut buf, "Lyr ");
        push_u32(&mut buf, 1);
        push_string_id(&mut buf, "Opct");
        buf.extend_from_slice(b"UntF");
        buf.extend_from_slice(b"#Prc");
        push_f64(&mut buf, 50.0);

        buf
    }

    #[test]
    fn crud_reordering_defaults_and_disk_persistence_roundtrip() {
        let dir = temp_test_dir("crud");
        let created_action_id: String;
        {
            let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
            assert_eq!(engine.state().actions.sets.len(), 1);
            assert_eq!(engine.state().actions.sets[0].actions.len(), 4);

            // Soft Glow has 1 modal_control=true out of 1 dialog step => modal_state == 2
            assert_eq!(engine.state().actions.sets[0].actions[0].modal_state, 2);

            engine.create_action_set("测试组".to_string()).unwrap();
            let set_id = engine.state().actions.selected_set_id.clone();
            assert_eq!(engine.state().actions.sets.len(), 2);

            engine
                .rename_action_set(set_id.clone(), "我的工作流".to_string())
                .unwrap();
            assert_eq!(engine.state().actions.sets[1].name, "我的工作流");

            engine
                .create_action(
                    set_id.clone(),
                    "一键处理".to_string(),
                    "Shift+F4".to_string(),
                    ActionLabelColor::Orange,
                    false,
                )
                .unwrap();
            created_action_id = engine.state().actions.selected_action_id.clone();
            assert_eq!(engine.state().actions.shortcut_slots.len(), 1);
            assert_eq!(
                engine.state().actions.shortcut_slots[0].shortcut,
                "Shift+F4"
            );

            engine
                .insert_action_menu_item("misarin.add_layer".to_string(), "新建图层".to_string())
                .unwrap();
            engine
                .insert_action_stop("检查一下".to_string(), true)
                .unwrap();
            engine
                .insert_action_script("测试脚本".to_string(), "return 1;".to_string())
                .unwrap();
            assert_eq!(engine.state().actions.sets[1].actions[0].steps.len(), 3);

            // Reorder step 2 -> 0
            engine
                .reorder_action_step(created_action_id.clone(), 2, 0)
                .unwrap();
            assert_eq!(
                engine.state().actions.sets[1].actions[0].steps[0].kind_tag,
                "script"
            );

            // Duplicate and delete step
            let step0_id = engine.state().actions.sets[1].actions[0].steps[0]
                .id
                .clone();
            engine
                .duplicate_action_step(created_action_id.clone(), step0_id.clone())
                .unwrap();
            assert_eq!(engine.state().actions.sets[1].actions[0].steps.len(), 4);
            engine
                .delete_action_step(created_action_id.clone(), step0_id)
                .unwrap();
            assert_eq!(engine.state().actions.sets[1].actions[0].steps.len(), 3);
        }

        // Reload from same user_data_dir and verify persistence!
        let reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert_eq!(reloaded.state().actions.sets.len(), 2);
        assert_eq!(reloaded.state().actions.sets[1].name, "我的工作流");
        assert_eq!(
            reloaded.state().actions.sets[1].actions[0].id,
            created_action_id
        );
        assert_eq!(reloaded.state().actions.sets[1].actions[0].steps.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recorder_captures_commands_relative_layers_track_b_and_brush_toggle() {
        let dir = temp_test_dir("recorder");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(64, 64).unwrap();
        let set_id = engine.state().actions.sets[0].id.clone();

        engine
            .create_action(
                set_id,
                "录制测试".to_string(),
                String::new(),
                ActionLabelColor::Red,
                true,
            )
            .unwrap();
        let action_id = engine.state().actions.selected_action_id.clone();
        assert_eq!(
            engine.state().actions.status,
            ActionExecutionStatus::Recording
        );

        // 1. Standard layer + Track B commands
        engine.add_layer().unwrap();
        let active_layer_id = engine.state().selected_layer_id.clone();
        engine.set_layer_opacity(active_layer_id, 0.5).unwrap();
        engine
            .set_primary_color_argb(0xFFFF_0000u32 as i64)
            .unwrap();
        engine
            .canvas_select_rect(4.0, 4.0, 24.0, 24.0, false, false)
            .unwrap();
        engine
            .canvas_bucket_fill(10, 10, 12, 0, 0, false, true, false)
            .unwrap();
        engine.canvas_magic_wand(10, 10, 12, false).unwrap();
        engine
            .canvas_draw_shape(
                ShapeVariant::Rectangle,
                true,
                2.0,
                2.0,
                16.0,
                16.0,
                2.0,
                false,
            )
            .unwrap();

        // 2. Default allow_tool_recording is true -> pointer stroke IS recorded immediately!
        assert!(engine.state().actions.allow_tool_recording);
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.handle_pointer_event(
                POINTER_DOWN,
                8.0,
                8.0,
                0.8,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100.0,
            );
            g.handle_pointer_event(
                POINTER_MOVE,
                30.0,
                30.0,
                0.9,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                120.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                40.0,
                40.0,
                0.5,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                140.0,
            );
        }
        let steps_after_default_brush = {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            g.actions.find_action(&action_id).unwrap().steps.len()
        };
        assert_eq!(steps_after_default_brush, 8);

        // 3. Explicitly disabling allow_tool_recording suppresses further brush strokes.
        engine.set_allow_tool_recording(false).unwrap();
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.handle_pointer_event(
                POINTER_DOWN,
                5.0,
                5.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                200.0,
            );
            g.handle_pointer_event(
                POINTER_MOVE,
                20.0,
                20.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                216.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                25.0,
                25.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                232.0,
            );
        }
        engine.stop_action_recording().unwrap();
        assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);

        {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            let act = g.actions.find_action(&action_id).unwrap();
            assert_eq!(act.steps.len(), 8);
            // Verify relative layer target on set_layer_opacity is Active
            match &act.steps[1].kind {
                ActionStepKind::Command {
                    target,
                    layer_target,
                    ..
                } => {
                    assert_eq!(target, "misarin.set_layer_opacity");
                    assert_eq!(*layer_target, Some(LayerTargetRef::Active));
                }
                other => panic!("unexpected step[1]: {other:?}"),
            }
            assert!(matches!(
                act.steps[7].kind,
                ActionStepKind::BrushStroke { .. }
            ));
        }

        // Replay recorded action on a fresh blank canvas!
        engine.new_canvas(64, 64).unwrap();
        let base_layers = engine.state().layers.len();
        engine.play_action(action_id).unwrap();
        assert_eq!(engine.state().layers.len(), base_layers + 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn playback_preserves_one_undo_per_step() {
        let dir = temp_test_dir("undo_per_step");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(32, 32).unwrap();
        let initial_undo = engine.state().undo_count;

        // Play built-in B&W Contrast (2 steps: BlackWhite + BrightnessContrast)
        engine
            .play_action("builtin_bw_contrast".to_string())
            .unwrap();
        assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
        assert_eq!(engine.state().undo_count, initial_undo + 2);

        // Undo 1st time -> 1 undo remaining
        engine.undo().unwrap();
        assert_eq!(engine.state().undo_count, initial_undo + 1);
        // Undo 2nd time -> back to initial
        engine.undo().unwrap();
        assert_eq!(engine.state().undo_count, initial_undo);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn modal_control_pauses_and_resumes_or_cancels() {
        let dir = temp_test_dir("modal_control");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(32, 32).unwrap();

        let base_layers = engine.state().layers.len();

        // Builtin Soft Glow has step 2 (GaussianBlur) with modal_control=true.
        // Step 1: duplicate_layer -> Step 2: pauses in WaitingDialog(Filter(GaussianBlur))
        // Step 3: set blend mode Screen -> Step 4: set opacity 0.65
        engine.play_action("builtin_soft_glow".to_string()).unwrap();
        assert_eq!(
            engine.state().actions.status,
            ActionExecutionStatus::WaitingDialog
        );
        assert!(engine.state().filter_session.active);
        assert_eq!(engine.state().filter_session.kind, FilterKind::GaussianBlur);
        assert_eq!(engine.state().layers.len(), base_layers + 1);

        // Confirm filter -> automatically resumes step 3 (Screen) & step 4 (0.65)!
        engine.commit_filter().unwrap();
        assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
        assert!(!engine.state().filter_session.active);
        assert_eq!(engine.state().layers[0].blend_mode, BlendMode::Screen);
        assert!((engine.state().layers[0].opacity - 0.65).abs() < 1e-3);

        // Now test cancel path: play again, cancel filter -> aborts before Screen/0.65!
        engine.new_canvas(32, 32).unwrap();
        engine.play_action("builtin_soft_glow".to_string()).unwrap();
        assert_eq!(
            engine.state().actions.status,
            ActionExecutionStatus::WaitingDialog
        );
        engine.cancel_filter().unwrap();
        assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
        assert_eq!(engine.state().layers[0].blend_mode, BlendMode::Normal);
        assert!((engine.state().layers[0].opacity - 1.0).abs() < 1e-3);

        // Test Resize Image dialog modal prefill + close_dialog cancel
        engine
            .toggle_action_step_modal_control(
                "builtin_resize_1024".to_string(),
                "builtin_resize_1024_s1".to_string(),
            )
            .unwrap();
        engine
            .play_action("builtin_resize_1024".to_string())
            .unwrap();
        assert_eq!(
            engine.state().actions.status,
            ActionExecutionStatus::WaitingDialog
        );
        assert_eq!(engine.state().active_dialog, DialogKind::ImageSize);
        assert!(engine.state().actions.modal_prefill.active);
        assert_eq!(engine.state().actions.modal_prefill.width, 1024);
        engine.close_dialog().unwrap();
        assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
        assert!(!engine.state().actions.modal_prefill.active);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn insert_stop_pauses_then_continues_or_aborts() {
        let dir = temp_test_dir("stop_step");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(32, 32).unwrap();
        let set_id = engine.state().actions.sets[0].id.clone();

        engine
            .create_action(
                set_id,
                "停止测试".to_string(),
                String::new(),
                ActionLabelColor::Yellow,
                false,
            )
            .unwrap();
        let action_id = engine.state().actions.selected_action_id.clone();
        engine
            .insert_action_menu_item("misarin.add_layer".to_string(), "图层A".to_string())
            .unwrap();
        engine
            .insert_action_stop("请确认图层A".to_string(), true)
            .unwrap();
        engine
            .insert_action_menu_item("misarin.add_layer".to_string(), "图层B".to_string())
            .unwrap();

        let base_layers = engine.state().layers.len();

        // Play -> pauses after 1st add_layer
        engine.play_action(action_id.clone()).unwrap();
        assert_eq!(
            engine.state().actions.status,
            ActionExecutionStatus::WaitingStop
        );
        assert_eq!(engine.state().active_dialog, DialogKind::ActionStopPrompt);
        assert!(engine.state().actions.stop_prompt.active);
        assert_eq!(engine.state().actions.stop_prompt.message, "请确认图层A");
        assert_eq!(engine.state().layers.len(), base_layers + 1);

        // Continue -> runs 2nd add_layer
        engine.continue_action_after_stop().unwrap();
        assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
        assert_eq!(engine.state().active_dialog, DialogKind::None);
        assert_eq!(engine.state().layers.len(), base_layers + 2);

        // Play again and abort at stop -> adds only 1st layer, not 2nd
        engine.play_action(action_id).unwrap();
        assert_eq!(
            engine.state().actions.status,
            ActionExecutionStatus::WaitingStop
        );
        assert_eq!(engine.state().layers.len(), base_layers + 3);
        engine.abort_action_at_stop().unwrap();
        assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
        assert_eq!(engine.state().layers.len(), base_layers + 3);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mra_roundtrip_and_synthetic_atn_import_playback() {
        let dir = temp_test_dir("mra_atn");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(16, 16).unwrap();

        // 1. Export default set to .mra and re-import
        let mra_path = dir.join("default_export.mra");
        let set_id = engine.state().actions.sets[0].id.clone();
        engine
            .export_action_set(set_id, mra_path.to_string_lossy().into_owned())
            .unwrap();
        assert!(mra_path.is_file());
        engine
            .import_actions_file(mra_path.to_string_lossy().into_owned())
            .unwrap();
        assert_eq!(engine.state().actions.sets.len(), 2);

        // 2. Write synthetic Photoshop .atn and open via `open_file` (tests open_file_into_core hook!)
        let atn_path = dir.join("synthetic.atn");
        std::fs::write(&atn_path, build_synthetic_atn_bytes()).unwrap();
        let prev_open_rev = engine.state().actions.panel_open_revision;
        engine
            .open_file(atn_path.to_string_lossy().into_owned())
            .unwrap();
        assert_eq!(engine.state().actions.sets.len(), 3);
        assert!(engine.state().actions.panel_open_revision > prev_open_rev);
        let atn_set = &engine.state().actions.sets[2];
        assert_eq!(atn_set.name, "Synthetic PS Pack");
        assert_eq!(atn_set.actions.len(), 1);
        let atn_action_id = atn_set.actions[0].id.clone();

        // Play imported .atn action directly!
        let base_layers = engine.state().layers.len();
        engine.play_action(atn_action_id).unwrap();
        assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
        assert_eq!(engine.state().layers.len(), base_layers + 1);
        assert!((engine.state().layers[0].opacity - 0.5).abs() < 1e-3);

        // Also test StepByStep playback via wake()
        engine
            .set_action_playback_options(ActionPlaybackMode::StepByStep, 0.5)
            .unwrap();
        let before_step = engine.state().undo_count;
        engine
            .play_action("builtin_bw_contrast".to_string())
            .unwrap();
        // Executed step 1 only, paused for wake() before step 2
        assert_eq!(
            engine.state().actions.status,
            ActionExecutionStatus::Playing
        );
        assert_eq!(engine.state().undo_count, before_step + 1);
        engine.wake();
        assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
        assert_eq!(engine.state().undo_count, before_step + 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn batch_processor_folder_and_opened_files_modes() {
        let dir = temp_test_dir("batch");
        let src_dir = dir.join("input_imgs");
        let dst_dir = dir.join("output_imgs");
        std::fs::create_dir_all(&src_dir).unwrap();
        write_solid_png(&src_dir.join("red.png"), 16, 16, [255, 0, 0, 255]);
        write_solid_png(&src_dir.join("green.png"), 16, 16, [0, 255, 0, 255]);

        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        // 1. Folder -> Folder batch with builtin_invert
        engine
            .run_batch_action(
                "builtin_default_actions".to_string(),
                "builtin_invert".to_string(),
                BatchSourceKind::Folder,
                src_dir.to_string_lossy().into_owned(),
                false,
                BatchDestinationKind::Folder,
                dst_dir.to_string_lossy().into_owned(),
                BitmapExportFormat::Png,
                "inv_".to_string(),
                "_out".to_string(),
                true,
            )
            .unwrap();

        assert!(!engine.state().actions.batch.running);
        assert_eq!(engine.state().actions.batch.total_files, 2);
        assert_eq!(engine.state().actions.batch.processed_files, 2);
        assert_eq!(engine.state().actions.batch.failed_files, 0);
        assert!(dst_dir.join("inv_red_out.png").is_file());
        assert!(dst_dir.join("inv_green_out.png").is_file());
        // Temp tabs closed cleanly
        assert_eq!(engine.state().tabs.len(), 1);

        // Verify inverted pixel color in inv_red_out.png (red [255,0,0] -> cyan [0,255,255])
        let out_bytes = std::fs::read(dst_dir.join("inv_red_out.png")).unwrap();
        let decoded = misa_rin_formats::export::decode_bitmap_or_svg(&out_bytes, None).unwrap();
        assert_eq!(&decoded.rgba[0..4], &[0, 255, 255, 255]);

        // 2. OpenedFiles -> None batch
        engine.new_canvas(16, 16).unwrap();
        assert_eq!(engine.state().tabs.len(), 2);
        engine
            .run_batch_action(
                "builtin_default_actions".to_string(),
                "builtin_invert".to_string(),
                BatchSourceKind::OpenedFiles,
                String::new(),
                false,
                BatchDestinationKind::None,
                String::new(),
                BitmapExportFormat::Png,
                String::new(),
                String::new(),
                true,
            )
            .unwrap();
        assert!(!engine.state().actions.batch.running);
        assert_eq!(engine.state().actions.batch.total_files, 2);
        assert_eq!(engine.state().actions.batch.processed_files, 2);
        assert_eq!(engine.state().tabs.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fast_recorded_strokes_keep_the_live_stabilizer_timing() {
        let dir = temp_test_dir("fast_strokes");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        let shared = engine.shared_core();
        for (tool, strength, flow, untimed, moves) in [
            (CanvasTool::Pen, 0.0, 1.0, false, 80),
            (CanvasTool::Pen, 0.20, 0.0, false, 80),
            (CanvasTool::Pen, 0.53, 1.0, false, 80),
            (CanvasTool::Eraser, 0.04, 0.0, false, 80),
            (CanvasTool::Eraser, 0.52, 1.0, false, 80),
            (CanvasTool::Pen, 0.20, 0.0, true, 80),
            (CanvasTool::Pen, 0.52, 0.0, false, 640),
            (CanvasTool::Eraser, 0.20, 1.0, false, 640),
        ] {
            let blank = |engine: &mut MisaRinEngine| {
                engine.new_canvas(192, 80).unwrap();
                if tool == CanvasTool::Eraser {
                    engine
                        .fill_layer(engine.state().selected_layer_id.clone())
                        .unwrap();
                }
                let mut core = shared.lock().unwrap();
                core.active_doc_mut().view_zoom = 1.0;
                core.brush_library.select_preset("pen");
                core.active_tool = tool.clone();
                core.prefs.pen_stroke_width = 6.0;
                core.prefs.eraser_stroke_width = 6.0;
                core.prefs.stylus_pressure_enabled = true;
                core.prefs.simulate_pen_pressure = false;
            };
            let pixels = || {
                let core = shared.lock().unwrap();
                core.active_doc().selected_layer().unwrap().pixels.to_vec()
            };
            blank(&mut engine);
            let before = pixels();
            let set = engine.state().actions.sets[0].id.clone();
            engine
                .create_action(
                    set,
                    "fast ink".into(),
                    String::new(),
                    ActionLabelColor::None,
                    true,
                )
                .unwrap();
            let id = engine.state().actions.selected_action_id.clone();
            {
                let mut core = shared.lock().unwrap();
                core.prefs.stroke_stabilizer_strength = strength;
                core.prefs.streamline_strength = flow;
                let mut t = 100.0;
                for i in 0_u32..=moves + 1 {
                    let k = f64::from(i.min(moves));
                    let (x, y, pressure) = if moves == 640 {
                        // A dense, straight stroke still carries a pressure curve.
                        (16.0 + 0.25 * k, 40.0, 0.7 + 0.2 * (k * 0.03).sin())
                    } else {
                        let y = 40.0 + (3.0 * (k * std::f64::consts::TAU / 20.0).sin()).round();
                        (16.0 + 2.0 * k, y, 0.75)
                    };
                    let phase = match i {
                        0 => POINTER_DOWN,
                        _ if i > moves => POINTER_UP,
                        _ => POINTER_MOVE,
                    };
                    t += if untimed {
                        4.0
                    } else {
                        [1.0, 2.0, 0.0, 1.0][(i % 4) as usize]
                    };
                    core.handle_pointer_event(phase, x, y, pressure, 0.0, 0.0, DEVICE_STYLUS, 0, t);
                }
            }
            engine.stop_action_recording().unwrap();
            {
                let mut core = shared.lock().unwrap();
                core.actions = ActionsRuntime::load(&dir);
                let action = core.actions.find_action_mut(&id).unwrap();
                let ActionStepKind::BrushStroke {
                    points,
                    stabilizer_curve,
                    stabilizer_strength,
                    ..
                } = &mut action.steps[0].kind
                else {
                    panic!("missing recorded stroke");
                };
                assert_eq!(*stabilizer_strength, Some(strength));
                assert_eq!(
                    *stabilizer_curve,
                    Some(misa_rin_creative::StrokeStabilizer::CURVE_VERSION)
                );
                assert_eq!(points.len(), moves as usize + 1);
                if untimed {
                    // A legacy action can omit every dt_ms. Its historical cadence is 4 ms.
                    for point in points {
                        point.dt_ms = 0.0;
                    }
                }
            }
            let direct = pixels();
            assert!(direct != before);
            blank(&mut engine);
            engine.set_stabilizer_pct(17.0).unwrap();
            engine.set_streamline_pct(37.0).unwrap();
            engine.play_action(id.clone()).unwrap();
            assert!(engine.state().actions.last_error.is_empty());
            assert_eq!(engine.state().tools.stabilizer_pct, 17);
            let replay = pixels();
            assert!(
                direct == replay,
                "{tool:?} at {strength} / {flow} changed during replay"
            );

            if untimed {
                // Legacy actions without `stabilizer_curve` must still deserialize and replay cleanly.
                let set_curve = |revision| {
                    let mut core = shared.lock().unwrap();
                    let action = core.actions.find_action_mut(&id).unwrap();
                    let ActionStepKind::BrushStroke {
                        stabilizer_curve, ..
                    } = &mut action.steps[0].kind
                    else {
                        unreachable!()
                    };
                    *stabilizer_curve = revision;
                };
                set_curve(None);
                blank(&mut engine);
                engine.play_action(id.clone()).unwrap();
                assert!(engine.state().actions.last_error.is_empty());
                assert!(
                    pixels() == direct,
                    "unversioned stroke should replay cleanly with restored stabilizer"
                );
                set_curve(Some(misa_rin_creative::StrokeStabilizer::CURVE_VERSION));
            }

            blank(&mut engine);
            engine
                .set_optional_feature("streamline".into(), false)
                .unwrap();
            engine.play_action(id).unwrap();
            assert!(engine.state().actions.last_error.is_empty());
            assert!(
                direct == pixels(),
                "{tool:?} at {strength} / {flow} changed with flow hidden"
            );
            assert!(!engine.state().tools.streamline_enabled);
            assert_eq!(engine.state().tools.stabilizer_pct, 17);
            assert!(shared.lock().unwrap().actions.replay_smoothing.is_none());
            engine
                .set_optional_feature("streamline".into(), true)
                .unwrap();
            assert_eq!(engine.state().tools.streamline_pct, 37);
        }
        drop(shared);
        drop(engine);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn canvas_drawing_recording_and_replay_covers_all_tools_and_guards() {
        use crate::core_state::{MOD_ALT, MOD_SHIFT};

        let dir = temp_test_dir("canvas_draw_all_tools");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(96, 96).unwrap();

        // Default library MUST enable canvas tool recording out of the box.
        assert!(engine.state().actions.allow_tool_recording);

        // Set painting color BEFORE starting recording so the action contains no explicit
        // `set_primary_color_argb` step, allowing us to verify that BrushStroke replay
        // paints with the recorded color while restoring the user's current primary color.
        engine
            .set_primary_color_argb(0xFFFF_1122u32 as i64)
            .unwrap();

        let set_id = engine.state().actions.sets[0].id.clone();
        engine
            .create_action(
                set_id,
                "全工具画布作画测试".to_string(),
                String::new(),
                ActionLabelColor::Blue,
                true,
            )
            .unwrap();
        let action_id = engine.state().actions.selected_action_id.clone();

        // Add a transparent painting layer so pixel diffs are easy to verify.
        engine.add_layer().unwrap();

        // 1. Freehand Pen stroke with non-zero stabilizer + Shift straight line
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.active_tool = CanvasTool::Pen;
            g.prefs.pen_stroke_width = 6.0;
            g.prefs.stroke_stabilizer_strength = 0.4;
            g.prefs.streamline_strength = 0.2;
            g.handle_pointer_event(
                POINTER_DOWN,
                10.0,
                10.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                10.0,
            );
            g.handle_pointer_event(
                POINTER_MOVE,
                24.0,
                10.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                26.0,
            );
            g.handle_pointer_event(POINTER_UP, 30.0, 10.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 42.0);

            // Shift + click straight line from (30, 10) -> (30, 40)
            let (changed, should_wake_ui, _) = g.handle_pointer_event_detailed(
                POINTER_DOWN,
                30.0,
                40.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                MOD_SHIFT,
                60.0,
            );
            assert!(changed);
            assert!(
                should_wake_ui,
                "Shift-line recorded on POINTER_DOWN must wake UI immediately"
            );
            g.handle_pointer_event(
                POINTER_UP,
                30.0,
                40.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                MOD_SHIFT,
                76.0,
            );
        }

        // 2. CurvePen: 1st click anchor dot + 2nd drag-bend commit
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.active_tool = CanvasTool::CurvePen;
            g.handle_pointer_event(
                POINTER_DOWN,
                12.0,
                50.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                100.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                12.0,
                50.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                116.0,
            );
            g.handle_pointer_event(
                POINTER_DOWN,
                52.0,
                50.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                132.0,
            );
            g.handle_pointer_event(
                POINTER_MOVE,
                52.0,
                62.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                148.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                52.0,
                62.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                164.0,
            );
        }

        // 2b. PerspectivePen: 1st click anchor + 2nd click aligned horizontal line
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            let doc = g.active_doc_mut();
            doc.perspective.enabled = true;
            doc.perspective.visible = true;
            doc.perspective.mode = misa_rin_creative::PerspectiveGuideMode::OnePoint;
            g.active_tool = CanvasTool::PerspectivePen;
            g.handle_pointer_event(
                POINTER_DOWN,
                10.0,
                28.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                180.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                10.0,
                28.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                184.0,
            );
            let (changed, should_wake_ui, _) = g.handle_pointer_event_detailed(
                POINTER_DOWN,
                46.0,
                28.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                190.0,
            );
            assert!(changed);
            assert!(
                should_wake_ui,
                "PerspectivePen line recorded on POINTER_DOWN must wake UI immediately"
            );
            g.handle_pointer_event(
                POINTER_UP,
                46.0,
                28.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                194.0,
            );
            let doc = g.active_doc_mut();
            doc.perspective.enabled = false;
            doc.perspective.visible = false;
        }

        // 3. Scatter with stationary dwell ticks
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.active_tool = CanvasTool::Scatter;
            g.prefs.scatter_stroke_width = 16.0;
            g.handle_pointer_event(
                POINTER_DOWN,
                72.0,
                22.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                200.0,
            );
            let _ = g.handle_spray_tick(232.0);
            let _ = g.handle_spray_tick(264.0);
            let _ = g.handle_spray_tick(296.0);
            g.handle_pointer_event(
                POINTER_UP,
                72.0,
                22.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                312.0,
            );
        }

        // 4. LayerAdjust drag -> misarin.canvas_translate_layer
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.active_tool = CanvasTool::LayerAdjust;
            g.handle_pointer_event(
                POINTER_DOWN,
                20.0,
                20.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                400.0,
            );
            g.handle_pointer_event(
                POINTER_MOVE,
                24.0,
                22.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                416.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                24.0,
                22.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                432.0,
            );
        }

        // 5. SelectionPen add + Alt-erase strokes
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.active_tool = CanvasTool::SelectionPen;
            g.selection_pen_mode = SelectionPenMode::Add;
            g.selection_pen_size = 14.0;
            g.handle_pointer_event(
                POINTER_DOWN,
                60.0,
                70.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                500.0,
            );
            g.handle_pointer_event(
                POINTER_MOVE,
                76.0,
                70.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                516.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                76.0,
                70.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                532.0,
            );

            // Alt-drag erases part of the selection
            g.handle_pointer_event(
                POINTER_DOWN,
                76.0,
                70.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                MOD_ALT,
                550.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                76.0,
                70.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                MOD_ALT,
                566.0,
            );
        }

        // Clear selection before VectorPen drawing so VectorPen isn't clipped by selection
        engine.deselect().unwrap();

        // 6. VectorPen stroke & fill
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.active_tool = CanvasTool::VectorPen;
            g.handle_pointer_event(
                POINTER_DOWN,
                8.0,
                72.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                600.0,
            );
            g.handle_pointer_event(POINTER_UP, 8.0, 72.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 608.0);
            g.handle_pointer_event(
                POINTER_DOWN,
                28.0,
                72.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                616.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                28.0,
                72.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                624.0,
            );
            g.handle_pointer_event(
                POINTER_DOWN,
                18.0,
                88.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                632.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                18.0,
                88.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                640.0,
            );
        }
        engine.vector_pen_stroke_path().unwrap();
        engine.vector_pen_fill_path().unwrap();

        // 7. Guard: dragging with Pen while layer is locked must NOT record a BrushStroke!
        let step_count_before_locked = {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            g.actions.find_action(&action_id).unwrap().steps.len()
        };
        let cur_lid = engine.state().selected_layer_id.clone();
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            // Lock layer directly without recording a command so we isolate the stroke guard.
            let idx = g.active_doc().layer_index(&cur_lid).unwrap();
            g.active_doc_mut().layers[idx].locked = true;
            g.active_tool = CanvasTool::Pen;
            g.handle_pointer_event(
                POINTER_DOWN,
                40.0,
                40.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                700.0,
            );
            g.handle_pointer_event(
                POINTER_MOVE,
                50.0,
                50.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                716.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                50.0,
                50.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                732.0,
            );
            g.active_doc_mut().layers[idx].locked = false;
        }
        let step_count_after_locked = {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            g.actions.find_action(&action_id).unwrap().steps.len()
        };
        assert_eq!(
            step_count_after_locked, step_count_before_locked,
            "Locked-layer drag must not falsely record a BrushStroke"
        );

        engine.stop_action_recording().unwrap();

        // Inspect recorded step kinds and verify metadata fidelity
        {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            let act = g.actions.find_action(&action_id).unwrap();
            let brush_steps: Vec<_> = act
                .steps
                .iter()
                .filter(|s| matches!(s.kind, ActionStepKind::BrushStroke { .. }))
                .collect();
            // Pen freehand + Shift line + CurvePen dot + CurvePen curve + PerspectivePen + Spray + SelectionPen add + SelectionPen erase = 8
            assert_eq!(
                brush_steps.len(),
                8,
                "Expected 8 recorded BrushStroke steps, got {}: {:?}",
                brush_steps.len(),
                act.steps.iter().map(|s| &s.name).collect::<Vec<_>>()
            );
            // First Pen stroke preserved stabilizer & brush_id
            if let ActionStepKind::BrushStroke {
                brush_id,
                stabilizer_strength,
                streamline_strength,
                ..
            } = &brush_steps[0].kind
            {
                assert!(brush_id.is_some());
                assert_eq!(*stabilizer_strength, Some(0.4));
                assert_eq!(*streamline_strength, Some(0.2));
            }
            // Scatter dwell stroke preserved dt_ms > 40ms
            if let ActionStepKind::BrushStroke { tool, points, .. } = &brush_steps[5].kind {
                assert_eq!(tool, "Scatter");
                let total_dt: f64 = points.iter().map(|p| p.dt_ms).sum();
                assert!(total_dt >= 60.0, "Scatter dwell duration lost: {total_dt}");
            }
            // LayerAdjust + VectorPen commands present
            assert!(act.steps.iter().any(|s| matches!(
                &s.kind,
                ActionStepKind::Command { target, .. } if target == "misarin.canvas_translate_layer"
            )));
            assert!(act.steps.iter().any(|s| matches!(
                &s.kind,
                ActionStepKind::Command { target, .. } if target == "misarin.canvas_stroke_polyline"
            )));
            assert!(act.steps.iter().any(|s| matches!(
                &s.kind,
                ActionStepKind::Command { target, .. } if target == "misarin.canvas_fill_polygon"
            )));
        }

        // Replay the entire recorded action on a fresh blank canvas!
        engine.new_canvas(96, 96).unwrap();
        // Change current user settings first so we prove replay restores them cleanly.
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.active_tool = CanvasTool::Hand;
            g.prefs.primary_color = 0xFF00_FF00;
            g.prefs.stroke_stabilizer_strength = 0.0;
        }
        engine.play_action(action_id).unwrap();
        assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
        assert!(
            engine.state().actions.last_error.is_empty(),
            "Replay error: {}",
            engine.state().actions.last_error
        );

        // Verify pixels were actually painted onto the new layer and user settings restored
        {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            assert_eq!(g.active_tool, CanvasTool::Hand);
            assert_eq!(g.prefs.primary_color, 0xFF00_FF00);
            assert_eq!(g.prefs.stroke_stabilizer_strength, 0.0);
            let layer = g.active_doc().selected_layer().unwrap();
            let painted_pixels = layer.pixels.iter().filter(|&&px| (px >> 24) > 0).count();
            assert!(
                painted_pixels > 200,
                "Expected rich painted pixels after replay, got only {painted_pixels}"
            );
            let red_pixels = layer
                .pixels
                .iter()
                .filter(|&&px| {
                    (px >> 24) > 128 && ((px >> 16) & 0xff) > 200 && ((px >> 8) & 0xff) < 80
                })
                .count();
            assert!(
                red_pixels > 100,
                "Expected recorded red color pixels to be replayed despite green user color, got {red_pixels}"
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recording_defers_disk_writes_until_stop_or_drop() {
        let dir = temp_test_dir("deferred_recording_save");
        let action_id;
        {
            let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
            engine.new_canvas(64, 64).unwrap();
            let set_id = engine.state().actions.sets[0].id.clone();
            engine
                .create_action(
                    set_id,
                    "高频排线落盘测试".to_string(),
                    String::new(),
                    ActionLabelColor::Green,
                    true,
                )
                .unwrap();
            action_id = engine.state().actions.selected_action_id.clone();

            let writes_before = {
                let shared = engine.shared_core();
                let g = shared.lock().unwrap();
                g.actions.save_write_count.load(Ordering::Relaxed)
            };

            // Draw 15 strokes rapidly while recording -> MUST perform 0 disk writes mid-recording.
            {
                let shared = engine.shared_core();
                let mut g = shared.lock().unwrap();
                g.active_tool = CanvasTool::Pen;
                for i in 0..15 {
                    let y = 4.0 + (i as f64) * 3.0;
                    let t = (i as f64) * 50.0;
                    g.handle_pointer_event(POINTER_DOWN, 6.0, y, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, t);
                    g.handle_pointer_event(
                        POINTER_MOVE,
                        30.0,
                        y,
                        1.0,
                        0.0,
                        0.0,
                        DEVICE_MOUSE,
                        0,
                        t + 16.0,
                    );
                    g.handle_pointer_event(
                        POINTER_UP,
                        50.0,
                        y,
                        1.0,
                        0.0,
                        0.0,
                        DEVICE_MOUSE,
                        0,
                        t + 32.0,
                    );
                }
                assert_eq!(
                    g.actions.save_write_count.load(Ordering::Relaxed),
                    writes_before,
                    "Recording rapid strokes must not trigger synchronous disk writes per stroke"
                );
                assert_eq!(g.actions.find_action(&action_id).unwrap().steps.len(), 15);
            }

            // Stopping recording flushes exactly once.
            engine.stop_action_recording().unwrap();
            let writes_after_stop = {
                let shared = engine.shared_core();
                let g = shared.lock().unwrap();
                g.actions.save_write_count.load(Ordering::Relaxed)
            };
            assert_eq!(writes_after_stop, writes_before + 1);

            // Start recording one more stroke and drop WITHOUT calling stop_recording -> Drop must flush.
            engine.start_action_recording(action_id.clone()).unwrap();
            {
                let shared = engine.shared_core();
                let mut g = shared.lock().unwrap();
                g.handle_pointer_event(
                    POINTER_DOWN,
                    10.0,
                    58.0,
                    1.0,
                    0.0,
                    0.0,
                    DEVICE_MOUSE,
                    0,
                    900.0,
                );
                g.handle_pointer_event(
                    POINTER_UP,
                    40.0,
                    58.0,
                    1.0,
                    0.0,
                    0.0,
                    DEVICE_MOUSE,
                    0,
                    920.0,
                );
                assert_eq!(
                    g.actions.save_write_count.load(Ordering::Relaxed),
                    writes_after_stop
                );
            }
        }

        // Reload from disk and verify all 16 strokes persisted cleanly in compact JSON.
        let reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        let shared = reloaded.shared_core();
        let g = shared.lock().unwrap();
        let act = g.actions.find_action(&action_id).unwrap();
        assert_eq!(act.steps.len(), 16);
        let raw_file =
            std::fs::read_to_string(dir.join("actions").join("actions_library.json")).unwrap();
        assert!(
            !raw_file.contains("\"tilt_x\""),
            "Persisted brush strokes should use compact array encoding"
        );
        drop(g);
        drop(shared);
        drop(reloaded);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn large_ai_drawing_action_uses_tile_undo_and_slim_protocol_state() {
        use crate::document::HistoryEntry;

        let dir = temp_test_dir("large_ai_drawing_action_perf");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(512, 512).unwrap();
        engine.add_layer().unwrap();
        let set_id = engine.state().actions.sets[0].id.clone();

        // Clear undo stack so we inspect only entries produced by the AI action playback.
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.active_doc_mut().undo_stack.clear();
            g.active_doc_mut().redo_stack.clear();
        }

        // Build a 150-step AI-style drawing action mixing shape, polyline, brush stroke, and a script step.
        engine
            .create_action(
                set_id.clone(),
                "AI 大规模绘图回归".to_string(),
                String::new(),
                ActionLabelColor::Blue,
                false,
            )
            .unwrap();
        let action_id = engine.state().actions.selected_action_id.clone();

        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            let act = g.actions.find_action_mut(&action_id).unwrap();
            act.expanded = false;
            for i in 0..149usize {
                let x = 20.0 + ((i * 19) % 420) as f64;
                let y = 20.0 + ((i * 23) % 420) as f64;
                let step = match i % 3 {
                    0 => ActionStep {
                        id: format!("ai_step_{i}"),
                        name: format!("绘制图形 #{i}"),
                        summary: format!("rect ({x:.0},{y:.0})"),
                        detail_lines: vec![
                            format!("x1: {x:.0}"),
                            format!("y1: {y:.0}"),
                            "filled: true".to_string(),
                        ],
                        enabled: true,
                        modal_control: false,
                        has_dialog: false,
                        expanded: false,
                        kind: ActionStepKind::Command {
                            target: "misarin.canvas_draw_shape".to_string(),
                            params: json!({
                                "variant": if i % 2 == 0 { "rectangle" } else { "ellipse" },
                                "filled": true,
                                "x1": x,
                                "y1": y,
                                "x2": x + 28.0,
                                "y2": y + 22.0,
                                "stroke_width": 3.0,
                                "color_argb": 0xFF2B_74E4u32 as i64,
                            }),
                            layer_target: None,
                        },
                    },
                    1 => ActionStep {
                        id: format!("ai_step_{i}"),
                        name: format!("绘制折线 #{i}"),
                        summary: format!("polyline #{i}"),
                        detail_lines: vec!["points: 3".to_string()],
                        enabled: true,
                        modal_control: false,
                        has_dialog: false,
                        expanded: false,
                        kind: ActionStepKind::Command {
                            target: "misarin.canvas_stroke_polyline".to_string(),
                            params: json!({
                                "points_json": format!("[{{\"x\":{x},\"y\":{y}}},{{\"x\":{},\"y\":{}}},{{\"x\":{},\"y\":{}}}]", x + 15.0, y + 10.0, x + 32.0, y + 4.0),
                                "stroke_width": 4.0,
                                "color_argb": 0xFFE4_4D2Bu32 as i64,
                            }),
                            layer_target: None,
                        },
                    },
                    _ => ActionStep {
                        id: format!("ai_step_{i}"),
                        name: format!("画笔笔触 #{i}"),
                        summary: format!("stroke #{i}"),
                        detail_lines: vec!["tool: pen".to_string(), "points: 3".to_string()],
                        enabled: true,
                        modal_control: false,
                        has_dialog: false,
                        expanded: false,
                        kind: ActionStepKind::BrushStroke {
                            tool: "pen".to_string(),
                            color_argb: 0xFF1F_A971,
                            brush_size: 6.0,
                            opacity: 1.0,
                            hardness: 0.9,
                            erase: false,
                            brush_id: None,
                            stabilizer_strength: None,
                            stabilizer_curve: None,
                            streamline_strength: None,
                            spray_mode: None,
                            smudge_strength: None,
                            smudge_softness: None,
                            liquify_strength: None,
                            liquify_softness: None,
                            liquify_mix: None,
                            liquify_options: None,
                            points: vec![
                                RecordedStrokePoint {
                                    x,
                                    y,
                                    pressure: 0.8,
                                    tilt_x: 0.0,
                                    tilt_y: 0.0,
                                    dt_ms: 0.0,
                                },
                                RecordedStrokePoint {
                                    x: x + 16.0,
                                    y: y + 12.0,
                                    pressure: 0.9,
                                    tilt_x: 0.0,
                                    tilt_y: 0.0,
                                    dt_ms: 12.0,
                                },
                                RecordedStrokePoint {
                                    x: x + 30.0,
                                    y: y + 6.0,
                                    pressure: 0.6,
                                    tilt_x: 0.0,
                                    tilt_y: 0.0,
                                    dt_ms: 12.0,
                                },
                            ],
                        },
                    },
                };
                act.steps.push(step);
            }
            // Add one disabled script step carrying a large script body to verify script_code is not shipped in UI state.
            act.steps.push(ActionStep {
                id: "ai_step_script".to_string(),
                name: "大脚本文本测试".to_string(),
                summary: String::new(),
                detail_lines: vec!["line1".to_string(), "line2".to_string()],
                enabled: false,
                modal_control: false,
                has_dialog: false,
                expanded: false,
                kind: ActionStepKind::Script {
                    title: "大脚本".to_string(),
                    code: "/* huge payload */\n".repeat(500),
                },
            });
            g.actions.mutation_revision = g.actions.mutation_revision.wrapping_add(1);
        }

        // 1) Collapsed large action (> 32 steps) must omit `steps` from ActionsState while keeping `step_count`.
        {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            let proto = g.actions.build_protocol_state();
            let act_summary = proto
                .sets
                .iter()
                .flat_map(|s| s.actions.iter())
                .find(|a| a.id == action_id)
                .unwrap();
            assert_eq!(act_summary.step_count, 150);
            assert!(
                act_summary.steps.is_empty(),
                "Collapsed large action (>32 steps) should omit steps from FFI state"
            );
        }

        // 2) Expanded large action emits steps WITHOUT script_code and with deferred details.
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.actions.find_action_mut(&action_id).unwrap().expanded = true;
            let proto = g.actions.build_protocol_state();
            let act_summary = proto
                .sets
                .iter()
                .flat_map(|s| s.actions.iter())
                .find(|a| a.id == action_id)
                .unwrap();
            assert_eq!(act_summary.steps.len(), 150);
            let script_step = act_summary
                .steps
                .iter()
                .find(|s| s.id == "ai_step_script")
                .unwrap();
            assert!(
                script_step.script_code.is_empty(),
                "ActionStepSummary.script_code should not ship raw script bodies to UI"
            );
            assert_eq!(
                script_step.details, " ",
                "Collapsed step with empty summary + detail_lines should keep minimal placeholder"
            );
            let shape_step = &act_summary.steps[0];
            assert!(
                shape_step.details.is_empty(),
                "Collapsed step with non-empty summary should skip joining detail_lines"
            );

            // Expand step 0 and verify detail_lines are now projected.
            g.actions.find_action_mut(&action_id).unwrap().steps[0].expanded = true;
            let proto_expanded = g.actions.build_protocol_state();
            let shape_step_expanded = &proto_expanded
                .sets
                .iter()
                .flat_map(|s| s.actions.iter())
                .find(|a| a.id == action_id)
                .unwrap()
                .steps[0];
            assert!(shape_step_expanded.details.contains("filled: true"));

            // Restore collapsed state before playback.
            g.actions.find_action_mut(&action_id).unwrap().expanded = false;
            g.actions.mutation_revision = g.actions.mutation_revision.wrapping_add(1);
        }

        // 3) Play the 150-step AI drawing action and assert tile-based undo (0 Full snapshots).
        engine.play_action(action_id.clone()).unwrap();
        assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
        assert!(
            engine.state().actions.last_error.is_empty(),
            "Playback error: {}",
            engine.state().actions.last_error
        );

        let painted_after_play = {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            let doc = g.active_doc();
            assert!(
                !doc.undo_stack.is_empty(),
                "Drawing steps should record undo history"
            );
            let full_count = doc
                .undo_stack
                .iter()
                .filter(|e| matches!(e, HistoryEntry::Full(_)))
                .count();
            let tile_count = doc
                .undo_stack
                .iter()
                .filter(|e| matches!(e, HistoryEntry::PixelTiles(_)))
                .count();
            assert_eq!(
                full_count, 0,
                "Shape / polyline / brush action playback must use tile undo instead of full-layer snapshots"
            );
            assert_eq!(tile_count, doc.undo_stack.len());
            doc.selected_layer()
                .unwrap()
                .pixels
                .iter()
                .filter(|&&px| (px >> 24) > 0)
                .count()
        };
        assert!(
            painted_after_play > 5_000,
            "Expected substantial painted area from 149 drawing steps, got {painted_after_play}"
        );

        // 4) Undo several times and confirm pixels roll back accurately, then redo restores them.
        engine.undo().unwrap();
        engine.undo().unwrap();
        let painted_after_undo = {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            g.active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .iter()
                .filter(|&&px| (px >> 24) > 0)
                .count()
        };
        assert!(
            painted_after_undo < painted_after_play,
            "Tile undo must revert painted pixels ({painted_after_undo} < {painted_after_play})"
        );
        engine.redo().unwrap();
        engine.redo().unwrap();
        let painted_after_redo = {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            g.active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .iter()
                .filter(|&&px| (px >> 24) > 0)
                .count()
        };
        assert_eq!(painted_after_redo, painted_after_play);

        // 5) Verify build_protocol_state_reusing reuses ActionsState in O(1) when fingerprint matches.
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            let mut fonts_rev = 0u64;
            let mut actions_fp = 0u64;
            let mut state1 = g.build_protocol_state_reusing(None, &mut fonts_rev, &mut actions_fp);
            // Mutate sentinel inside state1.actions to prove state2 moved it rather than rebuilding.
            state1.actions.status_message = "__reused_sentinel__".to_string();
            let state2 =
                g.build_protocol_state_reusing(Some(&mut state1), &mut fonts_rev, &mut actions_fp);
            assert_eq!(state2.actions.status_message, "__reused_sentinel__");

            // After an actions mutation, fingerprint changes and state3 rebuilds cleanly.
            g.actions.status_message = "fresh".to_string();
            let mut state2_mut = state2;
            let state3 = g.build_protocol_state_reusing(
                Some(&mut state2_mut),
                &mut fonts_rev,
                &mut actions_fp,
            );
            assert_eq!(state3.actions.status_message, "fresh");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
