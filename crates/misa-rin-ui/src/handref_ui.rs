//! HandRef 3D 参考工作台弹窗（`DialogKind::HandRefStudio`）。
//!
//! 严格对齐 HandRef Web (`Panel.ts` / `TopBar.ts` / `Toolbar.ts` / `ClothArchiveDialog.ts`)
//! 并遵循 `let-layout-explain` 原则：零冗余说明文字、零裸浮点数输出、由分组与布局直接表达层级。

pub mod garment_panel;
pub mod hands_panel;
pub mod shading_panel;
pub mod studio_modal;

pub use garment_panel::*;
pub use hands_panel::*;
pub use shading_panel::*;
pub use studio_modal::*;
