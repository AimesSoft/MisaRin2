//! 3D Layer V2 contextual HUD, 4-tab sculpting/painting/shading/scene workbench,
//! and synchronized 2x2 All Sides Quad View panel.

pub mod hud;
pub mod paint_tab;
pub mod scene_tab;
pub mod sculpt_tab;
pub mod shading_tab;

pub use hud::*;
pub use paint_tab::*;
pub use scene_tab::*;
pub use sculpt_tab::*;
pub use shading_tab::*;
