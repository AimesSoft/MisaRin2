mod circle_stamp;
mod dab_fast;
mod dab_resources;
mod dabs_render;
mod points_and_segments;
mod polygon;
mod primitives;
mod sampled_stamp;
mod segment_sampling;
mod smudge;
mod spray_and_streamline;

#[cfg(test)]
mod tests_dabs_and_smudge;
#[cfg(test)]
mod tests_fast;
#[cfg(test)]
mod tests_stamps;
#[cfg(test)]
mod tests_tips_and_polygon;

pub use dab_resources::{
    BrushDab, BrushRenderExtras, BrushTarget, BrushWashTileStore, FlatBrushWashStore,
    MaskedBrushTip, PatternTexture, SmudgeBrushParams, SmudgeStrokeState,
};
pub use dabs_render::{
    cpu_brush_draw_dabs_buildup, cpu_brush_draw_dabs_buildup_ex, cpu_brush_draw_dabs_wash,
    cpu_brush_draw_dabs_wash_ex,
};
pub use points_and_segments::{
    cpu_brush_draw_capsule_segment, cpu_brush_draw_points, cpu_brush_draw_points_ex,
    cpu_brush_draw_points_wash, cpu_brush_draw_points_wash_ex, cpu_brush_draw_stamp_segment,
    cpu_brush_single_stamp_point, WashTileStore,
};
pub use polygon::cpu_brush_fill_polygon;
pub use segment_sampling::{
    cpu_brush_draw_stamp, cpu_brush_sample_segment_points,
    cpu_brush_sample_segment_points_with_residual, StampPoint,
};
pub use smudge::{cpu_brush_draw_smudge, cpu_brush_draw_smudge_ex};
pub use spray_and_streamline::{
    cpu_brush_apply_streamline, cpu_brush_apply_streamline_samples, cpu_brush_draw_spray,
    cpu_brush_draw_spray_ex, CpuStreamlineResult,
};

/// Same half-open write boundary as the Wash/BuildUp ellipse rasterizer.
/// Used before taking undo snapshots so antialiased edges are never omitted.
pub fn ellipse_dab_rect(d: &BrushDab, width: u32, height: u32) -> Option<(i32, i32, i32, i32)> {
    let (x0, x1, y0, y1) =
        dab_resources::dab_bounds(d, true, d.diameter * 0.5 + 2.5, width as i32, height as i32);
    (x0 <= x1 && y0 <= y1).then(|| (x0, y0, x1 + 1, y1 + 1))
}
