use super::*;
use crate::bedrock_model::{BedrockGeometryModel, BedrockModelMesh, build_bedrock_model_mesh};
use crate::bedrock_renderer::{CloudNoiseTexture, TextureView};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn assets_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn load_steve_mesh() -> BedrockModelMesh {
    let steve =
        BedrockGeometryModel::from_file(assets_dir().join("bedrock_models/armor_steve.json"), None)
            .unwrap();
    build_bedrock_model_mesh(steve)
}

fn make_checker_skin_64x64() -> Vec<u8> {
    let mut buf = vec![0u8; 64 * 64 * 4];
    for y in 0..64usize {
        for x in 0..64usize {
            let i = (y * 64 + x) * 4;
            let c = if ((x / 4) + (y / 4)) % 2 == 0 {
                [225, 165, 115, 255]
            } else {
                [58, 128, 212, 255]
            };
            buf[i..i + 4].copy_from_slice(&c);
        }
    }
    buf
}

#[test]
fn test_hdr_env_map_time_of_day_studio_and_azimuth() {
    let times = [
        ("sunrise", 6.5, SkyEnvironmentKind::PhysicalSky),
        ("noon", 12.0, SkyEnvironmentKind::PhysicalSky),
        ("sunset", 17.6, SkyEnvironmentKind::PhysicalSky),
        ("night", 23.0, SkyEnvironmentKind::PhysicalSky),
        ("studio", 12.0, SkyEnvironmentKind::StudioSoftbox),
    ];

    for (label, hour, sky_mode) in times {
        let opts = PathTraceOptions {
            sky_mode,
            time_hours: hour,
            sun_azimuth_deg: 35.0,
            show_clouds: true,
            cloud_coverage: 0.5,
            ..Default::default()
        };
        let env = HdrEnvMap::build(&opts, None);
        assert_eq!(env.width, ENV_MAP_WIDTH);
        assert_eq!(env.height, ENV_MAP_HEIGHT);
        assert_eq!(env.pixels.len(), ENV_MAP_WIDTH * ENV_MAP_HEIGHT);
        assert!(!env.lights.is_empty(), "{label} should provide NEE lights");

        let mut total_energy = 0.0f64;
        let mut max_val = 0.0f32;
        for px in &env.pixels {
            assert!(
                px[0].is_finite() && px[1].is_finite() && px[2].is_finite(),
                "{label} env pixel must be finite"
            );
            assert!(
                px[0] >= 0.0 && px[1] >= 0.0 && px[2] >= 0.0,
                "{label} env pixel must be non-negative"
            );
            let l = px[0] + px[1] + px[2];
            total_energy += l as f64;
            max_val = max_val.max(l);
        }
        assert!(
            total_energy > 10.0 && max_val > 0.1,
            "{label} should output meaningful non-zero HDR energy (total={total_energy}, max={max_val})"
        );
    }

    // 验证太阳方向随 sun_azimuth_deg 明显变化
    let env_a = HdrEnvMap::build(
        &PathTraceOptions {
            time_hours: 9.0,
            sun_azimuth_deg: -60.0,
            ..Default::default()
        },
        None,
    );
    let env_b = HdrEnvMap::build(
        &PathTraceOptions {
            time_hours: 9.0,
            sun_azimuth_deg: 60.0,
            ..Default::default()
        },
        None,
    );
    assert!(
        env_a.sun_dir.dot(env_b.sun_dir) < 0.7,
        "sun_dir should rotate with sun_azimuth_deg: {:?} vs {:?}",
        env_a.sun_dir,
        env_b.sun_dir
    );
}

#[test]
fn test_progressive_bake_modes_water_reflection_and_shadow_catcher() {
    let base_mesh = load_steve_mesh();
    let skin = make_checker_skin_64x64();
    let tex = TextureView::new(&skin, 64, 64).unwrap();
    let cloud_tex = CloudNoiseTexture::from_png_file(assets_dir().join("clouds.png")).ok();

    // 1) WaterMirror：地面区域应有真实倒影亮度变化（非纯色平面）
    let t0 = Instant::now();
    let mut water_opts = PathTraceOptions::preset_sunrise_water(160, 120);
    water_opts.pitch = -0.24;
    water_opts.yaw = 0.45;
    let mut water_session =
        ProgressiveBakeSession::new(&base_mesh, Some(tex), None, cloud_tex.as_ref(), &water_opts)
            .unwrap();
    assert!(water_session.render_samples(8, None));
    assert_eq!(water_session.accumulated_samples(), 8);
    let (w, h, water_rgba) = water_session.resolve_rgba();
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!((w, h), (160, 120));
    assert!(water_rgba.chunks_exact(4).all(|px| px[3] == 255));

    // 检查画面下方水面区域（地面标签）的亮度动态变化（说明存在真实天空/模型倒影）
    let mut water_lumas = Vec::new();
    for y in (h * 72 / 100)..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            if water_session.surface_tag[idx] == SURFACE_TAG_GROUND {
                let off = idx * 4;
                let luma = (water_rgba[off] as u16
                    + water_rgba[off + 1] as u16
                    + water_rgba[off + 2] as u16)
                    / 3;
                water_lumas.push(luma);
            }
        }
    }
    assert!(
        water_lumas.len() > 200,
        "WaterMirror should expose visible ground water area, got {} pixels",
        water_lumas.len()
    );
    let min_l = *water_lumas.iter().min().unwrap();
    let max_l = *water_lumas.iter().max().unwrap();
    assert!(
        max_l > min_l + 20,
        "WaterMirror ground should contain clear sky/model reflection variation (min={min_l}, max={max_l}, {elapsed_ms:.1}ms)"
    );

    // 2) SunsetClouds
    let mut sunset_opts = PathTraceOptions::preset_sunset_clouds(128, 96);
    sunset_opts.samples = 6;
    let (_, _, sunset_rgba) = render_path_traced_bake(
        &base_mesh,
        Some(tex),
        None,
        cloud_tex.as_ref(),
        &sunset_opts,
    )
    .unwrap();
    assert!(sunset_rgba.chunks_exact(4).all(|px| px[3] == 255));
    assert!(
        sunset_rgba
            .chunks_exact(4)
            .any(|px| px[0] as i32 > px[2] as i32 + 15)
    );

    // 3) StudioFigure
    let mut studio_opts = PathTraceOptions::preset_studio_figure(128, 96);
    studio_opts.samples = 6;
    let (_, _, studio_rgba) =
        render_path_traced_bake(&base_mesh, Some(tex), None, None, &studio_opts).unwrap();
    assert!(studio_rgba.chunks_exact(4).all(|px| px[3] == 255));

    // 4) TransparentShadowCatcher：远景外透明、脚底有非零阴影 Alpha
    let mut shadow_opts = PathTraceOptions::preset_transparent_shadow(160, 160);
    shadow_opts.yaw = 0.45;
    shadow_opts.pitch = -0.35;
    shadow_opts.zoom = 0.9;
    shadow_opts.samples = 12;
    let (_, _, trans_rgba) =
        render_path_traced_bake(&base_mesh, Some(tex), None, None, &shadow_opts).unwrap();
    let transparent_outside = trans_rgba.chunks_exact(4).filter(|px| px[3] == 0).count();
    let shadow_alpha_pixels = trans_rgba
        .chunks_exact(4)
        .filter(|px| px[0] == 0 && px[1] == 0 && px[2] == 0 && px[3] > 0 && px[3] < 255)
        .count();
    let opaque_model = trans_rgba.chunks_exact(4).filter(|px| px[3] == 255).count();
    assert!(
        transparent_outside > 1000,
        "TransparentShadowCatcher should leave outer sky/ground fully transparent, got {transparent_outside}"
    );
    assert!(
        shadow_alpha_pixels > 40,
        "TransparentShadowCatcher should produce soft shadow alpha under feet, got {shadow_alpha_pixels}"
    );
    assert!(opaque_model > 500, "Model pixels should remain opaque");

    // 5) 取消打断测试：预先置位 cancel 立即返回 false
    let cancel_flag = AtomicBool::new(true);
    let before = water_session.accumulated_samples();
    assert!(!water_session.render_samples(4, Some(&cancel_flag)));
    assert_eq!(water_session.accumulated_samples(), before);
}

#[test]
fn test_albedo_demodulation_preserves_pixel_sharp_dual_color_skin() {
    let base_mesh = load_steve_mesh();

    // 构造 64×64 硬边双色测试皮肤：外层透明镂空，内层躯干左半鲜红 [235, 30, 30]，右半鲜蓝 [30, 80, 235]
    let mut skin = vec![0u8; 64 * 64 * 4];
    let mut fill_rect = |x0: usize, y0: usize, w: usize, h: usize, rgba: [u8; 4]| {
        for y in y0..(y0 + h) {
            for x in x0..(x0 + w) {
                let i = (y * 64 + x) * 4;
                skin[i..i + 4].copy_from_slice(&rgba);
            }
        }
    };
    // 脸部 UV x=[8..16), y=[8..16)：左半鲜红，右半鲜蓝
    fill_rect(8, 8, 4, 8, [235, 30, 30, 255]);
    fill_rect(12, 8, 4, 8, [30, 80, 235, 255]);
    // 躯干正面 UV x=[20..28), y=[20..32)：左半鲜红，右半鲜蓝
    fill_rect(20, 20, 4, 12, [235, 30, 30, 255]);
    fill_rect(24, 20, 4, 12, [30, 80, 235, 255]);

    let tex = TextureView::new(&skin, 64, 64).unwrap();
    let opts = PathTraceOptions {
        width: 192,
        height: 192,
        yaw: 0.0,
        pitch: 0.0,
        zoom: 1.15,
        dof_aperture: 0.0,
        sky_mode: SkyEnvironmentKind::StudioSoftbox,
        show_clouds: false,
        show_ground: false,
        transparent_background: true,
        surface_roughness: 0.65,
        surface_clearcoat: 0.0,
        edge_bevel: 0.0,
        bloom_strength: 0.0,
        samples: 16,
        max_bounces: 3,
        denoise: true,
        seed: 42,
        ..Default::default()
    };

    let (w, h, rgba) = render_path_traced_bake(&base_mesh, Some(tex), None, None, &opts).unwrap();

    // 在躯干中部水平扫描线（y ≈ h/2）上取中轴线左右相邻的色块像素，验证降噪后色相依然清晰分离
    let mid_y = h / 2;
    let cx = w / 2;
    let sample = |x: u32, y: u32| -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };

    let left_px = sample(cx - 4, mid_y);
    let right_px = sample(cx + 4, mid_y);
    assert_eq!(left_px[3], 255, "left torso should be opaque");
    assert_eq!(right_px[3], 255, "right torso should be opaque");

    // 无论朝向是左红右蓝还是镜像左蓝右红，一侧必定强烈偏红、另一侧强烈偏蓝，绝不抹成灰紫
    let left_is_red = left_px[0] as i32 > left_px[2] as i32 + 70;
    let right_is_blue = right_px[2] as i32 > right_px[0] as i32 + 70;
    let left_is_blue = left_px[2] as i32 > left_px[0] as i32 + 70;
    let right_is_red = right_px[0] as i32 > right_px[2] as i32 + 70;
    assert!(
        (left_is_red && right_is_blue) || (left_is_blue && right_is_red),
        "Albedo demodulation denoiser must keep sharp dual-color separation: left={left_px:?}, right={right_px:?}"
    );
}

#[test]
fn test_multiview_quad_and_six_view_path_traced() {
    let base_mesh = load_steve_mesh();
    let skin = make_checker_skin_64x64();
    let tex = TextureView::new(&skin, 64, 64).unwrap();

    let opts = PathTraceOptions {
        width: 160,
        height: 240,
        view_mode: RenderViewMode::SixView,
        sky_mode: SkyEnvironmentKind::StudioSoftbox,
        show_clouds: false,
        show_ground: false,
        transparent_background: true,
        samples: 4,
        ..Default::default()
    };
    let (w, h, rgba) = render_path_traced_bake(&base_mesh, Some(tex), None, None, &opts).unwrap();
    assert_eq!((w, h), (160, 240));
    for row in 0..3u32 {
        for col in 0..2u32 {
            let mut opaque = 0usize;
            for y in (row * 80)..((row + 1) * 80) {
                for x in (col * 80)..((col + 1) * 80) {
                    if rgba[((y * w + x) * 4 + 3) as usize] > 0 {
                        opaque += 1;
                    }
                }
            }
            assert!(
                opaque > 60,
                "SixView path-traced cell ({col},{row}) should paint model, got {opaque}"
            );
        }
    }
}

#[test]
#[ignore]
fn bench_pathtracer_release_timing() {
    let base_mesh = load_steve_mesh();
    let skin = make_checker_skin_64x64();
    let tex = TextureView::new(&skin, 64, 64).unwrap();
    let cloud_tex = CloudNoiseTexture::from_png_file(assets_dir().join("clouds.png")).ok();

    for (w, h) in [(640u32, 360u32), (1280u32, 720u32)] {
        let opts = PathTraceOptions::preset_sunrise_water(w, h);
        let t_init = Instant::now();
        let mut sess =
            ProgressiveBakeSession::new(&base_mesh, Some(tex), None, cloud_tex.as_ref(), &opts)
                .unwrap();
        let init_ms = t_init.elapsed().as_secs_f64() * 1000.0;

        let t_1spp = Instant::now();
        sess.render_samples(1, None);
        let _ = sess.resolve_rgba();
        let spp1_ms = t_1spp.elapsed().as_secs_f64() * 1000.0;

        let t_32 = Instant::now();
        sess.render_samples(31, None);
        let _ = sess.resolve_rgba();
        let total_32_ms = spp1_ms + t_32.elapsed().as_secs_f64() * 1000.0;

        println!(
            "[BENCH {w}x{h}] init(env+bvh)={init_ms:.1}ms | 1spp+resolve={spp1_ms:.1}ms | 32spp+resolve={total_32_ms:.1}ms"
        );
    }
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn gpu_loss_replays_completed_batches_before_cpu_continues() {
    use crate::gpu_pathtracer::GpuPathTracerContext;
    let mut gpu = GpuPathTracerContext::new();
    if gpu.is_none() {
        assert!(!cfg!(target_os = "macos"));
        return;
    }
    let mesh = load_steve_mesh();
    let opts = PathTraceOptions::preset_sunrise_water(65, 47);
    let session = || ProgressiveBakeSession::new(&mesh, None, None, None, &opts).unwrap();
    let mut fallback = session();
    let mut reference = session();
    assert!(fallback.render_samples_with_gpu(&mut gpu, 2, None));
    assert!(fallback.render_samples_with_gpu(&mut None, 2, None));
    assert_eq!(fallback.accumulated_samples(), 4);
    assert!(reference.render_samples(4, None));
    assert_eq!(fallback.resolve_rgba(), reference.resolve_rgba());
    // A later device must not replace already accumulated CPU samples.
    assert!(fallback.render_samples_with_gpu(&mut gpu, 1, None));
    assert!(reference.render_samples(1, None));
    assert_eq!(fallback.resolve_rgba(), reference.resolve_rgba());
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn gpu_sessions_can_share_a_worker_without_sharing_samples() {
    use crate::gpu_pathtracer::GpuPathTracerContext;
    let mut gpu = GpuPathTracerContext::new();
    if gpu.is_none() {
        return;
    }
    let mesh = load_steve_mesh();
    let mut opts = PathTraceOptions::preset_sunrise_water(65, 47);
    let session =
        |opt: &PathTraceOptions| ProgressiveBakeSession::new(&mesh, None, None, None, opt).unwrap();
    let mut first = session(&opts);
    let mut uninterrupted = session(&opts);
    opts.yaw += 0.7;
    let mut other = session(&opts);
    assert!(first.render_samples_with_gpu(&mut gpu, 1, None));
    assert!(other.render_samples_with_gpu(&mut gpu, 1, None));
    assert!(first.render_samples_with_gpu(&mut gpu, 1, None));
    assert!(uninterrupted.render_samples_with_gpu(&mut gpu, 2, None));
    assert_eq!(first.resolve_rgba(), uninterrupted.resolve_rgba());
}
