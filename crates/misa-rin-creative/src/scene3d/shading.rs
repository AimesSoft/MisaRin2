use std::f32::consts::PI;

use glam::{Vec2, Vec3};

use crate::anime_pose::{DecodedTexture, sample_face_sdf, smoothstep};
use crate::scene3d_shadow::Scene3dShadowMap;
use crate::stylized_shading::{
    STYLIZED_PAPER_SRGB, eval_lineart_toon_shade_srgb, eval_notan_srgb,
};

use super::asset::Scene3dAsset;
use super::camera_lights::ResolvedDualLights;
use super::color_blend::{
    blend_rgb_over, pack_argb_f32, porter_duff_over_argb, unpack_argb_f32,
};
use super::frame_prep::{PrimDrawData, PreparedScene3dFrame};
use super::raster_binning::RasterVert;
use super::{
    Scene3dGBufferPixel, Scene3dGuideMode, Scene3dRenderParams, Scene3dShadingMode,
    is_stylized_mode,
};

#[inline(always)]
fn eval_ggx_direct(
    n: Vec3,
    v: Vec3,
    l: Vec3,
    light_col: Vec3,
    f0: Vec3,
    roughness: f32,
    metallic: f32,
) -> (Vec3, Vec3) {
    let ndl = n.dot(l).max(0.0);
    if ndl <= 1e-5 {
        return (Vec3::ZERO, Vec3::ZERO);
    }
    let ndv = n.dot(v).max(1e-4);
    let h = (v + l).normalize_or_zero();
    let ndh = n.dot(h).max(0.0);
    let hdv = h.dot(v).clamp(0.0, 1.0);

    let a = roughness * roughness;
    let a2 = a * a;
    let denom_d = ndh * ndh * (a2 - 1.0) + 1.0;
    let d_ggx = a2 / (PI * denom_d * denom_d).max(1e-5);

    let k = (roughness + 1.0) * (roughness + 1.0) * 0.125;
    let g_v = ndv / (ndv * (1.0 - k) + k).max(1e-4);
    let g_l = ndl / (ndl * (1.0 - k) + k).max(1e-4);
    let g_smith = g_v * g_l;

    let om = 1.0 - hdv;
    let om2 = om * om;
    let fresnel = f0 + (Vec3::ONE - f0) * (om2 * om2 * om);

    let spec = (d_ggx * g_smith / (4.0 * ndv * ndl).max(1e-4)) * fresnel * light_col * ndl;
    let kd = (Vec3::ONE - fresnel) * (1.0 - metallic);
    let diff = kd * light_col * ndl;
    (diff, spec)
}

#[inline(never)]
pub(super) fn apply_normal_strength_cold(
    has_head: bool,
    head_center_world: Vec3,
    wpos: Vec3,
    view_v: Vec3,
    n_geom: Vec3,
    normal_strength: f32,
) -> Vec3 {
    let ns = normal_strength.clamp(0.0, 2.0);
    let smooth_ref = if has_head {
        (wpos - head_center_world).normalize_or_zero()
    } else {
        view_v
    };
    if ns <= 1.0 {
        smooth_ref.lerp(n_geom, ns).normalize_or_zero()
    } else {
        (n_geom + (n_geom - smooth_ref) * (ns - 1.0) * 0.65).normalize_or_zero()
    }
}

#[inline(never)]
fn sample_shadow_factor_cold(
    sm: &Scene3dShadowMap,
    wpos: Vec3,
    n_geom: Vec3,
    key_dir: Vec3,
    shadow_softness: f32,
    shadow_strength: f32,
) -> f32 {
    let vis = sm.sample_visibility_pcf2x2(wpos, n_geom, key_dir, shadow_softness);
    1.0 - (1.0 - vis) * shadow_strength.clamp(0.0, 1.0)
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn eval_phong_shading_cold(
    params: &Scene3dRenderParams,
    dual: &ResolvedDualLights,
    n_raw: Vec3,
    view_v: Vec3,
    shadow_factor: f32,
    rim_mask: f32,
    sec_rim: f32,
) -> (Vec3, Vec3) {
    let lighting = &dual.base;
    let mat = &params.material;
    let rough = mat.roughness.clamp(0.04, 1.0);
    let shininess = 8.0 + (1.0 - rough).powi(2) * 120.0;
    let spec_col = Vec3::from_array(mat.specular_color).clamp(Vec3::ZERO, Vec3::ONE);
    let spec_scale = (0.12 + (1.0 - rough) * 0.55).clamp(0.05, 0.85);
    let hemi = n_raw.y * 0.5 + 0.5;
    let amb_c = lighting
        .shadow_color
        .lerp(Vec3::new(0.90, 0.92, 0.96), hemi * 0.48)
        * (0.30 + 0.48 * params.ambient_strength.clamp(0.0, 1.0));
    let mut m = amb_c;
    let mut a =
        lighting.rim_color * rim_mask * 0.28 + lighting.secondary_rim_color * sec_rim * 0.24;
    if dual.key_enabled {
        let d = n_raw.dot(dual.key_dir).max(0.0) * shadow_factor;
        m += dual.key_color * (d * 0.92);
        if d > 1e-4 {
            let hv = (dual.key_dir + view_v).normalize_or_zero();
            let nh = n_raw.dot(hv).max(0.0);
            let sp = nh.powf(shininess) * spec_scale * shadow_factor;
            a += dual.key_color * spec_col * sp;
        }
    }
    if dual.fill_enabled {
        let d2 = n_raw.dot(dual.fill_dir).max(0.0);
        m += dual.fill_color * (d2 * 0.82);
        if d2 > 1e-4 {
            let hv2 = (dual.fill_dir + view_v).normalize_or_zero();
            let nh2 = n_raw.dot(hv2).max(0.0);
            let sp2 = nh2.powf(shininess) * (spec_scale * 0.65);
            a += dual.fill_color * spec_col * sp2;
        }
    }
    (m, a)
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn eval_realistic_pbr_shading_cold(
    params: &Scene3dRenderParams,
    dual: &ResolvedDualLights,
    albedo: Vec3,
    n_raw: Vec3,
    view_v: Vec3,
    ndotv: f32,
    shadow_factor: f32,
    rim_mask: f32,
    sec_rim: f32,
) -> (Vec3, Vec3) {
    let lighting = &dual.base;
    let mat = &params.material;
    let rough = mat.roughness.clamp(0.04, 1.0);
    let metallic = mat.metallic.clamp(0.0, 1.0);
    let spec_tint = Vec3::from_array(mat.specular_color).clamp(Vec3::ZERO, Vec3::ONE);
    let ao_str = mat.ao_strength.clamp(0.0, 1.5);
    let cavity_ao = (0.58 + 0.42 * (n_raw.y * 0.5 + 0.5)) * (0.78 + 0.22 * ndotv);
    let ao = (1.0 - (1.0 - cavity_ao) * ao_str).clamp(0.22, 1.0);

    let f0 = (Vec3::splat(0.04) * spec_tint).lerp(albedo * spec_tint, metallic);
    let hemi = n_raw.y * 0.5 + 0.5;
    let sky_col = Vec3::new(0.86, 0.90, 0.98);
    let ground_col = lighting.shadow_color * 0.65;
    let env_diff = ground_col.lerp(sky_col, hemi)
        * (0.24 + 0.52 * params.ambient_strength.clamp(0.0, 1.0))
        * (1.0 - metallic)
        * ao;

    let refl_dir = (-view_v + n_raw * (2.0 * n_raw.dot(view_v))).normalize_or_zero();
    let refl_hemi = refl_dir.y * 0.5 + 0.5;
    let env_spec_col = Vec3::new(0.18, 0.20, 0.24).lerp(
        Vec3::new(0.82, 0.87, 0.95),
        smoothstep(0.15, 0.85, refl_hemi),
    );
    let om_nv = 1.0 - ndotv;
    let f_env = f0
        + (Vec3::splat((1.0 - rough).max(0.04)).max(f0) - f0)
            * (om_nv * om_nv * om_nv * om_nv * om_nv);
    let env_spec = env_spec_col * f_env * (1.0 - rough * 0.68) * ao * 0.65;

    let mut m = env_diff;
    let mut a = env_spec
        + lighting.rim_color * rim_mask * 0.18 * (1.0 - rough * 0.5)
        + lighting.secondary_rim_color * sec_rim * 0.14;

    if dual.key_enabled {
        let (d_key, s_key) = eval_ggx_direct(
            n_raw,
            view_v,
            dual.key_dir,
            dual.key_color * shadow_factor,
            f0,
            rough,
            metallic,
        );
        m += d_key;
        a += s_key;
    }
    if dual.fill_enabled {
        let (d_fill, s_fill) = eval_ggx_direct(
            n_raw,
            view_v,
            dual.fill_dir,
            dual.fill_color,
            f0,
            rough,
            metallic,
        );
        m += d_fill;
        a += s_fill;
    }
    (m, a)
}

/// 单像素表面属性着色求值（被完整 G-Buffer 渲染、交互快速渲染与多节点场景图严格共用，保证逐像素 100% 一致）。
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn evaluate_surface_pixel(
    asset: &Scene3dAsset,
    params: &Scene3dRenderParams,
    prepared: &PreparedScene3dFrame,
    pdata: &PrimDrawData,
    tex: Option<&DecodedTexture>,
    bcf: Vec3,
    i0: usize,
    i1: usize,
    i2: usize,
    w0: f32,
    w1: f32,
    w2: f32,
    normal_sign: f32,
    need_uv: bool,
) -> ([u8; 3], Vec2, f32, Vec3, [f32; 3], [f32; 3], u32) {
    let vs = &pdata.verts;
    let v0 = &vs[i0];
    let v1 = &vs[i1];
    let v2 = &vs[i2];

    // 透视校正插值
    let pw0 = w0 * v0.inv_w;
    let pw1 = w1 * v1.inv_w;
    let pw2 = w2 * v2.inv_w;
    let inv_pw = 1.0 / (pw0 + pw1 + pw2).max(1e-8);
    let b0 = pw0 * inv_pw;
    let b1 = pw1 * inv_pw;
    let b2 = pw2 * inv_pw;

    let stylized = is_stylized_mode(params.shading_mode);
    let want_guide = params.guide_mode != Scene3dGuideMode::Off && prepared.guide_opacity > 1e-4;
    let wpos = v0.world_pos * b0 + v1.world_pos * b1 + v2.world_pos * b2;
    let n_geom = ((v0.world_normal * b0 + v1.world_normal * b1 + v2.world_normal * b2)
        * normal_sign)
        .normalize_or_zero();
    let uv = if need_uv || want_guide || (!stylized && params.show_base_texture) {
        v0.uv * b0 + v1.uv * b1 + v2.uv * b2
    } else {
        Vec2::ZERO
    };
    let (hnp, hmask) = if asset.head_info.has_head && (params.show_shading || want_guide) {
        (
            v0.head_norm_pos * b0 + v1.head_norm_pos * b1 + v2.head_norm_pos * b2,
            v0.head_mask * b0 + v1.head_mask * b1 + v2.head_mask * b2,
        )
    } else {
        (Vec3::ZERO, 0.0)
    };

    // 前脸区域遮罩与 Face SDF
    let face_front =
        if asset.head_info.has_head && hmask > 0.01 && (params.show_shading || want_guide) {
            smoothstep(0.45, 0.82, hmask)
                * smoothstep(0.05, 0.38, hnp.z)
                * (1.0 - smoothstep(0.78, 1.02, hnp.x.abs()))
                * (1.0 - smoothstep(0.88, 1.12, hnp.y.abs()))
        } else {
            0.0
        };

    let view_v = (prepared.cam.cam_pos - wpos).normalize_or_zero();
    // 可选法线强度调节（默认 1.0 跳过零开销，冷分支不内联）
    let n_raw = if prepared.has_normal_strength {
        apply_normal_strength_cold(
            asset.head_info.has_head,
            prepared.head_center_world,
            wpos,
            view_v,
            n_geom,
            params.material.normal_strength,
        )
    } else {
        n_geom
    };
    let ndotv = n_raw.dot(view_v).clamp(0.0, 1.0);

    // 商业级二分（Notan）与线稿（LineArt）专用着色分支（零条纹双线性 3×3 PCF 阴影）
    let (albedo, light_rgb, add_rgb) = if stylized {
        let dual = &prepared.dual_lights;
        let vis = if let Some(ref sm) = prepared.shadow_map {
            sm.sample_visibility_pcf_bilinear(wpos, n_geom, dual.key_dir, 1.25)
        } else {
            1.0
        };
        let srgb = match params.shading_mode {
            Scene3dShadingMode::Notan => {
                let ndl = if dual.key_enabled {
                    n_raw.dot(dual.key_dir)
                } else {
                    -1.0
                };
                eval_notan_srgb(ndl, vis, params.notan_threshold)
            }
            Scene3dShadingMode::LineArt => {
                if params.line_shade {
                    let ndl = if dual.key_enabled {
                        n_raw.dot(dual.key_dir)
                    } else {
                        0.0
                    };
                    eval_lineart_toon_shade_srgb(ndl, vis, [1.0, 1.0, 1.0], params.toon_steps)
                } else {
                    STYLIZED_PAPER_SRGB
                }
            }
            _ => unreachable!(),
        };
        (Vec3::from_array(srgb), Vec3::ONE, Vec3::ZERO)
    } else {
        // 底模反照率（支持 PBR 材质 base_color 覆写；默认 [1,1,1] 走零开销快路径）
        let default_clay = Vec3::ONE;
        let mut albedo = if !params.show_shading {
            if params.show_base_texture {
                if let Some(t) = tex {
                    (t.sample_bilinear_rgb(uv) * bcf).clamp(Vec3::ZERO, Vec3::ONE)
                } else {
                    (default_clay * bcf).clamp(Vec3::ZERO, Vec3::ONE)
                }
            } else {
                Vec3::ONE
            }
        } else if params.shading_mode == Scene3dShadingMode::Sketch {
            Vec3::new(0.96, 0.965, 0.975)
        } else if params.show_base_texture {
            if let Some(t) = tex {
                (t.sample_bilinear_rgb(uv) * bcf).clamp(Vec3::ZERO, Vec3::ONE)
            } else {
                (default_clay * bcf).clamp(Vec3::ZERO, Vec3::ONE)
            }
        } else {
            default_clay
        };
        if prepared.has_material_tint && (params.show_shading || params.show_base_texture) {
            albedo = (albedo * prepared.material_base_color).clamp(Vec3::ZERO, Vec3::ONE);
        }

        // 将着色拆分为线性乘性光 light_rgb 与加性光 add_rgb，确保 G-Buffer 重合成与交互直写完全一致
        let (light_rgb, add_rgb) = if !params.show_shading {
            (Vec3::ONE, Vec3::ZERO)
        } else {
            let dual = &prepared.dual_lights;
            let lighting = &dual.base;
            let n_shade = if face_front > 1e-3 && prepared.sphere_strength > 1e-3 {
                let sphere_n = (wpos - prepared.head_center_world).normalize_or_zero();
                let anime_face_n = sphere_n
                    .lerp(prepared.head_forward, 0.28)
                    .normalize_or_zero();
                n_raw
                    .lerp(
                        anime_face_n,
                        (face_front * prepared.sphere_strength).clamp(0.0, 1.0),
                    )
                    .normalize_or_zero()
            } else {
                n_raw
            };
            let ndl = n_shade.dot(dual.key_dir);

            // 局部 512×512 正交 Shadow Map 2×2 PCF 阴影调制因子（未开启时恒为 1.0 零开销）
            let shadow_factor = if let Some(ref sm) = prepared.shadow_map {
                sample_shadow_factor_cold(
                    sm,
                    wpos,
                    n_geom,
                    dual.key_dir,
                    params.shadow_softness,
                    params.shadow_strength,
                )
            } else {
                1.0
            };

            let (mut mul, mut add) = match params.shading_mode {
                Scene3dShadingMode::Sketch => {
                    let eff_ndl = if dual.key_enabled {
                        ndl * shadow_factor
                    } else {
                        -0.5
                    };
                    let soft = smoothstep(-0.7, 0.85, eff_ndl) * 0.14 + 0.86;
                    let edge = (1.0 - ndotv).powf(2.5);
                    let mut m = Vec3::splat(soft);
                    if dual.fill_enabled {
                        let f_ndl = n_shade.dot(dual.fill_dir).max(0.0);
                        m += dual.fill_color * (f_ndl * 0.15);
                    }
                    let a = -Vec3::new(0.06, 0.07, 0.09) * edge;
                    (m, a)
                }
                Scene3dShadingMode::Gouraud => {
                    let gl = &pdata.gouraud_lights;
                    let mut m = gl[i0] * b0 + gl[i1] * b1 + gl[i2] * b2;
                    if shadow_factor < 0.999 {
                        m *= 0.45 + 0.55 * shadow_factor;
                    }
                    (m, Vec3::ZERO)
                }
                mode => {
                    let ndl_rim = if dual.key_enabled && lighting.rim_strength > 1e-4 {
                        smoothstep(-0.15, 0.45, ndl) * lighting.rim_strength * shadow_factor
                    } else {
                        0.0
                    };
                    let ndl_sec = if lighting.secondary_rim_strength > 1e-3 {
                        let ndl2 = n_shade.dot(lighting.secondary_rim_dir);
                        smoothstep(-0.15, 0.45, ndl2) * lighting.secondary_rim_strength
                    } else {
                        0.0
                    };
                    let (rim_mask, sec_rim) = if ndl_rim > 0.0 || ndl_sec > 0.0 {
                        let one_minus_ndv = 1.0 - n_shade.dot(view_v).clamp(0.0, 1.0);
                        let fresnel = if one_minus_ndv > 1e-5 {
                            one_minus_ndv.powf(3.4)
                        } else {
                            0.0
                        };
                        (fresnel * ndl_rim, fresnel * ndl_sec)
                    } else {
                        (0.0, 0.0)
                    };

                    match mode {
                        Scene3dShadingMode::Cel => {
                            let body_lit = if dual.key_enabled {
                                smoothstep(
                                    lighting.cel_threshold - 0.06,
                                    lighting.cel_threshold + 0.06,
                                    ndl,
                                ) * shadow_factor
                            } else {
                                0.0
                            };
                            let combined_lit = if dual.key_enabled && face_front > 1e-3 {
                                let face_u = (hnp.x * 0.55 + 0.5).clamp(0.0, 1.0);
                                let face_v = (hnp.y * 0.50 + 0.52).clamp(0.0, 1.0);
                                let sdf_u = if prepared.r_dot_l > 0.0 {
                                    face_u
                                } else {
                                    1.0 - face_u
                                };
                                let sdf_thr = sample_face_sdf(
                                    &asset.face_sdf,
                                    asset.face_sdf_size,
                                    sdf_u,
                                    face_v,
                                );
                                let face_lit = smoothstep(
                                    prepared.sdf_edge - 0.045,
                                    prepared.sdf_edge + 0.045,
                                    sdf_thr,
                                ) * shadow_factor;
                                body_lit + (face_lit - body_lit) * face_front
                            } else {
                                body_lit
                            };
                            let dark_l =
                                lighting.shadow_color * (0.90 + 0.16 * (n_raw.y * 0.5 + 0.5));
                            let mut m = dark_l.lerp(dual.key_color, combined_lit);
                            if dual.fill_enabled {
                                let fill_lit = smoothstep(
                                    lighting.cel_threshold - 0.08,
                                    lighting.cel_threshold + 0.14,
                                    n_shade.dot(dual.fill_dir),
                                );
                                m += dual.fill_color * (fill_lit * 0.45);
                            }
                            let a = lighting.rim_color * rim_mask * (1.0 - face_front * 0.52)
                                + lighting.secondary_rim_color
                                    * sec_rim
                                    * (1.0 - face_front * 0.45);
                            (m, a)
                        }
                        Scene3dShadingMode::Sculpt => {
                            let half_l = ndl * 0.5 + 0.5;
                            let term = if dual.key_enabled {
                                smoothstep(0.32, 0.68, half_l) * shadow_factor
                            } else {
                                0.0
                            };
                            let cool = lighting.shadow_color.lerp(Vec3::new(0.55, 0.58, 0.68), 0.4);
                            let mut m = cool.lerp(dual.key_color, term);
                            if dual.fill_enabled {
                                let fill_t =
                                    smoothstep(0.28, 0.72, n_shade.dot(dual.fill_dir) * 0.5 + 0.5);
                                m += dual.fill_color * (fill_t * 0.42);
                            }
                            let bounce = Vec3::new(0.10, 0.09, 0.11) * (-n_raw.y).clamp(0.0, 1.0);
                            let a = bounce
                                + lighting.rim_color * rim_mask * 0.45
                                + lighting.secondary_rim_color * sec_rim * 0.40;
                            (m, a)
                        }
                        Scene3dShadingMode::Shaded => {
                            let diff = if dual.key_enabled {
                                ndl.max(0.0) * shadow_factor
                            } else {
                                0.0
                            };
                            let hemi = n_raw.y * 0.5 + 0.5;
                            let amb_c = lighting
                                .shadow_color
                                .lerp(Vec3::new(0.88, 0.90, 0.94), hemi * 0.45)
                                * (0.35 + 0.45 * params.ambient_strength.clamp(0.0, 1.0));
                            let mut m = amb_c + dual.key_color * (diff * 0.88);
                            let mut a = Vec3::ZERO;
                            if dual.key_enabled {
                                let half_v = (dual.key_dir + view_v).normalize_or_zero();
                                let nh = n_raw.dot(half_v).max(0.0);
                                let nh2 = nh * nh;
                                let nh4 = nh2 * nh2;
                                let nh8 = nh4 * nh4;
                                let nh16 = nh8 * nh8;
                                let spec = (nh16 * nh16) * 0.18 * shadow_factor;
                                a += dual.key_color * spec;
                            }
                            if dual.fill_enabled {
                                let fill_diff = n_raw.dot(dual.fill_dir).max(0.0);
                                m += dual.fill_color * (fill_diff * 0.75);
                            }
                            a += lighting.rim_color * rim_mask * 0.35
                                + lighting.secondary_rim_color * sec_rim * 0.30;
                            (m, a)
                        }
                        Scene3dShadingMode::Phong => eval_phong_shading_cold(
                            params,
                            dual,
                            n_raw,
                            view_v,
                            shadow_factor,
                            rim_mask,
                            sec_rim,
                        ),
                        Scene3dShadingMode::Realistic => eval_realistic_pbr_shading_cold(
                            params,
                            dual,
                            albedo,
                            n_raw,
                            view_v,
                            ndotv,
                            shadow_factor,
                            rim_mask,
                            sec_rim,
                        ),
                        Scene3dShadingMode::Sketch
                        | Scene3dShadingMode::Gouraud
                        | Scene3dShadingMode::Notan
                        | Scene3dShadingMode::LineArt => unreachable!(),
                    }
                }
            };

            // 统一叠加自发光（glow_color * glow_strength）
            if prepared.has_glow {
                add += prepared.glow_rgb;
            }
            // 避免极端多光源下乘性因子为负
            mul = mul.max(Vec3::ZERO);
            (mul, add)
        };
        (albedo, light_rgb, add_rgb)
    };

    // 参考线计算（支持外置 PNG 贴图、程序化结构/块面回退与中轴/交界/颈部细分过滤）
    let guide_argb = if want_guide {
        let lpos = v0.local_pos * b0 + v1.local_pos * b1 + v2.local_pos * b2;
        evaluate_guide_argb(
            asset,
            params,
            prepared.guide_opacity,
            uv,
            lpos,
            n_raw,
            hnp,
            face_front,
            pdata.is_head,
            prepared.guide_ys,
        )
    } else {
        0
    };

    let base_rgb = [
        (albedo.x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        (albedo.y.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        (albedo.z.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
    ];

    (
        base_rgb,
        uv,
        ndotv,
        n_raw,
        light_rgb.to_array(),
        add_rgb.to_array(),
        guide_argb,
    )
}

#[inline]
pub(crate) fn shade_surface_components(
    base_rgb: [u8; 3],
    light_rgb: [f32; 3],
    add_rgb: [f32; 3],
    guide_argb: u32,
    paint_rgba: [f32; 4],
    guide_above: bool,
    opacity_alpha_u32: u32,
) -> u32 {
    if opacity_alpha_u32 == 0 {
        return 0;
    }
    let mut rgb = [
        base_rgb[0] as f32 * (1.0 / 255.0),
        base_rgb[1] as f32 * (1.0 / 255.0),
        base_rgb[2] as f32 * (1.0 / 255.0),
    ];
    let has_guide = (guide_argb >> 24) != 0;
    let guide_rgba = if has_guide {
        unpack_argb_f32(guide_argb)
    } else {
        [0.0; 4]
    };

    if !guide_above && has_guide {
        rgb = blend_rgb_over(rgb, guide_rgba);
    }
    if paint_rgba[3] > 1e-4 {
        rgb = blend_rgb_over(rgb, paint_rgba);
    }
    if guide_above && has_guide {
        rgb = blend_rgb_over(rgb, guide_rgba);
    }

    let r = (rgb[0] * light_rgb[0] + add_rgb[0]).clamp(0.0, 1.0);
    let gr = (rgb[1] * light_rgb[1] + add_rgb[1]).clamp(0.0, 1.0);
    let b = (rgb[2] * light_rgb[2] + add_rgb[2]).clamp(0.0, 1.0);
    opacity_alpha_u32
        | (((r * 255.0 + 0.5) as u32) << 16)
        | (((gr * 255.0 + 0.5) as u32) << 8)
        | ((b * 255.0 + 0.5) as u32)
}

/// 仅清零 `prev_bbox \ new_bbox` 差集区域的旧像素（重叠区域在条带光栅化开始前由并行线程原地清零）。
pub(crate) fn clear_bbox_difference(
    out_canvas_argb: &mut [u32],
    cw: u32,
    ch: u32,
    prev_bbox: Option<(u32, u32, u32, u32)>,
    new_bbox: (u32, u32, u32, u32),
) {
    let Some((ox, oy, ow, oh)) = prev_bbox else {
        return;
    };
    if ow == 0 || oh == 0 {
        return;
    }
    let px0 = ox.min(cw);
    let py0 = oy.min(ch);
    let px1 = ox.saturating_add(ow).min(cw);
    let py1 = oy.saturating_add(oh).min(ch);
    if px0 >= px1 || py0 >= py1 {
        return;
    }

    let (nx, ny, nw, nh) = new_bbox;
    if nw == 0 || nh == 0 {
        for py in py0..py1 {
            let row = (py as usize) * (cw as usize);
            out_canvas_argb[row + px0 as usize..row + px1 as usize].fill(0);
        }
        return;
    }

    let bx0 = nx.min(cw);
    let by0 = ny.min(ch);
    let bx1 = nx.saturating_add(nw).min(cw);
    let by1 = ny.saturating_add(nh).min(ch);

    // Top strip: py0 .. min(py1, by0)
    let top_end = py1.min(by0);
    for py in py0..top_end {
        let row = (py as usize) * (cw as usize);
        out_canvas_argb[row + px0 as usize..row + px1 as usize].fill(0);
    }
    // Bottom strip: max(py0, by1) .. py1
    let bot_start = py0.max(by1);
    for py in bot_start..py1 {
        let row = (py as usize) * (cw as usize);
        out_canvas_argb[row + px0 as usize..row + px1 as usize].fill(0);
    }
    // Left / right strips on overlapping rows
    let mid_start = py0.max(by0);
    let mid_end = py1.min(by1);
    if mid_start < mid_end {
        let left_end = px1.min(bx0);
        let right_start = px0.max(bx1);
        for py in mid_start..mid_end {
            let row = (py as usize) * (cw as usize);
            if px0 < left_end {
                out_canvas_argb[row + px0 as usize..row + left_end as usize].fill(0);
            }
            if right_start < px1 {
                out_canvas_argb[row + right_start as usize..row + px1 as usize].fill(0);
            }
        }
    }
}

/// 计算单个可见像素的参考线 ARGB（被常规着色、Notan 2× SSAA 与 LineArt 1×/2× 共用）。
#[inline]
#[allow(clippy::too_many_arguments)]
pub(super) fn compute_pixel_guide_argb(
    asset: &Scene3dAsset,
    params: &Scene3dRenderParams,
    prepared: &PreparedScene3dFrame,
    pdata: &PrimDrawData,
    v0: &RasterVert,
    v1: &RasterVert,
    v2: &RasterVert,
    b0: f32,
    b1: f32,
    b2: f32,
    n_raw: Vec3,
) -> u32 {
    let uv = v0.uv * b0 + v1.uv * b1 + v2.uv * b2;
    let lpos = v0.local_pos * b0 + v1.local_pos * b1 + v2.local_pos * b2;
    let (hnp, hmask) = if asset.head_info.has_head {
        (
            v0.head_norm_pos * b0 + v1.head_norm_pos * b1 + v2.head_norm_pos * b2,
            v0.head_mask * b0 + v1.head_mask * b1 + v2.head_mask * b2,
        )
    } else {
        (Vec3::ZERO, 0.0)
    };
    let face_front = if asset.head_info.has_head && hmask > 0.01 {
        smoothstep(0.45, 0.82, hmask)
            * smoothstep(0.05, 0.38, hnp.z)
            * (1.0 - smoothstep(0.78, 1.02, hnp.x.abs()))
            * (1.0 - smoothstep(0.88, 1.12, hnp.y.abs()))
    } else {
        0.0
    };
    evaluate_guide_argb(
        asset,
        params,
        prepared.guide_opacity,
        uv,
        lpos,
        n_raw,
        hnp,
        face_front,
        pdata.is_head,
        prepared.guide_ys,
    )
}


#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub(super) fn evaluate_guide_argb(
    asset: &Scene3dAsset,
    params: &Scene3dRenderParams,
    opacity: f32,
    uv: Vec2,
    local_pos: Vec3,
    n_world: Vec3,
    hnp: Vec3,
    face_front: f32,
    is_head: bool,
    guide_ys: [f32; 4],
) -> u32 {
    let mode = params.guide_mode;
    let want_planes = matches!(mode, Scene3dGuideMode::ColorPlanes | Scene3dGuideMode::Both);
    let want_lines = matches!(
        mode,
        Scene3dGuideMode::StructureLines | Scene3dGuideMode::Both
    );
    let show_center = params.guide_show_center_line;
    let show_plane_break = params.guide_show_plane_break;
    let show_neck_planes = params.guide_show_neck_planes;
    let is_neck_zone = asset.head_info.has_head && hnp.y < -0.78;

    let mut acc = 0u32;

    if want_planes && (show_plane_break || show_neck_planes) {
        let allow_plane_here = if is_neck_zone {
            show_neck_planes
        } else {
            show_plane_break
        };
        if allow_plane_here {
            let plane_argb = if let Some(ref tex) = asset.guide_planes_tex {
                let [r, g, b, a] = tex.sample_bilinear_rgba(uv);
                pack_argb_f32(r, g, b, a * 0.55)
            } else {
                // 轻量程序化体块分区回退：按法线六向（顶/底/前/后/左/右）区分柔和色块
                let ax = n_world.x.abs();
                let ay = n_world.y.abs();
                let az = n_world.z.abs();
                let col = if ay >= ax && ay >= az {
                    if n_world.y >= 0.0 {
                        Vec3::new(0.96, 0.84, 0.52) // 顶面暖黄
                    } else {
                        Vec3::new(0.36, 0.42, 0.62) // 底面冷蓝灰
                    }
                } else if az >= ax {
                    if n_world.z >= 0.0 {
                        Vec3::new(0.95, 0.68, 0.66) // 正面柔红
                    } else {
                        Vec3::new(0.54, 0.60, 0.78) // 背面冷紫
                    }
                } else if n_world.x >= 0.0 {
                    Vec3::new(0.56, 0.82, 0.72) // 左侧青绿
                } else {
                    Vec3::new(0.56, 0.74, 0.88) // 右侧天蓝
                };
                pack_argb_f32(col.x, col.y, col.z, 0.34)
            };
            if (plane_argb >> 24) != 0 {
                acc = porter_duff_over_argb(acc, plane_argb, 1.0);
            }
        }
    }

    if want_lines {
        let line_argb = if let Some(ref tex) = asset.guide_structure_tex {
            let allow_tex = if is_neck_zone && !show_neck_planes {
                false
            } else if !show_center && hnp.x.abs() < 0.032 && face_front > 0.1 {
                false
            } else {
                true
            };
            if allow_tex {
                let [r, g, b, a] = tex.sample_bilinear_rgba(uv);
                pack_argb_f32(r, g, b, a)
            } else {
                0
            }
        } else if asset.head_info.has_head && (is_head || face_front > 0.04) && face_front > 0.04 {
            // 二次元人头十字五官比例线（中轴线 + 眉/眼/鼻/口线 + 正侧面交界线）
            let c_line = if show_center {
                1.0 - smoothstep(0.011, 0.024, hnp.x.abs())
            } else {
                0.0
            };
            let b_line = 1.0 - smoothstep(0.008, 0.020, (hnp.y - guide_ys[0]).abs());
            let e_line = 1.0 - smoothstep(0.011, 0.024, (hnp.y - guide_ys[1]).abs());
            let n_line = 1.0 - smoothstep(0.007, 0.019, (hnp.y - guide_ys[2]).abs());
            let m_line = 1.0 - smoothstep(0.007, 0.019, (hnp.y - guide_ys[3]).abs());
            let plane_break = if show_plane_break {
                (1.0 - smoothstep(0.012, 0.028, (hnp.x.abs() - 0.60).abs())) * 0.68
            } else {
                0.0
            };
            let sec_g = b_line.max(n_line).max(m_line).max(plane_break) * face_front * 0.65;
            let pri_g = c_line.max(e_line) * face_front * 0.90;
            if pri_g >= sec_g && pri_g > 0.02 {
                pack_argb_f32(0.88, 0.28, 0.44, pri_g)
            } else if sec_g > 0.02 {
                pack_argb_f32(0.28, 0.55, 0.85, sec_g)
            } else {
                0
            }
        } else {
            // 任意外部模型轻量程序化经纬网格 + 中轴红线
            let center_line = if show_center {
                1.0 - smoothstep(0.006, 0.014, local_pos.x.abs())
            } else {
                0.0
            };
            let step = 0.20f32;
            let gx = ((local_pos.x / step).fract().abs() - 0.5).abs();
            let gy = ((local_pos.y / step).fract().abs() - 0.5).abs();
            let gz = ((local_pos.z / step).fract().abs() - 0.5).abs();
            let grid_y = 1.0 - smoothstep(0.455, 0.495, gy);
            let grid_xz =
                (1.0 - smoothstep(0.46, 0.495, gx)).max(1.0 - smoothstep(0.46, 0.495, gz));
            let g_alpha = if show_plane_break {
                (grid_y * 0.42).max(grid_xz * 0.28)
            } else {
                0.0
            };
            if center_line > 0.05 {
                pack_argb_f32(0.88, 0.28, 0.44, center_line * 0.85)
            } else if g_alpha > 0.02 {
                pack_argb_f32(0.26, 0.52, 0.82, g_alpha)
            } else {
                0
            }
        };
        if (line_argb >> 24) != 0 {
            acc = porter_duff_over_argb(acc, line_argb, 1.0);
        }
    }

    if (acc >> 24) == 0 {
        0
    } else {
        let a = (((acc >> 24) as f32) * opacity).round().clamp(0.0, 255.0) as u32;
        (a << 24) | (acc & 0x00FF_FFFF)
    }
}


#[inline]
pub(crate) fn shade_gbuffer_pixel(
    g: &Scene3dGBufferPixel,
    paint_rgba: [f32; 4],
    guide_above: bool,
    opacity_alpha_u32: u32,
) -> u32 {
    shade_surface_components(
        g.base_rgb,
        g.light_rgb,
        g.add_rgb,
        g.guide_argb,
        paint_rgba,
        guide_above,
        opacity_alpha_u32,
    )
}

