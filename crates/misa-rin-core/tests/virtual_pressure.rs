//! Replay a position-only stroke through the regular stylus input API and
//! compare the resulting layer, including all pressure and brush processing.
use misa_rin_core::{
    core_state::{
        CoreState, DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_TOUCH, POINTER_CANCEL, POINTER_DOWN,
        POINTER_MOVE, POINTER_UP,
    },
    document::LiveDocument,
};
use misa_rin_creative::{Point2, VirtualPressure};
use misa_rin_formats::preferences::StrokePressureProfile;
use misa_rin_protocol::misarin::CanvasTool;

const W: usize = 256;
const H: usize = 112;
const PATH: &[(f64, f64, f64)] = &[
    (24.0, 82.0, 0.0),
    (27.0, 80.0, 95.0),
    (34.0, 76.0, 110.0),
    (40.0, 72.0, 120.0),
    (50.0, 64.0, 129.0),
    (71.0, 51.0, 138.0),
    (94.0, 38.0, 147.0),
    (130.0, 32.0, 156.0),
    (173.0, 33.0, 165.0),
    (206.0, 42.0, 174.0),
    (223.0, 58.0, 183.0),
    (223.0, 58.0, 283.0),
];

#[derive(Clone, Copy)]
struct Event {
    kind: u32,
    device: u32,
    x: f64,
    y: f64,
    ms: f64,
    pressure: f64,
}

fn input(path: &[(f64, f64, f64)], device: u32) -> Vec<Event> {
    path.iter()
        .enumerate()
        .map(|(i, &(x, y, ms))| Event {
            kind: if i == 0 {
                POINTER_DOWN
            } else if i + 1 == path.len() {
                POINTER_UP
            } else {
                POINTER_MOVE
            },
            device,
            x,
            y,
            ms,
            pressure: if device == DEVICE_TOUCH { 0.5 } else { 1.0 },
        })
        .collect()
}

fn tablet_events(path: &[(f64, f64, f64)]) -> Vec<Event> {
    let mut pen = VirtualPressure::new(Point2::new(path[0].0, path[0].1), path[0].2, 1.0);
    let mut events = vec![];
    for mut e in input(path, DEVICE_STYLUS) {
        e.pressure = 0.0;
        if e.kind != POINTER_DOWN {
            let (contact, p) = pen.sample(Point2::new(e.x, e.y), e.ms, e.kind == POINTER_UP);
            for c in contact {
                events.push(Event {
                    kind: POINTER_MOVE,
                    x: c.position.x,
                    y: c.position.y,
                    ms: c.timestamp_ms,
                    pressure: c.pressure,
                    ..e
                });
            }
            if e.kind == POINTER_MOVE {
                // The estimator keeps recent raw contacts until the lift is known.
                continue;
            }
            e.pressure = p;
        }
        events.push(e);
    }
    events
}

fn with_brush(test: impl FnOnce(&mut CoreState)) {
    let dir = std::env::temp_dir().join(format!(
        "misarin-pressure-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut core = CoreState::initialize(Some(dir.clone()));
    core.brush_library.select_preset("pen");
    core.active_tool = CanvasTool::Pen;
    core.prefs.pen_stroke_width = 32.0;
    core.prefs.eraser_stroke_width = 32.0;
    core.prefs.primary_color = 0xff00_0000;
    core.prefs.stylus_pressure_enabled = true;
    core.prefs.touch_drawing_enabled = true;
    core.prefs.simulate_pen_pressure = true;
    core.prefs.streamline_strength = 0.0;
    core.prefs.stroke_stabilizer_strength = 0.0;
    test(&mut core);
    drop(core);
    let _ = std::fs::remove_dir_all(dir);
}

fn draw(core: &mut CoreState, events: &[Event]) -> Vec<u32> {
    let mut doc = LiveDocument::new("pressure", W as u32, H as u32, 0xffff_ffff);
    doc.view_zoom = 1.0;
    if core.active_tool == CanvasTool::Eraser {
        doc.selected_layer_mut()
            .unwrap()
            .pixels_mut()
            .fill(0xff00_0000);
    }
    core.documents = vec![doc];
    core.active_doc_index = 0;
    for e in events {
        core.handle_pointer_event(e.kind, e.x, e.y, e.pressure, 0.0, 0.0, e.device, 0, e.ms);
    }
    assert!(core.active_doc().active_stroke.is_none());
    core.active_doc().selected_layer().unwrap().pixels.to_vec()
}

fn same_pixels(a: &[u32], b: &[u32]) {
    assert_eq!(a.iter().zip(b).filter(|(x, y)| x != y).count(), 0);
}

#[test]
fn raw_replay_matches_pen_and_eraser_pixel_for_pixel() {
    with_brush(|core| {
        for tool in [CanvasTool::Pen, CanvasTool::Eraser] {
            core.active_tool = tool;
            for (curve, stabilizer, streamline) in
                [(0.65, 0.0, 0.0), (1.45, 0.35, 0.0), (1.2, 0.0, 0.7)]
            {
                core.prefs.stylus_pressure_curve = curve;
                core.prefs.stroke_stabilizer_strength = stabilizer;
                core.prefs.streamline_strength = streamline;
                let tablet = tablet_events(PATH);
                core.prefs.simulate_pen_pressure = false;
                let expected = draw(core, &tablet);
                assert!(expected.iter().any(|&p| p != expected[0]));
                core.prefs.simulate_pen_pressure = true;
                same_pixels(&expected, &draw(core, &tablet));
                for device in [DEVICE_MOUSE, DEVICE_TOUCH] {
                    same_pixels(&expected, &draw(core, &input(PATH, device)));
                }
            }
        }
    });
}

#[test]
fn hold_and_flick_use_the_actual_contact_interval() {
    with_brush(|core| {
        let ink = |px: &[u32]| px.iter().filter(|&&p| p >> 24 > 16).count();
        let mut prev = 0;
        for ms in [6.0, 24.0, 60.0, 160.0] {
            let path = [(80.0, 56.0, 0.0), (80.0, 56.0, ms)];
            let px = draw(core, &input(&path, DEVICE_MOUSE));
            same_pixels(&px, &draw(core, &tablet_events(&path)));
            let count = ink(&px);
            assert!(count > prev, "{ms} ms, {count} pixels, previous {prev}");
            prev = count;
        }
        let flick = [(70.0, 56.0, 0.0), (135.0, 56.0, 8.0)];
        let px = draw(core, &input(&flick, DEVICE_MOUSE));
        same_pixels(&px, &draw(core, &tablet_events(&flick)));
        assert!(ink(&px) > 0);
        for row in px.chunks_exact(W) {
            assert!(row[..69].iter().chain(&row[136..]).all(|p| p >> 24 == 0));
        }
        let mut quick = PATH.to_vec();
        quick.last_mut().unwrap().2 = 187.0;
        for streamline in [0.0, 0.7] {
            core.prefs.streamline_strength = streamline;
            let tail = |px: &[u32]| {
                px.chunks_exact(W)
                    .map(|row| ink(&row[220..]))
                    .sum::<usize>()
            };
            assert!(
                tail(&draw(core, &input(PATH, DEVICE_MOUSE)))
                    > tail(&draw(core, &input(&quick, DEVICE_MOUSE))) + 50
            );
        }
    });
}

#[test]
fn cancel_legacy_profiles_and_device_policy_cannot_leak_pressure() {
    with_brush(|core| {
        let path = input(PATH, DEVICE_MOUSE);
        let expected = draw(core, &path);
        core.prefs.auto_sharp_peak_enabled = true;
        core.prefs.pen_pressure_profile = StrokePressureProfile::TaperCenter;
        same_pixels(&expected, &draw(core, &path));
        let mut cancelled = path.clone();
        cancelled.last_mut().unwrap().kind = POINTER_CANCEL;
        cancelled.extend(&path);
        same_pixels(&expected, &draw(core, &cancelled));
        core.prefs.touch_drawing_enabled = false;
        assert!(
            draw(core, &input(PATH, DEVICE_TOUCH))
                .iter()
                .all(|p| p >> 24 == 0)
        );
        core.prefs.simulate_pen_pressure = false;
        let plain = draw(core, &path);
        assert!(expected != plain);
        let mut slower = path;
        for e in &mut slower {
            e.ms *= 3.0;
        }
        same_pixels(&plain, &draw(core, &slower));
    });
}

#[test]
fn delayed_tablet_takes_over_and_keeps_its_last_reading() {
    with_brush(|core| {
        let mut events = input(PATH, DEVICE_STYLUS);
        for e in &mut events {
            e.pressure = if e.kind == POINTER_UP { 0.0 } else { 0.55 };
        }
        let expected = draw(core, &events);
        for i in [0, 5, events.len() - 1] {
            events[i].device = DEVICE_MOUSE;
            events[i].pressure = 1.0;
        }
        same_pixels(&expected, &draw(core, &events));
    });
}

#[test]
fn zero_pressure_mouse_down_promoted_to_pen_keeps_the_original_tip() {
    with_brush(|core| {
        core.prefs.simulate_pen_pressure = false;
        let mut events = input(
            &[
                (24., 56., 10.),
                (90., 56., 26.),
                (155., 56., 42.),
                (226., 56., 58.),
            ],
            DEVICE_STYLUS,
        );
        for (event, p) in events.iter_mut().zip([0.0, 0.74, 0.92, 0.0]) {
            event.pressure = p;
        }
        for streamline in [0.0, 1.0] {
            core.prefs.streamline_strength = streamline;
            events[0].device = DEVICE_STYLUS;
            let expected = draw(core, &events);
            events[0].device = DEVICE_MOUSE;
            same_pixels(&expected, &draw(core, &events));
            let mut mouse = events.clone();
            for event in &mut mouse {
                event.device = DEVICE_MOUSE;
                event.pressure = 0.0;
            }
            let full = draw(core, &mouse);
            assert_ne!(full, expected);
            for event in &mut mouse {
                event.pressure = 1.0;
            }
            same_pixels(&full, &draw(core, &mouse));
        }
    });
}

#[test]
fn recording_keeps_raw_pressure_and_same_position_contacts() {
    use misa_rin_formats::actions::ActionStepKind;
    use misa_rin_protocol::misarin::ActionLabelColor;
    with_brush(|core| {
        core.prefs.stylus_pressure_curve = 1.7;
        core.actions.library.allow_tool_recording = true;
        let id = core
            .actions
            .create_action("", "笔压回放", "", ActionLabelColor::None, true)
            .unwrap();
        draw(core, &input(PATH, DEVICE_MOUSE));
        let action = core.actions.find_action(&id).unwrap();
        let ActionStepKind::BrushStroke { points, .. } = &action.steps[0].kind else {
            panic!("expected a recorded stroke");
        };
        let expected = tablet_events(PATH);
        assert_eq!(points.len(), expected.len());
        let mut ms = 0.0;
        for (point, e) in points.iter().zip(expected) {
            ms += point.dt_ms;
            assert_eq!((point.x, point.y, ms), (e.x, e.y, e.ms));
            assert!((point.pressure - e.pressure).abs() < 1e-9);
        }
    });
}

#[test]
fn moving_then_releasing_tapers_both_tips_in_the_rendered_layer() {
    with_brush(|core| {
        // A button-up frequently reports the exact last dragged position.
        // Include a slow start, a constant-speed middle, then deceleration.
        for (n, streamline, stabilizer, eased) in [
            (14, 0.0, 0.0, false),
            (28, 1.0, 0.0, false),
            (55, 1.0, 0.0, true),
            (28, 0.0, 0.35, true),
        ] {
            core.prefs.streamline_strength = streamline;
            core.prefs.stroke_stabilizer_strength = stabilizer;
            let mut path: Vec<_> = (0..=n)
                .map(|i| {
                    let u = i as f64 / n as f64;
                    let s = if eased {
                        0.5 - 0.5 * (std::f64::consts::PI * u).cos()
                    } else {
                        u
                    };
                    (
                        24.0 + s * 208.0,
                        56.0,
                        if i == 0 { 0.0 } else { 23.0 + 245.0 * u },
                    )
                })
                .collect();
            path.push((232.0, 56.0, 291.0));
            let img = draw(core, &input(&path, DEVICE_MOUSE));
            same_pixels(&img, &draw(core, &tablet_events(&path)));
            let width = |x: usize| img.chunks_exact(W).filter(|row| row[x] >> 24 >= 32).count();
            let middle = width(128);
            let (a, b) = (width(28), width(227));
            assert!(
                middle >= 10 && a <= 4 && b <= 4,
                "{n} moves, width at start/middle/end: {a}/{middle}/{b}"
            );
            assert!(width(60) > a && width(196) > b);
            for row in img.chunks_exact(W) {
                assert!(row[..23].iter().chain(&row[233..]).all(|p| p >> 24 == 0));
            }
            // Dwell deliberately at each end of this same path.
            for p in &mut path[1..] {
                p.2 += 150.0;
            }
            path.last_mut().unwrap().2 += 150.0;
            let held = draw(core, &input(&path, DEVICE_MOUSE));
            for x in [28usize, 227] {
                let heavy = held
                    .chunks_exact(W)
                    .filter(|row| row[x] >> 24 >= 32)
                    .count();
                assert!(
                    heavy > width(x) + 8,
                    "{n} moves, held width at {x} was {heavy}"
                );
            }
        }
    });
}

#[test]
fn live_tail_is_visible_reversible_and_does_not_accumulate_ink() {
    with_brush(|core| {
        for (streamline, stabilizer) in [(1.0, 0.0), (0.0, 0.0), (0.0, 0.35)] {
            core.prefs.streamline_strength = streamline;
            core.prefs.stroke_stabilizer_strength = stabilizer;
            let mut path: Vec<_> = (0..=40)
                .map(|i| (24.0 + 5.0 * i as f64, 56.0, 8.0 * i as f64))
                .collect();
            path.push((224.0, 56.0, 336.0));
            let events = input(&path, DEVICE_MOUSE);
            let expected = draw(core, &events);
            draw(core, &[]);
            let mut pixels = vec![0u8; W * H * 4];
            for (i, e) in events.iter().enumerate() {
                core.handle_pointer_event(
                    e.kind, e.x, e.y, e.pressure, 0.0, 0.0, e.device, 0, e.ms,
                );
                let saved = core.active_doc().selected_layer().unwrap().pixels.to_vec();
                let revision = core.active_doc().revision;
                core.write_canvas_dirty_bgra(Some(&mut pixels), true);
                let frame = pixels.clone();
                core.write_canvas_dirty_bgra(Some(&mut pixels), true);
                assert!(pixels == frame, "repeated frame pull changed the ink");
                same_pixels(&saved, &core.active_doc().selected_layer().unwrap().pixels);
                assert_eq!(core.active_doc().revision, revision);
                if i == 10 {
                    // A 50 px stroke lies entirely inside the provisional input window.
                    assert!(saved.iter().all(|p| p >> 24 == 0));
                    assert!(frame.chunks_exact(4).any(|px| px[0] < 128));
                }
            }
            same_pixels(
                &expected,
                &core.active_doc().selected_layer().unwrap().pixels,
            );
            assert!(core.active_doc_mut().undo(10));
            assert!(
                core.active_doc()
                    .selected_layer()
                    .unwrap()
                    .pixels
                    .iter()
                    .all(|px| px >> 24 == 0)
            );
            assert!(core.active_doc_mut().redo(10));
            same_pixels(
                &expected,
                &core.active_doc().selected_layer().unwrap().pixels,
            );
        }
    });
}
