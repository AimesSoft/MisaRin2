//! First-run onboarding modal (Direction 1: Darkroom Step-by-Step Studio · Erika Modal Evolution):
//! - Fixed 960×620 sharp-geometry monochrome darkroom modal, zero top-right close X button
//! - Fixed 60px 3-segment Erika footer: Skip (hidden on Step 4) | 5 clickable sharp step bars | Prev + Primary CTA
//! - 5 live steps bound directly to real `misarin::Client` state & commands:
//!   - Step 0 (Welcome): 432px architectural darkroom coordinate stage with `brand_mark_onboarding.svg` + 527px summary jump list
//!   - Step 1 (Workspace & Shortcuts): 3 real refactored workspace layouts + 4 shortcut presets + live `app.keymap.*` diff matrix + living miniature workspace preview
//!   - Step 2 (Optional Features): 3-segment preset bar + 5 native switches + live miniature workspace reacting to every toggle + 5-bar status meter
//!   - Step 3 (Default Brush & Feel): Streamline & Virtual Pressure default switches (with module-off guard & quick-enable), precision tick-track scrubbers for Stabilizer (0–100%) and Brush Size (1–60 px) with 1:1 pixel crosshair reticle, and live darkroom dot-matrix brush stroke preview cabin
//!   - Step 4 (Ready): Click-to-edit 7-row final specification table + final living miniature workspace.

pub mod labels;
pub mod mini_workspace;
pub mod step_brush_feel;
pub mod step_features_ready;
pub mod step_toolbar;
pub mod step_welcome_workspace;
pub mod stroke_preview_small;

pub use labels::*;
pub use mini_workspace::*;
pub use step_brush_feel::*;
pub use step_features_ready::*;
pub use step_toolbar::*;
pub use step_welcome_workspace::*;
pub use stroke_preview_small::*;

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

// =============================================================================
// Top-Level Onboarding Modal (960×620, No Close X, Erika 3-Segment Footer)
// =============================================================================

/// First-run configuration wizard modal.
#[component]
pub fn onboarding_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 960, height: 620) {
            Stack(variant: pref_modal_shell, width: 960, height: 620) {
                // Reset to Step 0 whenever the onboarding modal mounts/reopens.
                Watch(value: app.active_dialog) => draft.onboarding_step.set(0)

                // Keep scrub track drafts synchronized with live engine state while idle.
                if !draft.onboarding_stab_active {
                    Watch(value: app.brush_options.stabilizer_strength) => draft.scrub_stabilizer.set(app.brush_options.stabilizer_strength)
                }
                if !draft.onboarding_size_active {
                    Watch(value: app.tools.pen_size) => draft.onboarding_size_draft.set(app.tools.pen_size)
                }

                Column(gap: 0, width: 960, height: 620) {
                    // Main 559px stage (559 + 1px Divider + 60px Footer = 620px)
                    Stack(variant: pref_content_bg, width: 960, height: 559) {
                        if draft.onboarding_step == 0 {
                            onboarding_step_welcome(app: app)
                        } else if draft.onboarding_step == 1 {
                            onboarding_step_workspace_shortcuts(app: app)
                        } else if draft.onboarding_step == 2 {
                            onboarding_step_optional_features(app: app)
                        } else if draft.onboarding_step == 3 {
                            onboarding_step_toolbar(app: app)
                        } else if draft.onboarding_step == 4 {
                            onboarding_step_brush_feel(app: app)
                        } else {
                            onboarding_step_ready(app: app)
                        }
                    }

                    Divider

                    // Fixed 60px Erika 3-segment navigation footer
                    onboarding_footer(app: app)
                }
            }
        }
    }
}
