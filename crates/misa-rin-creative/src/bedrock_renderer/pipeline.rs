use crate::bedrock_model::{
    BedrockAnimation, BedrockMesh, BedrockModelMesh, build_bedrock_mesh_for_pose,
};
use glam::DVec3;
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use std::borrow::Cow;
use std::cell::RefCell;
use std::f64::consts::{FRAC_PI_2, PI};

use super::lighting::{compute_lighting_for_time, compute_skybox_palette, default_light_direction};
use super::rasterizer::{
    apply_ground_distance_fade, apply_shadow_mask, apply_shadow_mask_to_alpha, blur_mask,
    build_ground_mesh, build_self_shadow_map, composite_opaque_background,
    rasterize_contact_shadow_mask, rasterize_mesh, rasterize_planar_shadow_mask,
};
use super::skybox::{VolumetricCloudParams, composite_volumetric_skybox_parallel};
use super::{
    BakeRenderOptions, BakeRendererPreset, BedrockRenderError, CAMERA_ZOOM_MAX, CAMERA_ZOOM_MIN,
    CloudNoiseTexture, GRID_VIEW_FILL_RATIO, RealtimeRenderOptions, RenderViewMode, RenderedFrame,
    Rgba8, SINGLE_VIEW_FILL_RATIO, TextureView, validate_render_dimensions,
};

// ============================================================================
// 3. 主渲染器入口 (BedrockRenderer)
// ============================================================================

/// Bedrock 3D 实时渲染器与离线烘焙引擎。
pub struct BedrockRenderer;

impl BedrockRenderer {
    /// 实时 Z-Buffer 渲染，直接返回直通 RGBA8 `(width, height, pixels)`，无需 PNG 编码。
    pub fn render_realtime_rgba(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        options: &RealtimeRenderOptions,
    ) -> Result<(u32, u32, Vec<u8>), BedrockRenderError> {
        Self::render_realtime(base_model, texture, animation, options).map(RenderedFrame::into_rgba)
    }

    /// 离线高质量烘焙渲染，直接返回直通 RGBA8 `(width, height, pixels)`，无需 PNG 编码。
    pub fn bake_render_rgba(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        cloud_noise: Option<&CloudNoiseTexture>,
        options: &BakeRenderOptions,
    ) -> Result<(u32, u32, Vec<u8>), BedrockRenderError> {
        Self::bake_render(base_model, texture, animation, cloud_noise, options)
            .map(RenderedFrame::into_rgba)
    }

    /// 创建蒙特卡洛渐进式路径追踪会话（供渐进式预览与交互 Worker 分批调用）。
    pub fn create_path_trace_session(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        cloud_noise: Option<&CloudNoiseTexture>,
        options: &crate::bedrock_pathtracer::PathTraceOptions,
    ) -> Result<crate::bedrock_pathtracer::ProgressiveBakeSession, BedrockRenderError> {
        crate::bedrock_pathtracer::ProgressiveBakeSession::new(
            base_model,
            texture,
            animation,
            cloud_noise,
            options,
        )
    }

    /// 一次性物理路径追踪烘焙渲染，直接返回直通 RGBA8 `(width, height, pixels)`。
    pub fn bake_path_trace_rgba(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        cloud_noise: Option<&CloudNoiseTexture>,
        options: &crate::bedrock_pathtracer::PathTraceOptions,
    ) -> Result<(u32, u32, Vec<u8>), BedrockRenderError> {
        crate::bedrock_pathtracer::render_path_traced_bake(
            base_model,
            texture,
            animation,
            cloud_noise,
            options,
        )
    }

    /// 实时 Z-Buffer 渲染（支持单视图 / 四视图 / 六视图、动画帧采样与画布 RGBA 贴图映射）。
    pub fn render_realtime(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        options: &RealtimeRenderOptions,
    ) -> Result<RenderedFrame, BedrockRenderError> {
        validate_render_dimensions(options.width, options.height)?;

        let mesh = resolve_frame_mesh(base_model, animation);
        let zoom = options.zoom.clamp(CAMERA_ZOOM_MIN, CAMERA_ZOOM_MAX);
        let pitch = options.pitch.clamp(-FRAC_PI_2, FRAC_PI_2);

        match options.view_mode {
            RenderViewMode::Single => {
                let mut frame = render_single_view_buffers(
                    base_model,
                    &mesh,
                    texture,
                    options.width,
                    options.height,
                    true,
                    &SceneRenderParams {
                        yaw: options.yaw,
                        pitch,
                        zoom,
                        fill_ratio: SINGLE_VIEW_FILL_RATIO,
                        light_direction: options.light_direction,
                        ambient: options.ambient,
                        diffuse: options.diffuse,
                        sun_color: Rgba8::WHITE,
                        sky_color: Rgba8::from_hex(0xBFD9FF),
                        ground_bounce_color: Rgba8::WHITE,
                        specular_strength: 0.25,
                        roughness: 0.55,
                        exposure: 1.0,
                        tone_map: false,
                        light_follows_camera: options.light_follows_camera,
                        show_ground: options.show_ground,
                        ground_y: base_model.mesh.bounds_min.y,
                        align_model_to_ground: false,
                        ground_color: options.ground_color,
                        show_ground_shadow: false,
                        ground_shadow_strength: 0.0,
                        ground_shadow_blur_radius: 0,
                        ground_shadow_into_alpha: false,
                        enable_self_shadow: false,
                        self_shadow_strength: 0.0,
                        self_shadow_map_size: 512,
                        self_shadow_bias: 0.02,
                        self_shadow_slope_bias: 0.03,
                        self_shadow_pcf_radius: 0,
                        enable_contact_shadow: false,
                        contact_shadow_strength: 0.0,
                        contact_shadow_blur_radius: 0,
                        contact_shadow_depth_epsilon: 0.012,
                    },
                );
                if options.background.0[3] > 0 {
                    composite_opaque_background(&mut frame.rgba, options.background);
                }
                Ok(frame)
            }
            RenderViewMode::Quad => {
                // 2x2：前、后、左、右
                let views = [(0.0, 0.0), (PI, 0.0), (-FRAC_PI_2, 0.0), (FRAC_PI_2, 0.0)];
                render_grid_views(base_model, &mesh, texture, options, zoom, 2, 2, &views)
            }
            RenderViewMode::SixView => {
                // 2x3：前、底、后、左、顶、右（对应参考卡片六视图）
                let views = [
                    (0.0, 0.0),
                    (0.0, FRAC_PI_2),
                    (PI, 0.0),
                    (-FRAC_PI_2, 0.0),
                    (0.0, -FRAC_PI_2),
                    (FRAC_PI_2, 0.0),
                ];
                render_grid_views(base_model, &mesh, texture, options, zoom, 2, 3, &views)
            }
        }
    }

    /// 离线高质量烘焙渲染（`Cycles` 预设路由至纯 Rust 物理路径追踪引擎；`Normal`/`Cinematic` 保留经典 Z-Buffer + 体积云管线）。
    pub fn bake_render(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        cloud_noise: Option<&CloudNoiseTexture>,
        options: &BakeRenderOptions,
    ) -> Result<RenderedFrame, BedrockRenderError> {
        let (width, height) = options.resolution.dimensions()?;
        if options.preset == BakeRendererPreset::Cycles {
            let pt_opts = crate::bedrock_pathtracer::PathTraceOptions::from_bake_options(
                options, width, height,
            );
            let (out_w, out_h, rgba) = crate::bedrock_pathtracer::render_path_traced_bake(
                base_model,
                texture,
                animation,
                cloud_noise,
                &pt_opts,
            )?;
            return Ok(RenderedFrame {
                width: out_w,
                height: out_h,
                rgba,
            });
        }
        let mesh = resolve_frame_mesh(base_model, animation);

        let yaw = if options.yaw.is_finite() {
            options.yaw
        } else {
            0.0
        };
        let pitch = if options.pitch.is_finite() {
            options.pitch.clamp(-FRAC_PI_2, FRAC_PI_2)
        } else {
            0.0
        };
        let zoom = if options.zoom.is_finite() {
            options.zoom.clamp(CAMERA_ZOOM_MIN, CAMERA_ZOOM_MAX)
        } else {
            1.0
        };

        let uses_baked = options.preset.uses_baked_lighting();
        let is_cinematic = options.preset == BakeRendererPreset::Cinematic;
        let is_cycles = options.preset == BakeRendererPreset::Cycles;

        let baked_lighting = if uses_baked {
            Some(compute_lighting_for_time(options.time_hours, false))
        } else {
            None
        };

        let specular_strength = match baked_lighting {
            Some(l) if is_cycles => l.specular_strength * 0.65,
            Some(l) => l.specular_strength,
            None => 0.25,
        };
        let roughness = match baked_lighting {
            Some(_) if is_cycles => 0.68,
            Some(l) => l.roughness,
            None => 0.55,
        };
        let exposure = match baked_lighting {
            Some(l) if is_cinematic => l.exposure * 1.05,
            Some(l) => l.exposure,
            None => 1.0,
        };

        let base_ambient = baked_lighting.map(|l| l.ambient).unwrap_or(0.55);
        let base_diffuse = baked_lighting.map(|l| l.diffuse).unwrap_or(0.45);
        let mut adjusted_ambient = base_ambient;
        let mut adjusted_diffuse = base_diffuse;
        let contrast = if options.contrast.is_finite() {
            options.contrast.clamp(0.0, 2.0)
        } else {
            1.0
        };
        if (contrast - 1.0).abs() > 1e-6 {
            let sum = base_ambient + base_diffuse;
            if sum > 0.0 {
                adjusted_diffuse = (base_diffuse * contrast).clamp(0.0, sum);
                adjusted_ambient = (sum - adjusted_diffuse).clamp(0.0, sum);
            }
        }
        adjusted_ambient = adjusted_ambient.clamp(0.0, 1.0);
        adjusted_diffuse = adjusted_diffuse.clamp(0.0, 1.0);

        let brightness = if options.brightness.is_finite() {
            options.brightness.clamp(0.5, 2.0)
        } else {
            1.0
        };
        let adjusted_exposure = (exposure * brightness).clamp(0.0, 4.0);

        let show_ground_plane = if options.transparent_background {
            uses_baked
        } else {
            options.show_ground
        };
        let show_ground_shadow = show_ground_plane && uses_baked;
        let ground_shadow_blur = if show_ground_shadow {
            if is_cinematic {
                0
            } else if is_cycles {
                (baked_lighting.unwrap().shadow_blur_radius + 2).min(10)
            } else {
                baked_lighting.unwrap().shadow_blur_radius
            }
        } else {
            0
        };

        let fill_ratio = match options.view_mode {
            RenderViewMode::Single => SINGLE_VIEW_FILL_RATIO,
            RenderViewMode::Quad | RenderViewMode::SixView => GRID_VIEW_FILL_RATIO,
        };

        let scene_params = SceneRenderParams {
            yaw,
            pitch,
            zoom,
            fill_ratio,
            light_direction: baked_lighting
                .map(|l| l.light_direction)
                .unwrap_or_else(default_light_direction),
            ambient: adjusted_ambient,
            diffuse: adjusted_diffuse,
            sun_color: baked_lighting.map(|l| l.sun_color).unwrap_or(Rgba8::WHITE),
            sky_color: baked_lighting
                .map(|l| l.sky_color)
                .unwrap_or(Rgba8::from_hex(0xBFD9FF)),
            ground_bounce_color: baked_lighting
                .map(|l| l.ground_bounce_color)
                .unwrap_or(Rgba8::WHITE),
            specular_strength,
            roughness,
            exposure: adjusted_exposure,
            tone_map: uses_baked,
            light_follows_camera: !uses_baked,
            show_ground: show_ground_plane,
            ground_y: base_model.mesh.bounds_min.y,
            align_model_to_ground: false,
            ground_color: if options.transparent_background {
                Rgba8::TRANSPARENT
            } else {
                Rgba8::WHITE
            },
            show_ground_shadow,
            ground_shadow_strength: if show_ground_shadow {
                baked_lighting.unwrap().shadow_strength
            } else {
                0.0
            },
            ground_shadow_blur_radius: ground_shadow_blur,
            ground_shadow_into_alpha: options.transparent_background,
            enable_self_shadow: uses_baked,
            self_shadow_strength: 1.0,
            self_shadow_map_size: if is_cinematic { 2048 } else { 1024 },
            self_shadow_bias: if is_cycles { 0.03 } else { 0.02 },
            self_shadow_slope_bias: if is_cycles { 0.05 } else { 0.04 },
            self_shadow_pcf_radius: if is_cycles { 3 } else { 0 },
            enable_contact_shadow: uses_baked,
            contact_shadow_strength: if is_cinematic { 0.22 } else { 0.14 },
            contact_shadow_blur_radius: if is_cinematic {
                0
            } else if is_cycles {
                4
            } else {
                2
            },
            contact_shadow_depth_epsilon: 0.012,
        };

        let render_bake_view =
            |view_w: u32, view_h: u32, view_yaw: f64, view_pitch: f64| -> RenderedFrame {
                let mut params = scene_params;
                params.yaw = view_yaw;
                params.pitch = view_pitch;
                let mut frame = render_single_view_buffers(
                    base_model, &mesh, texture, view_w, view_h, false, &params,
                );

                if !options.transparent_background {
                    let normal_bg = Rgba8::from_hex(if options.is_dark_theme {
                        0x101010
                    } else {
                        0xF7F7F7
                    });
                    let normal_sky_color = Rgba8::from_hex(0xBFD9FF);

                    if options.show_sky && uses_baked {
                        let lighting = baked_lighting.unwrap();
                        let palette = compute_skybox_palette(
                            options.time_hours,
                            false,
                            lighting.sky_color,
                            lighting.sun_color,
                        );
                        let cloud_params = VolumetricCloudParams {
                            width: view_w,
                            height: view_h,
                            time_hours: options.time_hours as f32,
                            seed: options.seed as f32,
                            camera_yaw: view_yaw as f32,
                            camera_pitch: view_pitch as f32,
                            camera_zoom: zoom as f32,
                            sun_dir: lighting.light_direction.as_vec3().normalize(),
                            sun_color: lighting.sun_color.to_rgb_f32(),
                            zenith_color: palette.zenith.to_rgb_f32(),
                            horizon_color: palette.horizon.to_rgb_f32(),
                            cloud_color: palette.cloud_color.to_rgb_f32(),
                            cloud_height: 60.0,
                            tile_world_size: 260.0,
                            block_texel_size: 24.0,
                            cloud_opacity: palette.cloud_opacity.clamp(0.0, 1.0) as f32,
                            shadow_strength: palette.shader_shadow_strength.clamp(0.0, 1.0) as f32,
                        };
                        composite_volumetric_skybox_parallel(
                            &mut frame.rgba,
                            &cloud_params,
                            cloud_noise,
                        );
                    } else {
                        let bg = if options.show_sky && !uses_baked {
                            normal_sky_color
                        } else {
                            baked_lighting.map(|l| l.background).unwrap_or(normal_bg)
                        };
                        composite_opaque_background(&mut frame.rgba, bg);
                    }
                }
                frame
            };

        match options.view_mode {
            RenderViewMode::Single => Ok(render_bake_view(width, height, yaw, pitch)),
            RenderViewMode::Quad => {
                // 2x2：前、后、左、右
                let views = [(0.0, 0.0), (PI, 0.0), (-FRAC_PI_2, 0.0), (FRAC_PI_2, 0.0)];
                Ok(compose_bake_grid_views(
                    width,
                    height,
                    2,
                    2,
                    &views,
                    options.transparent_background,
                    options.is_dark_theme,
                    render_bake_view,
                ))
            }
            RenderViewMode::SixView => {
                // 2x3：正、底、背、左、顶、右（对应正/背/顶/底/左/右六个标准视角）
                let views = [
                    (0.0, 0.0),
                    (0.0, FRAC_PI_2),
                    (PI, 0.0),
                    (-FRAC_PI_2, 0.0),
                    (0.0, -FRAC_PI_2),
                    (FRAC_PI_2, 0.0),
                ];
                Ok(compose_bake_grid_views(
                    width,
                    height,
                    2,
                    3,
                    &views,
                    options.transparent_background,
                    options.is_dark_theme,
                    render_bake_view,
                ))
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn compose_bake_grid_views<F>(
    width: u32,
    height: u32,
    cols: u32,
    rows: u32,
    views: &[(f64, f64)],
    transparent_background: bool,
    is_dark_theme: bool,
    render_cell: F,
) -> RenderedFrame
where
    F: Fn(u32, u32, f64, f64) -> RenderedFrame + Sync,
{
    let col_edge = |c: u32| -> u32 { ((c as u64 * width as u64) / cols as u64) as u32 };
    let row_edge = |r: u32| -> u32 { ((r as u64 * height as u64) / rows as u64) as u32 };

    let cell_specs: Vec<(u32, u32, u32, u32, f64, f64)> = views
        .iter()
        .enumerate()
        .map(|(idx, &(vyaw, vpitch))| {
            let col = (idx as u32) % cols;
            let row = (idx as u32) / cols;
            let x0 = col_edge(col);
            let x1 = col_edge(col + 1).max(x0 + 1).min(width);
            let y0 = row_edge(row);
            let y1 = row_edge(row + 1).max(y0 + 1).min(height);
            (x0, y0, x1 - x0, y1 - y0, vyaw, vpitch)
        })
        .collect();

    #[cfg(not(target_family = "wasm"))]
    let rendered_cells: Vec<(u32, u32, RenderedFrame)> = cell_specs
        .par_iter()
        .map(|&(ox, oy, cw, ch, vyaw, vpitch)| (ox, oy, render_cell(cw, ch, vyaw, vpitch)))
        .collect();
    #[cfg(target_family = "wasm")]
    let rendered_cells: Vec<(u32, u32, RenderedFrame)> = cell_specs
        .iter()
        .map(|&(ox, oy, cw, ch, vyaw, vpitch)| (ox, oy, render_cell(cw, ch, vyaw, vpitch)))
        .collect();

    let mut canvas = vec![0u8; (width as usize) * (height as usize) * 4];
    for (ox, oy, cell) in rendered_cells {
        for y in 0..cell.height {
            let dy = oy + y;
            if dy >= height {
                break;
            }
            let copy_w = cell.width.min(width - ox) as usize;
            let src_start = (y * cell.width) as usize * 4;
            let dst_start = (dy * width + ox) as usize * 4;
            canvas[dst_start..dst_start + copy_w * 4]
                .copy_from_slice(&cell.rgba[src_start..src_start + copy_w * 4]);
        }
    }

    if !transparent_background {
        let grid_line_color = if is_dark_theme {
            Rgba8([54, 54, 62, 255])
        } else {
            Rgba8([180, 180, 180, 255])
        };
        for c in 1..cols {
            let x = col_edge(c).min(width - 1);
            for y in 0..height {
                let di = ((y * width + x) * 4) as usize;
                canvas[di..di + 4].copy_from_slice(&grid_line_color.0);
            }
        }
        for r in 1..rows {
            let y = row_edge(r).min(height - 1);
            for x in 0..width {
                let di = ((y * width + x) * 4) as usize;
                canvas[di..di + 4].copy_from_slice(&grid_line_color.0);
            }
        }
    }

    RenderedFrame {
        width,
        height,
        rgba: canvas,
    }
}

pub(crate) fn resolve_frame_mesh<'a>(
    base_model: &'a BedrockModelMesh,
    animation: Option<(&BedrockAnimation, f64)>,
) -> Cow<'a, BedrockMesh> {
    match animation {
        None => Cow::Borrowed(&base_model.mesh),
        Some((anim, time_sec)) => {
            let pose = anim.sample_pose(&base_model.model, time_sec, Some(time_sec), 0.0, 1.0);
            Cow::Owned(build_bedrock_mesh_for_pose(
                &base_model.model,
                base_model.center,
                &pose,
            ))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_grid_views(
    base_model: &BedrockModelMesh,
    mesh: &BedrockMesh,
    texture: Option<TextureView<'_>>,
    options: &RealtimeRenderOptions,
    zoom: f64,
    cols: u32,
    rows: u32,
    views: &[(f64, f64)],
) -> Result<RenderedFrame, BedrockRenderError> {
    let cell_w = (options.width / cols).max(1);
    let cell_h = (options.height / rows).max(1);
    let mut canvas = vec![0u8; (options.width as usize) * (options.height as usize) * 4];
    if options.background.0[3] > 0 {
        for px in canvas.chunks_exact_mut(4) {
            px.copy_from_slice(&options.background.0);
        }
    }

    let render_cell = |&(vyaw, vpitch): &(f64, f64)| {
        render_single_view_buffers(
            base_model,
            mesh,
            texture,
            cell_w,
            cell_h,
            true,
            &SceneRenderParams {
                yaw: vyaw,
                pitch: vpitch,
                zoom,
                fill_ratio: GRID_VIEW_FILL_RATIO,
                light_direction: options.light_direction,
                ambient: options.ambient,
                diffuse: options.diffuse,
                sun_color: Rgba8::WHITE,
                sky_color: Rgba8::from_hex(0xBFD9FF),
                ground_bounce_color: Rgba8::WHITE,
                specular_strength: 0.25,
                roughness: 0.55,
                exposure: 1.0,
                tone_map: false,
                light_follows_camera: options.light_follows_camera,
                show_ground: options.show_ground,
                ground_y: base_model.mesh.bounds_min.y,
                align_model_to_ground: false,
                ground_color: options.ground_color,
                show_ground_shadow: false,
                ground_shadow_strength: 0.0,
                ground_shadow_blur_radius: 0,
                ground_shadow_into_alpha: false,
                enable_self_shadow: false,
                self_shadow_strength: 0.0,
                self_shadow_map_size: 256,
                self_shadow_bias: 0.02,
                self_shadow_slope_bias: 0.03,
                self_shadow_pcf_radius: 0,
                enable_contact_shadow: false,
                contact_shadow_strength: 0.0,
                contact_shadow_blur_radius: 0,
                contact_shadow_depth_epsilon: 0.012,
            },
        )
    };
    #[cfg(not(target_family = "wasm"))]
    let rendered_cells: Vec<RenderedFrame> = views.par_iter().map(render_cell).collect();
    #[cfg(target_family = "wasm")]
    let rendered_cells: Vec<RenderedFrame> = views.iter().map(render_cell).collect();

    for (idx, cell) in rendered_cells.into_iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let ox = col * cell_w;
        let oy = row * cell_h;
        for y in 0..cell.height {
            let dy = oy + y;
            if dy >= options.height {
                break;
            }
            for x in 0..cell.width {
                let dx = ox + x;
                if dx >= options.width {
                    break;
                }
                let si = ((y * cell.width + x) * 4) as usize;
                let di = ((dy * options.width + dx) * 4) as usize;
                let sa = cell.rgba[si + 3];
                if sa == 255 {
                    canvas[di..di + 4].copy_from_slice(&cell.rgba[si..si + 4]);
                } else if sa > 0 {
                    let inv = 255 - sa as u32;
                    let a = sa as u32;
                    for c in 0..3 {
                        canvas[di + c] =
                            ((cell.rgba[si + c] as u32 * a + canvas[di + c] as u32 * inv + 127)
                                / 255) as u8;
                    }
                    canvas[di + 3] = (a + (canvas[di + 3] as u32 * inv + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    // 绘制多视图分隔线
    if options.grid_line_color.0[3] > 0 {
        for c in 1..cols {
            let x = (c * cell_w).min(options.width - 1);
            for y in 0..options.height {
                let di = ((y * options.width + x) * 4) as usize;
                canvas[di..di + 4].copy_from_slice(&options.grid_line_color.0);
            }
        }
        for r in 1..rows {
            let y = (r * cell_h).min(options.height - 1);
            for x in 0..options.width {
                let di = ((y * options.width + x) * 4) as usize;
                canvas[di..di + 4].copy_from_slice(&options.grid_line_color.0);
            }
        }
    }

    Ok(RenderedFrame {
        width: options.width,
        height: options.height,
        rgba: canvas,
    })
}

// ============================================================================
// 4. CPU Z-Buffer 光栅化管线 + 自阴影 + 地面软阴影 + 接触阴影
// ============================================================================

#[derive(Clone, Copy)]
pub(super) struct SceneRenderParams {
    yaw: f64,
    pitch: f64,
    zoom: f64,
    fill_ratio: f64,
    light_direction: DVec3,
    ambient: f64,
    diffuse: f64,
    sun_color: Rgba8,
    sky_color: Rgba8,
    ground_bounce_color: Rgba8,
    specular_strength: f64,
    roughness: f64,
    exposure: f64,
    tone_map: bool,
    light_follows_camera: bool,
    show_ground: bool,
    ground_y: f64,
    align_model_to_ground: bool,
    ground_color: Rgba8,
    show_ground_shadow: bool,
    ground_shadow_strength: f64,
    ground_shadow_blur_radius: usize,
    ground_shadow_into_alpha: bool,
    enable_self_shadow: bool,
    self_shadow_strength: f64,
    self_shadow_map_size: usize,
    self_shadow_bias: f64,
    self_shadow_slope_bias: f64,
    self_shadow_pcf_radius: i32,
    enable_contact_shadow: bool,
    contact_shadow_strength: f64,
    contact_shadow_blur_radius: usize,
    contact_shadow_depth_epsilon: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CameraFraming {
    pub(crate) target: DVec3,
    pub(crate) extent: f64,
    pub(crate) fill_ratio: f64,
}

/// 根据应用骨骼动画后的实际网格包围盒计算相机中心与三维对角线构图范围：
/// - 使用三维包围盒对角线（包围球直径）保证正方体等模型旋转到任意斜视角时四角仍在视口内；
/// - 将相机中心对准变形后网格的实际几何中心，避免跳跃/趴卧等动画姿态裁头或裁脚；
/// - 对极端飞头彩蛋动画（如 `anime_head` 瞬移 138 格）设定 `2.0 * base_diag` 上限保护。
pub(crate) fn compute_camera_framing(
    base_model: &BedrockModelMesh,
    mesh: &BedrockMesh,
    fill_ratio: f64,
) -> Option<CameraFraming> {
    let base_size = base_model.mesh.size();
    let base_max_axis = base_size
        .x
        .abs()
        .max(base_size.y.abs().max(base_size.z.abs()));
    let base_diag = base_size.length().max(base_max_axis);
    if !base_diag.is_finite() || base_diag <= 0.0 {
        return None;
    }

    let mesh_size = mesh.size();
    let mesh_max_axis = mesh_size
        .x
        .abs()
        .max(mesh_size.y.abs().max(mesh_size.z.abs()));
    let mesh_diag = mesh_size.length().max(mesh_max_axis);
    if !mesh_diag.is_finite() || mesh_diag <= 0.0 {
        return Some(CameraFraming {
            target: DVec3::ZERO,
            extent: base_diag,
            fill_ratio: fill_ratio.clamp(0.4, 0.95),
        });
    }

    let max_extent = base_diag * 2.0;
    let extent = mesh_diag.max(base_diag).min(max_extent);
    let raw_center = mesh.center();
    let target = if mesh_diag <= max_extent {
        raw_center
    } else {
        raw_center * (max_extent / mesh_diag)
    };
    Some(CameraFraming {
        target,
        extent,
        fill_ratio: fill_ratio.clamp(0.4, 0.95),
    })
}

struct RenderScratchBuffers {
    color_buffer: Vec<u8>,
    depth_buffer: Vec<f32>,
    shadow_mask: Vec<u8>,
    shadow_scratch: Vec<u8>,
}

thread_local! {
    static RENDER_SCRATCH: RefCell<RenderScratchBuffers> = const {
        RefCell::new(RenderScratchBuffers {
            color_buffer: Vec::new(),
            depth_buffer: Vec::new(),
            shadow_mask: Vec::new(),
            shadow_scratch: Vec::new(),
        })
    };
}

fn render_single_view_buffers(
    base_model: &BedrockModelMesh,
    mesh: &BedrockMesh,
    texture: Option<TextureView<'_>>,
    width: u32,
    height: u32,
    _preview: bool,
    params: &SceneRenderParams,
) -> RenderedFrame {
    let w = width as usize;
    let h = height as usize;
    let pixel_count = w * h;
    let color_bytes = pixel_count * 4;

    let Some(framing) = compute_camera_framing(base_model, mesh, params.fill_ratio) else {
        return RenderedFrame {
            width,
            height,
            rgba: vec![0u8; color_bytes],
        };
    };
    if mesh.triangles.is_empty() {
        return RenderedFrame {
            width,
            height,
            rgba: vec![0u8; color_bytes],
        };
    }

    #[cfg(not(target_family = "wasm"))]
    let gpu = _preview && pixel_count >= 65_536 && crate::gpu_viewport::device(3).is_some();
    #[cfg(target_family = "wasm")]
    let gpu = false;
    // Reuse the existing double-precision clipping and per-face lighting on both
    // paths. If a GPU batch fails, replay this frame once into CPU buffers.
    let rendered = RENDER_SCRATCH.with(|scratch_cell| {
        #[cfg(not(target_family = "wasm"))]
        let mut vertices = gpu.then(Vec::new);
        let mut scratch = scratch_cell.borrow_mut();
        let RenderScratchBuffers {
            color_buffer,
            depth_buffer,
            shadow_mask,
            shadow_scratch,
        } = &mut *scratch;

        if !gpu {
            color_buffer.resize(color_bytes, 0);
            color_buffer.fill(0);
            depth_buffer.resize(pixel_count, 0.0);
            depth_buffer.fill(0.0);
        }

        let extent_scalar = framing.extent;
        let model_y_offset = if params.show_ground && params.align_model_to_ground {
            params.ground_y - base_model.mesh.bounds_min.y
        } else {
            0.0
        };
        // 统一将场景平移至相机目标中心：保持模型与地面的相对高度不变，同时让动画姿态居中不裁头。
        let model_offset = DVec3::new(
            -framing.target.x,
            model_y_offset - framing.target.y,
            -framing.target.z,
        );
        let ground_y_shifted = params.ground_y - framing.target.y;

        let light_dir = if params.light_direction.length_squared() > 0.0 {
            params.light_direction.normalize()
        } else {
            default_light_direction()
        };

        if params.show_ground_shadow || params.enable_contact_shadow {
            if shadow_mask.len() != pixel_count {
                shadow_mask.resize(pixel_count, 0);
            }
            if shadow_scratch.len() != pixel_count {
                shadow_scratch.resize(pixel_count, 0);
            }
        }

        // 1. 地面与地面平面投影软阴影
        if params.show_ground {
            let ground_half_size = (extent_scalar * 128.0).max(256.0);
            let ground_mesh = build_ground_mesh(ground_y_shifted, ground_half_size, true);
            rasterize_mesh(
                &ground_mesh,
                color_buffer,
                depth_buffer,
                w,
                h,
                extent_scalar,
                framing.fill_ratio,
                params.yaw,
                params.pitch,
                params.zoom,
                DVec3::ZERO,
                light_dir,
                params.ambient,
                params.diffuse,
                params.sun_color,
                params.sky_color,
                params.ground_bounce_color,
                params.specular_strength,
                params.roughness,
                params.exposure,
                params.tone_map,
                params.light_follows_camera,
                None,
                0,
                0,
                params.ground_color,
                None,
                0.0,
                0.02,
                0.03,
                0,
                #[cfg(not(target_family = "wasm"))]
                vertices.as_mut(),
            );

            if params.show_ground_shadow {
                shadow_mask.fill(0);
                rasterize_planar_shadow_mask(
                    mesh,
                    shadow_mask,
                    depth_buffer,
                    w,
                    h,
                    extent_scalar,
                    framing.fill_ratio,
                    params.yaw,
                    params.pitch,
                    params.zoom,
                    light_dir,
                    params.light_follows_camera,
                    ground_y_shifted,
                    model_offset,
                    texture,
                    base_model.model.texture_width,
                    base_model.model.texture_height,
                    1,
                );
                if params.ground_shadow_blur_radius > 0 {
                    blur_mask(
                        shadow_mask,
                        shadow_scratch,
                        w,
                        h,
                        params.ground_shadow_blur_radius,
                    );
                }
                if params.ground_shadow_into_alpha && params.ground_color.0[3] == 0 {
                    apply_shadow_mask_to_alpha(
                        color_buffer,
                        depth_buffer,
                        shadow_mask,
                        params.ground_shadow_strength,
                    );
                } else {
                    apply_shadow_mask(
                        color_buffer,
                        depth_buffer,
                        shadow_mask,
                        params.ground_shadow_strength,
                    );
                }
            }

            if params.tone_map {
                apply_ground_distance_fade(
                    color_buffer,
                    depth_buffer,
                    w,
                    h,
                    extent_scalar * 2.4,
                    ground_half_size,
                );
            }
        }

        // 2. 构建正交自阴影深度图
        let self_shadow_map = if params.enable_self_shadow && params.self_shadow_strength > 0.0 {
            build_self_shadow_map(
                mesh,
                extent_scalar,
                params.yaw,
                params.pitch,
                model_offset,
                light_dir,
                params.light_follows_camera,
                params.self_shadow_map_size,
                texture,
                base_model.model.texture_width,
                base_model.model.texture_height,
                1,
            )
        } else {
            None
        };

        // 3. 光栅化角色 3D 网格
        rasterize_mesh(
            mesh,
            color_buffer,
            depth_buffer,
            w,
            h,
            extent_scalar,
            framing.fill_ratio,
            params.yaw,
            params.pitch,
            params.zoom,
            model_offset,
            light_dir,
            params.ambient,
            params.diffuse,
            params.sun_color,
            params.sky_color,
            params.ground_bounce_color,
            params.specular_strength,
            params.roughness,
            params.exposure,
            params.tone_map,
            params.light_follows_camera,
            texture,
            base_model.model.texture_width,
            base_model.model.texture_height,
            Rgba8::from_rgb(200, 204, 212),
            self_shadow_map.as_ref(),
            params.self_shadow_strength,
            params.self_shadow_bias,
            params.self_shadow_slope_bias,
            params.self_shadow_pcf_radius,
            #[cfg(not(target_family = "wasm"))]
            vertices.as_mut(),
        );
        #[cfg(not(target_family = "wasm"))]
        if let Some(vertices) = vertices {
            return super::rasterizer::draw_preview(width, height, &vertices, texture).map(
                |rgba| RenderedFrame {
                    width,
                    height,
                    rgba,
                },
            );
        }

        // 4. 屏幕空间接触阴影
        if params.enable_contact_shadow && params.contact_shadow_strength > 0.0 {
            rasterize_contact_shadow_mask(
                depth_buffer,
                shadow_mask,
                w,
                h,
                params.contact_shadow_depth_epsilon,
            );
            if params.contact_shadow_blur_radius > 0 {
                blur_mask(
                    shadow_mask,
                    shadow_scratch,
                    w,
                    h,
                    params.contact_shadow_blur_radius,
                );
            }
            apply_shadow_mask(
                color_buffer,
                depth_buffer,
                shadow_mask,
                params.contact_shadow_strength,
            );
        }

        Some(RenderedFrame {
            width,
            height,
            rgba: color_buffer.clone(),
        })
    });
    rendered.unwrap_or_else(|| {
        render_single_view_buffers(base_model, mesh, texture, width, height, false, params)
    })
}
