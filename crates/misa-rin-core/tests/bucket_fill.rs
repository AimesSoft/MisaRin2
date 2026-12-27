use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
};
use misa_rin_protocol::misarin::{CanvasTool, Commands, SwallowColorLineMode};
use std::{f64::consts::TAU, fs, sync::Arc};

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

fn pixels(engine: &MisaRinEngine) -> Arc<Vec<u32>> {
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
