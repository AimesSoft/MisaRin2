pub mod api;
pub mod blend;
pub mod brush_math;
pub mod cpu_brush;
pub mod cpu_filters;

pub use api::bucket_fill::{
    compute_locked_bucket_region, default_plaid_bands, render_plaid_preview_rgba, BucketPattern,
    BucketTextureKind, LockedBucketRegion, PlaidBand, PlaidBandAxis, PlaidBandRole, PlaidColorMode,
    PlaidPattern, PreparedPattern, PreparedPlaid, PLAID_DEFAULT_ANGLE_DEG, PLAID_DEFAULT_TILE_SIZE,
    PLAID_MAX_ANGLE_DEG, PLAID_MAX_TILE_SIZE, PLAID_MIN_ANGLE_DEG, PLAID_MIN_TILE_SIZE,
};
pub use blend::{blend_brush_pixel, blend_erase_pixel, BrushBlendMode};
pub use brush_math::{
    apply_hsv_jitter, hsv_to_rgb, rgb_to_hsv, MaskedBrushBlendMode, PatternTextureMode,
};
pub use cpu_brush::{
    cpu_brush_draw_smudge, BrushRenderExtras, MaskedBrushTip, PatternTexture, SmudgeBrushParams,
    SmudgeStrokeState,
};
