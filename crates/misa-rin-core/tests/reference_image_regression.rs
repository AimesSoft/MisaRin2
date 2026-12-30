//! End-to-end integration tests for the Reference Image system:
//! - Canvas snapshot & local file import (including repeated import of the same path)
//! - Multi-card selection, closing & active-card auto-fallback
//! - Zoom clamping (`0.35..=8.0`) and viewport reset
//! - Exact pixel eyedropper preview (no recent_colors pollution) vs commit (writes recent_colors)
//! - `native_bridge` C ABI (`misarin_bridge_ref_revision`, `misarin_bridge_ref_rgba`,
//!   `misarin_bridge_ref_view_update`, `misarin_bridge_ref_eyedrop`)

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine, misarin_bridge_ref_eyedrop, misarin_bridge_ref_revision,
    misarin_bridge_ref_rgba, misarin_bridge_ref_view_update,
};
use misa_rin_formats::export::encode_png_rgba;
use misa_rin_protocol::misarin::{CanvasCommands, Engine, WorkspaceCommands};

static REF_BRIDGE_LOCK: Mutex<()> = Mutex::new(());

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-ref-test-{}-{}-{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Build a 4×4 PNG with 4 distinct 2×2 color quadrants:
/// - Top-Left:     Red    (#FF0000)
/// - Top-Right:    Green  (#00FF00)
/// - Bottom-Left:  Blue   (#0000FF)
/// - Bottom-Right: Yellow (#FFFF00)
fn write_quadrant_png(path: &PathBuf) {
    let mut rgba = vec![0u8; 4 * 4 * 4];
    for y in 0..4usize {
        for x in 0..4usize {
            let (r, g, b) = match (x < 2, y < 2) {
                (true, true) => (255, 0, 0),
                (false, true) => (0, 255, 0),
                (true, false) => (0, 0, 255),
                (false, false) => (255, 255, 0),
            };
            let off = (y * 4 + x) * 4;
            rgba[off] = r;
            rgba[off + 1] = g;
            rgba[off + 2] = b;
            rgba[off + 3] = 255;
        }
    }
    let png = encode_png_rgba(&rgba, 4, 4).expect("encode 4x4 quadrant png");
    fs::write(path, png).expect("write test png");
}

#[test]
fn test_reference_snapshot_import_switch_zoom_reset_and_close() {
    let _guard = REF_BRIDGE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let dir = temp_test_dir("lifecycle");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    let s0 = engine.state();
    assert!(s0.reference_cards.is_empty());
    assert!(s0.active_reference_id.is_empty());
    assert_eq!(s0.panels.reference_open_revision, 0);

    // 1. Canvas snapshot creation
    let rev0 = misarin_bridge_ref_revision();
    engine
        .add_reference_from_canvas()
        .expect("add canvas snapshot");
    let s1 = engine.state();
    assert_eq!(s1.reference_cards.len(), 1);
    let snap_id = s1.reference_cards[0].id.clone();
    assert_eq!(s1.active_reference_id, snap_id);
    assert!(s1.panels.reference_panel_open);
    assert_eq!(s1.panels.reference_open_revision, 1);
    assert_eq!(s1.reference_cards[0].img_width, s1.canvas_width);
    assert_eq!(s1.reference_cards[0].img_height, s1.canvas_height);
    assert_eq!(s1.reference_cards[0].revision, 1);
    assert!(misarin_bridge_ref_revision() > rev0);

    // 2. Import local PNG twice (same path must still produce two distinct cards & bump revision)
    let png_path = dir.join("quadrants.png");
    write_quadrant_png(&png_path);
    let png_str = png_path.to_string_lossy().to_string();

    engine
        .import_reference_image(png_str.clone())
        .expect("first import");
    let s2 = engine.state();
    assert_eq!(s2.reference_cards.len(), 2);
    let imp1_id = s2.reference_cards[1].id.clone();
    assert_eq!(s2.active_reference_id, imp1_id);
    assert_eq!(s2.panels.reference_open_revision, 2);
    assert_eq!(s2.reference_cards[1].img_width, 4);
    assert_eq!(s2.reference_cards[1].img_height, 4);

    engine
        .import_reference_image(png_str)
        .expect("repeated same-path import");
    let s3 = engine.state();
    assert_eq!(s3.reference_cards.len(), 3);
    let imp2_id = s3.reference_cards[2].id.clone();
    assert_ne!(imp1_id, imp2_id);
    assert_eq!(s3.active_reference_id, imp2_id);
    assert_eq!(s3.panels.reference_open_revision, 3);

    // 3. Multi-card switch
    engine
        .select_reference_card(snap_id.clone())
        .expect("select snapshot card");
    let s4 = engine.state();
    assert_eq!(s4.active_reference_id, snap_id);
    assert_eq!(s4.active_reference_width, s4.canvas_width);
    assert_eq!(s4.panels.reference_open_revision, 4);
    assert!(engine.select_reference_card("missing_card".into()).is_err());

    // 4. Zoom clamping (0.35..=8.0) & reset
    engine
        .zoom_reference_card(snap_id.clone(), 0.01)
        .expect("zoom min clamp");
    assert!((engine.state().active_reference_zoom - 0.35).abs() < 1e-6);

    engine
        .zoom_reference_card(snap_id.clone(), 100.0)
        .expect("zoom max clamp");
    assert!((engine.state().active_reference_zoom - 8.0).abs() < 1e-6);

    assert!(engine.zoom_reference_card(snap_id.clone(), 0.0).is_err());
    assert!(engine.zoom_reference_card(snap_id.clone(), -2.0).is_err());

    engine
        .update_reference_card(snap_id.clone(), 10.0, 20.0, 320.0, 320.0, 2.5, 42.0, -18.0)
        .expect("pan & zoom update");
    let s5 = engine.state();
    assert!((s5.active_reference_zoom - 2.5).abs() < 1e-6);
    assert!((s5.active_reference_pan_x - 42.0).abs() < 1e-6);
    assert!((s5.active_reference_pan_y + 18.0).abs() < 1e-6);

    engine
        .reset_reference_card_view(snap_id.clone())
        .expect("reset view");
    let s6 = engine.state();
    assert!((s6.active_reference_zoom - 1.0).abs() < 1e-6);
    assert!(s6.active_reference_pan_x.abs() < 1e-6);
    assert!(s6.active_reference_pan_y.abs() < 1e-6);

    // 5. Closing active card falls back to last remaining card; closing all clears active_reference_id
    engine
        .close_reference_card(snap_id)
        .expect("close active snapshot");
    let s7 = engine.state();
    assert_eq!(s7.reference_cards.len(), 2);
    assert_eq!(s7.active_reference_id, imp2_id);

    engine.close_reference_card(imp2_id).expect("close imp2");
    let s8 = engine.state();
    assert_eq!(s8.reference_cards.len(), 1);
    assert_eq!(s8.active_reference_id, imp1_id);

    engine
        .close_reference_card(imp1_id)
        .expect("close last card");
    let s9 = engine.state();
    assert!(s9.reference_cards.is_empty());
    assert!(s9.active_reference_id.is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_reference_eyedrop_preview_vs_commit_and_native_bridge() {
    let _guard = REF_BRIDGE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let dir = temp_test_dir("eyedrop_bridge");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    let png_path = dir.join("quadrants.png");
    write_quadrant_png(&png_path);
    engine
        .import_reference_image(png_path.to_string_lossy().to_string())
        .expect("import quadrant png");

    let s0 = engine.state();
    let card_id = s0.active_reference_id.clone();
    let recent_before = s0.color.recent_colors_argb.clone();

    // 1. Command-level preview: samples bottom-right Yellow (#FFFF00), does NOT touch recent_colors
    engine
        .eyedrop_reference_preview(card_id.clone(), 0.75, 0.75)
        .expect("preview eyedrop yellow");
    let s1 = engine.state();
    assert_eq!(s1.color.primary_argb, 0x00FF_FF00);
    assert_eq!(
        s1.color.recent_colors_argb, recent_before,
        "eyedrop_reference_preview must NOT pollute recent_colors"
    );

    // 2. Command-level commit: samples bottom-left Blue (#0000FF), updates primary AND recent_colors
    engine
        .eyedrop_reference_card(card_id.clone(), 0.1, 0.9)
        .expect("commit eyedrop blue");
    let s2 = engine.state();
    assert_eq!(s2.color.primary_argb, 0x0000_00FF);
    assert_eq!(s2.color.recent_colors_argb[0] as u32, 0xFF00_00FF);

    // 3. Native bridge RGBA query: size probe + explicit card_id + active fallback (len == 0)
    let mut w = 0u32;
    let mut h = 0u32;
    let mut rev = 0u64;
    let probe = misarin_bridge_ref_rgba(
        card_id.as_ptr(),
        card_id.len(),
        std::ptr::null_mut(),
        0,
        &mut w,
        &mut h,
        &mut rev,
    );
    assert_eq!(probe, -(4 * 4 * 4));
    assert_eq!((w, h), (4, 4));
    assert_eq!(rev, misarin_bridge_ref_revision());

    let mut rgba = vec![0u8; 64];
    let written = misarin_bridge_ref_rgba(
        std::ptr::null(),
        0, // empty card_id resolves active_reference_id
        rgba.as_mut_ptr(),
        rgba.len(),
        &mut w,
        &mut h,
        &mut rev,
    );
    assert_eq!(written, 64);
    assert_eq!(&rgba[0..4], &[255, 0, 0, 255]); // TL red
    assert_eq!(
        &rgba[(0 * 4 + 3) * 4..(0 * 4 + 3) * 4 + 4],
        &[0, 255, 0, 255]
    ); // TR green
    assert_eq!(
        &rgba[(3 * 4 + 0) * 4..(3 * 4 + 0) * 4 + 4],
        &[0, 0, 255, 255]
    ); // BL blue
    assert_eq!(
        &rgba[(3 * 4 + 3) * 4..(3 * 4 + 3) * 4 + 4],
        &[255, 255, 0, 255]
    ); // BR yellow

    // 4. Native bridge view update (with zoom clamping) + wake() publish loop
    let updated = misarin_bridge_ref_view_update(std::ptr::null(), 0, 99.0, 15.5, -22.5);
    assert_eq!(updated, 1);
    engine.wake();
    let s3 = engine.state();
    assert!((s3.active_reference_zoom - 8.0).abs() < 1e-6);
    assert!((s3.active_reference_pan_x - 15.5).abs() < 1e-6);
    assert!((s3.active_reference_pan_y + 22.5).abs() < 1e-6);

    // 5. Native bridge eyedropper preview (commit = 0) vs commit (commit = 1)
    let recent_before_bridge = engine.state().color.recent_colors_argb.clone();
    let argb_green = misarin_bridge_ref_eyedrop(card_id.as_ptr(), card_id.len(), 0.8, 0.1, 0);
    assert_eq!(argb_green, 0xFF00_FF00);
    engine.wake();
    let s4 = engine.state();
    assert_eq!(s4.color.primary_argb, 0x0000_FF00);
    assert_eq!(
        s4.color.recent_colors_argb, recent_before_bridge,
        "bridge eyedrop with commit=0 must NOT pollute recent_colors"
    );

    let argb_red = misarin_bridge_ref_eyedrop(std::ptr::null(), 0, 0.1, 0.1, 1);
    assert_eq!(argb_red, 0xFFFF_0000);
    engine.wake();
    let s5 = engine.state();
    assert_eq!(s5.color.primary_argb, 0x00FF_0000);
    assert_eq!(s5.color.recent_colors_argb[0] as u32, 0xFFFF_0000);

    // 6. Native bridge returns 0 for unknown card
    let missing = "no_such_ref_card";
    assert_eq!(
        misarin_bridge_ref_eyedrop(missing.as_ptr(), missing.len(), 0.5, 0.5, 1),
        0
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_live_canvas_reference_updates_in_realtime_and_freezes_on_doc_close() {
    let _guard = REF_BRIDGE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let dir = temp_test_dir("live_canvas_ref");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // Create a small white 16x16 canvas and link a live canvas reference card.
    engine.new_canvas(16, 16).expect("new 16x16 canvas");
    let s_init = engine.state();
    let doc_id = s_init.active_tab_id.clone();
    let layer_id = s_init.selected_layer_id.clone();

    engine
        .add_reference_from_canvas()
        .expect("create live canvas reference card");
    let s1 = engine.state();
    assert_eq!(s1.reference_card_count, 1);
    let card_id = s1.active_reference_id.clone();

    let rev_before_draw = misarin_bridge_ref_revision();
    let mut w = 0u32;
    let mut h = 0u32;
    let mut rev = 0u64;
    let mut buf = vec![0u8; 16 * 16 * 4];
    let n0 = misarin_bridge_ref_rgba(
        card_id.as_ptr(),
        card_id.len(),
        buf.as_mut_ptr(),
        buf.len(),
        &mut w,
        &mut h,
        &mut rev,
    );
    assert_eq!(n0, 16 * 16 * 4);
    assert_eq!((w, h), (16, 16));
    assert_eq!(&buf[0..4], &[255, 255, 255, 255]);

    // Fill the active layer with vivid magenta (#FF00AA).
    engine
        .set_primary_color_argb(0xFFFF_00AAu32 as i64)
        .expect("set magenta");
    engine
        .fill_layer(layer_id)
        .expect("fill active layer magenta");

    // 1. Bridge ref revision must have bumped automatically on canvas pixel update.
    let rev_after_draw = misarin_bridge_ref_revision();
    assert!(
        rev_after_draw > rev_before_draw,
        "live canvas edit must bump misarin_bridge_ref_revision()"
    );

    // 2. misarin_bridge_ref_rgba must immediately reflect the newly painted magenta pixels.
    let n1 = misarin_bridge_ref_rgba(
        card_id.as_ptr(),
        card_id.len(),
        buf.as_mut_ptr(),
        buf.len(),
        &mut w,
        &mut h,
        &mut rev,
    );
    assert_eq!(n1, 16 * 16 * 4);
    assert_eq!(rev, rev_after_draw);
    assert_eq!(
        &buf[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4],
        &[255, 0, 170, 255]
    );

    // 3. Eyedropper on the reference card must sample the updated magenta color.
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .expect("reset primary to black");
    engine
        .eyedrop_reference_card(card_id.clone(), 0.5, 0.5)
        .expect("eyedrop live canvas ref");
    assert_eq!(engine.state().color.primary_argb, 0x00FF_00AA);

    // 4. Close the source document: the card must freeze the last frame (magenta) instead of blanking out.
    engine.close_tab(doc_id).expect("close source tab");
    let mut frozen_buf = vec![0u8; 16 * 16 * 4];
    let n2 = misarin_bridge_ref_rgba(
        card_id.as_ptr(),
        card_id.len(),
        frozen_buf.as_mut_ptr(),
        frozen_buf.len(),
        &mut w,
        &mut h,
        &mut rev,
    );
    assert_eq!(n2, 16 * 16 * 4);
    assert_eq!((w, h), (16, 16));
    assert_eq!(
        &frozen_buf[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4],
        &[255, 0, 170, 255],
        "closing source doc must preserve last composited frame in frozen card"
    );

    // Further edits on the replacement document must not alter the frozen card.
    let next_layer_id = engine.state().selected_layer_id.clone();
    engine
        .set_primary_color_argb(0xFF00_FF00u32 as i64)
        .expect("set green");
    engine
        .fill_layer(next_layer_id)
        .expect("fill replacement doc green");
    let n3 = misarin_bridge_ref_rgba(
        card_id.as_ptr(),
        card_id.len(),
        frozen_buf.as_mut_ptr(),
        frozen_buf.len(),
        &mut w,
        &mut h,
        &mut rev,
    );
    assert_eq!(n3, 16 * 16 * 4);
    assert_eq!(
        &frozen_buf[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4],
        &[255, 0, 170, 255],
        "frozen card must remain unchanged after source document closed"
    );

    let _ = fs::remove_dir_all(&dir);
}
