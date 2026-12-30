//! Exercise the same transform sessions, brush input and fill code as the app.
use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
    document::LiveDocument,
};
use misa_rin_engine::api::bucket_fill::flood_fill_patch;
use misa_rin_protocol::misarin::{
    CanvasCommands, CanvasTool, FilterKind, SwallowColorLineMode, SystemCommands, WorkspaceCommands,
};
use std::sync::Arc;

const COLOR: u32 = 0xffdf3928;
const N: usize = 65;
fn pixels(doc: &LiveDocument) -> &[u32] {
    &doc.selected_layer().unwrap().pixels
}
fn original() -> LiveDocument {
    LiveDocument::new("线稿", N as u32, N as u32, 0)
}
fn preview(doc: &mut LiveDocument, angle: f64, dx: f64, dy: f64) {
    let start = doc.begin_free_transform().unwrap();
    doc.update_free_transform(
        start.translate_x + dx,
        start.translate_y + dy,
        1.,
        1.,
        angle,
    )
    .unwrap();
}
fn turn(doc: &mut LiveDocument, angle: f64) {
    preview(doc, angle, 0., 0.);
    let frame = doc.selected_layer().unwrap().pixels.clone();
    assert!(doc.apply_free_transform(24));
    assert!(
        Arc::ptr_eq(&frame, &doc.selected_layer().unwrap().pixels),
        "should keep the final preview"
    );
}
fn count_components(px: &[u32], w: usize) -> usize {
    let mut mask = px.iter().map(|p| p >> 24 != 0).collect::<Vec<_>>();
    let mut count = 0;
    for i in 0..mask.len() {
        if !mask[i] {
            continue;
        }
        mask[i] = false;
        let mut stack = vec![i];
        count += 1;
        while let Some(p) = stack.pop() {
            let (x, y) = (p % w, p / w);
            for yy in y.saturating_sub(1)..=(y + 1).min(px.len() / w - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    if std::mem::take(&mut mask[yy * w + xx]) {
                        stack.push(yy * w + xx)
                    }
                }
            }
        }
    }
    count
}
#[test]
fn one_pixel_lines_dots_and_raster_gaps() {
    let mut doc = original();
    for i in 21..=43 {
        doc.selected_layer_mut().unwrap().pixels_mut()[i * N + 64 - i] = COLOR;
    }
    let original = pixels(&doc).to_vec();
    let start = doc.begin_free_transform().unwrap();
    for angle in -180..=180 {
        doc.update_free_transform(start.translate_x, start.translate_y, 1., 1., angle as f64)
            .unwrap();
        let px = pixels(&doc);
        assert!(px.iter().all(|&p| p == 0 || p == COLOR));
        assert_eq!(count_components(px, N), 1, "{angle}");
        assert!(
            (22..=33).contains(&px.iter().filter(|&&v| v != 0).count()),
            "{angle}"
        );
        for row in px.chunks_exact(N).collect::<Vec<_>>().windows(2) {
            assert!(!(0..N - 1).any(|i| row[0][i] != 0
                && row[0][i + 1] != 0
                && row[1][i] != 0
                && row[1][i + 1] != 0));
        }
    }
    doc.reset_free_transform().unwrap();
    assert_eq!(pixels(&doc), original);
    assert!(!doc.apply_free_transform(24));
    doc.selected_layer_mut().unwrap().pixels_mut()[32 * N + 32] = 0;
    doc.selected_layer_mut().unwrap().pixels_mut()[32 * N + 28] = COLOR;
    turn(&mut doc, 30.);
    assert_eq!(count_components(pixels(&doc), N), 3);
}

#[test]
fn closed_raster_diamond_survives_a_real_bucket_without_gap_closing() {
    let mut doc = original();
    for i in 0..=16 {
        for x in [32 - i, 32 + i] {
            for y in [16 + i, 48 - i] {
                doc.selected_layer_mut().unwrap().pixels_mut()[y * N + x] = COLOR;
            }
        }
    }
    let start = doc.begin_free_transform().unwrap();
    for angle in 0..=90 {
        doc.update_free_transform(start.translate_x, start.translate_y, 1., 1., angle as f64)
            .unwrap();
        let px = pixels(&doc);
        assert_eq!(count_components(px, N), 1);
        assert!(px.iter().all(|&p| p == 0 || p == COLOR));
        let patch = flood_fill_patch(
            N as _,
            N as _,
            px.to_vec(),
            None,
            32,
            32,
            0xff5599aa,
            None,
            true,
            0,
            0,
            None,
            None,
            0,
        );
        assert!(
            patch.left > 0 && patch.top > 0 && patch.width > 12 && patch.height > 12,
            "leaked at {angle}°: ({}, {})",
            patch.width,
            patch.height
        );
    }
}

#[test]
fn rotation_reuses_the_source_pivot_and_restores_pixels_outside_the_page() {
    let mut doc = original();
    let raw = doc.selected_layer_mut().unwrap().pixels_mut();
    for i in 0..22 {
        raw[(8 + i) * N + 8 + i / 2] = COLOR;
    }
    for x in 2..28 {
        raw[14 * N + x] = COLOR;
    }
    let original = pixels(&doc).to_vec();
    turn(&mut doc, 30.);
    let after = pixels(&doc).to_vec();
    turn(&mut doc, 20.);
    turn(&mut doc, -50.);
    assert_eq!(pixels(&doc), original);
    assert!(doc.undo(24));
    assert!(doc.undo(24));
    assert_eq!(pixels(&doc), after);
    assert!(doc.redo(24));
    assert!(doc.redo(24));
    assert_eq!(pixels(&doc), original);
    preview(&mut doc, 24., -100., 0.);
    assert!(doc.apply_free_transform(24));
    assert!(pixels(&doc).iter().all(|&v| v == 0));
    preview(&mut doc, -24., 100., 0.);
    doc.apply_free_transform(24);
    assert_eq!(pixels(&doc), original);
}

#[test]
fn soft_edges_keep_rgb_and_quarter_turns_are_permutations() {
    let mut doc = original();
    let raw = doc.selected_layer_mut().unwrap().pixels_mut();
    for x in 14..=41 {
        for (y, a) in [(10, 28), (11, 179), (12, 255), (13, 125), (14, 8)] {
            raw[(y + 20) * N + x] = (COLOR & 0xffffff) | (a << 24);
        }
    }
    let original = pixels(&doc).to_vec();
    turn(&mut doc, 32.);
    assert!(pixels(&doc).iter().any(|c| (1..255).contains(&(c >> 24))));
    assert!(
        pixels(&doc)
            .iter()
            .all(|&p| p == 0 || p & 0xffffff == COLOR & 0xffffff)
    );
    turn(&mut doc, -32.);
    assert_eq!(pixels(&doc), original);
    let sorted = |buf: &[u32]| {
        let mut p = buf.to_vec();
        p.sort_unstable();
        p
    };
    for _ in 0..4 {
        turn(&mut doc, 90.);
        assert_eq!(sorted(pixels(&doc)), sorted(&original));
    }
    assert_eq!(pixels(&doc), original);
}

fn with_engine(tag: &str, run: impl FnOnce(&mut MisaRinEngine)) {
    let dir = std::env::temp_dir().join(format!("misarin-turn-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    {
        let mut e = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        run(&mut e);
    }
    let _ = std::fs::remove_dir_all(dir);
}

fn prepare_brush(e: &mut MisaRinEngine, brush: &str, size: f64) {
    e.new_canvas_with_options("旋转".into(), 192, 192, 0)
        .unwrap();
    e.select_tool(CanvasTool::Pen).unwrap();
    e.select_brush(brush.into()).unwrap();
    e.set_primary_color_argb(COLOR as i64).unwrap();
    e.set_pen_size(size).unwrap();
    e.set_streamline_strength(0.).unwrap();
    {
        let shared = e.shared_core();
        let mut c = shared.lock().unwrap();
        c.prefs.stroke_stabilizer_strength = 0.;
        c.prefs.simulate_pen_pressure = false;
        c.active_doc_mut().view_zoom = 1.;
    }
}

fn with_brush(tag: &str, brush: &str, size: f64, run: impl FnOnce(&mut MisaRinEngine)) {
    with_engine(&format!("{tag}-{brush}"), |e| {
        prepare_brush(e, brush, size);
        run(e);
    });
}
fn draw(e: &mut MisaRinEngine, offset: f64, curve: impl Fn(f64) -> (f64, f64, f64)) {
    let shared = e.shared_core();
    let mut c = shared.lock().unwrap();
    for i in 0..=81 {
        let t = i.min(80) as f64 / 80.;
        let (x, y, p) = curve(t);
        let phase = match i {
            0 => POINTER_DOWN,
            81 => POINTER_UP,
            _ => POINTER_MOVE,
        };
        let pressure = if i == 81 { 0. } else { p };
        let _ = c.handle_pointer_event(
            phase,
            x,
            y,
            pressure,
            0.,
            0.,
            DEVICE_STYLUS,
            0,
            offset + i as f64 * 5.,
        );
    }
}
#[test]
fn native_ink_survives_the_full_pointer_pipeline() {
    for (name, size) in [("cel", 9.), ("pixel", 1.), ("pencil", 5.)] {
        with_brush("native", name, size, |e| {
            draw(e, 100., |t| {
                (40.5 + t * 111., 70.5 + (t * 5.7).sin() * 22., 1.)
            });
            let shared = e.shared_core();
            let mut c = shared.lock().unwrap();
            let doc = c.active_doc_mut();
            let old = pixels(doc).to_vec();
            let semi = |p: &[u32]| p.iter().filter(|&&c| (1..255).contains(&(c >> 24))).count();
            let mass = |p: &[u32]| p.iter().map(|&v| (v >> 24) as u64).sum::<u64>() as f64;
            assert!(mass(&old) > 255. * 70.);
            assert!(
                doc.selected_layer().unwrap().transform_source.is_some(),
                "no source captured for {name}"
            );
            turn(doc, 53.);
            let px = pixels(doc);
            eprintln!(
                "{name}: opacity ratio {} - alpha edge count {} -> {}",
                mass(px) / mass(&old),
                semi(&old),
                semi(px)
            );
            assert_eq!(count_components(px, 192), 1, "{name}");
            assert!(
                px.iter()
                    .all(|&p| p == 0 || p & 0xffffff == COLOR & 0xffffff),
                "{name}"
            );
            if name == "pencil" {
                assert!(semi(px) > 30)
            } else {
                assert_eq!(semi(px), 0, "{name}")
            }
            turn(doc, -53.);
            assert_eq!(pixels(doc), old);
        });
    }
}

fn reopen(d: &mut LiveDocument) -> LiveDocument {
    use misa_rin_formats::rin::{decode, encode};
    let project = d.to_project_document();
    let bytes = encode(&project).unwrap();
    assert!(bytes.windows(4).any(|tag| tag == b"XFRM"));
    let saved = decode(&bytes, None).unwrap();
    assert_eq!(
        saved.layers.last().unwrap().transform_source,
        project.layers.last().unwrap().transform_source
    );
    let restored = LiveDocument::from_project_document(saved);
    assert!(
        restored
            .selected_layer()
            .unwrap()
            .transform_source
            .is_some()
    );
    assert!(pixels(d) == pixels(&restored));
    restored
}

fn disk_round_trip(project: misa_rin_formats::rin::ProjectDocument) -> LiveDocument {
    use misa_rin_formats::project_store::ProjectStore;
    let path = std::env::temp_dir().join(format!(
        "misarin-rotation-store-{}-{}",
        std::process::id(),
        project.id
    ));
    let store = ProjectStore::new(&path).unwrap();
    let saved = store.save_document(&project).unwrap();
    let opened = store.load_document(saved.path.as_ref().unwrap()).unwrap();
    std::fs::remove_dir_all(path).unwrap();
    assert!(opened.layers.last().unwrap().transform_source.is_some());
    LiveDocument::from_project_document(opened)
}

#[test]
fn save_hidden_raster_and_restore_exactly_even_without_history() {
    let mut doc = original();
    for i in 4..26 {
        doc.selected_layer_mut().unwrap().pixels_mut()[i * N + i / 2] = COLOR;
    }
    let source = pixels(&doc).to_vec();
    preview(&mut doc, 39.25, 250., -30.);
    assert!(doc.apply_free_transform(24));
    assert!(pixels(&doc).iter().all(|&p| p == 0));
    let mut doc = reopen(&mut doc);
    preview(&mut doc, -39.25, -250., 30.);
    assert!(doc.apply_free_transform(24));
    assert!(pixels(&doc) == source);
}

#[test]
fn edited_ink_remains_editable_after_reopening_undo_and_cancel() {
    with_brush("persist", "cel", 8., |e| {
        draw(e, 100., |t| {
            (
                42.5 + 107. * t,
                96.5,
                0.1 + 0.9 * (t * std::f64::consts::PI).sin(),
            )
        });
        let shared = e.shared_core();
        let mut core = shared.lock().unwrap();
        let doc = core.active_doc_mut();
        let mut restored = reopen(doc);
        let n = doc.undo_stack.len();
        turn(doc, 31.);
        turn(&mut restored, 31.);
        assert!(pixels(doc) == pixels(&restored));
        let projected = pixels(doc).to_vec();
        preview(doc, 60., 10., 35.);
        assert!(doc.cancel_free_transform());
        assert_eq!(doc.undo_stack.len(), n + 1);
        assert!(pixels(doc) == projected);
        drop(core);

        e.set_global_eraser_mode(true).unwrap();
        e.set_eraser_size(16.).unwrap();
        draw(e, 700., |t| (96., 56. + 80. * t, 1.));
        let mut core = shared.lock().unwrap();
        let doc = core.active_doc_mut();
        assert_eq!(count_components(pixels(doc), 192), 2);
        let cut = pixels(doc).to_vec();
        assert!(doc.undo(32));
        assert!(pixels(doc) == projected);
        assert!(doc.redo(32));
        assert!(pixels(doc) == cut);
        let mut second = reopen(doc);
        turn(&mut second, -31.);
        assert_eq!(count_components(pixels(&second), 192), 2);
        assert_eq!(pixels(&second)[96 * 192 + 96], 0);
        turn(&mut second, 31.);
        assert!(pixels(&second) == cut);
    });
}

#[test]
fn off_page_quarter_turn_and_move_restore_the_original_and_export_only_the_view() {
    use misa_rin_formats::export::{ExportOptions, decode_bitmap_image, export_document};
    let mut d = original();
    for x in 12..=49 {
        d.selected_layer_mut().unwrap().pixels_mut()[3 * N + x] = COLOR;
    }
    let source = pixels(&d).to_vec();
    turn(&mut d, 90.);
    let visible = pixels(&d).iter().filter(|&&c| c == COLOR).count();
    assert!(visible > 0 && visible < 38);
    let mut d = reopen(&mut d);
    let png = export_document(&d.to_project_document(), &ExportOptions::default()).unwrap();
    let image = decode_bitmap_image(&png).unwrap();
    assert_eq!((image.width as usize, image.height as usize), (N, N));
    assert_eq!(
        image.rgba.chunks_exact(4).filter(|p| p[3] != 0).count(),
        visible
    );
    let layer = d.selected_layer_id.clone();
    assert!(d.begin_layer_adjust_preview(&layer, false));
    assert!(d.update_layer_adjust_preview(0, 25));
    assert!(d.commit_layer_adjust_preview(32));
    assert_eq!(pixels(&d).iter().filter(|&&c| c == COLOR).count(), 38);
    let mut d = reopen(&mut d);
    preview(&mut d, -90., 0., -25.);
    d.apply_free_transform(32);
    assert!(pixels(&d) == source);
}

#[test]
fn invalid_inputs_do_not_poison_a_live_transform() {
    let mut d = original();
    d.selected_layer_mut().unwrap().pixels_mut()[33 * N + 19] = COLOR;
    preview(&mut d, 20., 5., 4.);
    let expected = pixels(&d).to_vec();
    let before = d.free_transform_view();
    for t in [f64::NAN, f64::INFINITY, f64::MAX] {
        assert!(d.update_free_transform(t, 42., 1., 1., 30.).is_err());
        assert_eq!(d.free_transform_view().translate_x, before.translate_x);
        assert!(pixels(&d) == expected);
    }
    assert!(d.apply_free_transform(10));
    assert!(pixels(&d) == expected);
}

#[test]
fn filling_a_turned_outline_keeps_the_outline_and_undo_source() {
    let mut d = original();
    let raw = d.selected_layer_mut().unwrap().pixels_mut();
    for i in 15..=49 {
        for j in [15, 49] {
            raw[j * N + i] = COLOR;
            raw[i * N + j] = COLOR;
        }
    }
    let source = pixels(&d).to_vec();
    turn(&mut d, 27.);
    let outline = pixels(&d).to_vec();
    d.begin_filter(FilterKind::EdgeSoftening).unwrap();
    assert!(d.cancel_filter());
    assert!(pixels(&d) == outline);
    const FILL: u32 = 0xff51ab61;
    assert!(d.apply_bucket_fill(
        32,
        32,
        FILL,
        0,
        0,
        0,
        false,
        true,
        false,
        SwallowColorLineMode::All,
        32
    ));
    let filled = pixels(&d).to_vec();
    assert_eq!(filled[32 * N + 32], FILL);
    assert_eq!(filled[0], 0);
    assert!(d.undo(32));
    assert!(pixels(&d) == outline);
    preview(&mut d, -27., 0., 0.);
    assert!(pixels(&d) == source);
    assert!(d.cancel_free_transform());
    assert!(d.redo(32));
    assert!(pixels(&d) == filled);
    let mut d = reopen(&mut d);
    let start = d.begin_free_transform().unwrap();
    for delta in -27..=63 {
        d.update_free_transform(start.translate_x, start.translate_y, 1., 1., delta as f64)
            .unwrap();
        let colors = pixels(&d);
        let contour = colors
            .iter()
            .map(|&p| if p == COLOR { COLOR } else { 0 })
            .collect::<Vec<_>>();
        assert_eq!(
            count_components(&contour, N),
            1,
            "broken outline at {delta}"
        );
        let patch = flood_fill_patch(
            N as _,
            N as _,
            colors.to_vec(),
            None,
            0,
            0,
            0xff123456,
            None,
            true,
            0,
            0,
            None,
            None,
            0,
        );
        assert_eq!(
            patch.pixels.iter().filter(|&&p| p == 0).count(),
            0,
            "interior pinholes at {delta}"
        );
        assert_eq!(colors[32 * N + 32], FILL);
    }
}

#[test]
fn compare_against_drawing_the_rotated_path_and_replaying_the_action() {
    use misa_rin_creative::{Affine2D, Point2};
    let path = |t: f64| {
        (
            Point2::new(40.5 + t * 111., 100.5 + (t * 5.7).sin() * 22.),
            1.,
        )
    };
    with_engine("reference", |e| {
        for (index, (brush, size)) in [
            ("cel", 7.),
            ("pixel", 1.),
            ("pixel", 2.),
            ("pixel", 3.),
            ("pixel", 4.),
            ("pixel", 7.),
            ("pixel", 9.),
            ("pencil", 5.),
        ]
        .into_iter()
        .enumerate()
        {
            prepare_brush(e, brush, size);
            let offset = index as f64 * 2000.;
            draw(e, offset + 100., |t| {
                let (p, f) = path(t);
                (p.x, p.y, f)
            });
            let shared = e.shared_core();
            let mut core = shared.lock().unwrap();
            let d = core.active_doc_mut();
            let original = pixels(d).to_vec();
            let view = d.begin_free_transform().unwrap();
            let center = d.free_transform.as_ref().unwrap().state.bounds.center();
            let rot = Affine2D::translation(center.x, center.y)
                .mul(Affine2D::rotation(53f64.to_radians()))
                .mul(Affine2D::translation(-center.x, -center.y));
            d.update_free_transform(view.translate_x, view.translate_y, 1., 1., 53.)
                .unwrap();
            let projected = pixels(d).to_vec();
            d.cancel_free_transform();
            core.apply_free_transform_direct_sync(view.translate_x, view.translate_y, 1., 1., 53.)
                .unwrap();
            let d = core.active_doc_mut();
            assert!(pixels(d) == projected);
            if (brush, size) == ("cel", 7.) || (brush, size) == ("pixel", 1.) {
                // A reopened drawing has no undo stack to fall back on.
                // Repeated edits must still reference the same source ink.
                let mut saved = reopen(d);
                for _ in 0..10 {
                    for angle in [32.75, -43., 5., 5.25] {
                        turn(&mut saved, angle);
                    }
                    saved = reopen(&mut saved);
                    assert!(
                        pixels(&saved) == projected,
                        "{brush} changed after reopening"
                    );
                }
                turn(&mut saved, -53.);
                assert!(pixels(&saved) == original);
            }
            assert!(d.undo(32));
            assert!(pixels(d) == original);
            assert!(d.undo(32));
            assert!(pixels(d).iter().all(|&v| v == 0));
            drop(core);
            draw(e, offset + 700., |t| {
                let (p, pressure) = path(t);
                let p = rot.transform_point(p);
                (p.x, p.y, pressure)
            });
            let core = shared.lock().unwrap();
            let reference = pixels(core.active_doc());
            let mass = |p: &[u32]| p.iter().map(|&c| (c >> 24) as f64 / 255.).sum::<f64>();
            let err = projected
                .iter()
                .zip(reference)
                .map(|(&a, &b)| (a >> 24).abs_diff(b >> 24) as f64 / 255.)
                .sum::<f64>();
            eprintln!(
                "{brush} {size} px 53 deg, original {:.1}, projected {:.1}, fresh stroke {:.1}, abs error {:.1}",
                mass(&original),
                mass(&projected),
                mass(reference),
                err
            );
            let off = |a: &[u32], b: &[u32]| {
                a.iter()
                    .enumerate()
                    .filter(|&(i, &p)| {
                        if p >> 24 < 32 {
                            return false;
                        }
                        let (x, y) = (i % 192, i / 192);
                        !(y - 1..=y + 1).any(|y| (x - 1..=x + 1).any(|x| b[y * 192 + x] >> 24 != 0))
                    })
                    .count()
            };
            assert_eq!(off(reference, &projected), 0, "{brush} uncovered");
            assert_eq!(off(&projected, reference), 0, "{brush} stray");
            if brush == "pixel" {
                assert!(
                    projected == reference,
                    "pixel snapping differs from direct input"
                );
            } else {
                assert!(err / mass(reference) < 0.05, "{brush}");
            }
        }
    });
}

#[test]
fn dense_legacy_pen_samples_straighten_without_protrusions() {
    // The same line may have one pixel per column or a second pixel
    // where the original pen touched the corner of the neighbouring cell.
    const W: usize = 193;
    const MID: usize = W / 2;
    for steps in [1, 2, 4, 8, 100] {
        for dy in 1..=60 {
            let mut doc = LiveDocument::new("直线", W as _, W as _, 0);
            let raw = doc.selected_layer_mut().unwrap().pixels_mut();
            let n = 120 * steps;
            for k in 0..=n {
                let f = k as f64 / n as f64 - 0.5;
                let x = (MID as f64 + f * 120.).round() as usize;
                let y = (MID as f64 + f * 2. * dy as f64).round() as usize;
                raw[y * W + x] = COLOR;
            }
            preview(&mut doc, -(dy as f64).atan2(60.).to_degrees(), 0., 0.);
            let half_len = 60f64.hypot(dy as f64).round() as usize;
            let expected = (MID * W + MID - half_len)..=(MID * W + MID + half_len);
            assert!(
                pixels(&doc)
                    .iter()
                    .enumerate()
                    .all(|(i, &v)| v == if expected.contains(&i) { COLOR } else { 0 }),
                "steps={steps}, dy={dy}"
            );
        }
    }
}

#[test]
fn curved_legacy_strokes_do_not_amplify_the_grid_staircase() {
    const W: usize = 193;
    const MID: f64 = (W / 2) as f64;
    for radius in [22., 35., 51., 71.] {
        let mut doc = LiveDocument::new("圆环", W as _, W as _, 0);
        let raw = doc.selected_layer_mut().unwrap().pixels_mut();
        for k in 0..8192 {
            let (s, c) = (std::f64::consts::TAU * k as f64 / 8192.).sin_cos();
            raw[(MID + s * radius).round() as usize * W + (MID + c * radius).round() as usize] =
                COLOR;
        }
        let state = doc.begin_free_transform().unwrap();
        let mut total = 0.;
        let mut count = 0;
        for degrees in 1..90 {
            doc.update_free_transform(state.translate_x, state.translate_y, 1., 1., degrees as f64)
                .unwrap();
            assert_eq!(count_components(pixels(&doc), W), 1);
            for (k, &v) in pixels(&doc).iter().enumerate().filter(|&(_, &p)| p != 0) {
                assert_eq!(v, COLOR);
                let distance = ((k % W) as f64 - MID).hypot((k / W) as f64 - MID);
                let error = (distance - radius).abs();
                assert!(
                    error <= 1.,
                    "radius={radius}, angle={degrees}, error={error}"
                );
                total += error;
                count += 1;
            }
        }
        assert!(total / (count as f64) < 0.27, "radius={radius}");
    }
}

#[test]
fn legacy_staircases_keep_their_thickness_and_do_not_gain_new_colours() {
    for width in 2..=5 {
        let mut d = original();
        let raw = d.selected_layer_mut().unwrap().pixels_mut();
        for i in 14..=48 {
            for j in 0..width {
                raw[i * N + i + j] = COLOR;
            }
        }
        let start = d.begin_free_transform().unwrap();
        let mut min = usize::MAX;
        let mut max = 0;
        let mut broken = Vec::new();
        for angle in -45..=45 {
            d.update_free_transform(start.translate_x, start.translate_y, 1., 1., angle as f64)
                .unwrap();
            let buf = pixels(&d);
            let count = buf.iter().filter(|&&p| p == COLOR).count();
            min = min.min(count);
            max = max.max(count);
            if count_components(buf, N) != 1 {
                broken.push(angle);
            }
            assert!(buf.iter().all(|&c| c == COLOR || c == 0));
        }
        eprintln!("legacy diagonal {width} wide, range {min}..={max}, broken {broken:?}");
        assert!(broken.is_empty());
        // A two-sample diagonal becomes sqrt(2) thick on an axis-aligned
        // grid. It should not collapse back to a centreline at shallow angles.
        assert!(min >= width * 35 * 2 / 3 && max <= width * 35 * 3 / 2);
    }
}
#[test]
fn isolated_pixel_constellations_and_open_strokes_are_not_joined() {
    let mut d = original();
    let raw = d.selected_layer_mut().unwrap().pixels_mut();
    for y in (20..=44).step_by(4) {
        for x in (20..=44).step_by(4) {
            raw[y * N + x] = COLOR;
        }
    }
    for x in (15..=30).chain(34..=49) {
        raw[12 * N + x] = COLOR;
    }
    let start = d.begin_free_transform().unwrap();
    for angle in 0..=90 {
        d.update_free_transform(start.translate_x, start.translate_y, 1., 1., angle as f64)
            .unwrap();
        assert_eq!(count_components(pixels(&d), N), 51, "{angle}");
    }
}

#[test]
fn one_pixel_circle_keeps_the_hole_when_rotated() {
    let mut d = original();
    let raw = d.selected_layer_mut().unwrap().pixels_mut();
    for deg in 0..360 {
        let (s, c) = (deg as f64).to_radians().sin_cos();
        raw[(32. + 20. * s).round() as usize * N + (32. + 20. * c).round() as usize] = COLOR;
    }
    let start = d.begin_free_transform().unwrap();
    for angle in 0..=90 {
        d.update_free_transform(start.translate_x, start.translate_y, 1., 1., angle as f64)
            .unwrap();
        let px = pixels(&d);
        assert_eq!(count_components(px, N), 1, "{angle}");
        let patch = flood_fill_patch(
            N as _,
            N as _,
            px.to_vec(),
            None,
            32,
            32,
            0xff5599aa,
            None,
            true,
            0,
            0,
            None,
            None,
            0,
        );
        assert!(
            patch.left > 0 && patch.top > 0 && (37..=42).contains(&patch.width),
            "{angle}: {}",
            patch.width
        );
    }
}

#[test]
fn when_the_canvas_grows_hidden_ink_reappears_even_after_drawing_and_reopening() {
    use misa_rin_protocol::misarin::CanvasAnchor;
    with_brush("outside", "cel", 5., |e| {
        draw(e, 10., |t| (28. + 90. * t, 95., 1.));
        let shared = e.shared_core();
        let mut core = shared.lock().unwrap();
        let d = core.active_doc_mut();
        turn(d, 34.);
        let first = pixels(d).to_vec();
        preview(d, 0., 192., 0.);
        assert!(d.apply_free_transform(32));
        assert!(pixels(d).iter().all(|&p| p == 0));
        drop(core);
        draw(e, 600., |t| (90., 60. + 50. * t, 1.));
        let mut core = shared.lock().unwrap();
        let d = core.active_doc_mut();
        let second = pixels(d).to_vec();
        let mut restored = reopen(d);
        restored.resize_canvas(384, 192, CanvasAnchor::TopLeft, 32);
        for y in 0..192 {
            let row = &pixels(&restored)[y * 384..y * 384 + 384];
            assert!(
                row[..192] == second[y * 192..y * 192 + 192],
                "new paint changed at row {y}"
            );
            assert!(
                row[192..] == first[y * 192..y * 192 + 192],
                "hidden paint changed at row {y}"
            );
        }
        let large = pixels(&restored).to_vec();
        restored.resize_canvas(192, 192, CanvasAnchor::TopLeft, 32);
        let mut again = reopen(&mut restored);
        again.resize_canvas(384, 192, CanvasAnchor::TopLeft, 32);
        assert!(pixels(&again) == large);
    });
}

#[test]
fn deleted_selection_stays_clear_after_edit_reopen_and_rotation() {
    use misa_rin_creative::Point2;
    with_brush("selection", "pixel", 1., |e| {
        draw(e, 10., |t| (39.5 + 115. * t, 96.5, 1.));
        let shared = e.shared_core();
        let mut core = shared.lock().unwrap();
        let d = core.active_doc_mut();
        turn(d, 24.);
        d.set_selection_rect(Point2::new(80., 55.), Point2::new(112., 135.), false, false);
        drop(core);
        e.delete_selection_pixels().unwrap();
        let mut core = shared.lock().unwrap();
        let d = core.active_doc_mut();
        let cut = pixels(d).to_vec();
        assert_eq!(count_components(&cut, 192), 2);
        let mut restored = reopen(d);
        turn(&mut restored, -24.);
        assert_eq!(count_components(pixels(&restored), 192), 2);
        assert!(
            pixels(&restored)
                .chunks_exact(192)
                .all(|row| row[86..106].iter().all(|&p| p == 0))
        );
        turn(&mut restored, 24.);
        assert!(pixels(&restored) == cut);
    });
}

#[test]
fn long_alternating_transform_chain_is_a_single_projection() {
    let mut d = original();
    for i in 0..30 {
        d.selected_layer_mut().unwrap().pixels_mut()[(12 + i) * N + 10 + i / 3] = COLOR;
    }
    let first = pixels(&d).to_vec();
    let mut single = original();
    single
        .selected_layer_mut()
        .unwrap()
        .pixels_mut()
        .copy_from_slice(&first);
    turn(&mut single, 53.);
    for _ in 0..10 {
        for angle in [23.46, -83.72, 11.2, 54.36] {
            turn(&mut d, angle);
        }
        d = reopen(&mut d);
    }
    assert!(pixels(&d) == pixels(&single));
    turn(&mut d, -53.);
    assert!(pixels(&d) == first);
}

#[test]
fn a_pixel_sprite_retains_its_palette_even_when_many_colours_meet() {
    let palette = [
        0, 0xff392236, 0xffdc7b55, 0xffeed983, 0xfffcf1c3, 0xfffcf6cc, 0xfffef6db, 0xff52955d,
    ];
    let mut d = original();
    let raw = d.selected_layer_mut().unwrap().pixels_mut();
    for y in 15..48 {
        for x in 15..48 {
            let k = if x < 32 {
                1 + (x + 3 * y) % 7
            } else {
                4 + (x + 2 * y) % 3
            };
            raw[y * N + x] = palette[k];
        }
    }
    let source = pixels(&d).to_vec();
    turn(&mut d, 27.3);
    assert!(
        pixels(&d).iter().all(|c| palette.contains(c)),
        "interpolated palette"
    );
    assert!(
        pixels(&d)
            .chunks_exact(N)
            .take(39)
            .skip(24)
            .all(|row| row[24..39].iter().all(|&v| v != 0)),
        "solid sprite punched through"
    );
    turn(&mut d, -27.3);
    assert!(pixels(&d) == source);
}

#[test]
fn a_filter_applied_to_the_visible_page_does_not_clear_off_page_ink() {
    use misa_rin_protocol::misarin::CanvasAnchor;
    let mut d = original();
    for x in 8..=56 {
        d.selected_layer_mut().unwrap().pixels_mut()[32 * N + x] = COLOR;
    }
    preview(&mut d, 0., 32., 0.);
    assert!(d.apply_free_transform(32));
    d.begin_filter(FilterKind::Invert).unwrap();
    assert!(d.commit_filter(32));
    let inverted = pixels(&d)[32 * N + 45];
    assert_ne!(inverted, COLOR);
    let mut restored = reopen(&mut d);
    turn(&mut restored, 14.);
    turn(&mut restored, -14.);
    restored.resize_canvas(130, 65, CanvasAnchor::TopLeft, 32);
    let row = &pixels(&restored)[32 * 130..33 * 130];
    assert!(row[40..65].iter().all(|&c| c == inverted));
    assert!(row[65..89].iter().all(|&c| c == COLOR));
}

#[test]
fn invalid_optional_geometry_never_overrides_the_rin_bitmap() {
    let mut d = original();
    for i in 17..=47 {
        d.selected_layer_mut().unwrap().pixels_mut()[i * N + i] = COLOR;
    }
    turn(&mut d, 29.);
    let mut project = d.to_project_document();
    let data = project
        .layers
        .last_mut()
        .unwrap()
        .transform_source
        .take()
        .unwrap();
    for cut in [0, 1, 8, 32, data.len() - 1] {
        project.layers.last_mut().unwrap().transform_source = Some(data[..cut].to_vec());
        let restored = LiveDocument::from_project_document(project.clone());
        assert!(
            restored
                .selected_layer()
                .unwrap()
                .transform_source
                .is_none()
        );
        assert!(pixels(&d) == pixels(&restored));
    }
    let mut nonfinite = data;
    nonfinite[8..16].copy_from_slice(&f64::NAN.to_be_bytes());
    project.layers.last_mut().unwrap().transform_source = Some(nonfinite);
    let restored = LiveDocument::from_project_document(project);
    assert!(
        restored
            .selected_layer()
            .unwrap()
            .transform_source
            .is_none()
    );
    assert!(pixels(&d) == pixels(&restored));
}

#[test]
fn pressure_tapers_repaint_from_the_same_source_at_every_angle() {
    with_brush("pressure", "cel", 7., |e| {
        draw(e, 10., |t| {
            (
                23.5 + 138. * t,
                120.5 - 132. * t * (1. - t),
                0.07 + 0.93 * (std::f64::consts::PI * t).sin(),
            )
        });
        let shared = e.shared_core();
        let mut core = shared.lock().unwrap();
        let d = core.active_doc_mut();
        let old = pixels(d).to_vec();
        let saved = reopen(d);
        let original = old.iter().filter(|&&p| p != 0).count() as f64;
        let mut saved = saved;
        let v = saved.begin_free_transform().unwrap();
        for angle in (1..=179).step_by(3) {
            saved
                .update_free_transform(v.translate_x, v.translate_y, 1., 1., angle as f64)
                .unwrap();
            let buf = pixels(&saved);
            assert!(buf.iter().all(|&v| v == 0 || v == COLOR));
            assert_eq!(count_components(buf, 192), 1, "{angle}°");
            let ratio = buf.iter().filter(|&&p| p != 0).count() as f64 / original;
            assert!(
                (0.92..=1.08).contains(&ratio),
                "ink mass at {angle}°: {ratio}"
            );
        }
        saved.reset_free_transform().unwrap();
        assert!(pixels(&saved) == old);
    });
}

#[test]
fn a_pixel_pen_inside_a_disconnected_selection_keeps_both_cuts_and_pressure() {
    with_brush("clipped", "pixel", 1., |e| {
        let shared = e.shared_core();
        let mut core = shared.lock().unwrap();
        let d = core.active_doc_mut();
        let mask = (0..192 * 192)
            .map(|i| {
                if (48..83).contains(&(i % 192)) || (109..144).contains(&(i % 192)) {
                    255
                } else {
                    0
                }
            })
            .collect();
        d.set_selection_mask_owned(Some(mask));
        drop(core);
        draw(e, 20., |t| (24.5 + 142. * t, 96.5, 1.));
        let mut core = shared.lock().unwrap();
        let d = core.active_doc_mut();
        let source = pixels(d).to_vec();
        assert_eq!(count_components(&source, 192), 2);
        d.set_selection_mask_owned(None);
        let mut d = reopen(d);
        let v = d.begin_free_transform().unwrap();
        for angle in (1..180).step_by(4) {
            d.update_free_transform(v.translate_x, v.translate_y, 1., 1., angle as f64)
                .unwrap();
            assert_eq!(count_components(pixels(&d), 192), 2, "{angle}");
            assert!(pixels(&d).iter().all(|&c| c == 0 || c == COLOR));
        }
        assert!(d.apply_free_transform(10));
        turn(&mut d, -177.);
        assert!(pixels(&d) == source);
    });
}

#[test]
fn subpixel_scaling_retains_the_pivot_and_unassociated_channel_bytes() {
    let mut d = original();
    let px = d.selected_layer_mut().unwrap().pixels_mut();
    px[12 * N + 42] = COLOR;
    px[N + 3] = 0x00abcdef;
    let original = pixels(&d).to_vec();
    for scale in [0.125, 8.] {
        let start = d.begin_free_transform().unwrap();
        d.update_free_transform(start.translate_x, start.translate_y, scale, scale, 0.)
            .unwrap();
        assert!(d.apply_free_transform(24));
        d = reopen(&mut d);
    }
    assert!(pixels(&d) == original);
    turn(&mut d, 53.);
    turn(&mut d, -53.);
    assert!(pixels(&d) == original);
}

#[test]
fn oversized_paste_and_positioned_bitmap_keep_both_hidden_ends_before_first_turn() {
    use misa_rin_core::core_state::make_layer_from_rgba_at;
    use misa_rin_formats::blend::argb_to_rgba;
    use misa_rin_protocol::misarin::CanvasAnchor;
    let mut line = vec![COLOR; 81];
    line[0] = 0xff1133aa;
    line[80] = 0xff246644;
    let rgba = argb_to_rgba(&line);
    for paste in [true, false] {
        let mut d = original();
        if paste {
            let layer = make_layer_from_rgba_at("paste", &rgba, 81, 1, 65, 65, -8, 32);
            d.selected_layer_id = layer.id.clone();
            d.layers.push(layer);
        } else {
            let mut project = d.to_project_document();
            let layer = project.layers.last_mut().unwrap();
            layer.bitmap = Some(rgba.clone());
            layer.bitmap_width = Some(81);
            layer.bitmap_height = Some(1);
            layer.bitmap_left = Some(-8);
            layer.bitmap_top = Some(32);
            d = LiveDocument::from_project_document(project);
        }
        assert!(pixels(&d).iter().filter(|&&p| p != 0).all(|&p| p == COLOR));
        assert_eq!(pixels(&d).iter().filter(|&&p| p == COLOR).count(), 65);
        let mut d = disk_round_trip(d.to_project_document());
        turn(&mut d, 45.);
        assert!(pixels(&d).contains(&line[0]) && pixels(&d).contains(&line[80]));
        assert_eq!(count_components(pixels(&d), N), 1);
        let mut d = reopen(&mut d);
        turn(&mut d, -45.);
        d.resize_canvas(81, 65, CanvasAnchor::Center, 32);
        assert_eq!(&pixels(&d)[32 * 81..33 * 81], line);
    }
}

#[test]
fn an_autosave_during_a_stroke_does_not_split_it_or_drop_pending_ink() {
    use misa_rin_core::document::BrushDrawParams;
    use misa_rin_engine::cpu_brush::cpu_brush_single_stamp_point;
    use misa_rin_formats::brush_library::BrushPreset;
    let mut d = original();
    let id = d.selected_layer_id.clone();
    let mut params = BrushDrawParams::from_preset(&BrushPreset::default());
    params.shape = 2;
    params.snap_to_pixel = true;
    params.antialias_level = 0;
    params.flow = 1.;
    let stamp = |x| cpu_brush_single_stamp_point(x, 32.5, 0.5, 2, false, 0, 0., true, false);
    d.begin_tile_undo(&id, 8);
    let points = (10..33).map(|x| stamp(x as f32 + 0.5)).collect::<Vec<_>>();
    assert!(d.draw_brush_points(&id, &points, COLOR, params, false, None));
    let mut saved = reopen(&mut d);
    assert!(d.undo_stack.is_empty());
    let first = pixels(&d).to_vec();
    turn(&mut saved, 45.);
    assert_eq!(count_components(pixels(&saved), N), 1);
    turn(&mut saved, -45.);
    assert!(pixels(&saved) == first);
    let points = (33..55).map(|x| stamp(x as f32 + 0.5)).collect::<Vec<_>>();
    assert!(d.draw_brush_points(&id, &points, COLOR, params, false, None));
    // Starting a transform consumes pending paint before previewing.
    let complete = pixels(&d).to_vec();
    assert_ne!(first, complete);
    turn(&mut d, 27.);
    assert_eq!(d.undo_stack.len(), 2);
    assert!(d.undo(8));
    assert!(pixels(&d) == complete);
    assert!(d.undo(8));
    assert!(pixels(&d).iter().all(|&p| p == 0));
}

#[test]
fn scaling_a_square_pixel_stamp_preserves_its_actual_width() {
    use misa_rin_core::document::BrushDrawParams;
    use misa_rin_engine::cpu_brush::cpu_brush_single_stamp_point;
    use misa_rin_formats::brush_library::BrushPreset;
    for radius in [0.5, 1., 1.5, 3.5, 4.5] {
        let mut d = original();
        let id = d.selected_layer_id.clone();
        let mut params = BrushDrawParams::from_preset(&BrushPreset::default());
        params.shape = 2;
        params.snap_to_pixel = true;
        params.antialias_level = 0;
        params.hardness = 1.;
        params.hfade = 1.;
        params.vfade = 1.;
        params.flow = 1.;
        let point = cpu_brush_single_stamp_point(32.5, 32.5, radius, 2, false, 0, 0., true, false);
        d.begin_tile_undo(&id, 8);
        assert!(d.draw_brush_points(&id, &[point], COLOR, params, false, None));
        assert!(d.commit_tile_undo(8));
        let old = pixels(&d).to_vec();
        let area = old.iter().filter(|&&p| p == COLOR).count();
        assert!(area > 0);
        let v = d.begin_free_transform().unwrap();
        d.update_free_transform(v.translate_x, v.translate_y, 2., 3., 0.)
            .unwrap();
        assert_eq!(
            pixels(&d).iter().filter(|&&p| p == COLOR).count(),
            area * 6,
            "{radius}"
        );
        d.update_free_transform(v.translate_x, v.translate_y, 2., 3., 90.)
            .unwrap();
        assert_eq!(
            pixels(&d).iter().filter(|&&p| p == COLOR).count(),
            area * 6,
            "{radius}"
        );
        assert!(d.cancel_free_transform());
        assert!(pixels(&d) == old);
    }
}

#[test]
fn a_real_rotation_handle_drag_matches_the_saved_preview_after_stabilized_input() {
    use misa_rin_creative::{FreeTransformHandle, Point2};
    with_brush("drag", "cel", 6., |e| {
        e.set_streamline_strength(0.46).unwrap();
        let shared = e.shared_core();
        shared.lock().unwrap().prefs.stroke_stabilizer_strength = 0.37;
        draw(e, 50., |t| {
            (
                50.5 + t * 91.,
                89.5 + 18. * (t * 5.8).cos(),
                0.35 + 0.65 * t,
            )
        });
        e.begin_free_transform().unwrap();
        let mut core = shared.lock().unwrap();
        let d = core.active_doc();
        let original = pixels(d).to_vec();
        let before = d.undo_stack.len();
        let state = &d.free_transform.as_ref().unwrap().state;
        let handle = state.handle_position(
            FreeTransformHandle::Rotation,
            Some(state.rotation_handle_distance(d.view_zoom)),
        );
        let pivot = state.bounds.center();
        let radius = pivot.distance(handle);
        let point = |degrees: f64| {
            let (s, c) = degrees.to_radians().sin_cos();
            Point2::new(pivot.x + radius * s, pivot.y - radius * c)
        };
        let packets = [
            (POINTER_DOWN, 0.),
            (POINTER_MOVE, 17.),
            (POINTER_MOVE, 43.),
            (POINTER_MOVE, 37.),
            (POINTER_UP, 37.),
        ];
        for (i, (phase, angle)) in packets.into_iter().enumerate() {
            let p = point(angle);
            assert!(core.handle_pointer_event(
                phase,
                p.x,
                p.y,
                if phase == POINTER_UP { 0. } else { 1. },
                0.,
                0.,
                DEVICE_STYLUS,
                0,
                1000. + i as f64 * 5.
            ));
        }
        let d = core.active_doc();
        assert!((d.free_transform_view().rotation_deg - 37.).abs() < 1e-6);
        let preview = d.selected_layer().unwrap().pixels.clone();
        assert!(preview.as_slice() != original);
        assert!(preview.iter().all(|&px| px == 0 || px == COLOR));
        assert_eq!(count_components(&preview, 192), 1);
        drop(core);
        e.apply_free_transform().unwrap();
        let mut core = shared.lock().unwrap();
        let mut saved = disk_round_trip(core.build_project_document_for_save());
        assert!(pixels(&saved) == preview.as_slice());
        let d = core.active_doc_mut();
        assert!(Arc::ptr_eq(&d.selected_layer().unwrap().pixels, &preview));
        assert_eq!(d.undo_stack.len(), before + 1);
        turn(&mut saved, -37.);
        assert!(pixels(&saved) == original);
        assert!(d.undo(32));
        assert!(pixels(d) == original);
        assert!(d.redo(32));
        assert!(pixels(d) == preview.as_slice());
    });
}

#[test]
fn a_single_blank_sample_between_two_long_runs_stays_open_at_every_angle() {
    for vertical in [false, true] {
        let mut d = original();
        let raw = d.selected_layer_mut().unwrap().pixels_mut();
        for k in (10..31).chain(32..54) {
            let i = if vertical { k * N + 32 } else { 32 * N + k };
            raw[i] = COLOR;
        }
        let start = d.begin_free_transform().unwrap();
        for angle in -180..=180 {
            d.update_free_transform(start.translate_x, start.translate_y, 1., 1., angle as f64)
                .unwrap();
            let buf = pixels(&d);
            assert_eq!(count_components(buf, N), 2, "{angle}°, vertical={vertical}");
            assert!(buf.iter().filter(|&&p| p == COLOR).count() >= 28);
        }
    }
}

#[test]
fn a_dense_dot_screen_retains_the_number_and_colours_of_its_samples() {
    let mut d = original();
    let px = d.selected_layer_mut().unwrap().pixels_mut();
    let accent = 0xffa52431;
    for y in (16..=48).step_by(2) {
        for x in (16..=48).step_by(2) {
            px[y * N + x] = if (x + y) % 4 == 0 { COLOR } else { accent };
        }
    }
    let v = d.begin_free_transform().unwrap();
    for angle in 0..=90 {
        d.update_free_transform(v.translate_x, v.translate_y, 1., 1., angle as f64)
            .unwrap();
        let p = pixels(&d);
        assert_eq!(p.iter().filter(|&&x| x == COLOR).count(), 145, "{angle}");
        assert_eq!(p.iter().filter(|&&x| x == accent).count(), 144, "{angle}");
        assert_eq!(p.iter().filter(|&&x| x != 0).count(), 17 * 17);
    }
}

#[test]
fn returning_to_the_first_grid_after_another_stroke_restores_untouched_ink() {
    use misa_rin_creative::Affine2D;
    const BLUE: u32 = 0xff2266db;
    for (brush, size) in [("cel", 7.), ("pixel", 1.), ("pixel", 7.), ("pencil", 5.)] {
        with_brush("earlier", brush, size, |e| {
            draw(e, 50., |t| {
                (
                    40.5 + 111. * t,
                    100.5 + (5.7 * t).sin() * 22.,
                    0.08 + 0.92 * (t * std::f64::consts::PI).sin(),
                )
            });
            let shared = e.shared_core();
            let mut core = shared.lock().unwrap();
            let d = core.active_doc_mut();
            let old = pixels(d).to_vec();
            preview(d, 53., 0., 0.);
            let first = d.free_transform.as_ref().unwrap().state.bounds.center();
            assert!(d.apply_free_transform(32));
            drop(core);
            e.set_primary_color_argb(BLUE as _).unwrap();
            draw(e, 600., |t| (90.5 + t * 20., 26.5, 1.));
            let mut core = shared.lock().unwrap();
            let mut d = reopen(core.active_doc_mut());
            let v = d.begin_free_transform().unwrap();
            let second = d.free_transform.as_ref().unwrap().state.bounds.center();
            let delta = first.sub(second);
            let offset = delta.sub(Affine2D::rotation(-53f64.to_radians()).transform_point(delta));
            d.update_free_transform(
                v.translate_x + offset.x,
                v.translate_y + offset.y,
                1.,
                1.,
                -53.,
            )
            .unwrap();
            assert!(d.apply_free_transform(32));
            let buf = pixels(&d);
            let is_blue = |c: u32| c >> 24 != 0 && c & 0xffffff == BLUE & 0xffffff;
            assert!(buf.iter().copied().any(is_blue));
            assert!(!buf.iter().zip(&old).any(|(&p, &q)| is_blue(p) && q != 0));
            let mismatch = buf
                .iter()
                .zip(&old)
                .filter(|&(&p, &q)| !is_blue(p) && p != q)
                .count();
            assert_eq!(
                mismatch, 0,
                "{brush} {size} px: a later stroke changed the original pen footprint"
            );
        });
    }
}

#[test]
fn pixel_stamp_with_its_own_hardness_and_opacity_uses_the_original_brush_kernel() {
    use misa_rin_core::document::BrushDrawParams;
    use misa_rin_engine::cpu_brush::cpu_brush_single_stamp_point;
    use misa_rin_formats::brush_library::BrushPreset;

    // Rotating about a single snapped stamp's own centre leaves the pixel
    // pen aligned to the grid. The stamp should be identical, including any
    // translucency explicitly requested by the artist.
    for (alpha, hardness) in [(255, 1.), (128, 1.), (255, 0.7), (112, 0.4)] {
        let mut d = original();
        let id = d.selected_layer_id.clone();
        let mut params = BrushDrawParams::from_preset(&BrushPreset::default());
        params.shape = 2;
        params.snap_to_pixel = true;
        params.antialias_level = 0;
        params.hardness = hardness;
        params.hfade = 1.;
        params.vfade = 1.;
        params.flow = 1.;
        let color = (COLOR & 0x00ff_ffff) | (alpha << 24);
        let point = cpu_brush_single_stamp_point(32.5, 32.5, 4.5, 2, false, 0, 0., true, false);
        d.begin_tile_undo(&id, 8);
        assert!(d.draw_brush_points(&id, &[point], color, params, false, None));
        assert!(d.commit_tile_undo(8));
        let before = pixels(&d).to_vec();
        turn(&mut d, 31.);
        let diff = pixels(&d)
            .iter()
            .zip(&before)
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(diff, 0, "hardness={hardness} alpha={alpha}");
    }
}

#[test]
fn an_old_bitmap_can_be_saved_off_page_before_its_first_transform() {
    use misa_rin_protocol::misarin::CanvasAnchor;
    for moved in [true, false] {
        let mut d = original();
        let layer = d.selected_layer_id.clone();
        for x in 20..=49 {
            d.selected_layer_mut().unwrap().pixels_mut()[31 * N + x] = COLOR;
        }
        let old = pixels(&d).to_vec();
        assert!(d.selected_layer().unwrap().transform_source.is_none());
        if moved {
            assert!(d.begin_layer_adjust_preview(&layer, false));
            assert!(d.update_layer_adjust_preview(-75, -39));
            assert!(d.commit_layer_adjust_preview(16));
        } else {
            d.resize_canvas(16, N as _, CanvasAnchor::TopLeft, 16);
        }
        assert!(pixels(&d).iter().all(|&p| p == 0));
        let mut d = reopen(&mut d);
        turn(&mut d, 37.);
        let mut d = reopen(&mut d);
        if moved {
            preview(&mut d, -37., 75., 39.);
            assert!(d.apply_free_transform(8));
        } else {
            d.resize_canvas(N as _, N as _, CanvasAnchor::TopLeft, 16);
            turn(&mut d, -37.);
        }
        assert!(pixels(&d) == old);
    }
}

#[test]
fn a_dense_256_colour_sprite_rotates_without_new_colours_or_holes() {
    let mut d = original();
    let px = d.selected_layer_mut().unwrap().pixels_mut();
    let palette = (0u32..256)
        .map(|k| 0xff505050 + ((k & 7) << 16) + (((k >> 3) & 7) << 8) + (k >> 6))
        .collect::<Vec<_>>();
    for y in 16..48 {
        for x in 16..48 {
            let i = (y - 16) * 32 + x - 16;
            px[y * N + x] = palette[(i * 71) % 256];
        }
    }
    let v = d.begin_free_transform().unwrap();
    for angle in [1., 17., 29., 45., 63.25, 79., 91.] {
        d.update_free_transform(v.translate_x, v.translate_y, 1., 1., angle)
            .unwrap();
        let px = pixels(&d);
        assert!(
            px.iter().all(|&c| c == 0 || palette.contains(&c)),
            "{angle}°"
        );
        for y in 22..42 {
            assert!(
                px[y * N + 22..y * N + 42].iter().all(|c| c >> 24 == 255),
                "{angle}°"
            );
        }
    }
}

#[test]
fn mirrored_hairlines_remain_separate_and_unbroken_after_reopening() {
    use misa_rin_protocol::misarin::SymmetryMode;
    for (name, mode, count) in [
        ("pixel", SymmetryMode::Vertical, 2),
        ("cel", SymmetryMode::Vertical, 2),
        ("pixel", SymmetryMode::Both, 4),
        ("pixel", SymmetryMode::Radial, 6),
        ("cel", SymmetryMode::Radial, 6),
    ] {
        let size = 1.;
        with_brush("mirror", name, size, |e| {
            e.set_symmetry_axis(96., 96.).unwrap();
            if mode == SymmetryMode::Radial {
                e.set_symmetry_radial_count(count as i64).unwrap();
            }
            e.set_symmetry_mode(mode).unwrap();
            if count == 2 {
                draw(e, 100., |t| (27.5 + t * 43., 70.5 + t * 43., 1.));
            } else {
                draw(e, 100., |t| (32.5 + t * 40., 32.5 + t * 40., 1.));
            }
            let shared = e.shared_core();
            let mut core = shared.lock().unwrap();
            let mut saved = reopen(core.active_doc_mut());
            let original = pixels(&saved).to_vec();
            let v = saved.begin_free_transform().unwrap();
            for angle in [12., 23., 30., 45., 61., 73., -128.] {
                saved
                    .update_free_transform(v.translate_x, v.translate_y, 1., 1., angle)
                    .unwrap();
                let px = pixels(&saved);
                assert_eq!(
                    count_components(px, 192),
                    count,
                    "{name} {angle}° {count} copies"
                );
                assert!(px.iter().all(|&v| v == 0 || v == COLOR));
            }
            assert!(saved.apply_free_transform(8));
            turn(&mut saved, 128.);
            assert!(pixels(&saved) == original);
        });
    }
}

#[test]
fn a_long_edit_history_needs_no_undo_stack_or_extra_snapshots_per_turn() {
    use misa_rin_core::document::BrushDrawParams;
    use misa_rin_formats::brush_library::BrushPreset;
    let mut d = original();
    let id = d.selected_layer_id.clone();
    let mut params = BrushDrawParams::from_preset(&BrushPreset::default());
    params.shape = 2;
    params.snap_to_pixel = true;
    params.antialias_level = 0;
    params.hardness = 1.;
    params.flow = 1.;

    // Three batches of independent, alternating-colour marks. Limit undo
    // to five steps so that restoring the drawing cannot depend on the stack.
    for i in 0..144 {
        let x = 15.5 + (i % 12) as f32 * 3.;
        let y = 15.5 + (i / 12) as f32 * 3.;
        let col = if i % 2 == 0 { COLOR } else { 0xff392d89 };
        d.begin_tile_undo(&id, 5);
        assert!(d.draw_brush_stamp_params(&id, x, y, 0.5, col, params, false, None, 0));
        assert!(d.commit_tile_undo(5));
    }
    assert_eq!(d.undo_stack.len(), 5);
    let original = pixels(&d).to_vec();
    assert_eq!(original.iter().filter(|&&v| v != 0).count(), 144);
    let mut d = reopen(&mut d);
    assert!(d.undo_stack.is_empty());
    turn(&mut d, 27.);
    let size = |d: &mut LiveDocument| {
        d.to_project_document()
            .layers
            .last()
            .unwrap()
            .transform_source
            .as_ref()
            .unwrap()
            .len()
    };
    let first = size(&mut d);
    let rotated = pixels(&d).to_vec();
    assert_eq!(rotated.iter().filter(|&&v| v != 0).count(), 144);
    for _ in 0..8 {
        turn(&mut d, 13.5);
        turn(&mut d, -13.5);
    }
    assert_eq!(size(&mut d), first);
    assert!(pixels(&d) == rotated);
    let mut d = reopen(&mut d);
    turn(&mut d, -27.);
    assert!(pixels(&d) == original);
}

#[test]
fn feathered_selection_preserves_the_actual_coverage_of_a_hard_stamp() {
    use misa_rin_core::document::BrushDrawParams;
    use misa_rin_formats::brush_library::BrushPreset;
    let mut d = original();
    let id = d.selected_layer_id.clone();
    let mut params = BrushDrawParams::from_preset(&BrushPreset::default());
    params.shape = 2;
    params.snap_to_pixel = true;
    params.antialias_level = 0;
    params.hardness = 1.;
    params.flow = 1.;
    let stamp = |d: &mut LiveDocument, x, y, radius| {
        d.begin_tile_undo(&id, 8);
        assert!(d.draw_brush_stamp_params(&id, x, y, radius, COLOR, params, false, None, 0));
        assert!(d.commit_tile_undo(8));
    };
    stamp(&mut d, 17.5, 17.5, 1.);
    let mask = (0..N * N)
        .map(|i| match i % N {
            26..=29 => 1,
            30..=33 => 128,
            34..=37 => 255,
            _ => 0,
        })
        .collect();
    d.set_selection_mask_owned(Some(mask));
    stamp(&mut d, 32.5, 32.5, 10.);
    d.set_selection_mask_owned(None);
    let original = pixels(&d).to_vec();
    let mut d = reopen(&mut d);
    turn(&mut d, 37.);
    for px in [original.as_slice(), pixels(&d)] {
        for a in [1, 128, 255] {
            assert!(px.contains(&((COLOR & 0x00ff_ffff) | (a << 24))));
        }
        assert!(
            px.iter()
                .all(|&p| p == 0 || matches!(p >> 24, 1 | 128 | 255))
        );
    }
    turn(&mut d, -37.);
    assert!(pixels(&d) == original);
}

#[test]
fn first_stroke_over_a_sparse_import_preserves_the_origin_without_a_full_page_copy() {
    use misa_rin_core::document::BrushDrawParams;
    use misa_rin_formats::brush_library::BrushPreset;
    let mut d = original();
    let id = d.selected_layer_id.clone();
    d.selected_layer_mut().unwrap().pixels_mut()[22 * N + 19..22 * N + 45].fill(COLOR);
    let mut params = BrushDrawParams::from_preset(&BrushPreset::default());
    params.shape = 2;
    params.snap_to_pixel = true;
    params.antialias_level = 0;
    params.hardness = 1.;
    params.flow = 1.;
    d.begin_tile_undo(&id, 8);
    assert!(d.draw_brush_stamp_params(&id, 32.5, 40.5, 0.5, COLOR, params, false, None, 0));
    assert!(d.commit_tile_undo(8));
    let original = pixels(&d).to_vec();
    let project = d.to_project_document();
    let bytes = project
        .layers
        .last()
        .unwrap()
        .transform_source
        .as_ref()
        .unwrap();
    assert!(bytes.len() < N * N, "stored a full-size sparse base");
    let mut d = reopen(&mut d);
    turn(&mut d, 47.);
    assert_eq!(count_components(pixels(&d), N), 2);
    assert!(pixels(&d).iter().all(|&v| v == 0 || v == COLOR));
    turn(&mut d, -47.);
    assert!(pixels(&d) == original);
}

#[test]
fn a_flattened_fill_stays_on_its_side_of_a_redrawn_hairline() {
    const FILL: u32 = 0xff89d1a6;
    for paper in [0, 0xffeeecda] {
        for kind in 0..4 {
            let mut d = original();
            let within = |x: i32, y: i32| match kind {
                0 => x.abs() + y.abs() <= 16,
                1 => x.abs().max(y.abs()) <= 16,
                2 => x * x + y * y <= 16 * 16,
                _ => x.abs() * 2 + y.abs() * 3 <= 40,
            };
            let raw = d.selected_layer_mut().unwrap().pixels_mut();
            raw.fill(paper);
            for y in -20..=20 {
                for x in -20..=20 {
                    if within(x, y) {
                        let interior = within(x, y - 1)
                            && within(x, y + 1)
                            && within(x - 1, y)
                            && within(x + 1, y);
                        raw[(y + 32) as usize * N + (x + 32) as usize] =
                            if interior { FILL } else { COLOR };
                    }
                }
            }
            let v = d.begin_free_transform().unwrap();
            for a in 0..=90 {
                d.update_free_transform(v.translate_x, v.translate_y, 1., 1., a as f64)
                    .unwrap();
                let p = pixels(&d);
                let ink = p
                    .iter()
                    .map(|&v| if v == COLOR { v } else { 0 })
                    .collect::<Vec<_>>();
                assert_eq!(count_components(&ink, N), 1, "shape {kind} at {a}°");
                // The closed face is determined by the redrawn line alone.
                // Every pixel within must be filled and none may escape.
                let mut inside = vec![false; N * N];
                let mut pending = vec![32 * N + 32];
                while let Some(i) = pending.pop() {
                    if inside[i] || p[i] == COLOR {
                        continue;
                    }
                    assert!(
                        i >= N && i + N < N * N && i % N != 0 && i % N != N - 1,
                        "open at {a}°"
                    );
                    inside[i] = true;
                    pending.extend([i - 1, i + 1, i - N, i + N]);
                }
                assert!(
                    p.iter().zip(&inside).all(|(&c, &f)| (c == FILL) == f
                        && (c == FILL || c == COLOR || c == paper || c == 0)),
                    "wrong face at {a}°, shape {kind} on {paper:#x}"
                );
            }
        }
    }
}

#[test]
fn translucent_cel_hairlines_cover_the_same_path_once_per_stroke() {
    with_engine("translucent", |e| {
        // Each stroke crosses itself. Its opacity is a Wash property,
        // independent of whether the crossing hits a sample more than once.
        let mut reference = Vec::new();
        for color in [COLOR, 0x80df3928] {
            prepare_brush(e, "cel", 1.);
            e.set_primary_color_argb(color as _).unwrap();
            draw(e, 100., |t| {
                let r = t * std::f64::consts::TAU;
                (96.5 + r.sin() * 49., 96.5 + (2. * r).sin() * 23., 1.)
            });
            let shared = e.shared_core();
            let mut core = shared.lock().unwrap();
            let mut d = reopen(core.active_doc_mut());
            let original = pixels(&d).to_vec();
            let v = d.begin_free_transform().unwrap();
            for angle in 1..90 {
                d.update_free_transform(v.translate_x, v.translate_y, 1., 1., angle as f64)
                    .unwrap();
                let p = pixels(&d);
                assert!(
                    p.iter().all(|&v| v == 0 || v == color),
                    "opacity at {angle}°"
                );
                assert_eq!(count_components(p, 192), 1, "line at {angle}°, {color:#x}");
                let occupied = p
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &v)| (v != 0).then_some(i))
                    .collect::<Vec<_>>();
                if color == COLOR {
                    reference.push(occupied);
                } else {
                    assert_eq!(occupied, reference[angle - 1]);
                }
            }
            assert!(d.apply_free_transform(8));
            turn(&mut d, -89.);
            assert!(pixels(&d) == original);
        }
    });
}

#[test]
fn a_one_cell_gap_between_native_strokes_remains_open_after_reopening() {
    with_engine("straight-break", |e| {
        for (brush, size, advance, pressure) in [
            ("pixel", 1., 2., 1.),
            ("cel", 1., 2., 1.),
            ("cel", 4., 4., 0.8),
        ] {
            for vertical in [false, true] {
                prepare_brush(e, brush, size);
                let track = |u| {
                    if vertical {
                        (96.5, u, pressure)
                    } else {
                        (u, 96.5, pressure)
                    }
                };
                // Deliberately unequal arm lengths put the gap off-centre.
                // Draw the second arm in the opposite direction.
                draw(e, 30., |t| track(55.5 + t * 40.));
                draw(e, 560., |t| track(95.5 + advance + (1. - t) * 39.));
                let shared = e.shared_core();
                let mut core = shared.lock().unwrap();
                let mut d = reopen(core.active_doc_mut());
                let original = pixels(&d).to_vec();
                assert_eq!(count_components(&original, 192), 2);
                let v = d.begin_free_transform().unwrap();
                for a in 0..=90 {
                    d.update_free_transform(v.translate_x, v.translate_y, 1., 1., a as f64)
                        .unwrap();
                    let p = pixels(&d);
                    assert_eq!(
                        count_components(p, 192),
                        2,
                        "{brush} {size} at {a}°, vertical={vertical}"
                    );
                    assert!(p.iter().all(|&v| v == 0 || v == COLOR));
                    assert!(p.iter().filter(|&&v| v != 0).count() >= 54);
                }
                assert!(d.apply_free_transform(8));
                turn(&mut d, -90.);
                assert!(pixels(&d) == original);
            }
        }
    });
}

// Selection-aware free transform uses the same geometry as a whole-layer
// turn when the selection contains all the ink with a matching pivot.
#[test]
fn a_selected_native_curve_uses_the_original_stroke_and_pressure() {
    use misa_rin_creative::Point2;
    with_engine("selected-pressure", |e| {
        for (i, (brush, size)) in [("pixel", 1.), ("cel", 9.), ("pencil", 6.)]
            .into_iter()
            .enumerate()
        {
            prepare_brush(e, brush, size);
            draw(e, 1000. * i as f64 + 1., |t| {
                (56.5 + 79. * t, 90.5 + (6. * t).sin() * 17., 0.35 + t * 0.65)
            });
            let shared = e.shared_core();
            let mut core = shared.lock().unwrap();
            let d = core.active_doc_mut();
            let raw = pixels(d).to_vec();
            let pos = d.begin_free_transform().unwrap();
            let b = d.free_transform.as_ref().unwrap().state.bounds;
            d.update_free_transform(pos.translate_x, pos.translate_y, 1., 1., 33.)
                .unwrap();
            let projected = pixels(d).to_vec();
            d.cancel_free_transform();
            d.set_selection_rect(
                Point2::new(b.left - 6., b.top - 6.),
                Point2::new(b.right + 5., b.bottom + 5.),
                false,
                false,
            );
            turn(d, 14.);
            turn(d, 19.);
            assert!(
                pixels(d) == projected,
                "{brush} diverged from the same uncut curve"
            );
            let mut restored = reopen(d);
            turn(&mut restored, -15.);
            turn(&mut restored, 15.);
            assert!(pixels(&restored) == projected);
            turn(d, -33.);
            assert!(pixels(d) == raw);
        }
    });
}

#[test]
fn selection_tool_pointer_drag_commit_and_direct_command_have_identical_results() {
    use misa_rin_creative::Point2;
    with_brush("selected-drag", "pixel", 1., |e| {
        draw(e, 10., |t| (16.5 + 154. * t, 96.5, 1.));
        e.select_tool(CanvasTool::Selection).unwrap();
        let shared = e.shared_core();
        {
            let mut core = shared.lock().unwrap();
            let d = core.active_doc_mut();
            d.view_zoom = 2.;
            d.set_selection_rect(Point2::new(56., 64.), Point2::new(119., 127.), false, false);
        }
        e.begin_free_transform().unwrap();
        let preview = {
            let mut c = shared.lock().unwrap();
            for (k, (phase, x, y)) in [
                (POINTER_DOWN, 88., 96.),
                (POINTER_MOVE, 98., 120.),
                (POINTER_UP, 98., 120.),
            ]
            .into_iter()
            .enumerate()
            {
                c.handle_pointer_event(
                    phase,
                    x,
                    y,
                    1.,
                    0.,
                    0.,
                    DEVICE_STYLUS,
                    0,
                    600. + 10. * k as f64,
                );
            }
            let d = c.active_doc();
            let s = d.selection_state();
            assert_eq!(
                (s.bounds_x, s.bounds_y, s.bounds_w, s.bounds_h),
                (66, 88, 64, 64)
            );
            assert_eq!(pixels(d)[96 * 192 + 24], COLOR);
            assert_eq!(pixels(d)[96 * 192 + 150], COLOR);
            assert_eq!(pixels(d)[96 * 192 + 78], 0);
            assert_eq!(pixels(d)[120 * 192 + 88], COLOR);
            pixels(d).to_vec()
        };
        e.apply_free_transform().unwrap();
        e.undo().unwrap();
        {
            let c = shared.lock().unwrap();
            assert_eq!(c.active_doc().selection_state().bounds_x, 56);
            assert_eq!(pixels(c.active_doc())[96 * 192 + 78], COLOR);
        }
        e.apply_free_transform_direct(66., 88., 1., 1., 0.).unwrap();
        let c = shared.lock().unwrap();
        assert!(pixels(c.active_doc()) == preview);
        assert_eq!(c.active_doc().selection_state().bounds_y, 88);
    });
}

#[test]
fn selected_ink_can_be_edited_saved_and_brought_back_from_off_page() {
    use misa_rin_creative::Point2;
    with_brush("selection-hidden", "pixel", 1., |e| {
        draw(e, 0., |t| (16.5 + 154. * t, 96.5, 1.));
        let shared = e.shared_core();
        {
            let mut c = shared.lock().unwrap();
            let d = c.active_doc_mut();
            d.set_selection_rect(Point2::new(56., 64.), Point2::new(119., 127.), false, false);
            preview(d, 0., 0., -120.);
            assert!(d.apply_free_transform(32));
            d.set_selection_mask_owned(None);
        }
        draw(e, 550., |t| (10.5 + 170. * t, 19.5, 1.));
        let mut c = shared.lock().unwrap();
        let mut restored = reopen(c.active_doc_mut());
        preview(&mut restored, 0., 0., 64.);
        assert!(restored.apply_free_transform(32));
        for x in 22..166 {
            assert_eq!(
                pixels(&restored)[40 * 192 + x] == COLOR,
                (56..120).contains(&x)
            );
            assert_eq!(
                pixels(&restored)[160 * 192 + x] == COLOR,
                !(56..120).contains(&x)
            );
            assert_eq!(pixels(&restored)[83 * 192 + x], COLOR);
        }
    });
}

#[test]
fn mask_that_follows_a_one_pixel_native_stroke_keeps_one_component() {
    with_brush("selected-hairline", "pixel", 1., |e| {
        draw(e, 1., |t| (44.5 + 102. * t, 44.5 + 102. * t, 1.));
        draw(e, 500., |t| (154.5 + 18. * t, 26.5, 1.));
        let shared = e.shared_core();
        let mut core = shared.lock().unwrap();
        let d = core.active_doc_mut();
        let m: Vec<u8> = pixels(d)
            .iter()
            .enumerate()
            .map(|(i, &p)| if i / 192 > 32 && p != 0 { 255 } else { 0 })
            .collect();
        d.set_selection_mask_owned(Some(m));
        let s = d.begin_free_transform().unwrap();
        let mut gaps = Vec::new();
        for angle in 1..90 {
            d.update_free_transform(s.translate_x, s.translate_y, 1., 1., angle as f64)
                .unwrap();
            if count_components(pixels(d), 192) != 2 {
                gaps.push(angle);
            }
        }
        assert!(gaps.is_empty(), "lost at {:?}", gaps);
    });
}

#[test]
fn moving_a_single_pixel_pen_line_leaves_no_part_of_the_old_line_after_reopen_and_turn() {
    with_brush("selected-erasure", "pixel", 1., |e| {
        draw(e, 1., |t| (55.5 + 76. * t, 55.5 + 76. * t, 1.));
        draw(e, 600., |t| (56.5 + 12. * t, 126.5, 1.));
        let shared = e.shared_core();
        let mut core = shared.lock().unwrap();
        let d = core.active_doc_mut();
        let m = pixels(d)
            .iter()
            .enumerate()
            .map(|(i, &p)| if p != 0 && i % 192 == i / 192 { 255 } else { 0 })
            .collect();
        d.set_selection_mask_owned(Some(m));
        preview(d, 0., 19., -16.);
        d.apply_free_transform(32);
        let mut d = reopen(d);
        let s = d.begin_free_transform().unwrap();
        let mut remnants = Vec::new();
        for angle in 1..90 {
            d.update_free_transform(s.translate_x, s.translate_y, 1., 1., angle as f64)
                .unwrap();
            if count_components(pixels(&d), 192) != 2 {
                remnants.push(angle);
            }
        }
        assert!(remnants.is_empty(), "cut left marks at {:?}", remnants);
    });
}

#[test]
fn selection_edits_cannot_write_a_live_preview_to_the_history() {
    use misa_rin_creative::Point2;
    with_brush("selection-preview-history", "cel", 4., |e| {
        draw(e, 0., |t| (29.5 + 113. * t, 96.5, 1.));
        let shared = e.shared_core();
        let (raw, mask, n) = {
            let mut c = shared.lock().unwrap();
            let d = c.active_doc_mut();
            d.set_selection_rect(Point2::new(44., 77.), Point2::new(144., 116.), false, false);
            (
                pixels(d).to_vec(),
                d.selection_mask.clone(),
                d.undo_stack.len(),
            )
        };
        e.begin_free_transform().unwrap();
        e.update_free_transform(38., 78., 1.25, 1., 33.).unwrap();
        assert!(e.deselect().is_err());
        assert!(e.select_all().is_err());
        assert!(e.invert_selection().is_err());
        assert!(e.cut_selection().is_err());
        assert!(e.delete_selection_pixels().is_err());
        assert!(e.fill_selected_layers().is_err());
        e.undo().unwrap();
        let c = shared.lock().unwrap();
        let d = c.active_doc();
        assert!(d.free_transform.is_none());
        assert_eq!(d.undo_stack.len(), n);
        assert_eq!(d.selection_mask, mask);
        assert!(pixels(d) == raw);
    });
}
