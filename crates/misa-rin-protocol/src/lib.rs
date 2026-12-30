//! MisaRin2 full Bern application protocol (`misarin` v1).
//!
//! Covers 1:1 feature parity with MisaRin:
//! - Multi-tab workspace, 3 layouts (Floating / SAI2 / CSP), panel splits, perf metrics
//! - Drawing and editing tools with their parameters
//! - Full 23+ attribute brush library, editor draft, built-in & custom tips, `.mrb`/`.abr` I/O
//! - Layer stack with all 27 blend modes, clipping masks, locks, thumbnails (`MediaSource`)
//! - Selection mask, 10-handle free transform, canvas/image geometry transforms
//! - All 14 filters & cel algorithms (including real-time Color Range 5-bit quantization)
//! - View transform, pixel grid (`Q`), B&W proof (`K`), mirror (`F`), tile, 1/2/3-point perspective
//! - Color picker (4 modes), cel color lines, recent colors, floating palette cards
//! - Horizontal & vertical manga text tool
//! - Floating reference image cards with canvas snapshot & eyedropper
//! - Minecraft Bedrock 3D reference model (42 poses/animations) & offline Cycles/Cinematic bake
//! - Cube 3D Art Text generator (multi-object, 7 faces, 18 presets, PNG/GLB/glTF/OBJ/STL)
//! - File I/O (`.rin`/`.psd`/`.sai2`/PNG/WebP/SVG), autosave manager, 14 dialogs, v45 preferences


#[bern::protocol(namespace = "misarin", version = 1)]
pub mod misarin {
    use bern::prelude::*;

    // =========================================================================
    // 1. Enums (all UI-visible enums declare 5-language strict labels)
    // =========================================================================

    mod enums_core;
    pub use enums_core::*;

    mod enums_creative;
    pub use enums_creative::*;

    // =========================================================================
    // 2. Records
    // =========================================================================

    mod types_canvas;
    pub use types_canvas::*;

    mod types_creative;
    pub use types_creative::*;

    mod types_system;
    pub use types_system::*;

    // =========================================================================
    // 3. Application State
    // =========================================================================

    mod state;
    pub use state::*;

    // =========================================================================
    // 4. Commands (split by domain, preserving exact declaration order)
    // =========================================================================

    mod commands_workspace;
    pub use commands_workspace::*;

    mod commands_canvas;
    pub use commands_canvas::*;

    mod commands_system;
    pub use commands_system::*;

    mod commands_creative;
    pub use commands_creative::*;

    // =========================================================================
    // 5. Queries
    // =========================================================================

    mod queries;
    pub use queries::*;
}
