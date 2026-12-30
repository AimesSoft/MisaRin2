use std::collections::HashMap;

use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};

use super::lighting::AnimePoseRenderParams;
use super::presets::{
    ANIME_POSE_BONE_NAMES, AnimeBodyMorphSpec, AnimeBodyShapeParams, AnimeCustomPose,
};
use super::rig::{
    DualQuat, anatomical_joint_quat, blend_dual_quats, compute_upper_arm_lift_factor,
    is_rigid_mat4, populate_body_shape_morph_weights, populate_hand_finger_rotations,
};
use super::{
    AnimeModelMeta, AnimeNodeNeutralInfo, AnimePrimitive, DecodedTexture, FootSoleSample,
    MorphTargetData, SkeletonNode,
};

#[derive(Debug, Clone)]
pub struct AnimePoseAsset {
    pub(super) primitives: Vec<AnimePrimitive>,
    pub(super) textures: Vec<DecodedTexture>,
    pub(super) nodes: Vec<SkeletonNode>,
    /// 节点拓扑排序（父节点永远在子节点之前）
    pub(super) node_order: Vec<usize>,
    /// 骨骼皮肤关节索引 -> 节点索引
    pub(super) skin_joints: Vec<usize>,
    pub(super) inverse_bind_matrices: Vec<Mat4>,
    pub(super) head_node_index: Option<usize>,
    pub(super) hips_node_index: Option<usize>,
    pub(super) chest_node_index: Option<usize>,
    pub(super) chest_rest_world_quat: Quat,
    pub(super) upper_arm_l_node_index: Option<usize>,
    pub(super) upper_arm_r_node_index: Option<usize>,
    pub(super) lower_arm_l_node_index: Option<usize>,
    pub(super) lower_arm_r_node_index: Option<usize>,
    pub(super) use_grid_6x7: bool,
    /// 模型提供的通用体型 Morph 列表（含 meta.json 声明与 GLB 自动发现的自定义 body_* / morph_body_* 形态键）
    pub(super) discovered_body_morphs: Vec<AnimeBodyMorphSpec>,
    /// 预提取的脚底极值蒙皮采样点（用于微秒级精确计算任意脚踝旋转下的最低脚底世界高度 `lowest_foot_world_y`）
    pub(super) foot_sole_samples: Vec<FootSoleSample>,
    pub meta: AnimeModelMeta,
    pub(super) face_sdf: Vec<f32>,
    pub(super) face_sdf_size: u32,
}

impl AnimePoseAsset {
    pub fn extra_body_morph_specs(&self) -> &[AnimeBodyMorphSpec] {
        &self.discovered_body_morphs
    }

    pub fn morph_count(&self) -> usize {
        self.primitives.first().map(|p| p.morphs.len()).unwrap_or(0)
    }

    pub fn vertex_count(&self) -> usize {
        self.primitives.iter().map(|p| p.positions.len()).sum()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn node_name(&self, node_idx: usize) -> Option<&str> {
        self.nodes.get(node_idx).map(|n| n.name.as_str())
    }

    /// 按骨骼名称查找节点索引（优先精确匹配，其次大小写不敏感匹配）
    pub fn find_node_index(&self, name: &str) -> Option<usize> {
        let trimmed = name.trim();
        self.nodes
            .iter()
            .position(|n| n.name == trimmed)
            .or_else(|| {
                self.nodes
                    .iter()
                    .position(|n| n.name.eq_ignore_ascii_case(trimmed))
            })
    }

    #[inline]
    pub fn node_parent_index(&self, node_idx: usize) -> Option<usize> {
        self.nodes.get(node_idx).and_then(|n| n.parent)
    }

    #[inline]
    pub fn node_neutral_world_pos(&self, node_idx: usize) -> Vec3 {
        self.nodes
            .get(node_idx)
            .map(|n| n.neutral_world_pos)
            .unwrap_or(Vec3::ZERO)
    }

    #[inline]
    pub fn node_neutral_world_quat(&self, node_idx: usize) -> Quat {
        self.nodes
            .get(node_idx)
            .map(|n| n.neutral_world_quat)
            .unwrap_or(Quat::IDENTITY)
    }

    #[inline]
    pub fn node_neutral_info(&self, node_idx: usize) -> Option<AnimeNodeNeutralInfo> {
        let n = self.nodes.get(node_idx)?;
        Some(AnimeNodeNeutralInfo {
            node_index: node_idx,
            parent_index: n.parent,
            rest_translation: n.rest_translation,
            rest_rotation: n.rest_rotation,
            rest_scale: n.rest_scale,
            neutral_local_rotation: n.neutral_rotation,
            neutral_parent_world_quat: n.neutral_parent_world_quat,
            neutral_world_quat: n.neutral_world_quat,
            neutral_world_pos: n.neutral_world_pos,
        })
    }

    pub(super) fn evaluate_fk_from_rot_map(
        &self,
        hips_offset: [f32; 3],
        pose_rot_map: &HashMap<&str, [f32; 3]>,
    ) -> Vec<Mat4> {
        let mut world_mats = vec![Mat4::IDENTITY; self.nodes.len()];
        for &ni in &self.node_order {
            let node = &self.nodes[ni];
            let mut trans = node.rest_translation;
            let mut rot = node.neutral_rotation;

            if let Some(degs) = pose_rot_map.get(node.name.as_str()).copied() {
                let delta_neutral = anatomical_joint_quat(&node.name, degs);
                let delta_local = node.neutral_parent_world_quat_inv
                    * delta_neutral
                    * node.neutral_parent_world_quat;
                rot = (delta_local * node.neutral_rotation).normalize();
            }

            if self.hips_node_index == Some(ni) {
                let ho = Vec3::from_array(hips_offset);
                trans += node.neutral_parent_world_quat_inv * ho;
            }

            let local_mat = Mat4::from_scale_rotation_translation(node.rest_scale, rot, trans);
            world_mats[ni] = match node.parent {
                Some(p) => world_mats[p] * local_mat,
                None => local_mat,
            };
        }
        world_mats
    }

    /// 精确复用渲染器的中立解剖系正向运动学（FK）求解全部节点的世界空间变换矩阵
    pub fn evaluate_world_matrices(&self, pose: &AnimeCustomPose) -> Vec<Mat4> {
        let mut pose_rot_map: HashMap<&str, [f32; 3]> = HashMap::with_capacity(50);
        for (idx, &bname) in ANIME_POSE_BONE_NAMES.iter().enumerate() {
            pose_rot_map.insert(bname, pose.bone_eulers[idx]);
        }
        populate_hand_finger_rotations(true, pose.left_hand, &mut pose_rot_map);
        populate_hand_finger_rotations(false, pose.right_hand, &mut pose_rot_map);
        self.evaluate_fk_from_rot_map(pose.hips_offset, &pose_rot_map)
    }

    /// 查询指定骨骼在 `world_mats` 下的世界空间关节原点坐标
    #[inline]
    pub fn bone_world_position(&self, world_mats: &[Mat4], bone_name: &str) -> Option<Vec3> {
        let ni = self.find_node_index(bone_name)?;
        world_mats.get(ni).map(|m| m.w_axis.truncate())
    }

    /// 查询指定骨骼在 `world_mats` 下的世界空间旋转四元数
    #[inline]
    pub fn bone_world_rotation(&self, world_mats: &[Mat4], bone_name: &str) -> Option<Quat> {
        let ni = self.find_node_index(bone_name)?;
        world_mats.get(ni).map(|m| Quat::from_mat4(m).normalize())
    }

    /// 计算当前姿态下双脚最低脚底世界空间 Y 坐标（用于一键精准贴地 `y = 0.0`）
    pub fn lowest_foot_world_y(&self, world_mats: &[Mat4]) -> f32 {
        if world_mats.len() < self.nodes.len() {
            return 0.0;
        }
        if !self.foot_sole_samples.is_empty() && !self.skin_joints.is_empty() {
            let mut skin_mats = Vec::with_capacity(self.skin_joints.len());
            let mut use_dqs = true;
            for (ji, &node_idx) in self.skin_joints.iter().enumerate() {
                let sm = world_mats[node_idx] * self.inverse_bind_matrices[ji];
                if use_dqs && !is_rigid_mat4(&sm) {
                    use_dqs = false;
                }
                skin_mats.push(sm);
            }
            let skin_dqs: Vec<DualQuat> = if use_dqs {
                skin_mats
                    .iter()
                    .copied()
                    .map(DualQuat::from_rigid_mat4)
                    .collect()
            } else {
                Vec::new()
            };
            let mut min_y = f32::INFINITY;
            for sample in &self.foot_sole_samples {
                let wy = if use_dqs {
                    let dq = blend_dual_quats(&skin_dqs, sample.joints, sample.weights);
                    dq.transform_point_and_normal(sample.rest_pos, Vec3::Y).0.y
                } else {
                    let j = sample.joints;
                    let bw = sample.weights;
                    let sm = skin_mats[j[0] as usize] * bw[0]
                        + skin_mats[j[1] as usize] * bw[1]
                        + skin_mats[j[2] as usize] * bw[2]
                        + skin_mats[j[3] as usize] * bw[3];
                    sm.transform_point3(sample.rest_pos).y
                };
                if wy.is_finite() && wy < min_y {
                    min_y = wy;
                }
            }
            if min_y.is_finite() {
                return min_y;
            }
        }

        // 无蒙皮脚底采样时的几何回退：由 footL / footR 中立脚踝高度推算脚跟与脚尖底面极值
        let mut min_y = f32::INFINITY;
        for fname in ["footL", "footR"] {
            if let Some(fi) = self.find_node_index(fname) {
                let wm = world_mats[fi];
                let ankle_pos = wm.w_axis.truncate();
                let ankle_h = self.nodes[fi].neutral_world_pos.y.clamp(0.0, 0.12);
                let w_delta = Quat::from_mat4(&wm).normalize()
                    * self.nodes[fi].neutral_world_quat.conjugate();
                let sole_offsets = [
                    Vec3::new(0.0, -ankle_h, -0.045),
                    Vec3::new(0.0, -ankle_h, 0.0),
                    Vec3::new(0.0, -ankle_h, 0.105),
                    Vec3::new(0.0, -ankle_h, 0.145),
                ];
                for off in sole_offsets {
                    let p = ankle_pos + w_delta.mul_vec3(off);
                    if p.y < min_y {
                        min_y = p.y;
                    }
                }
            }
        }
        if min_y.is_finite() { min_y } else { 0.0 }
    }

    /// 计算与渲染器严格一致的 `(cam_pos, view, proj)` 相机矩阵组
    pub fn camera_matrices(params: &AnimePoseRenderParams, aspect: f32) -> (Vec3, Mat4, Mat4) {
        let target = params.camera_target();
        let dist = (params.base_distance / params.zoom.clamp(0.35, 4.5)).clamp(0.28, 6.5);
        let (cam_dir, _, cam_up) = AnimePoseRenderParams::camera_basis_rolled(
            params.yaw_deg,
            params.pitch_deg,
            params.roll_deg,
        );
        let cam_pos = target + cam_dir * dist;

        let up = if params.roll_deg.is_finite() && params.roll_deg.to_radians().abs() > 1e-6 {
            cam_up
        } else {
            Vec3::Y
        };
        let view = Mat4::look_at_rh(cam_pos, target, up);
        let safe_aspect = if aspect.is_finite() && aspect > 1e-4 {
            aspect
        } else {
            1.0
        };
        let fov_rad = params.fov_deg.clamp(16.0, 85.0).to_radians();
        let proj = Mat4::perspective_rh(fov_rad, safe_aspect, 0.05, 30.0);
        (cam_pos, view, proj)
    }

    /// 将世界空间点投影到视口像素坐标 `((sx, sy), cam_depth)`（`cam_depth = -view_pos.z > 0`）
    pub fn project_world_point(
        world_pt: Vec3,
        view: &Mat4,
        proj: &Mat4,
        width: f32,
        height: f32,
    ) -> Option<(Vec2, f32)> {
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let view_pos = view.transform_point3(world_pt);
        let cam_depth = -view_pos.z;
        if cam_depth <= 0.02 {
            return None;
        }
        let clip = *proj * Vec4::new(view_pos.x, view_pos.y, view_pos.z, 1.0);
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
        Some((Vec2::new(sx, sy), cam_depth))
    }

    /// 将当前全身骨骼姿态与体型/重力形变同步烘焙到画布 3D 图层 `BodyFigure` 的 `Scene3dAsset` 克隆副本中。
    ///
    /// - 严格保留 `base_scene.normalize_center` 与 `base_scene.normalize_scale`，防止 3D 图层整体位移或缩放跳变；
    /// - 应用 `evaluate_world_matrices(pose)` + `body_shape` 重力/体型 Morph + 4 骨骼对偶四元数蒙皮（DQS）及 `BodySurface` 法线平滑；
    /// - 同步刷新 `bone_transforms`（含 `head`、`neck`、`necksocket` 等所有挂点）与 `head_info`（中心与局部三轴），
    ///   使 3D 图层中挂接在全身人偶上的独立 3D 二次元人头与配饰自动跟随摆好姿势的脖颈与头部移动旋转。
    pub fn pose_scene3d_body_asset(
        &self,
        base_scene: &crate::scene3d::Scene3dAsset,
        pose: &AnimeCustomPose,
        body_shape: &AnimeBodyShapeParams,
    ) -> crate::scene3d::Scene3dAsset {
        let mut cloned = base_scene.clone();
        let center = base_scene.normalize_center;
        let scale = base_scene.normalize_scale;

        let world_mats = self.evaluate_world_matrices(pose);

        let mut skin_mats = Vec::with_capacity(self.skin_joints.len());
        let mut use_dqs = !self.skin_joints.is_empty();
        for (ji, &node_idx) in self.skin_joints.iter().enumerate() {
            let sm = world_mats[node_idx] * self.inverse_bind_matrices[ji];
            if use_dqs && !is_rigid_mat4(&sm) {
                use_dqs = false;
            }
            skin_mats.push(sm);
        }
        let skin_dqs: Vec<DualQuat> = if use_dqs {
            skin_mats
                .iter()
                .copied()
                .map(DualQuat::from_rigid_mat4)
                .collect()
        } else {
            Vec::new()
        };

        let chest_world_quat = self
            .chest_node_index
            .map(|ci| {
                let cur_q = Quat::from_mat4(&world_mats[ci]).normalize();
                (cur_q * self.chest_rest_world_quat.conjugate()).normalize()
            })
            .unwrap_or(Quat::IDENTITY);
        let arm_lift = compute_upper_arm_lift_factor(self, &world_mats, chest_world_quat);
        let mut morph_weights: HashMap<String, f32> = HashMap::new();
        populate_body_shape_morph_weights(
            body_shape,
            self.extra_body_morph_specs(),
            chest_world_quat,
            arm_lift,
            &mut morph_weights,
        );

        let prims_compatible = self.primitives.len() == cloned.primitives.len()
            && self
                .primitives
                .iter()
                .zip(cloned.primitives.iter())
                .all(|(a, b)| a.positions.len() == b.positions.len());

        if prims_compatible {
            let mut bbox_min = Vec3::splat(f32::INFINITY);
            let mut bbox_max = Vec3::splat(f32::NEG_INFINITY);

            for (src_prim, dst_prim) in self.primitives.iter().zip(cloned.primitives.iter_mut()) {
                let active_morphs: Vec<(&MorphTargetData, f32)> = morph_weights
                    .iter()
                    .filter_map(|(name, &wt)| {
                        if wt.abs() > 1e-4 {
                            src_prim.morphs.get(name).map(|m| (m, wt))
                        } else {
                            None
                        }
                    })
                    .collect();

                let vcount = src_prim.positions.len();
                let mut world_positions = Vec::with_capacity(vcount);
                let mut world_normals = Vec::with_capacity(vcount);
                let mut outline_normals = Vec::with_capacity(vcount);
                let mut vert_rot_quats: Vec<Option<Quat>> = Vec::with_capacity(vcount);
                let mut vert_rot_mats: Vec<Mat3> =
                    Vec::with_capacity(if use_dqs { 0 } else { vcount });

                for i in 0..vcount {
                    let mut p = src_prim.positions[i];
                    let mut n = src_prim.normals[i];
                    let mut n_morph_delta = Vec3::ZERO;
                    for &(md, wt) in &active_morphs {
                        p += md.positions[i] * wt;
                        let dn = md.normals[i] * wt;
                        n += dn;
                        n_morph_delta += dn;
                    }
                    n = n.normalize_or_zero();

                    let j = src_prim.joints[i];
                    let bw = src_prim.weights[i];
                    let (wp, wn, rq_opt, rm3) = if use_dqs {
                        let dq = blend_dual_quats(&skin_dqs, j, bw);
                        let (wp, wn) = dq.transform_point_and_normal(p, n);
                        (wp, wn, Some(dq.real), Mat3::IDENTITY)
                    } else if !skin_mats.is_empty() {
                        let skin_m = skin_mats[j[0] as usize] * bw[0]
                            + skin_mats[j[1] as usize] * bw[1]
                            + skin_mats[j[2] as usize] * bw[2]
                            + skin_mats[j[3] as usize] * bw[3];
                        let sm3 = Mat3::from_mat4(skin_m);
                        (
                            skin_m.transform_point3(p),
                            (sm3 * n).normalize_or_zero(),
                            None,
                            sm3,
                        )
                    } else {
                        (p, n, Some(Quat::IDENTITY), Mat3::IDENTITY)
                    };

                    let base_sn = if !src_prim.is_head && n_morph_delta.length_squared() > 1e-8 {
                        (src_prim.smooth_normals[i] + n_morph_delta).normalize_or_zero()
                    } else {
                        src_prim.smooth_normals[i]
                    };
                    let wsn = if let Some(rq) = rq_opt {
                        rq.mul_vec3(base_sn).normalize_or_zero()
                    } else {
                        (rm3 * base_sn).normalize_or_zero()
                    };

                    bbox_min = bbox_min.min(wp);
                    bbox_max = bbox_max.max(wp);
                    world_positions.push(wp);
                    world_normals.push(wn);
                    outline_normals.push(wsn);
                    vert_rot_quats.push(rq_opt);
                    if !use_dqs {
                        vert_rot_mats.push(rm3);
                    }
                }

                src_prim.body_surface.update_positions_and_normals(
                    &world_positions,
                    &mut world_normals,
                    &mut outline_normals,
                );

                for i in 0..vcount {
                    dst_prim.positions[i] = (world_positions[i] - center) * scale;
                    dst_prim.normals[i] = world_normals[i];
                    dst_prim.smooth_normals[i] = outline_normals[i];
                }

                // 若该 Primitive 含有视角形变 Morph（如头部 6×7 `vd_g_*`），同步将增量旋转到当前骨骼姿态朝向
                if !dst_prim.morphs.is_empty() {
                    for (mname, dst_md) in dst_prim.morphs.iter_mut() {
                        let Some(src_md) = src_prim.morphs.get(mname) else {
                            continue;
                        };
                        let n_pos = dst_md
                            .positions
                            .len()
                            .min(src_md.positions.len())
                            .min(vcount);
                        let n_nrm = dst_md.normals.len().min(src_md.normals.len()).min(vcount);
                        for i in 0..n_pos {
                            let dp = src_md.positions[i];
                            if dp.length_squared() <= 1e-12 {
                                dst_md.positions[i] = Vec3::ZERO;
                            } else if let Some(rq) = vert_rot_quats[i] {
                                dst_md.positions[i] = rq.mul_vec3(dp) * scale;
                            } else {
                                dst_md.positions[i] = (vert_rot_mats[i] * dp) * scale;
                            }
                        }
                        for i in 0..n_nrm {
                            let dn = src_md.normals[i];
                            if dn.length_squared() <= 1e-12 {
                                dst_md.normals[i] = Vec3::ZERO;
                            } else if let Some(rq) = vert_rot_quats[i] {
                                dst_md.normals[i] = rq.mul_vec3(dn);
                            } else {
                                dst_md.normals[i] = vert_rot_mats[i] * dn;
                            }
                        }
                    }
                }
            }

            if bbox_min.is_finite() && bbox_max.is_finite() {
                cloned.raw_bounds_min = bbox_min;
                cloned.raw_bounds_max = bbox_max;
            }
        }

        // 同步更新全部骨骼在 base_scene 归一化空间中的位姿矩阵
        for (ni, node) in self.nodes.iter().enumerate() {
            if !node.name.is_empty() {
                cloned.set_posed_bone_transform(&node.name, world_mats[ni]);
            }
        }
        if !cloned.bone_transforms.contains_key("necksocket") {
            if let Some(hi) = self
                .head_node_index
                .or_else(|| self.find_node_index("neck"))
            {
                cloned.set_posed_bone_transform("necksocket", world_mats[hi]);
            }
        }

        // 同步更新 head_info 的中心与局部旋转三轴（供 Crown / Nose / Ear / Head 挂点跟随旋转）
        if let Some(hi) = self.head_node_index {
            let head_world_mat = world_mats[hi];
            let head_local_off = Vec3::from_array(self.meta.head_local_offset_gltf);
            let head_world_center = head_world_mat.transform_point3(head_local_off);
            let head_world_rot = Mat3::from_mat4(head_world_mat);
            let right = head_world_rot.col(0).normalize_or_zero();
            let up = head_world_rot.col(1).normalize_or_zero();
            let forward = head_world_rot.col(2).normalize_or_zero();
            cloned.head_info.has_head = true;
            cloned.head_info.center = (head_world_center - center) * scale;
            cloned.head_info.radius = (self.meta.head_radius * scale).max(0.05);
            cloned.head_info.right = if right.length_squared() > 0.1 {
                right
            } else {
                Vec3::X
            };
            cloned.head_info.up = if up.length_squared() > 0.1 {
                up
            } else {
                Vec3::Y
            };
            cloned.head_info.forward = if forward.length_squared() > 0.1 {
                forward
            } else {
                Vec3::Z
            };
        }

        cloned
    }

    #[inline]
    pub(super) fn sample_face_sdf(&self, u: f32, v: f32) -> f32 {
        let s = self.face_sdf_size as f32;
        let x = (u.clamp(0.0, 1.0) * (s - 1.0)) as u32;
        let y = (v.clamp(0.0, 1.0) * (s - 1.0)) as u32;
        self.face_sdf[(y * self.face_sdf_size + x) as usize]
    }
}
