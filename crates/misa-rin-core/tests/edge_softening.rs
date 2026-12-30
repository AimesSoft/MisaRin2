//! Compare the actual built-in brush presets at identical positions and
//! pressures. Only the test has the original pencil image as a reference.
use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
    document::{apply_filter_pixels, compute_filter_full_preview, filter_fast_preview_dimensions},
};
use misa_rin_formats::export::{
    ExportOptions, apply_edge_softening_argb, apply_edge_softening_rgba, decode_bitmap_image,
    export_document,
};
use misa_rin_protocol::misarin::{
    CanvasCommands, CanvasTool, Engine, FilterKind, WorkspaceCommands,
};
use std::{
    fs,
    time::{Duration, Instant},
};

fn with_canvas(tag: &str, w: u32, h: u32, run: impl FnOnce(&mut MisaRinEngine)) {
    let path =
        std::env::temp_dir().join(format!("misarin-edge-{tag}-{w}-{h}-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(path.clone()));
        engine
            .new_canvas_with_options("边缘柔化".into(), i64::from(w), i64::from(h), 0)
            .unwrap();
        run(&mut engine);
    }
    let _ = fs::remove_dir_all(path);
}

fn pixels(engine: &MisaRinEngine) -> Vec<u32> {
    engine
        .shared_core()
        .lock()
        .unwrap()
        .active_doc()
        .selected_layer()
        .unwrap()
        .pixels
        .to_vec()
}

fn draw(
    brush: &str,
    w: u32,
    h: u32,
    sizes: &[f64],
    trajectory: impl Fn(usize, f64) -> (f64, f64, f64),
) -> Vec<u32> {
    let mut out = Vec::new();
    with_canvas(brush, w, h, |engine| {
        engine.select_tool(CanvasTool::Pen).unwrap();
        engine.select_brush(brush.into()).unwrap();
        engine.set_primary_color_argb(0xff00_0000).unwrap();
        engine.set_streamline_strength(0.).unwrap();
        let shared = engine.shared_core();
        {
            let mut core = shared.lock().unwrap();
            core.prefs.stroke_stabilizer_strength = 0.;
            core.prefs.simulate_pen_pressure = false;
            core.active_doc_mut().view_zoom = 1.;
        }
        let mut time = 100.;
        for (j, &size) in sizes.iter().enumerate() {
            engine.set_pen_size(size).unwrap();
            let mut core = shared.lock().unwrap();
            for k in 0..=89 {
                let t = f64::from(k.min(88)) / 88.;
                let (x, y, pressure) = trajectory(j, t);
                let event = match k {
                    0 => POINTER_DOWN,
                    89 => POINTER_UP,
                    _ => POINTER_MOVE,
                };
                let pressure = if k == 89 { 0. } else { pressure };
                let _ = core.handle_pointer_event(
                    event,
                    x,
                    y,
                    pressure,
                    0.,
                    0.,
                    DEVICE_STYLUS,
                    0,
                    time,
                );
                time += 4.;
            }
            time += 150.;
        }
        out = pixels(engine);
    });
    out
}

// Only boundary pixels contribute. A large empty margin must not inflate
// the apparent quality. Separately compare total integrated stroke opacity.
fn error(src: &[u32], out: &[u32], reference: &[u32], w: usize) -> (f64, f64) {
    let mut n = 0;
    let mut sum = 0u64;
    let mut mass = 0u64;
    let mut expected = 0u64;
    for (i, &p) in src.iter().enumerate() {
        let (a, b) = (out[i] >> 24, reference[i] >> 24);
        let x = i % w;
        let y = i / w;
        if (1..255).contains(&b)
            || (y.saturating_sub(1)..=(y + 1).min(src.len() / w - 1)).any(|j| {
                src[j * w + x.saturating_sub(1)..=j * w + (x + 1).min(w - 1)]
                    .iter()
                    .any(|&q| q != p)
            })
        {
            sum += u64::from(a.abs_diff(b));
            n += 1;
        }
        mass += u64::from(a);
        expected += u64::from(b);
    }
    assert!(n > 5000 && expected > 0);
    (sum as f64 / n as f64, mass as f64 / expected as f64 - 1.)
}

#[test]
fn cel_and_extracted_ink_approach_the_original_pencil() {
    let (w, h) = (392, 348);
    let sizes = [2., 3., 4., 5., 6., 2.5, 3.5, 7.].repeat(3);
    let path = |j: usize, t: f64| {
        let col = (j % 2) as f64;
        let row = (j / 2) as f64;
        let x = 9.7 + col * 196. + 174. * t;
        let y = 16.3 + row * 28. + (t * 5.5 + row * 0.8).sin() * 10. + (t - 0.5) * col * 16.;
        let pressure = 0.15 + 0.84 * (t * std::f64::consts::PI).sin().sqrt();
        (x, y, pressure)
    };
    let pencil = draw("pencil", w, h, &sizes, path);
    let cel = draw("cel", w, h, &sizes, path);
    compare_to_pencil(w, h, pencil, cel);
}

#[test]
fn broad_tapers_and_round_caps_use_a_diameter_dependent_transition() {
    let (w, h) = (637, 624);
    let sizes = [11., 14., 17., 20., 24., 28., 32., 36., 42., 50.];
    let path = |j: usize, t: f64| {
        let x = 35.3 + 565.2 * t;
        let y = 31.2 + 62.4 * j as f64 + (t * 6.9 - 0.8).sin() * 5.9;
        let pressure = if j % 2 == 0 {
            1.
        } else {
            0.13 + 0.87 * (t * std::f64::consts::PI).sin().sqrt()
        };
        (x, y, pressure)
    };
    let pencil = draw("pencil", w, h, &sizes, path);
    let cel = draw("cel", w, h, &sizes, path);
    compare_to_pencil(w, h, pencil, cel);
}

fn compare_to_pencil(w: u32, h: u32, pencil: Vec<u32>, cel: Vec<u32>) {
    assert!(cel.iter().all(|&c| matches!(c >> 24, 0 | 255)));
    assert!(pencil.iter().any(|&c| (1..255).contains(&(c >> 24))));
    let mut doc = misa_rin_core::document::LiveDocument::new("提取线稿", w, h, 0);
    let extract = doc
        .begin_filter_session(FilterKind::ScanPaperDrawing)
        .unwrap();
    let white: Vec<_> = pencil
        .iter()
        .map(|&c| 0xff00_0000 | (255 - (c >> 24)) * 0x10101)
        .collect();
    let scanned = apply_filter_pixels(&white, w, h, &extract);
    let transparent = apply_filter_pixels(&pencil, w, h, &extract);
    assert_ne!(scanned, transparent);
    doc.cancel_filter();
    let session = doc.begin_filter_session(FilterKind::EdgeSoftening).unwrap();
    assert_eq!(session.edge_softening_level, 1);
    assert_eq!(apply_filter_pixels(&pencil, w, h, &session), pencil);
    for (name, src) in [("cel", cel), ("scan", scanned), ("alpha", transparent)] {
        let out = apply_filter_pixels(&src, w, h, &session);
        let twice = apply_filter_pixels(&out, w, h, &session);
        let repeat = twice.iter().zip(&out).filter(|(p, q)| p != q).count();
        assert_eq!(repeat, 0, "{name} changed on second pass");
        let (before, _) = error(&src, &src, &pencil, w as usize);
        let (after, mass) = error(&src, &out, &pencil, w as usize);
        eprintln!("{name} MAE {before:.3} -> {after:.3}, mass {mass:+.4}");
        assert!(
            after < before * 0.62 && mass.abs() < 0.15,
            "{name} MAE {after:.2} mass {mass:+.4}"
        );
    }
}

#[test]
fn preview_selection_commit_and_export_use_identical_native_pixels() {
    let (w, h) = (973, 467);
    with_canvas("filter", w, h, |engine| {
        let (original, project) = {
            let core = engine.shared_core();
            let mut guard = core.lock().unwrap();
            let doc = guard.active_doc_mut();
            let index = doc.selected_layer_index().unwrap();
            for (i, p) in doc.layers[index].pixels_mut().iter_mut().enumerate() {
                let x = i as u32 % w;
                let y = i as u32 / w;
                if y.abs_diff(8 + x * 3 / 7) <= 2 {
                    *p = 0xff1b_4791;
                }
            }
            doc.mark_changed(true);
            (doc.layers[index].pixels.to_vec(), doc.to_project_document())
        };
        engine.wake();
        engine.begin_filter(FilterKind::EdgeSoftening).unwrap();
        let mut session = engine.state().filter_session.clone();
        assert_eq!(session.edge_softening_level, 1);
        let mask: Vec<_> = (0..w * h)
            .map(|i| if (i % w) < w / 2 { 255 } else { 0 })
            .collect();
        let rgba = |p: &[u32]| {
            p.iter()
                .flat_map(|p| p.rotate_left(8).to_be_bytes())
                .collect::<Vec<_>>()
        };
        let defaults = ExportOptions::default();
        assert!(!defaults.edge_softening_enabled);
        assert_eq!(defaults.edge_softening_level, 1);
        let check_png = |options: &ExportOptions, target: &[u32]| {
            let png = export_document(&project, options).unwrap();
            let decoded = decode_bitmap_image(&png).unwrap();
            assert_eq!((decoded.width, decoded.height), (w, h));
            assert!(
                decoded.rgba == rgba(target),
                "PNG mismatch at level {}",
                options.edge_softening_level
            );
        };
        check_png(&defaults, &original);
        // Reverse direction several times. Each preview must start from the
        // backup, including after returning to zero or changing a pending job.
        for level in [1, 9, 2, 8, 3, 0, 4, 7, 5, 6] {
            if level != 1 {
                engine.set_filter_params(0., 0., 0., level).unwrap();
            }
            session.edge_softening_level = level;
            assert!(filter_fast_preview_dimensions(w, h, &session).is_none());
            let expected = apply_filter_pixels(&original, w, h, &session);
            assert_eq!(expected != original, level != 0);
            let start = Instant::now();
            while engine.state().filter_session.is_preview_pending {
                engine.wake();
                assert!(start.elapsed() < Duration::from_secs(10));
                std::thread::yield_now();
            }
            assert!(pixels(engine) == expected, "preview at level {level}");
            let (selected, _) =
                compute_filter_full_preview(&original, w, h, &session, None, Some(&mask));
            for i in 0..mask.len() {
                assert_eq!(
                    selected[i],
                    if mask[i] == 0 {
                        original[i]
                    } else {
                        expected[i]
                    }
                );
            }
            let level = level as u32;
            assert!(apply_edge_softening_argb(original.clone(), w, h, level) == expected);
            assert!(apply_edge_softening_rgba(&rgba(&original), w, h, level) == rgba(&expected));
            check_png(
                &ExportOptions {
                    edge_softening_enabled: true,
                    edge_softening_level: level,
                    ..Default::default()
                },
                &expected,
            );
        }
        engine.cancel_filter().unwrap();
        assert_eq!(pixels(engine), original);
        for level in [1, 9] {
            session.edge_softening_level = level;
            let expected = apply_filter_pixels(&original, w, h, &session);
            engine.begin_filter(FilterKind::EdgeSoftening).unwrap();
            engine.set_filter_params(0., 0., 0., 0).unwrap();
            assert_eq!(pixels(engine), original);
            engine.set_filter_params(0., 0., 0., 5).unwrap();
            engine.set_filter_params(0., 0., 0., level).unwrap();
            engine.commit_filter().unwrap();
            assert!(pixels(engine) == expected, "commit at level {level}");
            engine.undo().unwrap();
            assert_eq!(pixels(engine), original);
            engine.redo().unwrap();
            assert!(pixels(engine) == expected, "redo at level {level}");
            engine.undo().unwrap();
        }
    });
}

fn cel_layers(doc: &mut misa_rin_core::document::LiveDocument) -> (usize, usize) {
    use misa_rin_core::document::LiveLayer;
    let (w, h) = (doc.width, doc.height);
    let target = doc.selected_layer_index().unwrap();
    let mut lines = LiveLayer::blank("轮廓", w, h);
    let paint = doc.layers[target].pixels_mut();
    let upper = lines.pixels_mut();
    for i in 0..w * h {
        let (x, y) = (i % w, i / w);
        let cut = w / 5 + y / 4;
        if x.abs_diff(cut) < 2 {
            upper[i as usize] = 0xff38_4358;
        } else {
            paint[i as usize] = if x < cut {
                0xffff_e2d0
            } else if x < cut + 28 {
                0xff4b_a47d
            } else {
                0xff29_667c
            };
        }
    }
    doc.layers.push(LiveLayer::blank("间隔", w, h));
    doc.layers.push(lines);
    doc.mark_changed(true);
    (target, doc.layers.len() - 1)
}

#[test]
fn only_visible_independent_ink_above_the_filter_target_guides_colour() {
    use misa_rin_core::document::LiveDocument;
    use misa_rin_protocol::misarin::BlendMode;
    let (w, h) = (217, 139);
    let mut doc = LiveDocument::new("上色", w, h, 0);
    let (target, upper) = cel_layers(&mut doc);
    let original = doc.layers[target].pixels.clone();
    let ink = doc.layers[upper].pixels.clone();
    let session = doc.begin_filter_session(FilterKind::EdgeSoftening).unwrap();
    let plain = apply_filter_pixels(&original, w, h, &session);
    assert!(plain.iter().any(|&p| p >> 24 != 255));
    doc.cancel_filter();
    for (visible, opacity, clipping, mode) in [
        (false, 1., false, BlendMode::Normal),
        (true, 0., false, BlendMode::Normal),
        (true, 0.5, false, BlendMode::Normal),
        (true, 1., true, BlendMode::Normal),
        (true, 1., false, BlendMode::Multiply),
        (true, 1., false, BlendMode::Normal),
    ] {
        let layer = &mut doc.layers[upper];
        layer.visible = visible;
        layer.opacity = opacity;
        layer.clipping_mask = clipping;
        layer.blend_mode = mode;
        layer.locked = true;
        doc.begin_filter(FilterKind::EdgeSoftening).unwrap();
        let out = &doc.layers[target].pixels;
        if visible
            && opacity == 1.
            && !clipping
            && doc.layers[upper].blend_mode == BlendMode::Normal
        {
            assert!(out.iter().all(|&p| p >> 24 == 255));
        } else {
            assert!(out.as_slice() == plain);
        }
        assert!(doc.layers[upper].pixels == ink);
        assert!(doc.cancel_filter());
        assert!(doc.layers[target].pixels == original);
    }
    doc.layers.swap(target, upper);
    doc.begin_filter(FilterKind::EdgeSoftening).unwrap();
    assert!(doc.layers[upper].pixels.as_slice() == plain);
}

#[test]
fn softening_ink_first_recovers_the_original_contact_until_an_edit() {
    use misa_rin_core::document::LiveDocument;
    let (w, h) = (211, 133);
    let mut doc = LiveDocument::new("线稿", w, h, 0);
    let (target, upper) = cel_layers(&mut doc);
    let paint_id = doc.layers[target].id.clone();
    let ink_id = doc.layers[upper].id.clone();
    let paint = doc.layers[target].pixels.clone();
    let apply = |doc: &mut LiveDocument, level| {
        let mut session = doc.begin_filter_session(FilterKind::EdgeSoftening).unwrap();
        session.edge_softening_level = level;
        doc.preview_filter(&session).unwrap();
    };
    apply(&mut doc, 7);
    let expected = doc.layers[target].pixels.clone();
    doc.cancel_filter();
    doc.set_single_selected_layer(ink_id);
    apply(&mut doc, 9);
    assert!(doc.commit_filter(8));
    let softened = doc.layers[upper].pixels.clone();
    assert!(softened.iter().any(|&p| (1..255).contains(&(p >> 24))));
    doc.set_single_selected_layer(paint_id);
    apply(&mut doc, 7);
    assert!(doc.layers[target].pixels == expected);
    assert!(doc.layers[upper].pixels == softened);
    doc.cancel_filter();
    // A pixel edit detaches the softened layer from its old coverage.
    doc.layers[upper].pixels_mut().fill(0);
    apply(&mut doc, 7);
    let session = &doc.filter_backup.as_ref().unwrap().session;
    assert!(doc.layers[target].pixels.as_slice() == apply_filter_pixels(&paint, w, h, session));
    assert!(doc.layers[target].pixels != expected);
}

#[test]
fn layered_preview_early_commit_and_action_replay_use_the_same_selection() {
    use misa_rin_core::{
        actions::{CommandExecOutcome, execute_action_command},
        document::merge_filtered_with_selection,
    };
    use serde_json::json;
    let (w, h) = (577, 395);
    with_canvas("layered", w, h, |engine| {
        let shared = engine.shared_core();
        let (original, expected, ink) = {
            let mut guard = shared.lock().unwrap();
            let doc = guard.active_doc_mut();
            let (target, upper) = cel_layers(doc);
            let original = doc.layers[target].pixels.clone();
            let mut session = doc.begin_filter_session(FilterKind::EdgeSoftening).unwrap();
            session.edge_softening_level = 6;
            doc.preview_filter(&session).unwrap();
            let full = doc.layers[target].pixels.to_vec();
            assert!(full.iter().all(|&p| p >> 24 == 255));
            doc.cancel_filter();
            let mask = (0..w * h)
                .map(|i| match (i / w) % 3 {
                    0 => 255,
                    1 => 128,
                    _ => 0,
                })
                .collect::<Vec<_>>();
            let expected = merge_filtered_with_selection(&original, full, w, Some(&mask));
            doc.set_selection_mask_owned(Some(mask));
            (original, expected, doc.layers[upper].pixels.clone())
        };
        engine.wake();
        engine.begin_filter(FilterKind::EdgeSoftening).unwrap();
        engine.set_filter_params(0., 0., 0., 6).unwrap();
        let start = Instant::now();
        while engine.state().filter_session.is_preview_pending {
            engine.wake();
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::yield_now();
        }
        assert!(pixels(engine) == expected);
        engine.cancel_filter().unwrap();
        assert!(pixels(engine) == original.as_slice());

        engine.begin_filter(FilterKind::EdgeSoftening).unwrap();
        for level in [9, 0, 1, 6] {
            engine.set_filter_params(0., 0., 0., level).unwrap();
        }
        engine.commit_filter().unwrap();
        assert!(pixels(engine) == expected);
        engine.undo().unwrap();
        assert!(pixels(engine) == original.as_slice());
        engine.redo().unwrap();
        assert!(pixels(engine) == expected);
        engine.undo().unwrap();
        let mut core = shared.lock().unwrap();
        assert!(matches!(
            execute_action_command(
                &mut core,
                "misarin.apply_filter_direct",
                &json!({"kind":"EdgeSoftening","int_param":6}),
                None
            ),
            CommandExecOutcome::Completed
        ));
        let doc = core.active_doc();
        assert!(doc.selected_layer().unwrap().pixels.as_slice() == expected);
        assert!(doc.layers.last().unwrap().pixels == ink);
    });
}

#[test]
fn reopened_pencil_edges_protect_opaque_fill_without_undo_history() {
    use misa_rin_core::document::LiveDocument;
    let (w, h) = (211, 133);
    for level in [1, 9] {
        let mut doc = LiveDocument::new("重新打开", w, h, 0);
        let (target, upper) = cel_layers(&mut doc);
        doc.set_single_selected_layer(doc.layers[upper].id.clone());
        let mut session = doc.begin_filter_session(FilterKind::EdgeSoftening).unwrap();
        session.edge_softening_level = level;
        doc.preview_filter(&session).unwrap();
        assert!(doc.commit_filter(8));
        let mut reopened = LiveDocument::from_project_document(doc.to_project_document());
        let ink = reopened.layers[upper].pixels.clone();
        assert!(ink.iter().any(|&p| (1..255).contains(&(p >> 24))));
        reopened.set_single_selected_layer(reopened.layers[target].id.clone());
        reopened.begin_filter(FilterKind::EdgeSoftening).unwrap();
        let out = &reopened.layers[target].pixels;
        assert!(out.iter().all(|&p| p >> 24 == 255));
        assert!(reopened.layers[upper].pixels == ink);
    }
}
