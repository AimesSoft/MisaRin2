//! `MisaRinEngine`: implements `misarin::{WorkspaceCommands, CanvasCommands, SystemCommands, CreativeCommands}`,
//! `misarin::Queries`, and `misarin::Engine`, wiring all
//! protocol actions to `misa-rin-engine`, `misa-rin-formats`, `misa-rin-creative`,
//! `mem_images`, and `native_bridge`.

mod commands_canvas;
mod commands_creative;
mod commands_system;
mod commands_workspace;
mod file_bridge;
mod handlers_bedrock_cube3d;
mod handlers_brushes;
mod handlers_color_text_ref;
mod handlers_direct_actions;
mod handlers_host3d_pose_handref;
mod handlers_io_prefs;
mod handlers_layers_ops;
mod handlers_layers_structure;
mod handlers_plugins;
mod handlers_scene3d;
mod handlers_selection_transform_view;
mod handlers_stylus_timelapse;
mod handlers_tools_fill_vector;
mod handlers_tools_paint;
mod handlers_workspace_ui;
mod plugin_cli_host;
mod state_sync;

#[cfg(test)]
mod tests_platform_layers;
#[cfg(test)]
mod tests_prefs_stylus;
#[cfg(test)]
mod tests_touch_tools;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bern::CommandError;
use misa_rin_formats::{
    blend::{argb_to_rgba, rgba_to_argb},
    rin,
};
use misa_rin_protocol::misarin::State;

use crate::{core_state::CoreState, native_bridge};

/// Incremental synchronization fingerprints and wakeup throttle state owned by `MisaRinEngine`.
pub(super) struct SyncFingerprints {
    pub(super) last_wake_quiet: bool,
    pub(super) fonts_revision: u64,
    pub(super) actions_fp: u64,
    pub(super) render_backend_gen: u64,
    pub(super) last_replay_timelapse_ms: f64,
}

/// Runtime log subscription and viewer notice state mirrored into protocol `State`.
pub(super) struct RuntimeLogState {
    pub(super) subscription: Option<bern::logs::LogSubscription>,
    pub(super) revision: i64,
    pub(super) notice: String,
    pub(super) synced_tail_sig: (u64, u64),
}

/// Main Bern application engine for MisaRin2.
pub struct MisaRinEngine {
    pub(super) inner: Arc<Mutex<CoreState>>,
    pub(super) state: State,
    pub(super) sync: SyncFingerprints,
    pub(super) runtime_logs: RuntimeLogState,
}

impl Default for MisaRinEngine {
    fn default() -> Self {
        Self::with_user_data_dir(None)
    }
}

impl Drop for MisaRinEngine {
    fn drop(&mut self) {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        // The native presenter retains the active core until another engine
        // registers. Flush recorded strokes while this engine still owns the
        // session, before a subsequent launch can read a stale action library.
        guard.actions.flush_pending_recording_save();
        guard.flush_preferences_sync();
    }
}

impl MisaRinEngine {
    /// Construct an engine using an optional isolated user data directory (ideal for tests).
    pub fn with_user_data_dir(user_data_dir: Option<PathBuf>) -> Self {
        let _ = bern::logs::install_log_bridge();
        native_bridge::set_waker(bern::wake::waker());
        #[cfg(not(target_family = "wasm"))]
        misa_rin_creative::gpu_compute::warm_up();
        let core = CoreState::initialize(user_data_dir);
        let mut fonts_revision = 0;
        let mut actions_fp = 0;
        let inner = Arc::new(Mutex::new(core));
        // Reset the active frame clock before taking the first UI snapshot.
        native_bridge::register_core(inner.clone());
        let render_backend_gen = native_bridge::render_backend_generation();
        let synced_tail_sig = Self::current_log_tail_sig();
        let log_revision = synced_tail_sig.0.min(i64::MAX as u64) as i64;
        let mut state = {
            let guard = inner.lock().unwrap_or_else(|poison| poison.into_inner());
            guard.attach_self_weak(Arc::downgrade(&inner));
            guard.build_protocol_state_reusing(None, &mut fonts_revision, &mut actions_fp)
        };
        state.runtime_log_revision = log_revision;
        state.runtime_log_level = Self::from_bern_log_level(bern::logs::level());
        state.runtime_log_notice.clear();
        Self {
            inner,
            state,
            sync: SyncFingerprints {
                last_wake_quiet: false,
                fonts_revision,
                actions_fp,
                render_backend_gen,
                last_replay_timelapse_ms: 0.0,
            },
            runtime_logs: RuntimeLogState {
                subscription: None,
                revision: log_revision,
                notice: String::new(),
                synced_tail_sig,
            },
        }
    }

    /// Re-register this engine instance as the active `native_bridge` target (useful in tests).
    pub fn bind_native_bridge(&self) {
        native_bridge::register_core(self.inner.clone());
    }

    /// Inspect the internal `Arc<Mutex<CoreState>>` for advanced host/test integration.
    pub fn shared_core(&self) -> Arc<Mutex<CoreState>> {
        self.inner.clone()
    }

    /// Reveal a recent/autosave project or local path in the OS file manager
    /// via `bern::platform::reveal_in_file_manager`.
    pub fn reveal_project_in_file_manager(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| core.reveal_project_in_file_manager(&path))
    }

    /// Refresh installed system font families & local file paths via
    /// `bern::platform::system_fonts()` (merged with `fontdb` fallback).
    pub fn refresh_system_fonts(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.refresh_system_fonts();
            Ok(())
        })
    }
}

/// Keep rin/blend imports clean when used by tests/consumers.
pub fn _verify_rin_codec_link(bytes: &[u8]) -> Result<rin::ProjectDocument, String> {
    rin::decode(bytes, None).map_err(|e| e.to_string())
}

pub fn _argb_rgba_roundtrip_helper(pixels: &[u32]) -> Vec<u32> {
    rgba_to_argb(&argb_to_rgba(pixels))
}
