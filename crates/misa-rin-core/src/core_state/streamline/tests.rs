
use super::*;
use crate::MisaRinEngine;
use crate::core_state::{DEVICE_STYLUS, POINTER_CANCEL, POINTER_DOWN, POINTER_MOVE, POINTER_UP};
use misa_rin_protocol::misarin::Commands;
use std::time::Duration;

fn sample(x: f64, y: f64, t: f64) -> CubicSmoothSample {
    CubicSmoothSample {
        pos: Point2::new(x, y),
        timestamp_ms: t,
        radius: 2.0,
        pressure: 0.72,
        speed: 0.0,
        tilt_x: 0.0,
        tilt_y: 0.0,
        barrel_rotation_deg: 0.0,
    }
}

#[test]
fn fit_matches_reference_and_keeps_its_window_bounded() {
    let mut full = LiveStreamline::new(1.0);
    let mut live = LiveStreamline::new(1.0);
    for i in 0..2000 {
        let t = i as f64;
        let p = sample(
            30.0 + 3.0 * t,
            60.0 + 4.0 * (t * std::f64::consts::PI / 5.0).sin(),
            5.0 * t,
        );
        full.points.push(p);
        live.points.push(p);
        let end = live.stable_end();
        let offset = full.points.len() - live.points.len();
        for j in live.fixed..end {
            assert_eq!(live.fit(j).pos, full.fit(j + offset).pos);
            assert_eq!(live.fit(j + 1).pos, full.fit(j + 1 + offset).pos);
        }
        live.advance(end);
        assert!(live.points.len() < 32);
    }
    // Coordinates obtained from the accepted HTML prototype.
    assert!((full.fit(13).pos.y - 60.075342488230675).abs() < 1e-10);
    assert!((full.fit(47).pos.y - 59.924657511769325).abs() < 1e-10);
    assert_eq!(full.fit(0).pos, full.points[0].pos);
    assert_eq!(full.fit(1999).pos, full.points[1999].pos);
    let mut reversal = LiveStreamline::new(1.0);
    reversal.points = (0..21)
        .map(|i| sample(50.0 - (i as f64 - 10.0).abs() * 3.0, 40.0, i as f64 * 5.0))
        .collect();
    assert_eq!(reversal.fit(10).pos, reversal.points[10].pos);
    assert_eq!(
        reversal.tangent(
            reversal.fit(9).pos,
            reversal.fit(10).pos,
            reversal.fit(11).pos
        ),
        Point2::ZERO
    );
    reversal.zoom = 2.0;
    reversal.points = vec![sample(0.0, 0.0, 0.0), sample(60.0, 0.0, 10.0)];
    assert_eq!(reversal.prediction(0.0).unwrap().pos.x, 70.0);
    assert_eq!(reversal.prediction(16.0).unwrap().pos.x, 65.0);
    assert!(reversal.prediction(32.0).is_none());
}

#[test]
fn frame_pulls_are_reversible_for_wash_buildup_hollow_and_pixel_brushes() {
    let dir = std::env::temp_dir().join(format!("misarin-live-streamline-{}", std::process::id()));
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("流线".into(), 192, 72, 0xffff_ffff)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine.set_streamline_enabled(true).unwrap();
    engine.set_pen_size(12.0).unwrap();
    engine.set_stabilizer_strength(0.0).unwrap();
    let core = engine.shared_core();
    let mut core = core.lock().unwrap();
    let original = core.active_doc().composite_argb();
    let pointer = |c: &mut CoreState, kind, x, t| {
        c.handle_pointer_event(
            kind,
            x,
            36.0,
            if kind == POINTER_UP { 0.0 } else { 0.72 },
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            t,
        );
    };
    let frame = |c: &mut CoreState| c.with_canvas_preview(|doc| doc.ensure_composite_rgba(false));
    for mode in ["wash", "buildup", "hollow", "pixel"] {
        let mut preset = core.effective_brush_preset();
        preset.paint_mode = if mode == "buildup" { 1 } else { 0 };
        preset.hollow_enabled = mode == "hollow";
        preset.snap_to_pixel = mode == "pixel";
        preset.opacity = 0.72;
        core.brush_library.save_preset(preset).unwrap();
        let mut expected = Vec::new();
        for pull in [false, true] {
            pointer(&mut core, POINTER_DOWN, 20.0, 100.0);
            for i in 1..=20 {
                pointer(
                    &mut core,
                    POINTER_MOVE,
                    20.0 + 6.0 * i as f64,
                    100.0 + 5.0 * i as f64,
                );
                if pull {
                    let layer = core
                        .active_doc()
                        .selected_layer()
                        .unwrap()
                        .pixels
                        .as_ref()
                        .clone();
                    let count = core
                        .active_doc()
                        .tile_undo_recorder
                        .as_ref()
                        .unwrap()
                        .tiles
                        .len();
                    let rev = core.active_doc().revision;
                    frame(&mut core);
                    assert_eq!(
                        &layer,
                        core.active_doc().selected_layer().unwrap().pixels.as_ref()
                    );
                    assert_eq!(
                        count,
                        core.active_doc()
                            .tile_undo_recorder
                            .as_ref()
                            .unwrap()
                            .tiles
                            .len()
                    );
                    assert_eq!(rev, core.active_doc().revision);
                }
            }
            // Sample the same final position with and without tip extrapolation.
            let at = |c: &mut CoreState, arrival| {
                c.active_doc_mut()
                    .active_stroke
                    .as_mut()
                    .unwrap()
                    .streamline
                    .as_mut()
                    .unwrap()
                    .arrival = arrival;
                frame(c)
            };
            let now = MonotonicInstant::now();
            let predicted = at(&mut core, now + Duration::from_secs(1));
            let settled = at(&mut core, now - Duration::from_millis(40));
            assert!(predicted != settled, "{mode}: tip must retract on idle");
            pointer(&mut core, POINTER_UP, 140.0, 210.0);
            let result = frame(&mut core);
            assert!(
                settled == result,
                "{mode}: lifting at zero pressure must leave the settled tip intact"
            );
            if pull {
                assert!(expected == result, "{mode}: presentation changed final ink");
            }
            expected = result;
            assert!(core.active_doc_mut().undo(10));
            assert!(core.active_doc().composite_argb() == original);
            assert!(core.active_doc_mut().redo(10));
            assert!(frame(&mut core) == expected);
            assert!(core.active_doc_mut().undo(10));
        }
        pointer(&mut core, POINTER_DOWN, 30.0, 400.0);
        pointer(&mut core, POINTER_MOVE, 100.0, 410.0);
        frame(&mut core);
        pointer(&mut core, POINTER_CANCEL, 100.0, 420.0);
        assert!(core.active_doc().composite_argb() == original);
    }
    drop(core);
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
}
