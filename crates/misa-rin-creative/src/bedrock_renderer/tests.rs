use super::rasterizer::composite_opaque_background;
use super::*;
use crate::bedrock_model::{
    BedrockAnimationLibrary, BedrockGeometryModel, build_bedrock_model_mesh,
};
use std::path::PathBuf;

fn assets_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn make_checker_skin_64x64() -> Vec<u8> {
    let mut rgba = vec![0u8; 64 * 64 * 4];
    for y in 0..64 {
        for x in 0..64 {
            let idx = (y * 64 + x) * 4;
            let check = ((x / 4) + (y / 4)) % 2 == 0;
            rgba[idx] = if check { 220 } else { 70 };
            rgba[idx + 1] = if check { 160 } else { 130 };
            rgba[idx + 2] = if check { 120 } else { 210 };
            rgba[idx + 3] = 255;
        }
    }
    rgba
}

#[test]
fn test_realtime_zbuffer_single_and_quad_render() {
    let steve =
        BedrockGeometryModel::from_file(assets_dir().join("bedrock_models/armor_steve.json"), None)
            .unwrap();
    let base_mesh = build_bedrock_model_mesh(steve);
    let skin = make_checker_skin_64x64();
    let tex = TextureView::new(&skin, 64, 64).unwrap();

    let single = BedrockRenderer::render_realtime(
        &base_mesh,
        Some(tex),
        None,
        &RealtimeRenderOptions {
            width: 160,
            height: 160,
            yaw: 0.45,
            pitch: 0.15,
            zoom: 1.1,
            view_mode: RenderViewMode::Single,
            ..Default::default()
        },
    )
    .unwrap();
    let painted_single = single.rgba.chunks_exact(4).filter(|px| px[3] > 0).count();
    assert!(
        painted_single > 800,
        "single view should paint model pixels, got {painted_single}"
    );

    let quad = BedrockRenderer::render_realtime(
        &base_mesh,
        Some(tex),
        None,
        &RealtimeRenderOptions {
            width: 200,
            height: 200,
            view_mode: RenderViewMode::Quad,
            ..Default::default()
        },
    )
    .unwrap();
    let painted_quad = quad.rgba.chunks_exact(4).filter(|px| px[3] > 0).count();
    assert!(painted_quad > 1000);
}

#[test]
fn test_cycles_bake_with_volumetric_clouds_shadows_and_png_export() {
    let dir = assets_dir();
    let steve =
        BedrockGeometryModel::from_file(dir.join("bedrock_models/armor_steve.json"), None).unwrap();
    let base_mesh = build_bedrock_model_mesh(steve);
    let anim_lib =
        BedrockAnimationLibrary::from_file(dir.join("bedrock_models/dfsteve_armor.animation.json"))
            .unwrap();
    let anim = anim_lib
        .animations
        .get("animation.armor.shoot")
        .expect("missing animation.armor.shoot");

    let skin = make_checker_skin_64x64();
    let tex = TextureView::new(&skin, 64, 64).unwrap();
    let cloud_tex = CloudNoiseTexture::from_png_file(dir.join("clouds.png")).ok();
    assert!(cloud_tex.is_some(), "assets/clouds.png should load cleanly");

    let baked = BedrockRenderer::bake_render(
        &base_mesh,
        Some(tex),
        Some((anim, 0.5)),
        cloud_tex.as_ref(),
        &BakeRenderOptions {
            resolution: BakeResolutionPreset::Custom {
                width: 256,
                height: 144,
            },
            preset: BakeRendererPreset::Cycles,
            view_mode: RenderViewMode::Single,
            yaw: 0.55,
            pitch: -0.18,
            zoom: 1.0,
            time_hours: 15.5,
            brightness: 1.05,
            contrast: 1.1,
            show_sky: true,
            show_ground: true,
            transparent_background: false,
            is_dark_theme: false,
            seed: 1337,
        },
    )
    .unwrap();

    assert_eq!(baked.width, 256);
    assert_eq!(baked.height, 144);
    assert_eq!(baked.rgba.len(), 256 * 144 * 4);
    // 所有像素不透明且具有丰富的色彩变化（天空 + 体积云 + 模型 + 地面阴影）
    assert!(baked.rgba.chunks_exact(4).all(|px| px[3] == 255));
    let unique_luma: std::collections::HashSet<u8> = baked
        .rgba
        .chunks_exact(4)
        .map(|px| ((px[0] as u16 + px[1] as u16 + px[2] as u16) / 3) as u8)
        .collect();
    assert!(
        unique_luma.len() > 30,
        "baked cycles image should have rich tonal variation, got {} levels",
        unique_luma.len()
    );

    let png_bytes = baked.encode_png().unwrap();
    assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(png_bytes.len() > 1024);

    // 验证透明背景 + 夜间烘焙 + 8192px 校验
    let night_transparent = BedrockRenderer::bake_render(
        &base_mesh,
        Some(tex),
        None,
        None,
        &BakeRenderOptions {
            resolution: BakeResolutionPreset::Custom {
                width: 128,
                height: 128,
            },
            preset: BakeRendererPreset::Cinematic,
            time_hours: 23.0,
            transparent_background: true,
            ..Default::default()
        },
    )
    .unwrap();
    let has_transparent = night_transparent.rgba.chunks_exact(4).any(|p| p[3] == 0);
    let has_opaque = night_transparent.rgba.chunks_exact(4).any(|p| p[3] == 255);
    assert!(has_transparent && has_opaque);

    // 校验像素保护上限：单边最大 8192px，总像素上限 16_000_000
    assert!(
        BakeResolutionPreset::Custom {
            width: 8192,
            height: 1953,
        }
        .dimensions()
        .is_ok()
    );
    assert!(
        BakeResolutionPreset::Custom {
            width: 4000,
            height: 4000,
        }
        .dimensions()
        .is_ok()
    );
    assert!(matches!(
        BakeResolutionPreset::Custom {
            width: 8192,
            height: 8192,
        }
        .dimensions(),
        Err(BedrockRenderError::TooManyPixels { .. })
    ));
    assert!(matches!(
        BakeResolutionPreset::Custom {
            width: 8193,
            height: 100,
        }
        .dimensions(),
        Err(BedrockRenderError::InvalidResolution { .. })
    ));
}

#[test]
fn test_straight_alpha_compositing_no_white_halo() {
    // 1) 纯色背景覆叠：直通半透明前景 [200, 100, 50, 128] 叠在 [40, 80, 160, 255] 上
    // 若误用预乘公式会出现 fg + bg * (1 - a) = 200 + 20 = 220（泛白亮边）；
    // 正确直通公式为 (fg * 128 + bg * 127 + 127) / 255 = [120, 90, 105, 255]。
    let mut buf = vec![
        200u8, 100, 50, 128, 0, 0, 0, 128, 0, 0, 0, 0, 10, 20, 30, 255,
    ];
    composite_opaque_background(&mut buf, Rgba8::from_rgb(40, 80, 160));
    assert_eq!(&buf[0..4], &[120, 90, 105, 255]);
    // 黑色半透明阴影 [0, 0, 0, 128] 叠在 [40, 80, 160] 上 -> 约一半亮度 [20, 40, 80]
    assert_eq!(&buf[4..8], &[20, 40, 80, 255]);
    // 全透明像素 -> 纯背景色
    assert_eq!(&buf[8..12], &[40, 80, 160, 255]);
    // 全不透明像素 -> 保持前景
    assert_eq!(&buf[12..16], &[10, 20, 30, 255]);

    // 2) 体积云天空盒覆叠：先渲染纯天空盒作参考，再将 [220, 180, 140, 128] 与天空盒合成
    let cloud_params = VolumetricCloudParams {
        width: 4,
        height: 4,
        time_hours: 12.0,
        seed: 42.0,
        camera_yaw: 0.0,
        camera_pitch: 0.0,
        camera_zoom: 1.0,
        sun_dir: Vec3::new(0.0, 1.0, 0.0),
        sun_color: Vec3::ONE,
        zenith_color: Vec3::new(0.2, 0.5, 0.9),
        horizon_color: Vec3::new(0.7, 0.85, 1.0),
        cloud_color: Vec3::ONE,
        cloud_height: 60.0,
        tile_world_size: 260.0,
        block_texel_size: 24.0,
        cloud_opacity: 0.5,
        shadow_strength: 0.3,
    };
    let sky_only = render_volumetric_skybox_parallel(&cloud_params, None);
    let fg = [220u8, 180, 140, 128];
    let mut composed = vec![0u8; 4 * 4 * 4];
    for px in composed.chunks_exact_mut(4) {
        px.copy_from_slice(&fg);
    }
    composite_volumetric_skybox_parallel(&mut composed, &cloud_params, None);
    for i in 0..(4 * 4) {
        let off = i * 4;
        for c in 0..3 {
            let expected =
                ((fg[c] as u32 * 128 + sky_only.rgba[off + c] as u32 * 127 + 127) / 255) as u8;
            assert_eq!(
                composed[off + c],
                expected,
                "skybox pixel {i} channel {c} should use straight-alpha over"
            );
        }
        assert_eq!(composed[off + 3], 255);
    }
}

#[test]
fn test_bake_six_view_and_transparent_ground_shadow_into_alpha() {
    let dir = assets_dir();
    let steve =
        BedrockGeometryModel::from_file(dir.join("bedrock_models/armor_steve.json"), None).unwrap();
    let base_mesh = build_bedrock_model_mesh(steve);
    let skin = make_checker_skin_64x64();
    let tex = TextureView::new(&skin, 64, 64).unwrap();

    // 1) 六视图 2x3 烘焙（直接返回 RGBA8）
    let (w, h, six_rgba) = BedrockRenderer::bake_render_rgba(
        &base_mesh,
        Some(tex),
        None,
        None,
        &BakeRenderOptions {
            resolution: BakeResolutionPreset::Custom {
                width: 240,
                height: 360,
            },
            preset: BakeRendererPreset::Normal,
            view_mode: RenderViewMode::SixView,
            show_sky: false,
            show_ground: false,
            transparent_background: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!((w, h), (240, 360));
    assert_eq!(six_rgba.len(), 240 * 360 * 4);
    // 验证 2x3 的全部 6 个子格都有渲染像素
    for row in 0..3u32 {
        for col in 0..2u32 {
            let mut opaque_in_cell = 0usize;
            for y in (row * 120)..((row + 1) * 120) {
                for x in (col * 120)..((col + 1) * 120) {
                    if six_rgba[((y * w + x) * 4 + 3) as usize] > 0 {
                        opaque_in_cell += 1;
                    }
                }
            }
            assert!(
                opaque_in_cell > 100,
                "SixView bake cell ({col}, {row}) should contain model pixels, got {opaque_in_cell}"
            );
        }
    }

    // 2) 透明背景 + 烘焙光照：地面投影应写入 Alpha 通道（黑色半透明像素 [0,0,0,a] 且 0 < a < 255）
    let (_, _, trans_rgba) = BedrockRenderer::bake_render_rgba(
        &base_mesh,
        Some(tex),
        None,
        None,
        &BakeRenderOptions {
            resolution: BakeResolutionPreset::Custom {
                width: 192,
                height: 192,
            },
            preset: BakeRendererPreset::Cycles,
            view_mode: RenderViewMode::Single,
            yaw: 0.45,
            pitch: -0.35,
            zoom: 0.9,
            time_hours: 10.5,
            show_sky: false,
            show_ground: true,
            transparent_background: true,
            ..Default::default()
        },
    )
    .unwrap();
    let shadow_alpha_pixels = trans_rgba
        .chunks_exact(4)
        .filter(|px| px[0] == 0 && px[1] == 0 && px[2] == 0 && px[3] > 0 && px[3] < 255)
        .count();
    assert!(
        shadow_alpha_pixels > 20,
        "transparent bake should write ground shadow into alpha channel, got {shadow_alpha_pixels}"
    );
}

#[test]
fn test_transparent_64x64_skin_outer_layer_alpha_zero_and_uv_v_orientation() {
    let steve =
        BedrockGeometryModel::from_file(assets_dir().join("bedrock_models/armor_steve.json"), None)
            .unwrap();
    let base_mesh = build_bedrock_model_mesh(steve);

    // 透明底 64x64 皮肤画布：所有外层区域（hat [32..64, 0..16]、jacket [16..40, 32..48]、
    // sleeves/pants）均保持 Alpha=0，仅在内层头/脸与内层躯干填色。
    let mut skin = vec![0u8; 64 * 64 * 4];
    let mut fill_rect = |x0: usize, y0: usize, w: usize, h: usize, rgba: [u8; 4]| {
        for y in y0..(y0 + h) {
            for x in x0..(x0 + w) {
                let i = (y * 64 + x) * 4;
                skin[i..i + 4].copy_from_slice(&rgba);
            }
        }
    };
    // 内层脸部 North 面 UV: x=[8..16), y=[8..16)
    // 上半脸填暖红肤色（额头），下半脸填偏黄肤色（下巴），同时验证 V 轴未上下翻转
    fill_rect(8, 8, 8, 4, [235, 130, 110, 255]);
    fill_rect(8, 12, 8, 4, [230, 195, 120, 255]);
    // 内层躯干 North 面 UV: x=[20..28), y=[20..32) 填蓝衣色
    fill_rect(20, 20, 8, 12, [40, 145, 225, 255]);

    let tex = TextureView::new(&skin, 64, 64).unwrap();
    let frame = BedrockRenderer::render_realtime(
        &base_mesh,
        Some(tex),
        None,
        &RealtimeRenderOptions {
            width: 200,
            height: 200,
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.0,
            view_mode: RenderViewMode::Single,
            background: Rgba8::TRANSPARENT,
            ..Default::default()
        },
    )
    .unwrap();

    let sample = |x: u32, y: u32| -> [u8; 4] {
        let i = ((y * frame.width + x) * 4) as usize;
        [
            frame.rgba[i],
            frame.rgba[i + 1],
            frame.rgba[i + 2],
            frame.rgba[i + 3],
        ]
    };

    // 找出中心竖线 x=100 上全部不透明像素的垂直范围
    let col_x = frame.width / 2;
    let opaque_ys: Vec<u32> = (0..frame.height)
        .filter(|&y| sample(col_x, y)[3] == 255)
        .collect();
    assert!(
        opaque_ys.len() > 60,
        "transparent-outer Steve should paint inner face & torso, got {} pixels on center column",
        opaque_ys.len()
    );
    let y_top = *opaque_ys.first().unwrap();
    let y_bot = *opaque_ys.last().unwrap();
    let span = y_bot - y_top;

    // 额头（靠近头顶 ~10% 高度处）与下巴（~30% 高度处）应透出内层肤色且非纯白
    let forehead = sample(col_x, y_top + span / 10);
    let chin = sample(col_x, y_top + (span * 3) / 10);
    // 躯干中心（~68% 高度处）应透出内层蓝衣色
    let torso = sample(col_x, y_top + (span * 68) / 100);

    assert_eq!(forehead[3], 255, "forehead should be opaque");
    assert!(
        forehead[0] > forehead[2] + 35 && forehead[0] > 120,
        "forehead should render warm skin tone (not white/blank), got {forehead:?}"
    );
    assert_eq!(chin[3], 255, "chin should be opaque");
    assert!(
        chin[1] > forehead[1] + 20,
        "V axis should not be flipped: chin ({chin:?}) should be greener/yellower than forehead ({forehead:?})"
    );
    assert_eq!(torso[3], 255, "torso should be opaque");
    assert!(
        torso[2] > torso[0] + 50 && torso[2] > 120,
        "torso should render blue shirt (not white/blank), got {torso:?}"
    );
}

#[test]
fn test_animated_jump_pose_cube_corners_and_six_view_margins() {
    let dir = assets_dir();
    let steve =
        BedrockGeometryModel::from_file(dir.join("bedrock_models/armor_steve.json"), None).unwrap();
    let steve_mesh = build_bedrock_model_mesh(steve);
    let anim_lib =
        BedrockAnimationLibrary::from_file(dir.join("bedrock_models/dfsteve_armor.animation.json"))
            .unwrap();
    let skin = make_checker_skin_64x64();
    let tex = TextureView::new(&skin, 64, 64).unwrap();

    // 1) 芳文跳（houbunjump_pose）与睡觉（sleep_pose）居中且不裁头、不裁脚
    for pose_id in [
        "animation.dfsteve_armor.houbunjump_pose",
        "animation.dfsteve_armor.sleep_pose",
    ] {
        let anim = anim_lib.animations.get(pose_id).expect("missing pose");
        let frame = BedrockRenderer::render_realtime(
            &steve_mesh,
            Some(tex),
            Some((anim, 0.0)),
            &RealtimeRenderOptions {
                width: 240,
                height: 240,
                yaw: 0.25,
                pitch: -0.1,
                zoom: 1.0,
                view_mode: RenderViewMode::Single,
                background: Rgba8::TRANSPARENT,
                ..Default::default()
            },
        )
        .unwrap();
        let top_hits = (0..frame.width)
            .filter(|&x| frame.rgba[(x as usize) * 4 + 3] > 0)
            .count();
        let bot_y = (frame.height - 1) as usize;
        let bot_hits = (0..frame.width)
            .filter(|&x| frame.rgba[(bot_y * frame.width as usize + x as usize) * 4 + 3] > 0)
            .count();
        assert_eq!(top_hits, 0, "{pose_id} should not clip at top border");
        assert_eq!(bot_hits, 0, "{pose_id} should not clip at bottom border");
    }

    // 2) cube.json 在典型与极端斜视角下四角完整落在视口内
    let cube = BedrockGeometryModel::from_file(dir.join("bedrock_models/cube.json"), None).unwrap();
    let cube_mesh = build_bedrock_model_mesh(cube);
    for (yaw_deg, pitch_deg) in [(35.0f64, -25.0f64), (45.0, -35.26), (-45.0, 35.26)] {
        let frame = BedrockRenderer::render_realtime(
            &cube_mesh,
            Some(tex),
            None,
            &RealtimeRenderOptions {
                width: 220,
                height: 220,
                yaw: yaw_deg.to_radians(),
                pitch: pitch_deg.to_radians(),
                zoom: 1.0,
                view_mode: RenderViewMode::Single,
                background: Rgba8::TRANSPARENT,
                ..Default::default()
            },
        )
        .unwrap();
        let w = frame.width as usize;
        let h = frame.height as usize;
        let edge_hits = (0..w)
            .filter(|&x| frame.rgba[x * 4 + 3] > 0 || frame.rgba[((h - 1) * w + x) * 4 + 3] > 0)
            .count()
            + (0..h)
                .filter(|&y| {
                    frame.rgba[(y * w) * 4 + 3] > 0 || frame.rgba[(y * w + (w - 1)) * 4 + 3] > 0
                })
                .count();
        assert_eq!(
            edge_hits, 0,
            "cube at ({yaw_deg}, {pitch_deg}) should stay strictly inside viewport borders"
        );
    }

    // 3) 六视图 2x3 每个子格顶部与底部均有清晰留白（至少 6% 高度）
    let six = BedrockRenderer::render_realtime(
        &steve_mesh,
        Some(tex),
        None,
        &RealtimeRenderOptions {
            width: 240,
            height: 360,
            zoom: 1.0,
            view_mode: RenderViewMode::SixView,
            background: Rgba8::TRANSPARENT,
            grid_line_color: Rgba8::TRANSPARENT,
            ..Default::default()
        },
    )
    .unwrap();
    let cell_w = 120usize;
    let cell_h = 120usize;
    let min_margin = 8usize;
    for row in 0..3usize {
        for col in 0..2usize {
            let mut min_y = cell_h;
            let mut max_y = 0usize;
            for ly in 0..cell_h {
                for lx in 0..cell_w {
                    let gx = col * cell_w + lx;
                    let gy = row * cell_h + ly;
                    if six.rgba[(gy * six.width as usize + gx) * 4 + 3] > 0 {
                        min_y = min_y.min(ly);
                        max_y = max_y.max(ly);
                    }
                }
            }
            assert!(
                min_y >= min_margin && max_y + min_margin < cell_h,
                "SixView cell ({col},{row}) margins too tight: min_y={min_y}, max_y={max_y} in {cell_h}px"
            );
        }
    }
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn wgpu_preview_bedrock_matches_cpu_including_cutouts_and_ground() {
    use crate::gpu_viewport::{CPU_ONLY, DRAW_COUNT};
    if crate::gpu_viewport::device(3).is_none() {
        return;
    }
    let mesh = build_bedrock_model_mesh(
        BedrockGeometryModel::from_file(assets_dir().join("bedrock_models/armor_steve.json"), None)
            .unwrap(),
    );
    let mut skin = make_checker_skin_64x64();
    for p in skin.chunks_exact_mut(4).step_by(7) {
        p[3] = 0;
    }
    let tex = TextureView::new(&skin, 64, 64).unwrap();
    for ground in [true, false] {
        let opts = RealtimeRenderOptions {
            width: 511,
            height: 393,
            yaw: 0.43,
            pitch: 0.24,
            show_ground: ground,
            ..Default::default()
        };
        let run = || {
            BedrockRenderer::render_realtime(&mesh, Some(tex), None, &opts)
                .unwrap()
                .rgba
        };
        let before = DRAW_COUNT.get();
        CPU_ONLY.set(true);
        let cpu = run();
        CPU_ONLY.set(false);
        assert_eq!(before, DRAW_COUNT.get());
        let gpu = run();
        assert_eq!(DRAW_COUNT.get(), before + 1);
        let delta = cpu
            .chunks_exact(4)
            .zip(gpu.chunks_exact(4))
            .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 1))
            .count();
        eprintln!("MC ground {ground}: {delta} differing pixels");
        assert!(delta * 1000 < cpu.len() / 4);
    }
}
