//! `ActionsRuntime` recording, step insertion/editing, import/export, stroke capture,
//! and dialog/playback cancellation hooks.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::Ordering;

use misa_rin_creative::Point2;
use misa_rin_formats::{
    actions::{
        ActionStep, ActionStepKind, LayerTargetRef, RecordedStrokePoint, default_action_library,
        export_action_set_json, import_action_sets_from_json,
    },
    atn::parse_atn_bytes,
};
use misa_rin_protocol::misarin::{ActionPlaybackMode, CanvasTool};
use serde_json::Value;

use super::codec::{
    canvas_tool_name, playback_mode_from_protocol, simplify_stroke_points, uses_timed_samples,
};
use super::{
    ActionsRuntime, InProgressStrokeCapture, PlaybackPhase, StrokeRecordMeta, WaitingDialogTarget,
    next_action_uid,
};

impl ActionsRuntime {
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

    pub(super) fn eval_js_script(
        &self,
        wrapped_code: String,
    ) -> Result<bern::script::Evaluation, String> {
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
