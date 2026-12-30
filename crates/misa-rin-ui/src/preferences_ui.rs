//! Preferences modal (Darkroom Blueprint):
//! - Left 196px directory sidebar with live item-level search across all 23 setting items + 45 shortcuts
//! - Right 743px form stream: renders live interactive matched controls during search, or the active tab
//! - Reusable concrete setting row components with focus highlighting when revealed from search.

pub mod search_results;
pub mod shell;
pub mod tab_brush_stylus;
pub mod tab_canvas;
pub mod tab_general;
pub mod tab_runtime_logs;
pub mod tab_shortcuts;
pub mod tab_storage;
pub mod tab_toolbar;

pub use search_results::*;
pub use shell::*;
pub use tab_brush_stylus::*;
pub use tab_canvas::*;
pub use tab_general::*;
pub use tab_runtime_logs::*;
pub use tab_shortcuts::*;
pub use tab_storage::*;
pub use tab_toolbar::*;
