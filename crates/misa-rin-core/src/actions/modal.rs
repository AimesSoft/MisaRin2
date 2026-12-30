//! Modal Control dialog prefill, filter parameter extraction, and resize dimension resolution.

use misa_rin_formats::actions::LayerTargetRef;
use misa_rin_protocol::misarin::{
    BitmapExportFormat, CanvasAnchor, DialogKind, ExportModeKind, FilterKind, ResampleMode,
};
use serde_json::Value;

use crate::core_state::CoreState;

use super::codec::{
    apply_scalar_filter_params, filter_kind_display_name, parse_canvas_anchor, parse_filter_kind,
    parse_resample_mode, resolve_layer_id_for_playback,
};
use super::playback::StepOutcome;
use super::{PlaybackPhase, WaitingDialogTarget};

/// If `step.modal_control && step.has_dialog`, prefill and open the corresponding dialog/preview
/// bar, suspending playback in `PlaybackPhase::WaitingDialog`.
pub(super) fn try_enter_modal_dialog(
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

pub(super) fn extract_filter_params_from_json(
    kind: &FilterKind,
    params: &Value,
) -> (f64, f64, f64, i64) {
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

pub(super) fn resolve_image_resize_dims(cur_w: i64, cur_h: i64, params: &Value) -> (i64, i64) {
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

pub(super) fn resolve_canvas_resize_dims(cur_w: i64, cur_h: i64, params: &Value) -> (i64, i64) {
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
