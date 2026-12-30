//! End-to-end tests for the split Spray (Solid / Halftone Screentone) and Scatter
//! (Circle / Botanical Leaf) tools, their texture pickers, parameters, undo, and visual output.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_MOUSE, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
    native_bridge::{misarin_bridge_pointer_event, misarin_bridge_spray_tick},
};
use misa_rin_engine::api::spray_scatter::{
    ScatterTextureKind, SprayHalftoneParams, SprayTextureKind, leaf_variant_mask,
    render_scatter_texture_preview_rgba, render_spray_texture_preview_rgba,
};
use misa_rin_formats::export::encode_png_rgba;
use misa_rin_protocol::misarin::{
    CanvasCommands, CanvasTool, Engine, ScatterTexture, SprayMode, SprayTexture, StrokeSliderRange,
    WorkspaceCommands,
};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn make_engine(tag: &str, w: i64, h: i64) -> (MisaRinEngine, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "misarin2_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(w, h).unwrap();
    engine.add_layer().unwrap();
    (engine, dir)
}

fn layer_pixels(engine: &MisaRinEngine) -> Vec<u32> {
    let lid = engine.state().selected_layer_id.clone();
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    guard
        .active_doc()
        .layers
        .iter()
        .find(|l| l.id == lid)
        .unwrap()
        .pixels
        .as_ref()
        .clone()
}

fn drag_line(x0: f64, y0: f64, x1: f64, y1: f64, steps: usize, t0: f64) {
    let _ = misarin_bridge_pointer_event(POINTER_DOWN, x0, y0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, t0);
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let x = x0 + (x1 - x0) * t;
        let y = y0 + (y1 - y0) * t;
        let _ = misarin_bridge_pointer_event(
            POINTER_MOVE,
            x,
            y,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            t0 + i as f64 * 12.0,
        );
    }
    let _ = misarin_bridge_pointer_event(
        POINTER_UP,
        x1,
        y1,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        t0 + (steps as f64 + 1.0) * 12.0,
    );
}

fn argb_over_white_rgba(pixels: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for &px in pixels {
        let a = ((px >> 24) & 0xff) as u32;
        let r = ((px >> 16) & 0xff) as u32;
        let g = ((px >> 8) & 0xff) as u32;
        let b = (px & 0xff) as u32;
        let inv = 255 - a;
        out.push(((r * a + 255 * inv + 127) / 255) as u8);
        out.push(((g * a + 255 * inv + 127) / 255) as u8);
        out.push(((b * a + 255 * inv + 127) / 255) as u8);
        out.push(255);
    }
    out
}

#[test]
fn spray_screentone_halftone_gradient_and_erase_and_undo() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("spray-tone", 256, 256);

    engine.select_tool(CanvasTool::Spray).unwrap();
    engine.set_primary_color_hex("#111111".into()).unwrap();
    engine
        .set_spray_params(140.0, StrokeSliderRange::Medium, SprayMode::Smudge)
        .unwrap();
    engine.set_spray_texture(SprayTexture::Screentone).unwrap();
    engine.set_spray_screentone_spacing(12.0).unwrap();
    engine.set_spray_screentone_angle(45.0).unwrap();
    engine.set_spray_screentone_softness_pos(0.0).unwrap();
    engine.set_spray_flow_pos(85.0).unwrap();
    engine.set_spray_hardness_pos(0.0).unwrap();

    assert_eq!(engine.state().tools.spray_texture, SprayTexture::Screentone);
    assert_eq!(engine.state().tools.spray_screentone_spacing, 12.0);
    assert_eq!(engine.state().tools.spray_screentone_angle, 45);

    let empty = layer_pixels(&engine);
    drag_line(64.0, 128.0, 192.0, 128.0, 18, 100.0);
    let painted = layer_pixels(&engine);

    let region_alpha = |pxs: &[u32], x0: usize, y0: usize, x1: usize, y1: usize| -> (u64, usize) {
        let mut sum = 0u64;
        let mut crisp_opaque = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let a = pxs[y * 256 + x] >> 24;
                sum += u64::from(a);
                if a >= 240 {
                    crisp_opaque += 1;
                }
            }
        }
        (sum, crisp_opaque)
    };
    let (center_sum, center_opaque) = region_alpha(&painted, 96, 112, 160, 144);
    let (edge_sum, edge_opaque) = region_alpha(&painted, 96, 72, 160, 96);
    assert!(
        center_sum > edge_sum * 2 && edge_sum > 0,
        "halftone airbrush should have larger/denser dots near stroke center ({center_sum}) than edge ({edge_sum})"
    );
    assert!(
        center_opaque > 0 && edge_opaque < center_opaque,
        "halftone dots should be crisp opaque circles rather than blurry uniform mist: center_opaque={center_opaque}, edge_opaque={edge_opaque}"
    );
    // Gaps between halftone dots must still exist around the mid-edge region.
    let mid_pixels = (160 - 96) * (96 - 72);
    assert!(
        edge_opaque < mid_pixels / 2,
        "halftone edge region must preserve white gaps between dots"
    );

    // Undo restores clean blank layer.
    engine.undo().unwrap();
    assert_eq!(layer_pixels(&engine), empty);

    // Redo then test screentone eraser (削网).
    engine.redo().unwrap();
    let before_erase = layer_pixels(&engine);
    engine.set_global_eraser_mode(true).unwrap();
    drag_line(110.0, 128.0, 150.0, 128.0, 8, 500.0);
    let after_erase = layer_pixels(&engine);
    let (sum_before, _) = region_alpha(&before_erase, 96, 112, 160, 144);
    let (sum_after, _) = region_alpha(&after_erase, 96, 112, 160, 144);
    assert!(
        sum_after < sum_before,
        "screentone eraser should scrape dots out ({sum_before} -> {sum_after})"
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn scatter_leaf_and_circle_with_color_jitter_and_undo() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("scatter-leaf", 256, 256);

    assert_eq!(engine.state().keymap.tool_scatter, "shift+a");
    engine.select_tool(CanvasTool::Scatter).unwrap();
    assert_eq!(engine.state().tools.active_tool, CanvasTool::Scatter);

    engine.set_primary_color_hex("#3a9d44".into()).unwrap();
    engine
        .set_scatter_params(140.0, StrokeSliderRange::Medium)
        .unwrap();
    engine.set_scatter_texture(ScatterTexture::Leaf).unwrap();
    engine.set_scatter_particle_size(26.0).unwrap();
    engine.set_scatter_density_pos(65.0).unwrap();
    engine.set_scatter_size_jitter_pos(65.0).unwrap();
    engine.set_scatter_rotation_jitter_pos(100.0).unwrap();
    engine.set_scatter_hue_jitter_pos(22.0).unwrap();
    engine.set_scatter_lightness_jitter_pos(35.0).unwrap();
    engine.set_scatter_aspect_ratio_pos(100.0).unwrap();

    let empty = layer_pixels(&engine);
    drag_line(60.0, 128.0, 196.0, 128.0, 14, 100.0);
    let foliage = layer_pixels(&engine);

    let mut distinct_rgb: HashSet<u32> = HashSet::new();
    let mut painted_px = 0usize;
    for &px in &foliage {
        if (px >> 24) >= 180 {
            painted_px += 1;
            distinct_rgb.insert(px & 0x00ff_ffff);
        }
    }
    assert!(
        painted_px > 500,
        "leaf scatter should paint substantial foliage coverage: {painted_px}"
    );
    assert!(
        distinct_rgb.len() >= 6,
        "hue + lightness jitter should yield multi-tone foliage colors, got {} distinct RGBs",
        distinct_rgb.len()
    );

    engine.undo().unwrap();
    assert_eq!(layer_pixels(&engine), empty);

    // Circle noise scatter + stationary tick
    engine.set_scatter_texture(ScatterTexture::Circle).unwrap();
    engine.set_scatter_particle_size(5.0).unwrap();
    engine.set_scatter_hue_jitter_pos(90.0).unwrap();
    let _ = misarin_bridge_pointer_event(
        POINTER_DOWN,
        128.0,
        128.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        400.0,
    );
    let mut drew_tick = false;
    for i in 1..=6 {
        drew_tick |= misarin_bridge_spray_tick(400.0 + i as f64 * 40.0) != 0;
    }
    let _ = misarin_bridge_pointer_event(
        POINTER_UP,
        128.0,
        128.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        700.0,
    );
    assert!(
        drew_tick,
        "scatter should emit continuously during stationary hold"
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn visual_showcase_optional_dump() {
    let Ok(out_dir) = std::env::var("MISARIN_DUMP_SPRAY_SCATTER_DIR") else {
        return;
    };
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let out_dir = PathBuf::from(out_dir);
    fs::create_dir_all(&out_dir).unwrap();

    // 1. Leaf stamp variants (3x 256x256) + 4 template previews on dark UI background.
    {
        let w = 820usize;
        let h = 420usize;
        let mut rgba = vec![0u8; w * h * 4];
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[34, 35, 38, 255]);
        }
        // Draw 3 botanical leaf variants in green at top row.
        for v in 0..3usize {
            let mask = leaf_variant_mask(v as u8);
            let ox = 20 + v * 266;
            let oy = 18;
            for y in 0..256 {
                for x in 0..256 {
                    let a = mask[y * 256 + x];
                    if a > 0 {
                        let off = ((oy + y) * w + (ox + x)) * 4;
                        let af = f32::from(a) / 255.0;
                        let bg = [34.0f32, 35.0, 38.0];
                        let fg = [92.0f32, 196.0, 108.0];
                        rgba[off] = (fg[0] * af + bg[0] * (1.0 - af)).round() as u8;
                        rgba[off + 1] = (fg[1] * af + bg[1] * (1.0 - af)).round() as u8;
                        rgba[off + 2] = (fg[2] * af + bg[2] * (1.0 - af)).round() as u8;
                        rgba[off + 3] = 255;
                    }
                }
            }
        }
        // Draw 4 texture picker previews along bottom row (2x scaled for clarity).
        let previews = [
            render_spray_texture_preview_rgba(
                SprayTextureKind::Solid,
                SprayHalftoneParams::default(),
                160,
                44,
            ),
            render_spray_texture_preview_rgba(
                SprayTextureKind::Screentone,
                SprayHalftoneParams::default(),
                160,
                44,
            ),
            render_scatter_texture_preview_rgba(ScatterTextureKind::Circle, 1.0, 0.0, 100, 160, 44),
            render_scatter_texture_preview_rgba(ScatterTextureKind::Leaf, 1.0, 0.0, 100, 160, 44),
        ];
        for (i, prev) in previews.iter().enumerate() {
            let ox = 24 + i * 195;
            let oy = 310;
            for y in 0..44 {
                for x in 0..160 {
                    let a = prev[(y * 160 + x) * 4 + 3];
                    let af = f32::from(a) / 255.0;
                    let off = ((oy + y) * w + (ox + x)) * 4;
                    rgba[off] = (232.0 * af + 46.0 * (1.0 - af)).round() as u8;
                    rgba[off + 1] = (232.0 * af + 47.0 * (1.0 - af)).round() as u8;
                    rgba[off + 2] = (232.0 * af + 50.0 * (1.0 - af)).round() as u8;
                    rgba[off + 3] = 255;
                }
            }
        }
        let png = encode_png_rgba(&rgba, w as u32, h as u32).unwrap();
        fs::write(out_dir.join("01_leaf_stamps_and_previews.png"), png).unwrap();
    }

    // 2. Spray Solid vs Screentone strokes showcase.
    {
        let (mut engine, dir) = make_engine("dump-spray", 720, 480);
        engine.select_tool(CanvasTool::Spray).unwrap();
        engine.set_primary_color_hex("#1a1c22".into()).unwrap();
        engine
            .set_spray_params(130.0, StrokeSliderRange::Medium, SprayMode::Smudge)
            .unwrap();
        // Top: Solid airbrush
        engine.set_spray_texture(SprayTexture::Solid).unwrap();
        engine.set_spray_flow_pos(60.0).unwrap();
        drag_line(90.0, 95.0, 630.0, 95.0, 28, 100.0);

        // Middle: Screentone 12px 45deg crisp manga dots
        engine.set_spray_texture(SprayTexture::Screentone).unwrap();
        engine.set_spray_flow_pos(85.0).unwrap();
        engine.set_spray_screentone_spacing(12.0).unwrap();
        engine.set_spray_screentone_angle(45.0).unwrap();
        engine.set_spray_screentone_softness_pos(0.0).unwrap();
        drag_line(90.0, 235.0, 630.0, 235.0, 28, 600.0);

        // Bottom: Screentone 18px 15deg with slight softness & heavier right half buildup
        engine.set_primary_color_hex("#2d4a8a".into()).unwrap();
        engine.set_spray_screentone_spacing(16.0).unwrap();
        engine.set_spray_screentone_angle(15.0).unwrap();
        engine.set_spray_screentone_softness_pos(15.0).unwrap();
        drag_line(90.0, 385.0, 630.0, 385.0, 28, 1200.0);
        drag_line(360.0, 385.0, 630.0, 385.0, 18, 1800.0);

        let rgba = argb_over_white_rgba(&layer_pixels(&engine));
        let png = encode_png_rgba(&rgba, 720, 480).unwrap();
        fs::write(out_dir.join("02_spray_solid_vs_screentone.png"), png).unwrap();
        let _ = fs::remove_dir_all(dir);
    }

    // 3. Scatter showcase: Tree foliage (Leaf), Grass (slender upright Leaf), Colorful noise (Circle).
    {
        let (mut engine, dir) = make_engine("dump-scatter", 780, 360);
        engine.select_tool(CanvasTool::Scatter).unwrap();

        // Left: Tree foliage (Leaf + full rotation + hue/lightness jitter)
        engine.set_primary_color_hex("#3f9446".into()).unwrap();
        engine
            .set_scatter_params(150.0, StrokeSliderRange::Medium)
            .unwrap();
        engine.set_scatter_texture(ScatterTexture::Leaf).unwrap();
        engine.set_scatter_particle_size(24.0).unwrap();
        engine.set_scatter_density_pos(60.0).unwrap();
        engine.set_scatter_size_jitter_pos(65.0).unwrap();
        engine.set_scatter_rotation_jitter_pos(100.0).unwrap();
        engine.set_scatter_opacity_jitter_pos(22.0).unwrap();
        engine.set_scatter_hue_jitter_pos(12.0).unwrap();
        engine.set_scatter_lightness_jitter_pos(32.0).unwrap();
        engine.set_scatter_aspect_ratio_pos(100.0).unwrap();
        drag_line(95.0, 165.0, 195.0, 195.0, 14, 100.0);

        // Center: Grass tufts (Leaf + narrow aspect ratio + small rotation jitter upright)
        engine.set_primary_color_hex("#5ea83c".into()).unwrap();
        engine
            .set_scatter_params(110.0, StrokeSliderRange::Medium)
            .unwrap();
        engine.set_scatter_texture(ScatterTexture::Leaf).unwrap();
        engine.set_scatter_particle_size(34.0).unwrap();
        engine.set_scatter_density_pos(70.0).unwrap();
        engine.set_scatter_size_jitter_pos(55.0).unwrap();
        engine.set_scatter_rotation_jitter_pos(18.0).unwrap();
        engine.set_scatter_angle_pos(50.0).unwrap(); // 0 deg upright
        engine.set_scatter_opacity_jitter_pos(15.0).unwrap();
        engine.set_scatter_hue_jitter_pos(10.0).unwrap();
        engine.set_scatter_lightness_jitter_pos(35.0).unwrap();
        engine.set_scatter_aspect_ratio_pos(22.0).unwrap(); // slender grass blades!
        drag_line(310.0, 230.0, 470.0, 230.0, 18, 600.0);

        // Right: Colorful noise / speckles (Circle + tiny particles + strong hue/value jitter)
        engine.set_primary_color_hex("#e06850".into()).unwrap();
        engine
            .set_scatter_params(150.0, StrokeSliderRange::Medium)
            .unwrap();
        engine.set_scatter_texture(ScatterTexture::Circle).unwrap();
        engine.set_scatter_particle_size(6.0).unwrap();
        engine.set_scatter_density_pos(75.0).unwrap();
        engine.set_scatter_size_jitter_pos(80.0).unwrap();
        engine.set_scatter_opacity_jitter_pos(45.0).unwrap();
        engine.set_scatter_hue_jitter_pos(90.0).unwrap();
        engine.set_scatter_lightness_jitter_pos(40.0).unwrap();
        engine.set_scatter_aspect_ratio_pos(100.0).unwrap();
        drag_line(580.0, 150.0, 690.0, 210.0, 18, 1200.0);

        let rgba = argb_over_white_rgba(&layer_pixels(&engine));
        let png = encode_png_rgba(&rgba, 780, 360).unwrap();
        fs::write(out_dir.join("03_scatter_foliage_grass_noise.png"), png).unwrap();
        let _ = fs::remove_dir_all(dir);
    }
}
