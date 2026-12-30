//! Drag-only hardware rasterization. The CPU still owns skinning, morphs,
//! camera, face selection, picking and the full-resolution paint G-buffer.
use super::raster_binning::BinnedSceneTriangles;
use super::{
    PreparedScene3dFrame, Scene3dAsset, Scene3dGuideMode, Scene3dRenderParams, Scene3dShadingMode,
    effective_outline_argb,
};
use crate::gpu_viewport::{Raster, Vertex};
use glam::Vec3;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    asset: &Scene3dAsset,
    params: &Scene3dRenderParams,
    frame: &PreparedScene3dFrame,
    tris: &BinnedSceneTriangles,
    paint: Option<&[u32]>,
    tex_size: (u32, u32),
    canvas_w: u32,
    out: &mut [u32],
) -> Option<()> {
    static RASTER: Raster<6> = Raster::new(include_str!("preview.wgsl"));
    let (bx, by, w, h) = frame.bbox;
    if !(65_536..=16_777_216).contains(&(u64::from(w) * u64::from(h)))
        || (params.guide_mode != Scene3dGuideMode::Off && frame.guide_opacity > 1e-4)
        || frame.has_normal_strength
        || frame.shadow_map.is_some()
        || tris.surf_tris.is_empty()
    {
        return None;
    }
    let mode = match params.shading_mode {
        Scene3dShadingMode::Cel => 0.,
        Scene3dShadingMode::Sketch => 1.,
        Scene3dShadingMode::Sculpt => 2.,
        Scene3dShadingMode::Shaded => 3.,
        _ => return None,
    };
    let gpu = crate::gpu_viewport::device(4)?;
    if w.max(h) > gpu.limits.max_texture_dimension_2d {
        return None;
    }
    let dual = &frame.dual_lights;
    let light = &dual.base;
    let flag = |b| if b { 1.0 } else { 0.0 };
    let [b, g, r, a] = effective_outline_argb(params).to_le_bytes();
    let (tw, th) = if paint.is_some() { tex_size } else { (0, 0) };
    let show_tex = params.show_base_texture && !(params.show_shading && mode == 1.);
    let tint = if frame.has_material_tint && (params.show_shading || params.show_base_texture) {
        frame.material_base_color
    } else {
        Vec3::ONE
    };
    let globals = [
        frame.cam.cam_pos.extend(mode).to_array(),
        frame
            .head_center_world
            .extend(frame.sphere_strength)
            .to_array(),
        frame.head_forward.extend(frame.sdf_edge).to_array(),
        dual.key_dir.extend(light.cel_threshold).to_array(),
        dual.key_color.extend(flag(dual.key_enabled)).to_array(),
        dual.fill_dir.extend(flag(dual.fill_enabled)).to_array(),
        dual.fill_color.extend(frame.r_dot_l).to_array(),
        light
            .shadow_color
            .extend(params.ambient_strength.clamp(0., 1.))
            .to_array(),
        light.rim_color.extend(light.rim_strength).to_array(),
        light
            .secondary_rim_dir
            .extend(light.secondary_rim_strength)
            .to_array(),
        light
            .secondary_rim_color
            .extend(asset.face_sdf_size as f32)
            .to_array(),
        tint.extend((frame.material_alpha_u32 >> 24) as f32 / 255.)
            .to_array(),
        frame.glow_rgb.extend(flag(params.show_shading)).to_array(),
        [r, g, b, a].map(|v| v as f32 / 255.),
        [
            tw as f32,
            th as f32,
            flag(show_tex),
            flag(asset.head_info.has_head),
        ],
    ];
    let vert_count = frame
        .draw_prims
        .iter()
        .map(|p| p.verts.len() + p.outline_verts.len())
        .sum::<usize>();
    if vert_count > 1_048_576 {
        return None;
    }
    let mut vertices = Vec::<Vertex<6>>::with_capacity(vert_count);
    let mut indices = Vec::with_capacity((tris.surf_tris.len() + tris.outline_tris.len()) * 3);
    let mut offsets = vec![None; asset.textures.len()];
    let mut textures = vec![255u8; 4];
    let mut base = Vec::with_capacity(frame.draw_prims.len());
    let mut outline = Vec::with_capacity(frame.draw_prims.len());
    let clip = |xy: glam::Vec2, z: f32, q: f32| {
        [
            ((xy.x - bx as f32) * 2. / w as f32 - 1.) * q,
            (1. - (xy.y - by as f32) * 2. / h as f32) * q,
            (z * 0.5 + 0.5) * q,
            q,
        ]
    };
    for p in &frame.draw_prims {
        let mut tex = [0., 1., 1., 0.];
        if show_tex
            && let Some(i) = p.texture_index
            && let Some(t) = asset.textures.get(i)
            && t.width > 0
            && t.height > 0
        {
            let start = if let Some(start) = offsets[i] {
                start
            } else {
                let start = textures.len() / 4;
                let len = t.width as usize * t.height as usize * 4;
                // Store the pixel offset as two exactly representable u16 values.
                if textures.len() + len > gpu.limits.max_storage_buffer_binding_size as usize {
                    return None;
                }
                textures.extend_from_slice(t.rgba.get(..len)?);
                offsets[i] = Some(start);
                start
            };
            tex = [
                (start & 65535) as f32,
                t.width as f32,
                t.height as f32,
                (start >> 16) as f32,
            ];
        }
        base.push(vertices.len() as u32);
        for v in &p.verts {
            vertices.push([
                clip(v.screen_xy, v.depth, v.inv_w.recip()),
                v.world_pos.extend(v.uv.x).to_array(),
                v.world_normal.extend(v.uv.y).to_array(),
                v.head_norm_pos.extend(v.head_mask).to_array(),
                tex,
                p.base_color_factor,
            ]);
        }
        outline.push(vertices.len() as u32);
        for v in &p.outline_verts {
            vertices.push([
                clip(v.screen_xy, v.depth, 1.),
                [0.; 4],
                [0.; 4],
                [0.; 4],
                [0.; 4],
                [0.; 4],
            ]);
        }
    }
    for t in &tris.surf_tris {
        let b = base[t.p_idx as usize];
        indices.extend([b + t.i0, b + t.i1, b + t.i2]);
    }
    // The binned outline stores projected coordinates directly. Reuse the
    // source indices instead of copying vertices for every outline triangle.
    if !tris.outline_tris.is_empty() {
        for (p, &b) in frame.draw_prims.iter().zip(&outline) {
            if p.outline_verts.is_empty() {
                continue;
            }
            for &[i, j, k] in asset.primitives[p.prim_index].indices.as_chunks::<3>().0 {
                let [a, c, d] = [i, j, k].map(|i| p.outline_verts[i as usize]);
                if a.mask + c.mask + d.mask >= 0.05
                    && (c.screen_xy - a.screen_xy).perp_dot(d.screen_xy - a.screen_xy) > 1e-4
                {
                    indices.extend([b + i, b + j, b + k]);
                }
            }
        }
    }
    let paint = paint.map_or(Some(&[][..]), |p| p.get(..tw as usize * th as usize))?;
    let result = RASTER.draw(
        (w, h),
        [0; 4],
        &vertices,
        Some(&indices),
        &[
            bytemuck::cast_slice(&globals),
            bytemuck::cast_slice(&asset.face_sdf),
            &textures,
            bytemuck::cast_slice(paint),
        ],
    )?;
    // Fragment output is BGRA8, exactly little-endian ARGB8888. Only the
    // visible rectangle crosses the device boundary, once per drag frame.
    for (row, src) in result.chunks_exact(w as usize * 4).enumerate() {
        let start = (by as usize + row) * canvas_w as usize + bx as usize;
        bytemuck::cast_slice_mut(&mut out[start..start + w as usize]).copy_from_slice(src);
    }
    Some(())
}
