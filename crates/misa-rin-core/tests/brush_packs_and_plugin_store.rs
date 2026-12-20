//! End-to-end integration tests for:
//! 1. Plugin store brush pack upload (`.mrb` / `.kpp` / `.bundle`) -> `plugins.json` update ->
//!    SHA-256 verification -> install -> multi-brush rendering.
//! 2. Multi-brush plugin pack complete lifecycle: install -> enable/disable -> restart -> uninstall.
//! 3. `Airbrush_eraser` erasure under both mouse simulated pressure (legacy profile, drag + click)
//!    and stylus hardware pressure, plus `Airbrush_linear` & special blend-mode visibility/previews.
//! 4. Optional full external brush pack corpus verification via `MISARIN_EXTERNAL_BRUSH_PACKS_DIR`.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use misa_rin_core::brush_preview::render_brush_stroke_preview_rgba;
use misa_rin_core::core_state::{
    CoreState, DEVICE_MOUSE, DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP,
};
use misa_rin_core::document::LiveDocument;
use misa_rin_core::engine::MisaRinEngine;
use misa_rin_core::plugin_manager::default_plugin_modal_state;
use misa_rin_core::plugin_store::{StoreIndex, sha256_hex, validate_package_bytes};
use misa_rin_formats::PresetExternalResources;
use misa_rin_formats::preferences::StrokePressureProfile as PrefPressureProfile;
use misa_rin_protocol::misarin::{CanvasTool, Commands as _, Engine as _};

fn unique_temp_dir(prefix: &str) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("misarin2_{prefix}_{}_{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Build a 160×160 test canvas: left half transparent (`x < 80`), right half vibrant multi-color gradient (`x >= 80`).
fn make_half_transparent_half_gradient_doc() -> LiveDocument {
    let mut doc = LiveDocument::new("brush_pack_test", 160, 160, 0xFFFF_FFFF);
    let w = doc.width as usize;
    let h = doc.height as usize;
    if let Some(idx) = doc.selected_layer_index() {
        let layer = &mut doc.layers[idx];
        let pixels = layer.pixels_mut();
        for y in 0..h {
            for x in 0..w {
                if x < w / 2 {
                    pixels[y * w + x] = 0x0000_0000;
                } else {
                    let gx = ((x - w / 2) * 255 / (w / 2).max(1)) as u32;
                    let gy = (y * 255 / h.max(1)) as u32;
                    let r = 220u32.saturating_sub(gx / 2);
                    let g = 60u32.saturating_add(gy * 2 / 3).min(235);
                    let b = 70u32.saturating_add(gx * 2 / 3).min(240);
                    pixels[y * w + x] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
                }
            }
        }
        layer.thumb_dirty = true;
    }
    doc
}

/// Reset active layer pixels in-place to left-transparent / right-color-gradient.
fn reset_active_layer_half_gradient(core: &mut CoreState) -> Vec<u32> {
    let doc = core.active_doc_mut();
    doc.active_stroke = None;
    doc.tile_undo_recorder = None;
    let w = doc.width as usize;
    let h = doc.height as usize;
    let idx = doc.selected_layer_index().expect("selected layer");
    let layer = &mut doc.layers[idx];
    let pixels = layer.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            if x < w / 2 {
                pixels[y * w + x] = 0x0000_0000;
            } else {
                let gx = ((x - w / 2) * 255 / (w / 2).max(1)) as u32;
                let gy = (y * 255 / h.max(1)) as u32;
                let r = 220u32.saturating_sub(gx / 2);
                let g = 60u32.saturating_add(gy * 2 / 3).min(235);
                let b = 70u32.saturating_add(gx * 2 / 3).min(240);
                pixels[y * w + x] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            }
        }
    }
    let snap = pixels.to_vec();
    layer.thumb_dirty = true;
    snap
}

/// Fill active layer with a solid opaque color (`0xAARRGGBB`).
fn fill_active_layer(core: &mut CoreState, color_argb: u32) {
    let doc = core.active_doc_mut();
    doc.active_stroke = None;
    doc.tile_undo_recorder = None;
    let idx = doc.selected_layer_index().expect("selected layer");
    let layer = &mut doc.layers[idx];
    layer.pixels_mut().fill(color_argb);
    layer.thumb_dirty = true;
}

/// Run a real 16-step stylus stroke from `(20, 80)` across to `(140, 80)` with varying pressure, tilt, rotation, and speed.
fn run_real_stroke_and_count_changed_pixels(core: &mut CoreState, preset_id: &str) -> usize {
    core.brush_library.select_preset(preset_id);
    core.active_tool = CanvasTool::Pen;
    core.prefs.brush_tools_eraser_mode = false;
    core.prefs.pen_stroke_width = 24.0;
    core.prefs.primary_color = 0xFF28_66D8;
    core.prefs.streamline_strength = 0.0;
    core.prefs.stylus_pressure_enabled = true;

    let before = reset_active_layer_half_gradient(core);

    let steps = 16usize;
    let t0 = 1000.0f64;
    let x0 = 20.0f64;
    let y0 = 80.0f64;

    core.handle_pointer_event_detailed_ext(
        POINTER_DOWN,
        x0,
        y0,
        0.55,
        0.10,
        -0.10,
        0.0,
        DEVICE_STYLUS,
        0,
        t0,
    );

    for i in 1..=steps {
        let frac = i as f64 / steps as f64;
        let x = 20.0 + frac * 120.0;
        let y = 80.0 + (frac * std::f64::consts::TAU).sin() * 24.0;
        let pressure = (0.35 + 0.60 * (frac * std::f64::consts::PI).sin()).clamp(0.2, 1.0);
        let tilt_x = -0.25 + 0.50 * frac;
        let tilt_y = 0.20 - 0.40 * frac;
        let barrel_rot = frac * 180.0;
        let dt = 12.0 + (i % 4) as f64 * 6.0;
        let ts = t0 + (i as f64) * dt;
        core.handle_pointer_event_detailed_ext(
            POINTER_MOVE,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            barrel_rot,
            DEVICE_STYLUS,
            0,
            ts,
        );
    }

    core.handle_pointer_event_detailed_ext(
        POINTER_UP,
        140.0,
        80.0,
        0.45,
        0.25,
        -0.20,
        180.0,
        DEVICE_STYLUS,
        0,
        t0 + 400.0,
    );

    let doc = core.active_doc();
    let idx = doc.selected_layer_index().expect("selected layer");
    let after = &doc.layers[idx].pixels;
    before
        .iter()
        .zip(after.iter())
        .filter(|(a, b)| a != b)
        .count()
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Build a valid `.kpp` PNG with an embedded `tEXt` `"preset"` XML chunk.
fn make_kpp_with_xml(xml: &str) -> Vec<u8> {
    let png = misa_rin_formats::export::encode_png_rgba(&vec![0xFF; 32 * 32 * 4], 32, 32)
        .expect("encode 32x32 png");
    let mut chunk_data = Vec::new();
    chunk_data.extend_from_slice(b"preset\0");
    chunk_data.extend_from_slice(xml.as_bytes());

    let mut crc_input = Vec::with_capacity(4 + chunk_data.len());
    crc_input.extend_from_slice(b"tEXt");
    crc_input.extend_from_slice(&chunk_data);
    let crc = crc32_ieee(&crc_input);

    let insert_at = png.len() - 12;
    let mut out = Vec::with_capacity(png.len() + 12 + chunk_data.len());
    out.extend_from_slice(&png[..insert_at]);
    out.extend_from_slice(&(chunk_data.len() as u32).to_be_bytes());
    out.extend_from_slice(b"tEXt");
    out.extend_from_slice(&chunk_data);
    out.extend_from_slice(&crc.to_be_bytes());
    out.extend_from_slice(&png[insert_at..]);
    out
}

fn make_synthetic_kpp(name: &str) -> Vec<u8> {
    let xml = format!(
        r#"<!DOCTYPE Preset>
<Preset name="{name}" paintopid="paintbrush">
 <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.12" angle="0"><MaskGenerator type="circle" diameter="24" ratio="1" hfade="0.8" vfade="0.8" spikes="2"/></Brush>]]></param>
 <param name="OpacityValue">0.9</param>
 <param name="FlowValue">0.95</param>
 <param name="PaintOpAction">2</param>
</Preset>"#
    );
    make_kpp_with_xml(&xml)
}

fn make_synthetic_bundle(prefix: &str, count: usize) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default();
        for i in 0..count {
            let bname = format!("{prefix}_{i}");
            zw.start_file(format!("paintoppresets/{bname}.kpp"), opts)
                .unwrap();
            zw.write_all(&make_synthetic_kpp(&bname)).unwrap();
        }
        zw.finish().unwrap();
    }
    cursor.into_inner()
}

fn make_airbrush_eraser_kpp() -> Vec<u8> {
    let xml = r#"<!DOCTYPE Preset>
<Preset name="Airbrush_eraser" paintopid="paintbrush">
 <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.2" angle="0"><MaskGenerator id="soft" type="circle" diameter="100" ratio="1" hfade="0" vfade="0" spikes="2" antialiasEdges="0"/></Brush>]]></param>
 <param name="CompositeOp">erase</param>
 <param name="PaintOpAction">1</param>
 <param name="OpacityValue">1</param>
 <param name="FlowValue">1</param>
 <param name="PressureSize">true</param>
 <param name="CurveSize">0,0;1,1;</param>
 <param name="PressureOpacity">true</param>
 <param name="CurveOpacity">0,0;0.72,0.46;1,1;</param>
</Preset>"#;
    make_kpp_with_xml(xml)
}

fn make_airbrush_linear_kpp() -> Vec<u8> {
    let xml = r#"<!DOCTYPE Preset>
<Preset name="Airbrush_linear" paintopid="paintbrush">
 <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.15" angle="0"><MaskGenerator id="soft" type="circle" diameter="80" ratio="1" hfade="0" vfade="0" spikes="2" antialiasEdges="1"/></Brush>]]></param>
 <param name="PaintOpAction">1</param>
 <param name="OpacityValue">0.2</param>
 <param name="FlowValue">1</param>
 <param name="PressureOpacity">true</param>
 <param name="CurveOpacity">0,0;1,1;</param>
</Preset>"#;
    make_kpp_with_xml(xml)
}

fn make_blend_mode_kpp(name: &str, composite_op: &str) -> Vec<u8> {
    let xml = format!(
        r#"<!DOCTYPE Preset>
<Preset name="{name}" paintopid="paintbrush">
 <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.12" angle="0"><MaskGenerator type="circle" diameter="28" ratio="1" hfade="0.5" vfade="0.5" spikes="2"/></Brush>]]></param>
 <param name="CompositeOp">{composite_op}</param>
 <param name="PaintOpAction">1</param>
 <param name="OpacityValue">0.85</param>
 <param name="FlowValue">1</param>
</Preset>"#
    );
    make_kpp_with_xml(&xml)
}

#[test]
fn test_plugin_store_brush_upload_and_install_mrb_and_kpp() {
    let tmp = unique_temp_dir("plugin_store_brushes");
    let mock_repo = tmp.join("misarin2_plugin");
    let user_dir_1 = tmp.join("user_1");
    let user_dir_2 = tmp.join("user_2");
    fs::create_dir_all(&mock_repo).unwrap();

    fs::write(
        mock_repo.join("plugins.json"),
        r#"{
  "version": 1,
  "plugins": [
    {
      "id": "existing-demo",
      "title": "Existing Demo",
      "version": "1.0.0",
      "package": "dist/existing-demo-1.0.0.msr",
      "path": "plugins/existing-demo",
      "sha256": "",
      "size": 0
    }
  ]
}"#,
    )
    .unwrap();

    let mut core1 = CoreState::initialize(Some(user_dir_1));

    let kpp_path = tmp.join("synthetic_ink.kpp");
    fs::write(&kpp_path, make_synthetic_kpp("Synthetic_Ink")).unwrap();

    let bundle_path = tmp.join("synthetic_pack.bundle");
    fs::write(&bundle_path, make_synthetic_bundle("Synth_Pack", 3)).unwrap();
    let expected_bundle_count = 3u32;

    let repo_str = mock_repo.to_string_lossy().into_owned();

    // Upload 1: currently selected MisaRin2 brush (.mrb)
    core1
        .upload_brush_to_plugin_repo(
            "my-misarin-pen".into(),
            "My MisaRin Pen".into(),
            "Test Author".into(),
            "1.0.0".into(),
            "Exported current MisaRin2 brush".into(),
            String::new(),
            true,
            repo_str.clone(),
        )
        .expect("upload selected mrb brush");
    assert!(core1.plugins.brush_upload_error.is_empty());
    assert!(Path::new(&core1.plugins.brush_upload_output_path).is_file());

    // Upload 2: single .kpp brush
    core1
        .upload_brush_to_plugin_repo(
            "studio-basic-kpp".into(),
            "Studio Basic KPP".into(),
            "Studio".into(),
            "1.2.0".into(),
            "Single .kpp preset".into(),
            kpp_path.to_string_lossy().into_owned(),
            false,
            repo_str.clone(),
        )
        .expect("upload kpp brush");
    assert!(core1.plugins.brush_upload_error.is_empty());

    // Upload 3: multi-brush .bundle pack
    core1
        .upload_brush_to_plugin_repo(
            "studio-multi-bundle".into(),
            "Studio Multi Bundle".into(),
            "Studio".into(),
            "2.0.0".into(),
            "Multi-brush bundle pack".into(),
            bundle_path.to_string_lossy().into_owned(),
            false,
            repo_str.clone(),
        )
        .expect("upload bundle");
    assert!(core1.plugins.brush_upload_error.is_empty());

    let index_raw = fs::read_to_string(mock_repo.join("plugins.json")).unwrap();
    let index: StoreIndex = serde_json::from_str(&index_raw).expect("parse updated plugins.json");
    assert_eq!(
        index.plugins.len(),
        4,
        "expected 1 existing + 3 brush packs"
    );

    let expected_specs = [
        ("my-misarin-pen", "My MisaRin Pen", "mrb", 1u32),
        ("studio-basic-kpp", "Studio Basic KPP", "kpp", 1u32),
        (
            "studio-multi-bundle",
            "Studio Multi Bundle",
            "kpp",
            expected_bundle_count,
        ),
    ];

    for (id, _, expected_fmt, expected_cnt) in expected_specs {
        let listing = index
            .plugins
            .iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("missing listing {id} in plugins.json"));
        assert_eq!(listing.resolved_kind(), "brush_pack");
        assert!(listing.is_brush_package());
        assert_eq!(listing.brush_format, expected_fmt);
        assert_eq!(listing.brush_count, expected_cnt);
        let msr_path = mock_repo.join(&listing.package);
        assert!(msr_path.is_file(), "expected msr at {}", msr_path.display());
        let msr_bytes = fs::read(&msr_path).unwrap();
        assert_eq!(listing.size, msr_bytes.len() as u64);
        assert_eq!(listing.sha256, sha256_hex(&msr_bytes));
        assert!(mock_repo.join(&listing.path).join("pack.json").is_file());
        assert!(mock_repo.join(&listing.path).join("icon.png").is_file());
    }

    // Install all 3 brush packs into a fresh CoreState simulating store download + install flow.
    let mut core2 = CoreState::initialize(Some(user_dir_2));
    core2.documents = vec![make_half_transparent_half_gradient_doc()];
    core2.active_doc_index = 0;

    let initial_ids: std::collections::HashSet<String> = core2
        .brush_library
        .presets()
        .iter()
        .map(|p| p.id.clone())
        .collect();

    let mut total_imported = 0usize;
    for (id, title, _, expected_cnt) in expected_specs {
        let listing = index.plugins.iter().find(|p| p.id == id).unwrap().clone();
        let msr_bytes = fs::read(mock_repo.join(&listing.package)).unwrap();
        validate_package_bytes(&msr_bytes, &listing)
            .unwrap_or_else(|e| panic!("validate_package_bytes failed for {id}: {e}"));
        let installed_id = core2
            .plugins
            .install_from_zip_bytes(&msr_bytes, Some(&listing))
            .unwrap_or_else(|e| panic!("install_from_zip_bytes failed for {id}: {e}"));
        assert_eq!(installed_id, id);
        let n = core2.sync_brush_pack_plugins();
        assert_eq!(
            n as u32, expected_cnt,
            "imported brush count mismatch for pack {id}"
        );
        let tagged: Vec<_> = core2
            .brush_library
            .presets()
            .iter()
            .filter(|p| p.pack_id.as_deref() == Some(id))
            .collect();
        assert_eq!(tagged.len() as u32, expected_cnt);
        for p in tagged {
            assert_eq!(p.pack_name.as_deref(), Some(title));
        }
        total_imported += n;
    }

    let expected_total = 1 + 1 + expected_bundle_count as usize;
    assert_eq!(total_imported, expected_total);

    let plugins_state = core2
        .plugins
        .build_protocol_state(&[], &default_plugin_modal_state());
    for (id, _, expected_fmt, expected_cnt) in expected_specs {
        let info = plugins_state
            .items
            .iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("installed brush pack {id} missing from PluginsState"));
        assert_eq!(info.kind, "brush_pack");
        assert_eq!(info.brush_format, expected_fmt);
        assert_eq!(info.brush_count, expected_cnt as i64);
        assert!(
            !info.has_error,
            "brush pack {id} should not have error: {}",
            info.error_message
        );
    }

    let new_preset_ids: Vec<String> = core2
        .brush_library
        .presets()
        .iter()
        .filter(|p| !initial_ids.contains(&p.id))
        .map(|p| p.id.clone())
        .collect();
    assert_eq!(new_preset_ids.len(), expected_total);

    for pid in &new_preset_ids {
        let changed = run_real_stroke_and_count_changed_pixels(&mut core2, pid);
        assert!(
            changed > 0,
            "installed store brush '{pid}' produced 0 changed pixels"
        );
    }

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_multi_brush_pack_plugin_full_lifecycle() {
    let tmp = unique_temp_dir("multi_brush_pack_lifecycle");
    let user_dir = tmp.join("user_data");
    let msr_path = tmp.join("multi-brush-suite-1.0.0.msr");

    let mut engine = MisaRinEngine::with_user_data_dir(Some(user_dir.clone()));

    // Create one user custom brush (`pack_id == None`) to ensure plugin enable/disable/uninstall never touches it.
    engine.create_new_brush().unwrap();
    let baseline_count = engine.state().brushes.len();
    let builtin_ids: Vec<String> = engine
        .state()
        .brushes
        .iter()
        .filter(|b| b.is_builtin)
        .map(|b| b.id.clone())
        .collect();
    assert!(!builtin_ids.is_empty());
    let user_custom_id = engine
        .state()
        .brushes
        .iter()
        .find(|b| !b.is_builtin && b.pack_id.is_empty())
        .expect("custom user brush")
        .id
        .clone();

    // Build a multi-brush `.msr` package containing 1 .mrb + 1 .kpp + 1 .bundle (with 3 .kpp) = 5 brushes total.
    let mrb_bytes = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        guard
            .brush_library
            .export_mrb_bytes(&builtin_ids[0], true)
            .expect("export mrb")
    };
    let kpp_bytes = make_synthetic_kpp("Suite_Solo_Ink");
    let bundle_bytes = make_synthetic_bundle("Suite_Bundle", 3);
    let pack_json = serde_json::json!({
        "schema_version": 1,
        "id": "multi-brush-suite",
        "name": "Multi Brush Suite",
        "title": "Multi Brush Suite",
        "description": "Contains 5 brushes across .mrb, .kpp, and .bundle",
        "version": "1.0.0",
        "author": "Test",
        "kind": "brush_pack",
        "category": "brush",
        "brush_format": "mixed",
        "brush_count": 5,
        "minHostVersion": "0.6.2"
    });
    {
        let f = fs::File::create(&msr_path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("pack.json", opts).unwrap();
        zw.write_all(&serde_json::to_vec_pretty(&pack_json).unwrap())
            .unwrap();
        zw.start_file("suite_mrb.mrb", opts).unwrap();
        zw.write_all(&mrb_bytes).unwrap();
        zw.start_file("suite_solo.kpp", opts).unwrap();
        zw.write_all(&kpp_bytes).unwrap();
        zw.start_file("suite_pack.bundle", opts).unwrap();
        zw.write_all(&bundle_bytes).unwrap();
        zw.finish().unwrap();
    }

    // 1. Install the `.msr` multi-brush plugin -> all 5 brushes immediately appear with pack_id & pack_name.
    engine
        .install_plugin_from_path(msr_path.to_string_lossy().into_owned())
        .expect("install multi-brush .msr");
    let state_installed = engine.state();
    assert_eq!(state_installed.brushes.len(), baseline_count + 5);
    let pack_brushes: Vec<_> = state_installed
        .brushes
        .iter()
        .filter(|b| b.pack_id == "multi-brush-suite")
        .collect();
    assert_eq!(
        pack_brushes.len(),
        5,
        "expected all 5 brushes tagged with pack_id"
    );
    for b in &pack_brushes {
        assert_eq!(b.pack_name, "Multi Brush Suite");
        assert!(!b.is_builtin);
    }

    // 2. Disable plugin -> all 5 pack brushes disappear immediately; built-in & user custom brushes remain intact.
    engine
        .set_plugin_enabled("multi-brush-suite".into(), false)
        .expect("disable brush pack");
    let state_disabled = engine.state();
    assert_eq!(state_disabled.brushes.len(), baseline_count);
    assert!(
        state_disabled
            .brushes
            .iter()
            .all(|b| b.pack_id != "multi-brush-suite"),
        "disabled brush pack presets must be removed from brush_library"
    );
    assert!(
        state_disabled
            .brushes
            .iter()
            .any(|b| b.id == user_custom_id),
        "user custom brush must survive disabling brush pack"
    );
    for bid in &builtin_ids {
        assert!(state_disabled.brushes.iter().any(|b| b.id == *bid));
    }

    // 3. Re-enable plugin -> all 5 brushes return from plugin directory without duplicating.
    engine
        .set_plugin_enabled("multi-brush-suite".into(), true)
        .expect("re-enable brush pack");
    let state_reenabled = engine.state();
    assert_eq!(state_reenabled.brushes.len(), baseline_count + 5);
    let restored_count = state_reenabled
        .brushes
        .iter()
        .filter(|b| b.pack_id == "multi-brush-suite" && b.pack_name == "Multi Brush Suite")
        .count();
    assert_eq!(restored_count, 5);

    // 4. Cold restart with same `user_data_dir` -> fast boot skips re-import, count stays exact (no duplicates).
    drop(engine);
    let mut engine_restarted = MisaRinEngine::with_user_data_dir(Some(user_dir.clone()));
    let state_restarted = engine_restarted.state();
    assert_eq!(
        state_restarted.brushes.len(),
        baseline_count + 5,
        "restart must not duplicate mounted pack brushes"
    );
    assert_eq!(
        state_restarted
            .brushes
            .iter()
            .filter(|b| b.pack_id == "multi-brush-suite")
            .count(),
        5
    );

    // 5. Uninstall plugin -> all 5 brushes permanently removed; built-in & user custom brushes intact.
    engine_restarted
        .uninstall_plugin("multi-brush-suite".into())
        .expect("uninstall brush pack");
    let state_uninstalled = engine_restarted.state();
    assert_eq!(state_uninstalled.brushes.len(), baseline_count);
    assert!(
        state_uninstalled
            .brushes
            .iter()
            .all(|b| b.pack_id != "multi-brush-suite")
    );
    assert!(
        state_uninstalled
            .brushes
            .iter()
            .any(|b| b.id == user_custom_id)
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_airbrush_eraser_mouse_simulated_pressure_and_stylus_erase_clearly() {
    let tmp = unique_temp_dir("airbrush_eraser_e2e");
    let mut core = CoreState::initialize(Some(tmp.join("user_data")));
    core.documents = vec![LiveDocument::new("eraser_test", 200, 120, 0xFFFF_FFFF)];
    core.active_doc_index = 0;

    let (eraser_preset, _) = core
        .import_kpp_bytes_into_library(
            &make_airbrush_eraser_kpp(),
            Some("Airbrush_eraser.kpp"),
            None,
        )
        .expect("import Airbrush_eraser");
    assert!(
        eraser_preset.is_eraser,
        "Airbrush_eraser must have is_eraser=true"
    );
    assert_eq!(
        eraser_preset.paint_mode, 1,
        "Airbrush_eraser must use BuildUp"
    );
    assert!(eraser_preset.hfade <= 0.001 && eraser_preset.vfade <= 0.001);
    assert!(eraser_preset.size_dynamics_enabled);
    assert!(eraser_preset.opacity_dynamics_enabled);

    core.brush_library.select_preset(&eraser_preset.id);
    core.active_tool = CanvasTool::Pen; // Intentionally test while Pen tool is active!
    core.prefs.brush_tools_eraser_mode = false;
    core.prefs.pen_stroke_width = 32.0;
    core.prefs.streamline_strength = 0.0;
    core.prefs.stroke_stabilizer_strength = 0.0;

    // --- Case 1: Mouse with simulated pressure (legacy `TaperEnds` preference) horizontal drag ---
    fill_active_layer(&mut core, 0xFFE6_4238);
    core.prefs.simulate_pen_pressure = true;
    core.prefs.pen_pressure_profile = PrefPressureProfile::TaperEnds;
    core.handle_pointer_event_detailed_ext(
        POINTER_DOWN,
        30.0,
        60.0,
        1.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        1000.0,
    );
    for i in 1..=20 {
        let x = 30.0 + (i as f64) * 7.0;
        core.handle_pointer_event_detailed_ext(
            POINTER_MOVE,
            x,
            60.0,
            1.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            1000.0 + (i as f64) * 16.0,
        );
    }
    core.handle_pointer_event_detailed_ext(
        POINTER_UP,
        170.0,
        60.0,
        1.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        1340.0,
    );
    let mouse_mid_alpha = {
        let doc = core.active_doc();
        let idx = doc.selected_layer_index().unwrap();
        ((doc.layers[idx].pixels[60 * doc.width as usize + 100] >> 24) & 0xff) as i32
    };
    let mouse_drop = 255 - mouse_mid_alpha;
    assert!(
        mouse_drop >= 80,
        "Airbrush_eraser under mouse simulated pressure (legacy TaperEnds preference) must erase center alpha by >= 80, got drop={mouse_drop} (alpha={mouse_mid_alpha})"
    );

    // --- Case 2: Mouse single click under simulated pressure (legacy `TaperEnds` preference) ---
    fill_active_layer(&mut core, 0xFFE6_4238);
    core.handle_pointer_event_detailed_ext(
        POINTER_DOWN,
        100.0,
        60.0,
        1.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        2000.0,
    );
    core.handle_pointer_event_detailed_ext(
        POINTER_UP,
        100.0,
        60.0,
        1.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        2040.0,
    );
    let click_center_alpha = {
        let doc = core.active_doc();
        let idx = doc.selected_layer_index().unwrap();
        ((doc.layers[idx].pixels[60 * doc.width as usize + 100] >> 24) & 0xff) as i32
    };
    let click_drop = 255 - click_center_alpha;
    assert!(
        click_drop >= 80,
        "Airbrush_eraser mouse single click with legacy TaperEnds preference must erase center alpha by >= 80, got drop={click_drop} (alpha={click_center_alpha})"
    );

    // --- Case 3: Stylus hardware pressure (`DEVICE_STYLUS`) drag ---
    fill_active_layer(&mut core, 0xFFE6_4238);
    core.prefs.stylus_pressure_enabled = true;
    core.handle_pointer_event_detailed_ext(
        POINTER_DOWN,
        30.0,
        60.0,
        0.55,
        0.0,
        0.0,
        0.0,
        DEVICE_STYLUS,
        0,
        3000.0,
    );
    for i in 1..=20 {
        let frac = i as f64 / 20.0;
        let x = 30.0 + frac * 140.0;
        let p = 0.45 + 0.50 * (frac * std::f64::consts::PI).sin();
        core.handle_pointer_event_detailed_ext(
            POINTER_MOVE,
            x,
            60.0,
            p,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            3000.0 + (i as f64) * 10.0,
        );
    }
    core.handle_pointer_event_detailed_ext(
        POINTER_UP,
        170.0,
        60.0,
        0.2,
        0.0,
        0.0,
        0.0,
        DEVICE_STYLUS,
        0,
        3220.0,
    );
    let stylus_mid_alpha = {
        let doc = core.active_doc();
        let idx = doc.selected_layer_index().unwrap();
        ((doc.layers[idx].pixels[60 * doc.width as usize + 100] >> 24) & 0xff) as i32
    };
    let stylus_drop = 255 - stylus_mid_alpha;
    assert!(
        stylus_drop >= 80,
        "Airbrush_eraser under stylus pressure must erase center alpha by >= 80, got drop={stylus_drop} (alpha={stylus_mid_alpha})"
    );

    // --- Case 4: Offscreen preview clearly visible ---
    let preview = render_brush_stroke_preview_rgba(
        &eraser_preset,
        core.brush_library.shape_library_mut(),
        &core.pattern_library,
        240,
        48,
        0xFFE8_E8EC,
    );
    let max_preview_a = preview.chunks_exact(4).map(|px| px[3]).max().unwrap_or(0);
    assert!(
        max_preview_a >= 120,
        "Airbrush_eraser offscreen preview should be clearly visible: max_alpha={max_preview_a}"
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_soft_airbrush_and_blend_mode_brushes_visibility_and_preview() {
    let tmp = unique_temp_dir("soft_airbrush_and_blend_modes");
    let mut core = CoreState::initialize(Some(tmp.join("user_data")));
    core.documents = vec![LiveDocument::new("blend_vis_test", 180, 120, 0xFFFF_FFFF)];
    core.active_doc_index = 0;

    // 1. Soft low-opacity Airbrush_linear (`hfade=0, vfade=0, opacity=0.2`) under mouse simulated pressure
    let (airbrush_preset, _) = core
        .import_kpp_bytes_into_library(
            &make_airbrush_linear_kpp(),
            Some("Airbrush_linear.kpp"),
            None,
        )
        .expect("import Airbrush_linear");

    core.brush_library.select_preset(&airbrush_preset.id);
    core.active_tool = CanvasTool::Pen;
    core.prefs.brush_tools_eraser_mode = false;
    core.prefs.pen_stroke_width = 32.0;
    core.prefs.primary_color = 0xFF1F_5CE0;
    core.prefs.simulate_pen_pressure = true;
    core.prefs.pen_pressure_profile = PrefPressureProfile::TaperEnds;

    fill_active_layer(&mut core, 0x0000_0000);
    core.handle_pointer_event_detailed_ext(
        POINTER_DOWN,
        25.0,
        60.0,
        1.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        1000.0,
    );
    for i in 1..=18 {
        core.handle_pointer_event_detailed_ext(
            POINTER_MOVE,
            25.0 + (i as f64) * 7.0,
            60.0,
            1.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            1000.0 + (i as f64) * 16.0,
        );
    }
    core.handle_pointer_event_detailed_ext(
        POINTER_UP,
        151.0,
        60.0,
        1.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        1300.0,
    );
    let max_airbrush_a = {
        let doc = core.active_doc();
        let idx = doc.selected_layer_index().unwrap();
        doc.layers[idx]
            .pixels
            .iter()
            .map(|p| ((p >> 24) & 0xff) as u8)
            .max()
            .unwrap_or(0)
    };
    assert!(
        max_airbrush_a >= 45,
        "Airbrush_linear (opacity=0.2, hfade=0, vfade=0) should be clearly visible on mouse stroke: max_alpha={max_airbrush_a}"
    );
    let airbrush_preview = render_brush_stroke_preview_rgba(
        &airbrush_preset,
        core.brush_library.shape_library_mut(),
        &core.pattern_library,
        240,
        48,
        0xFF1F_5CE0,
    );
    let airbrush_preview_max_a = airbrush_preview
        .chunks_exact(4)
        .map(|px| px[3])
        .max()
        .unwrap_or(0);
    assert!(
        airbrush_preview_max_a >= 60,
        "Airbrush_linear preview should be clearly visible: max_alpha={airbrush_preview_max_a}"
    );

    // 2. Special blend-mode brushes (`add`/LinearDodge, `overlay`, `color`, `screen`)
    for (name, op) in [
        ("Glow_LinearDodge", "add"),
        ("Soft_Overlay", "overlay"),
        ("Tint_Color", "color"),
        ("Light_Screen", "screen"),
    ] {
        let (preset, _) = core
            .import_kpp_bytes_into_library(
                &make_blend_mode_kpp(name, op),
                Some(&format!("{name}.kpp")),
                None,
            )
            .unwrap_or_else(|e| panic!("import {name} failed: {e}"));
        let changed = run_real_stroke_and_count_changed_pixels(&mut core, &preset.id);
        assert!(
            changed > 0,
            "blend-mode brush '{name}' ({op}) produced 0 changed pixels"
        );
        let preview = render_brush_stroke_preview_rgba(
            &preset,
            core.brush_library.shape_library_mut(),
            &core.pattern_library,
            240,
            48,
            0xFF28_66D8,
        );
        let max_a = preview.chunks_exact(4).map(|px| px[3]).max().unwrap_or(0);
        assert!(
            max_a >= 100,
            "blend-mode brush '{name}' ({op}) preview should be clearly visible: max_alpha={max_a}"
        );
    }

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_import_and_render_external_brush_packs_dir() {
    let Ok(raw_root) = std::env::var("MISARIN_EXTERNAL_BRUSH_PACKS_DIR") else {
        eprintln!(
            "Skipping external brush packs corpus test: MISARIN_EXTERNAL_BRUSH_PACKS_DIR not set"
        );
        return;
    };
    let root = PathBuf::from(raw_root.trim());
    if !root.is_dir() {
        eprintln!(
            "Skipping external brush packs corpus test: directory '{}' not found",
            root.display()
        );
        return;
    }

    let tmp = unique_temp_dir("external_brush_packs_all");
    let mut core = CoreState::initialize(Some(tmp.join("user_data")));
    core.documents = vec![make_half_transparent_half_gradient_doc()];
    core.active_doc_index = 0;

    let mut global_resources = PresetExternalResources::new();

    if let Ok(entries) = fs::read_dir(root.join("brushes")) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let (Some(name), Ok(bytes)) =
                    (p.file_name().and_then(|n| n.to_str()), fs::read(&p))
                {
                    global_resources.insert_brush(name, bytes);
                }
            }
        }
    }
    if let Ok(entries) = fs::read_dir(root.join("patterns")) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let (Some(name), Ok(bytes)) =
                    (p.file_name().and_then(|n| n.to_str()), fs::read(&p))
                {
                    let lower = name.to_ascii_lowercase();
                    if lower.ends_with(".pat") || lower.ends_with(".png") {
                        let _ = core.pattern_library.import_pattern_bytes(name, &bytes);
                        global_resources.insert_pattern(name, bytes);
                    }
                }
            }
        }
    }

    let mut bundle_paths: Vec<PathBuf> = fs::read_dir(root.join("bundles"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("bundle"))
        })
        .collect();
    bundle_paths.sort();

    for bpath in &bundle_paths {
        let bytes = fs::read(bpath).expect("read bundle");
        let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(&bytes)) else {
            continue;
        };
        for i in 0..archive.len() {
            let Ok(mut entry) = archive.by_index(i) else {
                continue;
            };
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().replace('\\', "/");
            let lower = name.to_ascii_lowercase();
            if lower.starts_with("brushes/") {
                let mut data = Vec::new();
                if entry.read_to_end(&mut data).is_ok() {
                    global_resources.insert_brush(&name, data);
                }
            } else if lower.starts_with("patterns/")
                && (lower.ends_with(".pat") || lower.ends_with(".png"))
            {
                let mut data = Vec::new();
                if entry.read_to_end(&mut data).is_ok() {
                    global_resources.insert_pattern(&name, data);
                }
            }
        }
    }

    let mut imported_ids: Vec<(String, String)> = Vec::new();

    for bpath in &bundle_paths {
        let bname = bpath
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("pack.bundle");
        let bytes = fs::read(bpath).expect("read bundle");
        let (presets, _pat_cnt, warnings) = core
            .import_kpp_bundle_bytes_into_library(&bytes, Some(bname), Some(&global_resources))
            .unwrap_or_else(|e| panic!("import bundle {bname} failed: {e}"));
        assert!(
            warnings.is_empty(),
            "unexpected bundle warnings in {bname}: {warnings:?}"
        );
        for p in presets {
            imported_ids.push((p.id, bname.to_string()));
        }
    }

    let mut loose_files: Vec<PathBuf> = fs::read_dir(root.join("paintoppresets"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    loose_files.sort();

    for path in loose_files {
        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let lower = fname.to_ascii_lowercase();
        let bytes = fs::read(&path).expect("read loose preset");
        if lower.ends_with(".kpp") {
            let (preset, _warnings) = core
                .import_kpp_bytes_into_library(&bytes, Some(fname), Some(&global_resources))
                .unwrap_or_else(|e| panic!("import loose kpp {fname} failed: {e}"));
            imported_ids.push((preset.id, format!("loose:{fname}")));
        } else if lower.ends_with(".myb") {
            let preset = core
                .import_myb_bytes_into_library(&bytes, Some(fname))
                .unwrap_or_else(|e| panic!("import loose myb {fname} failed: {e}"));
            imported_ids.push((preset.id, format!("loose:{fname}")));
        }
    }

    assert!(
        !imported_ids.is_empty(),
        "no brush presets discovered under MISARIN_EXTERNAL_BRUSH_PACKS_DIR"
    );

    let mut engine_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut stroke_failures: Vec<String> = Vec::new();
    let mut preview_failures: Vec<String> = Vec::new();

    for (pid, origin) in &imported_ids {
        let preset = core
            .brush_library
            .presets()
            .iter()
            .find(|p| p.id == *pid)
            .cloned()
            .unwrap_or_else(|| panic!("preset {pid} missing from brush_library"));

        let eng = preset
            .source_engine
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        *engine_counts.entry(eng.clone()).or_insert(0) += 1;

        let changed = run_real_stroke_and_count_changed_pixels(&mut core, pid);
        if changed == 0 {
            stroke_failures.push(format!(
                "{} ({origin}) [eng={eng}, eraser={}, smudge={} (sr={:.2}, cr={:.2}), op={:.2}, fl={:.2}, sp={:.2}, blend={:?}]",
                preset.name,
                preset.is_eraser,
                preset.smudge_enabled,
                preset.smudge_rate,
                preset.color_rate,
                preset.opacity,
                preset.flow,
                preset.spacing,
                preset.blend_mode,
            ));
        }

        let preview = render_brush_stroke_preview_rgba(
            &preset,
            core.brush_library.shape_library_mut(),
            &core.pattern_library,
            240,
            48,
            0xFF28_66D8,
        );
        let non_empty_preview =
            preview.len() == 240 * 48 * 4 && preview.chunks_exact(4).any(|px| px[3] > 0);
        if !non_empty_preview {
            preview_failures.push(format!(
                "{} ({origin}) [eng={eng}, eraser={}, smudge={}, op={:.2}, fl={:.2}]",
                preset.name, preset.is_eraser, preset.smudge_enabled, preset.opacity, preset.flow,
            ));
        }
    }

    eprintln!(
        "[external_brush_packs] verified {} presets (engines={engine_counts:?})",
        imported_ids.len()
    );
    assert!(
        stroke_failures.is_empty(),
        "{} presets produced blank strokes: {stroke_failures:?}",
        stroke_failures.len()
    );
    assert!(
        preview_failures.is_empty(),
        "{} presets produced blank previews: {preview_failures:?}",
        preview_failures.len()
    );

    let _ = fs::remove_dir_all(&tmp);
}
