//! End-to-end integration tests for MisaRin2 Canvas Drawing Process Recording (Timelapse):
//! 1. Default auto-record on new canvas + mid-stroke distance capture + commit capture + layer HUD diffs
//! 2. Automatic undo-branch filtering (`filter_undo = true` vs `false`)
//! 3. Pure-Rust HUD rendering across Original / 16:9 (AutoSidecar zero-occlusion) / 9:16 + action HUD deduplication
//! 4. Optional `.rin` `TLAP` TLV embedding and cross-session reload in a fresh cache directory
//! 5. Real macOS native `AVAssetWriter` + `VideoToolbox` H.264 MP4 export verification

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
    misarin_bridge_pointer_event,
    timelapse::hud::{
        HudTextCache, TimelapseHudFrameState, TimelapseRenderConfig,
        compose_timelapse_output_frame, compute_output_dimensions,
    },
};
use misa_rin_creative::text_engine::TextEngine;
use misa_rin_formats::timelapse::{
    TimelapseActionCategory, TimelapseActionEvent, TimelapseLayerChangeKind, TimelapseLayerSummary,
};
use misa_rin_protocol::misarin::{
    BlendMode, CanvasCommands, CanvasTool, CreativeCommands, DialogKind, Engine, ShapeVariant,
    SystemCommands, TimelapseActionHudPosition, TimelapseAspectRatio, TimelapseDurationPreset,
    TimelapseLayerHudLayout, TimelapseLayerHudPosition, TimelapseLayerHudScope,
    TimelapseResolution, WorkspaceCommands,
};

static BRIDGE_LOCK: Mutex<()> = Mutex::new(());

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-timelapse-e2e-{}-{}-{}",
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

/// Synchronously flush queued background timelapse writes to disk and refresh
/// `engine.state().timelapse` counters without recording any new frame.
fn flush_timelapse(engine: &mut MisaRinEngine) {
    engine.open_timelapse_dialog().unwrap();
    engine.close_dialog().unwrap();
}

/// Simulate a long continuous brush stroke via the native bridge pointer path so both
/// mid-stroke distance capture and stroke-end commit capture execute cleanly.
fn draw_long_stroke(x0: f64, y0: f64, x1: f64, y1: f64, steps: usize, t0_ms: f64) {
    misarin_bridge_pointer_event(POINTER_DOWN, x0, y0, 0.8, 0.0, 0.0, DEVICE_STYLUS, 0, t0_ms);
    for i in 1..=steps {
        let f = i as f64 / steps as f64;
        let x = x0 + (x1 - x0) * f;
        let y = y0 + (y1 - y0) * f;
        // 40 ms per step => 10 steps = 400 ms, exceeding MID_STROKE_MIN_INTERVAL_MS (90 ms)
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            x,
            y,
            0.85,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            t0_ms + (i as f64) * 40.0,
        );
    }
    misarin_bridge_pointer_event(
        POINTER_UP,
        x1,
        y1,
        0.0,
        0.0,
        0.0,
        DEVICE_STYLUS,
        0,
        t0_ms + ((steps + 1) as f64) * 40.0,
    );
}

#[test]
fn timelapse_auto_record_mid_stroke_undo_filter_and_preview() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("record-undo-preview");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();

    engine
        .new_canvas_with_options("TimelapseUnit".into(), 320, 240, 0xFFFF_FFFF)
        .unwrap();

    // Auto-record is enabled by default and baseline frame #0 is already captured.
    assert!(engine.state().timelapse.recording_enabled);
    assert!(engine.state().timelapse.total_frames >= 1);
    let base_frames = engine.state().timelapse.total_frames;

    // 1. Draw a long continuous brush stroke -> triggers mid-stroke capture(s) + commit frame.
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine
        .set_primary_color_argb(0xFFCC_3344u32 as i64)
        .unwrap();
    draw_long_stroke(20.0, 20.0, 280.0, 200.0, 12, 1000.0);
    engine.wake();
    let after_stroke_a = engine.state().timelapse.total_frames;
    assert!(
        after_stroke_a >= base_frames + 2,
        "expected mid-stroke + commit frames, got base={base_frames} -> after={after_stroke_a}"
    );

    // 2. Add a new layer, set Multiply + Clipping + Opacity, and draw shape B.
    engine.add_layer().unwrap();
    let layer2_id = engine.state().selected_layer_id.clone();
    engine
        .set_layer_blend_mode(layer2_id.clone(), BlendMode::Multiply)
        .unwrap();
    engine
        .set_layer_clipping_mask(layer2_id.clone(), true)
        .unwrap();
    engine.set_layer_opacity(layer2_id.clone(), 0.65).unwrap();
    engine
        .set_primary_color_argb(0xFF22_66CCu32 as i64)
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Rectangle,
            true,
            40.0,
            40.0,
            140.0,
            120.0,
            1.0,
            false,
        )
        .unwrap();

    let before_reverted = engine.state().timelapse.total_frames;
    let filtered_before_reverted = engine.state().timelapse.filtered_frames;

    // 3. Draw an unwanted shape C and immediately Undo it.
    engine
        .set_primary_color_argb(0xFF22_CC44u32 as i64)
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Ellipse,
            true,
            160.0,
            60.0,
            260.0,
            180.0,
            1.0,
            false,
        )
        .unwrap();
    let after_c = engine.state().timelapse.total_frames;
    assert!(after_c > before_reverted);

    engine.undo().unwrap();
    let after_undo_total = engine.state().timelapse.total_frames;
    let after_undo_filtered = engine.state().timelapse.filtered_frames;
    assert!(
        after_undo_total > after_c,
        "undo should append a marked undo frame in raw stream"
    );
    assert!(
        after_undo_filtered <= filtered_before_reverted,
        "filtered frames ({after_undo_filtered}) should prune reverted branch C (was {filtered_before_reverted})"
    );

    // Toggle filter_undo off -> filtered_frames should equal total_frames
    engine.set_timelapse_filter_undo(false).unwrap();
    assert_eq!(
        engine.state().timelapse.filtered_frames,
        engine.state().timelapse.total_frames
    );
    engine.set_timelapse_filter_undo(true).unwrap();
    assert!(engine.state().timelapse.filtered_frames < engine.state().timelapse.total_frames);

    // 4. Open timelapse dialog & seek preview -> produces a live RGBA preview URL
    engine.open_timelapse_dialog().unwrap();
    assert_eq!(engine.state().active_dialog, DialogKind::Timelapse);
    assert!(
        !engine.state().timelapse.preview_url.url.is_empty(),
        "opening timelapse dialog must render initial HUD preview"
    );
    let rev1 = engine.state().timelapse.preview_revision;
    engine.timelapse_preview_seek(0.5).unwrap();
    assert!(engine.state().timelapse.preview_revision > rev1);

    // Update HUD config and confirm preview re-renders
    let rev2 = engine.state().timelapse.preview_revision;
    engine
        .set_timelapse_layer_hud(
            TimelapseLayerHudPosition::Left,
            TimelapseLayerHudLayout::AutoSidecar,
            TimelapseLayerHudScope::Full,
            0.9,
        )
        .unwrap();
    assert!(engine.state().timelapse.preview_revision > rev2);
    engine
        .set_timelapse_action_hud(TimelapseActionHudPosition::TopRight)
        .unwrap();

    // 5. Verify same-frame short-circuit, single-frame step, speed cycling, timer tick & cleanup
    engine.timelapse_preview_seek(0.0).unwrap();
    let st0 = engine.state().timelapse.clone();
    assert_eq!(st0.preview_frame_pos, 0);
    assert!(!st0.preview_can_step_prev);
    assert!(st0.preview_can_step_next);
    assert!(st0.preview_frame_label.starts_with("1 / "));
    assert_eq!(st0.preview_speed_label, "1×");
    assert_eq!(st0.layer_hud_opacity_label, "90%");

    // Tiny scrub still mapping to frame 0 must short-circuit without re-encoding
    let rev_same = st0.preview_revision;
    engine.timelapse_preview_seek(0.0001).unwrap();
    assert_eq!(
        engine.state().timelapse.preview_revision,
        rev_same,
        "scrubbing within the same frame should short-circuit without re-rendering"
    );

    // Step forward +1 and back -1
    engine.timelapse_preview_step(1).unwrap();
    assert_eq!(engine.state().timelapse.preview_frame_pos, 1);
    assert!(engine.state().timelapse.preview_can_step_prev);
    assert!(engine.state().timelapse.preview_revision > rev_same);
    engine.timelapse_preview_step(-1).unwrap();
    assert_eq!(engine.state().timelapse.preview_frame_pos, 0);

    // Cycle playback speed: 1x -> 2x -> 4x -> 0.5x -> 1x
    engine.timelapse_preview_cycle_speed().unwrap();
    assert_eq!(engine.state().timelapse.preview_speed_label, "2×");
    engine.timelapse_preview_cycle_speed().unwrap();
    assert_eq!(engine.state().timelapse.preview_speed_label, "4×");
    engine.timelapse_preview_cycle_speed().unwrap();
    assert_eq!(engine.state().timelapse.preview_speed_label, "0.5×");
    engine.timelapse_preview_cycle_speed().unwrap();
    assert_eq!(engine.state().timelapse.preview_speed_label, "1×");

    // Start playback and advance via timer tick, then close dialog to verify playback stops
    engine.timelapse_preview_toggle_play().unwrap();
    assert!(engine.state().timelapse.preview_playing);
    std::thread::sleep(std::time::Duration::from_millis(35));
    engine.timelapse_preview_tick().unwrap();
    assert!(engine.state().timelapse.preview_progress > 0.0);

    engine.close_dialog().unwrap();
    assert!(!engine.state().timelapse.preview_playing);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn timelapse_off_canvas_stroke_skips_frames_and_commits_in_canvas_ink() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("off-canvas-stroke");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("OffCanvas".into(), 320, 240, 0xFFFF_FFFF)
        .unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(12.0).unwrap();

    assert!(engine.state().timelapse.recording_enabled);
    flush_timelapse(&mut engine);
    let base_frames = engine.state().timelapse.total_frames;
    let base_bytes = engine.state().timelapse.storage_bytes;
    let (before_pixels, before_history, before_revision) = {
        let core = engine.shared_core();
        let core = core.lock().unwrap();
        let doc = core.active_doc();
        let px = doc.selected_layer().unwrap().pixels.as_slice().to_vec();
        (px, doc.history_revision, doc.revision)
    };

    // 1. A stroke entirely outside the canvas must not append timelapse frames or touch pixels.
    draw_long_stroke(400.0, 120.0, 560.0, 120.0, 16, 1000.0);
    engine.wake();
    flush_timelapse(&mut engine);
    {
        let core = engine.shared_core();
        let core = core.lock().unwrap();
        let doc = core.active_doc();
        assert!(
            doc.selected_layer().unwrap().pixels.as_slice() == before_pixels.as_slice(),
            "off-canvas stroke must not modify canvas pixels"
        );
        assert_eq!(
            doc.history_revision, before_history,
            "off-canvas-only stroke must not create an empty history entry"
        );
        assert_eq!(
            doc.revision, before_revision,
            "off-canvas-only stroke must not churn document revisions"
        );
    }
    assert_eq!(
        engine.state().timelapse.total_frames,
        base_frames,
        "off-canvas moves must not append mid-stroke or empty commit frames"
    );
    assert_eq!(
        engine.state().timelapse.storage_bytes,
        base_bytes,
        "off-canvas moves must not grow the timelapse streams"
    );

    // 2. Cross out of the canvas, travel outside, and come back in: in-canvas ink must commit.
    misarin_bridge_pointer_event(
        POINTER_DOWN,
        40.0,
        120.0,
        0.8,
        0.0,
        0.0,
        DEVICE_STYLUS,
        0,
        2000.0,
    );
    for i in 1..=24 {
        let x = 40.0
            + (360.0 - 40.0) * (i as f64 / 12.0).min(1.0)
            + if i > 12 { (i - 12) as f64 * 18.0 } else { 0.0 };
        let y = 120.0 + (i as f64) * 1.5;
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            x,
            y,
            0.85,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2000.0 + (i as f64) * 40.0,
        );
    }
    // Return well inside the canvas to prove the active stroke stayed alive while outside.
    for i in 1..=8 {
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            360.0 - i as f64 * 35.0,
            156.0,
            0.85,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2000.0 + ((24 + i) as f64) * 40.0,
        );
    }
    misarin_bridge_pointer_event(
        POINTER_UP,
        80.0,
        156.0,
        0.0,
        0.0,
        0.0,
        DEVICE_STYLUS,
        0,
        2000.0 + 34.0 * 40.0,
    );
    engine.wake();
    flush_timelapse(&mut engine);

    let (changed_pixels, return_path_pixels, after_history) = {
        let core = engine.shared_core();
        let core = core.lock().unwrap();
        let doc = core.active_doc();
        let px = doc.selected_layer().unwrap().pixels.as_slice();
        let width = doc.width as usize;
        let changed = px
            .iter()
            .zip(before_pixels.iter())
            .filter(|(a, b)| a != b)
            .count();
        let return_path_changed = (145..=168)
            .map(|y| {
                let row = y * width;
                (60..320)
                    .filter(|&x| px[row + x] != before_pixels[row + x])
                    .count()
            })
            .sum::<usize>();
        (changed, return_path_changed, doc.history_revision)
    };
    assert!(
        changed_pixels > 0,
        "in-canvas portion crossing the edge must be written into the layer"
    );
    assert!(
        return_path_pixels > 0,
        "stroke returning from outside the canvas must keep painting inside the layer"
    );
    assert!(
        after_history > before_history,
        "crossing stroke must commit an undoable history entry"
    );
    assert!(
        engine.state().timelapse.total_frames > base_frames,
        "in-canvas changes must still be recorded"
    );
    assert!(
        engine.state().timelapse.storage_bytes > base_bytes,
        "in-canvas changes must grow flushed timelapse storage"
    );

    // Undo must restore the pre-stroke pixels even though the stroke left the canvas.
    engine.undo().unwrap();
    {
        let core = engine.shared_core();
        let core = core.lock().unwrap();
        assert!(
            core.active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .as_slice()
                == before_pixels.as_slice(),
            "undo after an edge-crossing stroke must restore original pixels"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn timelapse_rin_embed_and_cross_session_resume() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir_a = temp_test_dir("rin-embed-save");
    let dir_b = temp_test_dir("rin-embed-reopen");
    let rin_path = dir_a.join("embedded_project.rin");

    // Session A: draw and save `.rin` with `embed_in_rin = true`.
    let frames_saved = {
        let mut engine_a = MisaRinEngine::with_user_data_dir(Some(dir_a.clone()));
        engine_a.bind_native_bridge();
        engine_a
            .new_canvas_with_options("EmbedTest".into(), 256, 256, 0xFFFF_FFFF)
            .unwrap();
        engine_a.set_timelapse_embed_in_rin(true).unwrap();
        engine_a
            .set_primary_color_argb(0xFF11_2233u32 as i64)
            .unwrap();
        engine_a
            .canvas_draw_shape(
                ShapeVariant::Rectangle,
                true,
                16.0,
                16.0,
                120.0,
                120.0,
                1.0,
                false,
            )
            .unwrap();
        engine_a
            .canvas_draw_shape(
                ShapeVariant::Ellipse,
                true,
                100.0,
                100.0,
                220.0,
                220.0,
                1.0,
                false,
            )
            .unwrap();
        flush_timelapse(&mut engine_a);
        let total = engine_a.state().timelapse.total_frames;
        assert!(total >= 3);
        engine_a
            .save_project_as(rin_path.to_string_lossy().into_owned())
            .unwrap();
        total
    };

    // Session B: completely clean user_data_dir (no local cache for that doc).
    // Opening the `.rin` must hydrate its timelapse cache from the embedded `TLAP` chunk!
    let mut engine_b = MisaRinEngine::with_user_data_dir(Some(dir_b.clone()));
    engine_b.bind_native_bridge();
    engine_b
        .open_file(rin_path.to_string_lossy().into_owned())
        .unwrap();

    assert!(engine_b.state().timelapse.embed_in_rin);
    assert_eq!(
        engine_b.state().timelapse.total_frames,
        frames_saved,
        "reopened .rin with TLAP chunk should restore exact frame count across clean cache"
    );

    // Continuing to draw appends seamlessly to the restored stream!
    engine_b
        .canvas_draw_shape(
            ShapeVariant::Rectangle,
            true,
            180.0,
            20.0,
            240.0,
            80.0,
            1.0,
            false,
        )
        .unwrap();
    flush_timelapse(&mut engine_b);
    assert!(engine_b.state().timelapse.total_frames > frames_saved);

    let _ = fs::remove_dir_all(&dir_a);
    let _ = fs::remove_dir_all(&dir_b);
}

#[test]
fn timelapse_hud_auto_sidecar_and_aspect_ratios_render_cleanly() {
    let mut text_engine = TextEngine::new_with_system_fonts();
    let mut text_cache = HudTextCache::default();

    // Pure white 200x200 source canvas frame
    let src_w = 200u32;
    let src_h = 200u32;
    let src_rgba = vec![255u8; (src_w * src_h * 4) as usize];

    let mut hud = TimelapseHudFrameState::default();
    hud.layers = vec![
        TimelapseLayerSummary {
            id: "l1".into(),
            name: "线稿".into(),
            visible: true,
            opacity: 1.0,
            blend_mode: "Normal".into(),
            clipping_mask: false,
            is_active: false,
            is_3d: false,
            is_text: false,
            change_kind: TimelapseLayerChangeKind::None,
        },
        TimelapseLayerSummary {
            id: "l2".into(),
            name: "阴影层".into(),
            visible: true,
            opacity: 0.6,
            blend_mode: "Multiply".into(),
            clipping_mask: true,
            is_active: true,
            is_3d: false,
            is_text: false,
            change_kind: TimelapseLayerChangeKind::BlendMode,
        },
    ];
    // Give active layer a colorful 32x32 mini thumb
    let mut thumb = vec![0u8; 32 * 32 * 4];
    for px in thumb.chunks_exact_mut(4) {
        px.copy_from_slice(&[80, 160, 240, 255]);
    }
    hud.thumbs.insert("l2".into(), (32, 32, thumb));
    hud.recent_actions = vec![
        (
            TimelapseActionEvent {
                category: TimelapseActionCategory::Tool,
                title: "画笔 · G笔".into(),
                detail: "12px".into(),
                color_argb: Some(0xFFE0_4060),
                merge_key: "tool:pen".into(),
            },
            0,
        ),
        (
            TimelapseActionEvent {
                category: TimelapseActionCategory::Layer,
                title: "混合模式 · 正片叠底".into(),
                detail: "阴影层".into(),
                color_argb: None,
                merge_key: "layer:blend:l2".into(),
            },
            1,
        ),
    ];

    for (aspect, layer_pos, layout, action_pos) in [
        (
            TimelapseAspectRatio::Landscape16x9,
            TimelapseLayerHudPosition::Right,
            TimelapseLayerHudLayout::AutoSidecar,
            TimelapseActionHudPosition::BottomLeft,
        ),
        (
            TimelapseAspectRatio::Portrait9x16,
            TimelapseLayerHudPosition::TopLeft,
            TimelapseLayerHudLayout::Overlay,
            TimelapseActionHudPosition::BottomRight,
        ),
        (
            TimelapseAspectRatio::Original,
            TimelapseLayerHudPosition::Left,
            TimelapseLayerHudLayout::AutoSidecar,
            TimelapseActionHudPosition::TopRight,
        ),
    ] {
        let cfg = TimelapseRenderConfig {
            export_resolution: TimelapseResolution::P720,
            aspect_ratio: aspect.clone(),
            layer_hud_position: layer_pos,
            layer_hud_layout: layout,
            layer_hud_scope: TimelapseLayerHudScope::Focused,
            layer_hud_opacity: 0.86,
            action_hud_position: action_pos,
            locale: "zh-Hans".to_string(),
        };
        let (ow, oh) = compute_output_dimensions(
            src_w,
            src_h,
            cfg.export_resolution.clone(),
            aspect,
            Some(640),
        );
        assert_eq!(ow % 2, 0);
        assert_eq!(oh % 2, 0);
        let out = compose_timelapse_output_frame(
            &src_rgba,
            src_w,
            src_h,
            ow,
            oh,
            &cfg,
            &hud,
            &mut text_engine,
            &mut text_cache,
        );
        assert_eq!(out.len(), (ow * oh * 4) as usize);
        // Verify non-uniform pixels (both white canvas and dark HUD chrome exist)
        let has_bright = out
            .chunks_exact(4)
            .any(|p| p[0] > 240 && p[1] > 240 && p[2] > 240);
        let has_dark_hud = out
            .chunks_exact(4)
            .any(|p| p[0] < 45 && p[1] < 45 && p[2] < 45);
        assert!(
            has_bright && has_dark_hud,
            "output frame should contain both canvas and HUD"
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn timelapse_real_macos_videotoolbox_mp4_export() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("macos-mp4-export");
    let mp4_path = dir.join("e2e_output.mp4");

    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("MacVideoExport".into(), 320, 240, 0xFFFF_FFFF)
        .unwrap();

    // Create several distinct visual steps + layer changes
    engine
        .set_primary_color_argb(0xFFE6_3946u32 as i64)
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Rectangle,
            true,
            20.0,
            20.0,
            120.0,
            100.0,
            1.0,
            false,
        )
        .unwrap();
    engine.add_layer().unwrap();
    let l2 = engine.state().selected_layer_id.clone();
    engine
        .set_layer_blend_mode(l2.clone(), BlendMode::Multiply)
        .unwrap();
    engine.set_layer_clipping_mask(l2, true).unwrap();
    engine
        .set_primary_color_argb(0xFF45_7B9Du32 as i64)
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Ellipse,
            true,
            90.0,
            60.0,
            240.0,
            200.0,
            1.0,
            false,
        )
        .unwrap();
    engine
        .set_primary_color_argb(0xFF1D_3557u32 as i64)
        .unwrap();
    draw_long_stroke(40.0, 180.0, 290.0, 40.0, 8, 5000.0);
    engine.wake();

    // Configure 720p + 16:9 + Right Sidecar Layer HUD + BottomLeft Action HUD + Full duration
    engine
        .set_timelapse_duration(TimelapseDurationPreset::Full)
        .unwrap();
    engine
        .set_timelapse_export_resolution(TimelapseResolution::P720)
        .unwrap();
    engine
        .set_timelapse_aspect_ratio(TimelapseAspectRatio::Landscape16x9)
        .unwrap();
    engine
        .set_timelapse_layer_hud(
            TimelapseLayerHudPosition::Right,
            TimelapseLayerHudLayout::AutoSidecar,
            TimelapseLayerHudScope::Focused,
            0.86,
        )
        .unwrap();
    engine
        .set_timelapse_action_hud(TimelapseActionHudPosition::BottomLeft)
        .unwrap();

    engine
        .export_timelapse_video(mp4_path.to_string_lossy().into_owned())
        .expect("macOS AVAssetWriter + VideoToolbox H.264 MP4 export should start");
    wait_for_timelapse_export(&mut engine);

    let bytes = fs::read(&mp4_path).expect("exported mp4 must exist on disk");
    assert!(
        bytes.len() > 2048,
        "exported mp4 should be a non-empty valid container, got {} bytes",
        bytes.len()
    );
    assert_eq!(
        &bytes[4..8],
        b"ftyp",
        "exported mp4 must start with ISO-BMFF ftyp box"
    );
    assert!(
        bytes.windows(4).any(|w| w == b"moov"),
        "exported mp4 must contain finalized moov atom"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(target_os = "macos")]
#[test]
fn timelapse_export_overwrites_existing_placeholder_in_place_without_leaving_staging_tmp() {
    use std::os::unix::fs::MetadataExt;

    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("placeholder-overwrite");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();

    engine
        .set_primary_color_argb(0xFF45_7B9Du32 as i64)
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Ellipse,
            true,
            40.0,
            40.0,
            200.0,
            180.0,
            1.0,
            false,
        )
        .unwrap();
    engine.wake();

    // 模拟 iPadOS UIDocumentPickerViewController 在目标位置预先创建的 0 字节占位文件
    let mp4_path = dir.join("exported_placeholder.mp4");
    fs::write(&mp4_path, b"").expect("create 0-byte placeholder");
    let original_ino = fs::metadata(&mp4_path).unwrap().ino();

    engine
        .export_timelapse_video(mp4_path.to_string_lossy().into_owned())
        .expect("staged VideoToolbox export + in-place overwrite should start");
    wait_for_timelapse_export(&mut engine);

    let meta_after = fs::metadata(&mp4_path).expect("exported mp4 must still exist");
    assert_eq!(
        meta_after.ino(),
        original_ino,
        "in-place overwrite must keep the existing placeholder inode (never unlink external FileProvider placeholder)"
    );

    let bytes = fs::read(&mp4_path).expect("read exported mp4");
    assert!(
        bytes.len() > 2048,
        "expected valid mp4, got {} bytes",
        bytes.len()
    );
    assert_eq!(&bytes[4..8], b"ftyp");
    assert!(bytes.windows(4).any(|w| w == b"moov"));

    let tl_dir = dir.join("timelapse");
    if tl_dir.exists() {
        let leftover: Vec<_> = fs::read_dir(&tl_dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("export_tmp_"))
            .collect();
        assert!(
            leftover.is_empty(),
            "staging temp mp4 files must be cleaned up after export: {:?}",
            leftover
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(target_os = "macos")]
#[test]
#[ignore]
fn generate_demo_timelapse_mp4() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let out_path = std::env::var("MISARIN_DEMO_MP4_OUT")
        .unwrap_or_else(|_| "/tmp/misarin2_timelapse_demo.mp4".to_string());
    let dir = temp_test_dir("demo-export");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();

    // Helper: draw a smooth polyline/curve stroke with realistic pointer timing so mid-stroke frames capture smoothly
    let mut t_ms = 1000.0_f64;
    let mut draw_curve = |pts: &[(f64, f64)], base_pressure: f64| {
        if pts.len() < 2 {
            return;
        }
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            pts[0].0,
            pts[0].1,
            base_pressure * 0.65,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            t_ms,
        );
        for (idx, &(x, y)) in pts.iter().enumerate().skip(1) {
            t_ms += 36.0;
            let p = if idx + 1 == pts.len() {
                base_pressure * 0.5
            } else {
                base_pressure
            };
            misarin_bridge_pointer_event(POINTER_MOVE, x, y, p, 0.0, 0.0, DEVICE_STYLUS, 0, t_ms);
        }
        t_ms += 36.0;
        let last = *pts.last().unwrap();
        misarin_bridge_pointer_event(
            POINTER_UP,
            last.0,
            last.1,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            t_ms,
        );
        t_ms += 120.0;
    };

    // Create 1280x720 (16:9) canvas — showcases 100% full-bleed canvas with sleek Overlay layer HUD
    engine
        .new_canvas_with_options("暮色山丘".into(), 1280, 720, 0xFF1A_1E36)
        .unwrap();

    // Layer 1: 天空底色
    let sky_id = engine.state().selected_layer_id.clone();
    engine
        .rename_layer(sky_id.clone(), "天空底色".into())
        .unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    // Paint warm twilight horizon bands
    let sky_bands = [
        (0xFF1F_2547u32, 0.0, 180.0),
        (0xFF3A_3262u32, 175.0, 320.0),
        (0xFF7B_426Eu32, 315.0, 440.0),
        (0xFFD9_6B62u32, 435.0, 540.0),
        (0xFFF6_AE72u32, 535.0, 720.0),
    ];
    for (col, y0, y1) in sky_bands {
        engine.set_primary_color_argb(col as i64).unwrap();
        engine
            .canvas_draw_shape(
                ShapeVariant::Rectangle,
                true,
                0.0,
                y0,
                1280.0,
                y1,
                1.0,
                false,
            )
            .unwrap();
    }

    // Layer 2: 落日与星光
    engine.add_layer().unwrap();
    let sun_id = engine.state().selected_layer_id.clone();
    engine
        .rename_layer(sun_id.clone(), "落日与云".into())
        .unwrap();
    engine
        .set_primary_color_argb(0xFFFF_E4A8u32 as i64)
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Ellipse,
            true,
            520.0,
            260.0,
            760.0,
            500.0,
            1.0,
            false,
        )
        .unwrap();
    engine
        .set_primary_color_argb(0xFFFF_F6DCu32 as i64)
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Ellipse,
            true,
            556.0,
            296.0,
            724.0,
            464.0,
            1.0,
            false,
        )
        .unwrap();

    // Soft sweeping cloud strokes
    engine.set_pen_size(26.0).unwrap();
    engine
        .set_primary_color_argb(0xFFF9_B68Bu32 as i64)
        .unwrap();
    let cloud1: Vec<(f64, f64)> = (0..=16)
        .map(|i| {
            let u = i as f64 / 16.0;
            (
                140.0 + u * 400.0,
                280.0 + (u * std::f64::consts::PI * 2.0).sin() * 14.0,
            )
        })
        .collect();
    draw_curve(&cloud1, 0.85);
    engine.wake();

    let cloud2: Vec<(f64, f64)> = (0..=16)
        .map(|i| {
            let u = i as f64 / 16.0;
            (
                720.0 + u * 380.0,
                225.0 + (u * std::f64::consts::PI * 2.0).cos() * 12.0,
            )
        })
        .collect();
    draw_curve(&cloud2, 0.80);
    engine.wake();

    // Layer 3: 远山剪影
    engine.add_layer().unwrap();
    let hill_id = engine.state().selected_layer_id.clone();
    engine
        .rename_layer(hill_id.clone(), "远山与草坡".into())
        .unwrap();
    engine
        .set_primary_color_argb(0xFF4A_3559u32 as i64)
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Triangle,
            true,
            -80.0,
            380.0,
            680.0,
            720.0,
            1.0,
            false,
        )
        .unwrap();
    engine
        .set_primary_color_argb(0xFF39_284Cu32 as i64)
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Triangle,
            true,
            540.0,
            350.0,
            1360.0,
            720.0,
            1.0,
            false,
        )
        .unwrap();
    engine
        .set_primary_color_argb(0xFF21_1A34u32 as i64)
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Ellipse,
            true,
            -160.0,
            520.0,
            1440.0,
            940.0,
            1.0,
            false,
        )
        .unwrap();

    // Layer 4: 阴影层 (Multiply + Clipping Mask + 65% Opacity)
    engine.add_layer().unwrap();
    let shade_id = engine.state().selected_layer_id.clone();
    engine
        .rename_layer(shade_id.clone(), "阴影层".into())
        .unwrap();
    engine
        .set_layer_blend_mode(shade_id.clone(), BlendMode::Multiply)
        .unwrap();
    engine
        .set_layer_clipping_mask(shade_id.clone(), true)
        .unwrap();
    engine.set_layer_opacity(shade_id.clone(), 0.65).unwrap();
    engine.set_pen_size(48.0).unwrap();
    engine
        .set_primary_color_argb(0xFF2E_1F52u32 as i64)
        .unwrap();
    let shade_stroke: Vec<(f64, f64)> = (0..=18)
        .map(|i| {
            let u = i as f64 / 18.0;
            (
                100.0 + u * 1080.0,
                610.0 + (u * std::f64::consts::PI).sin() * 26.0,
            )
        })
        .collect();
    draw_curve(&shade_stroke, 0.9);
    engine.wake();

    // Layer 5: 主体线稿 (draw a cute cat silhouette sitting on the hill)
    engine.add_layer().unwrap();
    let line_id = engine.state().selected_layer_id.clone();
    engine
        .rename_layer(line_id.clone(), "角色线稿".into())
        .unwrap();
    engine
        .set_primary_color_argb(0xFF14_1022u32 as i64)
        .unwrap();
    // Cat body + head + ears
    engine
        .canvas_draw_shape(
            ShapeVariant::Ellipse,
            true,
            575.0,
            455.0,
            705.0,
            600.0,
            1.0,
            false,
        )
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Ellipse,
            true,
            590.0,
            380.0,
            690.0,
            476.0,
            1.0,
            false,
        )
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Triangle,
            true,
            594.0,
            344.0,
            632.0,
            408.0,
            1.0,
            false,
        )
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Triangle,
            true,
            648.0,
            344.0,
            686.0,
            408.0,
            1.0,
            false,
        )
        .unwrap();

    // Sweeping curved cat tail
    engine.set_pen_size(18.0).unwrap();
    let tail: Vec<(f64, f64)> = (0..=18)
        .map(|i| {
            let u = i as f64 / 18.0;
            let x = 688.0 + u * 110.0 + (u * std::f64::consts::PI).sin() * 24.0;
            let y = 570.0 - u * 85.0 - (u * std::f64::consts::PI * 1.5).sin() * 18.0;
            (x, y)
        })
        .collect();
    draw_curve(&tail, 0.9);
    engine.wake();

    // Intentional mistake + Undo (demonstrating automatic undo filtering!)
    engine
        .set_primary_color_argb(0xFF00_FF44u32 as i64)
        .unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Rectangle,
            true,
            180.0,
            80.0,
            320.0,
            200.0,
            1.0,
            false,
        )
        .unwrap();
    engine.undo().unwrap();

    // Layer 6: 轮廓高光 (Screen + 85% opacity)
    engine.add_layer().unwrap();
    let glow_id = engine.state().selected_layer_id.clone();
    engine
        .rename_layer(glow_id.clone(), "轮廓高光".into())
        .unwrap();
    engine
        .set_layer_blend_mode(glow_id.clone(), BlendMode::Screen)
        .unwrap();
    engine.set_layer_opacity(glow_id.clone(), 0.85).unwrap();
    engine.set_pen_size(7.0).unwrap();
    engine
        .set_primary_color_argb(0xFFFF_EAB3u32 as i64)
        .unwrap();

    // Rim light around cat head & back
    let rim_head: Vec<(f64, f64)> = (0..=14)
        .map(|i| {
            let a = -std::f64::consts::PI * 0.85 + (i as f64 / 14.0) * std::f64::consts::PI * 0.7;
            (640.0 + a.cos() * 51.0, 428.0 + a.sin() * 48.0)
        })
        .collect();
    draw_curve(&rim_head, 0.85);
    engine.wake();

    // Twinkling stars
    engine.set_pen_size(9.0).unwrap();
    engine
        .set_primary_color_argb(0xFFFF_F9E2u32 as i64)
        .unwrap();
    for &(sx, sy) in &[
        (180.0, 95.0),
        (340.0, 145.0),
        (890.0, 90.0),
        (1060.0, 155.0),
        (780.0, 130.0),
        (460.0, 75.0),
    ] {
        engine
            .canvas_draw_shape(
                ShapeVariant::Ellipse,
                true,
                sx - 5.0,
                sy - 5.0,
                sx + 5.0,
                sy + 5.0,
                1.0,
                false,
            )
            .unwrap();
    }

    // Export 1080p 16:9 MP4 using the new default sleek Overlay Layer HUD + BottomLeft Action HUD
    engine
        .set_timelapse_duration(TimelapseDurationPreset::Full)
        .unwrap();
    engine
        .set_timelapse_export_resolution(TimelapseResolution::P1080)
        .unwrap();
    engine
        .set_timelapse_aspect_ratio(TimelapseAspectRatio::Landscape16x9)
        .unwrap();
    engine.set_timelapse_filter_undo(true).unwrap();
    engine
        .set_timelapse_layer_hud(
            TimelapseLayerHudPosition::TopRight,
            TimelapseLayerHudLayout::Overlay,
            TimelapseLayerHudScope::Focused,
            0.78,
        )
        .unwrap();
    engine
        .set_timelapse_action_hud(TimelapseActionHudPosition::BottomLeft)
        .unwrap();

    flush_timelapse(&mut engine);
    let st = engine.state().timelapse.clone();
    println!(
        "DEMO_STATS total_frames={} filtered_frames={} cache_bytes={}",
        st.total_frames, st.filtered_frames, st.storage_bytes
    );

    engine
        .export_timelapse_video(out_path.clone())
        .expect("demo MP4 export failed");
    wait_for_timelapse_export(&mut engine);

    let meta = fs::metadata(&out_path).expect("demo MP4 missing");
    println!("DEMO_MP4 path={} bytes={}", out_path, meta.len());

    let _ = fs::remove_dir_all(&dir);
}

fn wait_for_timelapse_export(engine: &mut MisaRinEngine) {
    assert!(
        engine.state().timelapse.exporting,
        "export_timelapse_video should enter async exporting state immediately"
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while engine.state().timelapse.exporting {
        assert!(
            std::time::Instant::now() < deadline,
            "async timelapse export timed out"
        );
        engine.wake();
        let tl = &engine.state().timelapse;
        assert!(
            tl.export_rail_width >= 0.0 && tl.export_rail_width <= 960.0,
            "export_rail_width out of bounds: {}",
            tl.export_rail_width
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let tl = &engine.state().timelapse;
    assert!(
        tl.last_error.is_empty(),
        "async timelapse export failed: {}",
        tl.last_error
    );
}

#[test]
fn timelapse_hud_uses_system_ui_font_and_avoids_corner_overlap() {
    use misa_rin_creative::text_engine::TextEngine;

    let mut engine = TextEngine::new_with_system_fonts();
    for locale in ["zh-Hans", "zh-Hant", "en", "ja", "ko"] {
        let fam = engine.system_ui_font_family(locale);
        assert!(
            !fam.is_empty(),
            "expected a resolved system UI font family for locale {locale}"
        );
    }

    let src_w = 640u32;
    let src_h = 360u32;
    let mut src_rgba = vec![230u8; (src_w * src_h * 4) as usize];
    for px in src_rgba.chunks_exact_mut(4) {
        px[3] = 255;
    }
    let mut hud = TimelapseHudFrameState::default();
    hud.layers = vec![
        TimelapseLayerSummary {
            id: "bg".into(),
            name: "背景".into(),
            visible: true,
            opacity: 1.0,
            blend_mode: "Normal".into(),
            clipping_mask: false,
            is_active: false,
            is_3d: false,
            is_text: false,
            change_kind: TimelapseLayerChangeKind::None,
        },
        TimelapseLayerSummary {
            id: "l1".into(),
            name: "一个特别长的图层名称用于测试字符级省略号截断".into(),
            visible: true,
            opacity: 0.65,
            blend_mode: "Multiply".into(),
            clipping_mask: true,
            is_active: true,
            is_3d: false,
            is_text: false,
            change_kind: TimelapseLayerChangeKind::BlendMode,
        },
    ];
    hud.recent_actions = vec![(
        TimelapseActionEvent {
            category: TimelapseActionCategory::Tool,
            title: "赛璐璐画笔".into(),
            detail: "12 px".into(),
            color_argb: Some(0xFFE0_4060),
            merge_key: "tool:pen".into(),
        },
        0,
    )];

    let mut cache = HudTextCache::default();
    for locale in ["zh-Hans", "en", "ja"] {
        let cfg = TimelapseRenderConfig {
            export_resolution: TimelapseResolution::P720,
            aspect_ratio: TimelapseAspectRatio::Landscape16x9,
            // 故意让两个 HUD 同处左下角，验证自动区域避让
            layer_hud_position: TimelapseLayerHudPosition::BottomLeft,
            layer_hud_layout: TimelapseLayerHudLayout::Overlay,
            layer_hud_scope: TimelapseLayerHudScope::Focused,
            layer_hud_opacity: 0.86,
            action_hud_position: TimelapseActionHudPosition::BottomLeft,
            locale: locale.to_string(),
        };
        let out = compose_timelapse_output_frame(
            &src_rgba,
            src_w,
            src_h,
            640,
            360,
            &cfg,
            &hud,
            &mut engine,
            &mut cache,
        );
        assert_eq!(out.len(), (640 * 360 * 4) as usize);
        assert!(
            out.chunks_exact(4)
                .any(|p| p[0] < 100 && p[1] < 100 && p[2] < 100),
            "expected dark HUD surface pixels over bright canvas"
        );
        // 验证左下角操作提示胶囊已自动向右避让出图层 HUD 宽度（x > 130 底部行出现胶囊暗像素）
        let mut shifted_action_px = 0usize;
        for y in 332..350 {
            for x in 135..260 {
                let off = (y * 640 + x) * 4;
                if out[off] < 100 && out[off + 1] < 100 && out[off + 2] < 100 {
                    shifted_action_px += 1;
                }
            }
        }
        assert!(
            shifted_action_px > 40,
            "action HUD should shift right of BottomLeft layer HUD instead of overlapping"
        );
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[test]
fn timelapse_hud_renders_visible_text_pixels_with_ios_hvgl_pingfang() {
    use misa_rin_creative::text_engine::TextEngine;

    let find_hvgl = || -> Option<std::path::PathBuf> {
        let volumes = std::path::Path::new("/Library/Developer/CoreSimulator/Volumes");
        for entry in std::fs::read_dir(volumes).ok()?.flatten() {
            let profiles = entry
                .path()
                .join("Library/Developer/CoreSimulator/Profiles/Runtimes");
            let Ok(runtimes) = std::fs::read_dir(profiles) else {
                continue;
            };
            for rt in runtimes.flatten() {
                let candidate = rt.path().join(
                    "Contents/Resources/RuntimeRoot/System/Library/PrivateFrameworks/FontServices.framework/CorePrivate/PingFangUI.ttc",
                );
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    };

    let Some(pf_path) = find_hvgl() else {
        return;
    };

    let mut engine = TextEngine::new_empty();
    engine.add_font_files([pf_path]);
    assert_eq!(engine.system_ui_font_family("zh-Hans"), "PingFang SC");

    // 纯黑 720p 画布，分别用含 iOS hvgl PingFangUI.ttc 的引擎与无字体空引擎合成，
    // 精确量化图层 HUD 与角落操作胶囊中真实绘制出的可见文字像素。
    let out_w = 1280u32;
    let out_h = 720u32;
    let mut src_rgba = vec![0u8; (out_w * out_h * 4) as usize];
    for px in src_rgba.chunks_exact_mut(4) {
        px[3] = 255;
    }

    let mut hud = TimelapseHudFrameState::default();
    hud.layers = vec![
        TimelapseLayerSummary {
            id: "l1".into(),
            name: "线稿图层 01".into(),
            visible: true,
            opacity: 0.75,
            blend_mode: "Multiply".into(),
            clipping_mask: false,
            is_active: true,
            is_3d: false,
            is_text: false,
            change_kind: TimelapseLayerChangeKind::None,
        },
        TimelapseLayerSummary {
            id: "l2".into(),
            name: "上色背景层".into(),
            visible: true,
            opacity: 1.0,
            blend_mode: "Normal".into(),
            clipping_mask: false,
            is_active: false,
            is_3d: false,
            is_text: false,
            change_kind: TimelapseLayerChangeKind::None,
        },
    ];
    hud.recent_actions = vec![(
        TimelapseActionEvent {
            category: TimelapseActionCategory::Tool,
            title: "圆珠笔".into(),
            detail: "18 px".into(),
            color_argb: Some(0xFF40_80FF),
            merge_key: "tool:pen".into(),
        },
        0,
    )];

    let cfg = TimelapseRenderConfig {
        export_resolution: TimelapseResolution::P720,
        aspect_ratio: TimelapseAspectRatio::Landscape16x9,
        layer_hud_position: TimelapseLayerHudPosition::Right,
        layer_hud_layout: TimelapseLayerHudLayout::Overlay,
        layer_hud_scope: TimelapseLayerHudScope::Focused,
        layer_hud_opacity: 0.9,
        action_hud_position: TimelapseActionHudPosition::BottomLeft,
        locale: "zh-Hans".to_string(),
    };

    let mut cache = HudTextCache::default();
    let out = compose_timelapse_output_frame(
        &src_rgba,
        out_w,
        out_h,
        out_w,
        out_h,
        &cfg,
        &hud,
        &mut engine,
        &mut cache,
    );

    let mut empty_engine = TextEngine::new_empty();
    let mut empty_cache = HudTextCache::default();
    let baseline = compose_timelapse_output_frame(
        &src_rgba,
        out_w,
        out_h,
        out_w,
        out_h,
        &cfg,
        &hud,
        &mut empty_engine,
        &mut empty_cache,
    );

    // 统计与无字体基线相比新增的明亮文字像素（分别检查右半画面图层 HUD 与左下半画面操作胶囊）
    let count_text_diff_in_rect = |x0: u32, y0: u32, x1: u32, y1: u32| -> usize {
        let mut n = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let off = ((y * out_w + x) * 4) as usize;
                let dr = out[off].saturating_sub(baseline[off]);
                let dg = out[off + 1].saturating_sub(baseline[off + 1]);
                let db = out[off + 2].saturating_sub(baseline[off + 2]);
                if dr >= 80 && dg >= 80 && db >= 80 {
                    n += 1;
                }
            }
        }
        n
    };

    let layer_text_px = count_text_diff_in_rect(out_w / 2, 0, out_w, out_h);
    let action_text_px = count_text_diff_in_rect(0, out_h / 2, out_w / 2, out_h);

    assert!(
        layer_text_px > 400,
        "expected substantial visible layer HUD text pixels with iOS hvgl PingFangUI.ttc, got {layer_text_px}"
    );
    assert!(
        action_text_px > 200,
        "expected substantial visible action pill text pixels with iOS hvgl PingFangUI.ttc, got {action_text_px}"
    );
}
