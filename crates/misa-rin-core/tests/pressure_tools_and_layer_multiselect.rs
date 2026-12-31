use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{
        DEVICE_MOUSE, DEVICE_STYLUS, POINTER_CANCEL, POINTER_DOWN, POINTER_MOVE, POINTER_UP,
    },
    native_bridge::{
        current_pixel_revision, misarin_bridge_pointer_event_ext, misarin_bridge_spray_tick,
    },
};
use misa_rin_protocol::misarin::{
    BlendMode, CanvasCommands, CanvasTool, Engine, SelectionPenMode, SprayMode, StrokeSliderRange,
    SystemCommands, TouchModifierKind, WorkspaceCommands,
};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-pressure-multiselect-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn make_engine(tag: &str, w: i64, h: i64) -> (MisaRinEngine, PathBuf) {
    let dir = temp_dir(tag);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(w, h).unwrap();
    (engine, dir)
}

fn dispatch_stroke(
    device_type: u32,
    points: &[(f64, f64, f64, f64)], // (x, y, pressure, timestamp_ms)
) {
    assert!(points.len() >= 2);
    let first = points[0];
    misarin_bridge_pointer_event_ext(
        POINTER_DOWN,
        first.0,
        first.1,
        first.2,
        0.0,
        0.0,
        0.0,
        device_type,
        0,
        first.3,
    );
    for &(x, y, p, t) in &points[1..points.len() - 1] {
        misarin_bridge_pointer_event_ext(POINTER_MOVE, x, y, p, 0.0, 0.0, 0.0, device_type, 0, t);
    }
    let last = *points.last().unwrap();
    misarin_bridge_pointer_event_ext(
        POINTER_MOVE,
        last.0,
        last.1,
        last.2,
        0.0,
        0.0,
        0.0,
        device_type,
        0,
        last.3,
    );
    misarin_bridge_pointer_event_ext(
        POINTER_UP,
        last.0,
        last.1,
        0.0,
        0.0,
        0.0,
        0.0,
        device_type,
        0,
        last.3 + 8.0,
    );
}

fn layer_alpha_sum_and_count(engine: &MisaRinEngine, layer_id: &str) -> (u64, usize) {
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    let doc = guard.active_doc();
    let idx = doc.layer_index(layer_id).unwrap();
    let mut sum = 0u64;
    let mut count = 0usize;
    for &px in doc.layers[idx].pixels.iter() {
        let a = ((px >> 24) & 0xff) as u64;
        if a > 0 {
            sum += a;
            count += 1;
        }
    }
    (sum, count)
}

fn selection_pixel_count(engine: &MisaRinEngine) -> usize {
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    guard
        .active_doc()
        .selection_mask
        .as_ref()
        .map(|m| m.iter().filter(|&&v| v != 0).count())
        .unwrap_or(0)
}

fn fill_half_red_half_blue(engine: &MisaRinEngine, layer_id: &str) {
    let core = engine.shared_core();
    let mut guard = core.lock().unwrap();
    let doc = guard.active_doc_mut();
    let w = doc.width as usize;
    let h = doc.height as usize;
    let idx = doc.layer_index(layer_id).unwrap();
    let px = doc.layers[idx].pixels_mut();
    for y in 0..h {
        for x in 0..w {
            px[y * w + x] = if x < w / 2 { 0xFFFF_0000 } else { 0xFF00_00FF };
        }
    }
    doc.mark_changed(true);
}

fn diff_pixels_from_split(engine: &MisaRinEngine, layer_id: &str) -> (usize, u64) {
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    let doc = guard.active_doc();
    let w = doc.width as usize;
    let h = doc.height as usize;
    let idx = doc.layer_index(layer_id).unwrap();
    let px = &doc.layers[idx].pixels;
    let mut changed = 0usize;
    let mut energy = 0u64;
    for y in 0..h {
        for x in 0..w {
            let orig = if x < w / 2 {
                0xFFFF_0000u32
            } else {
                0xFF00_00FFu32
            };
            let cur = px[y * w + x];
            if cur != orig {
                changed += 1;
                let dr = (((cur >> 16) & 0xff) as i32 - ((orig >> 16) & 0xff) as i32).unsigned_abs()
                    as u64;
                let dg = (((cur >> 8) & 0xff) as i32 - ((orig >> 8) & 0xff) as i32).unsigned_abs()
                    as u64;
                let db = ((cur & 0xff) as i32 - (orig & 0xff) as i32).unsigned_abs() as u64;
                energy += dr + dg + db;
            }
        }
    }
    (changed, energy)
}

fn mouse_at(kind: u32, x: f64, time: f64) {
    let p = if matches!(kind, POINTER_UP | POINTER_CANCEL) {
        0.0
    } else {
        1.0
    };
    misarin_bridge_pointer_event_ext(kind, x, 80.0, p, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, time);
}

// The split swatch is opaque, so premultiplied BGRA decodes directly to ARGB.
// After the first frame only the rectangle reported by the presenter is visible.
fn read_frame(engine: &MisaRinEngine, previous: &[u32]) -> Vec<u32> {
    let core = engine.shared_core();
    let mut guard = core.lock().unwrap();
    let doc = guard.active_doc();
    let mut bgra = vec![0; (doc.width * doc.height * 4) as usize];
    let (status, width, height, x, y, w, h) =
        guard.write_canvas_dirty_bgra(Some(&mut bgra), previous.is_empty());
    assert!(status >= 0);
    let mut frame = previous.to_vec();
    frame.resize((width * height) as usize, 0);
    for row in 0..h {
        for col in 0..w {
            let src = ((row * w + col) * 4) as usize;
            let dst = ((row + y) * width + x + col) as usize;
            frame[dst] = u32::from_le_bytes(bgra[src..src + 4].try_into().unwrap());
        }
    }
    frame
}

fn check_virtual_drag(engine: &mut MisaRinEngine, liquify: bool) {
    engine.set_simulate_pressure(true).unwrap();
    engine.set_primary_color_hex("#00ff00".into()).unwrap();
    fill_half_red_half_blue(engine, &engine.state().selected_layer_id);
    mouse_at(POINTER_DOWN, 60.0, 0.0);
    let down = read_frame(engine, &[]);
    let rev = current_pixel_revision();
    for i in 1..=10 {
        mouse_at(POINTER_MOVE, 60.0 + i as f64 * 4.0, i as f64 * 8.0);
    }
    assert!(current_pixel_revision() > rev);
    let live = read_frame(engine, &down);
    assert!(live != down, "no visible movement before lift");
    assert!(read_frame(engine, &[]) == live, "redraw changed the stroke");
    if liquify {
        assert!(live.iter().all(|px| px & 0xff00 == 0), "green pen preview");
    }
    mouse_at(POINTER_UP, 100.0, 88.0);
    let core = engine.shared_core();
    let committed = core.lock().unwrap().active_doc().composite_argb();
    assert!(
        live == committed,
        "lifting in place changed the visible stroke"
    );
}

#[test]
fn virtual_spray_matches_live_frame_in_both_modes() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for tool in [CanvasTool::Spray, CanvasTool::Scatter] {
        let (mut engine, dir) = make_engine("live-spray", 160, 160);
        engine.select_tool(tool.clone()).unwrap();
        if tool == CanvasTool::Spray {
            engine
                .set_spray_params(48.0, StrokeSliderRange::Medium, SprayMode::Smudge)
                .unwrap();
        } else {
            engine
                .set_scatter_params(48.0, StrokeSliderRange::Medium)
                .unwrap();
        }
        check_virtual_drag(&mut engine, false);
        let _ = fs::remove_dir_all(dir);
    }
}

#[test]
fn virtual_splatter_keeps_spraying_at_the_current_pointer() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("live-particles", 240, 160);
    engine.select_tool(CanvasTool::Scatter).unwrap();
    engine.set_simulate_pressure(true).unwrap();
    engine.set_primary_color_hex("#00ff00".into()).unwrap();
    engine
        .set_scatter_params(32.0, StrokeSliderRange::Medium)
        .unwrap();
    fill_half_red_half_blue(&engine, &engine.state().selected_layer_id);
    let before = read_frame(&engine, &[]);
    mouse_at(POINTER_DOWN, 60., 0.);
    // Stay inside the virtual release window, then hold at the new position.
    for i in 1..=30 {
        mouse_at(POINTER_MOVE, 60. + i as f64 * 4., i as f64 * 8.);
    }
    let moving = read_frame(&engine, &before);
    for i in 1..=10 {
        misarin_bridge_spray_tick(240. + i as f64 * 40.);
    }
    let held = read_frame(&engine, &moving);
    assert!(held != moving, "no spray during dwell");
    for (a, b) in moving.chunks_exact(240).zip(held.chunks_exact(240)) {
        assert_eq!(&a[..120], &b[..120], "sprayed at the previous position");
    }
    mouse_at(POINTER_CANCEL, 180., 650.);
    assert!(read_frame(&engine, &held) == before);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn virtual_liquify_pushes_pixels_before_lift_without_foreground_ink() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("live-liquify", 160, 160);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_liquify_params(64.0, 0.8, 0.6, 0.25).unwrap();
    check_virtual_drag(&mut engine, true);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn liquify_sub_spacing_preview_cancels_and_commits_in_one_undo() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("tiny-liquify", 160, 160);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_liquify_params(64.0, 0.8, 0.6, 0.25).unwrap();
    engine.set_simulate_pressure(false).unwrap();
    let lid = engine.state().selected_layer_id.clone();
    fill_half_red_half_blue(&engine, &lid);
    let before = read_frame(&engine, &[]);
    mouse_at(POINTER_DOWN, 80.0, 0.0);
    let rev = current_pixel_revision();
    mouse_at(POINTER_MOVE, 81.0, 8.0);
    assert!(current_pixel_revision() > rev);
    let live = read_frame(&engine, &before);
    assert!(live != before, "missing one-pixel push");
    assert_eq!(diff_pixels_from_split(&engine, &lid).0, 0);
    let rev = current_pixel_revision();
    mouse_at(POINTER_CANCEL, 81.0, 16.0);
    assert!(current_pixel_revision() > rev);
    assert!(read_frame(&engine, &live) == before);
    assert_eq!(diff_pixels_from_split(&engine, &lid).0, 0);

    dispatch_stroke(
        DEVICE_MOUSE,
        &[(80.0, 80.0, 1.0, 32.0), (81.0, 80.0, 1.0, 40.0)],
    );
    assert!(read_frame(&engine, &before) == live);
    engine.undo().unwrap();
    assert!(read_frame(&engine, &live) == before);

    // Accumulate every short move. A host reporting only the endpoint on
    // release must push the same pixels as a high-frequency pointer.
    mouse_at(POINTER_DOWN, 68., 60.);
    for x in 69..=92 {
        mouse_at(POINTER_MOVE, x as f64, x as f64);
    }
    let dense = read_frame(&engine, &before);
    mouse_at(POINTER_UP, 92., 96.);
    assert!(dense != before && read_frame(&engine, &dense) == dense);
    engine.undo().unwrap();
    mouse_at(POINTER_DOWN, 68., 110.);
    mouse_at(POINTER_UP, 92., 146.);
    assert!(read_frame(&engine, &[]) == dense);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn spray_soft_and_splatter_respond_to_stylus_and_virtual_pressure() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("spray", 200, 200);
    engine.select_tool(CanvasTool::Spray).unwrap();
    engine.set_primary_color_hex("#000000".to_string()).unwrap();
    engine
        .set_spray_params(80.0, StrokeSliderRange::Medium, SprayMode::Smudge)
        .unwrap();

    let lid = engine.state().selected_layer_id.clone();
    dispatch_stroke(
        DEVICE_STYLUS,
        &[
            (30.0, 100.0, 0.12, 0.0),
            (100.0, 100.0, 0.12, 16.0),
            (170.0, 100.0, 0.12, 32.0),
        ],
    );
    let (low_sum, low_cnt) = layer_alpha_sum_and_count(&engine, &lid);

    engine.clear_layer(lid.clone()).unwrap();
    dispatch_stroke(
        DEVICE_STYLUS,
        &[
            (30.0, 100.0, 0.95, 100.0),
            (100.0, 100.0, 0.95, 116.0),
            (170.0, 100.0, 0.95, 132.0),
        ],
    );
    let (high_sum, high_cnt) = layer_alpha_sum_and_count(&engine, &lid);

    assert!(
        low_sum > 0,
        "low pressure spray should still paint visible mist"
    );
    assert!(
        high_sum > low_sum * 2,
        "high pressure soft spray should deposit much more ink: low={low_sum}, high={high_sum}"
    );
    assert!(
        high_cnt > low_cnt,
        "high pressure soft spray should cover larger radius: low={low_cnt}, high={high_cnt}"
    );

    // 2. Scatter tool
    engine.clear_layer(lid.clone()).unwrap();
    engine.select_tool(CanvasTool::Scatter).unwrap();
    engine
        .set_scatter_params(100.0, StrokeSliderRange::Medium)
        .unwrap();
    dispatch_stroke(
        DEVICE_STYLUS,
        &[
            (40.0, 100.0, 0.12, 200.0),
            (100.0, 100.0, 0.12, 216.0),
            (160.0, 100.0, 0.12, 232.0),
        ],
    );
    let (sp_low_sum, _) = layer_alpha_sum_and_count(&engine, &lid);

    engine.clear_layer(lid.clone()).unwrap();
    dispatch_stroke(
        DEVICE_STYLUS,
        &[
            (40.0, 100.0, 0.95, 300.0),
            (100.0, 100.0, 0.95, 316.0),
            (160.0, 100.0, 0.95, 332.0),
        ],
    );
    let (sp_high_sum, _) = layer_alpha_sum_and_count(&engine, &lid);
    assert!(sp_low_sum > 0);
    assert!(
        sp_high_sum > sp_low_sum * 2,
        "high pressure splatter should deposit significantly more ink: low={sp_low_sum}, high={sp_high_sum}"
    );

    // 3. Mouse virtual pressure works on Spray too
    engine.clear_layer(lid.clone()).unwrap();
    engine.select_tool(CanvasTool::Spray).unwrap();
    engine
        .set_spray_params(80.0, StrokeSliderRange::Medium, SprayMode::Smudge)
        .unwrap();
    engine.set_simulate_pressure(false).unwrap();
    dispatch_stroke(
        DEVICE_MOUSE,
        &[
            (30.0, 100.0, 1.0, 400.0),
            (100.0, 100.0, 1.0, 412.0),
            (170.0, 100.0, 1.0, 424.0),
        ],
    );
    let (const_sum, _) = layer_alpha_sum_and_count(&engine, &lid);

    engine.clear_layer(lid.clone()).unwrap();
    engine.set_simulate_pressure(true).unwrap();
    dispatch_stroke(
        DEVICE_MOUSE,
        &[
            (30.0, 100.0, 1.0, 500.0),
            (100.0, 100.0, 1.0, 512.0),
            (170.0, 100.0, 1.0, 524.0),
        ],
    );
    let (virt_sum, _) = layer_alpha_sum_and_count(&engine, &lid);
    assert!(
        virt_sum > 0 && virt_sum < const_sum,
        "virtual pressure should modulate spray vs constant full pressure: virt={virt_sum}, const={const_sum}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn smudge_and_liquify_respond_strongly_to_stylus_pressure() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("smudge-liquify", 160, 160);
    let lid = engine.state().selected_layer_id.clone();
    engine.select_tool(CanvasTool::Smudge).unwrap();
    engine.set_smudge_params(60.0, 0.75, 0.6).unwrap();

    fill_half_red_half_blue(&engine, &lid);
    dispatch_stroke(
        DEVICE_STYLUS,
        &[
            (60.0, 80.0, 0.12, 0.0),
            (85.0, 80.0, 0.12, 16.0),
            (110.0, 80.0, 0.12, 32.0),
        ],
    );
    let (smudge_low_cnt, smudge_low_energy) = diff_pixels_from_split(&engine, &lid);

    fill_half_red_half_blue(&engine, &lid);
    dispatch_stroke(
        DEVICE_STYLUS,
        &[
            (60.0, 80.0, 0.95, 100.0),
            (85.0, 80.0, 0.95, 116.0),
            (110.0, 80.0, 0.95, 132.0),
        ],
    );
    let (smudge_high_cnt, smudge_high_energy) = diff_pixels_from_split(&engine, &lid);

    assert!(smudge_low_energy > 0);
    assert!(
        smudge_high_cnt > smudge_low_cnt && smudge_high_energy > smudge_low_energy * 3,
        "smudge should respond clearly to pressure: low=({smudge_low_cnt},{smudge_low_energy}), high=({smudge_high_cnt},{smudge_high_energy})"
    );

    // Liquify
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_liquify_params(64.0, 0.8, 0.6, 0.25).unwrap();

    fill_half_red_half_blue(&engine, &lid);
    dispatch_stroke(
        DEVICE_STYLUS,
        &[
            (60.0, 80.0, 0.12, 200.0),
            (85.0, 80.0, 0.12, 216.0),
            (110.0, 80.0, 0.12, 232.0),
        ],
    );
    let (liq_low_cnt, liq_low_energy) = diff_pixels_from_split(&engine, &lid);

    fill_half_red_half_blue(&engine, &lid);
    dispatch_stroke(
        DEVICE_STYLUS,
        &[
            (60.0, 80.0, 0.95, 300.0),
            (85.0, 80.0, 0.95, 316.0),
            (110.0, 80.0, 0.95, 332.0),
        ],
    );
    let (liq_high_cnt, liq_high_energy) = diff_pixels_from_split(&engine, &lid);

    assert!(liq_low_energy > 0);
    assert!(
        liq_high_cnt > liq_low_cnt && liq_high_energy > liq_low_energy * 3,
        "liquify should respond clearly to pressure: low=({liq_low_cnt},{liq_low_energy}), high=({liq_high_cnt},{liq_high_energy})"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn selection_pen_pressure_toggle_controls_stylus_sensitivity() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("selpen", 200, 200);
    engine.select_tool(CanvasTool::SelectionPen).unwrap();
    engine
        .set_selection_pen_mode(SelectionPenMode::Add)
        .unwrap();
    engine
        .set_selection_params(
            engine.state().brush_options.selection_shape.clone(),
            false,
            40.0,
        )
        .unwrap();

    // Enabled by default.
    assert!(engine.state().brush_options.selection_pen_pressure_enabled);
    assert!(engine.state().tools.selection_pen_pressure_enabled);

    // Low pressure vs high pressure when enabled.
    dispatch_stroke(
        DEVICE_STYLUS,
        &[(40.0, 100.0, 0.10, 0.0), (140.0, 100.0, 0.10, 20.0)],
    );
    let low_area = selection_pixel_count(&engine);

    engine.deselect().unwrap();
    dispatch_stroke(
        DEVICE_STYLUS,
        &[(40.0, 100.0, 0.98, 40.0), (140.0, 100.0, 0.98, 60.0)],
    );
    let high_area = selection_pixel_count(&engine);

    assert!(low_area > 0);
    assert!(
        high_area > low_area * 2,
        "selection pen with pressure ON should vary width: low={low_area}, high={high_area}"
    );

    // Toggle OFF: low pressure and high pressure produce identical fixed width.
    engine.set_selection_pen_pressure_enabled(false).unwrap();
    assert!(!engine.state().brush_options.selection_pen_pressure_enabled);

    engine.deselect().unwrap();
    dispatch_stroke(
        DEVICE_STYLUS,
        &[(40.0, 100.0, 0.10, 100.0), (140.0, 100.0, 0.10, 120.0)],
    );
    let off_low_area = selection_pixel_count(&engine);

    engine.deselect().unwrap();
    dispatch_stroke(
        DEVICE_STYLUS,
        &[(40.0, 100.0, 0.98, 140.0), (140.0, 100.0, 0.98, 160.0)],
    );
    let off_high_area = selection_pixel_count(&engine);

    assert_eq!(
        off_low_area, off_high_area,
        "selection pen with pressure OFF should ignore stylus pressure"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn layer_multiselect_operations_reorder_move_and_atomic_undo() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("multiselect", 64, 64);
    // Start with 2 default layers, add 2 more -> 4 layers (bottom..top: L0, L1, L2, L3).
    engine.add_layer().unwrap();
    engine.add_layer().unwrap();
    let st = engine.state();
    assert_eq!(st.layers.len(), 4);
    // `st.layers` is top-to-bottom: [0]=top(L3), [1]=L2, [2]=L1, [3]=bottom(L0)
    let id_top = st.layers[0].id.clone();
    let id_mid1 = st.layers[1].id.clone();
    let id_mid2 = st.layers[2].id.clone();
    let id_bot = st.layers[3].id.clone();

    // Paint distinct pixels onto L2 and L1 for merge & move tests.
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        let i1 = doc.layer_index(&id_mid1).unwrap();
        doc.layers[i1].pixels_mut()[10 * 64 + 10] = 0xFFFF_0000;
        let i2 = doc.layer_index(&id_mid2).unwrap();
        doc.layers[i2].pixels_mut()[20 * 64 + 20] = 0xFF00_FF00;
    }

    // 1. Toggle select & range select & context select
    engine.select_layer(id_top.clone()).unwrap();
    assert_eq!(engine.state().selected_layer_count, 1);
    assert!(!engine.state().has_multi_layer_selection);

    engine.select_layer_toggle(id_mid2.clone()).unwrap();
    assert_eq!(engine.state().selected_layer_count, 2);
    assert!(engine.state().has_multi_layer_selection);

    // Context select on already-selected row keeps multi-selection
    engine.select_layer_for_context(id_top.clone()).unwrap();
    assert_eq!(engine.state().selected_layer_count, 2);

    // Context select on unselected row collapses to single selection of that row
    engine.select_layer_for_context(id_bot.clone()).unwrap();
    assert_eq!(engine.state().selected_layer_count, 1);
    assert_eq!(engine.state().selected_layer_id, id_bot);

    // Shift range select from bottom to mid1 -> selects L0, L1, L2 (3 layers)
    engine.select_layer_range(id_mid1.clone()).unwrap();
    assert_eq!(engine.state().selected_layer_count, 3);

    // Select all & deselect multi
    engine.select_all_layers().unwrap();
    assert_eq!(engine.state().selected_layer_count, 4);
    assert!(!engine.state().can_delete_selected_layers); // cannot delete all layers
    engine.deselect_multi_layers().unwrap();
    assert_eq!(engine.state().selected_layer_count, 1);

    // Step selection & extend selection
    engine.select_layer(id_mid2.clone()).unwrap();
    engine.select_layer_step(1, true).unwrap(); // extend up to id_mid1
    assert_eq!(engine.state().selected_layer_count, 2);
    assert!(engine.state().selected_layer_ids.contains(&id_mid1));
    assert!(engine.state().selected_layer_ids.contains(&id_mid2));

    // 2. Batch visibility & lock & blend mode & opacity -> each is 1 atomic undo
    engine.set_selected_layers_visibility(false).unwrap();
    assert!(
        engine
            .state()
            .layers
            .iter()
            .filter(|l| l.selected)
            .all(|l| !l.visible)
    );
    engine.undo().unwrap();
    assert!(
        engine
            .state()
            .layers
            .iter()
            .filter(|l| l.selected)
            .all(|l| l.visible)
    );

    engine
        .set_layer_blend_mode(
            engine.state().selected_layer_id.clone(),
            BlendMode::Multiply,
        )
        .unwrap();
    assert!(
        engine
            .state()
            .layers
            .iter()
            .filter(|l| l.selected)
            .all(|l| l.blend_mode == BlendMode::Multiply)
    );
    engine.undo().unwrap();
    assert!(
        engine
            .state()
            .layers
            .iter()
            .filter(|l| l.selected)
            .all(|l| l.blend_mode == BlendMode::Normal)
    );

    // 3. Multi-layer canvas move (LayerAdjust) translates both selected layers & undoes in 1 step
    engine.select_tool(CanvasTool::LayerAdjust).unwrap();
    dispatch_stroke(
        DEVICE_MOUSE,
        &[(10.0, 10.0, 1.0, 0.0), (15.0, 13.0, 1.0, 20.0)],
    );
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let doc = guard.active_doc();
        let i1 = doc.layer_index(&id_mid1).unwrap();
        let i2 = doc.layer_index(&id_mid2).unwrap();
        assert_eq!(doc.layers[i1].pixels[13 * 64 + 15], 0xFFFF_0000);
        assert_eq!(doc.layers[i2].pixels[23 * 64 + 25], 0xFF00_FF00);
    }
    engine.undo().unwrap();
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let doc = guard.active_doc();
        let i1 = doc.layer_index(&id_mid1).unwrap();
        let i2 = doc.layer_index(&id_mid2).unwrap();
        assert_eq!(doc.layers[i1].pixels[10 * 64 + 10], 0xFFFF_0000);
        assert_eq!(doc.layers[i2].pixels[20 * 64 + 20], 0xFF00_FF00);
    }

    // 4. Multi-layer reorder drags both selected layers together
    // Currently top-to-bottom: [0]=top, [1]=mid1(sel), [2]=mid2(sel), [3]=bot
    engine.reorder_layer(1, 0).unwrap(); // drag selected block to very top
    let order_after: Vec<String> = engine.state().layers.iter().map(|l| l.id.clone()).collect();
    assert_eq!(
        order_after,
        vec![
            id_mid1.clone(),
            id_mid2.clone(),
            id_top.clone(),
            id_bot.clone()
        ]
    );
    engine.undo().unwrap();

    // 5. Batch duplicate -> +2 layers, 1 undo restores 4 layers
    engine.duplicate_selected_layers().unwrap();
    assert_eq!(engine.state().layers.len(), 6);
    assert_eq!(engine.state().selected_layer_count, 2);
    engine.undo().unwrap();
    assert_eq!(engine.state().layers.len(), 4);

    // 6. Merge selected layers -> merges L2 & L1 into 1 layer containing both pixels, 1 undo restores
    engine.select_layer(id_mid2.clone()).unwrap();
    engine.select_layer_toggle(id_mid1.clone()).unwrap();
    engine.merge_selected_layers().unwrap();
    assert_eq!(engine.state().layers.len(), 3);
    {
        let merged_id = engine.state().selected_layer_id.clone();
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let doc = guard.active_doc();
        let idx = doc.layer_index(&merged_id).unwrap();
        assert_eq!(doc.layers[idx].pixels[10 * 64 + 10], 0xFFFF_0000);
        assert_eq!(doc.layers[idx].pixels[20 * 64 + 20], 0xFF00_FF00);
    }
    engine.undo().unwrap();
    assert_eq!(engine.state().layers.len(), 4);

    // 7. Batch delete -> removes 2 layers in 1 undo step
    engine.select_layer(id_mid2.clone()).unwrap();
    engine.select_layer_toggle(id_mid1.clone()).unwrap();
    engine.delete_selected_layers().unwrap();
    assert_eq!(engine.state().layers.len(), 2);
    engine.undo().unwrap();
    assert_eq!(engine.state().layers.len(), 4);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn touch_context_selection_menu_and_layer_groups_full_lifecycle() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("layer_groups_and_touch_multiselect", 32, 32);
    // Starts with 2 default layers, add 2 more -> 4 layers
    engine.add_layer().unwrap(); // L3
    engine.add_layer().unwrap(); // L4

    // UI order (top to bottom): [0]=L4, [1]=L3, [2]=L2, [3]=BG
    let initial: Vec<String> = engine.state().layers.iter().map(|l| l.id.clone()).collect();
    assert_eq!(initial.len(), 4);
    let (id_top, id_mid1, id_mid2, id_bot) = (
        initial[0].clone(),
        initial[1].clone(),
        initial[2].clone(),
        initial[3].clone(),
    );

    // Paint distinct opaque pixels on L4 (red at 2,2) and L3 (green at 4,4) and BG (blue at 6,6)
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        let i_top = doc.layer_index(&id_top).unwrap();
        doc.layers[i_top].pixels_mut()[2 * 32 + 2] = 0xFFFF_0000;
        let i_mid1 = doc.layer_index(&id_mid1).unwrap();
        doc.layers[i_mid1].pixels_mut()[4 * 32 + 4] = 0xFF00_FF00;
        let i_bot = doc.layer_index(&id_bot).unwrap();
        doc.layers[i_bot].pixels_mut()[6 * 32 + 6] = 0xFF00_00FF;
        doc.mark_changed(false);
    }

    // 1. Touch/context menu selection: "选择", "选择为第一个", "选择为最后一个", "取消选择"
    engine.select_layer(id_top.clone()).unwrap();
    engine.select_layer_add(id_mid2.clone()).unwrap();
    assert_eq!(engine.state().selected_layer_count, 2);
    assert!(engine.state().selected_layer_ids.contains(&id_top));
    assert!(engine.state().selected_layer_ids.contains(&id_mid2));

    // "取消选择" removes just that layer without clearing the rest
    engine.deselect_layer(id_top.clone()).unwrap();
    assert_eq!(engine.state().selected_layer_count, 1);
    assert_eq!(engine.state().selected_layer_id, id_mid2);

    // "选择为第一个" -> "选择为最后一个" selects contiguous range in either direction
    engine.select_layer_as_first(id_mid2.clone()).unwrap();
    assert_eq!(engine.state().selected_layer_count, 1);
    engine.select_layer_as_last(id_top.clone()).unwrap();
    assert_eq!(engine.state().selected_layer_count, 3);
    assert!(engine.state().selected_layer_ids.contains(&id_top));
    assert!(engine.state().selected_layer_ids.contains(&id_mid1));
    assert!(engine.state().selected_layer_ids.contains(&id_mid2));

    // Touch virtual modifiers (Ctrl & Shift) also drive multi-select on normal tap
    engine.select_layer(id_bot.clone()).unwrap();
    engine
        .set_touch_modifier(TouchModifierKind::Ctrl, true)
        .unwrap();
    engine.select_layer(id_mid1.clone()).unwrap();
    assert_eq!(engine.state().selected_layer_count, 2);
    engine.clear_touch_modifiers().unwrap();

    // 2. Group selected layers (L4 & L3) -> creates PassThrough folder with depth=1 children
    engine.select_layer_as_first(id_top.clone()).unwrap();
    engine.select_layer_as_last(id_mid1.clone()).unwrap();
    engine.group_selected_layers().unwrap();
    let state = engine.state();
    assert!(state.has_layer_groups);
    assert!(state.active_layer_is_group);
    let group_id = state.selected_layer_id.clone();
    assert_eq!(state.layers.len(), 5);
    assert_eq!(state.layers[0].id, group_id);
    assert!(state.layers[0].is_group);
    assert_eq!(state.layers[0].depth, 0);
    assert_eq!(state.layers[0].child_count, 2);
    assert_eq!(state.layers[0].blend_mode, BlendMode::PassThrough);
    assert_eq!(state.layers[1].id, id_top);
    assert_eq!(state.layers[1].depth, 1);
    assert_eq!(state.layers[2].id, id_mid1);
    assert_eq!(state.layers[2].depth, 1);

    // 3. Group compositing: visible renders children; hidden hides all children; opacity scales group
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let comp = guard.active_doc().composite_argb();
        assert_eq!(comp[2 * 32 + 2], 0xFFFF_0000);
        assert_eq!(comp[4 * 32 + 4], 0xFF00_FF00);
        assert_eq!(comp[6 * 32 + 6], 0xFF00_00FF);
    }
    engine
        .set_layer_visibility(group_id.clone(), false)
        .unwrap();
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let comp = guard.active_doc().composite_argb();
        // Background white at (2,2) and (4,4) because group is hidden
        assert_eq!(comp[2 * 32 + 2], 0xFFFF_FFFF);
        assert_eq!(comp[4 * 32 + 4], 0xFFFF_FFFF);
        assert_eq!(comp[6 * 32 + 6], 0xFF00_00FF);
    }
    engine.set_layer_visibility(group_id.clone(), true).unwrap();

    // 3b. Group opacity preview, commit, undo & redo must update incremental composite/present caches
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        let mut bgra = vec![0u8; 32 * 32 * 4];
        doc.write_dirty_bgra_premul_into(Some(&mut bgra), true);
        let expected_full = doc.composite_argb();
        let rgba_full = doc.ensure_composite_rgba(false).to_vec();
        assert_eq!(rgba_full[(2 * 32 + 2) * 4..][..4], [255, 0, 0, 255]);
        assert_eq!(expected_full[2 * 32 + 2], 0xFFFF_0000);
    }
    let prev_rev = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        guard.active_doc().pixel_revision
    };
    engine
        .preview_layer_opacity_pct(group_id.clone(), 50.0)
        .unwrap();
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        assert!(
            doc.pixel_revision > prev_rev,
            "preview_layer_opacity_pct on group must bump pixel_revision"
        );
        let mut bgra = vec![0u8; 32 * 32 * 4];
        assert!(
            doc.write_dirty_bgra_premul_into(Some(&mut bgra), false).0 > 0,
            "preview_layer_opacity_pct on group must dirty presenter"
        );
        let expected = doc.composite_argb();
        let rgba = doc.ensure_composite_rgba(false).to_vec();
        // Red (255,0,0) over White (255,255,255) at 50% -> ~(255, 127, 127, 255)
        let r_px = &rgba[(2 * 32 + 2) * 4..][..4];
        assert_eq!(r_px[0], 255);
        assert!(
            (r_px[1] as i32 - 127).abs() <= 1 && (r_px[2] as i32 - 127).abs() <= 1,
            "expected ~50% blended red pixel, got {r_px:?}"
        );
        // Green (0,255,0) over White (255,255,255) at 50% -> ~(127, 255, 127, 255)
        let g_px = &rgba[(4 * 32 + 4) * 4..][..4];
        assert_eq!(g_px[1], 255);
        assert!(
            (g_px[0] as i32 - 127).abs() <= 1 && (g_px[2] as i32 - 127).abs() <= 1,
            "expected ~50% blended green pixel, got {g_px:?}"
        );
        // Outside group: blue at (6,6) must remain solid blue
        assert_eq!(&rgba[(6 * 32 + 6) * 4..][..4], &[0, 0, 255, 255]);
        assert_eq!(
            rgba[(2 * 32 + 2) * 4],
            ((expected[2 * 32 + 2] >> 16) & 0xff) as u8
        );
        assert_eq!(
            rgba[(2 * 32 + 2) * 4 + 1],
            ((expected[2 * 32 + 2] >> 8) & 0xff) as u8
        );
    }
    engine
        .commit_layer_opacity_pct(group_id.clone(), 50.0)
        .unwrap();
    engine.undo().unwrap();
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        let mut bgra = vec![0u8; 32 * 32 * 4];
        assert!(
            doc.write_dirty_bgra_premul_into(Some(&mut bgra), false).0 > 0,
            "undo of group opacity must dirty presenter"
        );
        let rgba = doc.ensure_composite_rgba(false).to_vec();
        assert_eq!(&rgba[(2 * 32 + 2) * 4..][..4], &[255, 0, 0, 255]);
        assert_eq!(&rgba[(4 * 32 + 4) * 4..][..4], &[0, 255, 0, 255]);
    }
    engine.redo().unwrap();
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        let mut bgra = vec![0u8; 32 * 32 * 4];
        assert!(
            doc.write_dirty_bgra_premul_into(Some(&mut bgra), false).0 > 0,
            "redo of group opacity must dirty presenter"
        );
        let rgba = doc.ensure_composite_rgba(false).to_vec();
        assert!((rgba[(2 * 32 + 2) * 4 + 1] as i32 - 127).abs() <= 1);
    }
    engine.set_layer_opacity(group_id.clone(), 1.0).unwrap();
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        let rgba = doc.ensure_composite_rgba(false).to_vec();
        assert_eq!(&rgba[(2 * 32 + 2) * 4..][..4], &[255, 0, 0, 255]);
        assert_eq!(&rgba[(4 * 32 + 4) * 4..][..4], &[0, 255, 0, 255]);
    }

    // 4. Collapse/expand group hides descendants in UI summaries & folds selection to group
    engine.select_layer(id_top.clone()).unwrap();
    engine
        .toggle_layer_group_expanded(group_id.clone())
        .unwrap();
    let collapsed = engine.state();
    assert_eq!(collapsed.layers.len(), 3); // [Group, L2, BG]
    assert_eq!(collapsed.selected_layer_id, group_id);
    engine
        .toggle_layer_group_expanded(group_id.clone())
        .unwrap();
    assert_eq!(engine.state().layers.len(), 5);

    // 5. Drag L2 into group & drag L4 out of group via parent header
    // Current top-to-bottom: [0]=Group, [1]=L4, [2]=L3, [3]=L2, [4]=BG
    engine.reorder_layer(3, 0).unwrap(); // drag L2 onto Group -> moves into Group!
    assert_eq!(engine.state().layers[0].child_count, 3);
    assert!(
        engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == id_mid2)
            .unwrap()
            .depth
            == 1
    );
    // Drag child at index 1 up onto its parent group header (index 0) -> pops out above group
    let popped_id = engine.state().layers[1].id.clone();
    engine.reorder_layer(1, 0).unwrap();
    assert_eq!(engine.state().layers[0].id, popped_id);
    assert_eq!(engine.state().layers[0].depth, 0);
    engine.undo().unwrap();
    engine.undo().unwrap();

    // 6. Move tool on selected group moves all descendant leaf layers together
    engine.select_layer(group_id.clone()).unwrap();
    engine.select_tool(CanvasTool::LayerAdjust).unwrap();
    dispatch_stroke(
        DEVICE_MOUSE,
        &[(10.0, 10.0, 1.0, 0.0), (13.0, 12.0, 1.0, 20.0)],
    );
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let doc = guard.active_doc();
        assert_eq!(
            doc.layers[doc.layer_index(&id_top).unwrap()].pixels[4 * 32 + 5],
            0xFFFF_0000
        );
        assert_eq!(
            doc.layers[doc.layer_index(&id_mid1).unwrap()].pixels[6 * 32 + 7],
            0xFF00_FF00
        );
    }
    engine.undo().unwrap();

    // 7. Duplicate group deep-clones subtree; Undo restores
    engine.duplicate_layer(group_id.clone()).unwrap();
    assert_eq!(engine.state().layers.len(), 8); // +1 group + 2 children
    engine.undo().unwrap();
    assert_eq!(engine.state().layers.len(), 5);

    // 8. Merge group flattens into 1 raster layer containing both children's pixels; Undo restores
    engine.merge_layer_down(group_id.clone()).unwrap();
    assert_eq!(engine.state().layers.len(), 3);
    assert!(!engine.state().layers[0].is_group);
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let comp = guard.active_doc().composite_argb();
        assert_eq!(comp[2 * 32 + 2], 0xFFFF_0000);
        assert_eq!(comp[4 * 32 + 4], 0xFF00_FF00);
    }
    engine.undo().unwrap();
    assert_eq!(engine.state().layers.len(), 5);

    // 9. .rin & .psd roundtrip preserve layer group hierarchy
    let project_doc = {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        guard.active_doc_mut().to_project_document()
    };
    let rin_bytes = misa_rin_formats::rin::encode(&project_doc).expect("encode rin with groups");
    let decoded_rin =
        misa_rin_formats::rin::decode(&rin_bytes, None).expect("decode rin with groups");
    assert_eq!(decoded_rin.layers.iter().filter(|l| l.is_group).count(), 1);
    assert_eq!(
        decoded_rin
            .layers
            .iter()
            .filter(|l| l.parent_id.is_some())
            .count(),
        2
    );

    let psd_bytes = misa_rin_formats::psd_export::export_psd_bytes(&project_doc)
        .expect("export psd with groups");
    let decoded_psd = misa_rin_formats::psd_export::import_psd_bytes(&psd_bytes, Some("psd"))
        .expect("reimport psd with groups");
    assert_eq!(decoded_psd.layers.iter().filter(|l| l.is_group).count(), 1);
    assert_eq!(
        decoded_psd
            .layers
            .iter()
            .filter(|l| l.parent_id.is_some())
            .count(),
        2
    );

    // 10. Ungroup restores flat layers and Undo restores the group
    engine.ungroup_layer(group_id.clone()).unwrap();
    assert!(!engine.state().has_layer_groups);
    assert_eq!(engine.state().layers.len(), 4);
    assert_eq!(engine.state().selected_layer_count, 2);
    engine.undo().unwrap();
    assert!(engine.state().has_layer_groups);
    assert_eq!(engine.state().layers.len(), 5);

    let _ = fs::remove_dir_all(&dir);
}

/// One sample per original pixel, even across lifts. This is the same 2 px
/// ink test as the visual comparison, measured at the centre of the brush.
#[test]
fn liquify_keeps_thin_ink_sharp_over_multiple_strokes() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("liquify-line", 160, 160);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_simulate_pressure(false).unwrap();
    assert_eq!(engine.state().tools.liquify_mix, 0.0);
    let core = engine.shared_core();
    {
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        for row in doc
            .selected_layer_mut()
            .unwrap()
            .pixels_mut()
            .chunks_exact_mut(160)
        {
            row.fill(0xffff_ffff);
            row[79..81].fill(0xff00_0000);
        }
        doc.mark_changed(true);
    }

    let mut live = read_frame(&engine, &[]);
    for i in 0..6 {
        let t = i as f64 * 200.0;
        let x = |j: i32| {
            if i % 2 == 0 {
                80.0 + j as f64
            } else {
                104.0 - j as f64
            }
        };
        mouse_at(POINTER_DOWN, x(0), t);
        for step in 1..=12 {
            mouse_at(POINTER_MOVE, x(step * 2), t + step as f64 * 8.0);
            live = read_frame(&engine, &live);
            assert!(read_frame(&engine, &[]) == live, "preview accumulated");
        }
        mouse_at(POINTER_UP, x(24), t + 104.0);
        assert!(live == read_frame(&engine, &live), "tip changed on lift");
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        let scan = &layer.pixels[80 * 160..81 * 160];
        let darkest = scan.iter().map(|p| p & 255).min().unwrap();
        let width = scan.iter().filter(|p| *p & 255 < 245).count();
        assert!(
            darkest < 32 && width <= 4,
            "blurred or ghosted stroke {} (darkest={darkest}, width={width})",
            i + 1
        );
        if i == 0 {
            assert!(
                scan[86..95].iter().any(|p| p & 255 < 32),
                "line did not move"
            );
        }
    }
    assert_eq!(core.lock().unwrap().active_doc().undo_stack.len(), 6);
    let _ = fs::remove_dir_all(dir);
}

fn liquify_ramp(engine: &MisaRinEngine) -> Vec<u32> {
    let core = engine.shared_core();
    let mut g = core.lock().unwrap();
    let doc = g.active_doc_mut();
    let width = doc.width as usize;
    let pixels = doc.selected_layer_mut().unwrap().pixels_mut();
    for (k, color) in pixels.iter_mut().enumerate() {
        *color =
            0xff00_0000 | (((k % width) & 255) as u32) << 16 | (((k / width) & 255) as u32) << 8;
    }
    doc.mark_changed(true);
    drop(g);
    read_frame(engine, &[])
}

#[test]
fn grab_previews_the_endpoint_without_trails_and_commits_once() {
    use misa_rin_core::native_bridge::misarin_bridge_live_brush_cursor_diameter as diameter;
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("grab-live", 160, 160);
    engine.select_tool(CanvasTool::Grab).unwrap();
    engine.set_primary_color_hex("#00ff00".into()).unwrap();
    engine.set_simulate_pressure(true).unwrap();
    engine.set_brush_cursor_follows_pressure(true).unwrap();
    let size = engine.state().tools.grab_size;
    assert_eq!(engine.state().brush_size_display.size, size);
    let before = liquify_ramp(&engine);
    let core = engine.shared_core();
    let undo_count = || core.lock().unwrap().active_doc().undo_stack.len();
    let baseline = undo_count();
    let send = |kind, x, y, p, time| {
        misarin_bridge_pointer_event_ext(kind, x, y, p, 0., 0., 0., DEVICE_STYLUS, 0, time);
    };
    send(POINTER_DOWN, 39., 81., 0., 0.);
    assert_eq!(diameter(), size as f32);
    assert!(read_frame(&engine, &before) == before);
    let rev = current_pixel_revision();
    send(POINTER_MOVE, 126., 52., 0.11, 8.);
    assert!(current_pixel_revision() > rev);
    let live = read_frame(&engine, &before);
    assert_eq!(live[52 * 160 + 126], before[81 * 160 + 39]);
    assert_ne!(live[52 * 160 + 126], before[52 * 160 + 126]);
    assert!(live == read_frame(&engine, &[]));
    assert_eq!(undo_count(), baseline);
    send(POINTER_MOVE, 12., 142., 0.99, 16.);
    let detour = read_frame(&engine, &live);
    assert_eq!(diameter(), size as f32);
    assert_eq!(detour[142 * 160 + 12], before[81 * 160 + 39]);
    assert_eq!(detour[52 * 160 + 126], before[52 * 160 + 126]);
    send(POINTER_MOVE, 126., 52., 0.91, 24.);
    assert!(read_frame(&engine, &detour) == live);
    send(POINTER_UP, 126., 52., 0., 32.);
    assert!(read_frame(&engine, &live) == live);
    assert_eq!(undo_count(), baseline + 1);
    assert_eq!(diameter(), 0.);
    engine.undo().unwrap();
    assert!(read_frame(&engine, &live) == before);
    engine.redo().unwrap();
    assert!(read_frame(&engine, &before) == live);
    engine.undo().unwrap();
    // A host with no move packets must use the final UP position.
    send(POINTER_DOWN, 39., 81., 0.4, 48.);
    send(POINTER_UP, 126., 52., 0., 64.);
    assert!(read_frame(&engine, &[]) == live);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn grab_cancels_round_trips_and_taps_without_history_or_foreground_ink() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("grab-cancel", 160, 160);
    engine.select_tool(CanvasTool::Grab).unwrap();
    engine.set_simulate_pressure(true).unwrap();
    engine.set_primary_color_hex("#00ff00".into()).unwrap();
    fill_half_red_half_blue(&engine, &engine.state().selected_layer_id);
    let before = read_frame(&engine, &[]);
    let core = engine.shared_core();
    let history = || {
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        (
            doc.undo_stack.len(),
            doc.redo_stack.len(),
            doc.history_revision,
            doc.dirty,
        )
    };
    let initial = history();
    mouse_at(POINTER_DOWN, 78., 0.);
    mouse_at(POINTER_MOVE, 116., 8.);
    let first = read_frame(&engine, &before);
    assert_ne!(first[80 * 160 + 116], before[80 * 160 + 116]);
    assert!(first.iter().all(|px| px & 0xff00 == 0));
    mouse_at(POINTER_MOVE, 78., 16.);
    assert!(read_frame(&engine, &first) == before);
    mouse_at(POINTER_UP, 78., 24.);
    assert_eq!(history(), initial);
    mouse_at(POINTER_DOWN, 78., 32.);
    mouse_at(POINTER_MOVE, 116., 40.);
    assert!(read_frame(&engine, &before) == first);
    mouse_at(POINTER_CANCEL, 116., 48.);
    assert!(read_frame(&engine, &first) == before);
    let rev = current_pixel_revision();
    mouse_at(POINTER_DOWN, 78., 56.);
    mouse_at(POINTER_UP, 78., 64.);
    assert_eq!(current_pixel_revision(), rev);
    assert_eq!(history(), initial);
    assert!(read_frame(&engine, &[]) == before);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn grab_escape_and_history_keys_cancel_only_the_uncommitted_gesture() {
    use misa_rin_core::native_bridge::misarin_bridge_live_brush_cursor_diameter as diameter;
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("grab-escape", 160, 160);
    engine.select_tool(CanvasTool::Grab).unwrap();
    let before = liquify_ramp(&engine);
    let core = engine.shared_core();
    let history = || {
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        (
            doc.active_stroke.is_some(),
            doc.undo_stack.len(),
            doc.redo_stack.len(),
        )
    };
    mouse_at(POINTER_DOWN, 34., 0.);
    mouse_at(POINTER_UP, 52., 8.);
    let first = read_frame(&engine, &before);
    assert!(first != before);
    for (index, key) in ["escape", "undo", "redo"].iter().enumerate() {
        let t = 16. + index as f64 * 40.;
        let base = if *key == "redo" {
            engine.undo().unwrap();
            &before
        } else {
            &first
        };
        let initial = history();
        mouse_at(POINTER_DOWN, 52., t);
        mouse_at(POINTER_MOVE, 85., t + 8.);
        let preview = read_frame(&engine, base);
        assert!(&preview != base);
        match *key {
            "escape" => engine.cancel_grab().unwrap(),
            "undo" => engine.undo().unwrap(),
            "redo" => engine.redo().unwrap(),
            _ => unreachable!(),
        }
        assert_eq!(diameter(), 0.);
        assert_eq!(history(), initial);
        assert!(&read_frame(&engine, &preview) == base);
        mouse_at(POINTER_MOVE, 90., t + 16.);
        mouse_at(POINTER_UP, 91., t + 24.);
        assert!(&read_frame(&engine, &[]) == base);
        assert_eq!(history(), initial);
    }
    engine.redo().unwrap();
    assert!(read_frame(&engine, &[]) == first);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn grab_and_liquify_share_restore_and_history_but_have_independent_sizes() {
    use misa_rin_protocol::misarin::LiquifyMode;
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("grab-field", 160, 160);
    engine.select_tool(CanvasTool::Grab).unwrap();
    engine.set_grab_size_pos(55.).unwrap();
    let size = engine.state().tools.grab_size;
    engine.set_liquify_params(56., 1., 0.25, 0.).unwrap();
    engine.set_liquify_pressure(false, false).unwrap();
    let before = liquify_ramp(&engine);
    let row = 80 * 160;
    mouse_at(POINTER_DOWN, 43., 0.);
    mouse_at(POINTER_UP, 76., 16.);
    let first = read_frame(&engine, &[]);
    assert_eq!(first[row + 76], before[row + 43]);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    assert_eq!(engine.state().brush_size_display.size, 56.);
    engine.set_liquify_mode(LiquifyMode::Restore).unwrap();
    mouse_at(POINTER_DOWN, 76., 20.);
    mouse_at(POINTER_UP, 76., 24.);
    let restored = read_frame(&engine, &[]);
    assert_eq!(restored[row + 76], before[row + 76]);
    engine.undo().unwrap();
    assert!(read_frame(&engine, &[]) == first);
    engine.select_tool(CanvasTool::Grab).unwrap();
    assert_eq!(engine.state().brush_size_display.size, size);
    mouse_at(POINTER_DOWN, 76., 32.);
    mouse_at(POINTER_MOVE, 107., 40.);
    let second = read_frame(&engine, &first);
    assert_eq!(second[row + 107], before[row + 43]);
    mouse_at(POINTER_MOVE, 76., 48.);
    assert!(read_frame(&engine, &second) == first);
    mouse_at(POINTER_UP, 107., 56.);
    assert!(read_frame(&engine, &[]) == second);
    engine.undo().unwrap();
    assert!(read_frame(&engine, &[]) == first);
    engine.redo().unwrap();
    assert!(read_frame(&engine, &[]) == second);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    mouse_at(POINTER_DOWN, 107., 64.);
    mouse_at(POINTER_UP, 107., 72.);
    assert_eq!(read_frame(&engine, &[])[row + 107], before[row + 107]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn grab_replay_uses_exact_release_and_recorded_size_only() {
    use misa_rin_protocol::misarin::ActionLabelColor;
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("grab-replay", 160, 160);
    engine.select_tool(CanvasTool::Grab).unwrap();
    engine.set_grab_size_pos(51.).unwrap();
    let before = liquify_ramp(&engine);
    let id = {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.actions.library.allow_tool_recording = true;
        g.actions
            .create_action("", "拖拽回放", "", ActionLabelColor::None, true)
            .unwrap()
    };
    mouse_at(POINTER_DOWN, 66.25, 0.);
    mouse_at(POINTER_MOVE, 124., 8.);
    mouse_at(POINTER_MOVE, 47., 16.);
    mouse_at(POINTER_UP, 92.375, 24.);
    engine.stop_action_recording().unwrap();
    let expected = read_frame(&engine, &[]);
    assert!(before != expected);
    engine.undo().unwrap();
    engine.set_grab_size_pos(100.).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.play_action(id).unwrap();
    assert!(read_frame(&engine, &[]) == expected);
    assert_eq!(engine.state().tools.grab_size, 500.);
    assert_eq!(engine.state().tools.active_tool, CanvasTool::Pen);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn grab_mirrors_both_endpoints_and_reverts_temporary_offsets() {
    use misa_rin_protocol::misarin::SymmetryMode;
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("grab-mirror", 160, 160);
    engine.select_tool(CanvasTool::Grab).unwrap();
    engine.set_symmetry_axis(80., 80.).unwrap();
    engine.set_symmetry_mode(SymmetryMode::Vertical).unwrap();
    let before = liquify_ramp(&engine);
    mouse_at(POINTER_DOWN, 41., 0.);
    mouse_at(POINTER_MOVE, 20., 8.);
    let first = read_frame(&engine, &before);
    for (from, to) in [(41, 20), (119, 140)] {
        assert_eq!(first[80 * 160 + to], before[80 * 160 + from]);
    }
    mouse_at(POINTER_MOVE, 65., 16.);
    let detour = read_frame(&engine, &first);
    assert!(detour != first);
    mouse_at(POINTER_MOVE, 20., 24.);
    assert!(read_frame(&engine, &detour) == first);
    mouse_at(POINTER_UP, 20., 32.);
    assert!(read_frame(&engine, &[]) == first);
    engine.undo().unwrap();
    assert!(read_frame(&engine, &first) == before);
    // Reflection about the horizontal axis makes the exact same gesture.
    engine.set_symmetry_mode(SymmetryMode::Horizontal).unwrap();
    mouse_at(POINTER_DOWN, 41., 40.);
    mouse_at(POINTER_MOVE, 97., 48.);
    let on_axis = read_frame(&engine, &before);
    assert_eq!(on_axis[80 * 160 + 97], before[80 * 160 + 41]);
    mouse_at(POINTER_UP, 97., 56.);
    assert!(read_frame(&engine, &[]) == on_axis);
    engine.undo().unwrap();
    engine.set_symmetry_mode(SymmetryMode::Off).unwrap();
    mouse_at(POINTER_DOWN, 41., 64.);
    mouse_at(POINTER_UP, 97., 72.);
    assert!(read_frame(&engine, &[]) == on_axis);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn grab_long_drag_clears_the_old_preview_and_keeps_redo_on_a_round_trip() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("grab-diagonal", 533, 361);
    engine.select_tool(CanvasTool::Grab).unwrap();
    let before = liquify_ramp(&engine);
    let send = |kind, x, y, time| {
        misarin_bridge_pointer_event_ext(kind, x, y, 1., 0., 0., 0., DEVICE_MOUSE, 0, time);
    };
    let source = before[63 * 533 + 64];
    send(POINTER_DOWN, 64., 63., 0.);
    send(POINTER_MOVE, 531., 357., 8.);
    let far = read_frame(&engine, &before);
    assert_eq!(far[357 * 533 + 531], source);
    assert!(far == read_frame(&engine, &[]));
    send(POINTER_MOVE, 6., 65., 16.);
    let near = read_frame(&engine, &far);
    assert_eq!(near[65 * 533 + 6], source);
    assert!(near[160 * 533..] == before[160 * 533..]);
    assert!(near == read_frame(&engine, &[]));
    send(POINTER_UP, 531., 357., 24.);
    assert!(read_frame(&engine, &near) == far);
    engine.undo().unwrap();
    assert!(read_frame(&engine, &far) == before);
    send(POINTER_DOWN, 64., 63., 32.);
    send(POINTER_MOVE, 64., 359., 40.);
    let vertical = read_frame(&engine, &before);
    assert_eq!(vertical[359 * 533 + 64], source);
    send(POINTER_UP, 64., 63., 48.);
    assert!(read_frame(&engine, &vertical) == before);
    engine.redo().unwrap();
    assert!(read_frame(&engine, &[]) == far);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn liquify_radial_taps_warp_in_the_correct_direction_and_cancel_cleanly() {
    use misa_rin_protocol::misarin::LiquifyMode::*;
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("liquify-radial", 160, 160);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_simulate_pressure(false).unwrap();
    engine.set_liquify_params(100., 1., 0.5, 0.).unwrap();
    let before = liquify_ramp(&engine);
    for (i, mode) in [Expand, Pinch, TwirlClockwise, TwirlCounterclockwise]
        .into_iter()
        .enumerate()
    {
        engine.set_liquify_mode(mode.clone()).unwrap();
        assert_eq!(engine.state().brush_options.liquify_mode, mode);
        let t = i as f64 * 200.;
        mouse_at(POINTER_DOWN, 80., t);
        let live = read_frame(&engine, &before);
        let px = live[80 * 160 + 100];
        let (sx, sy) = ((px >> 16) & 255, (px >> 8) & 255);
        match mode {
            Expand => assert!(sx < 100 && sy == 80),
            Pinch => assert!(sx > 100 && sy == 80),
            TwirlClockwise => assert!(sx < 100 && sy < 80),
            TwirlCounterclockwise => assert!(sx < 100 && sy > 80),
            _ => unreachable!(),
        }
        assert_eq!(live[80 * 160 + 80], before[80 * 160 + 80]);
        assert_eq!(live[80 * 160 + 131], before[80 * 160 + 131]);
        mouse_at(POINTER_MOVE, 94., t + 16.);
        let moving = read_frame(&engine, &live);
        assert!(moving != live && moving == read_frame(&engine, &[]));
        mouse_at(POINTER_CANCEL, 94., t + 24.);
        assert!(read_frame(&engine, &moving) == before);
        mouse_at(POINTER_DOWN, 80., t + 50.);
        mouse_at(POINTER_UP, 80., t + 60.);
        assert!(read_frame(&engine, &[]) == live);
        engine.undo().unwrap();
        assert!(read_frame(&engine, &[]) == before);
    }
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn liquify_restore_is_local_and_follows_undo_redo_and_new_edits() {
    use misa_rin_protocol::misarin::LiquifyMode::*;
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("liquify-restore", 160, 160);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_simulate_pressure(false).unwrap();
    engine.set_liquify_params(48., 1., 0.4, 0.).unwrap();
    let before = liquify_ramp(&engine);
    for x in [28., 108.] {
        mouse_at(POINTER_DOWN, x, x);
        mouse_at(POINTER_MOVE, x + 12., x + 10.);
        mouse_at(POINTER_UP, x + 12., x + 20.);
    }
    let warped = read_frame(&engine, &[]);
    let left = 80 * 160 + 40;
    let right = 80 * 160 + 120;
    assert_ne!(before[left], warped[left]);
    assert_ne!(before[right], warped[right]);
    engine.set_liquify_mode(Restore).unwrap();
    mouse_at(POINTER_DOWN, 40., 160.);
    let restored = read_frame(&engine, &warped);
    assert_eq!(restored[left], before[left]);
    assert_eq!(restored[right], warped[right]);
    mouse_at(POINTER_UP, 40., 180.);
    assert!(read_frame(&engine, &[]) == restored);
    engine.undo().unwrap();
    assert!(read_frame(&engine, &[]) == warped);
    engine.undo().unwrap();
    let one = read_frame(&engine, &[]);
    assert_eq!(one[right], before[right]);
    engine.redo().unwrap();
    assert!(read_frame(&engine, &[]) == warped);
    engine.redo().unwrap();
    assert!(read_frame(&engine, &[]) == restored);
    engine.undo().unwrap();
    mouse_at(POINTER_DOWN, 40., 210.);
    mouse_at(POINTER_UP, 40., 220.);
    assert!(
        read_frame(&engine, &[]) == restored,
        "map and pixels diverged after undo"
    );
    // A non-liquify edit on this layer invalidates the old source.
    let core = engine.shared_core();
    {
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        doc.selected_layer_mut().unwrap().pixels_mut()[right] = 0xff00_ffff;
        doc.mark_changed(true);
    }
    let saved = read_frame(&engine, &[]);
    let count = core.lock().unwrap().active_doc().undo_stack.len();
    mouse_at(POINTER_DOWN, 120., 240.);
    mouse_at(POINTER_UP, 120., 250.);
    assert!(read_frame(&engine, &[]) == saved);
    assert_eq!(core.lock().unwrap().active_doc().undo_stack.len(), count);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn liquify_size_and_strength_pressure_are_independent() {
    use misa_rin_protocol::misarin::LiquifyMode;
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("liquify-pressure", 160, 160);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_liquify_mode(LiquifyMode::Expand).unwrap();
    engine.set_liquify_params(120., 1., 0.2, 0.).unwrap();
    engine.set_liquify_hardness(0.90).unwrap();
    assert_eq!(engine.state().tools.liquify_hardness_pct, 90);
    assert_eq!(engine.state().tools.liquify_softness_pct, 10);
    let before = liquify_ramp(&engine);
    let mut tap = |size: bool, strength: bool, pressure: f64| {
        engine.set_liquify_pressure(size, strength).unwrap();
        let options = &engine.state().brush_options;
        assert_eq!(options.liquify_size_pressure, size);
        assert_eq!(options.liquify_strength_pressure, strength);
        dispatch_stroke(
            DEVICE_STYLUS,
            &[(80., 80., pressure, 0.), (80., 80., pressure, 16.)],
        );
        let pixels = read_frame(&engine, &[]);
        engine.undo().unwrap();
        assert!(read_frame(&engine, &[]) == before);
        pixels
    };
    let fixed = tap(false, false, 0.35);
    assert!(fixed == tap(false, false, 1.0));
    let small = tap(true, false, 0.35);
    let light = tap(false, true, 0.35);
    let far = 80 * 160 + 121;
    let near = 80 * 160 + 90;
    assert_eq!(small[far], before[far]);
    assert_ne!(fixed[far], before[far]);
    assert_ne!(light[far], before[far]);
    assert!(light[near] > small[near] && light[near] <= before[near]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn liquify_recording_remembers_mode_and_pressure_without_changing_live_controls() {
    use misa_rin_protocol::misarin::{ActionLabelColor, LiquifyMode};
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("liquify-record", 160, 160);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine
        .set_liquify_mode(LiquifyMode::TwirlClockwise)
        .unwrap();
    engine.set_liquify_params(90., 0.88, 0.29, 0.).unwrap();
    engine.set_liquify_pressure(false, true).unwrap();
    let before = liquify_ramp(&engine);
    let id = {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        guard.actions.library.allow_tool_recording = true;
        guard
            .actions
            .create_action("", "液化回放", "", ActionLabelColor::None, true)
            .unwrap()
    };
    dispatch_stroke(
        DEVICE_STYLUS,
        &[
            (79., 80., 0.35, 0.),
            (91., 80., 0.82, 16.),
            (100., 86., 0.68, 32.),
        ],
    );
    engine.stop_action_recording().unwrap();
    let expected = read_frame(&engine, &[]);
    assert!(before != expected);
    engine.undo().unwrap();
    assert!(before == read_frame(&engine, &[]));
    engine.set_liquify_mode(LiquifyMode::Pinch).unwrap();
    engine.set_liquify_pressure(true, false).unwrap();
    engine.play_action(id).unwrap();
    let replay = read_frame(&engine, &[]);
    assert!(
        replay == expected,
        "{} pixels differ in playback",
        replay.iter().zip(&expected).filter(|(a, b)| a != b).count()
    );
    assert_eq!(engine.state().tools.liquify_mode, LiquifyMode::Pinch);
    assert!(engine.state().tools.liquify_size_pressure);
    assert!(!engine.state().tools.liquify_strength_pressure);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn liquify_mirrors_twirl_direction_and_reverts_provisional_dabs() {
    use misa_rin_protocol::misarin::{LiquifyMode, SymmetryMode};
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("liquify-symmetry", 160, 160);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_simulate_pressure(false).unwrap();
    engine
        .set_liquify_mode(LiquifyMode::TwirlClockwise)
        .unwrap();
    engine.set_liquify_params(62., 1., 0.45, 0.).unwrap();
    engine.set_symmetry_axis(80., 80.).unwrap();
    engine.set_symmetry_mode(SymmetryMode::Vertical).unwrap();
    let before = liquify_ramp(&engine);
    mouse_at(POINTER_DOWN, 40., 0.);
    mouse_at(POINTER_MOVE, 42., 16.);
    let live = read_frame(&engine, &[]);
    assert_ne!(live[80 * 160 + 55], before[80 * 160 + 55]);
    for i in 1..160 {
        let a = live[80 * 160 + i];
        let b = live[80 * 160 + (160 - i)];
        assert_eq!(a & 0xff00, b & 0xff00);
        assert_eq!(((a >> 16) & 255) + ((b >> 16) & 255), 160);
    }
    mouse_at(POINTER_CANCEL, 42., 24.);
    assert!(before == read_frame(&engine, &[]));
    mouse_at(POINTER_DOWN, 40., 60.);
    mouse_at(POINTER_UP, 42., 80.);
    assert!(live == read_frame(&engine, &[]));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn liquify_tap_uses_mouse_diameter_and_live_stationary_pen_pressure() {
    use misa_rin_protocol::misarin::LiquifyMode;
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("liquify-tap", 160, 160);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_liquify_mode(LiquifyMode::Expand).unwrap();
    engine.set_liquify_params(120., 1., 0.2, 0.).unwrap();
    let before = liquify_ramp(&engine);

    engine.set_simulate_pressure(false).unwrap();
    mouse_at(POINTER_DOWN, 80., 0.);
    let full = read_frame(&engine, &before);
    assert!(full != before);
    mouse_at(POINTER_UP, 80., 10.);
    engine.undo().unwrap();

    // A virtual pen has no velocity on tap. Its initial zero must not
    // make a diameter of 120 appear to have no effect on the image.
    engine.set_simulate_pressure(true).unwrap();
    mouse_at(POINTER_DOWN, 80., 50.);
    assert!(read_frame(&engine, &before) == full);
    mouse_at(POINTER_UP, 80., 60.);
    assert!(read_frame(&engine, &[]) == full);
    engine.undo().unwrap();

    // A tablet can deliver contact before pressure, then report a peak
    // followed by an unloading phase without moving the tip at all.
    let send = |kind, pressure, time| {
        misarin_bridge_pointer_event_ext(
            kind,
            80.,
            80.,
            pressure,
            0.,
            0.,
            0.,
            DEVICE_STYLUS,
            0,
            time,
        );
    };
    send(POINTER_DOWN, 0., 100.);
    let initial = read_frame(&engine, &before);
    assert!(initial != full);
    send(POINTER_MOVE, 0.45, 105.);
    let light = read_frame(&engine, &initial);
    assert!(light != initial && light != full);
    send(POINTER_MOVE, 1., 110.);
    let peak = read_frame(&engine, &light);
    assert!(peak == full);
    for t in 111..115 {
        send(POINTER_MOVE, 0.2, t as f64);
        assert!(read_frame(&engine, &peak) == peak);
    }
    send(POINTER_UP, 0., 120.);
    assert!(read_frame(&engine, &[]) == peak);
    engine.undo().unwrap();
    assert!(read_frame(&engine, &[]) == before);
    send(POINTER_DOWN, 0.7, 130.);
    assert!(read_frame(&engine, &before) != before);
    send(POINTER_CANCEL, 0., 140.);
    assert!(read_frame(&engine, &[]) == before);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn liquify_hardness_controls_falloff_and_switching_tools_finishes_the_map() {
    use misa_rin_protocol::misarin::LiquifyMode;
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = make_engine("liquify-hardness", 160, 160);
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_simulate_pressure(false).unwrap();
    engine.set_liquify_mode(LiquifyMode::Expand).unwrap();
    engine.set_liquify_params(120., 0., 1., 0.).unwrap();
    let before = liquify_ramp(&engine);

    mouse_at(POINTER_DOWN, 80., 0.);
    mouse_at(POINTER_UP, 80., 8.);
    assert!(before == read_frame(&engine, &[]));
    assert!(
        engine
            .shared_core()
            .lock()
            .unwrap()
            .active_doc()
            .undo_stack
            .is_empty()
    );

    engine.set_liquify_strength_pct(100.).unwrap();
    engine.set_liquify_hardness(0.).unwrap();
    mouse_at(POINTER_DOWN, 80., 20.);
    mouse_at(POINTER_UP, 80., 28.);
    let soft = read_frame(&engine, &[]);
    engine.undo().unwrap();
    engine.set_liquify_hardness(1.).unwrap();
    mouse_at(POINTER_DOWN, 80., 40.);
    mouse_at(POINTER_UP, 80., 48.);
    let hard = read_frame(&engine, &[]);
    let edge = 80 * 160 + 125;
    let outside = 80 * 160 + 141;
    assert!(hard[edge] < soft[edge] && soft[edge] < before[edge]);
    assert_eq!(hard[outside], before[outside]);

    // Switching the mode preserves the map. Selecting another tool commits
    // this round of liquify even when the other tool never paints.
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_liquify_mode(LiquifyMode::Restore).unwrap();
    mouse_at(POINTER_DOWN, 80., 60.);
    mouse_at(POINTER_UP, 80., 68.);
    assert!(hard == read_frame(&engine, &[]));
    engine.undo().unwrap();
    assert!(before == read_frame(&engine, &[]));
    let _ = fs::remove_dir_all(dir);
}
