//! Studio-only drawing. All geometry, including body morphs and outlines,
//! comes from the same posed mesh as the export path.
use super::{AnimePoseAsset, AnimePoseRenderParams, AnimeRenderMode, PrimDrawData};
use crate::anime_pose::ResolvedAnimeLighting;
use crate::gpu_viewport::{Raster, Vertex};
use glam::Vec3;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    prims: &[PrimDrawData],
    size: (u32, u32),
    light: &ResolvedAnimeLighting,
    camera: Vec3,
    head_center: Vec3,
    head_forward: Vec3,
    body_pivot: Vec3,
    sdf_edge: f32,
    r_dot_l: f32,
    strength: f32,
    outline_px: f32,
    shadow: Option<&crate::scene3d_shadow::Scene3dShadowMap>,
) -> Option<Vec<u8>> {
    static RASTER: Raster<5> = Raster::new(include_str!("preview.wgsl"));
    let mode = match params.render_mode {
        AnimeRenderMode::Cel => 0.,
        AnimeRenderMode::Sketch => 1.,
        AnimeRenderMode::Sculpt => 2.,
        AnimeRenderMode::Notan => 3.,
        AnimeRenderMode::LineArt => return None,
    };
    // Notan consumes the shadow map in place of the face SDF, staying
    // within the four storage bindings available on downlevel adapters.
    let (vp, texel, shadow_size, samples) = shadow.map(|s| s.preview_data()).unwrap_or((
        glam::Mat4::IDENTITY,
        0.,
        0,
        asset.face_sdf.as_slice(),
    ));
    let globals = [
        camera.extend(mode).to_array(),
        head_center.extend(strength.min(1.) * 0.72).to_array(),
        head_forward.extend(sdf_edge).to_array(),
        body_pivot.extend(r_dot_l).to_array(),
        light.key_dir.extend(light.cel_threshold).to_array(),
        light
            .key_color
            .extend(asset.face_sdf_size as f32)
            .to_array(),
        light.shadow_color.extend(size.1 as f32).to_array(),
        light.rim_color.extend(light.rim_strength).to_array(),
        light
            .secondary_rim_dir
            .extend(light.secondary_rim_strength)
            .to_array(),
        light.secondary_rim_color.extend(0.).to_array(),
        light
            .bg_top
            .extend(u8::from(params.show_face_guides) as f32)
            .to_array(),
        light
            .bg_bottom
            .extend(u8::from(params.show_body_guides) as f32)
            .to_array(),
        asset.meta.face_guide_norm_ys,
        vp.x_axis.to_array(),
        vp.y_axis.to_array(),
        vp.z_axis.to_array(),
        vp.w_axis.to_array(),
        [
            texel,
            shadow_size as f32,
            params.notan_threshold.clamp(0., 0.95),
            0.,
        ],
        Vec3::from_array(crate::stylized_shading::NOTAN_LIGHT_SRGB)
            .extend(0.)
            .to_array(),
        Vec3::from_array(crate::stylized_shading::NOTAN_SHADOW_SRGB)
            .extend(0.)
            .to_array(),
    ];
    let mut vertices = Vec::<Vertex<5>>::new();
    let mut indices = Vec::new();
    if !params.transparent_bg {
        for (x, y) in [(-1., -1.), (3., -1.), (-1., 3.)] {
            vertices.push([
                [x, y, 0.99999994, 1.],
                [0.; 4],
                [0.; 4],
                [0.; 4],
                [0., 0., -2., 0.],
            ]);
        }
        indices.extend([0, 1, 2]);
    }
    if params.show_outline && params.render_mode != AnimeRenderMode::Notan && outline_px > 0.05 {
        for (prim, mesh) in prims.iter().zip(&asset.primitives) {
            let base = u32::try_from(vertices.len()).ok()?;
            for v in &prim.outline_verts {
                vertices.push([
                    [v.ndc_xy.x, v.ndc_xy.y, v.depth * 0.5 + 0.5, 1.],
                    [0.; 4],
                    [0.; 4],
                    [0.; 4],
                    [0., 0., -1., 0.],
                ]);
            }
            for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
                let [v0, v1, v2] = [a, b, c].map(|i| prim.outline_verts[i as usize]);
                if v0.mask + v1.mask + v2.mask >= 0.05
                    && (v1.ndc_xy - v0.ndc_xy).perp_dot(v2.ndc_xy - v0.ndc_xy) < 0.
                {
                    indices.extend([base + a, base + b, base + c]);
                }
            }
        }
    }

    let mut descriptors = Vec::new();
    let mut atlas = vec![255; 4];
    let mut offsets = vec![None; asset.textures.len()];
    for (id, (prim, mesh)) in prims.iter().zip(&asset.primitives).enumerate() {
        let mut info = [0, 1, 1, 0];
        if params.show_texture
            && matches!(
                params.render_mode,
                AnimeRenderMode::Cel | AnimeRenderMode::Sculpt
            )
            && let Some(ti) = prim.texture_index
            && let Some(tex) = asset.textures.get(ti)
            && tex.width > 0
            && tex.height > 0
        {
            let off = if let Some(off) = offsets[ti] {
                off
            } else {
                let off = u32::try_from(atlas.len() / 4).ok()?;
                atlas.extend_from_slice(
                    tex.rgba
                        .get(..tex.width as usize * tex.height as usize * 4)?,
                );
                offsets[ti] = Some(off);
                off
            };
            info = [off, tex.width, tex.height, 1];
        }
        descriptors.push(info);
        let base = u32::try_from(vertices.len()).ok()?;
        for v in &prim.verts {
            let w = -v.view_pos.z;
            vertices.push([
                [v.ndc_xy.x * w, v.ndc_xy.y * w, (v.depth * 0.5 + 0.5) * w, w],
                v.world_pos.extend(0.).to_array(),
                v.world_normal.extend(0.).to_array(),
                v.head_norm_pos.extend(v.head_mask).to_array(),
                [v.uv.x, v.uv.y, id as f32, u8::from(prim.is_head) as f32],
            ]);
        }
        for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
            let [v0, v1, v2] = [a, b, c].map(|i| &prim.verts[i as usize]);
            if v0.view_pos.z.max(v1.view_pos.z).max(v2.view_pos.z) < -0.02
                && (v1.ndc_xy - v0.ndc_xy).perp_dot(v2.ndc_xy - v0.ndc_xy) > 0.
            {
                indices.extend([base + a, base + b, base + c]);
            }
        }
    }
    if descriptors.is_empty() {
        return None;
    }
    RASTER.draw(
        size,
        [0; 4],
        &vertices,
        Some(&indices),
        &[
            bytemuck::cast_slice(&globals),
            bytemuck::cast_slice(samples),
            bytemuck::cast_slice(&descriptors),
            &atlas,
        ],
    )
}
