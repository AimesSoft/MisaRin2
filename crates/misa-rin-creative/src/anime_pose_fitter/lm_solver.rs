use std::collections::{HashMap, HashSet};

use glam::{DMat4, DQuat, DVec2, DVec3, DVec4, EulerRot, Mat4, Quat, Vec3};

use crate::anime_pose::{
    ANIME_BONE_DOF_SPECS, ANIME_POSE_BONE_NAMES, AnimeCustomPose, AnimePoseAsset,
    AnimePoseRenderParams,
};
use crate::handref::photo_pose::fitter::solve_least_squares;
use super::init_pose::{
    CameraOrientationEstimate, estimate_head_world_delta, pair_vis_weight,
    relaxed_natural_prior_pose, safe_norm_d, vis_weight,
};
use super::*;

// ============================================================================
// 3. 阶段 2：纯 f64 紧凑正向运动学 + 有界 Levenberg–Marquardt 联合优化
// ============================================================================

#[derive(Debug, Clone)]
struct FkNode64 {
    parent: Option<usize>,
    bone_idx: Option<usize>,
    is_limb: bool,
    rest_translation: DVec3,
    rest_scale: DVec3,
    neutral_local_rotation: DQuat,
    neutral_parent_world_quat: DQuat,
    neutral_parent_world_quat_inv: DQuat,
    neutral_world_quat_inv: DQuat,
}

#[derive(Debug, Clone)]
struct CompactFk64 {
    nodes: Vec<FkNode64>,
    bone_slot: [Option<usize>; 19],
    head_local_offset: DVec3,
}

impl CompactFk64 {
    fn from_asset(asset: &AnimePoseAsset) -> Self {
        let mut needed: HashSet<usize> = HashSet::new();
        let mut bone_orig = [None; 19];
        for (bi, &name) in ANIME_POSE_BONE_NAMES.iter().enumerate() {
            if let Some(ni) = asset.find_node_index(name) {
                bone_orig[bi] = Some(ni);
                let mut cur = Some(ni);
                while let Some(idx) = cur {
                    if !needed.insert(idx) {
                        break;
                    }
                    cur = asset.node_parent_index(idx);
                }
            }
        }

        // 拓扑排序（父在前、子在后）
        let mut order: Vec<usize> = Vec::with_capacity(needed.len());
        let mut visited: HashSet<usize> = HashSet::with_capacity(needed.len());
        fn dfs(
            ni: usize,
            asset: &AnimePoseAsset,
            needed: &HashSet<usize>,
            visited: &mut HashSet<usize>,
            order: &mut Vec<usize>,
        ) {
            if !needed.contains(&ni) || !visited.insert(ni) {
                return;
            }
            if let Some(p) = asset.node_parent_index(ni) {
                dfs(p, asset, needed, visited, order);
            }
            order.push(ni);
        }
        let mut sorted_needed: Vec<usize> = needed.iter().copied().collect();
        sorted_needed.sort_unstable();
        for ni in sorted_needed {
            dfs(ni, asset, &needed, &mut visited, &mut order);
        }

        let mut orig_to_compact: HashMap<usize, usize> = HashMap::with_capacity(order.len());
        for (ci, &oi) in order.iter().enumerate() {
            orig_to_compact.insert(oi, ci);
        }

        let mut bone_slot = [None; 19];
        let mut orig_bone_idx: HashMap<usize, usize> = HashMap::with_capacity(19);
        for (bi, oi_opt) in bone_orig.iter().enumerate() {
            if let Some(oi) = oi_opt {
                if let Some(&ci) = orig_to_compact.get(oi) {
                    bone_slot[bi] = Some(ci);
                    orig_bone_idx.insert(*oi, bi);
                }
            }
        }

        let mut nodes = Vec::with_capacity(order.len());
        for &oi in &order {
            let info = asset
                .node_neutral_info(oi)
                .expect("compact FK node must exist in asset");
            let parent = info
                .parent_index
                .and_then(|pi| orig_to_compact.get(&pi).copied());
            let bone_idx = orig_bone_idx.get(&oi).copied();
            let is_limb = bone_idx
                .map(|bi| ANIME_BONE_DOF_SPECS[bi].is_limb)
                .unwrap_or(false);
            let npwq = quat_to_dquat(info.neutral_parent_world_quat);
            let nwq = quat_to_dquat(info.neutral_world_quat);
            nodes.push(FkNode64 {
                parent,
                bone_idx,
                is_limb,
                rest_translation: info.rest_translation.as_dvec3(),
                rest_scale: info.rest_scale.as_dvec3(),
                neutral_local_rotation: quat_to_dquat(info.neutral_local_rotation),
                neutral_parent_world_quat: npwq,
                neutral_parent_world_quat_inv: npwq.conjugate(),
                neutral_world_quat_inv: nwq.conjugate(),
            });
        }

        let ho = asset.meta.head_local_offset_gltf;
        Self {
            nodes,
            bone_slot,
            head_local_offset: DVec3::new(ho[0] as f64, ho[1] as f64, ho[2] as f64),
        }
    }

    fn evaluate(
        &self,
        eulers_rad: &[[f64; 3]; 19],
        world_mats: &mut [DMat4],
        world_pos: &mut [DVec3],
        world_rot: &mut [DQuat],
    ) {
        for (i, node) in self.nodes.iter().enumerate() {
            let rot = if let Some(bi) = node.bone_idx {
                let [rx, ry, rz] = eulers_rad[bi];
                let delta_neutral = anatomical_bone_quat_d(node.is_limb, rx, ry, rz);
                let delta_local = node.neutral_parent_world_quat_inv
                    * delta_neutral
                    * node.neutral_parent_world_quat;
                (delta_local * node.neutral_local_rotation).normalize()
            } else {
                node.neutral_local_rotation
            };

            let local_mat =
                DMat4::from_scale_rotation_translation(node.rest_scale, rot, node.rest_translation);
            let (wm, wr) = match node.parent {
                Some(p) => (world_mats[p] * local_mat, (world_rot[p] * rot).normalize()),
                None => (local_mat, rot),
            };
            world_mats[i] = wm;
            world_pos[i] = wm.w_axis.truncate();
            world_rot[i] = wr;
        }
    }

    #[inline]
    fn bone_pos(&self, world_pos: &[DVec3], bone_idx: usize) -> Option<DVec3> {
        self.bone_slot[bone_idx].map(|ci| world_pos[ci])
    }

    #[inline]
    fn bone_world_delta(&self, world_rot: &[DQuat], bone_idx: usize) -> Option<DQuat> {
        self.bone_slot[bone_idx]
            .map(|ci| (world_rot[ci] * self.nodes[ci].neutral_world_quat_inv).normalize())
    }

    #[inline]
    fn head_center_pos(&self, world_mats: &[DMat4]) -> Option<DVec3> {
        self.bone_slot[BONE_HEAD].map(|ci| world_mats[ci].transform_point3(self.head_local_offset))
    }
}

#[inline]
fn quat_to_dquat(q: Quat) -> DQuat {
    DQuat::from_xyzw(q.x as f64, q.y as f64, q.z as f64, q.w as f64).normalize()
}

#[inline]
fn mat4_to_dmat4(m: &Mat4) -> DMat4 {
    DMat4::from_cols_array(&m.to_cols_array().map(|v| v as f64))
}

#[inline]
fn anatomical_bone_quat_d(is_limb: bool, rx: f64, ry: f64, rz: f64) -> DQuat {
    if is_limb {
        DQuat::from_euler(EulerRot::XZY, rx, rz, ry)
    } else {
        DQuat::from_euler(EulerRot::YXZ, ry, rx, rz)
    }
}

#[inline]
fn project_world_point_d(
    world_pt: DVec3,
    view: &DMat4,
    proj: &DMat4,
    width: f64,
    height: f64,
) -> Option<DVec2> {
    let view_pos = view.transform_point3(world_pt);
    let cam_depth = -view_pos.z;
    if cam_depth <= 0.02 {
        return None;
    }
    let clip = *proj * DVec4::new(view_pos.x, view_pos.y, view_pos.z, 1.0);
    if clip.w <= 1e-6 {
        return None;
    }
    let inv_w = 1.0 / clip.w;
    let ndc_x = clip.x * inv_w;
    let ndc_y = clip.y * inv_w;
    let sx = (ndc_x * 0.5 + 0.5) * width;
    let sy = (0.5 - ndc_y * 0.5) * height;
    if !sx.is_finite() || !sy.is_finite() {
        return None;
    }
    Some(DVec2::new(sx, sy))
}

#[derive(Debug, Clone, Copy)]
enum RigPointRef {
    Bone(usize),
    HeadCenter,
}

#[derive(Debug, Clone, Copy)]
struct Dir3dTerm {
    start: RigPointRef,
    end: RigPointRef,
    target_dir: DVec3,
    weight: f64,
}

#[derive(Debug, Clone, Copy)]
struct BoneAxis3dTerm {
    bone_idx: usize,
    local_axis: DVec3,
    target_dir: DVec3,
    weight: f64,
}

#[derive(Debug, Clone, Copy)]
struct Dir2dTerm {
    start: RigPointRef,
    end: RigPointRef,
    target_dir: DVec2,
    weight: f64,
}

fn extract_2d_square_pixels(
    detected: &DetectedBodyPose,
    image_dims: Option<(u32, u32)>,
) -> ([[f64; 2]; 33], f64, f64, bool) {
    let (img_w, img_h) = match image_dims {
        Some((w, h)) if w > 0 && h > 0 => (w as f64, h as f64),
        _ => (512.0, 640.0),
    };

    // 检查 landmarks_px 是否有效非零
    let mut px_min = DVec2::splat(f64::INFINITY);
    let mut px_max = DVec2::splat(f64::NEG_INFINITY);
    for p in &detected.landmarks_px {
        if p[0].is_finite() && p[1].is_finite() {
            let v = DVec2::new(p[0] as f64, p[1] as f64);
            px_min = px_min.min(v);
            px_max = px_max.max(v);
        }
    }
    if px_min.is_finite() && px_max.is_finite() && (px_max - px_min).length() > 4.0 {
        let mut pts = [[0.0f64; 2]; 33];
        for i in 0..33 {
            pts[i] = [
                detected.landmarks_px[i][0] as f64,
                detected.landmarks_px[i][1] as f64,
            ];
        }
        return (pts, img_w, img_h, true);
    }

    // 回退检查 landmarks_2d_norm
    let mut n_min = DVec2::splat(f64::INFINITY);
    let mut n_max = DVec2::splat(f64::NEG_INFINITY);
    for p in &detected.landmarks_2d_norm {
        if p[0].is_finite() && p[1].is_finite() {
            let v = DVec2::new(p[0] as f64, p[1] as f64);
            n_min = n_min.min(v);
            n_max = n_max.max(v);
        }
    }
    if n_min.is_finite() && n_max.is_finite() && (n_max - n_min).length() > 0.02 {
        let mut pts = [[0.0f64; 2]; 33];
        for i in 0..33 {
            pts[i] = [
                detected.landmarks_2d_norm[i][0] as f64 * img_w,
                detected.landmarks_2d_norm[i][1] as f64 * img_h,
            ];
        }
        return (pts, img_w, img_h, true);
    }

    ([[0.0; 2]; 33], img_w, img_h, false)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn refine_pose_with_bounded_lm(
    asset: &AnimePoseAsset,
    pose: &mut AnimeCustomPose,
    detected: &DetectedBodyPose,
    world_pts: &[Vec3; 33],
    vis: &[f32; 33],
    cam_est: CameraOrientationEstimate,
    image_dims: Option<(u32, u32)>,
    align_camera: bool,
) {
    let fk = CompactFk64::from_asset(asset);
    if fk.nodes.is_empty() {
        return;
    }

    // 1. 按 ANIME_BONE_DOF_SPECS 激活轴构建优化参数向量（单位：弧度）与严格盒式上下界
    let mut param_map: Vec<(usize, usize)> = Vec::with_capacity(51);
    let mut lower: Vec<f64> = Vec::with_capacity(51);
    let mut upper: Vec<f64> = Vec::with_capacity(51);
    let mut params: Vec<f64> = Vec::with_capacity(51);

    let mut base_eulers_rad = [[0.0f64; 3]; 19];
    for (bi, spec) in ANIME_BONE_DOF_SPECS.iter().enumerate() {
        let degs = pose.bone_eulers[bi];
        for ax in 0..3 {
            let lo = (spec.min_deg[ax] as f64).to_radians();
            let hi = (spec.max_deg[ax] as f64).to_radians();
            let val = (degs[ax] as f64).to_radians().clamp(lo, hi);
            base_eulers_rad[bi][ax] = val;
            if spec.active_axes[ax] && fk.bone_slot[bi].is_some() {
                param_map.push((bi, ax));
                lower.push(lo);
                upper.push(hi);
                params.push(val);
            }
        }
    }
    if params.is_empty() {
        return;
    }

    // 2. 构建尺度无关 3D 单位骨骼方向残差项
    let mid_hip_3d = ((world_pts[LM_LEFT_HIP] + world_pts[LM_RIGHT_HIP]) * 0.5).as_dvec3();
    let mid_sh_3d = ((world_pts[LM_LEFT_SHOULDER] + world_pts[LM_RIGHT_SHOULDER]) * 0.5).as_dvec3();
    let mid_ear_3d = ((world_pts[LM_LEFT_EAR] + world_pts[LM_RIGHT_EAR]) * 0.5).as_dvec3();
    let hip_vis = vis[LM_LEFT_HIP].min(vis[LM_RIGHT_HIP]);
    let sh_vis = vis[LM_LEFT_SHOULDER].min(vis[LM_RIGHT_SHOULDER]);
    let torso_vis = hip_vis.min(sh_vis);

    let mut dir3d_terms: Vec<Dir3dTerm> = Vec::with_capacity(20);
    let mut push_dir3d = |start: RigPointRef, end: RigPointRef, v: DVec3, w: f64| {
        if w > 1e-4 {
            if let Some(d) = safe_norm_d(v) {
                dir3d_terms.push(Dir3dTerm {
                    start,
                    end,
                    target_dir: d,
                    weight: w,
                });
            }
        }
    };

    // 躯干与骨盆/肩线
    push_dir3d(
        RigPointRef::Bone(BONE_HIPS),
        RigPointRef::Bone(BONE_CHEST),
        mid_sh_3d - mid_hip_3d,
        2.4 * vis_weight(torso_vis) as f64,
    );
    push_dir3d(
        RigPointRef::Bone(BONE_UPPER_LEG_R),
        RigPointRef::Bone(BONE_UPPER_LEG_L),
        (world_pts[LM_LEFT_HIP] - world_pts[LM_RIGHT_HIP]).as_dvec3(),
        2.2 * vis_weight(hip_vis) as f64,
    );
    push_dir3d(
        RigPointRef::Bone(BONE_UPPER_ARM_R),
        RigPointRef::Bone(BONE_UPPER_ARM_L),
        (world_pts[LM_LEFT_SHOULDER] - world_pts[LM_RIGHT_SHOULDER]).as_dvec3(),
        2.2 * vis_weight(sh_vis) as f64,
    );
    push_dir3d(
        RigPointRef::Bone(BONE_HIPS),
        RigPointRef::Bone(BONE_UPPER_ARM_L),
        world_pts[LM_LEFT_SHOULDER].as_dvec3() - mid_hip_3d,
        1.35 * pair_vis_weight(hip_vis, vis[LM_LEFT_SHOULDER]) as f64,
    );
    push_dir3d(
        RigPointRef::Bone(BONE_HIPS),
        RigPointRef::Bone(BONE_UPPER_ARM_R),
        world_pts[LM_RIGHT_SHOULDER].as_dvec3() - mid_hip_3d,
        1.35 * pair_vis_weight(hip_vis, vis[LM_RIGHT_SHOULDER]) as f64,
    );

    // 胸腔 -> 头部中心（颈部倾角）
    let ear_vis = vis[LM_LEFT_EAR].min(vis[LM_RIGHT_EAR]);
    if ear_vis > 0.20 {
        push_dir3d(
            RigPointRef::Bone(BONE_CHEST),
            RigPointRef::HeadCenter,
            mid_ear_3d - mid_sh_3d,
            1.45 * pair_vis_weight(sh_vis, ear_vis) as f64,
        );
    }

    // 左臂 / 右臂 / 左腿 / 右腿（上段 + 下段 + 弦方向）
    let limb_3d_specs: [(usize, usize, usize, usize, usize, usize); 4] = [
        (
            BONE_UPPER_ARM_L,
            BONE_LOWER_ARM_L,
            BONE_HAND_L,
            LM_LEFT_SHOULDER,
            LM_LEFT_ELBOW,
            LM_LEFT_WRIST,
        ),
        (
            BONE_UPPER_ARM_R,
            BONE_LOWER_ARM_R,
            BONE_HAND_R,
            LM_RIGHT_SHOULDER,
            LM_RIGHT_ELBOW,
            LM_RIGHT_WRIST,
        ),
        (
            BONE_UPPER_LEG_L,
            BONE_LOWER_LEG_L,
            BONE_FOOT_L,
            LM_LEFT_HIP,
            LM_LEFT_KNEE,
            LM_LEFT_ANKLE,
        ),
        (
            BONE_UPPER_LEG_R,
            BONE_LOWER_LEG_R,
            BONE_FOOT_R,
            LM_RIGHT_HIP,
            LM_RIGHT_KNEE,
            LM_RIGHT_ANKLE,
        ),
    ];
    for &(b_up, b_lo, b_end, lm_up, lm_lo, lm_end) in &limb_3d_specs {
        push_dir3d(
            RigPointRef::Bone(b_up),
            RigPointRef::Bone(b_lo),
            (world_pts[lm_lo] - world_pts[lm_up]).as_dvec3(),
            2.6 * pair_vis_weight(vis[lm_up], vis[lm_lo]) as f64,
        );
        push_dir3d(
            RigPointRef::Bone(b_lo),
            RigPointRef::Bone(b_end),
            (world_pts[lm_end] - world_pts[lm_lo]).as_dvec3(),
            2.6 * pair_vis_weight(vis[lm_lo], vis[lm_end]) as f64,
        );
        push_dir3d(
            RigPointRef::Bone(b_up),
            RigPointRef::Bone(b_end),
            (world_pts[lm_end] - world_pts[lm_up]).as_dvec3(),
            1.35 * pair_vis_weight(vis[lm_up], vis[lm_end]) as f64,
        );
    }

    // 3. 末端骨骼局部方向残差（头朝向、左右掌方向与掌宽、左右脚掌朝向）
    let mut axis3d_terms: Vec<BoneAxis3dTerm> = Vec::with_capacity(8);
    if let Some((w_head_q, face_conf)) = estimate_head_world_delta(world_pts, vis) {
        let w = vis_weight(face_conf) as f64;
        if w > 0.05 {
            axis3d_terms.push(BoneAxis3dTerm {
                bone_idx: BONE_HEAD,
                local_axis: DVec3::Z,
                target_dir: w_head_q.mul_vec3(Vec3::Z).as_dvec3().normalize(),
                weight: 1.85 * w,
            });
            axis3d_terms.push(BoneAxis3dTerm {
                bone_idx: BONE_HEAD,
                local_axis: DVec3::X,
                target_dir: w_head_q.mul_vec3(Vec3::X).as_dvec3().normalize(),
                weight: 1.45 * w,
            });
        }
    }

    for &(hand_bi, lm_w, lm_p, lm_i) in &[
        (BONE_HAND_L, LM_LEFT_WRIST, LM_LEFT_PINKY, LM_LEFT_INDEX),
        (BONE_HAND_R, LM_RIGHT_WRIST, LM_RIGHT_PINKY, LM_RIGHT_INDEX),
    ] {
        let hv = vis[lm_w].min(vis[lm_p].max(vis[lm_i]));
        let w = vis_weight(hv) as f64;
        if w > 0.08 {
            let mid = if vis[lm_p] >= 0.3 && vis[lm_i] >= 0.3 {
                (world_pts[lm_p] + world_pts[lm_i]) * 0.5
            } else if vis[lm_i] >= 0.3 {
                world_pts[lm_i]
            } else {
                world_pts[lm_p]
            };
            if let Some(d) = safe_norm_d((mid - world_pts[lm_w]).as_dvec3()) {
                axis3d_terms.push(BoneAxis3dTerm {
                    bone_idx: hand_bi,
                    local_axis: DVec3::NEG_Y,
                    target_dir: d,
                    weight: 1.05 * w,
                });
            }
            let side_v = vis[lm_p].min(vis[lm_i]);
            let sw = vis_weight(side_v) as f64;
            if sw > 0.08 {
                if let Some(d) = safe_norm_d((world_pts[lm_i] - world_pts[lm_p]).as_dvec3()) {
                    axis3d_terms.push(BoneAxis3dTerm {
                        bone_idx: hand_bi,
                        local_axis: DVec3::Z,
                        target_dir: d,
                        weight: 0.65 * sw,
                    });
                }
            }
        }
    }

    for &(foot_bi, lm_a, lm_h, lm_t) in &[
        (BONE_FOOT_L, LM_LEFT_ANKLE, LM_LEFT_HEEL, LM_LEFT_FOOT_INDEX),
        (
            BONE_FOOT_R,
            LM_RIGHT_ANKLE,
            LM_RIGHT_HEEL,
            LM_RIGHT_FOOT_INDEX,
        ),
    ] {
        let fv = vis[lm_a].min(vis[lm_h]).min(vis[lm_t]);
        let w = vis_weight(fv) as f64;
        if w > 0.08 {
            if let Some(d) = safe_norm_d((world_pts[lm_t] - world_pts[lm_h]).as_dvec3()) {
                axis3d_terms.push(BoneAxis3dTerm {
                    bone_idx: foot_bi,
                    local_axis: DVec3::Z,
                    target_dir: d,
                    weight: 1.15 * w,
                });
            }
        }
    }

    // 4. 构建 2D 屏幕投影方向残差（尺度/平移无关，按透视缩短比例平滑加权）
    let (pts_2d, proj_w, proj_h, has_2d) = extract_2d_square_pixels(detected, image_dims);
    let aspect = (proj_w / proj_h.max(1.0)) as f32;
    let mut cam_params = AnimePoseRenderParams::default();
    cam_params.yaw_deg = cam_est.yaw_deg;
    cam_params.pitch_deg = cam_est.pitch_deg;
    let (_, view_f, proj_f) = AnimePoseAsset::camera_matrices(&cam_params, aspect);
    let view_d = mat4_to_dmat4(&view_f);
    let proj_d = mat4_to_dmat4(&proj_f);

    let mut dir2d_terms: Vec<Dir2dTerm> = Vec::with_capacity(14);
    if has_2d {
        let p2 = |idx: usize| DVec2::new(pts_2d[idx][0], pts_2d[idx][1]);
        let mid_hip_2d = (p2(LM_LEFT_HIP) + p2(LM_RIGHT_HIP)) * 0.5;
        let mid_sh_2d = (p2(LM_LEFT_SHOULDER) + p2(LM_RIGHT_SHOULDER)) * 0.5;
        let torso_len_2d = (mid_sh_2d - mid_hip_2d).length().max(12.0);
        let mode_scale = if align_camera { 1.0 } else { 0.65 };

        let mut push_dir2d = |start: RigPointRef, end: RigPointRef, v: DVec2, base_w: f64| {
            let len = v.length();
            if len > 1e-3 && base_w > 1e-4 {
                // 透视缩短过严重时自动降低 2D 权重，避免指向镜头的肢体 2D 角度抖动
                let foreshort = (len / (torso_len_2d * 0.16)).clamp(0.0, 1.0);
                let w = base_w * foreshort * mode_scale;
                if w > 1e-3 {
                    dir2d_terms.push(Dir2dTerm {
                        start,
                        end,
                        target_dir: v / len,
                        weight: w,
                    });
                }
            }
        };

        push_dir2d(
            RigPointRef::Bone(BONE_HIPS),
            RigPointRef::Bone(BONE_CHEST),
            mid_sh_2d - mid_hip_2d,
            1.15 * vis_weight(torso_vis) as f64,
        );
        push_dir2d(
            RigPointRef::Bone(BONE_UPPER_LEG_R),
            RigPointRef::Bone(BONE_UPPER_LEG_L),
            p2(LM_LEFT_HIP) - p2(LM_RIGHT_HIP),
            0.85 * vis_weight(hip_vis) as f64,
        );
        push_dir2d(
            RigPointRef::Bone(BONE_UPPER_ARM_R),
            RigPointRef::Bone(BONE_UPPER_ARM_L),
            p2(LM_LEFT_SHOULDER) - p2(LM_RIGHT_SHOULDER),
            0.95 * vis_weight(sh_vis) as f64,
        );
        if vis[LM_NOSE] > 0.30 {
            push_dir2d(
                RigPointRef::Bone(BONE_CHEST),
                RigPointRef::HeadCenter,
                p2(LM_NOSE) - mid_sh_2d,
                0.70 * pair_vis_weight(sh_vis, vis[LM_NOSE]) as f64,
            );
        }

        for &(b_up, b_lo, b_end, lm_up, lm_lo, lm_end) in &limb_3d_specs {
            push_dir2d(
                RigPointRef::Bone(b_up),
                RigPointRef::Bone(b_lo),
                p2(lm_lo) - p2(lm_up),
                1.85 * pair_vis_weight(vis[lm_up], vis[lm_lo]) as f64,
            );
            push_dir2d(
                RigPointRef::Bone(b_lo),
                RigPointRef::Bone(b_end),
                p2(lm_end) - p2(lm_lo),
                1.85 * pair_vis_weight(vis[lm_lo], vis[lm_end]) as f64,
            );
            push_dir2d(
                RigPointRef::Bone(b_up),
                RigPointRef::Bone(b_end),
                p2(lm_end) - p2(lm_up),
                1.0 * pair_vis_weight(vis[lm_up], vis[lm_end]) as f64,
            );
        }
    }

    // 5. 构建遮挡抗噪与自然舒适度先验正则权重
    let bone_vis: [f32; 19] = [
        hip_vis,   // hips
        torso_vis, // spine
        torso_vis, // chest
        vis[LM_NOSE]
            .max(ear_vis)
            .max(vis[LM_LEFT_EYE].min(vis[LM_RIGHT_EYE])), // neck
        vis[LM_NOSE]
            .max(ear_vis)
            .max(vis[LM_LEFT_EYE].min(vis[LM_RIGHT_EYE])), // head
        vis[LM_LEFT_SHOULDER], // shoulderL
        vis[LM_LEFT_SHOULDER].min(vis[LM_LEFT_ELBOW]), // upperArmL
        vis[LM_LEFT_ELBOW].min(vis[LM_LEFT_WRIST]), // lowerArmL
        vis[LM_LEFT_WRIST].min(vis[LM_LEFT_PINKY].max(vis[LM_LEFT_INDEX])), // handL
        vis[LM_RIGHT_SHOULDER], // shoulderR
        vis[LM_RIGHT_SHOULDER].min(vis[LM_RIGHT_ELBOW]), // upperArmR
        vis[LM_RIGHT_ELBOW].min(vis[LM_RIGHT_WRIST]), // lowerArmR
        vis[LM_RIGHT_WRIST].min(vis[LM_RIGHT_PINKY].max(vis[LM_RIGHT_INDEX])), // handR
        vis[LM_LEFT_HIP].min(vis[LM_LEFT_KNEE]), // upperLegL
        vis[LM_LEFT_KNEE].min(vis[LM_LEFT_ANKLE]), // lowerLegL
        vis[LM_LEFT_ANKLE].min(vis[LM_LEFT_HEEL].max(vis[LM_LEFT_FOOT_INDEX])), // footL
        vis[LM_RIGHT_HIP].min(vis[LM_RIGHT_KNEE]), // upperLegR
        vis[LM_RIGHT_KNEE].min(vis[LM_RIGHT_ANKLE]), // lowerLegR
        vis[LM_RIGHT_ANKLE].min(vis[LM_RIGHT_HEEL].max(vis[LM_RIGHT_FOOT_INDEX])), // footR
    ];

    let prior_pose = relaxed_natural_prior_pose();
    let mut prior_targets = Vec::with_capacity(params.len());
    let mut prior_weights = Vec::with_capacity(params.len());

    for &(bi, ax) in &param_map {
        let bv = bone_vis[bi];
        let occ = ((OCCLUSION_VIS_THRESHOLD - bv) / OCCLUSION_VIS_THRESHOLD).clamp(0.0, 1.0) as f64;

        // 舒适度基础先验：锁骨、轴向扭转（ry）与解耦后的骨盆偏航角保持温和正则防漂移
        let (target_rad, base_reg) = if bi == BONE_HIPS && ax == 1 {
            // 锚定到相机解耦后的初值，防止 LM 逆向扭转全身对抗已对齐的机位角
            (base_eulers_rad[BONE_HIPS][1], 0.30)
        } else {
            let pr = (prior_pose.bone_eulers[bi][ax] as f64).to_radians();
            let reg = match (bi, ax) {
                (BONE_SHOULDER_L | BONE_SHOULDER_R, _) => 0.24,
                (BONE_UPPER_ARM_L | BONE_UPPER_ARM_R, 1) => 0.16,
                (BONE_UPPER_LEG_L | BONE_UPPER_LEG_R, 1) => 0.22,
                (BONE_LOWER_ARM_L | BONE_LOWER_ARM_R, 1) => 0.20,
                (BONE_HAND_L | BONE_HAND_R | BONE_FOOT_L | BONE_FOOT_R, _) => 0.16,
                _ => 0.08,
            };
            (pr, reg)
        };

        // 当 visibility < 0.4 时显著提升温和自然先验权重，防止被遮挡四肢乱拧
        let reg_w = base_reg + occ * 0.55 + occ * occ * 1.75;
        prior_targets.push(target_rad);
        prior_weights.push(reg_w);
    }

    // 6. 总残差维度：3D 骨骼方向 + 3D 末端轴向 + 2D 屏幕方向 + 遮挡/舒适度先验 + 脊柱/头颈平滑耦合
    let coupling_count = 6usize;
    let residual_count = dir3d_terms.len() * 3
        + axis3d_terms.len() * 3
        + dir2d_terms.len() * 2
        + params.len()
        + coupling_count;

    let mut world_mats = vec![DMat4::IDENTITY; fk.nodes.len()];
    let mut world_pos = vec![DVec3::ZERO; fk.nodes.len()];
    let mut world_rot = vec![DQuat::IDENTITY; fk.nodes.len()];
    let mut work_eulers = base_eulers_rad;

    let resolve_pt = |pt_ref: RigPointRef, mats: &[DMat4], pos: &[DVec3]| -> Option<DVec3> {
        match pt_ref {
            RigPointRef::Bone(bi) => fk.bone_pos(pos, bi),
            RigPointRef::HeadCenter => fk.head_center_pos(mats),
        }
    };

    solve_least_squares(
        &lower,
        &upper,
        residual_count,
        |p, out| {
            for (k, &(bi, ax)) in param_map.iter().enumerate() {
                work_eulers[bi][ax] = p[k];
            }
            fk.evaluate(
                &work_eulers,
                &mut world_mats,
                &mut world_pos,
                &mut world_rot,
            );

            let mut idx = 0usize;

            // (a) 尺度无关 3D 单位骨骼方向残差
            for term in &dir3d_terms {
                if let (Some(a), Some(b)) = (
                    resolve_pt(term.start, &world_mats, &world_pos),
                    resolve_pt(term.end, &world_mats, &world_pos),
                ) {
                    if let Some(d) = safe_norm_d(b - a) {
                        let diff = (d - term.target_dir) * term.weight;
                        out[idx] = diff.x;
                        out[idx + 1] = diff.y;
                        out[idx + 2] = diff.z;
                    } else {
                        out[idx] = 0.0;
                        out[idx + 1] = 0.0;
                        out[idx + 2] = 0.0;
                    }
                } else {
                    out[idx] = 0.0;
                    out[idx + 1] = 0.0;
                    out[idx + 2] = 0.0;
                }
                idx += 3;
            }

            // (b) 末端骨骼局部轴方向残差（头/腕/踝）
            for term in &axis3d_terms {
                if let Some(w_delta) = fk.bone_world_delta(&world_rot, term.bone_idx) {
                    let cur = w_delta.mul_vec3(term.local_axis);
                    let diff = (cur - term.target_dir) * term.weight;
                    out[idx] = diff.x;
                    out[idx + 1] = diff.y;
                    out[idx + 2] = diff.z;
                } else {
                    out[idx] = 0.0;
                    out[idx + 1] = 0.0;
                    out[idx + 2] = 0.0;
                }
                idx += 3;
            }

            // (c) 2D 屏幕投影方向残差
            for term in &dir2d_terms {
                if let (Some(a3), Some(b3)) = (
                    resolve_pt(term.start, &world_mats, &world_pos),
                    resolve_pt(term.end, &world_mats, &world_pos),
                ) {
                    if let (Some(a2), Some(b2)) = (
                        project_world_point_d(a3, &view_d, &proj_d, proj_w, proj_h),
                        project_world_point_d(b3, &view_d, &proj_d, proj_w, proj_h),
                    ) {
                        let v2 = b2 - a2;
                        let len2 = v2.length();
                        if len2 > 1e-4 {
                            let d2 = v2 / len2;
                            let diff = (d2 - term.target_dir) * term.weight;
                            out[idx] = diff.x;
                            out[idx + 1] = diff.y;
                        } else {
                            out[idx] = 0.0;
                            out[idx + 1] = 0.0;
                        }
                    } else {
                        out[idx] = 0.0;
                        out[idx + 1] = 0.0;
                    }
                } else {
                    out[idx] = 0.0;
                    out[idx + 1] = 0.0;
                }
                idx += 2;
            }

            // (d) 遮挡抗噪与舒适度先验正则
            for k in 0..p.len() {
                out[idx] = (p[k] - prior_targets[k]) * prior_weights[k];
                idx += 1;
            }

            // (e) 脊柱-胸腔 & 颈部(30%)-头部(70%) 协调平滑耦合
            for ax in 0..3 {
                out[idx] = (work_eulers[BONE_SPINE][ax] - work_eulers[BONE_CHEST][ax]) * 0.22;
                idx += 1;
            }
            for ax in 0..3 {
                out[idx] = (work_eulers[BONE_NECK][ax] - 0.43 * work_eulers[BONE_HEAD][ax]) * 0.22;
                idx += 1;
            }
        },
        &mut params,
        LM_MAX_ITERATIONS,
    );

    // 7. 写回优化结果（弧度 -> 度，并按解剖学规格裁剪）
    for (k, &(bi, ax)) in param_map.iter().enumerate() {
        work_eulers[bi][ax] = params[k];
    }
    for (bi, &name) in ANIME_POSE_BONE_NAMES.iter().enumerate() {
        let degs = [
            work_eulers[bi][0].to_degrees() as f32,
            work_eulers[bi][1].to_degrees() as f32,
            work_eulers[bi][2].to_degrees() as f32,
        ];
        pose.set_bone(name, degs);
    }
}

