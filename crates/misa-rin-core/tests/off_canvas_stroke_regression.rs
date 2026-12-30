//! Regression coverage for painting across the fixed canvas boundary:
//! - Strokes fully outside the canvas (right, negative left/top, bottom) must not write
//!   pixels, create history entries, or grow `frames.mrtl` / `meta.mrmeta`.
//! - Continuous strokes crossing the canvas boundary (both inside->outside->inside and
//!   outside->inside->outside) must keep painting the in-canvas portion, commit one
//!   undoable/redoable history entry, record only non-empty mid-stroke frames, and align
//!   the final commit frame with `meta.mrmeta`.
//! - Off-canvas pointer strokes with an active symmetry axis whose mirror falls inside
//!   the canvas must still paint, undo/redo, and record timelapse frames.
//! - Spray (`Smudge` / `Splatter`) and pixel-art (`snap_to_pixel`) off-canvas strokes, as
//!   well as extreme coordinates (`±3e9`) and `NaN` inputs, must not panic, must not emit
//!   off-canvas history/timelapse noise, and must not clip valid in-canvas painting.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
    document::BrushDrawParams,
    misarin_bridge_pointer_event,
};
use misa_rin_engine::cpu_brush::{BrushDab, StampPoint};
use misa_rin_formats::timelapse::{TL_FLAG_MID_STROKE, parse_meta_jsonl};
use misa_rin_protocol::misarin::{
    CanvasCommands, CanvasTool, CreativeCommands, Engine, SprayMode, StrokeSliderRange,
    SymmetryMode, WorkspaceCommands,
};

static BRIDGE_LOCK: Mutex<()> = Mutex::new(());

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-off-canvas-{}-{}-{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn pointer(kind: u32, x: f64, y: f64, pressure: f64, ts_ms: f64) {
    misarin_bridge_pointer_event(kind, x, y, pressure, 0.0, 0.0, DEVICE_STYLUS, 0, ts_ms);
}

/// Synchronously flush queued background timelapse writes to disk and refresh
/// `engine.state().timelapse` counters without recording any new frame.
fn flush_timelapse(engine: &mut MisaRinEngine) {
    engine.open_timelapse_dialog().unwrap();
    engine.close_dialog().unwrap();
}

fn setup_pen_engine(tag: &str) -> (MisaRinEngine, PathBuf) {
    let dir = temp_test_dir(tag);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("OffCanvasRegression".into(), 320, 240, 0xFFFF_FFFF)
        .unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(12.0).unwrap();
    engine.set_streamline_enabled(false).unwrap();
    (engine, dir)
}

fn selected_pixels(engine: &MisaRinEngine) -> Vec<u32> {
    let core = engine.shared_core();
    let core = core.lock().unwrap();
    core.active_doc()
        .selected_layer()
        .unwrap()
        .pixels
        .as_slice()
        .to_vec()
}

fn doc_counters(engine: &MisaRinEngine) -> (u64, u64) {
    let core = engine.shared_core();
    let core = core.lock().unwrap();
    let doc = core.active_doc();
    (doc.history_revision, doc.revision)
}

fn active_timelapse_streams(engine: &MisaRinEngine, root: &Path) -> (PathBuf, PathBuf) {
    let doc_id = {
        let core = engine.shared_core();
        let core = core.lock().unwrap();
        core.active_doc().id.clone()
    };
    let direct = root.join("timelapse").join(&doc_id).join("frames.mrtl");
    let frames_path = if direct.is_file() {
        direct
    } else {
        fn visit(dir: &Path, doc_id: &str) -> Option<PathBuf> {
            let mut entries: Vec<_> = fs::read_dir(dir).ok()?.filter_map(Result::ok).collect();
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                let path = entry.path();
                if path.is_dir() {
                    if let Some(found) = visit(&path, doc_id) {
                        return Some(found);
                    }
                } else if path.file_name().is_some_and(|n| n == "frames.mrtl")
                    && path
                        .parent()
                        .and_then(Path::file_name)
                        .is_some_and(|n| n == doc_id)
                {
                    return Some(path);
                }
            }
            None
        }
        visit(&root.join("timelapse"), &doc_id)
            .expect("timelapse frames.mrtl should exist for the active recording document")
    };
    let meta_path = frames_path
        .parent()
        .expect("frames.mrtl should have a document directory")
        .join("meta.mrmeta");
    (frames_path, meta_path)
}

fn read_optional_bytes(path: &Path) -> Vec<u8> {
    match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => panic!("failed reading {}: {err}", path.display()),
    }
}

fn parse_frame_entries(bytes: &[u8]) -> Vec<(u8, u8, usize)> {
    assert!(bytes.len() >= 24, "timelapse stream header missing");
    let mut entries = Vec::new();
    let mut off = 24usize;
    while off + 26 <= bytes.len() {
        let flags = bytes[off + 20];
        let encoding = bytes[off + 21];
        let payload_len = u32::from_be_bytes([
            bytes[off + 22],
            bytes[off + 23],
            bytes[off + 24],
            bytes[off + 25],
        ]) as usize;
        let payload_start = off + 26;
        let next = payload_start + payload_len;
        if next > bytes.len() {
            break;
        }
        entries.push((flags, encoding, payload_len));
        off = next;
    }
    entries
}

fn assert_frame_not_empty(bytes: &[u8], entry_index: usize) {
    let mut off = 24usize;
    for idx in 0..=entry_index {
        let encoding = bytes[off + 21];
        let payload_len = u32::from_be_bytes([
            bytes[off + 22],
            bytes[off + 23],
            bytes[off + 24],
            bytes[off + 25],
        ]) as usize;
        let payload_start = off + 26;
        if idx == entry_index {
            let flags = bytes[off + 20];
            assert!(
                payload_len > 0,
                "timelapse frame payload must not be empty (flags={flags} enc={encoding})"
            );
            if encoding == 1 {
                // DeltaTilesZlib starts with a big-endian changed-tile count.
                assert!(payload_len >= 4, "delta frame lacks tile count");
                let tile_count = u32::from_be_bytes([
                    bytes[payload_start],
                    bytes[payload_start + 1],
                    bytes[payload_start + 2],
                    bytes[payload_start + 3],
                ]);
                assert!(
                    tile_count > 0,
                    "timelapse delta frame must contain at least one changed tile (flags={flags}, payload={payload_len})"
                );
            }
            return;
        }
        off = payload_start + payload_len;
    }
    panic!("frame index {entry_index} not found in timelapse stream");
}

struct Snapshot {
    pixels: Vec<u32>,
    history_rev: u64,
    doc_rev: u64,
    frames_path: PathBuf,
    meta_path: PathBuf,
    frames_bytes: Vec<u8>,
    meta_bytes: Vec<u8>,
    frame_entries: Vec<(u8, u8, usize)>,
    total_frames: i64,
    storage_bytes: i64,
}

fn capture_snapshot(engine: &mut MisaRinEngine, root: &Path) -> Snapshot {
    flush_timelapse(engine);
    let pixels = selected_pixels(engine);
    let (history_rev, doc_rev) = doc_counters(engine);
    let (frames_path, meta_path) = active_timelapse_streams(engine, root);
    let frames_bytes = fs::read(&frames_path).unwrap();
    let meta_bytes = read_optional_bytes(&meta_path);
    let frame_entries = parse_frame_entries(&frames_bytes);
    let total_frames = engine.state().timelapse.total_frames;
    let storage_bytes = engine.state().timelapse.storage_bytes;
    assert_eq!(
        total_frames as usize,
        frame_entries.len(),
        "flushed total_frames must match frames.mrtl entries"
    );
    assert_eq!(
        storage_bytes as usize,
        frames_bytes.len() + meta_bytes.len(),
        "flushed storage_bytes must match frames.mrtl + meta.mrmeta byte size"
    );
    Snapshot {
        pixels,
        history_rev,
        doc_rev,
        frames_path,
        meta_path,
        frames_bytes,
        meta_bytes,
        frame_entries,
        total_frames,
        storage_bytes,
    }
}

fn assert_unchanged_since(engine: &mut MisaRinEngine, before: &Snapshot, context: &str) {
    flush_timelapse(engine);
    assert_eq!(
        selected_pixels(engine),
        before.pixels,
        "{context}: must not modify layer pixels"
    );
    let (after_history, after_revision) = doc_counters(engine);
    assert_eq!(
        after_history, before.history_rev,
        "{context}: must not create a history entry"
    );
    assert_eq!(
        after_revision, before.doc_rev,
        "{context}: must not churn document revisions"
    );
    assert_eq!(
        engine.state().timelapse.total_frames,
        before.total_frames,
        "{context}: must not append timelapse frames"
    );
    assert_eq!(
        engine.state().timelapse.storage_bytes,
        before.storage_bytes,
        "{context}: must not grow timelapse storage_bytes"
    );
    let after_stream = fs::read(&before.frames_path).unwrap();
    assert_eq!(
        after_stream, before.frames_bytes,
        "{context}: must leave frames.mrtl byte-for-byte unchanged"
    );
    assert_eq!(
        parse_frame_entries(&after_stream).len(),
        before.frame_entries.len(),
        "{context}: must not add entries to frames.mrtl"
    );
    let after_meta = read_optional_bytes(&before.meta_path);
    assert_eq!(
        after_meta.len(),
        before.meta_bytes.len(),
        "{context}: must not grow meta.mrmeta"
    );
    assert_eq!(
        after_meta, before.meta_bytes,
        "{context}: must leave meta.mrmeta byte-for-byte unchanged"
    );
}

fn stroke_line(x0: f64, y0: f64, x1: f64, y1: f64, steps: usize, t0_ms: f64) {
    pointer(POINTER_DOWN, x0, y0, 0.85, t0_ms);
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        pointer(
            POINTER_MOVE,
            x0 + (x1 - x0) * t,
            y0 + (y1 - y0) * t,
            0.85,
            t0_ms + i as f64 * 40.0,
        );
    }
    pointer(POINTER_UP, x1, y1, 0.0, t0_ms + (steps + 1) as f64 * 40.0);
}

#[test]
fn off_canvas_only_stroke_touches_no_pixels_history_or_timelapse() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_pen_engine("outside-only");
    let before = capture_snapshot(&mut engine, &dir);

    // Stroke wholly to the right of the 320px-wide canvas, with enough distance/time
    // to cross the mid-stroke timelapse distance and interval thresholds.
    pointer(POINTER_DOWN, 360.0, 90.0, 0.85, 1000.0);
    for i in 1..=24 {
        let t = i as f64 / 24.0;
        pointer(
            POINTER_MOVE,
            360.0 + 140.0 * t,
            90.0 + 90.0 * (t * std::f64::consts::PI).sin(),
            0.85,
            1000.0 + i as f64 * 40.0,
        );
    }
    pointer(POINTER_UP, 500.0, 90.0, 0.0, 1000.0 + 25.0 * 40.0);
    engine.wake();

    assert_unchanged_since(&mut engine, &before, "right off-canvas stroke");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn negative_and_bottom_off_canvas_strokes_leave_canvas_history_and_tracks_untouched() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_pen_engine("neg-and-bottom-outside");
    let before = capture_snapshot(&mut engine, &dir);

    // 1. Top-left negative quadrant (x < 0, y < 0).
    stroke_line(-180.0, -140.0, -40.0, -30.0, 20, 1000.0);
    engine.wake();
    assert_unchanged_since(&mut engine, &before, "negative quadrant off-canvas stroke");

    // 2. Left negative X outside edge (x < 0, y inside [0, 240)).
    stroke_line(-35.0, 30.0, -35.0, 210.0, 20, 3000.0);
    engine.wake();
    assert_unchanged_since(&mut engine, &before, "negative-x off-canvas stroke");

    // 3. Top negative Y outside edge (x inside [0, 320), y < 0).
    stroke_line(30.0, -35.0, 280.0, -35.0, 20, 5000.0);
    engine.wake();
    assert_unchanged_since(&mut engine, &before, "negative-y off-canvas stroke");

    // 4. Bottom overflow outside edge (y > h = 240).
    stroke_line(30.0, 280.0, 290.0, 340.0, 20, 7000.0);
    engine.wake();
    assert_unchanged_since(&mut engine, &before, "bottom off-canvas stroke");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cross_boundary_stroke_is_continuous_undoable_and_records_no_empty_frames() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_pen_engine("cross-boundary");
    let before = capture_snapshot(&mut engine, &dir);

    // One continuous stroke:
    //   inside y=100 (x=40 -> 380, crossing x=320) ->
    //   outside loop at x>320 -> back inside at y=170 (x=380 -> 40).
    pointer(POINTER_DOWN, 40.0, 100.0, 0.85, 2000.0);
    let mut ts = 2000.0;
    for i in 1..=24 {
        ts += 40.0;
        let x = 40.0 + (380.0 - 40.0) * i as f64 / 24.0;
        pointer(POINTER_MOVE, x, 100.0, 0.85, ts);
    }
    for i in 1..=10 {
        ts += 40.0;
        let y = 100.0 + 70.0 * i as f64 / 10.0;
        pointer(POINTER_MOVE, 380.0, y, 0.85, ts);
    }
    for i in 1..=24 {
        ts += 40.0;
        let x = 380.0 - (380.0 - 40.0) * i as f64 / 24.0;
        pointer(POINTER_MOVE, x, 170.0, 0.85, ts);
    }
    ts += 40.0;
    pointer(POINTER_UP, 40.0, 170.0, 0.0, ts);
    engine.wake();
    flush_timelapse(&mut engine);

    let after_pixels = selected_pixels(&engine);
    let width = 320usize;
    for x in 45..=319 {
        let row100 = 100 * width + x;
        let row170 = 170 * width + x;
        assert_ne!(
            after_pixels[row100], before.pixels[row100],
            "outbound in-canvas stroke must be continuous through x={x} up to the right edge"
        );
        assert_ne!(
            after_pixels[row170], before.pixels[row170],
            "return in-canvas stroke must be continuous from the right edge through x={x}"
        );
    }
    assert!(
        after_pixels
            .iter()
            .zip(before.pixels.iter())
            .any(|(a, b)| a != b),
        "cross-boundary stroke must paint in-canvas pixels"
    );

    let (after_history, _) = doc_counters(&engine);
    assert!(
        after_history > before.history_rev,
        "cross-boundary stroke must commit a history entry"
    );

    // Timelapse must have appended frames, and none of the new frames may be empty.
    let after_stream = fs::read(&before.frames_path).unwrap();
    let after_meta = read_optional_bytes(&before.meta_path);
    let after_entries = parse_frame_entries(&after_stream);
    assert!(
        after_entries.len() > before.frame_entries.len(),
        "cross-boundary stroke must record real in-canvas changes (before={}, after={}, total_frames={})",
        before.frame_entries.len(),
        after_entries.len(),
        engine.state().timelapse.total_frames
    );
    for idx in before.frame_entries.len()..after_entries.len() {
        assert_frame_not_empty(&after_stream, idx);
    }
    assert_eq!(
        engine.state().timelapse.total_frames as usize,
        after_entries.len(),
        "timelapse frame count must match frames.mrtl entries"
    );
    assert_eq!(
        engine.state().timelapse.storage_bytes as usize,
        after_stream.len() + after_meta.len(),
        "timelapse storage_bytes must match flushed frames.mrtl + meta.mrmeta"
    );

    // Undo/redo must restore and reapply the committed in-canvas stroke.
    engine.undo().unwrap();
    assert_eq!(
        selected_pixels(&engine),
        before.pixels,
        "undo must restore pixels before the cross-boundary stroke"
    );
    engine.redo().unwrap();
    assert_eq!(
        selected_pixels(&engine),
        after_pixels,
        "redo must restore the cross-boundary stroke pixels"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn outside_start_through_canvas_to_outside_up_commits_and_aligns_meta() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_pen_engine("outside-in-outside");
    let before = capture_snapshot(&mut engine, &dir);

    // Start outside on the left (-40, 120), drag across the entire 320px canvas,
    // exit to the right, keep traveling outside beyond mid-stroke thresholds, and lift outside.
    pointer(POINTER_DOWN, -40.0, 120.0, 0.85, 3000.0);
    let mut ts = 3000.0;
    for i in 1..=24 {
        ts += 40.0;
        let x = -40.0 + (360.0 - (-40.0)) * i as f64 / 24.0;
        pointer(POINTER_MOVE, x, 120.0, 0.85, ts);
    }
    for i in 1..=10 {
        ts += 40.0;
        let x = 360.0 + 12.0 * i as f64;
        pointer(POINTER_MOVE, x, 120.0, 0.85, ts);
    }
    ts += 40.0;
    pointer(POINTER_UP, 480.0, 120.0, 0.0, ts);
    engine.wake();
    flush_timelapse(&mut engine);

    let after_pixels = selected_pixels(&engine);
    let width = 320usize;
    for x in 0..width {
        let idx = 120 * width + x;
        assert_ne!(
            after_pixels[idx], before.pixels[idx],
            "outside->inside->outside stroke must paint continuously across x={x}"
        );
    }

    let (after_history, _) = doc_counters(&engine);
    assert!(
        after_history > before.history_rev,
        "outside->inside->outside stroke must commit an undoable history entry"
    );

    let after_stream = fs::read(&before.frames_path).unwrap();
    let after_meta = read_optional_bytes(&before.meta_path);
    let after_entries = parse_frame_entries(&after_stream);
    assert!(
        after_entries.len() > before.frame_entries.len(),
        "outside->inside->outside stroke must append timelapse frames"
    );
    assert_eq!(
        engine.state().timelapse.total_frames as usize,
        after_entries.len(),
        "total_frames must match frames.mrtl entries"
    );
    assert_eq!(
        engine.state().timelapse.storage_bytes as usize,
        after_stream.len() + after_meta.len(),
        "storage_bytes must match frames.mrtl + meta.mrmeta"
    );

    // Every newly recorded mid-stroke frame must contain real changed tiles.
    for (idx, &(flags, _, _)) in after_entries
        .iter()
        .enumerate()
        .skip(before.frame_entries.len())
    {
        if flags & TL_FLAG_MID_STROKE != 0 {
            assert_frame_not_empty(&after_stream, idx);
        }
    }

    // Final frame must be a commit frame aligned with the latest meta.mrmeta entry.
    let last_frame_idx = (after_entries.len() - 1) as u32;
    let last_flags = after_entries.last().unwrap().0;
    assert_eq!(
        last_flags & TL_FLAG_MID_STROKE,
        0,
        "final frame after pointer-up outside canvas must be a commit frame"
    );
    assert!(
        after_meta.len() > before.meta_bytes.len(),
        "commit frame must append metadata to meta.mrmeta"
    );
    let meta_entries = parse_meta_jsonl(&after_meta);
    assert!(
        !meta_entries.is_empty(),
        "meta.mrmeta must parse cleanly after cross-boundary commit"
    );
    assert!(
        meta_entries
            .iter()
            .all(|entry| entry.frame_index <= last_frame_idx),
        "meta.mrmeta frame_index must never exceed frames.mrtl tail"
    );
    let last_meta = meta_entries.last().unwrap();
    assert_eq!(
        last_meta.frame_index, last_frame_idx,
        "latest meta.mrmeta entry must align with final commit frame index"
    );
    assert!(
        last_meta.thumb.is_some() && last_meta.action.is_some(),
        "final commit meta entry must include active layer thumbnail and tool action"
    );

    // Undo restores blank canvas; Redo restores the exact painted stroke.
    engine.undo().unwrap();
    assert_eq!(
        selected_pixels(&engine),
        before.pixels,
        "undo must restore blank pixels after outside-up stroke"
    );
    engine.redo().unwrap();
    assert_eq!(
        selected_pixels(&engine),
        after_pixels,
        "redo must restore exact pixels after outside-up stroke"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn symmetry_off_canvas_pointer_paints_in_canvas_mirror_with_undo_and_timelapse() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_pen_engine("symmetry-off-canvas");

    // Vertical symmetry axis at x=280: pointer travels entirely outside on the right
    // (x in [340, 440], >= 20px outside right edge x=320), while its mirrored replica
    // lands cleanly inside the canvas at x' = 2*280 - x in [120, 220].
    engine.set_symmetry_mode(SymmetryMode::Vertical).unwrap();
    engine.set_symmetry_axis(280.0, 120.0).unwrap();

    let before = capture_snapshot(&mut engine, &dir);

    stroke_line(340.0, 60.0, 440.0, 180.0, 20, 4000.0);
    engine.wake();
    flush_timelapse(&mut engine);

    let after_pixels = selected_pixels(&engine);
    let width = 320usize;
    let mirror_mid_idx = 120 * width + 170;
    assert_ne!(
        after_pixels[mirror_mid_idx], before.pixels[mirror_mid_idx],
        "symmetry mirror copy at (170, 120) must be painted even when pointer stays off-canvas"
    );
    let changed_count = after_pixels
        .iter()
        .zip(before.pixels.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed_count > 50,
        "expected substantial mirrored ink inside canvas, got {changed_count} changed pixels"
    );

    let (after_history, _) = doc_counters(&engine);
    assert!(
        after_history > before.history_rev,
        "mirrored in-canvas stroke must commit a history entry"
    );

    let after_stream = fs::read(&before.frames_path).unwrap();
    let after_meta = read_optional_bytes(&before.meta_path);
    let after_entries = parse_frame_entries(&after_stream);
    assert!(
        after_entries.len() > before.frame_entries.len(),
        "mirrored in-canvas stroke must record timelapse frames"
    );
    for idx in before.frame_entries.len()..after_entries.len() {
        if after_entries[idx].0 & TL_FLAG_MID_STROKE != 0 {
            assert_frame_not_empty(&after_stream, idx);
        }
    }
    assert_eq!(
        engine.state().timelapse.total_frames as usize,
        after_entries.len(),
        "total_frames must match frames.mrtl entries after symmetry stroke"
    );
    assert!(
        after_meta.len() > before.meta_bytes.len(),
        "symmetry commit must append metadata to meta.mrmeta"
    );
    let meta_entries = parse_meta_jsonl(&after_meta);
    assert_eq!(
        meta_entries.last().unwrap().frame_index,
        (after_entries.len() - 1) as u32,
        "latest meta entry must align with final symmetry commit frame"
    );

    engine.undo().unwrap();
    assert_eq!(
        selected_pixels(&engine),
        before.pixels,
        "undo must clear mirrored ink painted by off-canvas symmetry stroke"
    );
    engine.redo().unwrap();
    assert_eq!(
        selected_pixels(&engine),
        after_pixels,
        "redo must restore mirrored ink painted by off-canvas symmetry stroke"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn spray_pixel_art_and_extreme_or_nan_coordinates_regression() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_pen_engine("spray-pixel-extreme-nan");

    // 1. Spray tool (Smudge + Splatter) off-canvas idle travel must not mutate state or tracks.
    engine.select_tool(CanvasTool::Spray).unwrap();
    engine
        .set_spray_params(24.0, StrokeSliderRange::Compact, SprayMode::Smudge)
        .unwrap();
    let before_spray = capture_snapshot(&mut engine, &dir);

    stroke_line(390.0, 70.0, 540.0, 170.0, 20, 1000.0);
    engine.wake();
    assert_unchanged_since(&mut engine, &before_spray, "spray smudge off-canvas stroke");

    engine.select_tool(CanvasTool::Scatter).unwrap();
    engine
        .set_scatter_params(24.0, StrokeSliderRange::Compact)
        .unwrap();
    let before_scatter = capture_snapshot(&mut engine, &dir);
    stroke_line(-180.0, -100.0, -70.0, -50.0, 20, 3000.0);
    engine.wake();
    assert_unchanged_since(
        &mut engine,
        &before_scatter,
        "scatter negative off-canvas stroke",
    );

    // Subsequent in-canvas spray stroke must still paint and undo cleanly.
    engine.select_tool(CanvasTool::Spray).unwrap();
    engine
        .set_spray_params(24.0, StrokeSliderRange::Compact, SprayMode::Smudge)
        .unwrap();
    stroke_line(70.0, 70.0, 170.0, 70.0, 12, 5000.0);
    engine.wake();
    assert_ne!(
        selected_pixels(&engine),
        before_spray.pixels,
        "in-canvas spray stroke after off-canvas travel must still paint"
    );
    engine.undo().unwrap();
    assert_eq!(
        selected_pixels(&engine),
        before_spray.pixels,
        "undo must restore pixels after in-canvas spray stroke"
    );

    // 2. Pixel-art (`snap_to_pixel = true`) off-canvas idle travel must not mutate state or tracks.
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine
        .set_brush_draft_rotation(false, false, 0.0, true)
        .unwrap();
    engine.save_brush_draft().unwrap();
    engine.set_pen_size(4.0).unwrap();

    let before_pixel = capture_snapshot(&mut engine, &dir);
    stroke_line(360.0, 40.0, 500.0, 180.0, 20, 7000.0);
    engine.wake();
    assert_unchanged_since(
        &mut engine,
        &before_pixel,
        "pixel-art right off-canvas stroke",
    );

    stroke_line(-120.0, -60.0, -20.0, -20.0, 20, 9000.0);
    engine.wake();
    assert_unchanged_since(
        &mut engine,
        &before_pixel,
        "pixel-art negative off-canvas stroke",
    );

    // Subsequent in-canvas pixel-art stroke must paint and undo cleanly.
    stroke_line(40.0, 150.0, 120.0, 150.0, 12, 11000.0);
    engine.wake();
    assert_ne!(
        selected_pixels(&engine),
        before_pixel.pixels,
        "in-canvas pixel-art stroke after off-canvas travel must still paint"
    );
    engine.undo().unwrap();
    assert_eq!(
        selected_pixels(&engine),
        before_pixel.pixels,
        "undo must restore pixels after in-canvas pixel-art stroke"
    );

    // 3. Extreme coordinates (±3e9) and NaN via pointer path must not panic or record frames.
    engine
        .set_brush_draft_rotation(false, false, 0.0, false)
        .unwrap();
    engine.save_brush_draft().unwrap();
    engine.set_pen_size(12.0).unwrap();

    let before_extreme = capture_snapshot(&mut engine, &dir);

    // Keep each stroke segment short around ±3e9 so sampling exercises extreme bounds
    // without synthesizing billions of dabs.
    stroke_line(3.0e9, 3.0e9, 3.0e9 + 64.0, 3.0e9 + 32.0, 8, 13000.0);
    engine.wake();
    assert_unchanged_since(&mut engine, &before_extreme, "+3e9 off-canvas stroke");

    stroke_line(-3.0e9, -3.0e9, -3.0e9 - 64.0, -3.0e9 - 32.0, 8, 15000.0);
    engine.wake();
    assert_unchanged_since(&mut engine, &before_extreme, "-3e9 off-canvas stroke");

    pointer(POINTER_DOWN, f64::NAN, f64::NAN, 0.85, 17000.0);
    pointer(POINTER_MOVE, f64::NAN, 120.0, 0.85, 17040.0);
    pointer(POINTER_MOVE, 120.0, f64::NAN, 0.85, 17080.0);
    pointer(POINTER_UP, f64::NAN, f64::NAN, 0.0, 17120.0);
    engine.wake();
    assert_unchanged_since(&mut engine, &before_extreme, "NaN pointer stroke");

    // Subsequent in-canvas pointer stroke after extreme/NaN events must still work end-to-end.
    stroke_line(60.0, 120.0, 200.0, 120.0, 14, 19000.0);
    engine.wake();
    flush_timelapse(&mut engine);
    assert_ne!(
        selected_pixels(&engine),
        before_extreme.pixels,
        "valid in-canvas stroke after extreme/NaN pointer events must still paint"
    );
    assert!(
        engine.state().timelapse.total_frames > before_extreme.total_frames,
        "valid in-canvas stroke after extreme/NaN pointer events must still record timelapse"
    );
    engine.undo().unwrap();
    assert_eq!(
        selected_pixels(&engine),
        before_extreme.pixels,
        "undo must restore pixels after post-extreme/NaN stroke"
    );

    // 4. Same-batch extreme (±3e9) & NaN mixed with valid in-canvas stamps/dabs/particles
    // must never panic or clip the valid in-canvas entry.
    let (layer_id, params) = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let layer_id = guard.active_doc().selected_layer_id.clone();
        let params = BrushDrawParams::from_preset(&guard.effective_brush_preset());
        (layer_id, params)
    };
    let clean_pixels = selected_pixels(&engine);
    let width = 320usize;

    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();

        // Purely invalid / off-canvas extreme batches must return false without mutating pixels.
        let bad_points = [
            StampPoint {
                x: 3.0e9_f32,
                y: 3.0e9_f32,
                radius: 6.0,
                alpha: 1.0,
                rot_sin: 0.0,
                rot_cos: 1.0,
            },
            StampPoint {
                x: -3.0e9_f32,
                y: -3.0e9_f32,
                radius: 6.0,
                alpha: 1.0,
                rot_sin: 0.0,
                rot_cos: 1.0,
            },
            StampPoint {
                x: f32::NAN,
                y: 60.0,
                radius: 6.0,
                alpha: 1.0,
                rot_sin: 0.0,
                rot_cos: 1.0,
            },
        ];
        assert!(
            !doc.draw_brush_points(&layer_id, &bad_points, 0xFF00_0000, params, false, None),
            "pure extreme/NaN StampPoint batch must be skipped"
        );

        let bad_dabs = [
            BrushDab::simple_circle(3.0e9_f32, 3.0e9_f32, 12.0),
            BrushDab::simple_circle(-3.0e9_f32, -3.0e9_f32, 12.0),
            BrushDab::simple_circle(f32::NAN, 60.0, 12.0),
        ];
        assert!(
            !doc.draw_brush_dabs(&layer_id, &bad_dabs, 0xFF00_0000, params, false, None),
            "pure extreme/NaN BrushDab batch must be skipped"
        );

        assert!(
            !doc.draw_spray_particles(
                &layer_id,
                vec![
                    3.0e9_f32, 3.0e9_f32, 8.0, 1.0, -3.0e9_f32, -3.0e9_f32, 8.0, 1.0,
                ],
                0xFF00_0000,
                0.5,
                false,
            ),
            "pure extreme spray batch must be skipped"
        );
        assert!(
            !doc.draw_spray_particles(
                &layer_id,
                vec![f32::NAN, f32::NAN, 8.0, 1.0],
                0xFF00_0000,
                0.5,
                false,
            ),
            "pure NaN spray batch must be skipped"
        );
        assert_eq!(
            doc.selected_layer().unwrap().pixels.as_slice(),
            clean_pixels.as_slice(),
            "pure extreme/NaN batches must leave pixels untouched"
        );

        // Mixed batches: extreme/NaN entries alongside a valid in-canvas entry must paint it.
        let mixed_points = [
            StampPoint {
                x: 3.0e9_f32,
                y: 3.0e9_f32,
                radius: 6.0,
                alpha: 1.0,
                rot_sin: 0.0,
                rot_cos: 1.0,
            },
            StampPoint {
                x: f32::NAN,
                y: 60.0,
                radius: 6.0,
                alpha: 1.0,
                rot_sin: 0.0,
                rot_cos: 1.0,
            },
            StampPoint {
                x: 60.0,
                y: 60.0,
                radius: 6.0,
                alpha: 1.0,
                rot_sin: 0.0,
                rot_cos: 1.0,
            },
        ];
        assert!(
            doc.draw_brush_points(&layer_id, &mixed_points, 0xFF00_0000, params, false, None),
            "mixed StampPoint batch with valid in-canvas point must render"
        );

        let mixed_dabs = [
            BrushDab::simple_circle(3.0e9_f32, 3.0e9_f32, 12.0),
            BrushDab::simple_circle(f32::NAN, 60.0, 12.0),
            BrushDab::simple_circle(140.0, 60.0, 12.0),
        ];
        assert!(
            doc.draw_brush_dabs(&layer_id, &mixed_dabs, 0xFF00_0000, params, false, None),
            "mixed BrushDab batch with valid in-canvas dab must render"
        );

        assert!(
            doc.draw_spray_particles(
                &layer_id,
                vec![
                    3.0e9_f32,
                    3.0e9_f32,
                    8.0,
                    1.0,
                    f32::NAN,
                    60.0,
                    8.0,
                    1.0,
                    220.0,
                    60.0,
                    8.0,
                    1.0,
                ],
                0xFF00_0000,
                0.5,
                false,
            ),
            "mixed spray batch with valid in-canvas particle must render"
        );
    }

    let mixed_pixels = selected_pixels(&engine);
    assert_ne!(
        mixed_pixels[60 * width + 60],
        clean_pixels[60 * width + 60],
        "valid StampPoint at (60, 60) must not be clipped by extreme/NaN peers in same batch"
    );
    assert_ne!(
        mixed_pixels[60 * width + 140],
        clean_pixels[60 * width + 140],
        "valid BrushDab at (140, 60) must not be clipped by extreme/NaN peers in same batch"
    );
    assert_ne!(
        mixed_pixels[60 * width + 220],
        clean_pixels[60 * width + 220],
        "valid spray particle at (220, 60) must not be clipped by extreme/NaN peers in same batch"
    );

    let _ = fs::remove_dir_all(&dir);
}
