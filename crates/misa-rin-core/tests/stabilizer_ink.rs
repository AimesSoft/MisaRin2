//! Exercise the same incremental premultiplied BGRA pull used by the native canvas.
//! To time real ink without imposing a clock threshold on CI, set MISARIN_INK_CSV
//! and run this target in release mode with --test-threads=1.
use misa_rin_core::native_bridge::{
    current_pixel_revision, misarin_bridge_pointer_event_ext, misarin_bridge_pull_dirty_bgra_premul,
};
use misa_rin_core::{
    MisaRinEngine,
    core_state::{
        CoreState, DEVICE_MOUSE, DEVICE_STYLUS, POINTER_CANCEL, POINTER_DOWN, POINTER_MOVE,
        POINTER_UP,
    },
};
use misa_rin_creative::{Point2, StrokeStabilizer};
use misa_rin_protocol::misarin::{CanvasTool, WorkspaceCommands};
use std::{io::Write, sync::Mutex, time::Instant};

// A process has one active native bridge. Keep these canvases isolated even
// when Cargo runs integration tests on multiple threads.
static BRIDGE: Mutex<()> = Mutex::new(());

fn with_canvas(width: u32, height: u32, run: impl FnOnce(&Mutex<CoreState>)) {
    let _guard = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!(
        "misarin-ink-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    // Open a real document, including its initial timelapse frame. Replacing
    // core.documents directly would charge that frame to the first move.
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("ink".into(), width.into(), height.into(), 0xffff_ffff)
        .unwrap();
    let shared = engine.shared_core();
    let mut core = shared.lock().unwrap();
    core.brush_library.select_preset("pen");
    core.active_tool = CanvasTool::Pen;
    core.prefs.pen_stroke_width = 12.0;
    core.prefs.primary_color = 0xff00_0000;
    core.prefs.stylus_pressure_enabled = true;
    core.active_doc_mut().view_zoom = 1.0;
    drop(core);
    run(&shared);
    drop(shared);
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
}

#[derive(Debug, Clone, Copy)]
enum Input {
    Mouse,
    Pen,
    ZeroDown,
    Virtual,
}

impl Input {
    fn packet(self, kind: u32) -> (u32, f64) {
        let (device, pressure) = match self {
            Self::Pen => (DEVICE_STYLUS, 0.72),
            Self::ZeroDown => (DEVICE_STYLUS, if kind == POINTER_DOWN { 0.0 } else { 0.72 }),
            _ => (DEVICE_MOUSE, 1.0),
        };
        (device, if kind == POINTER_UP { 0.0 } else { pressure })
    }
    fn send(self, core: &mut CoreState, kind: u32, x: f64, y: f64, t: f64) {
        let (device, pressure) = self.packet(kind);
        core.handle_pointer_event(kind, x, y, pressure, 0.0, 0.0, device, 0, t);
    }
}

#[test]
fn every_percent_has_ink_on_down_and_first_move() {
    let path = std::env::var_os("MISARIN_INK_CSV");
    let (w, h, runs) = if path.is_some() {
        (1920, 1080, 20)
    } else {
        (96, 64, 1)
    };
    let mut csv = path.map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));
    if let Some(f) = csv.as_mut() {
        writeln!(
            f,
            "run,percent,streamline,input,event,handle_us,compose_us,total_us,ink_pixels"
        )
        .unwrap();
    }
    with_canvas(w, h, |shared| {
        let mut buf = vec![0u8; (w * h * 4) as usize];
        assert_eq!(
            shared
                .lock()
                .unwrap()
                .write_canvas_dirty_bgra(Some(&mut buf), false)
                .0,
            2
        );
        assert!(buf.iter().all(|v| *v == 255));
        let y = (h / 2) as f64;
        let x = (w / 2 - 16) as f64;
        let mut t = 0.0;
        for run in 0..runs {
            // Permute levels across repetitions to avoid favoring a warm section of the slider.
            for i in 0..=100 {
                let pct = (i * 37 + run * 13) % 101;
                shared.lock().unwrap().prefs.stroke_stabilizer_strength = pct as f64 / 100.0;
                for streamline in [false, true] {
                    shared.lock().unwrap().prefs.streamline_strength =
                        if streamline { 1.0 } else { 0.0 };
                    for device in [Input::Pen, Input::Mouse, Input::ZeroDown, Input::Virtual] {
                        shared.lock().unwrap().prefs.simulate_pen_pressure =
                            matches!(device, Input::Virtual);
                        for (kind, name, dx) in [
                            (POINTER_DOWN, "down", 0.0),
                            (POINTER_MOVE, "move", 32.0),
                            (POINTER_CANCEL, "cancel", 32.0),
                        ] {
                            t += 4.0;
                            let (dev, p) = device.packet(kind);
                            let mut rev = 0;
                            let before = current_pixel_revision();
                            let (mut width, mut height, mut ox, mut oy, mut rw, mut rh) =
                                (0, 0, 0, 0, 0, 0);
                            let start = Instant::now();
                            let changed = misarin_bridge_pointer_event_ext(
                                kind,
                                x + dx,
                                y,
                                p,
                                0.0,
                                0.0,
                                0.0,
                                dev,
                                0,
                                t,
                            );
                            let handle = start.elapsed();
                            let status = misarin_bridge_pull_dirty_bgra_premul(
                                buf.as_mut_ptr(),
                                buf.len(),
                                &mut width,
                                &mut height,
                                &mut ox,
                                &mut oy,
                                &mut rw,
                                &mut rh,
                                &mut rev,
                            );
                            let total = start.elapsed();
                            assert_eq!((width, height), (w, h));
                            assert_eq!(
                                changed, 1,
                                "missing wake signal on {device:?} {name} {pct}%"
                            );
                            assert!(
                                rev > before,
                                "unchanged revision on {device:?} {name} {pct}%"
                            );
                            let context = || {
                                format!(
                                    "{pct}% {device:?} streamline={streamline} {name} frame={status} ({ox},{oy},{rw},{rh})"
                                )
                            };
                            assert!(status > 0, "no dirty area on {}", context());
                            let expected_x = if kind == POINTER_MOVE && pct > 0 {
                                let mut stab = StrokeStabilizer::new();
                                stab.start(Point2::new(x, y));
                                stab.filter_with_raw_strength(
                                    Point2::new(x + dx, y),
                                    pct as f64 / 100.0,
                                )
                                .x
                            } else {
                                x + dx
                            };
                            let ink = buf[..(rw * rh * 4) as usize]
                                .chunks_exact(4)
                                .enumerate()
                                .filter(|(index, pixel)| {
                                    let px = ox + (*index as u32) % rw;
                                    let py = oy + (*index as u32) / rw;
                                    let near = (px as f64 - expected_x).abs() <= 4.0
                                        && (py as f64 - y).abs() <= 4.0;
                                    (kind == POINTER_CANCEL || near) && pixel[0] < 255
                                })
                                .count();
                            if kind == POINTER_CANCEL {
                                assert_eq!(ink, 0, "residual ink after {}", context());
                            } else {
                                assert!(ink > 0, "missing ink at latest contact on {}", context());
                                if let Some(f) = csv.as_mut() {
                                    let a = handle.as_secs_f64() * 1e6;
                                    let b = total.as_secs_f64() * 1e6;
                                    writeln!(f,"{run},{pct},{streamline},{device:?},{name},{a:.3},{:.3},{b:.3},{ink}",b-a).unwrap();
                                }
                            }
                        }
                        t += 60.0;
                    }
                }
            }
        }
        let mut core = shared.lock().unwrap();
        assert!(
            core.active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .iter()
                .all(|&p| p == 0)
        );
        assert!(!core.active_doc_mut().undo(10));
    });
}

#[test]
fn motion_between_permanent_dabs_still_invalidates_the_visible_tip() {
    with_canvas(192, 96, |shared| {
        let mut bgra = vec![0; 192 * 96 * 4];
        for percent in [0, 4, 20, 52, 100] {
            let mut core = shared.lock().unwrap();
            core.prefs.stroke_stabilizer_strength = percent as f64 / 100.0;
            core.prefs.streamline_strength = 0.0;
            core.prefs.simulate_pen_pressure = false;
            core.write_canvas_dirty_bgra(Some(&mut bgra), true);
            drop(core);
            // Short moves can change only the provisional cubic span.
            let mut dirty_frames = 0usize;
            for i in 0..=65 {
                let kind = match i {
                    0 => POINTER_DOWN,
                    65 => POINTER_CANCEL,
                    _ => POINTER_MOVE,
                };
                let t = i as f64 / 240.0;
                let x = 20.0 + 448.0 * t;
                let y = 48.0
                    + 20.0 * (std::f64::consts::TAU * 2.0 * t).sin()
                    + 3.0 * (std::f64::consts::TAU * 10.0 * t).sin();
                let before = current_pixel_revision();
                let changed = misarin_bridge_pointer_event_ext(
                    kind,
                    x,
                    y,
                    0.72,
                    0.0,
                    0.0,
                    0.0,
                    DEVICE_STYLUS,
                    0,
                    100.0 + percent as f64 * 1000.0 + t * 1000.0,
                );
                assert_eq!(changed, 1, "missed wake at {percent}% packet {i}");
                assert!(
                    current_pixel_revision() > before,
                    "stale tip at {percent}% packet {i}"
                );
                let mut core = shared.lock().unwrap();
                let (status, ..) = core.write_canvas_dirty_bgra(Some(&mut bgra), false);
                if status > 0 {
                    dirty_frames += 1;
                }
                if percent < 100 || i == 0 || i == 65 {
                    assert!(status > 0, "no dirty area at {percent}% packet {i}");
                }
            }
            assert!(
                dirty_frames >= 50,
                "too few dirty frames at {percent}%: {dirty_frames}"
            );
        }
    });
}

#[test]
fn light_stationary_tablet_taps_survive_lift_with_or_without_preview() {
    // A driver can report tip contact before the first pressure unit, then
    // send only a release. Include both texel corners and texel centers.
    for (width, height) in [(96, 64), (1024, 1024)] {
        with_canvas(width, height, |shared| {
            let mut core = shared.lock().unwrap();
            let mut buf = vec![0; width as usize * height as usize * 4];
            let mut t = 100.0;
            for (pct, flow) in [(0, false), (20, true), (52, false), (100, true)] {
                core.prefs.stroke_stabilizer_strength = pct as f64 / 100.0;
                core.prefs.streamline_strength = if flow { 1.0 } else { 0.0 };
                for (pressure, x) in [(0.0, 42.0), (1.0 / 8192.0, 42.5), (0.002, 42.0)] {
                    let before = core.active_doc().selected_layer().unwrap().pixels.clone();
                    let center = (32 * width as usize + x as usize) * 4;
                    let mut committed = None;
                    for (pull, end) in [
                        (true, POINTER_CANCEL),
                        (true, POINTER_UP),
                        (false, POINTER_UP),
                    ] {
                        t += 10.0;
                        assert!(core.handle_pointer_event(
                            POINTER_DOWN,
                            x,
                            32.0,
                            pressure,
                            0.0,
                            0.0,
                            DEVICE_STYLUS,
                            0,
                            t,
                        ));
                        if pull {
                            assert_eq!(core.write_canvas_dirty_bgra(Some(&mut buf), true).0, 2);
                            assert!(buf[center] < 255);
                        }
                        Input::Pen.send(&mut core, end, x, 32.0, t + 4.0);
                        assert_eq!(core.write_canvas_dirty_bgra(Some(&mut buf), true).0, 2);
                        if end == POINTER_CANCEL {
                            assert!(buf.iter().all(|v| *v == 255));
                        } else {
                            assert!(
                                buf[center] < 255,
                                "{pct}% flow={flow} pressure={pressure} preview={pull}"
                            );
                            if pull {
                                committed = Some(buf.clone());
                            } else {
                                assert!(committed.as_deref() == Some(buf.as_slice()));
                            }
                            assert!(core.active_doc_mut().undo(10));
                        }
                        assert!(before.iter().all(|&p| p == 0));
                        assert!(core.active_doc().selected_layer().unwrap().pixels == before);
                        assert!(!core.active_doc_mut().undo(10));
                    }
                }
            }
        });
    }
}

#[test]
fn stationary_pressure_adjusts_the_preview_without_editing_the_layer() {
    with_canvas(96, 64, |shared| {
        let mut lock = shared.lock().unwrap();
        let core = &mut *lock;
        let mut buf = vec![0u8; 96 * 64 * 4];
        for pct in [0, 20, 52, 100] {
            core.prefs.stroke_stabilizer_strength = pct as f64 / 100.0;
            // A stationary Windows pen may report the entire pressure ramp
            // within one timestamp, including a zero-pressure contact.
            for (stream, dt) in [(0.0, 4.0), (1.0, 4.0), (0.0, 0.0), (1.0, 0.0)] {
                core.prefs.streamline_strength = stream;
                let mut dots = 0;
                for (i, pressure) in [0.0, 0.35, 0.89].into_iter().enumerate() {
                    let kind = if i == 0 { POINTER_DOWN } else { POINTER_MOVE };
                    assert!(core.handle_pointer_event(
                        kind,
                        42.0,
                        32.0,
                        pressure,
                        0.0,
                        0.0,
                        DEVICE_STYLUS,
                        0,
                        100.0 + dt * i as f64
                    ));
                    assert_eq!(core.write_canvas_dirty_bgra(Some(&mut buf), true).0, 2);
                    let n = buf.chunks_exact(4).filter(|p| p[0] < 255).count();
                    assert!(
                        n > dots || i == 1 && n == dots,
                        "{pct}% stream={stream} dt={dt} p={pressure} dots={dots} n={n}"
                    );
                    dots = n;
                    assert!(
                        core.active_doc()
                            .selected_layer()
                            .unwrap()
                            .pixels
                            .iter()
                            .all(|&p| p == 0)
                    );
                }
                Input::Pen.send(core, POINTER_UP, 42.0, 32.0, 116.0);
                assert!(core.active_doc_mut().undo(10));
                assert!(!core.active_doc_mut().undo(10));
            }
        }
    });
}

#[test]
fn long_strokes_are_identical_with_and_without_frame_pulls_and_undo_in_one_step() {
    let path = std::env::var_os("MISARIN_DRAG_CSV");
    let rates: &[usize] = if path.is_some() {
        &[120, 240, 500, 1000]
    } else {
        &[120]
    };
    let mut csv = path.map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));
    if let Some(f) = csv.as_mut() {
        writeln!(
            f,
            "rate,percent,streamline,input,sample,handle_us,compose_us,total_us,pixels"
        )
        .unwrap();
    }
    with_canvas(512, 128, |shared| {
        let mut lock = shared.lock().unwrap();
        let core = &mut *lock;
        let mut buf = vec![0u8; 512 * 128 * 4];
        for &hz in rates {
            for (pct, streamline) in [
                (0, false),
                (20, false),
                (52, false),
                (100, false),
                (100, true),
            ] {
                core.prefs.stroke_stabilizer_strength = pct as f64 / 100.0;
                core.prefs.streamline_strength = if streamline { 1.0 } else { 0.0 };
                for device in [Input::Pen, Input::Virtual] {
                    core.prefs.simulate_pen_pressure = matches!(device, Input::Virtual);
                    let mut expected = None;
                    for pull in [false, true] {
                        if pull {
                            core.write_canvas_dirty_bgra(Some(&mut buf), true);
                        }
                        device.send(core, POINTER_DOWN, 24.0, 64.0, 0.0);
                        let mut frame = 0;
                        for i in 1..=hz {
                            let t = i as f64 / hz as f64;
                            let y = 64.0
                                + 20.0 * (t * std::f64::consts::TAU * 2.0).sin()
                                + 3.0 * (t * std::f64::consts::TAU * 10.0).sin();
                            let start = Instant::now();
                            device.send(core, POINTER_MOVE, 24.0 + t * 448.0, y, t * 1000.0);
                            let handle = start.elapsed();
                            let next = i * 240 / hz;
                            if pull && next > frame {
                                frame = next;
                                let (st, _, _, _, _, w, h) =
                                    core.write_canvas_dirty_bgra(Some(&mut buf), false);
                                let total = start.elapsed();
                                assert!(st > 0);
                                if let Some(f) = csv.as_mut() {
                                    let a = handle.as_secs_f64() * 1e6;
                                    let b = total.as_secs_f64() * 1e6;
                                    writeln!(f,"{hz},{pct},{streamline},{device:?},{i},{a:.3},{:.3},{b:.3},{}",b-a,w*h).unwrap();
                                }
                            }
                        }
                        device.send(core, POINTER_UP, 472.0, 64.0, 1004.0);
                        let pixels = &core.active_doc().selected_layer().unwrap().pixels;
                        assert!(pixels.iter().any(|&v| v != 0));
                        if let Some(before) = expected.as_ref() {
                            assert!(
                                before == pixels.as_ref(),
                                "presentation changed ink at {hz} Hz {pct}% {streamline} {device:?}"
                            );
                        } else {
                            expected = Some(pixels.to_vec());
                        }
                        assert!(core.active_doc_mut().undo(10));
                        assert!(!core.active_doc_mut().undo(10));
                        assert!(
                            core.active_doc()
                                .selected_layer()
                                .unwrap()
                                .pixels
                                .iter()
                                .all(|&v| v == 0)
                        );
                    }
                }
            }
        }
    });
}

#[test]
fn recording_keeps_all_committed_ink_across_presenter_pulls() {
    use misa_rin_formats::timelapse::{reconstruct_frame_rgba, scan_frame_stream};
    with_canvas(512, 128, |shared| {
        let mut lock = shared.lock().unwrap();
        let core = &mut *lock;
        let mut buf = vec![0u8; 512 * 128 * 4];
        let doc_id = core.active_doc().id.clone();
        core.timelapse.docs.get_mut(&doc_id).unwrap().embed_in_rin = true;
        for (pct, y) in [(0, 24.0), (20, 48.0), (52, 72.0), (100, 96.0)] {
            core.prefs.stroke_stabilizer_strength = pct as f64 / 100.0;
            core.prefs.streamline_strength = 0.0;
            core.prefs.simulate_pen_pressure = false;
            core.write_canvas_dirty_bgra(Some(&mut buf), true);
            Input::Pen.send(core, POINTER_DOWN, 16.0, y, 0.0);
            for i in 1..=120 {
                Input::Pen.send(core, POINTER_MOVE, 16.0 + i as f64 * 4.0, y, i as f64 * 4.0);
                core.write_canvas_dirty_bgra(Some(&mut buf), false);
            }
            Input::Pen.send(core, POINTER_UP, 496.0, y, 488.0);
            let bundle = core.timelapse.export_embedded_bundle(&doc_id).unwrap();
            let (header, frames) = scan_frame_stream(&bundle.frames_bytes).unwrap();
            let pixels =
                reconstruct_frame_rgba(&bundle.frames_bytes, &header, &frames, frames.len() - 1)
                    .unwrap();
            assert_eq!((header.frame_width, header.frame_height), (512, 128));
            core.active_doc_mut().ensure_composite_cache_rgba();
            let expected = &core.active_doc().composite_cache_rgba;
            assert_eq!(pixels.len(), expected.len());
            let missed = pixels
                .chunks_exact(4)
                .zip(expected.chunks_exact(4))
                .filter(|(a, b)| a != b)
                .count();
            assert_eq!(missed, 0, "missing ink in recording at {pct}%");
        }
    });
}

#[test]
fn virtual_preview_reaches_the_contact_across_pixel_boundaries() {
    with_canvas(96, 64, |shared| {
        let mut core = shared.lock().unwrap();
        core.prefs.simulate_pen_pressure = true;
        let mut buf = vec![0; 96 * 64 * 4];
        let mut t = 0.0;
        for pct in [0, 4, 20, 52, 100] {
            core.prefs.stroke_stabilizer_strength = pct as f64 / 100.0;
            for stream in [0.0, 1.0] {
                core.prefs.streamline_strength = stream;
                for aa in [0, 1, 4, 9] {
                    core.prefs.pen_antialias_level = aa;
                    for (x, y) in [(16.0, 32.0), (16.25, 32.5), (16.5, 32.25), (16.99, 32.99)] {
                        for dx in [0.1, 0.75, 32.0] {
                            for (kind, xx) in [
                                (POINTER_DOWN, x),
                                (POINTER_MOVE, x + dx),
                                (POINTER_CANCEL, x + dx),
                            ] {
                                t += 4.0;
                                Input::Virtual.send(&mut core, kind, xx, y, t);
                                assert_eq!(core.write_canvas_dirty_bgra(Some(&mut buf), true).0, 2);
                                if kind == POINTER_CANCEL {
                                    assert!(buf.iter().all(|&c| c == 255));
                                    continue;
                                }
                                let expected_xx = if kind == POINTER_MOVE && pct > 0 {
                                    let mut stab = StrokeStabilizer::new();
                                    stab.start(Point2::new(x, y));
                                    stab.filter_with_raw_strength(
                                        Point2::new(xx, y),
                                        pct as f64 / 100.0,
                                    )
                                    .x
                                } else {
                                    xx
                                };
                                let covered = |i: usize| {
                                    (y as usize - 1..=y as usize + 1)
                                        .any(|row| buf[(96 * row + i) * 4] < 255)
                                };
                                let context = || {
                                    format!(
                                        "{pct}% stream={stream} aa={aa} ({x},{y}) to {xx} (expected {expected_xx:.2}) kind={kind}"
                                    )
                                };
                                assert!(
                                    (expected_xx as usize - 1..=expected_xx as usize + 1)
                                        .any(covered),
                                    "no live tip at {}",
                                    context()
                                );
                                if kind == POINTER_MOVE && dx == 32.0 {
                                    // An isolated cap separated from the stroke also fails.
                                    assert!(
                                        (x as usize + 1..expected_xx as usize).all(covered),
                                        "gap at {}",
                                        context()
                                    );
                                }
                            }
                            t += 60.0;
                        }
                    }
                }
            }
        }
        assert!(!core.active_doc_mut().undo(1));
    });
}

#[test]
fn light_tablet_contact_survives_movement_before_full_pressure() {
    with_canvas(96, 64, |shared| {
        let mut core = shared.lock().unwrap();
        let mut buf = vec![0; 96 * 64 * 4];
        let mut t = 0.0;
        for pct in [0, 20, 52, 100] {
            core.prefs.stroke_stabilizer_strength = pct as f64 / 100.0;
            for stream in [0.0, 1.0] {
                core.prefs.streamline_strength = stream;
                for pressure in [0.0, 0.002, 0.01, 0.05, 0.12] {
                    let mut stab = StrokeStabilizer::new();
                    for (kind, x, p) in [
                        (POINTER_DOWN, 16.0, pressure),
                        (POINTER_MOVE, 48.0, pressure),
                        (POINTER_MOVE, 64.0, 0.72),
                        (POINTER_CANCEL, 64.0, 0.0),
                    ] {
                        t += 4.0;
                        core.handle_pointer_event(kind, x, 32.0, p, 0.0, 0.0, DEVICE_STYLUS, 0, t);
                        assert_eq!(core.write_canvas_dirty_bgra(Some(&mut buf), true).0, 2);
                        if kind == POINTER_CANCEL {
                            assert!(buf.iter().all(|&c| c == 255));
                            continue;
                        }
                        let expected_x = if kind == POINTER_DOWN {
                            stab.start(Point2::new(x, 32.0));
                            x
                        } else {
                            stab.filter_with_raw_strength(Point2::new(x, 32.0), pct as f64 / 100.0)
                                .x
                        };
                        let live = (31..=33).any(|row| {
                            (expected_x as usize - 1..=expected_x as usize + 1)
                                .any(|i| buf[(96 * row + i) * 4] < 255)
                        });
                        assert!(
                            live,
                            "no contact at {pct}% stream={stream} p={pressure} x={x} (expected {expected_x:.2})"
                        );
                    }
                    t += 60.0;
                }
            }
        }
        assert!(!core.active_doc_mut().undo(1));
    });
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn painting_a_shared_layer_preserves_frames_history_and_the_snapshot() {
    use misa_rin_formats::brush_library::BrushShape;
    use std::sync::Arc;
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Tip {
        Round,
        Pixel,
        Square,
        Hollow,
        Cutout,
        Smear,
        Dull,
        Overlay,
        Mix,
    }
    use Tip::*;
    // Keep the background copy queued so even the first release exercises
    // unresolved rows. Commit may not wait for a task on this same pool.
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    with_canvas(1024, 1024, |shared| {
        pool.install(|| {
            let mut core = shared.lock().unwrap();
            let mut bgra = vec![0u8; 1024 * 1024 * 4];
            let mut t = 100.0;
            let initial = 0x8076_cd19;
            for (input, erase, pct, flow, cancel, tip) in [
                (Input::Pen, false, 52, false, false, Round),
                (Input::Pen, true, 100, true, false, Round),
                (Input::ZeroDown, false, 20, false, true, Round),
                (Input::Mouse, false, 0, false, false, Round),
                (Input::Virtual, false, 4, false, false, Round),
                (Input::Pen, false, 52, true, false, Pixel),
                (Input::Mouse, false, 0, false, false, Square),
                (Input::Pen, false, 100, false, true, Square),
                (Input::Pen, false, 52, false, false, Hollow),
                (Input::Pen, false, 52, true, false, Cutout),
                (Input::Mouse, false, 0, false, true, Cutout),
                (Input::Pen, false, 52, true, false, Smear),
                (Input::Pen, false, 20, false, true, Dull),
                (Input::Pen, false, 20, false, false, Overlay),
                (Input::Mouse, false, 52, true, false, Mix),
            ] {
                core.active_tool = if erase {
                    CanvasTool::Eraser
                } else {
                    CanvasTool::Pen
                };
                core.prefs.stroke_stabilizer_strength = pct as f64 / 100.0;
                core.prefs.streamline_strength = if flow { 1.0 } else { 0.0 };
                core.prefs.simulate_pen_pressure = matches!(input, Input::Virtual);
                let mut preset = core.active_brush_preset();
                preset.paint_mode = u32::from(matches!(input, Input::Mouse | Input::Virtual));
                preset.snap_to_pixel = matches!(tip, Pixel | Square);
                preset.shape = if tip == Square {
                    BrushShape::Square
                } else {
                    BrushShape::Circle
                };
                preset.hollow_enabled = matches!(tip, Hollow | Cutout);
                preset.hollow_ratio = 0.53;
                preset.hollow_erase_occluded_parts = tip == Cutout;
                preset.smudge_enabled = matches!(tip, Smear | Dull | Overlay | Mix);
                preset.smudge_rate = 0.63;
                preset.smudge_overlay = matches!(tip, Overlay | Mix);
                preset.smudge_dulling = matches!(tip, Dull | Mix);
                preset.color_rate = 0.48;
                core.brush_library.save_preset(preset).unwrap();
                let params = core.effective_brush_draw_params();
                assert_eq!(params.snap_to_pixel, matches!(tip, Pixel | Square));
                assert_eq!(
                    params.is_hollow_active(erase),
                    matches!(tip, Hollow | Cutout)
                );
                let mut reference = None;
                for held in [false, true] {
                    let doc = core.active_doc_mut();
                    let i = doc.selected_layer_index().unwrap();
                    doc.layers[i].set_pixels_owned(vec![initial; 1024 * 1024]);
                    doc.layers[i].alpha_lock = matches!(tip, Square | Hollow);
                    doc.selection_mask = matches!(tip, Square | Cutout).then(|| {
                        Arc::new(
                            (0..1024 * 1024)
                                .map(|i| if i % 13 == 1 { 0 } else { 255 })
                                .collect(),
                        )
                    });
                    doc.mark_changed(false);
                    let snapshot = held.then(|| doc.layers[i].pixels.clone());
                    assert_eq!(core.write_canvas_dirty_bgra(Some(&mut bgra), false).0, 2);
                    let mut frames = Vec::new();
                    let mut stable = Vec::new();
                    for (kind, x, y) in [
                        (POINTER_DOWN, 61., 62.),
                        (POINTER_MOVE, 79., 67.),
                        (POINTER_MOVE, 109., 54.),
                        (POINTER_MOVE, 134., 67.),
                        (if cancel { POINTER_CANCEL } else { POINTER_UP }, 138., 67.),
                    ] {
                        // Exclude the wall-clock-dependent extrapolated tip.
                        t += 48.;
                        let x = if matches!(tip, Square | Overlay) {
                            x + 884.
                        } else {
                            x
                        };
                        let y = if tip == Mix { y - 54. } else { y };
                        input.send(&mut core, kind, x, y, t);
                        let (status, _, _, ox, oy, w, h) =
                            core.write_canvas_dirty_bgra(Some(&mut bgra), false);
                        assert!(status >= 0);
                        let patch = bgra[..(w * h * 4) as usize].to_vec();
                        frames.push(((status, ox, oy, w, h), patch));
                        if kind == POINTER_DOWN {
                            assert!(status > 0);
                            if let Some(pixels) = &snapshot {
                                assert!(Arc::ptr_eq(pixels, &core.active_doc().layers[i].pixels));
                            }
                        }
                        if kind == POINTER_MOVE && (y == 54. || y == 0.) {
                            let snap = core.active_doc().capture_snapshot();
                            stable = snap.layers[i].pixels.to_vec();
                            if matches!(input, Input::Mouse) {
                                let saved = core.active_doc_mut().to_project_document();
                                assert!(
                                    saved.layers[i].bitmap.as_ref().unwrap()
                                        == &misa_rin_formats::blend::argb_to_rgba(&stable)
                                );
                            }
                        }
                    }
                    let doc = core.active_doc_mut();
                    let stroke = doc.layers[i].pixels.to_vec();
                    if let Some((expected, expected_stable, pixels)) = &reference {
                        assert!(
                            expected_stable == &stable,
                            "snapshot mismatch {input:?} {tip:?}"
                        );
                        assert!(
                            expected == &frames,
                            "frame mismatch {input:?} {tip:?} {pct}%"
                        );
                        assert!(
                            pixels == &stroke,
                            "final ink mismatch {input:?} {tip:?} {pct}%"
                        );
                    } else {
                        reference = Some((frames, stable, stroke.clone()));
                    }
                    assert_eq!(doc.undo(10), !cancel);
                    assert!(doc.layers[i].pixels.iter().all(|&v| v == initial));
                    if !cancel {
                        assert!(stroke.iter().any(|&v| v != initial));
                        assert!(doc.redo(10));
                        assert!(doc.layers[i].pixels.as_ref() == &stroke);
                        assert!(doc.undo(10));
                    }
                    if let Some(snapshot) = snapshot {
                        assert!(snapshot.iter().all(|&v| v == initial));
                    }
                    assert!(!doc.undo(10));
                    t += 1000.;
                }
            }
        });
    });
}

#[test]
fn hollow_virtual_strokes_preserve_intersections_undo_and_cancel_across_previews() {
    with_canvas(192, 128, |shared| {
        let mut core = shared.lock().unwrap();
        core.prefs.simulate_pen_pressure = true;
        core.prefs.stroke_stabilizer_strength = 0.52;
        core.prefs.streamline_strength = 1.0;
        let mut preset = core.active_brush_preset();
        preset.hollow_enabled = true;
        preset.hollow_ratio = 0.46;
        let mut buf = vec![0; 192 * 128 * 4];
        let mut t = 0.0;
        for erase in [false, true] {
            preset.hollow_erase_occluded_parts = erase;
            core.brush_library.save_preset(preset.clone()).unwrap();
            assert!(core.effective_brush_draw_params().is_hollow_active(false));
            let doc = core.active_doc_mut();
            let idx = doc.selected_layer_index().unwrap();
            doc.layers[idx].set_pixels_owned(vec![0xaabbee11; 192 * 128]);
            doc.mark_changed(false);
            let base = doc.layers[idx].pixels.clone();
            let mut expected = None;
            for (pull, finish) in [
                (false, POINTER_UP),
                (true, POINTER_CANCEL),
                (true, POINTER_UP),
            ] {
                core.write_canvas_dirty_bgra(Some(&mut buf), true);
                for i in 0..=33 {
                    let a = (i.min(32) as f64) * std::f64::consts::TAU / 32.0;
                    let kind = match i {
                        0 => POINTER_DOWN,
                        33 => finish,
                        _ => POINTER_MOVE,
                    };
                    t += 4.0;
                    Input::Virtual.send(
                        &mut core,
                        kind,
                        96.5 + 72.0 * a.sin(),
                        64.5 + 41.0 * (2.0 * a).sin(),
                        t,
                    );
                    if pull {
                        let (status, ..) = core.write_canvas_dirty_bgra(Some(&mut buf), false);
                        if i == 0 {
                            assert!(status > 0);
                        }
                    }
                }
                let doc = core.active_doc_mut();
                if finish == POINTER_UP {
                    let saved = doc.layers[idx].pixels.clone();
                    assert!(saved != base);
                    if let Some(previous) = &expected {
                        assert!(previous == &saved);
                    }
                    assert!(doc.undo(10));
                    assert!(doc.layers[idx].pixels == base);
                    assert!(doc.redo(10));
                    assert!(doc.layers[idx].pixels == saved);
                    assert!(doc.undo(10));
                    expected = Some(saved);
                }
                assert!(doc.layers[idx].pixels == base);
                assert!(!doc.undo(10));
                t += 1000.0;
            }
        }
    });
}

#[test]
fn repeated_packet_ticks_render_the_same_at_different_clock_origins() {
    with_canvas(520, 96, |shared| {
        let mut state = shared.lock().unwrap();
        let core = &mut *state;
        core.active_doc_mut().view_zoom = 1.0 / 1.5;
        for (pct, flow) in [(0, false), (0, true), (20, false), (52, true), (100, true)] {
            core.prefs.stroke_stabilizer_strength = pct as f64 / 100.;
            core.prefs.streamline_strength = if flow { 1.0 } else { 0.0 };
            let mut reference = None;
            for origin in [0u64, 4_582_008, u32::MAX as u64 - 100, 1_766_242_957_000] {
                for i in 0..=241 {
                    let j = i.min(240);
                    let angle = std::f64::consts::TAU * j as f64 / 20.;
                    // Reproduce a 1.5x display's single-precision DIP coordinates
                    // and multiple packets within the same 15.625 ms tick.
                    let x = ((1040 + j * 2) as f64 / 1.5) as f32 as f64;
                    let y = ((720. + (3. * angle.sin()).round()) / 1.5) as f32 as f64;
                    let dt = if i == 0 {
                        0
                    } else {
                        (80 + 5 * i) * 8 / 125 * 125 / 8
                    };
                    let phase = match i {
                        0 => POINTER_DOWN,
                        241 => POINTER_UP,
                        _ => POINTER_MOVE,
                    };
                    core.handle_pointer_event(
                        phase,
                        (x - 1280. / 1.5) * 1.5 + 260.,
                        (y - 480.) * 1.5 + 48.,
                        if i == 241 { 0. } else { 740. / 1024. },
                        0.,
                        0.,
                        DEVICE_STYLUS,
                        0,
                        (origin + dt) as f64,
                    );
                }
                let layer = core.active_doc().selected_layer().unwrap();
                assert!(layer.pixels.iter().any(|&v| v != 0));
                if let Some(expected) = &reference {
                    assert!(
                        layer.pixels.as_ref() == expected,
                        "{pct}% flow={flow} origin={origin}"
                    );
                } else {
                    reference = Some(layer.pixels.to_vec());
                }
                assert!(core.active_doc_mut().undo(10));
            }
        }
    });
}
