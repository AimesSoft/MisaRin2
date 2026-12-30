use super::mesh::upper_bone_parts;
use super::skeleton::set_dof_deg;
use super::*;
use crate::handref::types::{GarmentKind, HandRefCamera, ShirtFit, ShirtSleeve, UpperFigure};
use glam::Vec3;
use std::collections::HashMap;

fn quantize_pos(p: [f32; 3]) -> (i64, i64, i64) {
    (
        (p[0] as f64 * 1e5).round() as i64,
        (p[1] as f64 * 1e5).round() as i64,
        (p[2] as f64 * 1e5).round() as i64,
    )
}

fn assert_part_watertight(
    label: &str,
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    indices: &[u32],
) {
    assert!(!positions.is_empty(), "{label}: empty positions");
    assert_eq!(
        positions.len(),
        normals.len(),
        "{label}: normal count mismatch"
    );
    assert_eq!(indices.len() % 3, 0, "{label}: indices not multiple of 3");
    assert!(!indices.is_empty(), "{label}: empty indices");

    for (vi, (&p, &n)) in positions.iter().zip(normals.iter()).enumerate() {
        let pv = Vec3::from_array(p);
        let nv = Vec3::from_array(n);
        assert!(
            pv.is_finite() && nv.is_finite(),
            "{label}: non-finite at {vi}"
        );
        let len = nv.length();
        assert!(
            (len - 1.0).abs() < 1e-3,
            "{label}: non-unit normal at {vi}: len={len}"
        );
    }

    // 按几何坐标合并重合顶点（切口平面盖子与侧面拥有相同坐标但独立法线），验证每条有向边严格配对、无边界空洞
    let mut canon_map: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut next_id = 0u32;
    let canon: Vec<u32> = positions
        .iter()
        .map(|&p| {
            *canon_map.entry(quantize_pos(p)).or_insert_with(|| {
                let id = next_id;
                next_id += 1;
                id
            })
        })
        .collect();

    let mut edge_balance: HashMap<(u32, u32), i32> = HashMap::new();
    for tri in indices.chunks_exact(3) {
        let a = canon[tri[0] as usize];
        let b = canon[tri[1] as usize];
        let c = canon[tri[2] as usize];
        if a == b || b == c || c == a {
            continue;
        }
        for &(u, v) in &[(a, b), (b, c), (c, a)] {
            let (lo, hi, sign) = if u < v { (u, v, 1) } else { (v, u, -1) };
            *edge_balance.entry((lo, hi)).or_insert(0) += sign;
        }
    }
    assert!(
        !edge_balance.is_empty(),
        "{label}: no non-degenerate triangles"
    );
    let open_edges: usize = edge_balance.values().filter(|&&bal| bal != 0).count();
    assert_eq!(
        open_edges, 0,
        "{label}: mesh is not watertight! open/unbalanced edges = {open_edges}"
    );
}

#[test]
fn torso_upper_surface_nets_and_clip_caps_watertight_and_styled() {
    for kind in [UpperFigure::Male, UpperFigure::Female] {
        let fig = upper_figure(kind);
        let parts = upper_bone_parts(kind);
        // pelvis, chest, neck, shoulder-r, elbow-r, shoulder-l, elbow-l 共 7 块刚体骨骼网格
        assert_eq!(parts.len(), 7, "{kind:?} 应生成 7 块骨骼 Surface Nets 网格");
        for part in parts {
            let label = format!("{kind:?}-{}", TORSO_JOINTS[part.joint]);
            assert_part_watertight(
                &label,
                &part.local_positions,
                &part.local_normals,
                &part.indices,
            );
        }

        // 验证颈部切面 NECK_CUT 与大腿根切面 HIP_CUT 具有独立平面外法线封盖顶点
        let neck_part = parts.iter().find(|p| p.joint == JOINT_NECK).unwrap();
        let neck_cut_n = Vec3::new(0.0, 1.0, 0.15).normalize();
        let neck_cap_verts = neck_part
            .local_normals
            .iter()
            .filter(|&&n| Vec3::from_array(n).dot(neck_cut_n) > 0.9999)
            .count();
        assert!(
            neck_cap_verts >= 10,
            "{kind:?} 颈部切口应包含独立平面封盖顶点, 实际={neck_cap_verts}"
        );

        let pelvis_part = parts.iter().find(|p| p.joint == JOINT_PELVIS).unwrap();
        let pelvis_origin = fig.rest[JOINT_PELVIS];
        let hip_cap_verts = pelvis_part
            .local_positions
            .iter()
            .zip(pelvis_part.local_normals.iter())
            .filter(|&(&lp, &ln)| {
                let wp = pelvis_origin + Vec3::from_array(lp);
                (wp.y - 0.74).abs() < 1e-4 && Vec3::from_array(ln).dot(Vec3::NEG_Y) > 0.9999
            })
            .count();
        assert!(
            hip_cap_verts >= 20,
            "{kind:?} 胯部左右双腿切口应包含独立 -Y 法线平面封盖顶点, 实际={hip_cap_verts}"
        );

        let stand_angles = torso_angles_by_preset("akimbo").unwrap();
        let frames = torso_forward_kinematics(fig, &stand_angles, SupportMode::Disabled);
        let mesh = build_mannequin_mesh(BodyHalf::Upper, kind, &frames, None);
        assert_eq!(mesh.base_color, DRESS_FORM_COLOR);
        assert_eq!(mesh.fabric_finish, Some(DRESS_FORM_FINISH));
        assert!(mesh.positions.len() > 2500);
    }

    let lower_fig = lower_figure();
    let lower_angles = torso_angles_by_preset("upright").unwrap();
    let lower_frames = torso_forward_kinematics(lower_fig, &lower_angles, SupportMode::Stool);
    let lower_mesh =
        build_mannequin_mesh(BodyHalf::Lower, UpperFigure::Female, &lower_frames, None);
    assert_eq!(lower_mesh.base_color, DRESS_FORM_COLOR);
    assert_eq!(lower_mesh.fabric_finish, Some(DRESS_FORM_FINISH));
}

#[test]
fn torso_support_props_lathe_rounded_box_and_stand_in_front_seating() {
    let fig = lower_figure();

    // 1. 站姿仅渲染 96 段倒角圆台 FLOOR
    let upright_ang = torso_angles_by_preset("upright").unwrap();
    let mut standing = torso_forward_kinematics(fig, &upright_ang, SupportMode::Stool);
    assert_eq!(standing.stool, 0.0);
    let floor_meshes = build_support_prop_meshes(fig, &standing);
    assert_eq!(floor_meshes.len(), 1);
    let fm = &floor_meshes[0];
    assert_eq!(fm.base_color, DRESS_FORM_COLOR);
    assert_eq!(fm.fabric_finish, Some(DRESS_FORM_FINISH));

    // 2. 并腿坐（圆凳）与侧坐（长方形圆角坐板）法线方向与水密性核验
    for (preset, mode) in [
        ("kneesTogether", SupportMode::Stool),
        ("sit", SupportMode::Board),
    ] {
        let ang = torso_angles_by_preset(preset).unwrap();
        let seated = torso_forward_kinematics(fig, &ang, mode);
        assert!(seated.stool > 0.25, "{preset} 应升起凳子");
        assert_eq!(
            visible_stool_height(&seated, seated.stool),
            seated.stool,
            "{preset} 落座后腿部净空足够，应完整显示目标凳高"
        );

        let props = build_support_prop_meshes_with_target(fig, &seated, seated.stool);
        assert_eq!(props.len(), 1);
        let pm = &props[0];
        assert_eq!(pm.base_color, DRESS_FORM_COLOR);
        assert_eq!(pm.fabric_finish, Some(DRESS_FORM_FINISH));
        assert_part_watertight(
            &format!("props-{preset}"),
            &pm.positions,
            &pm.normals,
            &pm.indices,
        );

        // 检查所有非退化三角形的几何面法线均与顶点法线同向（无内外翻转）
        for tri in pm.indices.chunks_exact(3) {
            let p0 = Vec3::from_array(pm.positions[tri[0] as usize]);
            let p1 = Vec3::from_array(pm.positions[tri[1] as usize]);
            let p2 = Vec3::from_array(pm.positions[tri[2] as usize]);
            let fnrm = (p1 - p0).cross(p2 - p0);
            if fnrm.length_squared() < 1e-14 {
                continue;
            }
            let vnrm = Vec3::from_array(pm.normals[tri[0] as usize])
                + Vec3::from_array(pm.normals[tri[1] as usize])
                + Vec3::from_array(pm.normals[tri[2] as usize]);
            assert!(
                fnrm.dot(vnrm) > 0.0,
                "{preset}: 发现翻转三角形! fnrm={fnrm:?}, vnrm={vnrm:?}"
            );
        }
    }

    // 3. stand_in_front 与 interpolate_frames 入座插值防穿模核验
    let sit_ang = torso_angles_by_preset("kneesTogether").unwrap();
    let goal = torso_forward_kinematics(fig, &sit_ang, SupportMode::Stool);
    // 未前移（站在圆凳原位 z≈0）时，双腿占据凳位上方，visible_stool_height 必须为 0（隐藏圆凳防穿裙）
    assert_eq!(visible_stool_height(&standing, goal.stool), 0.0);
    let orig_pelvis_z = standing.p[JOINT_PELVIS].z;
    let forward = stand_in_front(&mut standing, &goal);
    assert!(forward > 0.05, "站姿应前移到圆凳前方, forward={forward}");
    assert!((standing.p[JOINT_PELVIS].z - (orig_pelvis_z + forward)).abs() < 1e-5);
    assert_eq!(standing.stool, goal.stool);
    // 移到凳前站定后，圆凳位于身后无腿遮挡，凳子在身后完整就位等待向后落座
    assert_eq!(visible_stool_height(&standing, goal.stool), goal.stool);

    let mid = interpolate_frames(fig, &standing, &goal, 0.5);
    let expected_mid_z = orig_pelvis_z + forward * 0.5;
    assert!(
        (mid.p[JOINT_PELVIS].z - expected_mid_z).abs() < 1e-4,
        "入座中途 pelvis.z 应平滑向后插值: got={}, expected={expected_mid_z}",
        mid.p[JOINT_PELVIS].z
    );
    assert!((mid.stool - goal.stool).abs() < 1e-4);
}

#[test]
fn torso_convex_gap_clear_shin_and_obstacle_sliding_reach() {
    // 1. GJK convex_gap 精度验证
    let cube_a = [
        Vec3::new(-0.10, 0.0, 0.0),
        Vec3::new(-0.04, 0.0, 0.0),
        Vec3::new(-0.04, 0.1, 0.0),
        Vec3::new(-0.04, 0.0, 0.1),
    ];
    let cube_b = [
        Vec3::new(0.04, 0.0, 0.0),
        Vec3::new(0.10, 0.0, 0.0),
        Vec3::new(0.04, 0.1, 0.0),
        Vec3::new(0.04, 0.0, 0.1),
    ];
    let gap = convex_gap(&cube_a, &cube_b);
    assert!((gap - 0.08).abs() < 1e-3, "间距应为 0.08m, got={gap}");

    let overlap_b = [Vec3::new(-0.06, 0.02, 0.02), Vec3::new(0.05, 0.0, 0.0)];
    assert_eq!(convex_gap(&cube_a, &overlap_b), 0.0);

    // 2. 屈膝外旋（踝比膝更靠中线）时内收单腿：closing_hip + clear_shin 自动内旋髋部让开小腿
    let lower = lower_figure();
    let mut bent = torso_angles_by_preset("upright").unwrap();
    set_dof_deg(&mut bent, JOINT_HIP_R, "forward", 75.0);
    set_dof_deg(&mut bent, JOINT_KNEE_R, "flexion", 95.0);
    set_dof_deg(&mut bent, JOINT_HIP_R, "rotation", -20.0);
    set_dof_deg(&mut bent, JOINT_HIP_L, "forward", 75.0);
    set_dof_deg(&mut bent, JOINT_KNEE_L, "flexion", 95.0);
    set_dof_deg(&mut bent, JOINT_HIP_L, "rotation", -10.0);
    set_dof_deg(&mut bent, JOINT_HIP_R, "sideways", 12.0);
    set_dof_deg(&mut bent, JOINT_HIP_L, "sideways", 6.0);

    let mut adduct = bent;
    set_dof_deg(&mut adduct, JOINT_HIP_R, "sideways", -18.0);
    assert!(closing_hip(lower, &bent, &adduct).is_some());
    let safe = approach_angles(lower, &bent, &adduct);
    let rot_idx = TORSO_DOFS
        .iter()
        .find(|d| d.joint == JOINT_HIP_R && d.key == "rotation")
        .unwrap()
        .index;
    assert!(
        safe[rot_idx] > bent[rot_idx],
        "屈膝内收大腿时 clear_shin 应自动增大髋旋转让出小腿: before={}, after={}",
        bent[rot_idx],
        safe[rot_idx]
    );
    let safe_clear = nearest_clearance(lower, &joint_frames(lower, &safe));
    assert!(
        safe_clear[0] >= -1e-4 && safe_clear[1] >= -1e-4,
        "approach_angles 后双腿不得穿透: {safe_clear:?}"
    );

    // 3. 上装直臂奇异规避（MIN_BEND）与躯干阻挡绕障滑动（SLIDES = 4）
    let upper = upper_figure(UpperFigure::Male);
    let handles = torso_handles(BodyHalf::Upper);
    let forearm_r = handles.iter().find(|h| h.joint == JOINT_ELBOW_R).unwrap();
    let zero = rest_torso_angles();
    let rest_f = joint_frames(upper, &zero);
    // 从完全伸直（flexion=0）往身前上方够，MIN_BEND=0.05 能立刻打破奇异弯肘到达目标
    let front_goal = rest_f.p[JOINT_ELBOW_R] + Vec3::new(0.0, 0.0, 0.24);
    let bent_res = reach(upper, forearm_r, &zero, &zero, front_goal, None);
    let bent_f = joint_frames(upper, &bent_res);
    assert!(
        bent_f.p[JOINT_WRIST_R].distance(front_goal) < 0.03,
        "直臂起步 IK 应顺利弯肘逼近目标, dist={}",
        bent_f.p[JOINT_WRIST_R].distance(front_goal)
    );

    // 目标穿过胸口内部时，reach 应沿躯干表面滑动且保持安全净空
    let stand = torso_angles_by_preset("stand").unwrap();
    let across_chest = Vec3::new(0.12, 1.15, -0.05);
    let slid = reach(upper, forearm_r, &stand, &stand, across_chest, None);
    let slid_clear = nearest_clearance(upper, &joint_frames(upper, &slid));
    assert!(
        slid_clear[0] >= -1e-4 && slid_clear[1] >= -1e-4,
        "躯干绕障 IK 后前臂不得穿入胸廓: {slid_clear:?}"
    );
    assert!(directly_clear(
        upper,
        &joint_frames(upper, &stand),
        &joint_frames(upper, &stand)
    ));
}

#[test]
fn torso_gizmo_slide_along_twist_ring_and_dashed_occlusion() {
    // 1. 构造一条侧对镜头折返重叠的 U 形折线（去程与回程仅相距 3px）：
    // 从去程 t = 1.0 拖动到 x = 40 时，slide_along(detour=2) 必须停留在去程分支 (t ≈ 2.0)，绝不跳到回程分支 (t ≈ 6.0)
    let folded_ring: Vec<[f32; 2]> = vec![
        [0.0, 0.0],
        [20.0, 0.0],
        [40.0, 0.0],
        [60.0, 0.0],
        [60.0, 3.0],
        [40.0, 3.0],
        [20.0, 3.0],
        [0.0, 3.0],
    ];
    let slid_t = slide_along(&folded_ring, 1.0, [40.0, 2.5], 2.0);
    assert!(
        (slid_t - 2.0).abs() < 0.25,
        "侧对重影圆环应留在当前前景分支 t≈2.0 而不跳到背面 t≈5.0, got={slid_t}"
    );

    // 2. ring_through 72 段闭合圆环与遮挡虚线/箭头头覆盖层验证
    let fig = upper_figure(UpperFigure::Female);
    let angles = torso_angles_by_preset("twist").unwrap();
    let frames = torso_forward_kinematics(fig, &angles, SupportMode::Disabled);
    let mut body = BodyShape::new(fig, 0.0);
    body.set_pose(&frames);

    let handles = torso_handles(BodyHalf::Upper);
    let chest_handle = handles.iter().find(|h| h.joint == JOINT_CHEST).unwrap();
    let eye_body = Vec3::new(0.0, 1.2, 2.2);
    let carried = dragged_point(fig, chest_handle, &angles, 4, eye_body, None);
    let ring = ring_through(fig, carried, &angles, None);
    assert_eq!(ring.line.len(), RING_POINTS + 1);
    assert!(ring.line[0].distance(ring.line[RING_POINTS]) < 1e-5);

    let cam = HandRefCamera {
        eye: [0.0, 0.02, 0.95],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        fov_deg: 35.0,
    };
    let ov = build_torso_gizmo_overlay(
        &cam,
        800,
        600,
        fig,
        &frames,
        &angles,
        Some(JOINT_CHEST),
        None,
        None,
        None,
        Some(&body),
    );
    assert!(
        ov.polylines.iter().any(|p| p.dashed),
        "绕到躯干背面的圆环/圆弧段应生成 dashed=true 虚线折线"
    );
    assert!(
        ov.polylines
            .iter()
            .any(|p| !p.dashed && (p.width - 3.5).abs() < 1e-3),
        "应包含 width=3.5 的加粗 grip 可拖动弧段"
    );
}

#[test]
fn torso_garment_framing_points_upper_and_lower_skirt_spread() {
    // 1. 上装大衣取景：包含下摆最低点 y = 0.66 -> scene y = (0.66 - 1.17) * 0.4 = -0.204
    let male = upper_figure(UpperFigure::Male);
    let stand = torso_angles_by_preset("stand").unwrap();
    let u_frames = torso_forward_kinematics(male, &stand, SupportMode::Disabled);
    let coat_spec = GarmentFramingSpec::from_garment_options(
        GarmentKind::Coat,
        UpperFigure::Male,
        ShirtFit::Regular,
        ShirtSleeve::Long,
        None,
    );
    let coat_pts = garment_framing_points(&u_frames, &coat_spec);
    let min_y = coat_pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    let expected_coat_hem_y = (0.66 - male.center.y) * TORSO_SCALE;
    assert!(
        (min_y - expected_coat_hem_y).abs() < 1e-4,
        "大衣下摆取景最低点应等于场景空间 hem_y: got={min_y}, expected={expected_coat_hem_y}"
    );

    // 2. 下装长圆裙（length = 0.86）：站姿 drop = 1.06 - 0.034 = 1.026 > 0.86 不铺地；深蹲时骨盆下降触发 24 点落地圆环
    let lower = lower_figure();
    let upright = torso_angles_by_preset("upright").unwrap();
    let squat = torso_angles_by_preset("squat").unwrap();
    let f_upright = torso_forward_kinematics(lower, &upright, SupportMode::Disabled);
    let f_squat = torso_forward_kinematics(lower, &squat, SupportMode::Disabled);

    let skirt_spec = GarmentFramingSpec::from_garment_options(
        GarmentKind::Skirt,
        UpperFigure::Female,
        ShirtFit::Regular,
        ShirtSleeve::Long,
        None,
    );
    let trousers_spec = GarmentFramingSpec::from_garment_options(
        GarmentKind::Trousers,
        UpperFigure::Female,
        ShirtFit::Regular,
        ShirtSleeve::Long,
        None,
    );

    let pts_upright = garment_framing_points(&f_upright, &skirt_spec);
    let pts_squat_skirt = garment_framing_points(&f_squat, &skirt_spec);
    let pts_squat_trousers = garment_framing_points(&f_squat, &trousers_spec);

    assert_eq!(
        pts_squat_skirt.len(),
        pts_upright.len() + 24,
        "深蹲长裙应额外追加 24 个落地裙摆圆环取景点"
    );
    assert_eq!(
        pts_squat_trousers.len(),
        pts_upright.len(),
        "西裤深蹲不应追加裙摆落地圆环"
    );

    let ground_y_scene = (0.0 - lower.center.y) * TORSO_SCALE;
    for p in &pts_squat_skirt[pts_upright.len()..] {
        assert!((p[1] - ground_y_scene).abs() < 1e-5);
    }
}
