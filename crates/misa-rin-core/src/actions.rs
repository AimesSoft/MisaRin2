//! Photoshop-grade Actions runtime for MisaRin2:
//! - Persistent action library (`user_data_dir/actions/actions_library.json` on Native,
//!   `bern::storage::Store::host()` on WASM) + `.mra` / `.json` / Photoshop `.atn` I/O
//! - Non-reentrant command & tool-stroke recorder with relative layer target resolution
//! - Deadlock-free async playback state machine (Accelerated / StepByStep / PauseSeconds,
//!   Modal Control dialog pauses, Insert Stop prompts, `bern::script` JS steps via `bern.cli`,
//!   and non-blocking `bern::script::host::dispatch_cli` fallback)
//! - Photoshop-style Batch processor (`OpenedFiles` and `Folder` sources; `None` / `SaveAndClose` /
//!   `Folder` destinations)

mod batch;
mod codec;
mod core_hooks;
mod exec_canvas_tools;
mod exec_commands;
mod library_ops;
mod modal;
mod playback;
mod recording;
#[cfg(test)]
mod tests_core;
#[cfg(test)]
mod tests_drawing;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Wake, Waker as StdWaker};

use misa_rin_formats::{
    actions::{ActionLibrary, ActionStep, RecordedStrokePoint},
    rin::now_micros,
};
use misa_rin_protocol::misarin::{
    ActionModalPrefill, ActionStopPromptState, BatchDestinationKind, BatchProcessState,
    BitmapExportFormat, CanvasAnchor, CanvasTool, DialogKind, ExportModeKind, FilterKind,
    ResampleMode,
};
use serde_json::Value;

use crate::{clock::MonotonicInstant, native_bridge};

pub use batch::start_batch_action;
pub use codec::{
    apply_scalar_filter_params, blend_mode_name, canvas_anchor_name, canvas_tool_name,
    describe_filter_step, extract_scalar_filter_params, filter_kind_display_name,
    filter_kind_display_name_localized, filter_kind_name, label_color_from_protocol,
    label_color_to_protocol, parse_blend_mode, parse_canvas_anchor, parse_canvas_tool,
    parse_filter_kind, parse_polygon_points_json, parse_relative_direction, parse_resample_mode,
    parse_shape_variant, parse_stroke_points_json, parse_text_align, parse_text_orientation,
    playback_mode_from_protocol, playback_mode_to_protocol, resample_mode_name,
    resolve_layer_id_for_playback, resolve_layer_target_for_recording, shape_variant_name,
};
pub use exec_commands::{CommandExecOutcome, execute_action_command};
pub use playback::{
    abort_action_at_stop, advance_actions, continue_action_after_stop, start_action_playback,
};

#[cfg(target_family = "wasm")]
const WASM_ACTIONS_STORAGE_KEY: &str = "actions_library.json";

static ACTION_ID_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_action_uid(prefix: &str) -> String {
    let seq = ACTION_ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{}_{seq}", now_micros())
}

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

