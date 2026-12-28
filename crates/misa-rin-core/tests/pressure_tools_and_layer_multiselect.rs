use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_MOUSE, DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
    native_bridge::misarin_bridge_pointer_event_ext,
};
use misa_rin_protocol::misarin::{
    BlendMode, CanvasTool, Commands, Engine, SelectionPenMode, SprayMode, StrokeSliderRange,
    TouchModifierKind,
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

    // 2. Splatter mode
    engine.clear_layer(lid.clone()).unwrap();
    engine
        .set_spray_params(100.0, StrokeSliderRange::Medium, SprayMode::Splatter)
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
    engine.set_layer_visibility(group_id.clone(), false).unwrap();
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

    // 4. Collapse/expand group hides descendants in UI summaries & folds selection to group
    engine.select_layer(id_top.clone()).unwrap();
    engine.toggle_layer_group_expanded(group_id.clone()).unwrap();
    let collapsed = engine.state();
    assert_eq!(collapsed.layers.len(), 3); // [Group, L2, BG]
    assert_eq!(collapsed.selected_layer_id, group_id);
    engine.toggle_layer_group_expanded(group_id.clone()).unwrap();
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
    assert_eq!(
        decoded_rin.layers.iter().filter(|l| l.is_group).count(),
        1
    );
    assert_eq!(
        decoded_rin
            .layers
            .iter()
            .filter(|l| l.parent_id.is_some())
            .count(),
        2
    );

    let psd_bytes =
        misa_rin_formats::psd_export::export_psd_bytes(&project_doc).expect("export psd with groups");
    let decoded_psd = misa_rin_formats::psd_export::import_psd_bytes(&psd_bytes, Some("psd"))
        .expect("reimport psd with groups");
    assert_eq!(
        decoded_psd.layers.iter().filter(|l| l.is_group).count(),
        1
    );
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
