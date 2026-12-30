//! The sparse layouts keep even the collision kernels within the portable
//! eight-storage-buffer limit. Only the 16-byte range uses a dynamic offset.
use super::super::CLOTH_WGSL_SOURCE;
use crate::gpu_compute::Compute;
#[cfg(not(target_family = "wasm"))]
use std::sync::OnceLock;

macro_rules! kernels {
    ($($variant:ident => $entry:literal $bindings:expr),* $(,)?)=>{
        #[derive(Clone, Copy, PartialEq)]
        pub(super) enum Kernel { $($variant),* }
        pub(super) const SPECS:&[(&str,&[u32])] = &[$(($entry,&$bindings)),*];
    };
}
kernels! {
    InitFrame => "cloth_init_frame" [0, 13, 21, 28, 29],
    Pull => "cloth_pull_fabric" [0, 2, 4, 14, 15],
    Hold => "cloth_hold_fabric" [0, 2, 3, 14, 15],
    FollowAnchors => "cloth_follow_anchors" [0, 12, 16],
    FollowDrag => "cloth_follow_drag" [0, 2, 4, 12, 16],
    Transport => "cloth_transport" [1, 2, 7, 16],
    PredictMoves => "cloth_predict_moves" [0, 2, 4, 16, 17, 18],
    ClearCounts => "cloth_clear_counts" [24],
    ClearHash => "cloth_clear_hash" [1, 19],
    BuildHash => "cloth_build_hash" [0, 2, 19, 21],
    FindCrowded => "cloth_find_crowded" [0, 2, 5, 17, 19, 21],
    GridFaces => "cloth_grid_faces" [0, 2, 6, 19, 20, 21],
    FindCrossings => "cloth_find_crossings" [0, 2, 6, 7, 19, 20, 21, 23, 24],
    FindFaceContacts => "cloth_find_face_contacts" [0, 2, 6, 17, 19, 20, 21, 22, 24],
    GridEdges => "cloth_grid_edges" [0, 2, 7, 19, 20, 21],
    FindEdgeContacts => "cloth_find_edge_contacts" [0, 2, 7, 17, 19, 20, 21, 22, 24],
    LimitCounts => "cloth_limit_counts" [0, 24],
    Integrate => "cloth_integrate" [0, 1, 2, 3, 4, 12],
    ReleaseButtons => "cloth_release_buttons" [0, 1, 2, 4, 11],
    Weave => "cloth_solve_weave" [0, 1, 2, 9],
    Stretch => "cloth_solve_stretch" [0, 1, 2, 7],
    Bend => "cloth_solve_bend" [0, 1, 2, 8],
    Buttons => "cloth_solve_buttons" [0, 2, 10],
    Constrain => "cloth_constrain" [0, 1, 2, 3, 12, 13, 21],
    MeasureStart => "cloth_measure_start" [1, 3, 22, 24, 25, 26],
    FollowTogether => "cloth_follow_together" [1, 3, 16, 22, 24, 25, 28],
    ApplyTogether => "cloth_apply_together" [0, 1, 3, 16, 28],
    BoundMoves => "cloth_bound_moves" [1, 16, 22, 24, 25, 27, 29],
    Untangle => "cloth_untangle" [0, 1, 2, 6, 7, 23, 24, 28],
    SelfColl => "cloth_solve_self_collision" [0, 1, 2, 5, 16, 22, 24, 26, 27, 28],
    ApplyPushes => "cloth_apply_pushes" [0, 1, 2, 3, 16, 17, 18, 28, 29],
    SweepDrag => "cloth_sweep_drag" [1, 2, 3, 12, 22, 24, 25, 26, 28],
    LimitDrag => "cloth_limit_drag" [0, 2, 3, 12, 28],
    UpdateVel => "cloth_update_velocity" [0, 2, 3, 4],
    DampContacts => "cloth_damp_contacts" [0, 1, 2, 4, 5, 22, 24, 27, 28],
    ApplyDamping => "cloth_apply_damping" [0, 2, 4, 21, 28, 29],
    DampInternal => "cloth_damp_internal" [0, 1, 4, 7],
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn pipelines(g: &Compute) -> Option<&'static [wgpu::ComputePipeline]> {
    static PIPELINES: OnceLock<Option<Vec<wgpu::ComputePipeline>>> = OnceLock::new();
    PIPELINES.get_or_init(|| compile(g)).as_deref()
}

pub(super) fn compile(g: &Compute) -> Option<Vec<wgpu::ComputePipeline>> {
    let module = g.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Cloth"),
        source: wgpu::ShaderSource::Wgsl(CLOTH_WGSL_SOURCE.into()),
    });
    if !g.ready() {
        return None;
    }
    SPECS
        .iter()
        .map(|&(name, bindings)| {
            let entries: Vec<_> = bindings
                .iter()
                .map(|&binding| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    count: None,
                    ty: wgpu::BindingType::Buffer {
                        ty: match binding {
                            0 | 1 => wgpu::BufferBindingType::Uniform,
                            _ => wgpu::BufferBindingType::Storage {
                                read_only: matches!(binding,5..=8|10..=14),
                            },
                        },
                        has_dynamic_offset: binding == 1,
                        min_binding_size: None,
                    },
                })
                .collect();
            let group = g
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some(name),
                    entries: &entries,
                });
            let layout = g
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(name),
                    bind_group_layouts: &[&group],
                    push_constant_ranges: &[],
                });
            let pipeline = g
                .device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(name),
                    layout: Some(&layout),
                    module: &module,
                    entry_point: Some(name),
                    compilation_options: Default::default(),
                    cache: None,
                });
            g.ready().then_some(pipeline)
        })
        .collect()
}
