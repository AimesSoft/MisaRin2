use super::*;
use crate::handref::garment::cloth_wgsl::{
    GPU_CLOTH_BLOB_HEADER_BYTES, GPU_CLOTH_BLOB_VERSION, parse_cloth_webgpu_header,
};
use crate::handref::garment::pattern::ClothDrag;
use crate::handref::garment::solver_cpu::{
    BodyContactPlane, COMPRESSION_COMPLIANCE, ClothFabricSpec, ClothStepInput, ClothTopologyInput,
    DEFAULT_SUBSTEPS, WeaveSpec, build_cloth_topology,
};
use glam::Vec3;

/// 生成一张 `cols × rows` 规则网格的拓扑输入数据（间距 `step`，法向朝 `+Z`）。
fn make_grid_mesh(
    cols: usize,
    rows: usize,
    step: f32,
    origin: [f32; 3],
) -> (Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>) {
    let mut pos = Vec::with_capacity(cols * rows);
    let mut uv = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        for c in 0..cols {
            let u = c as f32 * step;
            let v = r as f32 * step;
            pos.push([origin[0] + u, origin[1] - v, origin[2]]);
            uv.push([u, v]);
        }
    }
    let mut idx = Vec::with_capacity((cols - 1) * (rows - 1) * 6);
    for r in 0..(rows - 1) {
        for c in 0..(cols - 1) {
            let i0 = (r * cols + c) as u32;
            let i1 = i0 + 1;
            let i2 = i0 + cols as u32;
            let i3 = i2 + 1;
            idx.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }
    (pos, uv, idx)
}

fn max_position_diff(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    assert_eq!(a.len(), b.len());
    let mut max_d = 0.0f32;
    for (pa, pb) in a.iter().zip(b.iter()) {
        let d = Vec3::from_array(*pa).distance(Vec3::from_array(*pb));
        assert!(d.is_finite(), "顶点位置出现非有限值: {pa:?} vs {pb:?}");
        max_d = max_d.max(d);
    }
    max_d
}

#[test]
fn solver_abi_layouts_and_mrcl_v2_roundtrip() {
    assert_eq!(size_of::<GpuClothParams>(), 256);
    assert_eq!(size_of::<GpuClothEdge>(), 32);
    assert_eq!(size_of::<GpuClothHinge>(), 32);
    assert_eq!(size_of::<GpuClothWeaveElement>(), 64);
    assert_eq!(size_of::<GpuClothClosure>(), 32);
    assert_eq!(size_of::<GpuClothButtonPull>(), 16);
    assert_eq!(size_of::<GpuClothPlane>(), 32);
    assert_eq!(size_of::<GpuClothGroup>(), 16);
    assert_eq!(size_of::<GpuClothVertexDyn>(), 80);
    assert_eq!(size_of::<GpuClothGripItem>(), 16);

    let (pos, uv, idx) = make_grid_mesh(4, 4, 0.025, [0.0, 1.0, 0.0]);
    let n = pos.len();
    let tri_count = idx.len() / 3;
    let tri_stiff = vec![1.0; tri_count];
    let cuff = vec![false; n];
    let mut pinned = vec![false; n];
    pinned[0] = true;
    pinned[3] = true;
    let fasteners = vec![
        ClothFastener::standard(5, 6, 5, 7, 9, 2, 4, 7),
        ClothFastener::standard(9, 10, 9, 11, 13, 6, 8, 11),
    ];
    let open_buttons = vec![5u32];
    let overlap = vec![5u32, 6, 9, 10];
    let leash = vec![0.0; n];
    let backstop = vec![100.0; n];

    let topo = build_cloth_topology(&ClothTopologyInput {
        index: &idx,
        cut_index: &idx,
        cut_uv: &uv,
        gather: &[],
        tri_stiffness: &tri_stiff,
        folds: &[],
        cuff: &cuff,
        pinned: &pinned,
        fasteners: &fasteners,
        open_buttons: &open_buttons,
        overlap: &overlap,
        positions: &pos,
        collar_start: n,
        leash: &leash,
        backstop: &backstop,
        grounded: true,
        fabric: ClothFabricSpec::default(),
    });

    let solver = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
    let blob = solver.export_webgpu_blob();
    let hdr = parse_cloth_webgpu_header(&blob).expect("MRCL v2 包头解析应成功");
    assert_eq!(hdr.version, GPU_CLOTH_BLOB_VERSION);
    assert_eq!(hdr.vertex_count, n as u32);
    assert_eq!(hdr.face_count, tri_count as u32);
    assert_eq!(hdr.weave_count, tri_count as u32);
    assert!(hdr.weave_group_count > 0);
    assert_eq!(hdr.closure_count, 1);
    assert_eq!(hdr.pull_count, 1);
    assert_eq!(hdr.grounded, 1);

    let expected_bytes = GPU_CLOTH_BLOB_HEADER_BYTES
        + size_of::<GpuClothParams>()
        + (hdr.vertex_count as usize) * 16 * 3
        + (hdr.face_count as usize) * 16
        + (hdr.edge_count as usize) * size_of::<GpuClothEdge>()
        + (hdr.edge_group_count as usize) * size_of::<GpuClothGroup>()
        + (hdr.hinge_count as usize) * size_of::<GpuClothHinge>()
        + (hdr.hinge_group_count as usize) * size_of::<GpuClothGroup>()
        + (hdr.weave_count as usize) * size_of::<GpuClothWeaveElement>()
        + (hdr.weave_group_count as usize) * size_of::<GpuClothGroup>()
        + (hdr.closure_count as usize) * size_of::<GpuClothClosure>()
        + (hdr.pull_count as usize) * size_of::<GpuClothButtonPull>();
    assert_eq!(blob.len(), expected_bytes);
}

#[test]
fn solver_woven_3x3_orthotropic_cpu_and_wgpu_parity() {
    let (mut pos, uv, idx) = make_grid_mesh(7, 7, 0.025, [-0.075, 1.20, 0.0]);
    // 让府绸布片初始向 +Z 斜掀 35°，从而在重力下摆动垂落并检验 3×3 机织经纬/剪切刚度与折痕
    for r in 0..7 {
        let v = r as f32 * 0.025;
        for c in 0..7 {
            pos[r * 7 + c][1] = 1.20 - v * 0.82;
            pos[r * 7 + c][2] = v * 0.57;
        }
    }
    let n = pos.len();
    let tri_count = idx.len() / 3;
    let tri_stiff = vec![1.0; tri_count];
    let cuff = vec![false; n];
    let mut pinned = vec![false; n];
    pinned[0] = true;
    pinned[6] = true;
    let leash = vec![0.0; n];
    let backstop = vec![100.0; n];

    let topo = build_cloth_topology(&ClothTopologyInput {
        index: &idx,
        cut_index: &idx,
        cut_uv: &uv,
        gather: &[],
        tri_stiffness: &tri_stiff,
        folds: &[(8, 15, 0.45)],
        cuff: &cuff,
        pinned: &pinned,
        fasteners: &[],
        open_buttons: &[],
        overlap: &[],
        positions: &pos,
        collar_start: n,
        leash: &leash,
        backstop: &backstop,
        grounded: false,
        fabric: ClothFabricSpec {
            weave: Some(WeaveSpec {
                weft: 900.0,
                warp: 1400.0,
                shear: 85.0,
            }),
            ..ClothFabricSpec::default()
        },
    });

    let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
    let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
    #[cfg(target_os = "macos")]
    assert!(
        gpu.is_using_gpu(),
        "macOS 本机应启用真实 Metal Compute 后端，当前后端: {}",
        gpu.active_backend_name()
    );

    let anchors = pos.clone();
    let normals = vec![[0.0, 0.0, 1.0]; n];
    let zero3 = vec![[0.0; 3]; n];
    let planes = vec![BodyContactPlane::default(); n];

    for _ in 0..12 {
        let step_in = ClothStepInput {
            dt: 1.0 / 60.0,
            substeps: DEFAULT_SUBSTEPS,
            anchors: &anchors,
            anchor_normals: &normals,
            carried: &zero3,
            slides: &zero3,
            push: &zero3,
            planes: &planes,
            active_closures: &[],
            grip: None,
            stool_from: 0.0,
            stool_to: 0.0,
            has_board: false,
            has_floor: false,
            self_collision: true,
        };
        let active = gpu.is_using_gpu();
        gpu.step(&step_in);
        assert_eq!(gpu.is_using_gpu(), active, "GPU 步进时发生意外回退");
        cpu.step(&step_in);
    }

    // 自由底角在重力作用下显著下垂，同时机织 3×3 单元保持纱线低拉伸
    assert!(gpu.positions()[48][1] < pos[48][1] - 0.01);
    assert!(!gpu.overstretched(0.05));
    let diff = max_position_diff(gpu.positions(), cpu.positions());
    assert!(
        diff < 1.5e-3,
        "机织 3×3 Weave CPU vs GPU 顶点误差过大: {diff:.6} m"
    );
}

#[test]
fn solver_directional_warp_compression_alternating_sweep_cpu_and_wgpu_parity() {
    let (pos, uv, idx) = make_grid_mesh(6, 6, 0.025, [-0.06, 1.10, 0.0]);
    let n = pos.len();
    let tri_count = idx.len() / 3;
    let tri_stiff = vec![1.0; tri_count];
    let cuff = vec![false; n];
    let mut pinned = vec![false; n];
    for c in 0..6 {
        pinned[c] = true;
    }
    let leash = vec![0.0; n];
    let backstop = vec![100.0; n];

    let topo = build_cloth_topology(&ClothTopologyInput {
        index: &idx,
        cut_index: &idx,
        cut_uv: &uv,
        gather: &[],
        tri_stiffness: &tri_stiff,
        folds: &[],
        cuff: &cuff,
        pinned: &pinned,
        fasteners: &[],
        open_buttons: &[],
        overlap: &[],
        positions: &pos,
        collar_start: n,
        leash: &leash,
        backstop: &backstop,
        grounded: false,
        fabric: ClothFabricSpec {
            weave: None,
            stretch_compliance: Some(1.0e-6),
            warp_compression: 12.5,
            compression_compliance: COMPRESSION_COMPLIANCE,
            ..ClothFabricSpec::default()
        },
    });

    let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
    let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
    #[cfg(target_os = "macos")]
    assert!(gpu.is_using_gpu());

    let anchors = pos.clone();
    let normals = vec![[0.0, 0.0, 1.0]; n];
    let zero3 = vec![[0.0; 3]; n];
    let push = vec![[0.0, 4.5, 0.8]; n];
    let planes = vec![BodyContactPlane::default(); n];

    for _ in 0..10 {
        let step_in = ClothStepInput {
            dt: 1.0 / 60.0,
            substeps: DEFAULT_SUBSTEPS,
            anchors: &anchors,
            anchor_normals: &normals,
            carried: &zero3,
            slides: &zero3,
            push: &push,
            planes: &planes,
            active_closures: &[],
            grip: None,
            stool_from: 0.0,
            stool_to: 0.0,
            has_board: false,
            has_floor: false,
            self_collision: true,
        };
        let active = gpu.is_using_gpu();
        gpu.step(&step_in);
        assert_eq!(gpu.is_using_gpu(), active, "GPU 步进时发生意外回退");
        cpu.step(&step_in);
    }

    let diff = max_position_diff(gpu.positions(), cpu.positions());
    assert!(
        diff < 1.5e-3,
        "西裤经向受压分解正反交替扫描 CPU vs GPU 误差过大: {diff:.6} m"
    );
}

#[test]
fn solver_release_buttons_opens_placket_cpu_and_wgpu_parity() {
    // 左右两片 3×4 门襟裁片叠合：
    // 右片（扣眼上叠层）z = +0.002，x ∈ [-0.01, 0.03]，外侧边在 x = -0.01 (c=0)，内侧固定在 x = +0.03 (c=2)
    // 左片（纽扣下叠层）z =  0.000，x ∈ [-0.03, 0.01]，内侧固定在 x = -0.03 (c=0)，外侧边在 x = +0.01 (c=2)
    let (pos_eye, uv_eye, idx_eye) = make_grid_mesh(3, 4, 0.02, [-0.01, 1.30, 0.002]);
    let (pos_btn, uv_btn, idx_btn) = make_grid_mesh(3, 4, 0.02, [-0.03, 1.30, 0.000]);
    let off = pos_eye.len() as u32; // 12

    let mut pos = pos_eye;
    pos.extend_from_slice(&pos_btn);
    let mut uv = uv_eye;
    for p in &uv_btn {
        uv.push([p[0] + 0.20, p[1]]);
    }
    let mut idx = idx_eye;
    for &v in &idx_btn {
        idx.push(v + off);
    }
    let n = pos.len(); // 24
    let tri_count = idx.len() / 3;
    let tri_stiff = vec![1.0; tri_count];
    let cuff = vec![false; n];
    let mut pinned = vec![false; n];
    for r in 0..4 {
        pinned[r * 3 + 2] = true; // 扣眼片右侧外缘固定
        pinned[12 + r * 3] = true; // 纽扣片左侧外缘固定
    }

    // 第 1 颗扣（上排 r=1，已解开）：eye center = 1*3+1 = 4, eye_edge = 1*3+0 = 3;
    //                              button = 12 + 1*3+1 = 16, button_edge = 12 + 1*3+2 = 17
    // 第 2 颗扣（下排 r=2，保持扣合）：eye center = 2*3+1 = 7, button = 12 + 2*3+1 = 19
    let top_fastener = ClothFastener::standard(16, 4, 3, 5, 7, 1, 17, 3);
    let bot_fastener = ClothFastener::standard(19, 7, 6, 8, 10, 4, 20, 6);
    let fasteners = vec![top_fastener, bot_fastener];
    let open_buttons = vec![16u32];
    let overlap: Vec<u32> = (0..n as u32).collect();
    let leash = vec![0.0; n];
    let backstop = vec![100.0; n];

    let topo = build_cloth_topology(&ClothTopologyInput {
        index: &idx,
        cut_index: &idx,
        cut_uv: &uv,
        gather: &[],
        tri_stiffness: &tri_stiff,
        folds: &[],
        cuff: &cuff,
        pinned: &pinned,
        fasteners: &fasteners,
        open_buttons: &open_buttons,
        overlap: &overlap,
        positions: &pos,
        collar_start: n,
        leash: &leash,
        backstop: &backstop,
        grounded: false,
        fabric: ClothFabricSpec::default(),
    });

    let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
    let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
    #[cfg(target_os = "macos")]
    assert!(gpu.is_using_gpu());

    let initial_top_gap = Vec3::from_array(pos[4]).distance(Vec3::from_array(pos[16]));
    let anchors = pos.clone();
    let normals = vec![[0.0, 0.0, 1.0]; n];
    let zero3 = vec![[0.0; 3]; n];
    let planes = vec![BodyContactPlane::default(); n];

    for _ in 0..14 {
        let step_in = ClothStepInput {
            dt: 1.0 / 60.0,
            substeps: DEFAULT_SUBSTEPS,
            anchors: &anchors,
            anchor_normals: &normals,
            carried: &zero3,
            slides: &zero3,
            push: &zero3,
            planes: &planes,
            active_closures: &[],
            grip: None,
            stool_from: 0.0,
            stool_to: 0.0,
            has_board: false,
            has_floor: false,
            self_collision: true,
        };
        let active = gpu.is_using_gpu();
        gpu.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
        assert_eq!(gpu.is_using_gpu(), active, "解扣计算时发生意外回退");
        cpu.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
    }

    let opened_top_gap_gpu =
        Vec3::from_array(gpu.positions()[4]).distance(Vec3::from_array(gpu.positions()[16]));
    let closed_bot_gap_gpu =
        Vec3::from_array(gpu.positions()[7]).distance(Vec3::from_array(gpu.positions()[19]));
    assert!(
        opened_top_gap_gpu > initial_top_gap + 0.002,
        "releaseButtons 应显著拨开已解开的上排门襟: init={initial_top_gap:.5}, now={opened_top_gap_gpu:.5}"
    );
    assert!(
        closed_bot_gap_gpu < 0.008,
        "未解开的下排纽扣应保持扣合: bot_gap={closed_bot_gap_gpu:.5}"
    );
    let diff = max_position_diff(gpu.positions(), cpu.positions());
    assert!(
        diff < 1.5e-3,
        "releaseButtons + holdButtons CPU vs GPU 误差过大: {diff:.6} m"
    );

    // 动态再解开第 2 颗扣，验证 sync_open_buttons 在 CPU 与 GPU 同步触发新一轮拨开
    gpu.sync_open_buttons(&[16, 19]);
    cpu.sync_open_buttons(&[16, 19]);
    for _ in 0..8 {
        let step_in = ClothStepInput {
            dt: 1.0 / 60.0,
            substeps: DEFAULT_SUBSTEPS,
            anchors: &anchors,
            anchor_normals: &normals,
            carried: &zero3,
            slides: &zero3,
            push: &zero3,
            planes: &planes,
            active_closures: &[],
            grip: None,
            stool_from: 0.0,
            stool_to: 0.0,
            has_board: false,
            has_floor: false,
            self_collision: true,
        };
        let active = gpu.is_using_gpu();
        gpu.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
        assert_eq!(gpu.is_using_gpu(), active, "解扣计算时发生意外回退");
        cpu.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
    }
    let opened_bot_gap_gpu =
        Vec3::from_array(gpu.positions()[7]).distance(Vec3::from_array(gpu.positions()[19]));
    assert!(
        opened_bot_gap_gpu > closed_bot_gap_gpu + 0.0015,
        "sync_open_buttons 解开下排扣后应继续微敞: before={closed_bot_gap_gpu:.5}, after={opened_bot_gap_gpu:.5}"
    );
    assert!(max_position_diff(gpu.positions(), cpu.positions()) < 1.5e-3);
}

#[test]
fn solver_hold_fabric_and_limit_stretch_high_speed_drag_parity() {
    let (pos, uv, idx) = make_grid_mesh(6, 6, 0.025, [-0.06, 1.10, 0.0]);
    let n = pos.len();
    let tri_count = idx.len() / 3;
    let tri_stiff = vec![1.0; tri_count];
    let cuff = vec![false; n];
    let mut pinned = vec![false; n];
    pinned[0] = true;
    pinned[5] = true;
    let leash = vec![0.0; n];
    let backstop = vec![100.0; n];

    let topo = build_cloth_topology(&ClothTopologyInput {
        index: &idx,
        cut_index: &idx,
        cut_uv: &uv,
        gather: &[],
        tri_stiffness: &tri_stiff,
        folds: &[],
        cuff: &cuff,
        pinned: &pinned,
        fasteners: &[],
        open_buttons: &[],
        overlap: &[],
        positions: &pos,
        collar_start: n,
        leash: &leash,
        backstop: &backstop,
        grounded: false,
        fabric: ClothFabricSpec::default(),
    });

    let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
    let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
    #[cfg(target_os = "macos")]
    assert!(gpu.is_using_gpu());

    let grip = ClothDrag {
        items: vec![(32, 0.5), (33, 0.5)],
        goal: Vec3::new(0.35, 1.05, 0.45),
        plane_origin: Vec3::new(0.0, 1.0, 0.0),
    };
    let anchors = pos.clone();
    let normals = vec![[0.0, 0.0, 1.0]; n];
    let zero3 = vec![[0.0; 3]; n];
    let planes = vec![BodyContactPlane::default(); n];

    for _ in 0..8 {
        let step_in = ClothStepInput {
            dt: 1.0 / 60.0,
            substeps: DEFAULT_SUBSTEPS,
            anchors: &anchors,
            anchor_normals: &normals,
            carried: &zero3,
            slides: &zero3,
            push: &zero3,
            planes: &planes,
            active_closures: &[],
            grip: Some(&grip),
            stool_from: 0.0,
            stool_to: 0.0,
            has_board: false,
            has_floor: false,
            self_collision: true,
        };
        let active = gpu.is_using_gpu();
        gpu.step(&step_in);
        assert_eq!(gpu.is_using_gpu(), active, "GPU 步进时发生意外回退");
        cpu.step(&step_in);
    }

    // 被拖拽点应显著朝 goal (+X, +Z) 移动，且 limitStretch + holdFabric 防止拉爆网格
    assert!(gpu.positions()[32][2] > pos[32][2] + 0.03);
    assert!(!gpu.overstretched(0.25));
    let diff = max_position_diff(gpu.positions(), cpu.positions());
    assert!(
        diff < 2.5e-3,
        "高张力拽布 holdFabric + limitStretch CPU vs GPU 误差过大: {diff:.6} m"
    );
}

#[test]
fn solver_continuous_self_collision_multilayer_untangle_and_touched_parity() {
    // 算例 A：上下两层 5×5 水平布片跌落至地面（y = 0），检验连续点-面/边-边自碰撞、8-pass pushApart 与 touched()
    let make_horizontal = |y: f32, uv_off: f32| {
        let cols = 5usize;
        let rows = 5usize;
        let step = 0.025f32;
        let mut p = Vec::with_capacity(cols * rows);
        let mut uv = Vec::with_capacity(cols * rows);
        for r in 0..rows {
            for c in 0..cols {
                let u = c as f32 * step;
                let v = r as f32 * step;
                p.push([-0.05 + u, y, -0.05 + v]);
                uv.push([uv_off + u, v]);
            }
        }
        let mut idx = Vec::new();
        for r in 0..(rows - 1) {
            for c in 0..(cols - 1) {
                let i0 = (r * cols + c) as u32;
                let i1 = i0 + 1;
                let i2 = i0 + cols as u32;
                let i3 = i2 + 1;
                idx.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }
        (p, uv, idx)
    };

    let (p0, uv0, idx0) = make_horizontal(0.010, 0.0);
    let (p1, uv1, idx1) = make_horizontal(0.018, 0.30);
    let off = p0.len() as u32; // 25
    let mut pos = p0;
    pos.extend_from_slice(&p1);
    let mut uv = uv0;
    uv.extend_from_slice(&uv1);
    let mut idx = idx0;
    for &v in &idx1 {
        idx.push(v + off);
    }
    let n = pos.len(); // 50
    let tri_count = idx.len() / 3;
    let tri_stiff = vec![1.0; tri_count];
    let cuff = vec![false; n];
    let pinned = vec![false; n];
    let leash = vec![0.0; n];
    let backstop = vec![100.0; n];

    let topo = build_cloth_topology(&ClothTopologyInput {
        index: &idx,
        cut_index: &idx,
        cut_uv: &uv,
        gather: &[],
        tri_stiffness: &tri_stiff,
        folds: &[],
        cuff: &cuff,
        pinned: &pinned,
        fasteners: &[],
        open_buttons: &[],
        overlap: &[],
        positions: &pos,
        collar_start: n,
        leash: &leash,
        backstop: &backstop,
        grounded: true,
        fabric: ClothFabricSpec {
            thickness: 0.0020,
            ..ClothFabricSpec::default()
        },
    });

    let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
    let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
    #[cfg(target_os = "macos")]
    assert!(gpu.is_using_gpu());

    let anchors = pos.clone();
    let normals = vec![[0.0, 1.0, 0.0]; n];
    let zero3 = vec![[0.0; 3]; n];
    let planes = vec![BodyContactPlane::default(); n];

    for _ in 0..15 {
        let step_in = ClothStepInput {
            dt: 1.0 / 60.0,
            substeps: DEFAULT_SUBSTEPS,
            anchors: &anchors,
            anchor_normals: &normals,
            carried: &zero3,
            slides: &zero3,
            push: &zero3,
            planes: &planes,
            active_closures: &[],
            grip: None,
            stool_from: 0.0,
            stool_to: 0.0,
            has_board: false,
            has_floor: true,
            self_collision: true,
        };
        let active = gpu.is_using_gpu();
        gpu.step(&step_in);
        assert_eq!(gpu.is_using_gpu(), active, "GPU 步进时发生意外回退");
        cpu.step(&step_in);
    }

    // 上层中心点 y 应严格高于下层中心点 y（未穿透叠压），且地面接触使 touched() 生效
    let y_lower_gpu = gpu.positions()[12][1];
    let y_upper_gpu = gpu.positions()[25 + 12][1];
    assert!(
        y_lower_gpu >= 0.0018,
        "下层布片不应穿透地面: y_lower={y_lower_gpu:.5}"
    );
    assert!(
        y_upper_gpu > y_lower_gpu + 0.0015,
        "上层布片应保持在下层之上不穿模: lower={y_lower_gpu:.5}, upper={y_upper_gpu:.5}"
    );
    assert!(gpu.touched().iter().any(|&t| t));
    assert_eq!(gpu.touched(), cpu.touched());
    let diff = max_position_diff(gpu.positions(), cpu.positions());
    assert!(
        diff < 2.5e-3,
        "多层连续自碰撞 8-pass pushApart CPU vs GPU 误差过大: {diff:.6} m"
    );

    // 算例 B：Volino untangle 解纠缠 —— 折角翼片 A 的脊边 0-1 斜穿固定片 B（x=0 平面），
    // 零重力步进后脊边穿插被 untangle 沿交线缩短梯度 g 干净退出！
    let pos_tangle = vec![
        // 片 A：V 字折翼（共享脊边 0-1 以 45° 斜穿 x=0 平面，使 -n*(2*dot(along,r)/steep) 强力指向 -X）
        [-0.0140, 0.4860, 0.002],  // 0
        [0.0012, 0.5012, 0.002],   // 1 (刺入片 B x=0 平面 1.2mm)
        [-0.0140, 0.5020, 0.018],  // 2
        [-0.0140, 0.5020, -0.014], // 3
        // 片 B：竖直固定靶面（位于 x=0 平面，大面积覆盖使脊边唯一沿 -X 退出平面）
        [0.000, 0.440, -0.050], // 4
        [0.000, 0.580, -0.050], // 5
        [0.000, 0.510, 0.060],  // 6
        [0.000, 0.510, -0.090], // 7
    ];
    let uv_tangle = vec![
        [0.00, 0.00],
        [0.0215, 0.00],
        [0.0113, 0.0196],
        [0.0113, -0.0196],
        [0.20, -0.050],
        [0.20, 0.090],
        [0.31, 0.020],
        [0.16, 0.020],
    ];
    let idx_tangle = vec![0, 1, 2, 1, 0, 3, 4, 5, 6, 5, 4, 7];
    let nt = pos_tangle.len();
    let pinned_tangle = vec![false, false, false, false, true, true, true, true];
    // 版型静止态（rest_pos）中片 A 与片 B 分离，随后通过 set_positions 置入浅层穿插态以触发 findCrowded + findCrossings + untangle
    let mut rest_untangled = pos_tangle.clone();
    for p in &mut rest_untangled[0..4] {
        p[0] -= 0.08;
    }
    let keep_v_fold = -crate::handref::garment::solver_cpu::fold_angle(&pos_tangle, 0, 1, 2, 3);
    let topo_tangle = build_cloth_topology(&ClothTopologyInput {
        index: &idx_tangle,
        cut_index: &idx_tangle,
        cut_uv: &uv_tangle,
        gather: &[],
        tri_stiffness: &[1.0; 4],
        folds: &[(0, 1, keep_v_fold)],
        cuff: &vec![false; nt],
        pinned: &pinned_tangle,
        fasteners: &[],
        open_buttons: &[],
        overlap: &[],
        positions: &rest_untangled,
        collar_start: nt,
        leash: &vec![0.0; nt],
        backstop: &vec![100.0; nt],
        grounded: false,
        fabric: ClothFabricSpec::default(),
    });
    let mut gpu_t = UnifiedClothSolver::from_built_topology(&topo_tangle);
    let mut cpu_t = UnifiedClothSolver::from_built_topology_cpu_only(&topo_tangle);
    gpu_t.set_positions(&pos_tangle);
    cpu_t.set_positions(&pos_tangle);
    let anchors_t = pos_tangle.clone();
    let normals_t = vec![[0.0, 0.0, 1.0]; nt];
    let zero_t = vec![[0.0; 3]; nt];
    let planes_t = vec![BodyContactPlane::default(); nt];
    for _ in 0..24 {
        let step_in = ClothStepInput {
            dt: 1.0 / 60.0,
            substeps: DEFAULT_SUBSTEPS,
            anchors: &anchors_t,
            anchor_normals: &normals_t,
            carried: &zero_t,
            slides: &zero_t,
            push: &zero_t,
            planes: &planes_t,
            active_closures: &[],
            grip: None,
            stool_from: 0.0,
            stool_to: 0.0,
            has_board: false,
            has_floor: false,
            self_collision: true,
        };
        gpu_t.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
        cpu_t.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
    }
    // 顶点 1 初始刺过片 B 达 +4mm，经 Volino untangle 后应退回片 B 左侧（x1 < x_sheet_b）
    let sheet_b_x =
        (gpu_t.positions()[4][0] + gpu_t.positions()[5][0] + gpu_t.positions()[6][0]) / 3.0;
    assert!(
        gpu_t.positions()[1][0] < sheet_b_x,
        "Volino untangle 应将穿插内边退出三角形面: v1.x={:.5}, sheet_b.x={:.5}",
        gpu_t.positions()[1][0],
        sheet_b_x
    );
    let diff_t = max_position_diff(gpu_t.positions(), cpu_t.positions());
    assert!(
        diff_t < 2.0e-3,
        "Volino untangle CPU vs GPU 误差过大: {diff_t:.6} m"
    );
}

#[test]
fn solver_standing_snapshot_set_positions_and_reset_velocities_gpu_sync() {
    let (pos, uv, idx) = make_grid_mesh(5, 5, 0.025, [-0.05, 1.15, 0.0]);
    let n = pos.len();
    let tri_count = idx.len() / 3;
    let mut pinned = vec![false; n];
    pinned[0] = true;
    pinned[4] = true;

    let topo = build_cloth_topology(&ClothTopologyInput {
        index: &idx,
        cut_index: &idx,
        cut_uv: &uv,
        gather: &[],
        tri_stiffness: &vec![1.0; tri_count],
        folds: &[],
        cuff: &vec![false; n],
        pinned: &pinned,
        fasteners: &[],
        open_buttons: &[],
        overlap: &[],
        positions: &pos,
        collar_start: n,
        leash: &vec![0.0; n],
        backstop: &vec![100.0; n],
        grounded: false,
        fabric: ClothFabricSpec::default(),
    });

    let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
    let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
    let anchors = pos.clone();
    let normals = vec![[0.0, 0.0, 1.0]; n];
    let zero3 = vec![[0.0; 3]; n];
    let planes = vec![BodyContactPlane::default(); n];

    let run_frames = |g: &mut UnifiedClothSolver,
                      c: &mut UnifiedClothSolver,
                      anc: &[[f32; 3]],
                      frames: usize| {
        for _ in 0..frames {
            let step_in = ClothStepInput {
                dt: 1.0 / 60.0,
                substeps: DEFAULT_SUBSTEPS,
                anchors: anc,
                anchor_normals: &normals,
                carried: &zero3,
                slides: &zero3,
                push: &zero3,
                planes: &planes,
                active_closures: &[],
                grip: None,
                stool_from: 0.0,
                stool_to: 0.0,
                has_board: false,
                has_floor: false,
                self_collision: true,
            };
            g.step(&step_in);
            c.step(&step_in);
        }
    };

    run_frames(&mut gpu, &mut cpu, &anchors, 5);
    let snap_gpu = gpu.save_standing();
    let snap_cpu = cpu.save_standing();

    // 测试 set_positions + reset_velocities 同步回 GPU 缓冲区
    let shifted: Vec<[f32; 3]> = gpu
        .positions()
        .iter()
        .map(|p| [p[0], p[1], p[2] + 0.25])
        .collect();
    let shifted_anchors: Vec<[f32; 3]> =
        anchors.iter().map(|p| [p[0], p[1], p[2] + 0.25]).collect();
    gpu.set_positions(&shifted);
    cpu.set_positions(&shifted);
    gpu.reset_velocities(0.45);
    cpu.reset_velocities(0.45);
    run_frames(&mut gpu, &mut cpu, &shifted_anchors, 4);
    assert!(gpu.positions()[24][2] > 0.20);
    assert!(max_position_diff(gpu.positions(), cpu.positions()) < 1.0e-3);

    // 恢复站姿快照并继续步进，GPU 与 CPU 应回到原 z≈0 轨迹且高度一致
    gpu.restore_standing(&snap_gpu);
    cpu.restore_standing(&snap_cpu);
    assert!(gpu.velocities().iter().all(|v| v == &[0.0, 0.0, 0.0]));
    run_frames(&mut gpu, &mut cpu, &anchors, 4);
    assert!(gpu.positions()[24][2].abs() < 0.05);
    assert!(max_position_diff(gpu.positions(), cpu.positions()) < 1.0e-3);
}
