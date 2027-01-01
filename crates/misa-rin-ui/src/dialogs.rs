//! Core application modals routed from `app.active_dialog`:
//! About, NewCanvas (4 layouts + 11 resolution presets + 4 backgrounds),
//! CanvasSize (9-grid anchor), ImageSize, Export (Bitmap + Vector SVG + PSD/SAI2),
//! Preferences (4 tabs + Stylus Diagnostics), BrushLibrary, BrushEditor (23 attrs),
//! FontPicker, Filter (12 real-time filters including ColorRange 1–256 quantization),
//! and Floating Palette Manager.

pub mod brush_dynamics;
pub mod brush_studio;
pub mod brush_studio_sections;
pub mod document_modals;
pub mod filter_modals;
pub mod font_palette_modals;
pub mod plaid_preset_editor;

pub use brush_dynamics::*;
pub use brush_studio::*;
pub use brush_studio_sections::*;
pub use document_modals::*;
pub use filter_modals::*;
pub use font_palette_modals::*;
pub use plaid_preset_editor::*;

use crate::actions_dialogs::*;
use crate::anime_pose_ui::*;
use crate::dialogs_3d::*;
use crate::dialogs_project::*;
use crate::handref_ui::*;
use crate::new_canvas_dialog::*;
use crate::onboarding::*;
use crate::plugin_ui::*;
use crate::preferences_ui::*;
use crate::timelapse_dialog::*;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, DialogKind};

/// Central modal router mounted once at the workspace root.
#[component]
pub fn dialog_host(app: misarin::Client) -> impl View {
    ui! {
        match app.active_dialog {
            DialogKind::None => {}
            DialogKind::About => { about_modal(app: app) }
            DialogKind::NewCanvas => { new_canvas_modal(app: app) }
            DialogKind::CanvasSize => { canvas_size_modal(app: app) }
            DialogKind::ImageSize => { image_size_modal(app: app) }
            DialogKind::Export => { export_modal(app: app) }
            DialogKind::Preferences => { preferences_modal(app: app) }
            DialogKind::BrushLibrary => { brush_studio_modal(app: app) }
            DialogKind::BrushEditor => { brush_studio_modal(app: app) }
            DialogKind::FontPicker => { font_picker_modal(app: app) }
            DialogKind::Cube3dText => { cube3d_text_modal(app: app) }
            DialogKind::AutosaveManager => { autosave_manager_modal(app: app) }
            DialogKind::RecentProjects => { recent_projects_modal(app: app) }
            DialogKind::SvgRasterSize => { svg_raster_size_modal(app: app) }
            // Filter editing uses the non-modal floating HUD panel in `canvas_view::filter_floating_panel`
            // so the user can zoom/pan and compare live preview without obstructing the canvas center.
            DialogKind::Filter => {}
            DialogKind::BedrockBake => { bedrock_bake_modal(app: app) }
            DialogKind::NewActionSet => { new_action_set_modal(app: app) }
            DialogKind::NewAction => { new_action_modal(app: app) }
            DialogKind::ActionOptions => { action_options_modal(app: app) }
            DialogKind::ActionPlaybackOptions => { action_playback_options_modal(app: app) }
            DialogKind::InsertActionStop => { insert_action_stop_modal(app: app) }
            DialogKind::InsertActionMenuItem => { insert_action_menu_item_modal(app: app) }
            DialogKind::InsertActionScript => { insert_action_script_modal(app: app) }
            DialogKind::ActionStopPrompt => { action_stop_prompt_modal(app: app) }
            DialogKind::BatchProcess => { batch_process_modal(app: app) }
            DialogKind::PluginManager => { plugin_manager_modal(app: app) }
            DialogKind::PluginModal => { plugin_generic_modal(app: app) }
            DialogKind::BedrockActions => { bedrock_actions_modal(app: app) }
            DialogKind::AnimePoseStudio => { anime_pose_studio_modal(app: app) }
            DialogKind::HandRefStudio => { handref_studio_modal(app: app) }
            DialogKind::Timelapse => { timelapse_modal(app: app) }
            DialogKind::Onboarding => { onboarding_modal(app: app) }
            DialogKind::PlaidPresetEditor => { plaid_preset_editor_modal(app: app) }
        }
    }
}
