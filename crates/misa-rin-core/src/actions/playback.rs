//! Deadlock-free async action playback state machine and single-step dispatcher.

use std::future::Future;
use std::pin::Pin;
#[cfg(not(target_family = "wasm"))]
use std::sync::{Arc, Mutex};
use std::task::{Context as TaskContext, Poll};
use std::time::Duration;

use bern::CommandError;
use misa_rin_formats::actions::{
    ActionPlaybackMode as FormatActionPlaybackMode, ActionStep, ActionStepKind,
};
use misa_rin_protocol::misarin::{ActionStopPromptState, CanvasTool, DialogKind};
use serde_json::{Map, Value};

use crate::clock::MonotonicInstant;
use crate::core_state::CoreState;
#[cfg(not(target_family = "wasm"))]
use crate::native_bridge;

use super::batch::{advance_batch_queue, finalize_current_batch_item};
use super::codec::parse_canvas_tool;
use super::exec_commands::{CommandExecOutcome, execute_action_command};
use super::modal::try_enter_modal_dialog;
use super::{ActivePlayback, PlaybackPhase, StrokeRecordMeta, make_engine_std_waker};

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

pub(super) enum StepOutcome {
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
