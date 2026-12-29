//! MisaRin2 Bern engine orchestrating `misa-rin-engine`, `misa-rin-formats`,
//! `misa-rin-creative`, in-memory `bern::files::serve("misarin-mem", ...)`,
//! and in-process `NativeView` C ABI bridge (`native_bridge`).

pub mod actions;
pub mod anime_pose_host;
pub mod bedrock_host;
pub mod brush_preview;
pub mod clock;
pub(crate) mod command_palette_search;
pub mod core_state;
pub mod cube3d_host;
pub mod document;
pub mod engine;
pub mod file_io;
pub mod handref_host;
pub mod i18n;
pub mod mem_images;
pub mod native_bridge;
mod palette_groups;
pub mod plugin_detail;
pub mod plugin_manager;
pub mod plugin_store;
pub(crate) mod preferences_search;
pub mod scene3d_layer;
mod shortcuts;
pub mod text_editor;
pub mod timelapse;
pub mod vector_pen;
#[cfg(target_family = "wasm")]
pub(crate) mod web_plugin_bridge;

pub use core_state::{build_runtime_palette_json, resolve_runtime_palette_json};
pub use engine::MisaRinEngine;
pub use native_bridge::{
    misarin_bridge_canvas_dimensions, misarin_bridge_card_drag, misarin_bridge_card_focus,
    misarin_bridge_dark_canvas_bg_rgb, misarin_bridge_dark_ruler_bg_rgb, misarin_bridge_gesture,
    misarin_bridge_is_freehand_stroke_active, misarin_bridge_is_scene3d_camera_dragging,
    misarin_bridge_live_brush_cursor_diameter, misarin_bridge_overlay_json,
    misarin_bridge_pointer_event, misarin_bridge_pointer_event_ext, misarin_bridge_ref_eyedrop,
    misarin_bridge_ref_revision, misarin_bridge_ref_rgba, misarin_bridge_ref_view_update,
    misarin_bridge_render_composite_rgba, misarin_bridge_revision, misarin_bridge_set_brush_curve,
    misarin_bridge_set_canvas_viewport, misarin_bridge_text_clear_preedit,
    misarin_bridge_text_copy_selection, misarin_bridge_text_get_content_utf8,
    misarin_bridge_text_get_ime_state, misarin_bridge_text_insert, misarin_bridge_text_is_editing,
    misarin_bridge_text_key_action, misarin_bridge_text_pointer_click,
    misarin_bridge_text_set_preedit, misarin_bridge_text_set_selection_utf16,
    misarin_bridge_viewport3d_copy_bgra_premul, misarin_bridge_viewport3d_copy_rgba,
    misarin_bridge_viewport3d_orbit, misarin_bridge_viewport3d_pan,
    misarin_bridge_viewport3d_pointer, misarin_bridge_viewport3d_reset,
    misarin_bridge_viewport3d_resize, misarin_bridge_viewport3d_revision,
    misarin_bridge_viewport3d_roll, misarin_bridge_viewport3d_zoom,
};
