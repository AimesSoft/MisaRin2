//! Stylus/Apple Pencil simulation parsers & commands, timelapse recording/export, and command palette execution.

use crate::core_state::{
    DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_STYLUS_ERASER, DEVICE_TOUCH, GESTURE_PENCIL_DOUBLE_TAP,
    GESTURE_PENCIL_SQUEEZE, GESTURE_PINCH_PAN_ROTATE, GESTURE_THREE_FINGER_TAP_REDO,
    GESTURE_TWO_FINGER_FLICK_RESET, GESTURE_TWO_FINGER_TAP_UNDO, PENCIL_ACTION_DEFAULT,
    PENCIL_ACTION_EYEDROPPER, PENCIL_ACTION_IGNORE, PENCIL_ACTION_SWITCH_ERASER,
    PENCIL_ACTION_SWITCH_PREVIOUS, PENCIL_ACTION_TOGGLE_COLOR_PANEL, PENCIL_ACTION_UNDO,
    PENCIL_INTERACTION_DOUBLE_TAP, PENCIL_INTERACTION_SQUEEZE, PENCIL_PHASE_BEGAN,
    PENCIL_PHASE_CANCELLED, PENCIL_PHASE_CHANGED, PENCIL_PHASE_ENDED, POINTER_CANCEL, POINTER_DOWN,
    POINTER_HOVER, POINTER_MOVE, POINTER_UP,
};
use bern::CommandError;
use misa_rin_protocol::misarin::{DialogKind, PencilAction};
use serde_json::Value;

use super::MisaRinEngine;

struct SimulatedStylusSample {
    x: f64,
    y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    altitude_deg: f64,
    azimuth_deg: f64,
    barrel_rotation_deg: f64,
    hover_z: f64,
    kind: Option<u32>,
    device: u32,
    modifiers: u32,
    dt_ms: Option<f64>,
    timestamp_ms: Option<f64>,
}

fn parse_stylus_pointer_kind(kind: &str) -> Result<u32, CommandError> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "down" | "pointer_down" | "began" => Ok(POINTER_DOWN),
        "move" | "pointer_move" | "moved" | "changed" => Ok(POINTER_MOVE),
        "up" | "pointer_up" | "ended" => Ok(POINTER_UP),
        "cancel" | "pointer_cancel" | "cancelled" | "canceled" => Ok(POINTER_CANCEL),
        "hover" | "pointer_hover" => Ok(POINTER_HOVER),
        other => Err(CommandError::invalid_params(format!(
            "无效的指针事件类型: {other}（支持 down/move/up/cancel/hover）"
        ))),
    }
}

fn parse_stylus_device_type(device: &str) -> Result<u32, CommandError> {
    match device.trim().to_ascii_lowercase().as_str() {
        "" | "stylus" | "pencil" | "apple_pencil" | "pen" => Ok(DEVICE_STYLUS),
        "mouse" => Ok(DEVICE_MOUSE),
        "touch" | "finger" => Ok(DEVICE_TOUCH),
        "stylus_eraser" | "eraser" | "pencil_eraser" => Ok(DEVICE_STYLUS_ERASER),
        other => Err(CommandError::invalid_params(format!(
            "无效的输入设备类型: {other}（支持 stylus/mouse/touch/stylus_eraser）"
        ))),
    }
}

fn parse_pencil_interaction(interaction: &str) -> Result<(u32, u32), CommandError> {
    match interaction.trim().to_ascii_lowercase().as_str() {
        "double_tap" | "doubletap" | "double_tap_ended" | "double_tap:ended" => {
            Ok((PENCIL_INTERACTION_DOUBLE_TAP, PENCIL_PHASE_ENDED))
        }
        "double_tap_began" | "double_tap:began" => {
            Ok((PENCIL_INTERACTION_DOUBLE_TAP, PENCIL_PHASE_BEGAN))
        }
        "double_tap_cancelled" | "double_tap_canceled" | "double_tap:cancelled" => {
            Ok((PENCIL_INTERACTION_DOUBLE_TAP, PENCIL_PHASE_CANCELLED))
        }
        "squeeze" | "squeeze_ended" | "squeeze_end" | "squeeze:ended" => {
            Ok((PENCIL_INTERACTION_SQUEEZE, PENCIL_PHASE_ENDED))
        }
        "squeeze_began" | "squeeze_begin" | "squeeze_start" | "squeeze:began" => {
            Ok((PENCIL_INTERACTION_SQUEEZE, PENCIL_PHASE_BEGAN))
        }
        "squeeze_changed" | "squeeze_change" | "squeeze:changed" => {
            Ok((PENCIL_INTERACTION_SQUEEZE, PENCIL_PHASE_CHANGED))
        }
        "squeeze_cancelled" | "squeeze_canceled" | "squeeze_cancel" | "squeeze:cancelled" => {
            Ok((PENCIL_INTERACTION_SQUEEZE, PENCIL_PHASE_CANCELLED))
        }
        other => Err(CommandError::invalid_params(format!(
            "无效的 Apple Pencil 交互类型: {other}（支持 double_tap/squeeze/squeeze_began/squeeze_changed/squeeze_ended/squeeze_cancelled）"
        ))),
    }
}

fn parse_pencil_preferred_action(action: &str) -> Result<u32, CommandError> {
    match action.trim().to_ascii_lowercase().as_str() {
        "" | "default" => Ok(PENCIL_ACTION_DEFAULT),
        "switch_eraser" | "eraser" => Ok(PENCIL_ACTION_SWITCH_ERASER),
        "switch_previous" | "previous" => Ok(PENCIL_ACTION_SWITCH_PREVIOUS),
        "toggle_color_panel"
        | "color_panel"
        | "show_color_palette"
        | "show_contextual_palette"
        | "show_ink_attributes" => Ok(PENCIL_ACTION_TOGGLE_COLOR_PANEL),
        "undo" => Ok(PENCIL_ACTION_UNDO),
        "eyedropper" => Ok(PENCIL_ACTION_EYEDROPPER),
        "ignore" | "none" => Ok(PENCIL_ACTION_IGNORE),
        other => Err(CommandError::invalid_params(format!(
            "无效的 Apple Pencil 动作: {other}"
        ))),
    }
}

fn parse_canvas_gesture_kind(gesture: &str) -> Result<u32, CommandError> {
    match gesture.trim().to_ascii_lowercase().as_str() {
        "pinch_pan_rotate" | "pinch" | "pan" | "rotate" | "transform" => {
            Ok(GESTURE_PINCH_PAN_ROTATE)
        }
        "two_finger_tap_undo" | "undo" => Ok(GESTURE_TWO_FINGER_TAP_UNDO),
        "three_finger_tap_redo" | "redo" => Ok(GESTURE_THREE_FINGER_TAP_REDO),
        "two_finger_flick_reset" | "reset_view" | "reset" => Ok(GESTURE_TWO_FINGER_FLICK_RESET),
        "pencil_double_tap" | "double_tap" => Ok(GESTURE_PENCIL_DOUBLE_TAP),
        "pencil_squeeze" | "squeeze" => Ok(GESTURE_PENCIL_SQUEEZE),
        other => Err(CommandError::invalid_params(format!(
            "无效的画布手势类型: {other}（支持 pinch_pan_rotate/two_finger_tap_undo/three_finger_tap_redo/two_finger_flick_reset）"
        ))),
    }
}

fn parse_stylus_stroke_samples(
    samples_json: &str,
    default_device: u32,
) -> Result<Vec<SimulatedStylusSample>, CommandError> {
    let parsed: Value = serde_json::from_str(samples_json)
        .map_err(|e| CommandError::invalid_params(format!("samples_json 解析失败: {e}")))?;
    let arr = parsed
        .as_array()
        .ok_or_else(|| CommandError::invalid_params("samples_json 必须是 JSON 数组"))?;
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        match item {
            Value::Array(tuple) => {
                if tuple.len() < 2 {
                    return Err(CommandError::invalid_params(format!(
                        "第 {idx} 个简写采样点至少需要 [x, y]"
                    )));
                }
                let x = tuple[0].as_f64().ok_or_else(|| {
                    CommandError::invalid_params(format!("第 {idx} 个采样点 x 必须是数字"))
                })?;
                let y = tuple[1].as_f64().ok_or_else(|| {
                    CommandError::invalid_params(format!("第 {idx} 个采样点 y 必须是数字"))
                })?;
                let pressure = tuple.get(2).and_then(Value::as_f64).unwrap_or(1.0);
                out.push(SimulatedStylusSample {
                    x,
                    y,
                    pressure,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    altitude_deg: -1.0,
                    azimuth_deg: -1.0,
                    barrel_rotation_deg: 0.0,
                    hover_z: 0.0,
                    kind: None,
                    device: default_device,
                    modifiers: 0,
                    dt_ms: None,
                    timestamp_ms: None,
                });
            }
            Value::Object(map) => {
                let x = map.get("x").and_then(Value::as_f64).ok_or_else(|| {
                    CommandError::invalid_params(format!("第 {idx} 个采样点缺少有效数字字段 x"))
                })?;
                let y = map.get("y").and_then(Value::as_f64).ok_or_else(|| {
                    CommandError::invalid_params(format!("第 {idx} 个采样点缺少有效数字字段 y"))
                })?;
                let kind = match map.get("kind").and_then(Value::as_str) {
                    Some(k) if !k.trim().is_empty() => Some(parse_stylus_pointer_kind(k)?),
                    _ => None,
                };
                let default_pressure =
                    if matches!(kind, Some(POINTER_HOVER | POINTER_UP | POINTER_CANCEL)) {
                        0.0
                    } else {
                        1.0
                    };
                let pressure = map
                    .get("pressure")
                    .and_then(Value::as_f64)
                    .unwrap_or(default_pressure);
                let tilt_x = map.get("tilt_x").and_then(Value::as_f64).unwrap_or(0.0);
                let tilt_y = map.get("tilt_y").and_then(Value::as_f64).unwrap_or(0.0);
                let altitude_deg = map
                    .get("altitude_deg")
                    .and_then(Value::as_f64)
                    .unwrap_or(-1.0);
                let azimuth_deg = map
                    .get("azimuth_deg")
                    .and_then(Value::as_f64)
                    .unwrap_or(-1.0);
                let barrel_rotation_deg = map
                    .get("barrel_rotation_deg")
                    .or_else(|| map.get("roll_deg"))
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let hover_z = map.get("hover_z").and_then(Value::as_f64).unwrap_or(0.0);
                let device = match map.get("device").and_then(Value::as_str) {
                    Some(d) if !d.trim().is_empty() => parse_stylus_device_type(d)?,
                    _ => default_device,
                };
                let modifiers = map
                    .get("modifiers")
                    .and_then(Value::as_i64)
                    .map(|m| m.max(0) as u32)
                    .unwrap_or(0);
                let dt_ms = map.get("dt_ms").and_then(Value::as_f64);
                let timestamp_ms = map.get("timestamp_ms").and_then(Value::as_f64);
                out.push(SimulatedStylusSample {
                    x,
                    y,
                    pressure,
                    tilt_x,
                    tilt_y,
                    altitude_deg,
                    azimuth_deg,
                    barrel_rotation_deg,
                    hover_z,
                    kind,
                    device,
                    modifiers,
                    dt_ms,
                    timestamp_ms,
                });
            }
            _ => {
                return Err(CommandError::invalid_params(format!(
                    "第 {idx} 个采样点必须是对象或 [x, y, pressure] 数组"
                )));
            }
        }
    }
    Ok(out)
}

/// Install an in-process `bern::script::CliDispatcher` backed directly by this engine's `CoreState`.
///
/// Used in headless integration tests where no full `bern::run` host is mounted; enforces each
/// plugin's `CliPolicy` allowlist and executes `misarin.*` commands off the Boa thread so locks
/// never deadlock.

impl MisaRinEngine {
    // =========================================================================
    // Apple Pencil / Stylus Live Simulation & Preferences
    // =========================================================================

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_stylus_pointer_event(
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
    ) -> Result<(), CommandError> {
        let kind_u32 = parse_stylus_pointer_kind(&kind)?;
        let device_u32 = parse_stylus_device_type(&device)?;
        let mods_u32 = modifiers.max(0) as u32;
        self.with_core_raw(true, |core| {
            let _ = core.handle_pointer_event_detailed_pencil(
                kind_u32,
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
                barrel_rotation_deg,
                hover_z,
                altitude_deg,
                azimuth_deg,
                device_u32,
                mods_u32,
                timestamp_ms,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_stylus_simulate_stroke(
        &mut self,
        samples_json: String,
        device: String,
        respect_palm_rejection: bool,
    ) -> Result<(), CommandError> {
        let default_device = parse_stylus_device_type(&device)?;
        let samples = parse_stylus_stroke_samples(&samples_json, default_device)?;
        if samples.is_empty() {
            return Ok(());
        }
        self.with_core_raw(true, |core| {
            let saved_touch = core.prefs.touch_drawing_enabled;
            if !respect_palm_rejection {
                core.prefs.touch_drawing_enabled = true;
            }
            let mut cur_ts = core.stylus_last_timestamp_ms.max(0.0);
            let len = samples.len();
            let mut saw_down = false;
            let mut saw_end = false;
            for (idx, s) in samples.iter().enumerate() {
                if let Some(ts) = s.timestamp_ms {
                    cur_ts = ts;
                } else if let Some(dt) = s.dt_ms {
                    cur_ts += dt.max(0.0);
                } else {
                    cur_ts += 8.0;
                }
                let kind = match s.kind {
                    Some(k) => k,
                    None => {
                        if !saw_down {
                            POINTER_DOWN
                        } else if idx + 1 == len && len >= 2 {
                            POINTER_UP
                        } else {
                            POINTER_MOVE
                        }
                    }
                };
                if kind == POINTER_DOWN {
                    saw_down = true;
                } else if matches!(kind, POINTER_UP | POINTER_CANCEL) {
                    saw_end = true;
                }
                let _ = core.handle_pointer_event_detailed_pencil(
                    kind,
                    s.x,
                    s.y,
                    s.pressure,
                    s.tilt_x,
                    s.tilt_y,
                    s.barrel_rotation_deg,
                    s.hover_z,
                    s.altitude_deg,
                    s.azimuth_deg,
                    s.device,
                    s.modifiers,
                    cur_ts,
                );
            }
            // If a single unspecified sample was passed, auto-close with a matching POINTER_UP.
            if saw_down && !saw_end && samples.last().is_some_and(|s| s.kind.is_none()) {
                let last = &samples[len - 1];
                let _ = core.handle_pointer_event_detailed_pencil(
                    POINTER_UP,
                    last.x,
                    last.y,
                    0.0,
                    last.tilt_x,
                    last.tilt_y,
                    last.barrel_rotation_deg,
                    0.0,
                    last.altitude_deg,
                    last.azimuth_deg,
                    last.device,
                    last.modifiers,
                    cur_ts + 8.0,
                );
            }
            core.prefs.touch_drawing_enabled = saved_touch;
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_stylus_pencil_interaction(
        &mut self,
        interaction: String,
        preferred_action: String,
        x: f64,
        y: f64,
        hover_z: f64,
        altitude_deg: f64,
        azimuth_deg: f64,
        barrel_rotation_deg: f64,
    ) -> Result<(), CommandError> {
        let (interaction_kind, phase) = parse_pencil_interaction(&interaction)?;
        let action_code = parse_pencil_preferred_action(&preferred_action)?;
        let has_hover_pose = x.is_finite()
            && y.is_finite()
            && x >= 0.0
            && y >= 0.0
            && (x > 0.0
                || y > 0.0
                || (hover_z.is_finite() && hover_z > 0.0)
                || (altitude_deg.is_finite() && altitude_deg >= 0.0)
                || (barrel_rotation_deg.is_finite() && barrel_rotation_deg.abs() > 1e-6));
        self.with_core_raw(true, |core| {
            let _ = core.handle_pencil_interaction(
                interaction_kind,
                phase,
                action_code,
                has_hover_pose,
                x,
                y,
                hover_z,
                altitude_deg,
                azimuth_deg,
                barrel_rotation_deg,
            );
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_canvas_gesture(
        &mut self,
        gesture: String,
        scale: f64,
        rotation_deg: f64,
        dx: f64,
        dy: f64,
        focal_dx: f64,
        focal_dy: f64,
    ) -> Result<(), CommandError> {
        let kind = parse_canvas_gesture_kind(&gesture)?;
        let rot_rad = if rotation_deg.is_finite() {
            rotation_deg.to_radians()
        } else {
            0.0
        };
        self.with_core(true, |core| {
            let _ = core.handle_gesture_at(kind, scale, rot_rad, dx, dy, focal_dx, focal_dy);
            Ok(())
        })
    }

    pub(super) fn cmd_set_apple_pencil_prefs(
        &mut self,
        double_tap_action: PencilAction,
        squeeze_action: PencilAction,
        hover_preview_enabled: bool,
        pencil_only_drawing: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.apple_pencil_double_tap_action = double_tap_action;
            core.apple_pencil_squeeze_action = squeeze_action;
            core.apple_pencil_hover_preview_enabled = hover_preview_enabled;
            core.prefs.touch_drawing_enabled = !pencil_only_drawing;
            core.active_doc_mut().mark_overlay_changed();
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    // =========================================================================
    // Dual-Track Timelapse Recording, Live HUD Preview & Video Export Commands
    // =========================================================================

    pub(super) fn cmd_set_timelapse_recording(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.ensure_active_doc_timelapse();
            let doc_id = core.active_doc().id.clone();
            if let Some(m) = core.timelapse.docs.get_mut(&doc_id) {
                m.recording_enabled = enabled;
            }
            if enabled {
                core.ensure_active_doc_timelapse();
                core.status_notice = "已开启当前画布的作画过程录制".to_string();
            } else {
                core.status_notice = "已暂停当前画布的作画过程录制".to_string();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_timelapse_record_resolution(
        &mut self,
        resolution: misa_rin_protocol::misarin::TimelapseResolution,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.ensure_active_doc_timelapse();
            let doc_id = core.active_doc().id.clone();
            if let Some(m) = core.timelapse.docs.get_mut(&doc_id) {
                m.record_resolution = resolution.clone();
            }
            core.timelapse.export_resolution = resolution;
            Ok(())
        })
    }

    pub(super) fn cmd_set_timelapse_embed_in_rin(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.ensure_active_doc_timelapse();
            let doc_id = core.active_doc().id.clone();
            if let Some(m) = core.timelapse.docs.get_mut(&doc_id) {
                m.embed_in_rin = enabled;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_clear_timelapse(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc_id = core.active_doc().id.clone();
            if core.timelapse.exporting {
                return Ok(());
            }
            core.timelapse.clear_doc(&doc_id);
            core.status_notice = "已清除当前画布的作画过程录像".to_string();
            Ok(())
        })
    }

    pub(super) fn cmd_open_timelapse_dialog(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let locale = core.effective_locale_tag().to_string();
            core.timelapse.set_locale(&locale);
            if core.timelapse.exporting {
                core.active_dialog = DialogKind::Timelapse;
                return Ok(());
            }
            core.ensure_active_doc_timelapse();
            let doc_id = core.active_doc().id.clone();
            core.timelapse.preview_playing = false;
            core.timelapse.preview_progress = 1.0;
            core.timelapse.last_error.clear();
            core.timelapse.invalidate_preview_cache();
            core.timelapse
                .refresh_preview_frame(&doc_id, &mut core.text_engine);
            core.active_dialog = DialogKind::Timelapse;
            Ok(())
        })
    }

    pub(super) fn cmd_set_timelapse_duration(
        &mut self,
        preset: misa_rin_protocol::misarin::TimelapseDurationPreset,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.timelapse.duration_preset = preset;
            Ok(())
        })
    }

    pub(super) fn cmd_set_timelapse_export_resolution(
        &mut self,
        resolution: misa_rin_protocol::misarin::TimelapseResolution,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.timelapse.export_resolution = resolution;
            let doc_id = core.active_doc().id.clone();
            core.timelapse
                .refresh_preview_frame(&doc_id, &mut core.text_engine);
            Ok(())
        })
    }

    pub(super) fn cmd_set_timelapse_aspect_ratio(
        &mut self,
        ratio: misa_rin_protocol::misarin::TimelapseAspectRatio,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.timelapse.aspect_ratio = ratio;
            let doc_id = core.active_doc().id.clone();
            core.timelapse
                .refresh_preview_frame(&doc_id, &mut core.text_engine);
            Ok(())
        })
    }

    pub(super) fn cmd_set_timelapse_filter_undo(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.timelapse.filter_undo = enabled;
            let doc_id = core.active_doc().id.clone();
            core.timelapse
                .refresh_preview_frame(&doc_id, &mut core.text_engine);
            Ok(())
        })
    }

    pub(super) fn cmd_set_timelapse_layer_hud(
        &mut self,
        position: misa_rin_protocol::misarin::TimelapseLayerHudPosition,
        layout: misa_rin_protocol::misarin::TimelapseLayerHudLayout,
        scope: misa_rin_protocol::misarin::TimelapseLayerHudScope,
        opacity: f64,
    ) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        guard.timelapse.layer_hud_position = position;
        guard.timelapse.layer_hud_layout = layout;
        guard.timelapse.layer_hud_scope = scope;
        guard.timelapse.layer_hud_opacity = if opacity.is_finite() {
            opacity.clamp(0.2, 1.0)
        } else {
            0.86
        };
        let doc_id = guard.active_doc().id.clone();
        let core = &mut *guard;
        core.timelapse
            .refresh_preview_frame(&doc_id, &mut core.text_engine);
        self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
        self.sync.last_wake_quiet = false;
        Ok(())
    }

    pub(super) fn cmd_set_timelapse_action_hud(
        &mut self,
        position: misa_rin_protocol::misarin::TimelapseActionHudPosition,
    ) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        guard.timelapse.action_hud_position = position;
        let doc_id = guard.active_doc().id.clone();
        let core = &mut *guard;
        core.timelapse
            .refresh_preview_frame(&doc_id, &mut core.text_engine);
        self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
        self.sync.last_wake_quiet = false;
        Ok(())
    }

    pub(super) fn cmd_timelapse_preview_seek(&mut self, progress: f64) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        guard.timelapse.preview_playing = false;
        guard.timelapse.preview_progress = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let doc_id = guard.active_doc().id.clone();
        let core = &mut *guard;
        core.timelapse
            .refresh_preview_frame(&doc_id, &mut core.text_engine);
        self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
        self.sync.last_wake_quiet = false;
        Ok(())
    }

    pub(super) fn cmd_timelapse_preview_step(&mut self, delta: i64) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        let doc_id = guard.active_doc().id.clone();
        let core = &mut *guard;
        core.timelapse
            .step_preview_frame(&doc_id, delta, &mut core.text_engine);
        self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
        self.sync.last_wake_quiet = false;
        Ok(())
    }

    pub(super) fn cmd_timelapse_preview_toggle_play(&mut self) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        guard.timelapse.preview_playing = !guard.timelapse.preview_playing;
        if guard.timelapse.preview_playing {
            guard.timelapse.last_preview_tick_ms = crate::clock::now_monotonic_ms();
            if guard.timelapse.preview_progress >= 0.995 {
                guard.timelapse.preview_progress = 0.0;
            }
        }
        let doc_id = guard.active_doc().id.clone();
        let core = &mut *guard;
        core.timelapse
            .refresh_preview_frame(&doc_id, &mut core.text_engine);
        self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
        self.sync.last_wake_quiet = false;
        Ok(())
    }

    pub(super) fn cmd_timelapse_preview_tick(&mut self) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting
            || !guard.timelapse.preview_playing
            || guard.active_dialog != DialogKind::Timelapse
        {
            let was_playing = guard.timelapse.preview_playing;
            guard.timelapse.preview_playing = false;
            if was_playing {
                let doc_id = guard.active_doc().id.clone();
                self.state.timelapse = guard.timelapse.to_protocol_state(&doc_id);
                self.sync.last_wake_quiet = false;
            } else {
                self.sync.last_wake_quiet = true;
            }
            return Ok(());
        }
        let doc_id = guard.active_doc().id.clone();
        let now_ms = crate::clock::now_monotonic_ms();
        let core = &mut *guard;
        let frame_changed =
            core.timelapse
                .tick_preview_playback(&doc_id, now_ms, &mut core.text_engine);
        if frame_changed || !core.timelapse.preview_playing {
            self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
            self.sync.last_wake_quiet = false;
        } else {
            self.sync.last_wake_quiet = true;
        }
        Ok(())
    }

    pub(super) fn cmd_timelapse_preview_cycle_speed(&mut self) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        guard.timelapse.cycle_preview_speed();
        let doc_id = guard.active_doc().id.clone();
        self.state.timelapse = guard.timelapse.to_protocol_state(&doc_id);
        self.sync.last_wake_quiet = false;
        Ok(())
    }

    pub(super) fn cmd_export_timelapse_video(&mut self, path: String) -> Result<(), CommandError> {
        #[cfg(target_family = "wasm")]
        {
            self.with_core(false, |core| {
                let doc_id = core.active_doc().id.clone();
                core.timelapse.preview_playing = false;
                match core
                    .timelapse
                    .export_video(&doc_id, &path, &mut core.text_engine)
                {
                    Ok(out_path) => {
                        let display = crate::file_io::display_name(&out_path);
                        core.timelapse.export_status = format!("已导出 {display}");
                        core.status_notice = format!("已导出作画过程视频: {display}");
                        Ok(())
                    }
                    Err(err) => {
                        core.status_notice = err.clone();
                        Err(CommandError::new("timelapse_export_failed", err))
                    }
                }
            })
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let wake = bern::wake::waker();
            self.with_core(false, |core| {
                let locale = core.effective_locale_tag().to_string();
                core.timelapse.set_locale(&locale);
                let doc_id = core.active_doc().id.clone();
                core.timelapse
                    .start_async_export(
                        &doc_id,
                        crate::timelapse::TimelapseExportTarget::File(path),
                        wake,
                    )
                    .map_err(|err| {
                        core.status_notice = err.clone();
                        CommandError::new("timelapse_export_failed", err)
                    })
            })
        }
    }

    pub(super) fn cmd_export_timelapse_to_photos(&mut self) -> Result<(), CommandError> {
        #[cfg(target_family = "wasm")]
        {
            return Err(CommandError::new(
                "platform_unavailable",
                "当前平台不支持直接保存到系统相册",
            ));
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let wake = bern::wake::waker();
            self.with_core(false, |core| {
                let locale = core.effective_locale_tag().to_string();
                core.timelapse.set_locale(&locale);
                let doc_id = core.active_doc().id.clone();
                core.timelapse
                    .start_async_export(
                        &doc_id,
                        crate::timelapse::TimelapseExportTarget::Photos,
                        wake,
                    )
                    .map_err(|err| {
                        core.status_notice = err.clone();
                        CommandError::new("timelapse_export_failed", err)
                    })
            })
        }
    }

    pub(super) fn cmd_set_pref_timelapse_auto_record(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.timelapse_auto_record = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_pref_timelapse_default_resolution(
        &mut self,
        resolution: misa_rin_protocol::misarin::TimelapseResolution,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.timelapse_default_resolution =
                crate::timelapse::resolution_to_u8(resolution.clone());
            core.timelapse.export_resolution = resolution;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_pref_timelapse_embed_in_rin(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.timelapse_embed_in_rin = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_execute_command_palette_item(
        &mut self,
        command_id: String,
    ) -> Result<(), CommandError> {
        crate::command_palette_search::execute_command_palette_item(self, &command_id)
    }
}
