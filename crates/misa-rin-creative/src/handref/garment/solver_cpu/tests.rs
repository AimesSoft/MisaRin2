use super::*;
use crate::handref::garment::torso::{
    BodyHalf, BodyShape, STOOL_Z, SupportMode, figure_for, rest_torso_angles,
    torso_forward_kinematics,
};
use crate::handref::types::UpperFigure;

#[test]
fn solver_constants_and_time_stepping_match_handref() {
    assert!((SUBSTEP_DT - 1.0 / 600.0).abs() < 1e-9);
    assert_eq!(MAX_SUBSTEPS, 12);
    assert_eq!(DEFAULT_SUBSTEPS, 10);
    assert_eq!(compute_substeps(1.0 / 60.0), 10);
    assert_eq!(compute_substeps(0.1), 12);
    assert!((step_duration(1.0 / 60.0) - 10.0 / 600.0).abs() < 1e-7);
    assert!((INTERNAL_DAMPING - 0.30).abs() < 1e-7);
    assert!((COMPRESSION_COMPLIANCE - 0.40).abs() < 1e-7);
    assert!((SHANK_LENGTH - 0.0014).abs() < 1e-7);
    assert_eq!(RELEASE_STEPS, 240);
    assert!((RELEASE_FORCE - 0.045).abs() < 1e-7);
    assert!((compute_drag(1.2, SUBSTEP_DT) - (1.0 - 1.2 * SUBSTEP_DT)).abs() < 1e-7);
    assert_eq!(compute_drag(1000.0, 0.01), 0.0);
}

#[test]
fn solver_topology_woven_elements_directional_warp_lined_and_folds() {
    // 3 个相连三角形（5 个 3D 顶点，其中 Tri0 与 Tri1 在 2D 裁片相连但衬布刚度不同，
    // Tri1 与 Tri2 通过缝线拼接且处于 collar_start 之上并带折角）：
    // Tri0: (0, 1, 2)  tri_stiffness = 4.0
    // Tri1: (1, 3, 2)  tri_stiffness = 1.0, fold along (1, 2)
    // Tri2: (3, 4, 2)  seam along (3, 2) (different cut_index), v4 >= collar_start (= 4)
    let positions = vec![
        [0.00, 0.00, 0.00], // 0
        [0.04, 0.00, 0.00], // 1
        [0.00, 0.04, 0.00], // 2
        [0.04, 0.04, 0.00], // 3
        [0.06, 0.04, 0.02], // 4 (angled collar flap)
    ];
    let index = vec![0, 1, 2, 1, 3, 2, 3, 4, 2];
    // Tri0 & Tri1 share cut vertices 0..4; Tri2 is a separate cut piece (cut vertices 4, 5, 6) -> seam on edge (2, 3)
    let cut_uv = vec![
        [0.00, 0.00], // cut 0 -> v0
        [0.04, 0.00], // cut 1 -> v1
        [0.00, 0.04], // cut 2 -> v2
        [0.04, 0.04], // cut 3 -> v3
        [0.04, 0.04], // cut 4 -> v3 (piece 2)
        [0.08, 0.04], // cut 5 -> v4 (piece 2)
        [0.00, 0.04], // cut 6 -> v2 (piece 2)
    ];
    let cut_index = vec![0, 1, 2, 1, 3, 2, 4, 5, 6];
    let gather: &[f32] = &[];
    let tri_stiffness = vec![4.0, 1.0, 1.0];
    let folds = vec![(1u32, 2u32, -0.6f32)];
    let cuff = vec![false; 5];
    let pinned = vec![true, false, false, false, false];
    let fasteners = vec![ClothFastener::standard(3, 1, 0, 2, 0, 2, 2, 0)];
    let open_buttons = vec![3u32];
    let overlap = vec![1u32];
    let leash = vec![0.0; 5];
    let backstop = vec![100.0; 5];

    let woven_fabric = ClothFabricSpec {
        density: 0.15,
        stretch_compliance: None,
        weave: Some(WeaveSpec {
            weft: 900.0,
            warp: 1400.0,
            shear: 85.0,
        }),
        warp_compression: 1.0,
        compression_compliance: COMPRESSION_COMPLIANCE,
        rigidity: 4.5e-5,
        sharpness: 0.7,
        thickness: 0.0012,
        friction: 0.3,
        damping: 1.2,
    };

    let topo_woven = build_cloth_topology(&ClothTopologyInput {
        index: &index,
        cut_index: &cut_index,
        cut_uv: &cut_uv,
        gather: &gather,
        tri_stiffness: &tri_stiffness,
        folds: &folds,
        cuff: &cuff,
        pinned: &pinned,
        fasteners: &fasteners,
        open_buttons: &open_buttons,
        overlap: &overlap,
        positions: &positions,
        collar_start: 4,
        leash: &leash,
        backstop: &backstop,
        grounded: false,
        fabric: woven_fabric,
    });

    assert_eq!(topo_woven.weave_elements.len(), 3);
    assert!(!topo_woven.weave_groups.is_empty());
    // 每个独立分组内任意两个机织三角形不得共享自由顶点
    for g in &topo_woven.weave_groups {
        let mut seen = HashSet::new();
        for elem in &topo_woven.weave_elements[g.start..g.start + g.count] {
            for &vid in &elem.ids {
                if !pinned[vid as usize] {
                    assert!(
                        seen.insert(vid),
                        "同一 weave_group 内出现了共享自由顶点 {vid}"
                    );
                }
            }
            // 形函数梯度之和恒为 0
            let sum_du: f32 = elem.du.iter().sum();
            let sum_dv: f32 = elem.dv.iter().sum();
            assert!(sum_du.abs() < 1e-5);
            assert!(sum_dv.abs() < 1e-5);
        }
    }
    // Tri0 形函数梯度在正交局部 UV 下应精确恢复 u=(1,0,0), v=(0,1,0)
    let tri0 = topo_woven
        .weave_elements
        .iter()
        .find(|e| e.ids == [0, 1, 2])
        .expect("应包含 Tri0 机织单元");
    let a = Vec3::from_array(positions[0]);
    let b = Vec3::from_array(positions[1]);
    let c = Vec3::from_array(positions[2]);
    let u_vec = (b - a) * tri0.du[1] + (c - a) * tri0.du[2];
    let v_vec = (b - a) * tri0.dv[1] + (c - a) * tri0.dv[2];
    assert!((u_vec - Vec3::X).length() < 1e-5);
    assert!((v_vec - Vec3::Y).length() < 1e-5);

    // 检验铰链：机织衬布与无衬交界 (1, 2) 采用面积加权调和平均 2 / (1/4 + 1/1) = 1.6，
    // 故 yield_mult == lined * FOLD_YIELD == 32.0，且 rest_angle == -fold == +0.6
    assert_eq!(topo_woven.hinges.len(), 2);
    let fold_hinge = topo_woven
        .hinges
        .iter()
        .find(|h| (h.e0 == 1 && h.e1 == 2) || (h.e0 == 2 && h.e1 == 1))
        .expect("应包含 (1,2) 熨痕铰链");
    assert!((fold_hinge.yield_mult - 1.6 * FOLD_YIELD).abs() < 1e-4);
    assert!((fold_hinge.rest_angle - 0.6).abs() < 1e-5);

    // 缝线 + 翻领铰链 (2, 3)：w0/w1 中含顶点 4 >= collar_start，故 rest_angle 非零，等于初始二面角
    let seam_hinge = topo_woven
        .hinges
        .iter()
        .find(|h| (h.e0 == 2 && h.e1 == 3) || (h.e0 == 3 && h.e1 == 2))
        .expect("应包含 (2,3) 缝线翻领铰链");
    assert!(seam_hinge.rest_angle.abs() > 0.1);

    // rest_pos.w：叠层点 v1 为 0.0，解开纽扣点 v3 为 -(BUTTON_THICKNESS + SHANK_LENGTH)
    assert_eq!(topo_woven.rest_pos[1][3], 0.0);
    assert!((topo_woven.rest_pos[3][3] - (-(BUTTON_THICKNESS + SHANK_LENGTH))).abs() < 1e-6);

    // 检验非机织西裤面料经向受压柔度分解（warp_compression = 12.5）与纽扣附加质量
    let wool_fabric = ClothFabricSpec {
        weave: None,
        stretch_compliance: Some(1.0e-6),
        warp_compression: 12.5,
        ..woven_fabric
    };
    let topo_wool = build_cloth_topology(&ClothTopologyInput {
        index: &index,
        cut_index: &cut_index,
        cut_uv: &cut_uv,
        gather: &gather,
        tri_stiffness: &tri_stiffness,
        folds: &[],
        cuff: &cuff,
        pinned: &pinned,
        fasteners: &[],
        open_buttons: &[],
        overlap: &[],
        positions: &positions,
        collar_start: 5,
        leash: &leash,
        backstop: &backstop,
        grounded: false,
        fabric: wool_fabric,
    });
    assert!(topo_wool.weave_elements.is_empty());
    // 顶点 3 在有纽扣时质量更大（inv_mass 更小）
    let mass_with_btn = 1.0 / topo_woven.inv_mass[3];
    let mass_no_btn = 1.0 / topo_wool.inv_mass[3];
    assert!((mass_with_btn - mass_no_btn - BUTTON_MASS).abs() < 1e-6);

    // 水平纬向边 (0, 1) dv=0 -> compression=1 -> stiffness = 4.0 / 1.0 = 4.0
    // 竖直经向边 (0, 2) du=0 -> compression=12.5 -> stiffness = 4.0 / 12.5 = 0.32
    let weft_edge = topo_wool
        .edges
        .iter()
        .find(|e| (e.v0 == 0 && e.v1 == 1) || (e.v0 == 1 && e.v1 == 0))
        .unwrap();
    let warp_edge = topo_wool
        .edges
        .iter()
        .find(|e| (e.v0 == 0 && e.v1 == 2) || (e.v0 == 2 && e.v1 == 0))
        .unwrap();
    assert!((weft_edge.stiffness - 4.0).abs() < 1e-4);
    assert!((warp_edge.stiffness - 4.0 / 12.5).abs() < 1e-4);
}

#[test]
fn solver_body_contacts_lead_and_support() {
    let fig = figure_for(BodyHalf::Upper, UpperFigure::Male);
    let angles0 = rest_torso_angles();
    let frames0 = torso_forward_kinematics(fig, &angles0, SupportMode::Stool);
    let mut body = BodyShape::new(fig, 0.0015);
    body.set_pose(&frames0);

    // 推动胸部前倾，制造非静止人台扫掠
    let mut angles1 = angles0;
    angles1[2] = 0.12;
    let frames1 = torso_forward_kinematics(fig, &angles1, SupportMode::Stool);
    body.set_pose(&frames1);

    let chest_pos = frames0.p[2];
    let probe = [chest_pos.x, chest_pos.y + 0.08, chest_pos.z + 0.11];
    let positions = vec![probe];
    let velocities = vec![[0.0, 0.0, -0.5]];
    let pinned = vec![false];

    let mut bc = BodyContacts::new(&pinned, 0.002, 0.003);
    bc.find(&body, &positions, &velocities, 1.0 / 60.0, GRIP_SPEED);

    // 手动验证 lead：当切平面向 +Z 扫掠 0.01m 而 carried 为 0 时，lead 会补齐 +Z 法向扫掠分量
    bc.planes[0] = BodyContactPlane {
        normal: [0.0, 0.0, 1.0],
        offset: -0.10,
        sweep: [0.0, 0.0, 0.012],
        active: true,
        mask: 1,
    };
    let mut carried_frame = vec![[0.0, 0.0, 0.002]];
    bc.lead(&mut carried_frame);
    assert!((carried_frame[0][2] - 0.012).abs() < 1e-6);

    // 验证 support：地面附近 (y = 0.02 < SUPPORT_RANGE = 0.09) 且锚点下移时自动分配向上支撑缓冲
    let floor_pts = vec![[0.0, 0.022, 0.0], [0.0, 0.45, STOOL_Z]];
    let mut carried_sub = vec![[0.0, -0.002, 0.0], [0.0, 0.0, 0.0]];
    support_carried_per_substep(&floor_pts, &mut carried_sub, 10, 0.002, 0.44, 0.03, false);
    assert!(
        carried_sub[0][1] > -0.002,
        "近地面下坠顶点应获得地面向上支撑补偿"
    );
    assert!(
        carried_sub[1][1] > 0.0,
        "圆凳上方过渡区顶点在凳面上升时应获得向上抬升补偿"
    );
}
