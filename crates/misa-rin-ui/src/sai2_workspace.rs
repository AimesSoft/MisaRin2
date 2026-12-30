//! PaintTool SAI Ver.2 workspace layout built by rearranging MisaRin2's existing controls:
//! - Full-height left 2-column dock (`sai2_nav_layers_column` + `sai2_studio_column`) directly beneath
//!   `document_tab_bar`, with no extra full-width `tool_options_bar` or canvas quick bar.
//! - Left column 1 reuses `navigator_section` directly above `layers_panel_docked`.
//! - Left column 2 (`色轮 | 色板 | 参考 | 动作`) splits vertically via `sai2_studio_vsplit`:
//!   - Upper scrollable pane: Color Wheel / Palettes -> Scheme B row (original overlapping
//!     `fg_bg_transparent_swatch_cluster` paired with quick swatches & slider/palette controls) ->
//!     unified compact `tool_rail_cell` grid -> active tool options directly beneath tools.
//!   - Lower scrollable pane: original `brush_quick_panel` with independent vertical scrolling.


pub mod layout;
pub mod tool_options_brush;
pub mod tool_options_extra;

pub use layout::*;
pub use tool_options_brush::*;
pub use tool_options_extra::*;
