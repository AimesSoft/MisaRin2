//! Compare the selection with real brush output, including the native live-preview path.
use misa_rin_core::{
    MisaRinEngine,
    core_state::{
        CoreState, DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_STYLUS_ERASER, MOD_ALT, POINTER_CANCEL,
        POINTER_DOWN, POINTER_MOVE, POINTER_UP,
    },
};
use misa_rin_formats::brush_library::BrushShape;
use misa_rin_protocol::misarin::{CanvasTool, WorkspaceCommands, SelectionPenMode};
use std::sync::Mutex;

const W: usize = 136;
const H: usize = 80;
static LOCK: Mutex<()> = Mutex::new(());

fn with_canvas(run: impl FnOnce(&mut CoreState)) {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("misarin-selection-brush-{}", std::process::id()));
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("selection".into(), W as i64, H as i64, 0)
        .unwrap();
    let shared = engine.shared_core();
    {
        let mut core = shared.lock().unwrap();
        core.brush_library.select_preset("pen");
        core.prefs.pen_stroke_width = 16.0;
        core.selection_pen_size = 16.0;
        core.prefs.stylus_pressure_enabled = true;
        core.prefs.selection_pen_pressure_enabled = true;
        core.prefs.simulate_pen_pressure = false;
        core.active_doc_mut().view_zoom = 1.0;
        run(&mut core);
    }
    drop(shared);
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
}

fn stroke(core: &mut CoreState, device: u32, modifiers: u32, end: u32, preview: bool) {
    let mut frame = vec![0; W * H * 4];
    for (i, (kind, x, y, p)) in [
        (POINTER_DOWN, 10.25, 15.75, 0.55),
        (POINTER_MOVE, 51.5, 51., 0.91),
        (POINTER_MOVE, 74., 65., 0.65),
        (POINTER_MOVE, 106., 34.5, 0.45),
        (end, 126., 21.25, 0.),
    ]
    .into_iter()
    .enumerate()
    {
        core.handle_pointer_event(
            kind,
            x,
            y,
            p,
            0.,
            0.,
            device,
            modifiers,
            100. + i as f64 * 9.,
        );
        if preview && kind != end {
            let before = core.active_doc().selection_mask.as_deref().cloned();
            for _ in 0..2 {
                assert_eq!(core.write_canvas_dirty_bgra(Some(&mut frame), true).0, 2);
                assert!(
                    frame.chunks_exact(4).any(|p| p[3] > 0),
                    "missing live dab at {i}"
                );
                assert_eq!(core.active_doc().selection_mask.as_deref(), before.as_ref());
            }
        }
    }
}

#[test]
fn selection_is_the_alpha_of_the_same_freehand_brush() {
    with_canvas(|core| {
        let idx = core.active_doc().selected_layer_index().unwrap();
        for (device, square, hollow, aa, smooth) in [
            (DEVICE_MOUSE, false, false, 1, false),
            (DEVICE_STYLUS, false, false, 7, true),
            (DEVICE_MOUSE, true, false, 0, false),
            (DEVICE_MOUSE, false, true, 4, true),
        ] {
            let mut preset = core.active_brush_preset();
            preset.shape = if square {
                BrushShape::Square
            } else {
                BrushShape::Circle
            };
            preset.snap_to_pixel = square;
            preset.hollow_enabled = hollow;
            preset.hollow_ratio = 0.55;
            preset.hollow_erase_occluded_parts = false;
            preset.opacity = if device == DEVICE_STYLUS { 0.7 } else { 1. };
            core.brush_library.save_preset(preset).unwrap();
            core.prefs.pen_antialias_level = aa;
            core.prefs.primary_color = 0xff00_0000;
            core.prefs.brush_tools_eraser_mode = false;
            core.prefs.streamline_strength = if smooth { 0.7 } else { 0. };
            core.prefs.stroke_stabilizer_strength = if smooth { 0.33 } else { 0. };
            core.active_tool = CanvasTool::Pen;
            let doc = core.active_doc_mut();
            doc.set_selection_mask_owned(None);
            doc.layers[idx].locked = false;
            doc.layers[idx].set_pixels_owned(vec![0; W * H]);
            stroke(core, device, 0, POINTER_UP, false);
            let expected: Vec<_> = core.active_doc().layers[idx]
                .pixels
                .iter()
                .map(|p| (p >> 24) as u8)
                .collect();
            assert!(expected.iter().any(|&a| a > 0));
            if aa > 0 {
                assert!(expected.iter().any(|&a| a > 0 && a < 255));
            }

            core.active_tool = CanvasTool::SelectionPen;
            core.prefs.primary_color = 0x0100_ff00;
            core.prefs.brush_tools_eraser_mode = true;
            let doc = core.active_doc_mut();
            doc.layers[idx].locked = true;
            doc.layers[idx].set_pixels_owned(vec![0; W * H]);
            doc.mark_full_dirty();
            let generation = doc.layers[idx].pixel_gen;
            let undo = doc.undo_stack.len();
            stroke(core, device, 0, POINTER_UP, true);
            let doc = core.active_doc();
            let mask = doc.selection_mask.as_ref().unwrap();
            assert_eq!(
                mask.iter().zip(&expected).filter(|(m, a)| m != a).count(),
                0,
                "AA {aa}"
            );
            assert_eq!(doc.layers[idx].pixel_gen, generation);
            assert!(doc.layers[idx].pixels.iter().all(|&p| p == 0));
            assert_eq!(doc.undo_stack.len(), undo + 1);
            assert!(doc.tile_undo_recorder.is_none());
        }
    });
}

#[test]
fn soft_selection_erase_preserves_history_and_cancel_restores_the_original() {
    with_canvas(|core| {
        core.active_tool = CanvasTool::SelectionPen;
        core.prefs.pen_antialias_level = 5;
        core.prefs.streamline_strength = 0.;
        let doc = core.active_doc_mut();
        doc.set_selection_mask_owned(Some(vec![255; W * H]));
        stroke(core, DEVICE_MOUSE, MOD_ALT, POINTER_UP, true);
        let doc = core.active_doc_mut();
        let erased = doc.selection_mask.clone().unwrap();
        assert!(erased.contains(&0));
        assert!(erased.iter().any(|&a| a > 0 && a < 255));
        assert!(doc.undo(32));
        assert!(
            doc.selection_mask
                .as_ref()
                .unwrap()
                .iter()
                .all(|&a| a == 255)
        );
        stroke(core, DEVICE_MOUSE, MOD_ALT, POINTER_CANCEL, true);
        let doc = core.active_doc_mut();
        assert!(
            doc.selection_mask
                .as_ref()
                .unwrap()
                .iter()
                .all(|&a| a == 255)
        );
        assert!(doc.redo(32));
        assert_eq!(doc.selection_mask.as_ref(), Some(&erased));
        doc.set_selection_mask_owned(None);
        stroke(core, DEVICE_MOUSE, 0, POINTER_UP, false);
        assert!(
            core.active_doc()
                .selection_mask
                .as_ref()
                .unwrap()
                .iter()
                .zip(erased.iter())
                .all(|(&a, &b)| a == 255 - b)
        );
    });
}

#[test]
fn tablet_takeover_replaces_mouse_dab_and_pen_tail_always_erases() {
    with_canvas(|core| {
        core.active_tool = CanvasTool::SelectionPen;
        core.prefs.streamline_strength = 0.;
        let draw = |core: &mut CoreState, first| {
            for (kind, x, p, device) in [
                (POINTER_DOWN, 15., 0., first),
                (POINTER_MOVE, 52., 0.6, DEVICE_STYLUS),
                (POINTER_MOVE, 97., 0.85, DEVICE_STYLUS),
                (POINTER_UP, 97., 0., DEVICE_STYLUS),
            ] {
                core.handle_pointer_event(kind, x, 32., p, 0., 0., device, 0, x + kind as f64);
            }
            core.active_doc().selection_mask.clone().unwrap()
        };
        let expected = draw(core, DEVICE_STYLUS);
        assert!(core.active_doc_mut().undo(32));
        let undo = core.active_doc().undo_stack.len();
        assert_eq!(draw(core, DEVICE_MOUSE), expected);
        assert_eq!(core.active_doc().undo_stack.len(), undo + 1);
        for mode in [SelectionPenMode::Add, SelectionPenMode::Erase] {
            core.selection_pen_mode = mode;
            core.active_doc_mut()
                .set_selection_mask_owned(Some(vec![255; W * H]));
            stroke(core, DEVICE_STYLUS_ERASER, 0, POINTER_UP, false);
            assert!(
                core.active_doc()
                    .selection_mask
                    .as_ref()
                    .unwrap()
                    .contains(&0)
            );
        }
    });
}

#[test]
fn painted_mask_and_bucket_fill_keep_the_same_antialiased_edges() {
    use misa_rin_protocol::misarin::SwallowColorLineMode;
    with_canvas(|core| {
        core.active_tool = CanvasTool::SelectionPen;
        core.prefs.pen_antialias_level = 2;
        core.prefs.streamline_strength = 0.;
        core.selection_pen_size = 21.;
        for i in 0..=97 {
            let t = f64::from(i.min(96)) / 96.;
            let x = 17. + 102. * t;
            let y = 40. - 21. * (t * std::f64::consts::TAU).sin();
            let event = match i {
                0 => POINTER_DOWN,
                97 => POINTER_UP,
                _ => POINTER_MOVE,
            };
            core.handle_pointer_event(event, x, y, 1., 0., 0., DEVICE_MOUSE, 0, 4. * i as f64);
        }
        let mask = core.active_doc().selection_mask.clone().unwrap();
        assert!(mask.iter().filter(|&&m| m > 0 && m < 255).count() > 100);
        let render = |core: &mut CoreState| {
            let mut bytes = vec![0; W * H * 4];
            assert_eq!(core.write_canvas_dirty_bgra(Some(&mut bytes), true).0, 2);
            bytes
        };
        let tinted = render(core);
        for (pixel, &m) in tinted.chunks_exact(4).zip(mask.iter()) {
            assert_eq!(pixel[3], ((51 * m as u16 + 127) / 255) as u8);
        }
        core.active_tool = CanvasTool::Bucket;
        assert!(core.active_doc_mut().apply_bucket_fill(
            68,
            40,
            0xff2966df,
            0,
            0,
            0,
            false,
            true,
            false,
            SwallowColorLineMode::All,
            16
        ));
        let filled = render(core);
        for (pixel, &m) in filled.chunks_exact(4).zip(mask.iter()) {
            assert_eq!(pixel[3], m);
        }
        if let Ok(output) = std::env::var("MISARIN_SELECTION_PREVIEW") {
            let image = image::RgbImage::from_fn(W as u32 * 2 + 1, H as u32, |x, y| {
                let x = x as usize;
                if x == W {
                    return image::Rgb([228, 230, 236]);
                }
                let frame = if x < W { &tinted } else { &filled };
                let at = (y as usize * W + x % (W + 1)) * 4;
                let bg = 255 - frame[at + 3];
                image::Rgb([frame[at + 2] + bg, frame[at + 1] + bg, frame[at] + bg])
            });
            image::imageops::resize(
                &image,
                image.width() * 4,
                image.height() * 4,
                image::imageops::FilterType::Nearest,
            )
            .save(output)
            .unwrap();
        }
    });
}
