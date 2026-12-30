use std::collections::HashMap;
use std::f32::consts::PI;

use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use super::asset::AnimePoseAsset;
use super::lighting::{
    AnimePoseRenderParams, evaluate_anime_feature_weights, evaluate_classic_rbf_weights,
    evaluate_grid_6x7_weights, resolve_anime_lighting, smoothstep,
};
use super::lineart;
use super::presets::{ANIME_POSE_BONE_NAMES, find_builtin_pose};
use super::rig::{
    DualQuat, blend_dual_quats, compute_upper_arm_lift_factor, is_rigid_mat4,
    populate_body_shape_morph_weights, populate_hand_finger_rotations,
};
use super::{AnimeRenderMode, MorphTargetData};

pub fn render_anime_pose_rgba(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    out_w: u32,
    out_h: u32,
) -> Vec<u8> {
    let w = out_w.clamp(32, 4096);
    let h = out_h.clamp(32, 4096);
    render_anime_pose_rgba_internal(asset, params, w, h, false)
}

fn render_anime_pose_rgba_internal(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    w: u32,
    h: u32,
    preview: bool,
) -> Vec<u8> {
    let render =
        |width, height| render_pose_frame_inner(asset, params, width, height, None, preview);
    match params.render_mode {
        AnimeRenderMode::Notan => {
            let use_ss2x = (w * 2 <= 2560 && h * 2 <= 2560)
                && (params.supersample_2x || (w <= 1024 && h <= 1024));
            if use_ss2x {
                let hi = render(w * 2, h * 2);
                return crate::stylized_shading::downsample_rgba_2x2_premul(&hi, w, h);
            }
            render(w, h)
        }
        AnimeRenderMode::LineArt => {
            // LineArt 内部统一按 2×（上限 2560）光栅化 StylizedLineSample 并经 premul SSAA 解析输出 (w, h)
            render(w, h)
        }
        AnimeRenderMode::Cel | AnimeRenderMode::Sketch | AnimeRenderMode::Sculpt => {
            if params.supersample_2x && w <= 2048 && h <= 2048 {
                let hi = render(w * 2, h * 2);
                return downsample_2x_box(&hi, w * 2, h * 2);
            }
            render(w, h)
        }
    }
}

/// 工作台（Studio）专用视口渲染入口：在纯净人偶画面之上叠加可选参考图半透明叠影（Onion-skin）与 3D IK/FK Gizmo。
pub fn render_anime_pose_studio_rgba(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    out_w: u32,
    out_h: u32,
    ref_overlay: Option<(&[u8], u32, u32, f32)>,
    gizmo: Option<&crate::anime_pose_ik::AnimePoseGizmoOverlay>,
) -> Vec<u8> {
    let w = out_w.clamp(32, 4096);
    let h = out_h.clamp(32, 4096);
    let buf = render_anime_pose_rgba_internal(asset, params, w, h, true);
    composite_studio_overlays(buf, w, h, ref_overlay, gizmo)
}

pub(super) fn composite_studio_overlays(
    mut buf: Vec<u8>,
    w: u32,
    h: u32,
    ref_overlay: Option<(&[u8], u32, u32, f32)>,
    gizmo: Option<&crate::anime_pose_ik::AnimePoseGizmoOverlay>,
) -> Vec<u8> {
    if let Some((ref_rgba, rw, rh, opacity)) = ref_overlay {
        let eff_opacity = opacity.clamp(0.0, 0.9);
        let expected_len = (rw as usize).saturating_mul(rh as usize).saturating_mul(4);
        if eff_opacity > 0.005 && rw > 0 && rh > 0 && ref_rgba.len() >= expected_len {
            composite_letterbox_reference_overlay(&mut buf, w, h, ref_rgba, rw, rh, eff_opacity);
        }
    }

    if let Some(ov) = gizmo {
        crate::anime_pose_ik::draw_pose_gizmo_overlay(&mut buf, w, h, ov);
    }

    buf
}

fn composite_letterbox_reference_overlay(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    ref_rgba: &[u8],
    rw: u32,
    rh: u32,
    opacity: f32,
) {
    let wf = dst_w as f32;
    let hf = dst_h as f32;
    let scale = (wf / rw as f32).min(hf / rh as f32);
    let box_w = (rw as f32 * scale).max(1.0);
    let box_h = (rh as f32 * scale).max(1.0);
    let off_x = (wf - box_w) * 0.5;
    let off_y = (hf - box_h) * 0.5;

    let x_start = off_x.floor().max(0.0) as u32;
    let x_end = (off_x + box_w).ceil().min(wf) as u32;
    let y_start = off_y.floor().max(0.0) as u32;
    let y_end = (off_y + box_h).ceil().min(hf) as u32;

    let max_sx = (rw - 1) as f32;
    let max_sy = (rh - 1) as f32;

    for py in y_start..y_end {
        let v = (py as f32 + 0.5 - off_y) / box_h;
        if !(0.0..=1.0).contains(&v) {
            continue;
        }
        let fy = (v * max_sy).clamp(0.0, max_sy);
        let y0 = fy.floor() as u32;
        let y1 = (y0 + 1).min(rh - 1);
        let ty = fy - y0 as f32;

        for px in x_start..x_end {
            let u = (px as f32 + 0.5 - off_x) / box_w;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let fx = (u * max_sx).clamp(0.0, max_sx);
            let x0 = fx.floor() as u32;
            let x1 = (x0 + 1).min(rw - 1);
            let tx = fx - x0 as f32;

            let fetch_premul = |sx: u32, sy: u32| -> [f32; 4] {
                let si = ((sy * rw + sx) * 4) as usize;
                let a = ref_rgba[si + 3] as f32 / 255.0;
                [
                    (ref_rgba[si] as f32 / 255.0) * a,
                    (ref_rgba[si + 1] as f32 / 255.0) * a,
                    (ref_rgba[si + 2] as f32 / 255.0) * a,
                    a,
                ]
            };
            let c00 = fetch_premul(x0, y0);
            let c10 = fetch_premul(x1, y0);
            let c01 = fetch_premul(x0, y1);
            let c11 = fetch_premul(x1, y1);

            let mut pm = [0.0f32; 4];
            for c in 0..4 {
                let top = c00[c] + (c10[c] - c00[c]) * tx;
                let bot = c01[c] + (c11[c] - c01[c]) * tx;
                pm[c] = top + (bot - top) * ty;
            }
            let src_a = pm[3].clamp(0.0, 1.0);
            let alpha = (opacity * src_a).clamp(0.0, 0.9);
            if alpha <= 1e-4 || src_a <= 1e-5 {
                continue;
            }
            let inv_sa = 1.0 / src_a;
            let sr = (pm[0] * inv_sa).clamp(0.0, 1.0);
            let sg = (pm[1] * inv_sa).clamp(0.0, 1.0);
            let sb = (pm[2] * inv_sa).clamp(0.0, 1.0);

            let di = ((py * dst_w + px) * 4) as usize;
            let da = dst[di + 3] as f32 / 255.0;
            let out_a = alpha + da * (1.0 - alpha);
            if out_a <= 1e-5 {
                continue;
            }
            let inv_out_a = 1.0 / out_a;
            let dr = dst[di] as f32 / 255.0;
            let dg = dst[di + 1] as f32 / 255.0;
            let db = dst[di + 2] as f32 / 255.0;
            dst[di] = (((sr * alpha + dr * da * (1.0 - alpha)) * inv_out_a).clamp(0.0, 1.0) * 255.0
                + 0.5) as u8;
            dst[di + 1] = (((sg * alpha + dg * da * (1.0 - alpha)) * inv_out_a).clamp(0.0, 1.0)
                * 255.0
                + 0.5) as u8;
            dst[di + 2] = (((sb * alpha + db * da * (1.0 - alpha)) * inv_out_a).clamp(0.0, 1.0)
                * 255.0
                + 0.5) as u8;
            dst[di + 3] = (out_a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    }
}

fn downsample_2x_box(src: &[u8], sw: u32, sh: u32) -> Vec<u8> {
    let dw = sw / 2;
    let dh = sh / 2;
    let mut dst = vec![0u8; (dw * dh * 4) as usize];
    for y in 0..dh {
        for x in 0..dw {
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            let mut a = 0.0f32;
            for oy in 0..2 {
                for ox in 0..2 {
                    let i = (((y * 2 + oy) * sw + (x * 2 + ox)) * 4) as usize;
                    let af = src[i + 3] as f32 / 255.0;
                    r += (src[i] as f32) * af;
                    g += (src[i + 1] as f32) * af;
                    b += (src[i + 2] as f32) * af;
                    a += af;
                }
            }
            let out_i = ((y * dw + x) * 4) as usize;
            if a > 1e-4 {
                dst[out_i] = (r / a).clamp(0.0, 255.0) as u8;
                dst[out_i + 1] = (g / a).clamp(0.0, 255.0) as u8;
                dst[out_i + 2] = (b / a).clamp(0.0, 255.0) as u8;
                dst[out_i + 3] = ((a * 0.25) * 255.0).clamp(0.0, 255.0) as u8;
            }
        }
    }
    dst
}

#[derive(Clone, Copy)]
pub(super) struct TransformedVert {
    pub(super) view_pos: Vec3,
    pub(super) ndc_xy: Vec2,
    pub(super) inv_w: f32,
    pub(super) depth: f32,
    pub(super) world_pos: Vec3,
    pub(super) world_normal: Vec3,
    pub(super) uv: Vec2,
    pub(super) head_norm_pos: Vec3,
    pub(super) head_mask: f32,
}

#[derive(Clone, Copy)]
pub(super) struct OutlineVert {
    ndc_xy: Vec2,
    depth: f32,
    pub(super) mask: f32,
}

pub(super) struct PrimDrawData {
    pub(super) is_head: bool,
    pub(super) texture_index: Option<usize>,
    pub(super) verts: Vec<TransformedVert>,
    pub(super) outline_verts: Vec<OutlineVert>,
}

pub(super) fn build_pose_shadow_map(
    asset: &AnimePoseAsset,
    draw_prims: &[PrimDrawData],
    light: Vec3,
) -> Option<crate::scene3d_shadow::Scene3dShadowMap> {
    let mut world_min = Vec3::splat(f32::INFINITY);
    let mut world_max = Vec3::splat(f32::NEG_INFINITY);
    for pdata in draw_prims {
        for v in &pdata.verts {
            if v.world_pos.is_finite() {
                world_min = world_min.min(v.world_pos);
                world_max = world_max.max(v.world_pos);
            }
        }
    }
    if world_min.is_finite() && world_max.is_finite() {
        let tri_iter = draw_prims.iter().enumerate().flat_map(|(p_idx, pdata)| {
            let indices = &asset.primitives[p_idx].indices;
            let vs = &pdata.verts;
            indices.as_chunks::<3>().0.iter().map(move |tri| {
                (
                    vs[tri[0] as usize].world_pos,
                    vs[tri[1] as usize].world_pos,
                    vs[tri[2] as usize].world_pos,
                )
            })
        });
        crate::scene3d_shadow::Scene3dShadowMap::build_from_world_bounds_and_tris_with_size(
            world_min, world_max, light, 1024, tri_iter,
        )
    } else {
        None
    }
}

pub(super) fn render_pose_frame(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    w: u32,
    h: u32,
    capture: Option<&mut Option<lineart::Relight>>,
) -> Vec<u8> {
    render_pose_frame_inner(asset, params, w, h, capture, false)
}

#[cfg(not(target_family = "wasm"))]
#[path = "preview.rs"]
mod preview;

fn render_pose_frame_inner(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    w: u32,
    h: u32,
    capture: Option<&mut Option<lineart::Relight>>,
    _preview: bool,
) -> Vec<u8> {
    // 1. 计算相机矩阵
    let aspect = (w as f32) / (h as f32).max(1.0);
    let fov_rad = params.fov_deg.clamp(16.0, 85.0).to_radians();
    let (cam_pos, view, proj) = AnimePoseAsset::camera_matrices(params, aspect);
    let target = params.camera_target();
    let cam_dir = (cam_pos - target).normalize_or_zero();

    // 2. 应用自定义骨骼姿态（若启用）或内置固定姿势，并叠加左右手五指姿态计算蒙皮矩阵
    let mut pose_rot_map: HashMap<&str, [f32; 3]> = HashMap::with_capacity(50);
    let hips_offset = if let Some(ref cp) = params.custom_pose {
        for (idx, &bname) in ANIME_POSE_BONE_NAMES.iter().enumerate() {
            pose_rot_map.insert(bname, cp.bone_eulers[idx]);
        }
        cp.hips_offset
    } else {
        let pose = find_builtin_pose(&params.pose_id);
        for &(bname, degs) in pose.rotations {
            pose_rot_map.insert(bname, degs);
        }
        pose.hips_offset
    };
    populate_hand_finger_rotations(true, params.left_hand, &mut pose_rot_map);
    populate_hand_finger_rotations(false, params.right_hand, &mut pose_rot_map);

    let world_mats = asset.evaluate_fk_from_rot_map(hips_offset, &pose_rot_map);

    let mut skin_mats = Vec::with_capacity(asset.skin_joints.len());
    let mut use_dqs = !asset.skin_joints.is_empty();
    for (ji, &node_idx) in asset.skin_joints.iter().enumerate() {
        let sm = world_mats[node_idx] * asset.inverse_bind_matrices[ji];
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

    // 3. 计算头部世界矩阵与相机在头部局部空间的 (yaw_deg, pitch_deg)
    let head_world_mat = asset
        .head_node_index
        .map(|hi| world_mats[hi])
        .unwrap_or(Mat4::from_translation(Vec3::new(0.0, 1.32, 0.0)));
    let head_local_off = Vec3::from_array(asset.meta.head_local_offset_gltf);
    let head_world_center = head_world_mat.transform_point3(head_local_off);
    let head_world_rot = Mat3::from_mat4(head_world_mat);
    let head_world_inv = head_world_mat.inverse();
    let head_forward = head_world_rot.col(2).normalize_or_zero();
    let head_right = head_world_rot.col(0).normalize_or_zero();
    let body_pivot_world = asset
        .hips_node_index
        .map(|hi| world_mats[hi].transform_point3(Vec3::ZERO))
        .unwrap_or(Vec3::new(0.0, 0.86, 0.0));

    let cam_in_head = head_world_inv.transform_point3(cam_pos) - head_local_off;
    let (head_yaw_deg, head_pitch_deg) = if cam_in_head.length_squared() > 1e-8 {
        let d = cam_in_head.normalize();
        let yaw = d.x.atan2(d.z).to_degrees();
        let horiz = d.x.hypot(d.z);
        let pitch = (-d.y).atan2(horiz).to_degrees();
        (yaw, pitch)
    } else {
        (0.0, 0.0)
    };

    // 4. 评估视角驱动 Morph Weights（6×7 网格或旧版 10 点 RBF + 远眼/横顔の口）
    let eff_strength = if params.anime_correct_enabled {
        params.anime_correct_strength.clamp(0.0, 1.5)
    } else {
        0.0
    };
    let mut morph_weights: HashMap<String, f32> = HashMap::new();
    if eff_strength > 1e-4 {
        if asset.use_grid_6x7 {
            evaluate_grid_6x7_weights(
                head_yaw_deg,
                head_pitch_deg,
                eff_strength,
                &mut morph_weights,
            );
        } else {
            evaluate_classic_rbf_weights(
                head_yaw_deg,
                head_pitch_deg,
                32.0,
                eff_strength,
                &mut morph_weights,
            );
            evaluate_anime_feature_weights(
                head_yaw_deg,
                eff_strength,
                0.25,
                0.85,
                &mut morph_weights,
            );
        }
    }

    // 4.5 评估体型与重力水球形变 Morph Weights（胸围 + 4 向重力 + 抬臂牵引 + 聚拢/外扩 + 通用体型扩展）
    //     使用相对静姿的纯世界旋转增量 `chest_world * chest_rest^-1`，保证静姿与 glTF 绑定坐标轴 (+X左/+Y上/+Z前) 严格对齐
    let chest_world_quat = asset
        .chest_node_index
        .map(|ci| {
            let cur_q = Quat::from_mat4(&world_mats[ci]).normalize();
            (cur_q * asset.chest_rest_world_quat.conjugate()).normalize()
        })
        .unwrap_or(Quat::IDENTITY);
    let arm_lift = compute_upper_arm_lift_factor(asset, &world_mats, chest_world_quat);
    populate_body_shape_morph_weights(
        &params.body_shape,
        asset.extra_body_morph_specs(),
        chest_world_quat,
        arm_lift,
        &mut morph_weights,
    );

    // 5. 解析光照参数
    let lighting = resolve_anime_lighting(params, cam_dir);

    // 6. 顶点变换准备（Notan / LineArt 跳过 Inverted-Hull 描边壳）
    let draw_inverted_hull = params.show_outline
        && !matches!(
            params.render_mode,
            AnimeRenderMode::Notan | AnimeRenderMode::LineArt
        );

    // 7. 对每个 Primitive 变换顶点（Morph + 蒙皮 + 头部Z压扁 + 漫画透视）
    let head_radius = asset.meta.head_radius.max(0.05);
    let head_center_view = view.transform_point3(head_world_center);
    let pivot_view = view.transform_point3(body_pivot_world);
    let head_z_flatten = 0.06f32;
    let manga_persp = if params.fov_deg > 46.0 { 0.32 } else { 0.14 };
    let outline_px = params.outline_width.clamp(0.0, 5.0) * (h as f32 / 720.0).max(0.75);
    let outline_col = Vec3::new(0.15, 0.13, 0.17);

    // 预先收集所有 Primitive 的变换结果
    let mut draw_prims: Vec<PrimDrawData> = Vec::with_capacity(asset.primitives.len());
    for prim in &asset.primitives {
        let active_morphs: Vec<(&MorphTargetData, f32)> = morph_weights
            .iter()
            .filter_map(|(name, &wt)| {
                if wt.abs() > 1e-4 {
                    prim.morphs.get(name).map(|m| (m, wt))
                } else {
                    None
                }
            })
            .collect();

        let vcount = prim.positions.len();
        let mut verts = Vec::with_capacity(vcount);
        let mut outline_verts = if draw_inverted_hull {
            Vec::with_capacity(vcount)
        } else {
            Vec::new()
        };

        let mut outline_normals = Vec::with_capacity(outline_verts.capacity());
        for i in 0..vcount {
            let mut p = prim.positions[i];
            let mut n = prim.normals[i];
            let mut n_morph_delta = Vec3::ZERO;
            for &(md, wt) in &active_morphs {
                p += md.positions[i] * wt;
                let dn = md.normals[i] * wt;
                n += dn;
                n_morph_delta += dn;
            }
            n = n.normalize_or_zero();

            // 4-bone Dual Quaternion Skinning（大角度关节弯曲与扭转保持 100% 体积，无糖果纸塌陷）
            let j = prim.joints[i];
            let bw = prim.weights[i];
            let (world_pos, world_normal, outline_rot_quat, outline_mat3) = if use_dqs {
                let dq = blend_dual_quats(&skin_dqs, j, bw);
                let (wp, wn) = dq.transform_point_and_normal(p, n);
                (wp, wn, Some(dq.real), Mat3::IDENTITY)
            } else if !skin_mats.is_empty() {
                let skin_m = skin_mats[j[0] as usize] * bw[0]
                    + skin_mats[j[1] as usize] * bw[1]
                    + skin_mats[j[2] as usize] * bw[2]
                    + skin_mats[j[3] as usize] * bw[3];
                let skin_mat3 = Mat3::from_mat4(skin_m);
                (
                    skin_m.transform_point3(p),
                    (skin_mat3 * n).normalize_or_zero(),
                    None,
                    skin_mat3,
                )
            } else {
                (p, n, Some(Quat::IDENTITY), Mat3::IDENTITY)
            };

            // 头部归一化局部坐标与遮罩
            let head_local = head_world_inv.transform_point3(world_pos) - head_local_off;
            let head_norm_pos = head_local / head_radius;
            let head_mask = if prim.is_head {
                1.0
            } else {
                1.0 - smoothstep(1.05, 1.55, head_norm_pos.length())
            };

            let mut view_pos = view.transform_point3(world_pos);
            if eff_strength > 1e-3 && head_mask > 1e-3 {
                let flatten =
                    1.0 - (head_z_flatten * eff_strength.min(1.0) * head_mask).clamp(0.0, 0.55);
                view_pos.z = head_center_view.z + (view_pos.z - head_center_view.z) * flatten;
            }
            if eff_strength > 1e-3 && manga_persp > 1e-3 {
                let rel_near = ((view_pos.z - pivot_view.z) / pivot_view.z.abs().max(0.5)).max(0.0);
                let limb_mask = 1.0 - head_mask * 0.88;
                let boost = 1.0
                    + manga_persp * eff_strength.min(1.0) * limb_mask * rel_near.powf(1.25) * 1.25;
                view_pos.x = pivot_view.x + (view_pos.x - pivot_view.x) * boost;
                view_pos.y = pivot_view.y + (view_pos.y - pivot_view.y) * boost;
            }

            let clip = proj * Vec4::new(view_pos.x, view_pos.y, view_pos.z, 1.0);
            let inv_w = if clip.w.abs() > 1e-6 {
                1.0 / clip.w
            } else {
                0.0
            };
            let ndc_x = clip.x * inv_w;
            let ndc_y = clip.y * inv_w;
            let depth = clip.z * inv_w;

            verts.push(TransformedVert {
                view_pos,
                ndc_xy: Vec2::new(ndc_x, ndc_y),
                inv_w,
                depth,
                world_pos,
                world_normal,
                uv: prim.uvs[i],
                head_norm_pos,
                head_mask,
            });

            if draw_inverted_hull {
                // 身体区域受体型/重力 Morph 变形时，将法线增量同步融入平滑描边法线，防止大胸/悬垂时轮廓线偏移
                let base_sn = if !prim.is_head && n_morph_delta.length_squared() > 1e-8 {
                    (prim.smooth_normals[i] + n_morph_delta).normalize_or_zero()
                } else {
                    prim.smooth_normals[i]
                };
                let sn_world = if let Some(rq) = outline_rot_quat {
                    rq.mul_vec3(base_sn).normalize_or_zero()
                } else {
                    (outline_mat3 * base_sn).normalize_or_zero()
                };
                outline_normals.push(sn_world);
            }
        }

        prim.body_surface.update(&mut verts, &mut outline_normals);
        if draw_inverted_hull {
            for (i, sn_world) in outline_normals.into_iter().enumerate() {
                let omask = prim.outline_masks[i];
                let view_pos = verts[i].view_pos;
                let sn_view = (Mat3::from_mat4(view) * sn_world).normalize_or_zero();
                // 透视补偿屏幕等宽描边挤出
                let world_per_px =
                    (2.0 * (-view_pos.z).max(0.15) * (fov_rad * 0.5).tan()) / (h as f32).max(1.0);
                let extrude = outline_px * world_per_px * omask;
                let out_view = view_pos
                    + Vec3::new(
                        sn_view.x * extrude,
                        sn_view.y * extrude,
                        sn_view.z * extrude * 0.25,
                    );
                let out_clip = proj * Vec4::new(out_view.x, out_view.y, out_view.z, 1.0);
                let o_inv_w = if out_clip.w.abs() > 1e-6 {
                    1.0 / out_clip.w
                } else {
                    0.0
                };
                outline_verts.push(OutlineVert {
                    ndc_xy: Vec2::new(out_clip.x * o_inv_w, out_clip.y * o_inv_w),
                    depth: out_clip.z * o_inv_w + 0.00018,
                    mask: omask,
                });
            }
        }

        draw_prims.push(PrimDrawData {
            is_head: prim.is_head,
            texture_index: prim.texture_index,
            verts,
            outline_verts,
        });
    }

    // 线稿按块完成超采样、轮廓解析和缩小，不分配整幅超采样表面。
    if params.render_mode == AnimeRenderMode::LineArt {
        return lineart::render(
            asset,
            draw_prims,
            params,
            w,
            h,
            Mat3::from_mat4(view),
            proj.y_axis.y,
            lighting.key_dir,
            capture,
        );
    }

    let shadow_map = if params.render_mode == AnimeRenderMode::Notan {
        build_pose_shadow_map(asset, &draw_prims, lighting.key_dir)
    } else {
        None
    };

    let head_fwd_xz = Vec3::new(head_forward.x, 0.0, head_forward.z + 1e-4).normalize_or_zero();
    let head_right_xz = Vec3::new(head_right.x + 1e-4, 0.0, head_right.z).normalize_or_zero();
    let light_xz =
        Vec3::new(lighting.key_dir.x, 0.0, lighting.key_dir.z + 1e-4).normalize_or_zero();
    let f_dot_l = head_fwd_xz.dot(light_xz).clamp(-1.0, 1.0);
    let r_dot_l = head_right_xz.dot(light_xz);
    let light_angle01 = f_dot_l.acos() / PI;
    let pitch_bias = (-lighting.key_dir.y * 0.16).clamp(-0.18, 0.18);
    let sdf_edge = light_angle01 + 0.02 + pitch_bias;
    let guide_ys = asset.meta.face_guide_norm_ys;

    #[cfg(not(target_family = "wasm"))]
    if _preview
        && w * h >= 65_536
        && crate::gpu_viewport::device(4).is_some()
        && let Some(frame) = preview::draw(
            asset,
            params,
            &draw_prims,
            (w, h),
            &lighting,
            cam_pos,
            head_world_center,
            head_forward,
            body_pivot_world,
            sdf_edge,
            r_dot_l,
            eff_strength,
            outline_px,
            shadow_map.as_ref(),
        )
    {
        return frame;
    }

    // 8. 背景初始化（透明或渐变棚拍背景）与常规 / Notan 光栅化
    let mut color_buf = vec![0u8; (w * h * 4) as usize];
    if !params.transparent_bg {
        for y in 0..h {
            let t = (y as f32) / (h.max(1) as f32);
            let bg = lighting.bg_top.lerp(lighting.bg_bottom, t);
            let r = (bg.x.clamp(0.0, 1.0) * 255.0) as u8;
            let g = (bg.y.clamp(0.0, 1.0) * 255.0) as u8;
            let b = (bg.z.clamp(0.0, 1.0) * 255.0) as u8;
            let row = (y * w * 4) as usize;
            for x in 0..w as usize {
                let i = row + x * 4;
                color_buf[i] = r;
                color_buf[i + 1] = g;
                color_buf[i + 2] = b;
                color_buf[i + 3] = 255;
            }
        }
    }
    let mut depth_buf = vec![f32::INFINITY; (w * h) as usize];

    // 按屏幕 Y 条带并行，避免锁竞争且完全确定性
    let band_h = 32u32;
    let num_bands = (h + band_h - 1) / band_h;
    let wf = w as f32;
    let hf = h as f32;

    let rasterize_band = |band_idx: u32, band_color: &mut [u8], band_depth: &mut [f32]| {
        let y_start = band_idx * band_h;
        let y_end = (y_start + band_h).min(h);
        let bh = y_end - y_start;
        if bh == 0 {
            return;
        }

        // Pass 1: Inverted-Hull 描边（仅绘制背面朝向三角形，平滑法线外扩）
        if draw_inverted_hull && outline_px > 0.05 {
            for (p_idx, pdata) in draw_prims.iter().enumerate() {
                let indices = &asset.primitives[p_idx].indices;
                let ovs = &pdata.outline_verts;
                for tri in indices.chunks_exact(3) {
                    let v0 = ovs[tri[0] as usize];
                    let v1 = ovs[tri[1] as usize];
                    let v2 = ovs[tri[2] as usize];
                    if v0.mask + v1.mask + v2.mask < 0.05 {
                        continue;
                    }
                    let sx0 = (v0.ndc_xy.x * 0.5 + 0.5) * wf;
                    let sy0 = (0.5 - v0.ndc_xy.y * 0.5) * hf;
                    let sx1 = (v1.ndc_xy.x * 0.5 + 0.5) * wf;
                    let sy1 = (0.5 - v1.ndc_xy.y * 0.5) * hf;
                    let sx2 = (v2.ndc_xy.x * 0.5 + 0.5) * wf;
                    let sy2 = (0.5 - v2.ndc_xy.y * 0.5) * hf;

                    // 屏幕空间有向面积：正值=正面(顺时针Y向下)，负值=背面(Inverted Hull)
                    let area = (sx1 - sx0) * (sy2 - sy0) - (sx2 - sx0) * (sy1 - sy0);
                    if area <= 1e-4 {
                        // 注意 Y 轴翻转后 CCW 正面在屏幕系为 area < 0，故背面为 area > 0
                        continue;
                    }

                    let min_y = sy0.min(sy1).min(sy2).floor() as i32;
                    let max_y = sy0.max(sy1).max(sy2).ceil() as i32;
                    if max_y < y_start as i32 || min_y >= y_end as i32 {
                        continue;
                    }
                    let min_x = (sx0.min(sx1).min(sx2).floor() as i32).max(0);
                    let max_x = (sx0.max(sx1).max(sx2).ceil() as i32).min(w as i32 - 1);
                    if min_x > max_x {
                        continue;
                    }
                    let inv_area = 1.0 / area;
                    let y0_clamped = min_y.max(y_start as i32);
                    let y1_clamped = max_y.min(y_end as i32 - 1);

                    let or = (outline_col.x * 255.0) as u8;
                    let og = (outline_col.y * 255.0) as u8;
                    let ob = (outline_col.z * 255.0) as u8;

                    for py in y0_clamped..=y1_clamped {
                        let fy = py as f32 + 0.5;
                        let local_row = (py as u32 - y_start) * w;
                        for px in min_x..=max_x {
                            let fx = px as f32 + 0.5;
                            let w0 = ((sx1 - fx) * (sy2 - fy) - (sx2 - fx) * (sy1 - fy)) * inv_area;
                            let w1 = ((sx2 - fx) * (sy0 - fy) - (sx0 - fx) * (sy2 - fy)) * inv_area;
                            let w2 = 1.0 - w0 - w1;
                            if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                                let z = w0 * v0.depth + w1 * v1.depth + w2 * v2.depth;
                                if z < -1.0 || z > 1.0 {
                                    continue;
                                }
                                let di = (local_row + px as u32) as usize;
                                if z < band_depth[di] {
                                    band_depth[di] = z;
                                    let ci = di * 4;
                                    band_color[ci] = or;
                                    band_color[ci + 1] = og;
                                    band_color[ci + 2] = ob;
                                    band_color[ci + 3] = 255;
                                }
                            }
                        }
                    }
                }
            }
        }

        // Pass 2: 主角色着色（赛璐珞 + Face SDF + 法线球面化 + 多光预设 + 辅助线）
        let base_skin = Vec3::new(0.965, 0.945, 0.933);
        let sphere_strength = 0.72
            * if params.anime_correct_enabled {
                eff_strength.min(1.0)
            } else {
                0.0
            };

        for (p_idx, pdata) in draw_prims.iter().enumerate() {
            let indices = &asset.primitives[p_idx].indices;
            let vs = &pdata.verts;
            let tex = pdata.texture_index.and_then(|ti| asset.textures.get(ti));

            for tri in indices.chunks_exact(3) {
                let v0 = vs[tri[0] as usize];
                let v1 = vs[tri[1] as usize];
                let v2 = vs[tri[2] as usize];
                if v0.view_pos.z >= -0.02 || v1.view_pos.z >= -0.02 || v2.view_pos.z >= -0.02 {
                    continue;
                }
                let sx0 = (v0.ndc_xy.x * 0.5 + 0.5) * wf;
                let sy0 = (0.5 - v0.ndc_xy.y * 0.5) * hf;
                let sx1 = (v1.ndc_xy.x * 0.5 + 0.5) * wf;
                let sy1 = (0.5 - v1.ndc_xy.y * 0.5) * hf;
                let sx2 = (v2.ndc_xy.x * 0.5 + 0.5) * wf;
                let sy2 = (0.5 - v2.ndc_xy.y * 0.5) * hf;

                // 屏幕系 Y 向下，CCW 正面有向面积 < 0
                let area = (sx1 - sx0) * (sy2 - sy0) - (sx2 - sx0) * (sy1 - sy0);
                if area >= -1e-4 {
                    continue;
                }

                let min_y = sy0.min(sy1).min(sy2).floor() as i32;
                let max_y = sy0.max(sy1).max(sy2).ceil() as i32;
                if max_y < y_start as i32 || min_y >= y_end as i32 {
                    continue;
                }
                let min_x = (sx0.min(sx1).min(sx2).floor() as i32).max(0);
                let max_x = (sx0.max(sx1).max(sx2).ceil() as i32).min(w as i32 - 1);
                if min_x > max_x {
                    continue;
                }

                let inv_area = 1.0 / area;
                let y0_clamped = min_y.max(y_start as i32);
                let y1_clamped = max_y.min(y_end as i32 - 1);

                for py in y0_clamped..=y1_clamped {
                    let fy = py as f32 + 0.5;
                    let local_row = (py as u32 - y_start) * w;
                    for px in min_x..=max_x {
                        let fx = px as f32 + 0.5;
                        let w0 = ((sx1 - fx) * (sy2 - fy) - (sx2 - fx) * (sy1 - fy)) * inv_area;
                        let w1 = ((sx2 - fx) * (sy0 - fy) - (sx0 - fx) * (sy2 - fy)) * inv_area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                            continue;
                        }
                        let z = w0 * v0.depth + w1 * v1.depth + w2 * v2.depth;
                        if z < -1.0 || z > 1.0 {
                            continue;
                        }
                        let di = (local_row + px as u32) as usize;
                        if z >= band_depth[di] {
                            continue;
                        }
                        band_depth[di] = z;

                        // 透视校正插值权重
                        let pw0 = w0 * v0.inv_w;
                        let pw1 = w1 * v1.inv_w;
                        let pw2 = w2 * v2.inv_w;
                        let inv_pw = 1.0 / (pw0 + pw1 + pw2).max(1e-8);
                        let b0 = pw0 * inv_pw;
                        let b1 = pw1 * inv_pw;
                        let b2 = pw2 * inv_pw;

                        let wpos = v0.world_pos * b0 + v1.world_pos * b1 + v2.world_pos * b2;
                        let n_raw =
                            (v0.world_normal * b0 + v1.world_normal * b1 + v2.world_normal * b2)
                                .normalize_or_zero();
                        let uv = v0.uv * b0 + v1.uv * b1 + v2.uv * b2;
                        let hnp =
                            v0.head_norm_pos * b0 + v1.head_norm_pos * b1 + v2.head_norm_pos * b2;
                        let hmask = v0.head_mask * b0 + v1.head_mask * b1 + v2.head_mask * b2;

                        let mut albedo = base_skin;
                        if params.show_texture
                            && !matches!(
                                params.render_mode,
                                AnimeRenderMode::Sketch
                                    | AnimeRenderMode::Notan
                                    | AnimeRenderMode::LineArt
                            )
                        {
                            if let Some(t) = tex {
                                let tcol = t.sample_bilinear_rgb(uv);
                                albedo = base_skin.lerp(tcol, 0.88);
                            }
                        }

                        // 前脸区域遮罩（Face SDF + 球面化法线 + 十字辅助线）
                        let face_front = smoothstep(0.45, 0.82, hmask)
                            * smoothstep(0.05, 0.38, hnp.z)
                            * (1.0 - smoothstep(0.78, 1.02, hnp.x.abs()))
                            * (1.0 - smoothstep(0.88, 1.12, hnp.y.abs()));

                        // Face SDF 光照因子
                        let face_u = (hnp.x * 0.55 + 0.5).clamp(0.0, 1.0);
                        let face_v = (hnp.y * 0.50 + 0.52).clamp(0.0, 1.0);
                        let sdf_u = if r_dot_l > 0.0 { face_u } else { 1.0 - face_u };
                        let sdf_thr = asset.sample_face_sdf(sdf_u, face_v);
                        let face_lit = smoothstep(sdf_edge - 0.045, sdf_edge + 0.045, sdf_thr);

                        // 脸部法线球面化
                        let sphere_n = (wpos - head_world_center).normalize_or_zero();
                        let anime_face_n = sphere_n.lerp(head_forward, 0.28).normalize_or_zero();
                        let sphere_mix = (face_front * sphere_strength).clamp(0.0, 1.0);
                        let n_shade = n_raw.lerp(anime_face_n, sphere_mix).normalize_or_zero();

                        let view_v = (cam_pos - wpos).normalize_or_zero();
                        let ndl = n_shade.dot(lighting.key_dir);
                        let body_lit = smoothstep(
                            lighting.cel_threshold - 0.06,
                            lighting.cel_threshold + 0.06,
                            ndl,
                        );
                        let combined_lit = body_lit + (face_lit - body_lit) * face_front;

                        let fresnel = (1.0 - n_shade.dot(view_v).clamp(0.0, 1.0)).powf(3.4);
                        let rim_mask =
                            fresnel * smoothstep(-0.15, 0.45, ndl) * lighting.rim_strength;
                        let sec_rim = if lighting.secondary_rim_strength > 1e-3 {
                            let ndl2 = n_shade.dot(lighting.secondary_rim_dir);
                            fresnel
                                * smoothstep(-0.15, 0.45, ndl2)
                                * lighting.secondary_rim_strength
                        } else {
                            0.0
                        };

                        let mut col = match params.render_mode {
                            AnimeRenderMode::Cel => {
                                let lit_c = albedo * lighting.key_color;
                                let mut dark_c = albedo * lighting.shadow_color;
                                dark_c *= 0.90 + 0.16 * (n_raw.y * 0.5 + 0.5);
                                let base = dark_c.lerp(lit_c, combined_lit);
                                base + lighting.rim_color * rim_mask * (1.0 - face_front * 0.52)
                                    + lighting.secondary_rim_color
                                        * sec_rim
                                        * (1.0 - face_front * 0.45)
                            }
                            AnimeRenderMode::Sketch => {
                                let soft = smoothstep(-0.7, 0.85, ndl) * 0.14 + 0.86;
                                let edge = (1.0 - n_raw.dot(view_v).clamp(0.0, 1.0)).powf(2.5);
                                Vec3::new(0.95, 0.955, 0.97) * soft
                                    - Vec3::new(0.06, 0.07, 0.09) * edge
                            }
                            AnimeRenderMode::Sculpt => {
                                let half_l = ndl * 0.5 + 0.5;
                                let term = smoothstep(0.32, 0.68, half_l);
                                let warm = albedo * lighting.key_color;
                                let cool = albedo
                                    * lighting.shadow_color.lerp(Vec3::new(0.55, 0.58, 0.68), 0.4);
                                let bounce =
                                    Vec3::new(0.10, 0.09, 0.11) * (-n_raw.y).clamp(0.0, 1.0);
                                cool.lerp(warm, term)
                                    + bounce
                                    + lighting.rim_color * rim_mask * 0.45
                                    + lighting.secondary_rim_color * sec_rim * 0.40
                            }
                            AnimeRenderMode::Notan => {
                                let ndl_geom = n_raw.dot(lighting.key_dir);
                                let vis = shadow_map.as_ref().map_or(1.0, |sm| {
                                    sm.sample_visibility_pcf_bilinear(
                                        wpos,
                                        n_raw,
                                        lighting.key_dir,
                                        1.25,
                                    )
                                });
                                Vec3::from_array(crate::stylized_shading::eval_notan_srgb(
                                    ndl_geom,
                                    vis,
                                    params.notan_threshold,
                                ))
                            }
                            AnimeRenderMode::LineArt => unreachable!("LineArt handled above"),
                        };

                        // 可选：脸部五官十字参考线
                        if params.show_face_guides && face_front > 0.04 {
                            let c_line = 1.0 - smoothstep(0.011, 0.022, hnp.x.abs());
                            let b_line =
                                1.0 - smoothstep(0.008, 0.018, (hnp.y - guide_ys[0]).abs());
                            let e_line =
                                1.0 - smoothstep(0.011, 0.022, (hnp.y - guide_ys[1]).abs());
                            let n_line =
                                1.0 - smoothstep(0.007, 0.017, (hnp.y - guide_ys[2]).abs());
                            let m_line =
                                1.0 - smoothstep(0.007, 0.017, (hnp.y - guide_ys[3]).abs());
                            let sec_g = b_line.max(n_line).max(m_line);
                            let pri_g = c_line.max(e_line);
                            col = col.lerp(Vec3::new(0.28, 0.55, 0.85), sec_g * face_front * 0.55);
                            col = col.lerp(Vec3::new(0.88, 0.28, 0.44), pri_g * face_front * 0.82);
                        }

                        // 可选：身体中线与结构环
                        if params.show_body_guides && hmask < 0.35 && !pdata.is_head {
                            let rx = (wpos.x - body_pivot_world.x).abs();
                            let torso_c = (1.0 - smoothstep(0.0035, 0.007, rx))
                                * smoothstep(0.15, 0.55, n_raw.z.abs())
                                * (1.0 - smoothstep(0.22, 0.30, rx));
                            let r1 = 1.0
                                - smoothstep(
                                    0.003,
                                    0.006,
                                    (wpos.y - (body_pivot_world.y + 0.23)).abs(),
                                );
                            let r2 = 1.0
                                - smoothstep(
                                    0.003,
                                    0.006,
                                    (wpos.y - (body_pivot_world.y + 0.04)).abs(),
                                );
                            let r3 = 1.0
                                - smoothstep(
                                    0.003,
                                    0.006,
                                    (wpos.y - (body_pivot_world.y - 0.12)).abs(),
                                );
                            let rings = r1.max(r2).max(r3) * (1.0 - smoothstep(0.19, 0.26, rx));
                            let bl = (torso_c * 0.65).max(rings * 0.42);
                            col = col.lerp(Vec3::new(0.24, 0.50, 0.78), bl * 0.55);
                        }

                        let ci = di * 4;
                        if params.render_mode == AnimeRenderMode::Notan {
                            band_color[ci] = (col.x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                            band_color[ci + 1] = (col.y.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                            band_color[ci + 2] = (col.z.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                        } else {
                            band_color[ci] = (col.x.clamp(0.0, 1.0) * 255.0) as u8;
                            band_color[ci + 1] = (col.y.clamp(0.0, 1.0) * 255.0) as u8;
                            band_color[ci + 2] = (col.z.clamp(0.0, 1.0) * 255.0) as u8;
                        }
                        band_color[ci + 3] = 255;
                    }
                }
            }
        }
    };

    #[cfg(not(target_family = "wasm"))]
    {
        let row_bytes = (w * 4) as usize;
        let band_color_len = (band_h as usize) * row_bytes;
        let band_depth_len = (band_h as usize) * (w as usize);
        color_buf
            .par_chunks_mut(band_color_len)
            .zip(depth_buf.par_chunks_mut(band_depth_len))
            .enumerate()
            .for_each(|(idx, (cb, db))| {
                rasterize_band(idx as u32, cb, db);
            });
    }
    #[cfg(target_family = "wasm")]
    {
        let row_bytes = (w * 4) as usize;
        let band_color_len = (band_h as usize) * row_bytes;
        let band_depth_len = (band_h as usize) * (w as usize);
        for idx in 0..num_bands as usize {
            let cs = idx * band_color_len;
            let ce = (cs + band_color_len).min(color_buf.len());
            let ds = idx * band_depth_len;
            let de = (ds + band_depth_len).min(depth_buf.len());
            rasterize_band(idx as u32, &mut color_buf[cs..ce], &mut depth_buf[ds..de]);
        }
    }
    let _ = num_bands;

    color_buf
}
