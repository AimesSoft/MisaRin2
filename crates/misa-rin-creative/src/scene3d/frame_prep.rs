use std::collections::HashMap;
use std::f32::consts::PI;

use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::anime_pose::{
    MorphTargetData, evaluate_anime_feature_weights, evaluate_classic_rbf_weights,
    evaluate_grid_6x7_weights, smoothstep,
};
use crate::scene3d_morph::{
    ParametricHeadDeformContext, collect_face_and_feature_morph_weights,
};
use crate::scene3d_shadow::Scene3dShadowMap;

use super::asset::Scene3dAsset;
use super::camera_lights::{
    CameraMatrices, ResolvedDualLights, compute_camera_matrices, resolve_scene3d_dual_lights,
};
use super::raster_binning::{OutlineRasterVert, RasterVert};
use super::{
    Scene3dHeadInfo, Scene3dRenderParams, Scene3dShadingMode, TransformedPrimitiveCache,
    TransformedSurfaceCache, is_stylized_mode, needs_material_shadow_map,
    needs_stylized_shadow_map,
};

pub(crate) struct PrimDrawData {
    pub(crate) node_index: u16,
    pub(crate) prim_index: usize,
    pub(crate) is_head: bool,
    pub(crate) double_sided: bool,
    pub(crate) texture_index: Option<usize>,
    pub(crate) base_color_factor: [f32; 4],
    pub(crate) verts: Vec<RasterVert>,
    pub(crate) outline_verts: Vec<OutlineRasterVert>,
    /// 仅在 `Scene3dShadingMode::Gouraud` 下填充，其余模式为空切片零内存开销
    pub(crate) gouraud_lights: Vec<Vec3>,
}

pub(crate) struct PreparedScene3dFrame {
    pub(crate) cam: CameraMatrices,
    pub(crate) dual_lights: ResolvedDualLights,
    pub(crate) shadow_map: Option<Scene3dShadowMap>,
    pub(crate) head_center_world: Vec3,
    pub(crate) head_forward: Vec3,
    pub(crate) outline_px: f32,
    pub(crate) r_dot_l: f32,
    pub(crate) sdf_edge: f32,
    pub(crate) guide_ys: [f32; 4],
    pub(crate) guide_opacity: f32,
    pub(crate) sphere_strength: f32,
    pub(crate) material_alpha_u32: u32,
    pub(crate) has_material_tint: bool,
    pub(crate) material_base_color: Vec3,
    pub(crate) has_normal_strength: bool,
    pub(crate) has_glow: bool,
    pub(crate) glow_rgb: Vec3,
    pub(crate) bbox: (u32, u32, u32, u32),
    pub(crate) draw_prims: Vec<PrimDrawData>,
    pub(crate) surface: Option<TransformedSurfaceCache>,
}


#[inline]
pub(crate) fn material_opacity_alpha_u32(params: &Scene3dRenderParams) -> u32 {
    let op = params.material.opacity.clamp(0.0, 1.0);
    if op >= 0.999 {
        0xFF00_0000
    } else {
        let a = (op * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
        a << 24
    }
}

#[inline]
pub(crate) fn effective_outline_argb(params: &Scene3dRenderParams) -> u32 {
    let op = params.material.opacity.clamp(0.0, 1.0);
    if op >= 0.999 {
        params.outline_argb | 0xFF00_0000
    } else {
        let a = (op * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
        (a << 24) | (params.outline_argb & 0x00FF_FFFF)
    }
}

#[inline]
fn compute_gouraud_vertex_light(
    wn: Vec3,
    dual: &ResolvedDualLights,
    ambient_strength: f32,
) -> Vec3 {
    let hemi = wn.y * 0.5 + 0.5;
    let amb = dual
        .base
        .shadow_color
        .lerp(Vec3::new(0.88, 0.90, 0.95), hemi * 0.42)
        * (0.34 + 0.48 * ambient_strength.clamp(0.0, 1.0));
    let mut light = amb;
    if dual.key_enabled {
        let ndl = wn.dot(dual.key_dir).max(0.0);
        light += dual.key_color * (ndl * 0.88);
    }
    if dual.fill_enabled {
        let ndl2 = wn.dot(dual.fill_dir).max(0.0);
        light += dual.fill_color * (ndl2 * 0.78);
    }
    light
}

/// 变换单个资产的所有可见 Primitive（支持单节点快路径与多节点场景图通用世界变换矩阵），
/// 返回 `(min_sx, min_sy, max_sx, max_sy, world_min, world_max, eff_morph_strength)`。
#[allow(clippy::too_many_arguments)]
pub(crate) fn transform_asset_primitives_into(
    asset: &Scene3dAsset,
    node_index: u16,
    node_world_mat: Mat4,
    uniform_scale_fast: Option<f32>,
    hide_head_primitives: bool,
    apply_face_deform: bool,
    params: &Scene3dRenderParams,
    cam: &CameraMatrices,
    dual_lights: &ResolvedDualLights,
    cw: u32,
    ch: u32,
    outline_world_scale: f32,
    outline_enabled: bool,
    build_surface: bool,
    draw_prims: &mut Vec<PrimDrawData>,
    surface_prims: &mut Vec<TransformedPrimitiveCache>,
) -> (f32, f32, f32, f32, Vec3, Vec3, f32) {
    let wf = cw as f32;
    let hf = ch as f32;
    let view_rot = Mat3::from_mat4(cam.view);
    let linear_mat = Mat3::from_mat4(node_world_mat);
    let linear_det = linear_mat.determinant();
    let normal_mat = if uniform_scale_fast.is_some() {
        Mat3::IDENTITY
    } else if linear_det.abs() > 1e-8 {
        linear_mat.inverse().transpose()
    } else {
        linear_mat
    };
    let node_scale_approx = uniform_scale_fast.unwrap_or_else(|| {
        let sx = linear_mat.x_axis.length();
        let sy = linear_mat.y_axis.length();
        let sz = linear_mat.z_axis.length();
        ((sx + sy + sz) / 3.0).max(0.05)
    });

    let head_center_world = if let Some(s) = uniform_scale_fast {
        asset.head_info.center * s
    } else {
        node_world_mat.transform_point3(asset.head_info.center)
    };
    let head_radius_world = (asset.head_info.radius * node_scale_approx).max(0.05);
    let inv_head_radius = 1.0 / head_radius_world;
    let head_forward = if uniform_scale_fast.is_some() {
        asset.head_info.forward.normalize_or_zero()
    } else {
        (normal_mat * asset.head_info.forward).normalize_or_zero()
    };
    let head_right = if uniform_scale_fast.is_some() {
        asset.head_info.right.normalize_or_zero()
    } else {
        (normal_mat * asset.head_info.right).normalize_or_zero()
    };
    let head_up = if uniform_scale_fast.is_some() {
        asset.head_info.up.normalize_or_zero()
    } else {
        (normal_mat * asset.head_info.up).normalize_or_zero()
    };

    let cam_in_head = {
        let d = cam.cam_pos - head_center_world;
        Vec3::new(d.dot(head_right), d.dot(head_up), d.dot(head_forward))
    };
    let (head_yaw_deg, head_pitch_deg) = if cam_in_head.length_squared() > 1e-8 {
        let d = cam_in_head.normalize();
        let yaw = d.x.atan2(d.z).to_degrees();
        let horiz = d.x.hypot(d.z);
        let pitch = (-d.y).atan2(horiz).to_degrees();
        (yaw, pitch)
    } else {
        (0.0, 0.0)
    };

    let eff_morph_strength = if asset.has_view_morphs && params.view_morph_enabled {
        params.view_morph_strength.clamp(0.0, 1.5)
    } else {
        0.0
    };
    let mut morph_weights: HashMap<String, f32> = HashMap::new();
    if eff_morph_strength > 1e-4 {
        if asset.use_grid_6x7 {
            evaluate_grid_6x7_weights(
                head_yaw_deg,
                head_pitch_deg,
                eff_morph_strength,
                &mut morph_weights,
            );
        } else {
            evaluate_classic_rbf_weights(
                head_yaw_deg,
                head_pitch_deg,
                32.0,
                eff_morph_strength,
                &mut morph_weights,
            );
            evaluate_anime_feature_weights(
                head_yaw_deg,
                eff_morph_strength,
                0.25,
                0.85,
                &mut morph_weights,
            );
        }
    }

    // 2. 收集 Face Mixer (`style_*`) 与五官 (`feat_*`) Morph 权重 + 参数化变形上下文（全默认零值 fast-path 零开销）
    let (use_style_fallback, feat_cov) = if apply_face_deform
        && (!params.face_mixer.is_neutral() || !params.facial_features.is_neutral())
    {
        collect_face_and_feature_morph_weights(
            &params.face_mixer,
            &params.facial_features,
            &asset.available_morph_names,
            &mut morph_weights,
        )
    } else {
        (false, Default::default())
    };
    let deform_ctx = ParametricHeadDeformContext::build(
        apply_face_deform && asset.head_info.has_head,
        asset.head_info.center,
        asset.head_info.radius,
        asset.head_info.right,
        asset.head_info.up,
        asset.head_info.forward,
        asset.head_info.face_guide_norm_ys,
        &params.face_mixer,
        &params.facial_features,
        use_style_fallback,
        feat_cov,
    );

    let has_head = asset.head_info.has_head;
    let is_gouraud = params.show_shading && params.shading_mode == Scene3dShadingMode::Gouraud;
    let track_world_bbox = needs_stylized_shadow_map(params)
        || needs_material_shadow_map(params, dual_lights.key_enabled);

    let mut min_sx = f32::INFINITY;
    let mut min_sy = f32::INFINITY;
    let mut max_sx = f32::NEG_INFINITY;
    let mut max_sy = f32::NEG_INFINITY;
    let mut w_min = Vec3::splat(f32::INFINITY);
    let mut w_max = Vec3::splat(f32::NEG_INFINITY);

    for (prim_index, prim) in asset.primitives.iter().enumerate() {
        if hide_head_primitives && prim.is_head {
            continue;
        }
        let mut active_morphs: Vec<(&str, &MorphTargetData, f32)> = if morph_weights.is_empty() {
            Vec::new()
        } else {
            morph_weights
                .iter()
                .filter_map(|(name, &wt)| {
                    if wt.abs() > 1e-4 {
                        prim.morphs.get(name).map(|m| (name.as_str(), m, wt))
                    } else {
                        None
                    }
                })
                .collect()
        };
        // 按名称排序确保浮点累加顺序严格确定，避免 HashMap 随机迭代顺序引起 1 ULP 抖动
        if active_morphs.len() > 1 {
            active_morphs.sort_unstable_by(|a, b| a.0.cmp(b.0));
        }

        let vcount = prim.positions.len();
        let prim_is_head = prim.is_head;
        let prim_deform_active = deform_ctx.active;
        let transform_one = |i: usize| -> (
            RasterVert,
            OutlineRasterVert,
            (f32, f32, f32, f32),
            Vec3,
            Vec3,
        ) {
            let mut lp = prim.positions[i];
            let mut ln = prim.normals[i];
            for &(_, md, wt) in &active_morphs {
                lp += md.positions[i] * wt;
                ln += md.normals[i] * wt;
            }
            ln = ln.normalize_or_zero();

            // 参数化风格兜底 + 7 部位五官精细变形 + 独立头颈转向（默认零值时跳过零开销）
            let mut sn_local = prim.smooth_normals[i];
            if prim_deform_active {
                let (dlp, dln) = deform_ctx.deform_vertex(lp, ln);
                if deform_ctx.has_direction {
                    // 描边平滑法线同步施加头部转向，避免转头时轮廓方向漂移
                    let h0 = (lp - asset.head_info.center) / asset.head_info.radius.max(0.05);
                    let rot_w = smoothstep(-1.38, -0.68, h0.y);
                    if rot_w > 1e-4 {
                        let q = if rot_w >= 0.9999 {
                            deform_ctx.dir_quat
                        } else {
                            Quat::IDENTITY.slerp(deform_ctx.dir_quat, rot_w)
                        };
                        sn_local = q.mul_vec3(sn_local).normalize_or_zero();
                    }
                }
                lp = dlp;
                ln = dln;
            }

            let (wp, wn) = if let Some(s) = uniform_scale_fast {
                (lp * s, ln)
            } else {
                (
                    node_world_mat.transform_point3(lp),
                    (normal_mat * ln).normalize_or_zero(),
                )
            };

            let head_local = {
                let d = wp - head_center_world;
                Vec3::new(d.dot(head_right), d.dot(head_up), d.dot(head_forward))
            };
            let head_norm_pos = head_local * inv_head_radius;
            let head_mask = if !has_head {
                0.0
            } else if prim_is_head {
                1.0
            } else {
                1.0 - smoothstep(1.05, 1.55, head_norm_pos.length())
            };

            let view_pos = cam.view.transform_point3(wp);
            let clip = cam.proj * Vec4::new(view_pos.x, view_pos.y, view_pos.z, 1.0);
            let inv_w = if clip.w.abs() > 1e-6 {
                1.0 / clip.w
            } else {
                0.0
            };
            let ndc_x = clip.x * inv_w;
            let ndc_y = clip.y * inv_w;
            let depth = clip.z * inv_w;
            let sx = (ndc_x * 0.5 + 0.5) * wf;
            let sy = (0.5 - ndc_y * 0.5) * hf;

            let mut bmin_x = f32::INFINITY;
            let mut bmin_y = f32::INFINITY;
            let mut bmax_x = f32::NEG_INFINITY;
            let mut bmax_y = f32::NEG_INFINITY;
            if view_pos.z < -0.02 && sx.is_finite() && sy.is_finite() {
                bmin_x = sx;
                bmin_y = sy;
                bmax_x = sx;
                bmax_y = sy;
            }

            let rv = RasterVert {
                view_pos,
                screen_xy: Vec2::new(sx, sy),
                inv_w,
                depth,
                local_pos: lp,
                world_pos: wp,
                world_normal: wn,
                uv: prim.uvs[i],
                head_norm_pos,
                head_mask,
            };

            let ov = if outline_enabled {
                let omask = prim.outline_masks[i];
                let sn_world = if uniform_scale_fast.is_some() {
                    sn_local
                } else {
                    (normal_mat * sn_local).normalize_or_zero()
                };
                let sn_view = (view_rot * sn_world).normalize_or_zero();
                let extrude = (-view_pos.z).max(0.15) * outline_world_scale * omask;
                let out_view = view_pos
                    + Vec3::new(
                        sn_view.x * extrude,
                        sn_view.y * extrude,
                        sn_view.z * extrude * 0.25,
                    );
                let out_clip = cam.proj * Vec4::new(out_view.x, out_view.y, out_view.z, 1.0);
                let o_inv_w = if out_clip.w.abs() > 1e-6 {
                    1.0 / out_clip.w
                } else {
                    0.0
                };
                let osx = (out_clip.x * o_inv_w * 0.5 + 0.5) * wf;
                let osy = (0.5 - out_clip.y * o_inv_w * 0.5) * hf;
                if out_view.z < -0.02 && osx.is_finite() && osy.is_finite() {
                    bmin_x = bmin_x.min(osx);
                    bmin_y = bmin_y.min(osy);
                    bmax_x = bmax_x.max(osx);
                    bmax_y = bmax_y.max(osy);
                }
                OutlineRasterVert {
                    screen_xy: Vec2::new(osx, osy),
                    depth: out_clip.z * o_inv_w + 0.00018,
                    mask: omask,
                }
            } else {
                OutlineRasterVert::default()
            };

            let (pw_min, pw_max) = if track_world_bbox {
                (wp, wp)
            } else {
                (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY))
            };
            (rv, ov, (bmin_x, bmin_y, bmax_x, bmax_y), pw_min, pw_max)
        };

        let mut verts = vec![RasterVert::default(); vcount];
        let mut outline_verts = if outline_enabled {
            vec![OutlineRasterVert::default(); vcount]
        } else {
            Vec::new()
        };

        #[cfg(not(target_family = "wasm"))]
        let (p_min_x, p_min_y, p_max_x, p_max_y, pw0, pw1) = if vcount >= 1024 {
            const CHUNK: usize = 256;
            if outline_enabled {
                verts
                    .par_chunks_mut(CHUNK)
                    .zip(outline_verts.par_chunks_mut(CHUNK))
                    .enumerate()
                    .map(|(ci, (v_chunk, o_chunk))| {
                        let base = ci * CHUNK;
                        let mut lx0 = f32::INFINITY;
                        let mut ly0 = f32::INFINITY;
                        let mut lx1 = f32::NEG_INFINITY;
                        let mut ly1 = f32::NEG_INFINITY;
                        let mut lwm0 = Vec3::splat(f32::INFINITY);
                        let mut lwm1 = Vec3::splat(f32::NEG_INFINITY);
                        for k in 0..v_chunk.len() {
                            let (rv, ov, (x0, y0, x1, y1), wm0, wm1) = transform_one(base + k);
                            v_chunk[k] = rv;
                            o_chunk[k] = ov;
                            lx0 = lx0.min(x0);
                            ly0 = ly0.min(y0);
                            lx1 = lx1.max(x1);
                            ly1 = ly1.max(y1);
                            if track_world_bbox {
                                lwm0 = lwm0.min(wm0);
                                lwm1 = lwm1.max(wm1);
                            }
                        }
                        (lx0, ly0, lx1, ly1, lwm0, lwm1)
                    })
                    .reduce(
                        || {
                            (
                                f32::INFINITY,
                                f32::INFINITY,
                                f32::NEG_INFINITY,
                                f32::NEG_INFINITY,
                                Vec3::splat(f32::INFINITY),
                                Vec3::splat(f32::NEG_INFINITY),
                            )
                        },
                        |a, b| {
                            (
                                a.0.min(b.0),
                                a.1.min(b.1),
                                a.2.max(b.2),
                                a.3.max(b.3),
                                a.4.min(b.4),
                                a.5.max(b.5),
                            )
                        },
                    )
            } else {
                verts
                    .par_chunks_mut(CHUNK)
                    .enumerate()
                    .map(|(ci, v_chunk)| {
                        let base = ci * CHUNK;
                        let mut lx0 = f32::INFINITY;
                        let mut ly0 = f32::INFINITY;
                        let mut lx1 = f32::NEG_INFINITY;
                        let mut ly1 = f32::NEG_INFINITY;
                        let mut lwm0 = Vec3::splat(f32::INFINITY);
                        let mut lwm1 = Vec3::splat(f32::NEG_INFINITY);
                        for k in 0..v_chunk.len() {
                            let (rv, _, (x0, y0, x1, y1), wm0, wm1) = transform_one(base + k);
                            v_chunk[k] = rv;
                            lx0 = lx0.min(x0);
                            ly0 = ly0.min(y0);
                            lx1 = lx1.max(x1);
                            ly1 = ly1.max(y1);
                            if track_world_bbox {
                                lwm0 = lwm0.min(wm0);
                                lwm1 = lwm1.max(wm1);
                            }
                        }
                        (lx0, ly0, lx1, ly1, lwm0, lwm1)
                    })
                    .reduce(
                        || {
                            (
                                f32::INFINITY,
                                f32::INFINITY,
                                f32::NEG_INFINITY,
                                f32::NEG_INFINITY,
                                Vec3::splat(f32::INFINITY),
                                Vec3::splat(f32::NEG_INFINITY),
                            )
                        },
                        |a, b| {
                            (
                                a.0.min(b.0),
                                a.1.min(b.1),
                                a.2.max(b.2),
                                a.3.max(b.3),
                                a.4.min(b.4),
                                a.5.max(b.5),
                            )
                        },
                    )
            }
        } else {
            let mut lx0 = f32::INFINITY;
            let mut ly0 = f32::INFINITY;
            let mut lx1 = f32::NEG_INFINITY;
            let mut ly1 = f32::NEG_INFINITY;
            let mut lwm0 = Vec3::splat(f32::INFINITY);
            let mut lwm1 = Vec3::splat(f32::NEG_INFINITY);
            for i in 0..vcount {
                let (rv, ov, (x0, y0, x1, y1), wm0, wm1) = transform_one(i);
                verts[i] = rv;
                if outline_enabled {
                    outline_verts[i] = ov;
                }
                lx0 = lx0.min(x0);
                ly0 = ly0.min(y0);
                lx1 = lx1.max(x1);
                ly1 = ly1.max(y1);
                if track_world_bbox {
                    lwm0 = lwm0.min(wm0);
                    lwm1 = lwm1.max(wm1);
                }
            }
            (lx0, ly0, lx1, ly1, lwm0, lwm1)
        };

        #[cfg(target_family = "wasm")]
        let (p_min_x, p_min_y, p_max_x, p_max_y, pw0, pw1) = {
            let mut lx0 = f32::INFINITY;
            let mut ly0 = f32::INFINITY;
            let mut lx1 = f32::NEG_INFINITY;
            let mut ly1 = f32::NEG_INFINITY;
            let mut lwm0 = Vec3::splat(f32::INFINITY);
            let mut lwm1 = Vec3::splat(f32::NEG_INFINITY);
            for i in 0..vcount {
                let (rv, ov, (x0, y0, x1, y1), wm0, wm1) = transform_one(i);
                verts[i] = rv;
                if outline_enabled {
                    outline_verts[i] = ov;
                }
                lx0 = lx0.min(x0);
                ly0 = ly0.min(y0);
                lx1 = lx1.max(x1);
                ly1 = ly1.max(y1);
                if track_world_bbox {
                    lwm0 = lwm0.min(wm0);
                    lwm1 = lwm1.max(wm1);
                }
            }
            (lx0, ly0, lx1, ly1, lwm0, lwm1)
        };

        min_sx = min_sx.min(p_min_x);
        min_sy = min_sy.min(p_min_y);
        max_sx = max_sx.max(p_max_x);
        max_sy = max_sy.max(p_max_y);
        if track_world_bbox {
            w_min = w_min.min(pw0);
            w_max = w_max.max(pw1);
        }

        if build_surface {
            let mut positions_local = Vec::with_capacity(vcount);
            let mut positions_world = Vec::with_capacity(vcount);
            let mut normals_local = Vec::with_capacity(vcount);
            let mut normals_world = Vec::with_capacity(vcount);
            let mut screen_xy = Vec::with_capacity(vcount);
            let mut inv_w_vec = Vec::with_capacity(vcount);
            let mut depths_vec = Vec::with_capacity(vcount);
            for rv in &verts {
                positions_local.push(rv.local_pos);
                positions_world.push(rv.world_pos);
                normals_local.push(rv.world_normal);
                normals_world.push(rv.world_normal);
                screen_xy.push(rv.screen_xy);
                inv_w_vec.push(rv.inv_w);
                depths_vec.push(rv.depth);
            }
            surface_prims.push(TransformedPrimitiveCache {
                double_sided: prim.double_sided,
                positions_local,
                positions_world,
                normals_local,
                normals_world,
                uvs: prim.uvs.clone(),
                screen_xy,
                inv_w: inv_w_vec,
                depths: depths_vec,
                indices: prim.indices.clone(),
            });
        }

        let gouraud_lights = if is_gouraud {
            verts
                .iter()
                .map(|rv| {
                    compute_gouraud_vertex_light(
                        rv.world_normal,
                        dual_lights,
                        params.ambient_strength,
                    )
                })
                .collect()
        } else {
            Vec::new()
        };

        draw_prims.push(PrimDrawData {
            node_index,
            prim_index,
            is_head: prim.is_head,
            double_sided: prim.double_sided,
            texture_index: prim.texture_index,
            base_color_factor: prim.base_color_factor,
            verts,
            outline_verts,
            gouraud_lights,
        });
    }

    (
        min_sx,
        min_sy,
        max_sx,
        max_sy,
        w_min,
        w_max,
        eff_morph_strength,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn finalize_prepared_frame(
    head_info: Scene3dHeadInfo,
    has_view_morphs: bool,
    eff_morph_strength: f32,
    head_world_mat: Mat4,
    cam: CameraMatrices,
    dual_lights: ResolvedDualLights,
    shadow_map: Option<Scene3dShadowMap>,
    outline_px: f32,
    params: &Scene3dRenderParams,
    cw: u32,
    ch: u32,
    min_sx: f32,
    min_sy: f32,
    max_sx: f32,
    max_sy: f32,
    draw_prims: Vec<PrimDrawData>,
    surface: Option<TransformedSurfaceCache>,
) -> PreparedScene3dFrame {
    let wf = cw as f32;
    let hf = ch as f32;
    let head_center_world = head_world_mat.transform_point3(head_info.center);
    let head_rot = Mat3::from_mat4(head_world_mat);
    let dir_q = if !params.facial_features.direction.is_neutral() {
        params.facial_features.direction.rotation_quat()
    } else {
        Quat::IDENTITY
    };
    let head_forward = (head_rot * (dir_q * head_info.forward)).normalize_or_zero();
    let head_right = (head_rot * (dir_q * head_info.right)).normalize_or_zero();

    let head_fwd_xz = Vec3::new(head_forward.x, 0.0, head_forward.z + 1e-4).normalize_or_zero();
    let head_right_xz = Vec3::new(head_right.x + 1e-4, 0.0, head_right.z).normalize_or_zero();
    let light_xz =
        Vec3::new(dual_lights.key_dir.x, 0.0, dual_lights.key_dir.z + 1e-4).normalize_or_zero();
    let f_dot_l = head_fwd_xz.dot(light_xz).clamp(-1.0, 1.0);
    let r_dot_l = head_right_xz.dot(light_xz);
    let light_angle01 = f_dot_l.acos() / PI;
    let pitch_bias = (-dual_lights.key_dir.y * 0.16).clamp(-0.18, 0.18);
    let sdf_edge = light_angle01 + 0.02 + pitch_bias;
    let guide_ys = head_info.face_guide_norm_ys;
    let guide_opacity = params.guide_opacity.clamp(0.0, 1.0);
    let sphere_strength = if head_info.has_head && params.shading_mode == Scene3dShadingMode::Cel {
        0.65 * if has_view_morphs {
            eff_morph_strength.min(1.0).max(0.5)
        } else {
            0.5
        }
    } else {
        0.0
    };

    let bbox = if !min_sx.is_finite()
        || !min_sy.is_finite()
        || max_sx < 0.0
        || max_sy < 0.0
        || min_sx >= wf
        || min_sy >= hf
    {
        (0, 0, 0, 0)
    } else {
        let pad = if params.shading_mode == Scene3dShadingMode::LineArt {
            (params.line_width.clamp(0.4, 6.0) * 0.5).ceil() as i32 + 2
        } else {
            2
        };
        let bx0 = (min_sx.floor() as i32 - pad).clamp(0, cw as i32 - 1) as u32;
        let by0 = (min_sy.floor() as i32 - pad).clamp(0, ch as i32 - 1) as u32;
        let bx1 = (max_sx.ceil() as i32 + pad).clamp(bx0 as i32 + 1, cw as i32) as u32;
        let by1 = (max_sy.ceil() as i32 + pad).clamp(by0 as i32 + 1, ch as i32) as u32;
        (bx0, by0, bx1 - bx0, by1 - by0)
    };

    let mat = &params.material;
    let material_base_color = Vec3::from_array(mat.base_color).clamp(Vec3::ZERO, Vec3::ONE);
    let has_material_tint = (material_base_color - Vec3::ONE).length_squared() > 1e-6;
    let has_normal_strength = (mat.normal_strength - 1.0).abs() > 1e-3;
    let glow_str = mat.glow_strength.clamp(0.0, 4.0);
    let glow_rgb = Vec3::from_array(mat.glow_color).clamp(Vec3::ZERO, Vec3::ONE) * glow_str;
    let has_glow = glow_rgb.length_squared() > 1e-7;
    let material_alpha_u32 = material_opacity_alpha_u32(params);

    PreparedScene3dFrame {
        cam,
        dual_lights,
        shadow_map,
        head_center_world,
        head_forward,
        outline_px,
        r_dot_l,
        sdf_edge,
        guide_ys,
        guide_opacity,
        sphere_strength,
        material_alpha_u32,
        has_material_tint,
        material_base_color,
        has_normal_strength,
        has_glow,
        glow_rgb,
        bbox,
        draw_prims,
        surface,
    }
}

/// 预处理当前帧的相机、视角/风格/五官形变 Morph、双光源、局部自阴影、并行顶点变换与紧凑屏幕包围盒。
/// 当 `build_surface == false`（交互拖拽快速路径）时完全跳过 `TransformedSurfaceCache` 分配与索引拷贝。
pub(super) fn prepare_scene3d_frame(
    asset: &Scene3dAsset,
    params: &Scene3dRenderParams,
    cw: u32,
    ch: u32,
    build_surface: bool,
) -> PreparedScene3dFrame {
    let interactive = !build_surface;
    let cam = compute_camera_matrices(&params.camera, cw, ch);
    let model_scale = params.camera.model_scale.clamp(0.1, 10.0);
    let model_mat = Mat4::from_scale(Vec3::splat(model_scale));

    let dual_lights = resolve_scene3d_dual_lights(params, cam.cam_dir);
    let hf = ch as f32;
    let outline_px = if params.show_outline && !is_stylized_mode(params.shading_mode) {
        params.outline_width.clamp(0.0, 6.0) * (hf / 720.0).max(0.75)
    } else {
        0.0
    };
    let outline_enabled = outline_px > 0.05;
    let half_fov_tan = (cam.fov_rad * 0.5).tan();
    let outline_world_scale = if outline_enabled {
        (2.0 * half_fov_tan * outline_px) / hf.max(1.0)
    } else {
        0.0
    };

    let mut draw_prims = Vec::with_capacity(asset.primitives.len());
    let mut surface_prims = if build_surface {
        Vec::with_capacity(asset.primitives.len())
    } else {
        Vec::new()
    };

    let (min_sx, min_sy, max_sx, max_sy, w_min, w_max, eff_morph_strength) =
        transform_asset_primitives_into(
            asset,
            0,
            model_mat,
            Some(model_scale),
            false,
            true,
            params,
            &cam,
            &dual_lights,
            cw,
            ch,
            outline_world_scale,
            outline_enabled,
            build_surface,
            &mut draw_prims,
            &mut surface_prims,
        );

    let want_stylized_shadow = needs_stylized_shadow_map(params);
    let shadow_map = if want_stylized_shadow {
        let map_size = if interactive { 512 } else { 1024 };
        let tri_iter = draw_prims.iter().flat_map(|pdata| {
            let indices = &asset.primitives[pdata.prim_index].indices;
            let vs = &pdata.verts;
            indices.chunks_exact(3).map(move |t| {
                (
                    vs[t[0] as usize].world_pos,
                    vs[t[1] as usize].world_pos,
                    vs[t[2] as usize].world_pos,
                )
            })
        });
        Scene3dShadowMap::build_from_world_bounds_and_tris_with_size(
            w_min,
            w_max,
            dual_lights.key_dir,
            map_size,
            tri_iter,
        )
    } else if needs_material_shadow_map(params, dual_lights.key_enabled) {
        let tri_iter = draw_prims.iter().flat_map(|pdata| {
            let indices = &asset.primitives[pdata.prim_index].indices;
            let vs = &pdata.verts;
            indices.chunks_exact(3).map(move |t| {
                (
                    vs[t[0] as usize].world_pos,
                    vs[t[1] as usize].world_pos,
                    vs[t[2] as usize].world_pos,
                )
            })
        });
        Scene3dShadowMap::build_from_world_bounds_and_tris(
            w_min,
            w_max,
            dual_lights.key_dir,
            tri_iter,
        )
    } else {
        None
    };

    let surface = if build_surface {
        Some(TransformedSurfaceCache {
            primitives: surface_prims,
            view: cam.view,
            proj: cam.proj,
            view_proj: cam.view_proj,
            model_mat,
            cam_pos: cam.cam_pos,
            canvas_w: cw,
            canvas_h: ch,
        })
    } else {
        None
    };

    finalize_prepared_frame(
        asset.head_info,
        asset.has_view_morphs,
        eff_morph_strength,
        model_mat,
        cam,
        dual_lights,
        shadow_map,
        outline_px,
        params,
        cw,
        ch,
        min_sx,
        min_sy,
        max_sx,
        max_sy,
        draw_prims,
        surface,
    )
}

