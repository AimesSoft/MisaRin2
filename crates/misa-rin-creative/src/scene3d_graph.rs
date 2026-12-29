//! 3D 四视图并行预览（All Sides View）与多节点 3D 场景图合成渲染引擎。
//!
//! - `render_scene3d_quad_view`：复用极速交互路径并行渲染 `[Current, Front, Side, Top]` 四视图；
//! - `render_scene3d_scene_graph` / `render_scene3d_scene_graph_interactive_into`：
//!   支持多节点父子挂点（`Root` / `Head` / `Crown` / `Nose` / `LeftEar` / `RightEar` / `Neck` /
//!   `CustomBone`）、全身人偶隐藏原头部网格（`hide_head_primitives`）、头部转向挂点联动、
//!   以及共享 Z-Buffer 与 512×512 正交 Shadow Map 的单遍真实前后遮挡与自阴影渲染。

use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::scene3d::{
    PreparedScene3dFrame, SCENE3D_BAND_H, SCENE3D_BAND_SCRATCH, Scene3dAsset, Scene3dFrameOutput,
    Scene3dGBuffer, Scene3dGBufferPixel, Scene3dHeadInfo, Scene3dRenderParams, Scene3dShadingMode,
    TransformedSurfaceCache, VIS_MISS, VIS_OUTLINE, build_binned_triangles_with,
    clear_bbox_difference, compute_camera_matrices, effective_outline_argb, evaluate_surface_pixel,
    finalize_prepared_frame, is_stylized_mode, material_opacity_alpha_u32,
    needs_material_shadow_map, needs_stylized_shadow_map, rasterize_band_visibility,
    render_scene3d_frame, render_scene3d_frame_interactive_into,
    render_stylized_lineart_into_canvas, render_stylized_notan_2x_into_canvas,
    resolve_scene3d_dual_lights, sample_argb_bilinear_premul, shade_gbuffer_pixel,
    shade_surface_components, should_use_stylized_ssaa, transform_asset_primitives_into,
};
use crate::scene3d_morph::Scene3dHeadDirection;
use crate::scene3d_shadow::Scene3dShadowMap;

fn default_node_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

// ============================================================================
// 1. 四视图面板 & 画布 3D 操纵器模式
// ============================================================================

/// 四视图面板（All Sides View）的 4 个固定子视口
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scene3dQuadViewPane {
    /// 主画布当前相机视角
    Current,
    /// 正视图（`yaw = 0°, pitch = 0°`）
    Front,
    /// 正侧视图（`yaw = 90°, pitch = 0°`）
    Side,
    /// 顶视图（`yaw = 0°, pitch = -82°`）
    Top,
}

/// 画布 3D 操纵器（Gizmo）交互模式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Scene3dGizmoMode {
    #[default]
    None,
    Rotate,
    Scale,
    Translate,
}

/// 并行渲染 4 个同步视角（`[Current, Front, Side, Top]`）的紧凑预览图。
///
/// 复用交互极速渲染路径，四张图顺序严格对应 `Scene3dQuadViewPane` 枚举顺序。
pub fn render_scene3d_quad_view(
    asset: &Scene3dAsset,
    paint_composited: Option<&[u32]>,
    tex_w: u32,
    tex_h: u32,
    params: &Scene3dRenderParams,
    pane_w: u32,
    pane_h: u32,
) -> [Vec<u32>; 4] {
    let pw = pane_w.max(1);
    let ph = pane_h.max(1);
    let total = (pw as usize).saturating_mul(ph as usize);

    let make_pane_params = |pane: Scene3dQuadViewPane| -> Scene3dRenderParams {
        let mut p = params.clone();
        // 小视口居中展示，避免主画布大像素平移把模型移出小窗
        p.camera.pan_x = 0.0;
        p.camera.pan_y = 0.0;
        match pane {
            Scene3dQuadViewPane::Current => {}
            Scene3dQuadViewPane::Front => {
                p.camera.yaw_deg = 0.0;
                p.camera.pitch_deg = 0.0;
                p.camera.roll_deg = 0.0;
            }
            Scene3dQuadViewPane::Side => {
                p.camera.yaw_deg = 90.0;
                p.camera.pitch_deg = 0.0;
                p.camera.roll_deg = 0.0;
            }
            Scene3dQuadViewPane::Top => {
                p.camera.yaw_deg = 0.0;
                p.camera.pitch_deg = -82.0;
                p.camera.roll_deg = 0.0;
            }
        }
        p
    };

    let pane_params = [
        make_pane_params(Scene3dQuadViewPane::Current),
        make_pane_params(Scene3dQuadViewPane::Front),
        make_pane_params(Scene3dQuadViewPane::Side),
        make_pane_params(Scene3dQuadViewPane::Top),
    ];

    let render_one = |p: &Scene3dRenderParams| -> Vec<u32> {
        let mut buf = vec![0u32; total];
        let mut depth_scratch = Vec::new();
        let _ = render_scene3d_frame_interactive_into(
            asset,
            paint_composited,
            tex_w,
            tex_h,
            p,
            pw,
            ph,
            None,
            &mut buf,
            &mut depth_scratch,
        );
        buf
    };

    #[cfg(not(target_family = "wasm"))]
    {
        let mut outputs: Vec<Vec<u32>> = pane_params.par_iter().map(render_one).collect();
        let top = outputs.pop().unwrap();
        let side = outputs.pop().unwrap();
        let front = outputs.pop().unwrap();
        let current = outputs.pop().unwrap();
        [current, front, side, top]
    }
    #[cfg(target_family = "wasm")]
    {
        [
            render_one(&pane_params[0]),
            render_one(&pane_params[1]),
            render_one(&pane_params[2]),
            render_one(&pane_params[3]),
        ]
    }
}

// ============================================================================
// 2. 多节点 3D 场景图数据结构与父子挂点求解
// ============================================================================

/// 子节点挂载到父节点的解剖/骨骼挂点
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Scene3dAttachAnchor {
    #[default]
    Root,
    Head,
    Crown,
    Nose,
    LeftEar,
    RightEar,
    Neck,
    CustomBone(String),
}

/// 场景图节点局部 TRS 变换（位于归一化参考尺度空间）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scene3dNodeTransform {
    #[serde(default)]
    pub translation: [f32; 3],
    /// 欧拉角 XYZ（度）
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default = "default_node_scale")]
    pub scale: [f32; 3],
}

impl Default for Scene3dNodeTransform {
    fn default() -> Self {
        Self {
            translation: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl Scene3dNodeTransform {
    #[inline]
    pub fn is_identity(&self) -> bool {
        self.translation[0].abs() <= 1e-6
            && self.translation[1].abs() <= 1e-6
            && self.translation[2].abs() <= 1e-6
            && self.rotation_deg[0].abs() <= 1e-5
            && self.rotation_deg[1].abs() <= 1e-5
            && self.rotation_deg[2].abs() <= 1e-5
            && (self.scale[0] - 1.0).abs() <= 1e-6
            && (self.scale[1] - 1.0).abs() <= 1e-6
            && (self.scale[2] - 1.0).abs() <= 1e-6
    }

    #[inline]
    pub fn to_mat4(&self) -> Mat4 {
        let t = Vec3::from_array(self.translation);
        let q = Quat::from_euler(
            EulerRot::YXZ,
            self.rotation_deg[1].to_radians(),
            self.rotation_deg[0].to_radians(),
            self.rotation_deg[2].to_radians(),
        )
        .normalize();
        let s = Vec3::new(
            self.scale[0].clamp(0.01, 20.0),
            self.scale[1].clamp(0.01, 20.0),
            self.scale[2].clamp(0.01, 20.0),
        );
        Mat4::from_scale_rotation_translation(s, q, t)
    }
}

/// 多节点场景图渲染输入节点（支持全身人偶父节点 + 3D 人头子节点 + 眼镜/帽子/耳饰挂载）
pub struct Scene3dCompositeNode<'a> {
    pub asset: &'a Scene3dAsset,
    pub transform: Scene3dNodeTransform,
    /// 父节点在 `nodes` 切片中的索引；`None` 表示场景根节点
    pub parent_index: Option<usize>,
    /// 挂载到父节点的挂点位置
    pub attach_anchor: Scene3dAttachAnchor,
    /// 当本节点是全身 3D 人偶且挂载了独立 3D 人头子节点时，设为 `true` 自动隐藏原人偶 `is_head` 网格
    pub hide_head_primitives: bool,
    /// 该节点独立的 UV 自绘合成纹理（ARGB8888）
    pub paint_composited: Option<&'a [u32]>,
    pub paint_w: u32,
    pub paint_h: u32,
    pub visible: bool,
}

impl<'a> Scene3dCompositeNode<'a> {
    pub fn new(asset: &'a Scene3dAsset) -> Self {
        Self {
            asset,
            transform: Scene3dNodeTransform::default(),
            parent_index: None,
            attach_anchor: Scene3dAttachAnchor::Root,
            hide_head_primitives: false,
            paint_composited: None,
            paint_w: 0,
            paint_h: 0,
            visible: true,
        }
    }
}

/// 计算父资产在归一化局部空间中的指定挂点矩阵（并自动联动头部的 `Direction` 旋转）。
pub fn resolve_attach_anchor_matrix(
    parent_asset: &Scene3dAsset,
    anchor: &Scene3dAttachAnchor,
    params: &Scene3dRenderParams,
) -> Mat4 {
    let hi = parent_asset.head_info;
    let r = hi.radius.max(0.05);
    let head_basis = |offset_norm: Vec3, follow_head_dir: bool| -> Mat4 {
        let mut p_norm = offset_norm;
        let mut extra_q = Quat::IDENTITY;
        if follow_head_dir && hi.has_head && !params.facial_features.direction.is_neutral() {
            let q = params.facial_features.direction.rotation_quat();
            let pivot = Scene3dHeadDirection::NECK_PIVOT_NORM;
            p_norm = pivot + q.mul_vec3(p_norm - pivot);
            extra_q = q;
        }
        let pos = hi.center + (hi.right * p_norm.x + hi.up * p_norm.y + hi.forward * p_norm.z) * r;
        let basis_mat = glam::Mat3::from_cols(
            hi.right.normalize_or_zero(),
            hi.up.normalize_or_zero(),
            hi.forward.normalize_or_zero(),
        );
        let base_q = Quat::from_mat3(&basis_mat).normalize();
        Mat4::from_scale_rotation_translation(Vec3::ONE, (base_q * extra_q).normalize(), pos)
    };

    match anchor {
        Scene3dAttachAnchor::Root => Mat4::IDENTITY,
        Scene3dAttachAnchor::Head => {
            if let Some(bone_name) = parent_asset.meta.head_node_name.as_deref() {
                if let Some(m) = parent_asset.bone_transform(bone_name) {
                    return m;
                }
            }
            if let Some(m) = parent_asset.bone_transform("head") {
                return m;
            }
            head_basis(Vec3::ZERO, false)
        }
        Scene3dAttachAnchor::Crown => head_basis(Vec3::new(0.0, 0.92, 0.0), true),
        Scene3dAttachAnchor::Nose => {
            head_basis(Vec3::new(0.0, hi.face_guide_norm_ys[2], 0.92), true)
        }
        Scene3dAttachAnchor::LeftEar => head_basis(
            Vec3::new(0.86, hi.face_guide_norm_ys[1] - 0.10, -0.05),
            true,
        ),
        Scene3dAttachAnchor::RightEar => head_basis(
            Vec3::new(-0.86, hi.face_guide_norm_ys[1] - 0.10, -0.05),
            true,
        ),
        Scene3dAttachAnchor::Neck => {
            if let Some(m) = parent_asset.bone_transform("neck") {
                return m;
            }
            head_basis(Vec3::new(0.0, -0.95, -0.05), false)
        }
        Scene3dAttachAnchor::CustomBone(name) => {
            parent_asset.bone_transform(name).unwrap_or(Mat4::IDENTITY)
        }
    }
}

/// 拓扑解析全部场景图节点的世界空间矩阵（包含相机 `model_scale` 与防环保护）
pub fn resolve_scene_graph_world_matrices(
    nodes: &[Scene3dCompositeNode<'_>],
    params: &Scene3dRenderParams,
) -> Vec<Mat4> {
    let n = nodes.len();
    let model_scale = params.camera.model_scale.clamp(0.1, 10.0);
    let root_scale_mat = Mat4::from_scale(Vec3::splat(model_scale));

    let mut state = vec![0u8; n]; // 0=未访问, 1=访问中(防环), 2=已完成
    let mut world_mats = vec![Mat4::IDENTITY; n];

    fn solve(
        idx: usize,
        nodes: &[Scene3dCompositeNode<'_>],
        params: &Scene3dRenderParams,
        root_scale_mat: Mat4,
        state: &mut [u8],
        world_mats: &mut [Mat4],
    ) -> Mat4 {
        if state[idx] == 2 {
            return world_mats[idx];
        }
        if state[idx] == 1 {
            // 检测到环，安全回退到根变换避免栈溢出
            return root_scale_mat * nodes[idx].transform.to_mat4();
        }
        state[idx] = 1;
        let local_mat = nodes[idx].transform.to_mat4();
        let wm = match nodes[idx].parent_index {
            Some(pidx) if pidx < nodes.len() && pidx != idx => {
                let p_wm = solve(pidx, nodes, params, root_scale_mat, state, world_mats);
                let anchor_mat = resolve_attach_anchor_matrix(
                    nodes[pidx].asset,
                    &nodes[idx].attach_anchor,
                    params,
                );
                p_wm * anchor_mat * local_mat
            }
            _ => root_scale_mat * local_mat,
        };
        world_mats[idx] = wm;
        state[idx] = 2;
        wm
    }

    for i in 0..n {
        solve(
            i,
            nodes,
            params,
            root_scale_mat,
            &mut state,
            &mut world_mats,
        );
    }
    world_mats
}

fn prepare_scene3d_graph_frame(
    nodes: &[Scene3dCompositeNode<'_>],
    params: &Scene3dRenderParams,
    cw: u32,
    ch: u32,
    build_surface: bool,
) -> PreparedScene3dFrame {
    let interactive = !build_surface;
    let cam = compute_camera_matrices(&params.camera, cw, ch);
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

    let world_mats = resolve_scene_graph_world_matrices(nodes, params);

    let total_prims: usize = nodes
        .iter()
        .filter(|n| n.visible)
        .map(|n| n.asset.primitives.len())
        .sum();
    let mut draw_prims = Vec::with_capacity(total_prims);
    let mut surface_prims = if build_surface {
        Vec::with_capacity(total_prims)
    } else {
        Vec::new()
    };

    let mut min_sx = f32::INFINITY;
    let mut min_sy = f32::INFINITY;
    let mut max_sx = f32::NEG_INFINITY;
    let mut max_sy = f32::NEG_INFINITY;
    let mut w_min = Vec3::splat(f32::INFINITY);
    let mut w_max = Vec3::splat(f32::NEG_INFINITY);
    let mut primary_head_info = Scene3dHeadInfo::default();
    let mut primary_head_mat = Mat4::IDENTITY;
    let mut primary_has_view_morphs = false;
    let mut primary_eff_morph_strength = 0.0f32;
    let mut found_head_node = false;

    for (ni, node) in nodes.iter().enumerate() {
        if !node.visible {
            continue;
        }
        let n_wm = world_mats[ni];
        // 对包含头部的可见节点应用五官与 Face Mixer 变形（若隐藏了自身头部则只保留普通网格）
        let apply_face_deform = node.asset.head_info.has_head && !node.hide_head_primitives;
        let (x0, y0, x1, y1, pw0, pw1, eff_ms) = transform_asset_primitives_into(
            node.asset,
            ni as u16,
            n_wm,
            None,
            node.hide_head_primitives,
            apply_face_deform,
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
        min_sx = min_sx.min(x0);
        min_sy = min_sy.min(y0);
        max_sx = max_sx.max(x1);
        max_sy = max_sy.max(y1);
        w_min = w_min.min(pw0);
        w_max = w_max.max(pw1);

        if apply_face_deform && !found_head_node {
            found_head_node = true;
            primary_head_info = node.asset.head_info;
            primary_head_mat = n_wm;
            primary_has_view_morphs = node.asset.has_view_morphs;
            primary_eff_morph_strength = eff_ms;
        }
    }

    let want_stylized_shadow = needs_stylized_shadow_map(params);
    let shadow_map = if want_stylized_shadow {
        let map_size = if interactive { 512 } else { 1024 };
        let tri_iter = draw_prims.iter().flat_map(|pdata| {
            let asset = nodes[pdata.node_index as usize].asset;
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
            let asset = nodes[pdata.node_index as usize].asset;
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

    let model_scale = params.camera.model_scale.clamp(0.1, 10.0);
    let surface = if build_surface {
        Some(TransformedSurfaceCache {
            primitives: surface_prims,
            view: cam.view,
            proj: cam.proj,
            view_proj: cam.view_proj,
            model_mat: Mat4::from_scale(Vec3::splat(model_scale)),
            cam_pos: cam.cam_pos,
            canvas_w: cw,
            canvas_h: ch,
        })
    } else {
        None
    };

    finalize_prepared_frame(
        primary_head_info,
        primary_has_view_morphs,
        primary_eff_morph_strength,
        primary_head_mat,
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

#[inline]
fn is_single_node_fast_path(nodes: &[Scene3dCompositeNode<'_>]) -> bool {
    nodes.len() == 1
        && nodes[0].visible
        && !nodes[0].hide_head_primitives
        && nodes[0].parent_index.is_none()
        && nodes[0].transform.is_identity()
}

/// 完整渲染多节点 3D 场景图，输出共享 Z-Buffer / Shadow Map 的 G-Buffer 与整幅画布 ARGB8888 像素。
///
/// 当仅含 1 个未变换可见节点时自动走单节点快路径，零额外开销。
pub fn render_scene3d_scene_graph(
    nodes: &[Scene3dCompositeNode<'_>],
    params: &Scene3dRenderParams,
    canvas_w: u32,
    canvas_h: u32,
) -> Scene3dFrameOutput {
    if is_single_node_fast_path(nodes) {
        let n0 = &nodes[0];
        return render_scene3d_frame(
            n0.asset,
            n0.paint_composited,
            n0.paint_w,
            n0.paint_h,
            params,
            canvas_w,
            canvas_h,
        );
    }

    let cw = canvas_w.max(1);
    let ch = canvas_h.max(1);
    let mut prepared = prepare_scene3d_graph_frame(nodes, params, cw, ch, true);
    let surface = prepared.surface.take().unwrap();
    let (bx, by, bw, bh) = prepared.bbox;

    if bw == 0 || bh == 0 {
        let gbuffer = Scene3dGBuffer {
            canvas_w: cw,
            canvas_h: ch,
            bbox: (0, 0, 0, 0),
            pixels: Vec::new(),
            surface,
        };
        return Scene3dFrameOutput {
            canvas_w: cw,
            canvas_h: ch,
            bbox: (0, 0, 0, 0),
            canvas_argb: vec![0u32; (cw as usize) * (ch as usize)],
            gbuffer,
        };
    }

    let bbox = prepared.bbox;
    let binned = build_binned_triangles_with(&prepared, |pdata| {
        &nodes[pdata.node_index as usize].asset.primitives[pdata.prim_index].indices
    });
    let outline_argb = effective_outline_argb(params);

    let mut gb_pixels = vec![Scene3dGBufferPixel::default(); (bw as usize) * (bh as usize)];
    let band_h = SCENE3D_BAND_H;
    let num_bands = (bh + band_h - 1) / band_h;

    let shade_band_gbuffer = |band_idx: u32, band_gb: &mut [Scene3dGBufferPixel]| {
        SCENE3D_BAND_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let band_pixels = rasterize_band_visibility(band_idx, &prepared, &binned, &mut scratch);
            if band_pixels == 0 {
                return;
            }
            for di in 0..band_pixels {
                let tid = scratch.tri_id[di];
                if tid == VIS_MISS {
                    continue;
                }
                let z = scratch.depth[di];
                if tid == VIS_OUTLINE {
                    let slot = &mut band_gb[di];
                    slot.hit = 1;
                    slot.is_outline = 1;
                    slot.depth = z;
                    slot.outline_argb = outline_argb;
                    continue;
                }
                let tri = &binned.surf_tris[tid as usize];
                let pdata = &prepared.draw_prims[tri.p_idx as usize];
                let node = &nodes[pdata.node_index as usize];
                let asset = node.asset;
                let tex = pdata.texture_index.and_then(|ti| asset.textures.get(ti));
                let bcf = Vec3::new(
                    pdata.base_color_factor[0],
                    pdata.base_color_factor[1],
                    pdata.base_color_factor[2],
                );
                let w0 = scratch.w0[di];
                let w1 = scratch.w1[di];
                let w2 = 1.0 - w0 - w1;
                let (base_rgb, uv, ndotv, n_raw, light_rgb, add_rgb, guide_argb) =
                    evaluate_surface_pixel(
                        asset,
                        params,
                        &prepared,
                        pdata,
                        tex,
                        bcf,
                        tri.i0 as usize,
                        tri.i1 as usize,
                        tri.i2 as usize,
                        w0,
                        w1,
                        w2,
                        tri.normal_sign,
                        true,
                    );
                let slot = &mut band_gb[di];
                slot.hit = 1;
                slot.is_outline = 0;
                slot.node_index = pdata.node_index;
                slot.base_rgb = base_rgb;
                slot.u = uv.x;
                slot.v = uv.y;
                slot.depth = z;
                slot.ndotv = ndotv;
                slot.normal = n_raw.to_array();
                slot.light_rgb = light_rgb;
                slot.add_rgb = add_rgb;
                slot.guide_argb = guide_argb;
                slot.outline_argb = 0;
            }
        });
    };

    let band_len = (band_h as usize) * (bw as usize);
    #[cfg(not(target_family = "wasm"))]
    {
        gb_pixels
            .par_chunks_mut(band_len)
            .enumerate()
            .for_each(|(idx, gb)| {
                shade_band_gbuffer(idx as u32, gb);
            });
    }
    #[cfg(target_family = "wasm")]
    {
        for idx in 0..num_bands as usize {
            let s = idx * band_len;
            let e = (s + band_len).min(gb_pixels.len());
            shade_band_gbuffer(idx as u32, &mut gb_pixels[s..e]);
        }
    }
    let _ = num_bands;

    let gbuffer = Scene3dGBuffer {
        canvas_w: cw,
        canvas_h: ch,
        bbox,
        pixels: gb_pixels,
        surface,
    };

    // 按每个像素所属的 node_index 采样该节点独立的自绘贴图并合成到画布
    let mut canvas_argb = vec![0u32; (cw as usize) * (ch as usize)];
    let node_paints: Vec<Option<(&[u32], u32, u32)>> = nodes
        .iter()
        .map(|n| {
            n.paint_composited.and_then(|p| {
                let len = (n.paint_w as usize).saturating_mul(n.paint_h as usize);
                if n.paint_w > 0 && n.paint_h > 0 && p.len() >= len {
                    Some((p, n.paint_w, n.paint_h))
                } else {
                    None
                }
            })
        })
        .collect();

    match params.shading_mode {
        Scene3dShadingMode::LineArt => {
            let ss_scale = if should_use_stylized_ssaa(cw, ch) {
                2
            } else {
                1
            };
            render_stylized_lineart_into_canvas(
                &prepared,
                params,
                cw,
                ch,
                ss_scale,
                |ni| nodes[ni as usize].asset,
                &mut canvas_argb,
            );
        }
        Scene3dShadingMode::Notan if should_use_stylized_ssaa(cw, ch) => {
            render_stylized_notan_2x_into_canvas(
                &prepared,
                params,
                cw,
                |ni| nodes[ni as usize].asset,
                |ni| node_paints.get(ni as usize).copied().flatten(),
                &mut canvas_argb,
            );
        }
        _ => {
            let guide_above = params.guide_above_paint;
            let opacity_alpha_u32 = material_opacity_alpha_u32(params);
            let cw_usize = cw as usize;
            let bw_usize = bw as usize;

            for ly in 0..bh {
                let py = (by + ly) as usize;
                let out_row = &mut canvas_argb[py * cw_usize..(py + 1) * cw_usize];
                let gb_row = (ly as usize) * bw_usize;
                for lx in 0..bw {
                    let g = &gbuffer.pixels[gb_row + lx as usize];
                    if g.hit == 0 {
                        continue;
                    }
                    let px = (bx + lx) as usize;
                    if g.is_outline != 0 {
                        out_row[px] = g.outline_argb;
                        continue;
                    }
                    let paint_rgba = node_paints
                        .get(g.node_index as usize)
                        .and_then(|opt| *opt)
                        .map(|(buf, tw, th)| sample_argb_bilinear_premul(buf, tw, th, g.u, g.v))
                        .unwrap_or([0.0; 4]);
                    out_row[px] =
                        shade_gbuffer_pixel(g, paint_rgba, guide_above, opacity_alpha_u32);
                }
            }
        }
    }

    Scene3dFrameOutput {
        canvas_w: cw,
        canvas_h: ch,
        bbox,
        canvas_argb,
        gbuffer,
    }
}

/// 多节点 3D 场景图交互极速渲染（共享 Z-Buffer 与 Shadow Map，与完整渲染逐像素 100% 一致）。
#[allow(clippy::too_many_arguments)]
pub fn render_scene3d_scene_graph_interactive_into(
    nodes: &[Scene3dCompositeNode<'_>],
    params: &Scene3dRenderParams,
    canvas_w: u32,
    canvas_h: u32,
    prev_bbox: Option<(u32, u32, u32, u32)>,
    out_canvas_argb: &mut [u32],
    depth_scratch: &mut Vec<f32>,
) -> (u32, u32, u32, u32) {
    if is_single_node_fast_path(nodes) {
        let n0 = &nodes[0];
        return render_scene3d_frame_interactive_into(
            n0.asset,
            n0.paint_composited,
            n0.paint_w,
            n0.paint_h,
            params,
            canvas_w,
            canvas_h,
            prev_bbox,
            out_canvas_argb,
            depth_scratch,
        );
    }

    let cw = canvas_w.max(1);
    let ch = canvas_h.max(1);
    let total = (cw as usize).saturating_mul(ch as usize);
    if total == 0 || out_canvas_argb.len() < total {
        return (0, 0, 0, 0);
    }

    let prepared = prepare_scene3d_graph_frame(nodes, params, cw, ch, false);
    let (bx0, by0, bw, bh) = prepared.bbox;
    if bw == 0 || bh == 0 {
        clear_bbox_difference(out_canvas_argb, cw, ch, prev_bbox, (0, 0, 0, 0));
        return (0, 0, 0, 0);
    }

    clear_bbox_difference(out_canvas_argb, cw, ch, prev_bbox, prepared.bbox);

    if params.shading_mode == Scene3dShadingMode::LineArt {
        render_stylized_lineart_into_canvas(
            &prepared,
            params,
            cw,
            ch,
            1,
            |ni| nodes[ni as usize].asset,
            out_canvas_argb,
        );
        return prepared.bbox;
    }

    let binned = build_binned_triangles_with(&prepared, |pdata| {
        &nodes[pdata.node_index as usize].asset.primitives[pdata.prim_index].indices
    });
    let outline_argb = effective_outline_argb(params);
    let guide_above = params.guide_above_paint;
    let opacity_alpha_u32 = prepared.material_alpha_u32;

    let node_paints: Vec<Option<(&[u32], u32, u32)>> = nodes
        .iter()
        .map(|n| {
            n.paint_composited.and_then(|p| {
                let len = (n.paint_w as usize).saturating_mul(n.paint_h as usize);
                if n.paint_w > 0 && n.paint_h > 0 && p.len() >= len {
                    Some((p, n.paint_w, n.paint_h))
                } else {
                    None
                }
            })
        })
        .collect();

    let band_h = SCENE3D_BAND_H;
    let num_bands = (bh + band_h - 1) / band_h;
    let by1 = by0 + bh;
    let cw_usize = cw as usize;
    let bw_usize = bw as usize;
    let bx0_usize = bx0 as usize;

    let rasterize_band_direct = |band_idx: u32, band_canvas: &mut [u32]| {
        SCENE3D_BAND_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let band_pixels = rasterize_band_visibility(band_idx, &prepared, &binned, &mut scratch);
            if band_pixels == 0 {
                return;
            }
            let rows_in_band = band_pixels / bw_usize;
            let band_tri = &scratch.tri_id[..band_pixels];
            let band_w0 = &scratch.w0[..band_pixels];
            let band_w1 = &scratch.w1[..band_pixels];

            for r in 0..rows_in_band {
                let local_row = r * bw_usize;
                let out_row =
                    &mut band_canvas[r * cw_usize + bx0_usize..r * cw_usize + bx0_usize + bw_usize];
                for lx in 0..bw_usize {
                    let di = local_row + lx;
                    let tid = band_tri[di];
                    if tid == VIS_MISS {
                        out_row[lx] = 0;
                        continue;
                    }
                    if tid == VIS_OUTLINE {
                        out_row[lx] = outline_argb;
                        continue;
                    }
                    let tri = &binned.surf_tris[tid as usize];
                    let pdata = &prepared.draw_prims[tri.p_idx as usize];
                    let n_idx = pdata.node_index as usize;
                    let asset = nodes[n_idx].asset;
                    let tex = pdata.texture_index.and_then(|ti| asset.textures.get(ti));
                    let bcf = Vec3::new(
                        pdata.base_color_factor[0],
                        pdata.base_color_factor[1],
                        pdata.base_color_factor[2],
                    );
                    let w0 = band_w0[di];
                    let w1 = band_w1[di];
                    let w2 = 1.0 - w0 - w1;
                    let paint_opt = node_paints[n_idx];
                    let (base_rgb, uv, _ndotv, _n_raw, light_rgb, add_rgb, guide_argb) =
                        evaluate_surface_pixel(
                            asset,
                            params,
                            &prepared,
                            pdata,
                            tex,
                            bcf,
                            tri.i0 as usize,
                            tri.i1 as usize,
                            tri.i2 as usize,
                            w0,
                            w1,
                            w2,
                            tri.normal_sign,
                            paint_opt.is_some(),
                        );
                    let paint_rgba = match paint_opt {
                        Some((p, tw, th)) => sample_argb_bilinear_premul(p, tw, th, uv.x, uv.y),
                        None => [0.0; 4],
                    };
                    out_row[lx] = shade_surface_components(
                        base_rgb,
                        light_rgb,
                        add_rgb,
                        guide_argb,
                        paint_rgba,
                        guide_above,
                        opacity_alpha_u32,
                    );
                }
            }
        });
    };

    let canvas_bbox_rows =
        &mut out_canvas_argb[(by0 as usize * cw_usize)..(by1 as usize * cw_usize)];
    let canvas_band_len = (band_h as usize) * cw_usize;

    #[cfg(not(target_family = "wasm"))]
    {
        canvas_bbox_rows
            .par_chunks_mut(canvas_band_len)
            .enumerate()
            .for_each(|(idx, bc)| {
                rasterize_band_direct(idx as u32, bc);
            });
    }
    #[cfg(target_family = "wasm")]
    {
        for idx in 0..num_bands as usize {
            let cs = idx * canvas_band_len;
            let ce = (cs + canvas_band_len).min(canvas_bbox_rows.len());
            rasterize_band_direct(idx as u32, &mut canvas_bbox_rows[cs..ce]);
        }
    }
    let _ = num_bands;

    prepared.bbox
}
