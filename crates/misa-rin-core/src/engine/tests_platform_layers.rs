//! Platform services, layer tree, alpha lock, symmetry, KPP, and brush preview tests.

use std::fs;
use std::path::PathBuf;

use bern::CommandError;
use misa_rin_creative::Point2;
use misa_rin_formats::{
    export::{decode_bitmap_or_svg, encode_png_rgba},
    rin::now_micros,
};
use misa_rin_protocol::misarin::{BlendMode, DialogKind, SymmetryMode};
use serde_json::Value;

use crate::{document::LiveDocument, mem_images, native_bridge};

use super::*;
use bern::platform::{self, Services, SystemFont};
use misa_rin_protocol::misarin::{CanvasCommands, Engine, SystemCommands, WorkspaceCommands};
use std::sync::{Arc, Mutex};

/// Serialize tests in this module that exercise process-global `native_bridge` state (`ACTIVE_CORE`, revisions).
pub(super) static BRIDGE_TEST_LOCK: Mutex<()> = Mutex::new(());

pub(super) struct MockHost {
    copied_image: Mutex<Option<String>>,
    clipboard_image: Mutex<String>,
    fonts_json: Mutex<String>,
    revealed: Mutex<Option<String>>,
}

impl Services for MockHost {
    fn request(&self, op: &str, first: &str, _second: &str) -> Result<String, CommandError> {
        match op {
            "copy_image" => {
                *self.copied_image.lock().unwrap() = Some(first.to_string());
                Ok(String::new())
            }
            "has_clipboard_image" => {
                let has = !self.clipboard_image.lock().unwrap().trim().is_empty();
                Ok(if has { "1" } else { "0" }.to_string())
            }
            "read_clipboard_image" => Ok(self.clipboard_image.lock().unwrap().clone()),
            "system_fonts" => Ok(self.fonts_json.lock().unwrap().clone()),
            "reveal_path" => {
                *self.revealed.lock().unwrap() = Some(first.to_string());
                Ok(String::new())
            }
            _ => Err(CommandError::new("platform_unavailable", "unsupported")),
        }
    }
}

pub(super) struct ForwardHost(Arc<MockHost>);
impl Services for ForwardHost {
    fn request(&self, op: &str, first: &str, second: &str) -> Result<String, CommandError> {
        self.0.request(op, first, second)
    }
}

#[test]
fn bern_platform_clipboard_fonts_and_reveal_integration() {
    let dir = std::env::temp_dir().join(format!("misarin2-platform-svc-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let dummy_font = dir.join("MockComic.ttf");
    let _ = fs::write(&dummy_font, b"not-a-real-ttf");

    let host = Arc::new(MockHost {
        copied_image: Mutex::new(None),
        clipboard_image: Mutex::new(String::new()),
        fonts_json: Mutex::new(
            serde_json::to_string(&vec![SystemFont {
                family: "MockComic".to_string(),
                path: Some(dummy_font.to_string_lossy().into_owned()),
            }])
            .unwrap(),
        ),
        revealed: Mutex::new(None),
    });
    platform::install(ForwardHost(Arc::clone(&host)));

    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // 1. System fonts enumeration & local path resolution via bern::platform::system_fonts()
    //    (AppState lazily omits the 800+ font list until FontPicker opens; search_fonts always reads core cache)
    assert!(engine.state().text_tool.available_fonts.is_empty());
    assert!(
        engine
            .filter_fonts("MockComic")
            .iter()
            .any(|f| f.name == "MockComic")
    );
    engine.open_dialog(DialogKind::FontPicker).unwrap();
    assert!(
        engine
            .state()
            .text_tool
            .available_fonts
            .iter()
            .any(|f| f == "MockComic")
    );
    engine.close_dialog().unwrap();
    assert!(engine.state().text_tool.available_fonts.is_empty());
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        assert_eq!(
            guard.resolve_system_font_path("MockComic"),
            Some(dummy_font.clone())
        );
    }

    // 2. Copy selection pushes cropped PNG to bern::platform::copy_image()
    engine
        .new_canvas_with_options("剪贴板测试".into(), 16, 16, 0xFF11_2233u32 as i64)
        .unwrap();
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        let doc = g.active_doc_mut();
        let idx = doc.selected_layer_index().unwrap();
        // Paint a 4x3 red block at (2, 3) and select it.
        {
            let px = doc.layers[idx].pixels_mut();
            for y in 3..6 {
                for x in 2..6 {
                    px[y * 16 + x] = 0xFFFF_0000;
                }
            }
        }
        let mut mask = vec![0u8; 16 * 16];
        for y in 3..6 {
            for x in 2..6 {
                mask[y * 16 + x] = 255;
            }
        }
        doc.set_selection_mask_owned(Some(mask));
    }
    engine.cut_selection().unwrap();
    let copied_b64 = host
        .copied_image
        .lock()
        .unwrap()
        .clone()
        .expect("cut_selection should push PNG to bern::platform::copy_image");
    let copied_png = platform::decode_base64(&copied_b64).unwrap();
    assert!(copied_png.starts_with(b"\x89PNG"));
    let decoded = decode_bitmap_or_svg(&copied_png, None).unwrap();
    assert_eq!((decoded.width, decoded.height), (4, 3));
    // Cut cleared the selected pixels on the active layer.
    {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(layer.pixels[3 * 16 + 2], 0);
    }

    // 3. Paste reads PNG from bern::platform::read_clipboard_image() and places in-place at (2, 3)
    *host.clipboard_image.lock().unwrap() = copied_b64.clone();
    let layers_before = engine.state().layers.len();
    engine.paste_as_new_layer().unwrap();
    assert_eq!(engine.state().layers.len(), layers_before + 1);
    assert!(!engine.state().selection.has_selection);
    {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        let pasted = g.active_doc().selected_layer().unwrap();
        assert_eq!(pasted.pixels[3 * 16 + 2], 0xFFFF_0000);
        assert_eq!(pasted.pixels[0], 0);
    }

    // 3.5. New canvas from clipboard creates a 4x3 document containing the clipboard image
    let docs_before = engine.state().tabs.len();
    engine.new_canvas_from_clipboard().unwrap();
    assert_eq!(engine.state().tabs.len(), docs_before + 1);
    assert_eq!(
        (engine.state().canvas_width, engine.state().canvas_height),
        (4, 3)
    );
    {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        let active = g.active_doc().selected_layer().unwrap();
        assert_eq!(active.pixels[0], 0xFFFF_0000);
        assert_eq!(active.pixels.len(), 12);
    }

    // 3.6. refresh_clipboard_state tracks OS clipboard presence (touch HUD visibility)
    host.clipboard_image.lock().unwrap().clear();
    engine.refresh_clipboard_state().unwrap();
    assert!(!engine.state().touch_assist.has_clipboard);
    *host.clipboard_image.lock().unwrap() = copied_b64;
    engine.refresh_clipboard_state().unwrap();
    assert!(engine.state().touch_assist.has_clipboard);

    // 4. Reveal project in file manager calls bern::platform::reveal_in_file_manager()
    let rin_path = dir.join("sample.rin");
    engine
        .save_project_as(rin_path.to_string_lossy().into_owned())
        .unwrap();
    engine
        .reveal_project_in_file_manager(rin_path.to_string_lossy().into_owned())
        .unwrap();
    assert_eq!(
        host.revealed.lock().unwrap().as_deref(),
        Some(rin_path.to_string_lossy().as_ref())
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn open_dialog_nonblocking_async_preview_and_font_cache_search() {
    use std::time::{Duration, Instant};

    let dir = std::env::temp_dir().join(format!("misarin2-dialog-perf-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugins");
    engine
        .install_plugin_from_path(
            fixtures
                .join("minecraft-bedrock-3d")
                .to_string_lossy()
                .into_owned(),
        )
        .unwrap();
    engine
        .install_plugin_from_path(fixtures.join("cube-3d-text").to_string_lossy().into_owned())
        .unwrap();

    // 1. Font lists are lazily omitted from AppState when FontPicker is closed,
    //    populated when FontPicker opens, and cleared again upon close.
    assert!(engine.state().text_tool.available_fonts.is_empty());
    assert!(engine.state().text_tool.font_items.is_empty());
    engine.open_dialog(DialogKind::FontPicker).unwrap();
    assert_eq!(engine.state().active_dialog, DialogKind::FontPicker);
    let initial_fonts = engine.state().text_tool.available_fonts.clone();
    let initial_items = engine.state().text_tool.font_items.clone();
    assert_eq!(initial_fonts.len(), initial_items.len());
    engine.open_dialog(DialogKind::About).unwrap();
    assert_eq!(engine.state().active_dialog, DialogKind::About);
    assert!(engine.state().text_tool.font_items.is_empty());
    assert!(engine.state().text_tool.available_fonts.is_empty());
    engine.close_dialog().unwrap();

    // 2. Cube3dText reuses valid cached preview without regenerating
    engine.cube3d_render_preview().unwrap();
    let cached_cube_url = engine.state().cube3d.preview_url.url.clone();
    assert!(!mem_images::is_blank_placeholder(
        &engine.state().cube3d.preview_url
    ));
    engine.open_dialog(DialogKind::Cube3dText).unwrap();
    assert_eq!(engine.state().active_dialog, DialogKind::Cube3dText);
    assert_eq!(engine.state().cube3d.preview_url.url, cached_cube_url);
    engine.close_dialog().unwrap();

    // 3. Cube3dText with blank preview returns immediately and completes asynchronously
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        guard.cube3d_state.preview_url = mem_images::blank_placeholder();
    }
    let t0 = Instant::now();
    engine.open_dialog(DialogKind::Cube3dText).unwrap();
    assert_eq!(engine.state().active_dialog, DialogKind::Cube3dText);
    // Should return before the heavy 3D render finishes synchronously
    assert!(t0.elapsed() < Duration::from_secs(1));
    let deadline = Instant::now() + Duration::from_secs(5);
    while mem_images::is_blank_placeholder(&engine.state().cube3d.preview_url)
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(15));
        engine.wake();
    }
    assert!(
        !mem_images::is_blank_placeholder(&engine.state().cube3d.preview_url),
        "Cube3dText async background render should populate preview_url"
    );
    engine.close_dialog().unwrap();

    // 4. BedrockBake refreshes asynchronously when canvas revision changes
    let old_bedrock_url = engine.state().bedrock.preview_url.url.clone();
    engine
        .new_canvas_with_options("BedrockAsync".into(), 64, 64, 0xFF22_88CCu32 as i64)
        .unwrap();
    engine.open_dialog(DialogKind::BedrockBake).unwrap();
    assert_eq!(engine.state().active_dialog, DialogKind::BedrockBake);
    let deadline = Instant::now() + Duration::from_secs(5);
    while engine.state().bedrock.preview_url.url == old_bedrock_url && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(15));
        engine.wake();
    }
    assert_ne!(
        engine.state().bedrock.preview_url.url,
        old_bedrock_url,
        "BedrockBake async background render should refresh preview_url for new canvas"
    );
    engine.close_dialog().unwrap();

    // 5. Font search query returns bounded list and filters case-insensitively
    let empty_results = engine.filter_fonts("");
    assert!(empty_results.len() <= 80);
    if !engine.state().text_tool.font_family.is_empty() {
        assert!(
            empty_results
                .iter()
                .any(|f| f.name == engine.state().text_tool.font_family)
        );
    }

    if let Some(sample) = initial_fonts.first() {
        let needle = sample.chars().take(3).collect::<String>().to_lowercase();
        let filtered = engine.filter_fonts(&needle);
        assert!(!filtered.is_empty());
        assert!(filtered.len() <= 120);
        // Ubuntu's first family can be "AR PL UKai CN". The three-letter
        // prefix then ends in a space, which filter_fonts trims.
        assert!(
            filtered
                .iter()
                .all(|f| f.name.to_lowercase().contains(needle.trim()))
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn layer_summaries_top_to_bottom_and_reorder_mapping() {
    let dir = std::env::temp_dir().join(format!("misarin2-layer-order-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    let ui_names = |engine: &MisaRinEngine| -> Vec<String> {
        engine
            .state()
            .layers
            .iter()
            .map(|l| l.name.clone())
            .collect()
    };
    let doc_names = |engine: &MisaRinEngine| -> Vec<String> {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        guard
            .active_doc()
            .layers
            .iter()
            .map(|l| l.name.clone())
            .collect()
    };

    // Initial document: top layer first in UI, background at bottom.
    assert_eq!(ui_names(&engine), vec!["图层 2", "背景"]);
    assert_eq!(doc_names(&engine), vec!["背景", "图层 2"]);

    // Adding a layer inserts above current selection (top of UI list).
    engine.add_layer().unwrap();
    assert_eq!(ui_names(&engine), vec!["图层 3", "图层 2", "背景"]);
    assert_eq!(doc_names(&engine), vec!["背景", "图层 2", "图层 3"]);

    // Dragging topmost UI layer (0) to bottom (2).
    engine.reorder_layer(0, 2).unwrap();
    assert_eq!(ui_names(&engine), vec!["图层 2", "背景", "图层 3"]);
    assert_eq!(doc_names(&engine), vec!["图层 3", "背景", "图层 2"]);

    // Dragging bottommost UI layer (2) to middle (1).
    engine.reorder_layer(2, 1).unwrap();
    assert_eq!(ui_names(&engine), vec!["图层 2", "图层 3", "背景"]);
    assert_eq!(doc_names(&engine), vec!["背景", "图层 3", "图层 2"]);

    // Out-of-bounds indices are rejected.
    assert!(engine.reorder_layer(-1, 0).is_err());
    assert!(engine.reorder_layer(0, 3).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn add_layer_renders_bright_checkerboard_thumbnail_immediately() {
    let dir = std::env::temp_dir().join(format!("misarin2-add-layer-thumb-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    engine.add_layer().unwrap();

    let new_layer_summary = &engine.state().layers[0];
    assert_eq!(new_layer_summary.name, "图层 3");
    assert!(
        !mem_images::is_blank_placeholder(&new_layer_summary.thumbnail_url),
        "newly added transparent layer must render checkerboard immediately, not 1x1 blank placeholder"
    );

    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let doc = guard.active_doc();
        let new_layer = doc
            .layers
            .iter()
            .find(|l| l.id == new_layer_summary.id)
            .expect("new layer must exist");
        assert!(
            !new_layer.thumb_dirty,
            "newly added transparent layer must have thumb_dirty cleared immediately"
        );
    }

    let bytes = bern::files::read_served(&new_layer_summary.thumbnail_url.url)
        .expect("new layer thumbnail must be served immediately");
    let img = image::load_from_memory(&bytes)
        .expect("valid thumbnail PNG")
        .to_rgba8();
    assert!(
        img.width() > 1 && img.height() > 1,
        "thumbnail must be full preview dimensions, not 1x1 placeholder"
    );
    let light_px = img.get_pixel(2, 2).0;
    let dark_px = img
        .get_pixel(2 + crate::document::LAYER_THUMB_CHECKER_CELL, 2)
        .0;
    assert!(
        light_px[0] >= 240 && light_px[1] >= 240 && light_px[2] >= 240,
        "new layer light checker cell must be bright, got {light_px:?}"
    );
    assert!(
        (180..=220).contains(&dark_px[0])
            && (180..=220).contains(&dark_px[1])
            && (180..=220).contains(&dark_px[2]),
        "new layer dark checker cell must be crisp gray, got {dark_px:?}"
    );
    assert!(
        light_px[0].saturating_sub(dark_px[0]) >= 35,
        "new layer checker contrast must be >= 35"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn system_fonts_filter_hidden_private_families_and_pick_readable_default() {
    use crate::core_state::{
        discover_system_fonts, is_hidden_system_font_family, pick_default_text_font,
    };
    use misa_rin_creative::TextEngine;

    assert!(is_hidden_system_font_family(".ADT Slab Numeric"));
    assert!(is_hidden_system_font_family(".SF NS"));
    assert!(is_hidden_system_font_family("LastResort"));
    assert!(is_hidden_system_font_family("   "));
    assert!(!is_hidden_system_font_family("PingFang SC"));
    assert!(!is_hidden_system_font_family("Arial"));

    let sample = vec![
        "Academy Engraved LET".to_string(),
        "Arial".to_string(),
        "PingFang SC".to_string(),
    ];
    #[cfg(target_os = "macos")]
    assert_eq!(pick_default_text_font(&sample), "PingFang SC");

    let mut text_engine = TextEngine::new_with_system_fonts();
    let (families, _) = discover_system_fonts(&mut text_engine);
    assert!(
        families.iter().all(|f| !is_hidden_system_font_family(f)),
        "discovered font list must not contain dot-prefixed or LastResort hidden fonts"
    );
    let picked = pick_default_text_font(&families);
    assert!(
        !picked.starts_with('.'),
        "default text font must not be a hidden system font, got {picked:?}"
    );
}

pub(super) fn test_temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-{tag}-{}-{}",
        std::process::id(),
        now_micros()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

pub(super) fn test_png_with_text_chunk(xml: &str) -> Vec<u8> {
    let base_rgba = vec![
        200u8, 180, 160, 255, 120, 110, 100, 255, 80, 90, 100, 255, 240, 230, 220, 255,
    ];
    let base_png = encode_png_rgba(&base_rgba, 2, 2).expect("encode base png");
    // Insert tEXt chunk immediately before the final IEND chunk (last 12 bytes).
    assert!(base_png.len() > 20);
    let split_at = base_png.len() - 12;
    let mut out = Vec::with_capacity(base_png.len() + xml.len() + 32);
    out.extend_from_slice(&base_png[..split_at]);

    let mut payload = Vec::with_capacity(7 + xml.len());
    payload.extend_from_slice(b"preset\0");
    payload.extend_from_slice(xml.as_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(b"tEXt");
    out.extend_from_slice(&payload);

    // Standard IEEE 802.3 CRC32 over chunk type + payload
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in b"tEXt".iter().chain(payload.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
    out.extend_from_slice(&base_png[split_at..]);
    out
}

#[test]
fn alpha_lock_protects_transparent_pixels_across_all_paint_tools_and_roundtrips_rin() {
    use crate::document::BrushDrawParams;
    use misa_rin_engine::cpu_brush::{BrushDab, StampPoint};
    use misa_rin_formats::brush_library::BrushPreset;
    use misa_rin_formats::rin;

    let dir = test_temp_dir("alpha-lock");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(64, 64).unwrap();
    let layer_id = engine.state().selected_layer_id.clone();

    // Prepare half-opaque (left x < 32 = 0x80FF0000), half-transparent (right x >= 32 = 0x00000000)
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        let idx = doc.layer_index(&layer_id).unwrap();
        let px = doc.layers[idx].pixels_mut();
        px.fill(0);
        for y in 0..64usize {
            for x in 0..32usize {
                px[y * 64 + x] = 0x80FF_0000;
            }
        }
    }

    // Enable Alpha Lock via command + verify Undo/Redo
    engine.set_layer_alpha_lock(layer_id.clone(), true).unwrap();
    assert!(engine.state().active_layer_alpha_lock);
    assert!(
        engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == layer_id)
            .unwrap()
            .alpha_lock
    );
    engine.undo().unwrap();
    assert!(!engine.state().active_layer_alpha_lock);
    engine.redo().unwrap();
    assert!(engine.state().active_layer_alpha_lock);

    // Exercise Wash, BuildUp, Stamp points, Spray, Smudge, and Liquify across boundary
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();

        let mut wash_preset = BrushPreset::default();
        wash_preset.paint_mode = 0;
        let wash_params = BrushDrawParams::from_preset(&wash_preset);
        let dab = BrushDab {
            x: 32.0,
            y: 20.0,
            diameter: 24.0,
            ratio: 1.0,
            hfade: 1.0,
            vfade: 1.0,
            softness: 1.0,
            spikes: 2,
            opacity: 1.0,
            flow: 1.0,
            rot_sin: 0.0,
            rot_cos: 1.0,
            density: 1.0,
            randomness: 0.0,
            seed: 1,
        };
        assert!(doc.draw_brush_dabs(&layer_id, &[dab], 0xFF00_00FF, wash_params, false, None));

        let mut buildup_preset = BrushPreset::default();
        buildup_preset.paint_mode = 1;
        let buildup_params = BrushDrawParams::from_preset(&buildup_preset);
        let dab2 = BrushDab { y: 40.0, ..dab };
        assert!(doc.draw_brush_dabs(&layer_id, &[dab2], 0xFF00_FF00, buildup_params, false, None));

        let pt = StampPoint {
            x: 32.0,
            y: 52.0,
            radius: 8.0,
            alpha: 1.0,
            rot_sin: 0.0,
            rot_cos: 1.0,
        };
        assert!(doc.draw_brush_points(&layer_id, &[pt], 0xFFFF_FF00, buildup_params, false, None));

        assert!(doc.draw_spray_particles(
            &layer_id,
            vec![32.0, 12.0, 10.0, 1.0],
            0xFF00_FFFF,
            0.2,
            false
        ));

        assert!(doc.apply_smudge_dab(
            &layer_id,
            Point2::new(26.0, 32.0),
            Point2::new(36.0, 32.0),
            10.0,
            0.9,
            0.2
        ));

        assert!(doc.apply_liquify_dab(
            &layer_id,
            Point2::new(26.0, 28.0),
            Point2::new(36.0, 28.0),
            10.0,
            0.9,
            0.2,
            0.3
        ));

        // Strictly verify every transparent pixel on the right remained transparent (alpha == 0)
        // and every originally 0x80-alpha pixel on the left kept alpha == 0x80!
        let idx = doc.layer_index(&layer_id).unwrap();
        let px = &doc.layers[idx].pixels;
        for y in 0..64usize {
            for x in 32..64usize {
                let a = (px[y * 64 + x] >> 24) & 0xff;
                assert_eq!(
                    a,
                    0,
                    "alpha lock violated at transparent ({x},{y}): {:#010x}",
                    px[y * 64 + x]
                );
            }
            for x in 0..32usize {
                let a = (px[y * 64 + x] >> 24) & 0xff;
                assert_eq!(
                    a,
                    0x80,
                    "alpha lock altered original alpha at ({x},{y}): {:#010x}",
                    px[y * 64 + x]
                );
            }
        }
        // Confirm RGB actually changed on the opaque side under the dab!
        let painted = px[20 * 64 + 28];
        assert_ne!(
            painted & 0x00FF_FFFF,
            0x00FF_0000,
            "opaque side RGB should update under alpha lock"
        );

        // Verify .rin serialization roundtrip preserves alpha_lock
        let project = doc.to_project_document();
        let encoded = rin::encode(&project).expect("encode rin");
        let decoded = rin::decode(&encoded, None).expect("decode rin");
        let restored = LiveDocument::from_project_document(decoded);
        let r_layer = restored.layers.iter().find(|l| l.id == layer_id).unwrap();
        assert!(r_layer.alpha_lock, "alpha_lock must survive .rin roundtrip");
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn symmetry_painting_mirrors_vertical_horizontal_both_radial_and_exports_overlay_json() {
    use crate::core_state::{DEVICE_MOUSE, POINTER_DOWN, POINTER_UP};

    let dir = test_temp_dir("symmetry-painting");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(120, 120).unwrap();
    engine
        .set_primary_color_argb(0xFFFF_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(8.0).unwrap();
    engine.set_symmetry_axis(60.0, 60.0).unwrap();

    let clear_active_layer = |eng: &mut MisaRinEngine| {
        let core = eng.shared_core();
        let mut guard = core.lock().unwrap();
        let lid = guard.active_doc().selected_layer_id.clone();
        let doc = guard.active_doc_mut();
        let idx = doc.layer_index(&lid).unwrap();
        doc.layers[idx].pixels_mut().fill(0);
    };
    let pixel_alpha = |eng: &MisaRinEngine, x: usize, y: usize| -> u32 {
        let core = eng.shared_core();
        let guard = core.lock().unwrap();
        let doc = guard.active_doc();
        let idx = doc.layer_index(&doc.selected_layer_id).unwrap();
        (doc.layers[idx].pixels[y * 120 + x] >> 24) & 0xff
    };
    let tap_at = |eng: &mut MisaRinEngine, x: f64, y: f64| {
        let core = eng.shared_core();
        let mut guard = core.lock().unwrap();
        guard.handle_pointer_event_ext(
            POINTER_DOWN,
            x,
            y,
            1.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            10.0,
        );
        guard.handle_pointer_event_ext(POINTER_UP, x, y, 0.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 20.0);
    };

    // 1. Vertical symmetry: (20, 30) -> mirrors to (100, 30)
    clear_active_layer(&mut engine);
    engine.set_symmetry_mode(SymmetryMode::Vertical).unwrap();
    tap_at(&mut engine, 20.0, 30.0);
    assert!(pixel_alpha(&engine, 20, 30) > 0);
    assert!(
        pixel_alpha(&engine, 100, 30) > 0,
        "vertical symmetry must paint mirrored x=100"
    );
    assert_eq!(pixel_alpha(&engine, 20, 90), 0);

    // Verify overlay JSON
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let ov: Value = serde_json::from_str(&guard.build_overlay_json()).unwrap();
        assert_eq!(ov["symmetry"]["visible"], true);
        assert_eq!(ov["symmetry"]["mode"], "vertical");
        assert_eq!(ov["symmetry"]["axisX"], 60.0);
        assert_eq!(ov["symmetry"]["axisY"], 60.0);
        assert_eq!(ov["symmetry"]["lines"].as_array().unwrap().len(), 1);
    }

    // 2. Horizontal symmetry: (20, 30) -> mirrors to (20, 90)
    clear_active_layer(&mut engine);
    engine.set_symmetry_mode(SymmetryMode::Horizontal).unwrap();
    tap_at(&mut engine, 20.0, 30.0);
    assert!(pixel_alpha(&engine, 20, 30) > 0);
    assert!(
        pixel_alpha(&engine, 20, 90) > 0,
        "horizontal symmetry must paint mirrored y=90"
    );
    assert_eq!(pixel_alpha(&engine, 100, 30), 0);

    // 3. Both axes symmetry: (20, 30) -> (100, 30), (20, 90), (100, 90)
    clear_active_layer(&mut engine);
    engine.set_symmetry_mode(SymmetryMode::Both).unwrap();
    tap_at(&mut engine, 20.0, 30.0);
    assert!(pixel_alpha(&engine, 20, 30) > 0);
    assert!(pixel_alpha(&engine, 100, 30) > 0);
    assert!(pixel_alpha(&engine, 20, 90) > 0);
    assert!(pixel_alpha(&engine, 100, 90) > 0);

    // 4. Radial symmetry (N=4): (60 + 30, 60) = (90, 60) -> (60, 90), (30, 60), (60, 30)
    clear_active_layer(&mut engine);
    engine.set_symmetry_radial_count(4).unwrap();
    engine.set_symmetry_mode(SymmetryMode::Radial).unwrap();
    tap_at(&mut engine, 90.0, 60.0);
    assert!(pixel_alpha(&engine, 90, 60) > 0);
    assert!(
        pixel_alpha(&engine, 60, 90) > 0,
        "radial 90 deg replica missing"
    );
    assert!(
        pixel_alpha(&engine, 30, 60) > 0,
        "radial 180 deg replica missing"
    );
    assert!(
        pixel_alpha(&engine, 60, 30) > 0,
        "radial 270 deg replica missing"
    );

    // Toggle visibility hides guide lines in overlay_json
    engine.toggle_symmetry_visible().unwrap();
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let ov: Value = serde_json::from_str(&guard.build_overlay_json()).unwrap();
        assert_eq!(ov["symmetry"]["visible"], false);
        assert!(ov["symmetry"]["lines"].as_array().unwrap().is_empty());
    }

    let _ = fs::remove_dir_all(&dir);
}

pub(super) fn test_base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[test]
fn kpp_and_custom_pattern_import_populate_libraries_and_draft() {
    let dir = test_temp_dir("kpp-import");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // Built-in 6 paper patterns must already be exposed in protocol state
    assert!(engine.state().brush_patterns.len() >= 6);
    assert!(
        engine
            .state()
            .brush_patterns
            .iter()
            .all(|p| p.preview_url.url.starts_with("data:image/png;base64,"))
    );

    // Build a KPP with embedded PNG pattern, Multiply blend, MaskedBrush, Pattern & HSV jitter
    let embedded_rgba = vec![180u8; 4 * 4 * 4];
    let embedded_png = encode_png_rgba(&embedded_rgba, 4, 4).unwrap();
    let embedded_b64 = test_base64_encode(&embedded_png);
    let xml = format!(
        r#"<!DOCTYPE params>
<Preset name="KPP Studio Ink" paintopid="paintbrush">
  <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.15"><MaskGenerator diameter="30" ratio="0.7" hfade="0.8" vfade="0.8" type="circle"/></Brush>]]></param>
  <param name="CompositeOp">multiply</param>
  <param name="OpacityValue">0.9</param>
  <param name="FlowValue">0.8</param>
  <param name="MaskingBrush/Enabled">true</param>
  <param name="MaskingBrush/CompositeOp">subtract</param>
  <param name="Texture/Pattern/Enabled">true</param>
  <param name="Texture/Pattern/Scale">1.25</param>
  <param name="Texture/Pattern/Strength">0.6</param>
  <param name="Texture/Pattern/PatternName">KPP Embedded Paper</param>
  <param name="Texture/Pattern/Pattern">{embedded_b64}</param>
  <param name="PressureHue">true</param>
  <param name="CurveHue">0,0.1;1,0.9;</param>
</Preset>"#
    );
    let kpp_bytes = test_png_with_text_chunk(&xml);
    let kpp_path = dir.join("studio_ink.kpp");
    fs::write(&kpp_path, &kpp_bytes).unwrap();

    engine
        .import_brush_file(kpp_path.to_string_lossy().into_owned())
        .unwrap();

    let draft = &engine.state().brush_editor_draft;
    assert_eq!(draft.name, "KPP Studio Ink");
    assert_eq!(draft.blend_mode, BlendMode::Multiply);
    assert!(draft.masked_brush_enabled);
    assert!(draft.pattern_enabled);
    assert!(!draft.pattern_id.is_empty());
    assert_ne!(
        draft.pattern_id, "paper_fine",
        "embedded KPP pattern must be bound"
    );
    assert!(
        engine
            .state()
            .brush_patterns
            .iter()
            .any(|p| p.id == draft.pattern_id && !p.is_builtin),
        "embedded KPP pattern must appear in brush_patterns"
    );

    // Also test standalone custom pattern import command
    let pat_path = dir.join("my_grain.png");
    fs::write(&pat_path, &embedded_png).unwrap();
    engine
        .import_brush_pattern_file(pat_path.to_string_lossy().into_owned())
        .unwrap();
    assert!(engine.state().brush_editor_draft.pattern_enabled);
    assert!(
        engine
            .state()
            .brush_editor_draft
            .pattern_id
            .contains("my_grain")
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn barrel_rotation_propagates_to_stroke_sample_info_and_rotates_elliptical_dab() {
    use crate::core_state::{DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP};

    let dir = test_temp_dir("barrel-rotation");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(128, 128).unwrap();
    engine
        .set_primary_color_argb(0xFFFF_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(40.0).unwrap();

    // Configure an elongated elliptical brush whose rotation is driven by stylus barrel rotation
    engine
        .set_brush_draft_tip_optics(0.2, 1.0, 1.0, 2, 1.0, 0.0, false, 0.8, false, 0, true, 1.0)
        .unwrap();
    engine
        .set_brush_draft_dynamics_channel(
            "rotation".to_string(),
            true,
            "0,0;1,1;".to_string(),
            "barrelRotation".to_string(),
            0,
        )
        .unwrap();
    engine.save_brush_draft().unwrap();

    let render_dab_bbox = |eng: &mut MisaRinEngine, barrel_deg: f64| -> (usize, usize) {
        let core = eng.shared_core();
        let mut guard = core.lock().unwrap();
        let lid = guard.active_doc().selected_layer_id.clone();
        {
            let doc = guard.active_doc_mut();
            let idx = doc.layer_index(&lid).unwrap();
            doc.layers[idx].pixels_mut().fill(0);
        }
        guard.handle_pointer_event_ext(
            POINTER_DOWN,
            64.0,
            64.0,
            1.0,
            0.0,
            0.0,
            barrel_deg,
            DEVICE_STYLUS,
            0,
            10.0,
        );
        guard.handle_pointer_event_ext(
            POINTER_MOVE,
            64.2,
            64.0,
            1.0,
            0.0,
            0.0,
            barrel_deg,
            DEVICE_STYLUS,
            0,
            20.0,
        );
        let session_rot = guard
            .active_doc()
            .active_stroke
            .as_ref()
            .map(|s| s.last_barrel_rotation_deg)
            .unwrap_or(-999.0);
        assert!(
            (session_rot - barrel_deg).abs() < 1e-6,
            "ActiveStrokeSession must record barrel_rotation_deg={barrel_deg}, got {session_rot}"
        );
        guard.handle_pointer_event_ext(
            POINTER_UP,
            64.2,
            64.0,
            0.0,
            0.0,
            0.0,
            barrel_deg,
            DEVICE_STYLUS,
            0,
            30.0,
        );

        let doc = guard.active_doc();
        let idx = doc.layer_index(&lid).unwrap();
        let px = &doc.layers[idx].pixels;
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (128usize, 0usize, 128usize, 0usize);
        for y in 0..128usize {
            for x in 0..128usize {
                if ((px[y * 128 + x] >> 24) & 0xff) > 16 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        (max_x.saturating_sub(min_x), max_y.saturating_sub(min_y))
    };

    let (w0, h0) = render_dab_bbox(&mut engine, 0.0);
    let (w90, h90) = render_dab_bbox(&mut engine, 90.0);
    assert!(
        w0 > h0 + 8,
        "0 deg elliptical dab should be wider than tall: ({w0}, {h0})"
    );
    assert!(
        h90 > w90 + 8,
        "90 deg barrel-rotated dab should be taller than wide: ({w90}, {h90})"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn curve_editor_bridge_updates_all_11_channels_and_marks_draft_modified() {
    let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = test_temp_dir("curve-bridge");
    let engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();

    let channels = [
        "size",
        "opacity",
        "flow",
        "softness",
        "rotation",
        "ratio",
        "spacing",
        "scatter",
        "hue",
        "saturation",
        "value",
    ];
    for (i, ch) in channels.iter().enumerate() {
        let curve = format!(
            "0.000,0.000;0.500,{:.3};1.000,1.000;",
            0.2 + (i as f64) * 0.05
        );
        let rc = native_bridge::misarin_bridge_set_brush_curve(
            ch.as_ptr(),
            ch.len(),
            curve.as_ptr(),
            curve.len(),
        );
        assert_eq!(
            rc, 1,
            "misarin_bridge_set_brush_curve failed for channel {ch}"
        );
    }
    // Unknown channel must return 0
    let bad_ch = "nonexistent";
    let bad_cv = "0,0;1,1;";
    assert_eq!(
        native_bridge::misarin_bridge_set_brush_curve(
            bad_ch.as_ptr(),
            bad_ch.len(),
            bad_cv.as_ptr(),
            bad_cv.len(),
        ),
        0
    );
    // Null channel pointer must return 0
    assert_eq!(
        native_bridge::misarin_bridge_set_brush_curve(
            std::ptr::null(),
            0,
            bad_cv.as_ptr(),
            bad_cv.len(),
        ),
        0
    );
    assert_eq!(
        native_bridge::misarin_bridge_set_brush_curve(
            std::ptr::null(),
            4,
            bad_cv.as_ptr(),
            bad_cv.len(),
        ),
        0
    );

    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    let d = &guard.brush_editor_draft;
    assert_eq!(d.size_curve, "0.000,0.000;0.500,0.200;1.000,1.000;");
    assert_eq!(d.spacing_curve, "0.000,0.000;0.500,0.500;1.000,1.000;");
    assert_eq!(d.scatter_curve, "0.000,0.000;0.500,0.550;1.000,1.000;");
    assert_eq!(d.hue_curve, "0.000,0.000;0.500,0.600;1.000,1.000;");
    assert_eq!(d.saturation_curve, "0.000,0.000;0.500,0.650;1.000,1.000;");
    assert_eq!(d.value_curve, "0.000,0.000;0.500,0.700;1.000,1.000;");
    assert!(
        d.is_modified,
        "updating curve via bridge must mark draft as modified"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn brush_preview_reflects_masked_brush_pattern_blend_and_hsv_jitter() {
    use crate::brush_preview::{brush_preview_hash, render_brush_stroke_preview_rgba};
    use misa_rin_formats::brush_library::BrushPreset;
    use misa_rin_formats::rin::CanvasLayerBlendMode;

    let dir = test_temp_dir("brush-preview-ext");
    let engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let core = engine.shared_core();
    let mut guard = core.lock().unwrap();

    let base = BrushPreset::default();
    let mut fancy = BrushPreset::default();
    fancy.blend_mode = CanvasLayerBlendMode::Multiply;
    fancy.masked_brush_enabled = true;
    fancy.masked_brush_size_scale = 0.7;
    fancy.masked_brush_opacity = 0.8;
    fancy.pattern_enabled = true;
    fancy.pattern_id = Some("watercolor_cold".to_string());
    fancy.pattern_strength = 0.75;
    fancy.color_dynamics_enabled = true;
    fancy.hue_jitter = 0.6;
    fancy.saturation_jitter = 0.3;

    assert_ne!(
        brush_preview_hash(&base, 240, 48, 0xFFFF_3333),
        brush_preview_hash(&fancy, 240, 48, 0xFFFF_3333)
    );

    let pat_lib = guard.pattern_library.clone();
    let rgba = render_brush_stroke_preview_rgba(
        &fancy,
        guard.brush_library.shape_library_mut(),
        &pat_lib,
        240,
        48,
        0xFFFF_3333,
    );
    assert_eq!(rgba.len(), 240 * 48 * 4);
    let visible_pixels: Vec<[u8; 4]> = rgba
        .chunks_exact(4)
        .filter(|c| c[3] > 20)
        .map(|c| [c[0], c[1], c[2], c[3]])
        .collect();
    assert!(
        !visible_pixels.is_empty(),
        "preview must contain visible pixels"
    );
    // HSV hue jitter must produce multiple distinct RGB colors across the S-curve stroke
    let first_rgb = &visible_pixels[0][..3];
    assert!(
        visible_pixels.iter().any(|p| &p[..3] != first_rgb),
        "HSV jitter preview should show color variation across stroke"
    );

    let _ = fs::remove_dir_all(&dir);
}
