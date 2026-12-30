use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_STYLUS, DEVICE_TOUCH, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
};
use misa_rin_protocol::misarin::{
    BlendMode, CanvasCommands, CanvasTool, SwallowColorLineMode, SystemCommands, WorkspaceCommands,
};
use std::{f64::consts::TAU, fs};

const SIDE: usize = 128;
const CENTER: f64 = 64.;
const RADIUS: f64 = 40.;
const RED: u32 = 0xffff_0000;
const GREEN: u32 = 0xff00_ff00;
const BLUE: u32 = 0xff00_00ff;

#[test]
fn default_bucket_fills_under_the_inside_edge_of_a_pencil_circle() {
    check_pencil_circle(1.);
}

#[test]
fn default_bucket_preserves_a_thin_pencil_circle_at_lower_pressure() {
    check_pencil_circle(0.6);
}

#[test]
fn default_bucket_handles_a_circle_without_an_opaque_core() {
    check_pencil_circle(0.3);
}

fn with_pencil_circle(pressure: f64, line: u32, check: impl FnOnce(&mut MisaRinEngine)) {
    let dir = std::env::temp_dir().join(format!(
        "misarin-bucket-{}-{pressure}-{line:08x}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("油漆桶".into(), SIDE as i64, SIDE as i64, 0xffff_ffff)
        .unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.select_brush("pencil".into()).unwrap();
    engine.set_primary_color_argb(i64::from(line)).unwrap();
    // Keep the trajectory on the reference circle, including at pen-up.
    engine.set_streamline_strength(0.).unwrap();
    let shared = engine.shared_core();
    {
        let mut core = shared.lock().unwrap();
        core.active_doc_mut().view_zoom = 1.;
        assert_eq!(core.prefs.bucket_tolerance, 0);
        assert_eq!(core.prefs.bucket_fill_gap, 0);
        assert_eq!(core.prefs.bucket_antialias_level, 2);
        for k in 0..=257 {
            let angle = TAU * f64::from(k.min(256)) / 256.;
            let event = match k {
                0 => POINTER_DOWN,
                257 => POINTER_UP,
                _ => POINTER_MOVE,
            };
            core.handle_pointer_event(
                event,
                CENTER + RADIUS * angle.cos(),
                CENTER + RADIUS * angle.sin(),
                if k == 257 { 0. } else { pressure },
                0.,
                0.,
                DEVICE_STYLUS,
                0,
                100. + f64::from(k) * 4.,
            );
        }
    }
    engine.select_tool(CanvasTool::Bucket).unwrap();
    check(&mut engine);
    drop(shared);
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

fn pixels(engine: &MisaRinEngine) -> misa_rin_core::document::LayerPixels {
    let shared = engine.shared_core();
    let core = shared.lock().unwrap();
    core.active_doc().selected_layer().unwrap().pixels.clone()
}

fn click(engine: &MisaRinEngine, time: f64) {
    let shared = engine.shared_core();
    let mut core = shared.lock().unwrap();
    for (event, pressure, t) in [(POINTER_DOWN, 1., time), (POINTER_UP, 0., time + 4.)] {
        core.handle_pointer_event(event, CENTER, CENTER, pressure, 0., 0., DEVICE_STYLUS, 0, t);
    }
}

fn check_pencil_circle(pressure: f64) {
    with_pencil_circle(pressure, 0xff00_0000, |engine| {
        let shared = engine.shared_core();
        let ink = pixels(engine);
        engine.set_primary_color_argb(i64::from(RED)).unwrap();
        click(engine, 1500.);
        let filled = pixels(engine);
        click(engine, 1800.);
        assert!(
            pixels(engine) == filled,
            "repeated bucket click changed the edge"
        );
        engine.undo().unwrap();
        assert!(
            pixels(engine) == ink,
            "one undo should restore the original pencil"
        );
        // A white canvas makes the sampled edge an opaque grey ramp. Filling
        // on the pencil layer must give the same result as sampling it directly.
        {
            let mut core = shared.lock().unwrap();
            core.prefs.bucket_sample_all_layers = true;
            core.prefs.bucket_antialias_level = 0;
        }
        click(engine, 2100.);
        assert!(
            pixels(engine) == filled,
            "white backing affected the stroke"
        );
        // Replacing the red with green must remove the old red from the
        // transition pixels as well, including hairlines with no opaque core.
        shared.lock().unwrap().prefs.bucket_sample_all_layers = false;
        engine.set_primary_color_argb(i64::from(GREEN)).unwrap();
        click(engine, 2400.);
        let recolored = pixels(engine);
        for (i, &p) in filled.iter().enumerate() {
            let green = (p & 0xff00_0000) | ((p & 0x00ff_0000) >> 8);
            assert_eq!(recolored[i], green, "recolour at index {i}");
        }
        let mut edge = 0;
        let mut missed = 0;
        let mut solid = 0;
        for (i, (&before, &after)) in ink.iter().zip(filled.iter()).enumerate() {
            let dx = (i % SIDE) as f64 + 0.5 - CENTER;
            let dy = (i / SIDE) as f64 + 0.5 - CENTER;
            let radius = dx.hypot(dy);
            let alpha = before >> 24;
            if alpha == 255 {
                solid += 1;
                assert_eq!(after, before, "solid line at ({dx},{dy})");
            } else if radius < RADIUS {
                if alpha == 0 {
                    assert_eq!(after, RED, "interior at ({dx},{dy})");
                } else {
                    edge += 1;
                    // Black ink over opaque red leaves (255 - ink alpha) red.
                    if after >> 24 != 255 {
                        missed += 1;
                    } else {
                        assert_eq!(
                            after,
                            0xff00_0000 | ((255 - alpha) << 16),
                            "inner edge at ({dx},{dy})"
                        );
                    }
                }
            } else {
                assert_eq!(after, before, "exterior at ({dx},{dy})");
            }
        }
        assert!(edge > 100, "edge={edge}");
        assert_eq!(solid == 0, pressure == 0.3, "solid={solid}");
        assert_eq!(
            missed, 0,
            "{missed}/{edge} inner edge pixels expose the background"
        );
    });
}

#[test]
fn swallowing_pencil_guides_preserves_the_outer_antialiasing() {
    check_swallowed_guides(1.);
}

#[test]
fn swallow_pencil_guides_without_an_opaque_core() {
    check_swallowed_guides(0.3);
}

fn check_swallowed_guides(pressure: f64) {
    const FILL: u32 = 0xff93_4c21;
    for (line, specific) in [
        (RED, SwallowColorLineMode::Red),
        (GREEN, SwallowColorLineMode::Green),
        (BLUE, SwallowColorLineMode::Blue),
    ] {
        with_pencil_circle(pressure, line, |engine| {
            let ink = pixels(engine);
            assert_eq!(ink.iter().any(|&p| p >> 24 == 255), pressure == 1.);
            engine.set_primary_color_argb(i64::from(FILL)).unwrap();
            // Test both direct sampling and the white-backed composite.
            for (all_layers, mode) in [(false, SwallowColorLineMode::All), (true, specific)] {
                engine
                    .set_bucket_params(0, 0, 2, all_layers, true, true, mode)
                    .unwrap();
                click(engine, if all_layers { 1800. } else { 1500. });
                let filled = pixels(engine);
                engine.undo().unwrap();
                assert!(
                    pixels(engine) == ink,
                    "undo did not restore the coloured pencil"
                );

                let mut edges = [0; 2];
                for (i, (&before, &after)) in ink.iter().zip(filled.iter()).enumerate() {
                    let dx = (i % SIDE) as f64 + 0.5 - CENTER;
                    let dy = (i / SIDE) as f64 + 0.5 - CENTER;
                    let inside = dx.hypot(dy) < RADIUS;
                    let alpha = before >> 24;
                    if (1..255).contains(&alpha) {
                        edges[usize::from(inside)] += 1;
                    }
                    let expected = if inside {
                        FILL
                    } else if alpha != 0 {
                        (alpha << 24) | (FILL & 0x00ff_ffff)
                    } else {
                        before
                    };
                    assert_eq!(
                        after, expected,
                        "line {line:08x}, composite={all_layers}, ({dx},{dy}), ink={before:08x}"
                    );
                }
                assert!(edges.iter().all(|&n| n > 100), "edge samples: {edges:?}");
            }
            if line == BLUE {
                // Red-only mode should leave the blue guide as ordinary ink.
                engine
                    .set_bucket_params(0, 0, 2, false, true, false, SwallowColorLineMode::All)
                    .unwrap();
                click(engine, 2100.);
                let ordinary = pixels(engine);
                engine.undo().unwrap();
                engine
                    .set_bucket_params(0, 0, 2, false, true, true, SwallowColorLineMode::Red)
                    .unwrap();
                click(engine, 2400.);
                assert!(
                    pixels(engine) == ordinary,
                    "red-only mode swallowed blue ink"
                );
            }
        });
    }
}

#[test]
fn bucket_click_at_pixel_center_hits_enclosed_gap_without_leaking_onto_adjacent_black_line_or_blue_guide()
 {
    const W: usize = 32;
    const H: usize = 32;
    const BG: u32 = 0xff2f_3136;
    const BLACK: u32 = 0xff00_0000;
    const FILL: u32 = 0xff5f_616e;

    let dir = std::env::temp_dir().join(format!("misarin-bucket-center-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("油漆桶精度".into(), W as i64, H as i64, i64::from(BG))
        .unwrap();
    engine.add_layer().unwrap(); // active fill layer (Normal)
    let fill_layer_id = {
        let shared = engine.shared_core();
        let core = shared.lock().unwrap();
        core.active_doc().selected_layer().unwrap().id.clone()
    };
    engine.add_layer().unwrap(); // top artwork lineart layer (Multiply, locked)
    let artwork_layer_id = {
        let shared = engine.shared_core();
        let core = shared.lock().unwrap();
        core.active_doc().selected_layer().unwrap().id.clone()
    };

    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        let doc = core.active_doc_mut();
        let art_idx = doc.layer_index(&artwork_layer_id).unwrap();
        doc.layers[art_idx].blend_mode = BlendMode::Multiply;
        {
            let px = doc.layers[art_idx].pixels_mut();
            // Horizontal thick black line from x=4..=22 at y=15..=17 with a 1x1 gap at (6, 16).
            for y in 15..=17 {
                for x in 4..=22 {
                    if !(x == 6 && y == 16) {
                        px[y * W + x] = BLACK;
                    }
                }
            }
            // Connected vertical black line at x=22, y=10..=22.
            for y in 10..=22 {
                px[y * W + 22] = BLACK;
            }
            // Blue cel-shading color line adjacent to the vertical black line at x=23, y=10..=22.
            for y in 10..=22 {
                px[y * W + 23] = BLUE;
            }
        }
        doc.layers[art_idx].locked = true;
        doc.selected_layer_id = fill_layer_id;
        doc.view_zoom = 12.32;
        doc.composite_dirty = true;
    }

    engine.select_tool(CanvasTool::Bucket).unwrap();
    engine.set_primary_color_argb(i64::from(FILL)).unwrap();
    engine
        .set_bucket_params(0, 0, 0, true, true, true, SwallowColorLineMode::All)
        .unwrap();

    let assert_only_gap_filled = |engine: &MisaRinEngine, label: &str| {
        let px = pixels(engine);
        assert_eq!(
            px[16 * W + 6],
            FILL,
            "{label}: gap pixel (6, 16) must be filled"
        );
        assert_eq!(
            px[16 * W + 7],
            0,
            "{label}: adjacent black line pixel must not be filled"
        );
        for y in 10..=22 {
            assert_eq!(
                px[y * W + 23],
                0,
                "{label}: blue guide line at (23, {y}) must not be filled"
            );
        }
    };

    // 1. Stylus tap at dead visual center (6.5, 16.5) of pixel (6, 16).
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        core.handle_pointer_event(
            POINTER_DOWN,
            6.5,
            16.5,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        core.handle_pointer_event(
            POINTER_UP,
            6.5,
            16.5,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            110.0,
        );
    }
    assert_only_gap_filled(&engine, "stylus center (6.5, 16.5)");
    engine.undo().unwrap();

    // 2. Stylus tap near bottom-right corner (6.9, 16.9) of pixel (6, 16).
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        core.handle_pointer_event(
            POINTER_DOWN,
            6.9,
            16.9,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            200.0,
        );
        core.handle_pointer_event(
            POINTER_UP,
            6.9,
            16.9,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            210.0,
        );
    }
    assert_only_gap_filled(&engine, "stylus corner (6.9, 16.9)");
    engine.undo().unwrap();

    // 3. Touch tap down inside (6, 16) at (6.5, 16.5) with natural fingertip lift drift onto black
    //    line (7.8, 16.9) within tap_thresh (24 / 12.32 ≈ 1.95 px): must still fill down_pos (6, 16).
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        core.handle_pointer_event(
            POINTER_DOWN,
            6.5,
            16.5,
            1.0,
            0.0,
            0.0,
            DEVICE_TOUCH,
            0,
            300.0,
        );
        core.handle_pointer_event(
            POINTER_MOVE,
            7.2,
            16.7,
            1.0,
            0.0,
            0.0,
            DEVICE_TOUCH,
            0,
            310.0,
        );
        core.handle_pointer_event(POINTER_UP, 7.8, 16.9, 0.0, 0.0, 0.0, DEVICE_TOUCH, 0, 320.0);
    }
    assert_only_gap_filled(&engine, "touch tap with lift drift");

    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn point_sampling_tools_align_to_floor_pixel_cells_and_boundaries() {
    const W: usize = 8;
    const H: usize = 8;
    let dir = std::env::temp_dir().join(format!("misarin-pixel-floor-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("像素对齐".into(), W as i64, H as i64, 0xffff_ffff)
        .unwrap();

    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        let px = core
            .active_doc_mut()
            .selected_layer_mut()
            .unwrap()
            .pixels_mut();
        px[0] = RED;
        px[3 * W + 2] = GREEN;
        px[(H - 1) * W + (W - 1)] = BLUE;
        core.active_doc_mut().view_zoom = 12.0;
    }

    // Eyedropper: (2.8, 3.9) -> pixel (2, 3) = GREEN; (7.9, 7.9) -> pixel (7, 7) = BLUE; (-0.2, 0.2) -> out of bounds.
    engine.select_tool(CanvasTool::Eyedropper).unwrap();
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        core.handle_pointer_event(
            POINTER_DOWN,
            2.8,
            3.9,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            10.0,
        );
        assert_eq!(core.prefs.primary_color, GREEN);
        core.handle_pointer_event(
            POINTER_DOWN,
            7.9,
            7.9,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            20.0,
        );
        assert_eq!(core.prefs.primary_color, BLUE);
        core.handle_pointer_event(
            POINTER_DOWN,
            -0.2,
            0.2,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            30.0,
        );
        assert_eq!(
            core.prefs.primary_color, BLUE,
            "negative coord must stay out of bounds"
        );
    }

    // MagicWand: touch tap down at (2.8, 3.9) (GREEN) lifting at (3.6, 3.9) (WHITE) must select only (2, 3).
    engine.select_tool(CanvasTool::MagicWand).unwrap();
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        core.prefs.magic_wand_tolerance = 0;
        core.handle_pointer_event(POINTER_DOWN, 2.8, 3.9, 1.0, 0.0, 0.0, DEVICE_TOUCH, 0, 40.0);
        core.handle_pointer_event(POINTER_UP, 3.6, 3.9, 0.0, 0.0, 0.0, DEVICE_TOUCH, 0, 50.0);
        let mask = core
            .active_doc()
            .selection_mask
            .as_deref()
            .expect("magic wand should select pixel (2, 3)");
        assert_eq!(mask[3 * W + 2], 255);
        assert_eq!(mask[3 * W + 3], 0);
    }

    // Bucket: negative coord (-0.2, 0.2) must NOT fill pixel (0, 0); right-bottom edge (7.9, 7.9) MUST fill (7, 7).
    engine.deselect().unwrap();
    engine.select_tool(CanvasTool::Bucket).unwrap();
    engine.set_primary_color_argb(i64::from(GREEN)).unwrap();
    engine
        .set_bucket_params(0, 0, 0, false, true, false, SwallowColorLineMode::All)
        .unwrap();
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        core.handle_pointer_event(
            POINTER_DOWN,
            -0.2,
            0.2,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            60.0,
        );
        assert_eq!(
            core.active_doc().selected_layer().unwrap().pixels[0],
            RED,
            "negative coord must not fill pixel (0, 0)"
        );
        core.handle_pointer_event(
            POINTER_DOWN,
            7.9,
            7.9,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            70.0,
        );
        assert_eq!(
            core.active_doc().selected_layer().unwrap().pixels[(H - 1) * W + (W - 1)],
            GREEN
        );
    }

    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn bucket_tool_erases_when_global_eraser_mode_is_enabled_on_stylus_and_touch() {
    let dir =
        std::env::temp_dir().join(format!("misarin-bucket-eraser-mode-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("油漆桶橡皮".into(), 16, 16, 0xffff_ffff)
        .unwrap();
    engine.select_tool(CanvasTool::Bucket).unwrap();
    engine
        .set_bucket_params(0, 0, 0, false, true, false, SwallowColorLineMode::All)
        .unwrap();
    engine.set_primary_color_argb(i64::from(RED)).unwrap();

    // 1. Fill the transparent layer with RED.
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        core.active_doc_mut().view_zoom = 1.0;
        for (ev, p, t) in [(POINTER_DOWN, 1.0, 10.0), (POINTER_UP, 0.0, 14.0)] {
            core.handle_pointer_event(ev, 8.0, 8.0, p, 0.0, 0.0, DEVICE_STYLUS, 0, t);
        }
    }
    assert_eq!(pixels(&engine)[8 * 16 + 8], RED);

    // 2. Switch to global eraser mode (keeping RED as primary color!) and tap via stylus:
    //    previously this early-returned because fill color stayed RED; now it must erase to 0.
    engine.set_global_eraser_mode(true).unwrap();
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        for (ev, p, t) in [(POINTER_DOWN, 1.0, 20.0), (POINTER_UP, 0.0, 24.0)] {
            core.handle_pointer_event(ev, 8.0, 8.0, p, 0.0, 0.0, DEVICE_STYLUS, 0, t);
        }
    }
    assert!(
        pixels(&engine).iter().all(|&px| px == 0),
        "bucket fill in global eraser mode should erase same-color region to transparent"
    );

    // 3. Undo restores RED, Redo erases again.
    engine.undo().unwrap();
    assert_eq!(pixels(&engine)[8 * 16 + 8], RED);
    engine.redo().unwrap();
    assert_eq!(pixels(&engine)[8 * 16 + 8], 0);

    // 4. Undo back to RED, then erase via touch tap (PendingTouchAction::Bucket).
    engine.undo().unwrap();
    assert_eq!(pixels(&engine)[8 * 16 + 8], RED);
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        for (ev, p, t) in [(POINTER_DOWN, 1.0, 30.0), (POINTER_UP, 0.0, 36.0)] {
            core.handle_pointer_event(ev, 4.0, 4.0, p, 0.0, 0.0, DEVICE_TOUCH, 0, t);
        }
    }
    assert!(
        pixels(&engine).iter().all(|&px| px == 0),
        "touch bucket tap in global eraser mode should erase region to transparent"
    );

    // 5. With alpha_lock enabled, bucket erase must NOT clear opaque pixels.
    engine.undo().unwrap();
    assert_eq!(pixels(&engine)[8 * 16 + 8], RED);
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        let idx = core.active_doc().selected_layer_index().unwrap();
        core.active_doc_mut().layers[idx].alpha_lock = true;
        for (ev, p, t) in [(POINTER_DOWN, 1.0, 40.0), (POINTER_UP, 0.0, 44.0)] {
            core.handle_pointer_event(ev, 8.0, 8.0, p, 0.0, 0.0, DEVICE_STYLUS, 0, t);
        }
    }
    assert_eq!(
        pixels(&engine)[8 * 16 + 8],
        RED,
        "alpha_lock must protect opaque pixels from bucket erase"
    );

    // 6. CLI `canvas_bucket_fill` also honors global_eraser_mode when alpha_lock is off.
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        let idx = core.active_doc().selected_layer_index().unwrap();
        core.active_doc_mut().layers[idx].alpha_lock = false;
    }
    engine
        .canvas_bucket_fill(8, 8, 0, 0, 0, false, true, false)
        .unwrap();
    assert!(
        pixels(&engine).iter().all(|&px| px == 0),
        "canvas_bucket_fill should erase when global_eraser_mode is enabled"
    );

    drop(engine);
    let _ = fs::remove_dir_all(dir);
}
