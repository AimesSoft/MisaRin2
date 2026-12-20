//! Regression coverage for painting across the fixed canvas boundary:
//! - Strokes fully outside the canvas must not write pixels, create history entries,
//!   or append empty timelapse frames.
//! - A continuous stroke that leaves the canvas and returns must keep painting the
//!   in-canvas portion, commit one undoable history entry, and record only non-empty frames.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
    misarin_bridge_pointer_event,
};
use misa_rin_protocol::misarin::{CanvasTool, Commands, Engine};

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

fn active_frames_stream(engine: &MisaRinEngine, root: &Path) -> PathBuf {
    let doc_id = {
        let core = engine.shared_core();
        let core = core.lock().unwrap();
        core.active_doc().id.clone()
    };
    let direct = root.join("timelapse").join(&doc_id).join("frames.mrtl");
    if direct.is_file() {
        return direct;
    }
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

#[test]
fn off_canvas_only_stroke_touches_no_pixels_history_or_timelapse() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_pen_engine("outside-only");

    let before_pixels = selected_pixels(&engine);
    let (before_history, before_revision) = doc_counters(&engine);
    let frames_path = active_frames_stream(&engine, &dir);
    let before_stream = fs::read(&frames_path).unwrap();
    let before_entries = parse_frame_entries(&before_stream);
    let before_frames = engine.state().timelapse.total_frames;
    let before_bytes = engine.state().timelapse.storage_bytes;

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

    assert_eq!(
        selected_pixels(&engine),
        before_pixels,
        "off-canvas stroke must not modify layer pixels"
    );
    let (after_history, after_revision) = doc_counters(&engine);
    assert_eq!(
        after_history, before_history,
        "off-canvas stroke must not create a history entry"
    );
    assert_eq!(
        after_revision, before_revision,
        "off-canvas stroke must not churn document revisions"
    );
    assert_eq!(
        engine.state().timelapse.total_frames,
        before_frames,
        "off-canvas stroke must not append timelapse frames"
    );
    assert_eq!(
        engine.state().timelapse.storage_bytes,
        before_bytes,
        "off-canvas stroke must not grow the timelapse stream"
    );
    let after_stream = fs::read(&frames_path).unwrap();
    assert_eq!(
        after_stream, before_stream,
        "off-canvas stroke must leave frames.mrtl byte-for-byte unchanged"
    );
    assert_eq!(
        parse_frame_entries(&after_stream).len(),
        before_entries.len()
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cross_boundary_stroke_is_continuous_undoable_and_records_no_empty_frames() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_pen_engine("cross-boundary");

    let before_pixels = selected_pixels(&engine);
    let (before_history, _) = doc_counters(&engine);
    let frames_path = active_frames_stream(&engine, &dir);
    let before_stream = fs::read(&frames_path).unwrap();
    let before_entries = parse_frame_entries(&before_stream);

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

    let after_pixels = selected_pixels(&engine);
    let width = 320usize;
    for x in 45..=319 {
        let row100 = 100 * width + x;
        let row170 = 170 * width + x;
        assert_ne!(
            after_pixels[row100], before_pixels[row100],
            "outbound in-canvas stroke must be continuous through x={x} up to the right edge"
        );
        assert_ne!(
            after_pixels[row170], before_pixels[row170],
            "return in-canvas stroke must be continuous from the right edge through x={x}"
        );
    }
    assert!(
        after_pixels
            .iter()
            .zip(before_pixels.iter())
            .any(|(a, b)| a != b),
        "cross-boundary stroke must paint in-canvas pixels"
    );

    let (after_history, _) = doc_counters(&engine);
    assert!(
        after_history > before_history,
        "cross-boundary stroke must commit a history entry"
    );

    // Timelapse must have appended frames, and none of the new frames may be empty.
    let after_stream = fs::read(&frames_path).unwrap();
    let after_entries = parse_frame_entries(&after_stream);
    assert!(
        after_entries.len() > before_entries.len(),
        "cross-boundary stroke must record real in-canvas changes (before={}, after={}, total_frames={})",
        before_entries.len(),
        after_entries.len(),
        engine.state().timelapse.total_frames
    );
    for idx in before_entries.len()..after_entries.len() {
        assert_frame_not_empty(&after_stream, idx);
    }
    assert_eq!(
        engine.state().timelapse.total_frames as usize,
        after_entries.len(),
        "timelapse frame count must match frames.mrtl entries"
    );

    // Undo/redo must restore and reapply the committed in-canvas stroke.
    engine.undo().unwrap();
    assert_eq!(
        selected_pixels(&engine),
        before_pixels,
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
