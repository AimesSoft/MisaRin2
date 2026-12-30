//! Release micro-benchmark for Wave 2 P-A performance optimizations.
//! Run with:
//! `cargo test --release -p misa-rin-core --test perf_benchmark -- --ignored --nocapture`

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_MOUSE, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
};
use misa_rin_protocol::misarin::{
    CanvasCommands, CanvasTool, Engine, StrokeSliderRange, WorkspaceCommands,
};

fn temp_bench_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-bench-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
#[ignore]
fn bench_wave2_pa_hotpaths_1080p() {
    let dir = temp_bench_dir("hotpaths");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();

    // 1. AppState serialized wire Value byte size (normal idle state, no font dialog open)
    let adapter =
        misa_rin_protocol::misarin::Adapter(MisaRinEngine::with_user_data_dir(Some(dir.clone())));
    let state_val = bern::EngineProtocol::snapshot(&adapter);
    let state_json_bytes = serde_json::to_vec(&state_val).unwrap().len();
    drop(adapter);
    println!(
        "[BENCH] AppState JSON bytes (idle): {state_json_bytes} B ({:.1} KB), text_fonts={} text_items={}",
        state_json_bytes as f64 / 1024.0,
        engine.state().text_tool.available_fonts.len(),
        engine.state().text_tool.font_items.len(),
    );

    // Prepare 1920x1080 canvas
    engine
        .new_canvas_with_options("Bench1080p".into(), 1920, 1080, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine
        .set_primary_color_argb(0xFF22_55CCu32 as i64)
        .unwrap();

    // 2. 200px large brush: 20 pointer moves across 1920x1080
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.set_pen_size(200.0).unwrap();
    let core = engine.shared_core();
    let t_brush = {
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            200.0,
            540.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0,
        );
        let t0 = Instant::now();
        for i in 1..=20 {
            let x = 200.0 + (i as f64) * 65.0;
            let y = 540.0 + ((i as f64) * 0.5).sin() * 140.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                y,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                100.0 + i as f64 * 16.0,
            );
        }
        let elapsed = t0.elapsed();
        let _ = g.handle_pointer_event(
            POINTER_UP,
            1500.0,
            540.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            500.0,
        );
        let non_empty = g
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&p| (p >> 24) != 0)
            .count();
        println!("[BENCH] 200px brush painted pixels: {non_empty}");
        assert!(
            non_empty > 50_000,
            "200px large brush must paint real pixels"
        );
        elapsed
    };
    println!(
        "[BENCH] 200px large brush (20 moves @ 1080p): {:.2} ms total ({:.2} ms/move)",
        t_brush.as_secs_f64() * 1000.0,
        t_brush.as_secs_f64() * 1000.0 / 20.0
    );

    // 3. 120px spray Splatter: 20 ticks @ 1080p (simulating 50ms tick interval)
    engine.add_layer().unwrap();
    engine.select_tool(CanvasTool::Scatter).unwrap();
    engine
        .set_scatter_params(120.0, StrokeSliderRange::Medium)
        .unwrap();
    let t_spray = {
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            960.0,
            540.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            1000.0,
        );
        let t0 = Instant::now();
        for i in 1..=20 {
            let _ = g.handle_spray_tick(1000.0 + i as f64 * 250.0);
        }
        let elapsed = t0.elapsed();
        let _ = g.handle_pointer_event(
            POINTER_UP,
            960.0,
            540.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            6200.0,
        );
        let non_empty = g
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&p| (p >> 24) != 0)
            .count();
        println!("[BENCH] 120px spray ticks painted pixels: {non_empty}");
        assert!(non_empty > 200, "spray ticks must paint real pixels");
        elapsed
    };
    println!(
        "[BENCH] 120px spray Splatter (20 ticks @ 1080p, 250ms hitch dt): {:.2} ms total ({:.2} ms/tick)",
        t_spray.as_secs_f64() * 1000.0,
        t_spray.as_secs_f64() * 1000.0 / 20.0
    );

    let t_spray_move = {
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            400.0,
            540.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            7000.0,
        );
        let t0 = Instant::now();
        for i in 1..=20 {
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                400.0 + i as f64 * 2.0,
                540.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                7000.0 + i as f64 * 8.0,
            );
        }
        let elapsed = t0.elapsed();
        let _ = g.handle_pointer_event(
            POINTER_UP,
            440.0,
            540.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            7200.0,
        );
        let non_empty = g
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&p| (p >> 24) != 0)
            .count();
        println!("[BENCH] 120px spray moves total layer pixels: {non_empty}");
        assert!(non_empty > 200, "spray moves must paint real pixels");
        elapsed
    };
    println!(
        "[BENCH] 120px spray Splatter (20 moves @ 120Hz 2px/move): {:.2} ms total ({:.2} ms/move)",
        t_spray_move.as_secs_f64() * 1000.0,
        t_spray_move.as_secs_f64() * 1000.0 / 20.0
    );

    // 4a. Opacity adjustment (20x) + pull_dirty_bgra_premul on NON-FULLSCREEN layer (~300x300 stroke)
    engine.add_layer().unwrap();
    let partial_layer_id = engine.state().selected_layer_id.clone();
    {
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let idx = doc.layer_index(&partial_layer_id).unwrap();
        {
            let px = doc.layers[idx].pixels_mut();
            for y in 400..700 {
                for x in 800..1100 {
                    px[y * 1920 + x] = 0xFFE0_4040;
                }
            }
        }
        doc.mark_changed(true);
        doc.ensure_composite_cache_rgba();
    }
    let mut bgra_buf = vec![0u8; 1920 * 1080 * 4];
    {
        let mut g = core.lock().unwrap();
        let _ = g
            .active_doc_mut()
            .write_dirty_bgra_premul_into(Some(&mut bgra_buf), true);
    }
    let t_opacity_partial = {
        let t0 = Instant::now();
        for i in 0..20 {
            let pct = (i as f64) * 5.0;
            engine
                .set_layer_opacity_pct(partial_layer_id.clone(), pct)
                .unwrap();
            let mut g = core.lock().unwrap();
            let _ = g
                .active_doc_mut()
                .write_dirty_bgra_premul_into(Some(&mut bgra_buf), false);
        }
        t0.elapsed()
    };
    println!(
        "[BENCH] Opacity 20x + pull_dirty_bgra (300x300 layer @ 1080p): {:.2} ms total ({:.2} ms/op)",
        t_opacity_partial.as_secs_f64() * 1000.0,
        t_opacity_partial.as_secs_f64() * 1000.0 / 20.0
    );

    // 4b. Opacity adjustment (20x) + pull_dirty_bgra_premul on FULL-SCREEN layer (1920x1080 filled)
    engine.add_layer().unwrap();
    let full_layer_id = engine.state().selected_layer_id.clone();
    {
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let idx = doc.layer_index(&full_layer_id).unwrap();
        doc.layers[idx].pixels_mut().fill(0xCC33_99EE);
        doc.mark_changed(true);
        doc.ensure_composite_cache_rgba();
        let _ = doc.write_dirty_bgra_premul_into(Some(&mut bgra_buf), true);
    }
    let t_opacity_full = {
        let t0 = Instant::now();
        for i in 0..20 {
            let pct = (i as f64) * 5.0;
            engine
                .set_layer_opacity_pct(full_layer_id.clone(), pct)
                .unwrap();
            let mut g = core.lock().unwrap();
            let _ = g
                .active_doc_mut()
                .write_dirty_bgra_premul_into(Some(&mut bgra_buf), false);
        }
        t0.elapsed()
    };
    println!(
        "[BENCH] Opacity 20x + pull_dirty_bgra (1920x1080 full layer): {:.2} ms total ({:.2} ms/op)",
        t_opacity_full.as_secs_f64() * 1000.0,
        t_opacity_full.as_secs_f64() * 1000.0 / 20.0
    );

    // 5. Wave 1 W-B: Default `pencil` 3px (AA=1) — POINTER_DOWN + 60 moves + Tile Undo/Redo @ 1080p
    engine.add_layer().unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.select_brush("pencil".into()).unwrap();
    engine.set_pen_size(3.0).unwrap();
    {
        let mut g = core.lock().unwrap();
        let init_ptr = std::sync::Arc::as_ptr(&g.active_doc().selected_layer().unwrap().pixels);
        let t_down0 = Instant::now();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            160.0,
            540.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            10_000.0,
        );
        let t_down = t_down0.elapsed();
        assert_eq!(
            std::sync::Arc::strong_count(&g.active_doc().selected_layer().unwrap().pixels),
            1
        );
        assert_eq!(
            std::sync::Arc::as_ptr(&g.active_doc().selected_layer().unwrap().pixels),
            init_ptr
        );

        let t_moves0 = Instant::now();
        for i in 1..=60 {
            let x = 160.0 + (i as f64) * 26.0;
            let y = 540.0 + ((i as f64) * 0.25).sin() * 120.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                y,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                10_000.0 + (i as f64) * 8.0,
            );
        }
        let t_moves = t_moves0.elapsed();
        let _ = g.handle_pointer_event(
            POINTER_UP,
            1720.0,
            540.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            10_520.0,
        );
        assert_eq!(
            std::sync::Arc::as_ptr(&g.active_doc().selected_layer().unwrap().pixels),
            init_ptr
        );

        let t_undo0 = Instant::now();
        assert!(g.active_doc_mut().undo(50));
        let t_undo = t_undo0.elapsed();
        let t_redo0 = Instant::now();
        assert!(g.active_doc_mut().redo(50));
        let t_redo = t_redo0.elapsed();

        // Consecutive 10 strokes POINTER_DOWN zero-copy verification
        let t_10down0 = Instant::now();
        for s in 0..10 {
            let base_t = 11_000.0 + (s as f64) * 100.0;
            let _ = g.handle_pointer_event(
                POINTER_DOWN,
                200.0 + (s as f64) * 40.0,
                300.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                base_t,
            );
            let _ = g.handle_pointer_event(
                POINTER_UP,
                200.0 + (s as f64) * 40.0,
                300.0,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                base_t + 16.0,
            );
        }
        let t_10down = t_10down0.elapsed();
        assert_eq!(
            std::sync::Arc::as_ptr(&g.active_doc().selected_layer().unwrap().pixels),
            init_ptr
        );

        println!(
            "[BENCH] pencil 3px @ 1080p: POINTER_DOWN={:.3} ms, 60 moves={:.3} ms ({:.4} ms/move), TileUndo={:.3} ms, TileRedo={:.3} ms, 10x(DOWN+UP)={:.3} ms ({:.3} ms/stroke)",
            t_down.as_secs_f64() * 1000.0,
            t_moves.as_secs_f64() * 1000.0,
            t_moves.as_secs_f64() * 1000.0 / 60.0,
            t_undo.as_secs_f64() * 1000.0,
            t_redo.as_secs_f64() * 1000.0,
            t_10down.as_secs_f64() * 1000.0,
            t_10down.as_secs_f64() * 1000.0 / 10.0,
        );
    }

    // 6. Wave 1 W-B: `sumi_e` 40px (custom_mask, spacing=0.02) — 20 moves @ 1080p
    engine.add_layer().unwrap();
    engine.select_brush("sumi_e".into()).unwrap();
    engine.set_pen_size(40.0).unwrap();
    {
        let mut g = core.lock().unwrap();
        let t_down0 = Instant::now();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            200.0,
            540.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            20_000.0,
        );
        let t_down = t_down0.elapsed();
        let t_moves0 = Instant::now();
        for i in 1..=20 {
            let x = 200.0 + (i as f64) * 65.0;
            let y = 540.0 + ((i as f64) * 0.5).sin() * 140.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                y,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                20_000.0 + (i as f64) * 16.0,
            );
        }
        let t_moves = t_moves0.elapsed();
        let _ = g.handle_pointer_event(
            POINTER_UP,
            1500.0,
            540.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            20_400.0,
        );
        let non_empty = g
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&p| (p >> 24) != 0)
            .count();
        assert!(non_empty > 20_000, "sumi_e 40px must paint real pixels");
        println!(
            "[BENCH] sumi_e 40px @ 1080p: POINTER_DOWN={:.3} ms, 20 moves={:.3} ms ({:.3} ms/move), painted={non_empty}",
            t_down.as_secs_f64() * 1000.0,
            t_moves.as_secs_f64() * 1000.0,
            t_moves.as_secs_f64() * 1000.0 / 20.0,
        );
    }

    // 7. Wave 1 W-B: `pen` 30px with auto_sharp_taper — 20 moves + exit taper @ 1080p
    engine.add_layer().unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine.set_pen_size(30.0).unwrap();
    {
        let mut g = core.lock().unwrap();
        let t_down0 = Instant::now();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            200.0,
            540.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            30_000.0,
        );
        let t_down = t_down0.elapsed();
        let t_moves0 = Instant::now();
        for i in 1..=20 {
            let x = 200.0 + (i as f64) * 65.0;
            let y = 540.0 + ((i as f64) * 0.5).sin() * 140.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                y,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                30_000.0 + (i as f64) * 16.0,
            );
        }
        let t_moves = t_moves0.elapsed();
        let t_up0 = Instant::now();
        let _ = g.handle_pointer_event(
            POINTER_UP,
            1500.0,
            540.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            30_400.0,
        );
        let t_up = t_up0.elapsed();
        let non_empty = g
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&p| (p >> 24) != 0)
            .count();
        assert!(non_empty > 15_000, "pen 30px taper must paint real pixels");
        println!(
            "[BENCH] pen 30px (taper) @ 1080p: POINTER_DOWN={:.3} ms, 20 moves={:.3} ms ({:.3} ms/move), POINTER_UP(tail)={:.3} ms, painted={non_empty}",
            t_down.as_secs_f64() * 1000.0,
            t_moves.as_secs_f64() * 1000.0,
            t_moves.as_secs_f64() * 1000.0 / 20.0,
            t_up.as_secs_f64() * 1000.0,
        );
    }

    let _ = fs::remove_dir_all(&dir);
}
