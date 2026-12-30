//! Exercise the standalone Smudge tool with the marker swatch's canvas and stroke paths.
use std::{fs, sync::Mutex, time::SystemTime};

use misa_rin_core::{
    MisaRinEngine,
    core_state::{
        DEVICE_MOUSE, DEVICE_STYLUS, POINTER_CANCEL, POINTER_DOWN, POINTER_MOVE, POINTER_UP,
    },
    misarin_bridge_pointer_event,
    native_bridge::current_pixel_revision,
};
use misa_rin_creative::Point2;
use misa_rin_protocol::misarin::{CanvasTool, CanvasCommands, WorkspaceCommands, SymmetryMode};

static BRIDGE_LOCK: Mutex<()> = Mutex::new(());
const W: usize = 248;
const H: usize = 160;
const SEAM: usize = W / 2;
// Only green varies, so intermediate values directly measure color exchange.
const RED: u32 = 0xFFFF_0000;
const YELLOW: u32 = 0xFFFF_FF00;

fn with_swatch(left: u32, right: u32, check: impl FnOnce(&mut MisaRinEngine)) {
    let _lock = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let id = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("misarin-marker-{}-{id}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(W as i64, H as i64).unwrap();
    engine.select_tool(CanvasTool::Smudge).unwrap();
    engine.set_streamline_enabled(false).unwrap();
    engine.set_smudge_params(72.0, 0.42, 0.78).unwrap();
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        for row in doc
            .selected_layer_mut()
            .unwrap()
            .pixels_mut()
            .chunks_exact_mut(W)
        {
            row[..SEAM].fill(left);
            row[SEAM..].fill(right);
        }
        doc.mark_changed(true);
    }
    check(&mut engine);
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

fn pixels(engine: &MisaRinEngine) -> Vec<u32> {
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    guard.active_doc().selected_layer().unwrap().pixels.to_vec()
}

fn stroke((x, y): (f64, f64), end: (f64, f64), steps: usize, start_ms: f64) {
    let send = |kind, x, y, pressure, i: usize| {
        let t = start_ms + i as f64 * 4.0;
        misarin_bridge_pointer_event(kind, x, y, pressure, 0.0, 0.0, DEVICE_STYLUS, 0, t);
    };
    send(POINTER_DOWN, x, y, 1.0, 0);
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        send(
            POINTER_MOVE,
            x + (end.0 - x) * t,
            y + (end.1 - y) * t,
            1.0,
            i,
        );
    }
    send(POINTER_UP, end.0, end.1, 0.0, steps + 1);
}

fn green(pixel: u32) -> u32 {
    (pixel >> 8) & 255
}

fn seam_event(kind: u32, y: f64, ms: f64) {
    let pressure = if matches!(kind, POINTER_UP | POINTER_CANCEL) {
        0.0
    } else {
        1.0
    };
    misarin_bridge_pointer_event(kind, SEAM as f64, y, pressure, 0., 0., DEVICE_MOUSE, 0, ms);
}

// The native canvas uploads only the reported rectangle after its initial frame.
fn presented_frame(engine: &MisaRinEngine, previous: &[u32]) -> Vec<u32> {
    let core = engine.shared_core();
    let mut bgra = vec![0; W * H * 4];
    let (status, _, _, x, y, w, h) = core
        .lock()
        .unwrap()
        .write_canvas_dirty_bgra(Some(&mut bgra), previous.is_empty());
    assert!(status >= 0);
    let mut frame = previous.to_vec();
    frame.resize(W * H, 0);
    for row in 0..h as usize {
        let start = (y as usize + row) * W + x as usize;
        for col in 0..w as usize {
            let offset = 4 * (row * w as usize + col);
            frame[start + col] = u32::from_le_bytes(bgra[offset..offset + 4].try_into().unwrap());
        }
    }
    frame
}

fn check_live_smudge(virtual_pressure: bool) {
    with_swatch(RED, YELLOW, |engine| {
        engine.set_simulate_pressure(virtual_pressure).unwrap();
        engine.set_primary_color_hex("#0000ff".into()).unwrap();
        let before = presented_frame(engine, &[]);
        assert!(before == pixels(engine));
        let end_y = if virtual_pressure { 80. } else { 49. };
        let drag = |start: f64| {
            seam_event(POINTER_DOWN, 48., start);
            if virtual_pressure {
                for i in 1..=8 {
                    seam_event(POINTER_MOVE, 48. + i as f64 * 4., start + i as f64 * 8.);
                }
            } else {
                // One pixel is less than the nominal five-pixel dab spacing.
                seam_event(POINTER_MOVE, end_y, start + 8.);
            }
        };
        let rev = current_pixel_revision();
        drag(0.);
        assert!(
            current_pixel_revision() > rev,
            "no update requested before lift"
        );
        let live = presented_frame(engine, &before);
        assert!(
            live.iter().all(|p| p & 0xff == 0),
            "preview painted blue foreground"
        );
        assert!(
            live.iter().any(|&p| (1..255).contains(&green(p))),
            "no live mixing"
        );
        assert!(
            presented_frame(engine, &[]) == live,
            "reading a second frame deposited more ink"
        );
        let rev = current_pixel_revision();
        seam_event(POINTER_CANCEL, end_y, 96.);
        assert!(
            current_pixel_revision() > rev,
            "cancel did not request a frame"
        );
        assert!(
            presented_frame(engine, &live) == before,
            "cancel did not erase preview"
        );
        assert!(pixels(engine) == before, "cancel changed the layer");

        drag(200.);
        let preview = presented_frame(engine, &before);
        assert!(preview == live, "cancel left ink in the tip");
        assert!(presented_frame(engine, &[]) == preview);
        seam_event(POINTER_UP, end_y, 296.);
        let committed = pixels(engine);
        assert!(
            committed == preview,
            "lifting at the same point changed the stroke"
        );
        assert!(presented_frame(engine, &preview) == committed);
        engine.undo().unwrap();
        assert!(
            pixels(engine) == before,
            "one undo must also remove the tip"
        );

        // Replay with no intermediate frame pulls, as on a busy display.
        drag(400.);
        seam_event(POINTER_UP, end_y, 496.);
        assert!(
            pixels(engine) == committed,
            "frame count affected the finished stroke"
        );
    });
}

#[test]
fn live_smudge_before_first_full_spacing() {
    check_live_smudge(false);
}

#[test]
fn live_smudge_inside_virtual_pressure_window() {
    check_live_smudge(true);
}

#[test]
fn live_smudge_commits_motion_delivered_only_on_lift_and_undoes_once() {
    with_swatch(RED, YELLOW, |engine| {
        let before = presented_frame(engine, &[]);
        seam_event(POINTER_DOWN, 30., 0.);
        seam_event(POINTER_MOVE, 45., 16.);
        let live = presented_frame(engine, &before);
        let tail = 114 * W + SEAM;
        assert_eq!(live[tail], YELLOW);
        seam_event(POINTER_UP, 120., 96.);
        let after = presented_frame(engine, &live);
        assert!(
            (1..255).contains(&green(after[tail])),
            "lost the final move at lift"
        );
        assert!(pixels(engine) == after);
        engine.undo().unwrap();
        assert!(presented_frame(engine, &after) == before);
    });
}

#[test]
fn along_seam_mixes_both_sides_and_repeated_passes_widen_the_transition() {
    with_swatch(RED, YELLOW, |engine| {
        let mixed_area = |px: &[u32]| {
            px.iter()
                .filter(|&&p| (32..=223).contains(&green(p)))
                .count()
        };
        let top = (124.0, 32.0);
        let bottom = (124.0, 128.0);
        stroke(top, bottom, 48, 0.0);
        let once = pixels(engine);
        let center = &once[W * (H / 2)..W * (H / 2 + 1)];
        assert!(mixed_area(&center[..SEAM]) >= 4, "red side stayed hard");
        assert!(mixed_area(&center[SEAM..]) >= 4, "yellow side stayed hard");

        stroke(bottom, top, 48, 300.0);
        stroke(top, bottom, 48, 600.0);
        let repeated = pixels(engine);
        assert!(mixed_area(&repeated) > mixed_area(&once));
        for row in repeated.chunks_exact(W) {
            assert!(row[..SEAM - 36].iter().all(|&p| p == RED));
            assert!(row[SEAM + 36..].iter().all(|&p| p == YELLOW));
            assert!(row.iter().all(|&p| p >> 24 == 255));
        }
    });
}

#[test]
fn crossing_carries_color_in_the_stroke_direction_even_with_subpixel_events() {
    with_swatch(RED, YELLOW, |engine| {
        let original = pixels(engine);
        let left = (49.0, 80.0);
        let right = (199.0, 80.0);
        for (from, to, steps, time) in [(left, right, 15, 0.0), (right, left, 600, 200.0)] {
            stroke(from, to, steps, time);
            let after = pixels(engine);
            let mut into_red = 0;
            let mut into_yellow = 0;
            for row in after.chunks_exact(W) {
                into_red += row[..SEAM].iter().map(|&p| green(p)).sum::<u32>();
                into_yellow += row[SEAM..].iter().map(|&p| 255 - green(p)).sum::<u32>();
            }
            assert!(into_red > 0 && into_yellow > 0);
            if from.0 < to.0 {
                assert!(into_yellow > into_red, "expected red to travel right");
            } else {
                assert!(into_red > into_yellow, "expected yellow to travel left");
            }
            engine.undo().unwrap();
            assert!(
                pixels(engine) == original,
                "one undo must restore the swatch"
            );
        }
    });
}

#[test]
fn uniform_paint_keeps_its_exact_color() {
    let color = 0xFF31_72AB;
    with_swatch(color, color, |engine| {
        stroke((35.0, 44.0), (210.0, 110.0), 32, 0.0);
        assert!(pixels(engine).iter().all(|&p| p == color));
    });
}

#[test]
fn mirror_tips_do_not_exchange_ink_and_a_new_stroke_starts_clean() {
    with_swatch(RED, YELLOW, |engine| {
        let original = pixels(engine);
        // Load the tip from the left, then lift and work on the right.
        stroke((54.0, 32.0), (54.0, 128.0), 12, 0.0);
        stroke((194.0, 32.0), (194.0, 128.0), 12, 100.0);
        engine.set_symmetry_axis(124.0, 80.0).unwrap();
        engine.set_symmetry_mode(SymmetryMode::Vertical).unwrap();
        stroke((54.0, 32.0), (54.0, 128.0), 12, 200.0);
        assert!(pixels(engine) == original, "ink leaked between tips");
    });
}

#[test]
fn transparent_rgb_is_ignored_and_locked_alpha_is_exact() {
    use misa_rin_core::document::LiveDocument;
    let mut doc = LiveDocument::new("透明边缘", 80, 60, 0);
    let id = doc.selected_layer_id.clone();
    let from = Point2::new(36.0, 30.0);
    let to = Point2::new(42.0, 30.0);
    let layer = doc.selected_layer_mut().unwrap();
    for row in layer.pixels_mut().chunks_exact_mut(80) {
        row[..40].fill(0x80ff_0000);
        row[40..].fill(0x0000_00ff);
    }
    layer.alpha_lock = true;
    let before = layer.pixels.clone();
    doc.begin_tile_undo(&id, 10);
    assert!(!doc.apply_smudge_dab(&id, from, to, 24., 0.42, 0.78));
    assert!(!doc.commit_tile_undo(10));
    assert_eq!(doc.selected_layer().unwrap().pixels, before);
    doc.selected_layer_mut().unwrap().alpha_lock = false;
    assert!(doc.apply_smudge_dab(&id, from, to, 24., 0.42, 0.78));
    let after = &doc.selected_layer().unwrap().pixels;
    assert!(after[30 * 80 + 42] >> 24 > 0);
    assert!(
        after
            .iter()
            .all(|&p| p >> 24 == 0 || p & 0x00ff_ffff == 0x00ff_0000)
    );
}

#[test]
fn maximum_tip_preserves_white_and_blends_every_row_across_the_seam() {
    use misa_rin_core::document::LiveDocument;
    let mut doc = LiveDocument::new("大笔尖", 800, 800, 0);
    let id = doc.selected_layer_id.clone();
    doc.selected_layer_mut()
        .unwrap()
        .pixels_mut()
        .fill(0xffff_ffff);
    let from = Point2::new(400.0, 365.0);
    let to = Point2::new(400.0, 400.0);
    // The integral image wraps over this large white patch. The sampled
    // colours must stay exact, including when only the tip's rim is on paper.
    assert!(!doc.apply_smudge_dab(&id, from, to, 250., 0.42, 0.78));
    assert!(!doc.apply_smudge_dab(
        &id,
        Point2::new(-200., 365.),
        Point2::new(-200., 400.),
        250.,
        0.42,
        0.78
    ));
    for row in doc
        .selected_layer_mut()
        .unwrap()
        .pixels_mut()
        .chunks_exact_mut(800)
    {
        row[..400].fill(RED);
    }
    assert!(doc.apply_smudge_dab(&id, from, to, 250., 0.42, 0.78));
    for y in 250..550 {
        let color = doc.selected_layer().unwrap().pixels[y * 800 + 400];
        assert!((1..255).contains(&green(color)), "unmixed row {y}");
        assert_eq!(color >> 16, 0xffff);
    }
}
