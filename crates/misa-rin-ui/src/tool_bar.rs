//! Top multi-document tab strip (lifted into macOS traffic-light bar; compact 28px on Windows/Linux),
//! Direction-1 precision scale track & view inspection bar (34px, tools with scrubbable scale
//! tracks, stroke switches, range/perspective popovers, and right-aligned view inspection bay),
//! crisp single-column left tool rail (52px, 32×32 cells) with foreground/background color controls,
//! plus homologous iPad (50px) and iPhone (46px) tool rails.

pub mod bucket_plaid;
pub mod doc_tabs;
pub mod options_bar_and_view_bay;
pub mod options_brush;
pub mod options_crop;
pub mod options_selection_bucket;
pub mod options_text_rotate;
pub mod tool_buttons;
pub mod tool_meta;
pub mod tool_rails;

pub use bucket_plaid::*;
pub use doc_tabs::*;
pub use options_bar_and_view_bay::*;
pub use options_brush::*;
pub use options_crop::*;
pub use options_selection_bucket::*;
pub use options_text_rotate::*;
pub use tool_buttons::*;
pub use tool_meta::*;
pub use tool_rails::*;
