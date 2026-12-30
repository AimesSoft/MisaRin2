//! `ActionsRuntime` storage persistence, selection, protocol projection, and CRUD operations.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use misa_rin_formats::actions::{
    ActionDef, ActionLibrary, ActionSet, ActionStepKind, default_action_library,
    parse_action_library_json, serialize_action_library_json,
};
use misa_rin_protocol::misarin::{
    ActionExecutionStatus, ActionItemSummary, ActionLabelColor, ActionPlaybackMode,
    ActionSetSummary, ActionShortcutSlot, ActionStepSummary, ActionStopPromptState, ActionsState,
    BatchProcessState,
};

use super::codec::{label_color_from_protocol, label_color_to_protocol, playback_mode_to_protocol};
#[cfg(target_family = "wasm")]
use super::WASM_ACTIONS_STORAGE_KEY;
use super::{ActionsRuntime, PlaybackPhase, default_modal_prefill, next_action_uid};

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

}
