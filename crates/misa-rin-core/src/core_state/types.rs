//! Shared pointer/gesture FFI constants, angle helpers, clipboard buffer, and transaction types.

use super::*;

// Pointer & gesture FFI constants shared with native_bridge.
pub const POINTER_DOWN: u32 = 0;
pub const POINTER_MOVE: u32 = 1;
pub const POINTER_UP: u32 = 2;
pub const POINTER_CANCEL: u32 = 3;
pub const POINTER_HOVER: u32 = 4;

pub const DEVICE_MOUSE: u32 = 0;
pub const DEVICE_STYLUS: u32 = 1;
pub const DEVICE_TOUCH: u32 = 2;
pub const DEVICE_STYLUS_ERASER: u32 = 3;

pub const MOD_SHIFT: u32 = 1;
pub const MOD_ALT: u32 = 2;
pub const MOD_CTRL: u32 = 4;
pub const MOD_META: u32 = 8;
pub const MOD_SPACE: u32 = 16;
pub const MOD_SECONDARY: u32 = 32;
pub const MOD_APPLE_HOST: u32 = 64;

pub const GESTURE_PINCH_PAN_ROTATE: u32 = 0;
pub const GESTURE_TWO_FINGER_TAP_UNDO: u32 = 1;
pub const GESTURE_TWO_FINGER_FLICK_RESET: u32 = 2;
pub const GESTURE_PENCIL_DOUBLE_TAP: u32 = 3;
pub const GESTURE_THREE_FINGER_TAP_REDO: u32 = 4;
pub const GESTURE_PENCIL_SQUEEZE: u32 = 5;

pub const PENCIL_INTERACTION_DOUBLE_TAP: u32 = 0;
pub const PENCIL_INTERACTION_SQUEEZE: u32 = 1;

pub const PENCIL_PHASE_BEGAN: u32 = 0;
pub const PENCIL_PHASE_CHANGED: u32 = 1;
pub const PENCIL_PHASE_ENDED: u32 = 2;
pub const PENCIL_PHASE_CANCELLED: u32 = 3;

pub const PENCIL_ACTION_DEFAULT: u32 = 0;
pub const PENCIL_ACTION_SWITCH_ERASER: u32 = 1;
pub const PENCIL_ACTION_SWITCH_PREVIOUS: u32 = 2;
pub const PENCIL_ACTION_TOGGLE_COLOR_PANEL: u32 = 4;
pub const PENCIL_ACTION_UNDO: u32 = 5;
pub const PENCIL_ACTION_EYEDROPPER: u32 = 6;
pub const PENCIL_ACTION_IGNORE: u32 = 7;

/// Convert stylus altitude (`0°` = flat on screen, `90°` = vertical) and azimuth (`0°..360°`)
/// in degrees to normalized tilt `(tilt_x, tilt_y)` in `[-1.0, 1.0]`.
#[inline]
pub fn altitude_azimuth_to_tilt(altitude_deg: f64, azimuth_deg: f64) -> (f64, f64) {
    if !altitude_deg.is_finite() {
        return (0.0, 0.0);
    }
    let alt_rad = altitude_deg.clamp(0.0, 90.0).to_radians();
    let az_rad = if azimuth_deg.is_finite() {
        azimuth_deg.to_radians()
    } else {
        0.0
    };
    let cos_alt = alt_rad.cos();
    (
        (cos_alt * az_rad.cos()).clamp(-1.0, 1.0),
        (cos_alt * az_rad.sin()).clamp(-1.0, 1.0),
    )
}

/// Convert normalized stylus tilt `(tilt_x, tilt_y)` in `[-1.0, 1.0]` back into
/// `(altitude_deg, azimuth_deg)` (`altitude_deg` in `[0.0, 90.0]`, `azimuth_deg` in `[0.0, 360.0)`).
#[inline]
pub fn tilt_to_altitude_azimuth(tilt_x: f64, tilt_y: f64) -> (f64, f64) {
    let tx = if tilt_x.is_finite() {
        tilt_x.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let ty = if tilt_y.is_finite() {
        tilt_y.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let mag = tx.hypot(ty).clamp(0.0, 1.0);
    let altitude_deg = mag.acos().to_degrees().clamp(0.0, 90.0);
    let azimuth_deg = if mag <= 1e-6 {
        0.0
    } else {
        let wrapped = ty.atan2(tx).to_degrees().rem_euclid(360.0);
        if wrapped >= 360.0 { 0.0 } else { wrapped }
    };
    (altitude_deg, azimuth_deg)
}

#[inline]
pub(super) fn pointer_kind_name(kind: u32) -> &'static str {
    match kind {
        POINTER_DOWN => "down",
        POINTER_MOVE => "move",
        POINTER_UP => "up",
        POINTER_CANCEL => "cancel",
        POINTER_HOVER => "hover",
        _ => "unknown",
    }
}

#[inline]
pub(super) fn device_type_name(device_type: u32) -> &'static str {
    match device_type {
        DEVICE_MOUSE => "mouse",
        DEVICE_STYLUS => "stylus",
        DEVICE_TOUCH => "touch",
        DEVICE_STYLUS_ERASER => "stylus_eraser",
        _ => "unknown",
    }
}

/// Internal clipboard buffer holding copied/cut ARGB pixels and optional source origin.
#[derive(Clone)]
pub struct ClipboardPixels {
    pub width: u32,
    pub height: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub source_doc_id: Option<String>,
    pub pixels: Vec<u32>,
}

/// Live per-card Minecraft Bedrock 3D scene handle stored inside `CoreState`.
#[derive(Clone)]
pub struct BedrockCardScene {
    pub card_id: String,
    pub viewport_id: String,
    pub model_kind: BedrockModelKind,
    pub model_name: String,
    pub custom_mesh: Option<Arc<misa_rin_creative::BedrockModelMesh>>,
    pub animation_name: String,
    pub anim_time_sec: f64,
    pub playing: bool,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub zoom: f64,
    pub view_mode: BedrockViewMode,
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub render_gen: u64,
    pub auto_sync_canvas: bool,
}

/// Pending continuous layer-opacity drag transaction (committed as a single `LayerMetaDelta`).
#[derive(Clone, Debug)]
pub struct PendingOpacityTransaction {
    pub doc_id: String,
    pub layer_id: String,
    pub initial_items: Vec<crate::document::LayerMetaItem>,
}

/// Pending continuous perspective horizon or VP-handle drag transaction (committed as a single `PerspectiveDelta`).
#[derive(Clone, Debug)]
pub struct PendingPerspectiveTransaction {
    pub doc_id: String,
    pub initial_guide: PerspectiveGuide,
}

/// Pending continuous text-style / text-rotation drag transaction (committed as a single local `TextDraftSnapshot`).
#[derive(Clone, Debug)]
pub struct PendingTextDraftTransaction {
    pub initial_snapshot: TextDraftSnapshot,
}

/// Snapshot captured when opening the Preferences dialog so Cancel can roll back all edits.
#[derive(Clone)]
pub(crate) struct PreferencesSnapshot {
    pub prefs: AppPreferences,
    pub appearance_tuning: AppearanceTuning,
    pub shortcut_profile: crate::shortcuts::ShortcutProfile,
    pub perf_overlay_enabled: bool,
}

/// Monotonic wall-clock milliseconds relative to a process-wide epoch (works on native & WASM).
#[inline]
pub(super) fn monotonic_now_ms() -> f64 {
    static EPOCH: OnceLock<MonotonicInstant> = OnceLock::new();
    EPOCH
        .get_or_init(MonotonicInstant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

/// Cursor-adjacent frozen HUD runtime state for editable text layer rasterization guard.
#[derive(Debug, Clone)]
pub struct TextLayerGuardRuntime {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub flipped_left: bool,
    pub layer_id: String,
    pub total_ms: f64,
    pub remaining_ms: f64,
    pub last_tick_ms: f64,
    pub hovered: bool,
    pub generation: u64,
}

pub struct ResolvedBrushTip {
    pub custom_mask: (u32, u32, Vec<u8>),
    pub rgba_tip: Option<(u32, u32, Vec<u32>)>,
    pub extra_masks: Vec<(u32, u32, Vec<u8>)>,
    pub frame_selection_mode: u32,
}
