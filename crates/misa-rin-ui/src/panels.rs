//! Studio Graphite Native darkroom dock panels shared across PC (`expanded`),
//! iPad (`medium`), and iPhone (`compact` `BottomSheet`):
//! - PC Side-by-Side 2-Column Dock (`right_desktop_dock`):
//!   - Resizable nested horizontal `SplitPane` (`right_dock_split`, default ratio `0.48`):
//!   - Inner Column (`min_first: 184`, default ~216px): subtle `画室 | 参考 | 动作` switcher, defaulting to `画室`
//!     with 3 straight-cut 1px-divided sections: Navigator (96px thumb) | True Native HSV Color Wheel (184px) + 8 Swatches | Frameless Quick Brushes
//!   - Outer Column (`min_second: 196`, default ~234px): Permanent full Layers panel (27 blend modes, clip/lock,
//!     opacity slider, full-width draggable list with 34×26 thumbnails & ContextMenu,
//!     and fixed 30px bottom bare-icon CRUD bar)
//! - iPad Collapsible Dock (`right_inspector_dock`): reuses the exact same panels in a 244px dock.

pub mod brush_reference;
pub mod color_navigator;
pub mod dock_layout;
pub mod layers;

pub use brush_reference::*;
pub use color_navigator::*;
pub use dock_layout::*;
pub use layers::*;
