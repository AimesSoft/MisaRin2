use std::path::{Path, PathBuf};

use image::ImageEncoder;
use misa_rin_engine::brush_math::StrokeSampleInfo;
use serde_json::Value;

use crate::rin::CanvasLayerBlendMode;

use super::library::BrushSource;
use super::package::{TextCursor, decode_text_shape_section};
use super::*;

#[test]
fn binary_tip_sections_read_unwrapped_and_legacy_text() {
    for data in ["AQIDBA==", "AQID\r\nBA==", " AQID\u{3000}BA==\t"] {
        let (_, ty, bytes) =
            decode_text_shape_section("tip.png.base64", data.as_bytes(), None).unwrap();
        assert_eq!(ty, BrushShapeFileType::Png);
        assert_eq!(bytes, [1, 2, 3, 4]);
    }
    assert!(decode_text_shape_section("tip.png.base64", b"bad***", None).is_err());
    let mut cursor = TextCursor::new(b"abc", 1);
    assert!(cursor.read_bytes_normalized(usize::MAX).is_none());
    assert_eq!(cursor.read_bytes(2), Some(&b"bc"[..]));
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn tip_preview_and_stroke_share_pixels_and_keep_the_requested_size() {
    let bytes = crate::export::encode_png_rgba(&[0, 0, 0, 255], 1, 1).unwrap();
    let mut lib = BrushShapeLibrary::default();
    let id = lib.register_embedded_shape("shared_tip", bytes, BrushShapeFileType::Png);
    let preview = lib.tip_asset(&id, Some(48)).unwrap().clone();
    assert!(preview.raster.get().is_none());
    std::thread::scope(|scope| {
        let image = scope.spawn(|| preview.raster().unwrap());
        let stroke = lib.load_raster(&id, Some(48)).unwrap();
        assert!(std::ptr::eq(stroke, image.join().unwrap()));
    });
    assert_eq!(lib.load_raster(&id, None).unwrap().width, 1);
    assert_eq!(preview.raster().unwrap().width, 48);
}

#[test]
fn brush_preset_new_fields_json_and_mrb_roundtrip() {
    let preset = BrushPreset {
        id: "dynamics_full".to_string(),
        name: "Dynamics Full".to_string(),
        blend_mode: CanvasLayerBlendMode::Overlay,
        masked_brush_enabled: true,
        masked_brush_shape: BrushShape::Square,
        masked_brush_shape_id: Some("square".to_string()),
        masked_brush_size_scale: 1.75,
        masked_brush_hardness: 0.45,
        masked_brush_ratio: 0.65,
        masked_brush_rotation: -35.0,
        masked_brush_rotation_jitter: 0.4,
        masked_brush_scatter: 1.25,
        masked_brush_blend_mode: 2,
        masked_brush_opacity: 0.72,
        pattern_enabled: true,
        pattern_id: Some("watercolor_cold".to_string()),
        pattern_scale: 2.4,
        pattern_strength: 0.8,
        pattern_mode: 1,
        pattern_invert: true,
        spacing_dynamics_enabled: true,
        spacing_curve: "0,0.2;1,1;".to_string(),
        spacing_sensor: "speed".to_string(),
        scatter_dynamics_enabled: true,
        scatter_curve: "0,0;0.5,0.8;1,1;".to_string(),
        scatter_sensor: "pressure".to_string(),
        color_dynamics_enabled: true,
        hue_jitter: 0.3,
        saturation_jitter: 0.2,
        value_jitter: 0.15,
        hue_dynamics_enabled: true,
        hue_curve: "0,0.1;1,0.9;".to_string(),
        hue_sensor: "fuzzyDab".to_string(),
        saturation_dynamics_enabled: true,
        saturation_curve: "0,0.2;1,0.8;".to_string(),
        saturation_sensor: "pressure".to_string(),
        value_dynamics_enabled: true,
        value_curve: "0,0;1,1;".to_string(),
        value_sensor: "fade".to_string(),
        ..BrushPreset::default()
    }
    .sanitized();

    // JSON 往返
    let map = preset.to_json_map();
    let parsed = BrushPreset::from_json_value(&map);
    assert!(parsed.is_same_as(&preset));
    assert_eq!(parsed.blend_mode, CanvasLayerBlendMode::Overlay);

    // MRB-TEXT 1 往返
    let text_mrb = BrushPackageCodec::encode(&preset, None, None, None, None, None, true)
        .expect("encode mrb text");
    let decoded_text = BrushPackageCodec::decode(&text_mrb).expect("decode mrb text");
    assert!(decoded_text.preset.is_same_as(&preset));

    // MRB ZIP 往返
    let zip_mrb = BrushPackageCodec::encode(&preset, None, None, None, None, None, false)
        .expect("encode mrb zip");
    let decoded_zip = BrushPackageCodec::decode(&zip_mrb).expect("decode mrb zip");
    assert!(decoded_zip.preset.is_same_as(&preset));

    // 11 通道 BrushDynamics 编译与求值验证
    let dyn_compiled = preset.build_dynamics();
    assert!(dyn_compiled.spacing.enabled);
    assert!(dyn_compiled.scatter.enabled);
    assert!(dyn_compiled.hue.enabled);
    assert!(dyn_compiled.saturation.enabled);
    assert!(dyn_compiled.value.enabled);

    let info = StrokeSampleInfo {
        pressure: 0.5,
        drawing_speed: 0.5,
        fuzzy_dab: 1.0,
        ..StrokeSampleInfo::default()
    };
    let h_delta = dyn_compiled.eval_hue_delta(&info, preset.hue_jitter);
    assert!(h_delta > 0.0 && h_delta <= preset.hue_jitter + 1e-6);
}

#[test]
fn brush_preset_legacy_json_defaults_and_integer_blend_mode() {
    let legacy: serde_json::Map<String, Value> = serde_json::from_str(
        r#"{
            "id": "legacy_pen",
            "name": "Legacy Pen",
            "shape": 0,
            "spacing": 0.12,
            "blendMode": 1
        }"#,
    )
    .unwrap();
    let p = BrushPreset::from_json_value(&legacy);
    assert_eq!(p.blend_mode, CanvasLayerBlendMode::Multiply);
    assert!(!p.masked_brush_enabled);
    assert!((p.masked_brush_size_scale - 1.0).abs() < 1e-6);
    assert!(!p.pattern_enabled);
    assert_eq!(p.pattern_id, None);
    assert!((p.pattern_scale - 1.0).abs() < 1e-6);
    assert!((p.pattern_strength - 0.5).abs() < 1e-6);
    assert!(!p.spacing_dynamics_enabled);
    assert!(!p.scatter_dynamics_enabled);
    assert!(!p.color_dynamics_enabled);
    assert_eq!(p.hue_sensor, "fuzzyDab");
    assert_eq!(p.saturation_sensor, "fuzzyDab");
    assert_eq!(p.value_sensor, "fuzzyDab");
    assert!(!p.is_eraser);
    assert!(!p.smudge_enabled);
    assert!((p.smudge_rate - 0.5).abs() < 1e-6);
    assert!((p.color_rate - 0.5).abs() < 1e-6);
    assert!(!p.smudge_dulling);
    assert!(!p.smudge_overlay);
    assert_eq!(p.source_engine, None);
    assert_eq!(p.pack_id, None);
    assert_eq!(p.pack_name, None);
}

#[test]
fn brush_preset_smudge_eraser_and_mrb_gbr_gih_masked_roundtrip() {
    let preset = BrushPreset {
        id: "smudge_dual".to_string(),
        name: "Smudge Dual".to_string(),
        shape_id: Some("tip_hose".to_string()),
        masked_brush_enabled: true,
        masked_brush_shape_id: Some("tip_mask".to_string()),
        is_eraser: true,
        smudge_enabled: true,
        smudge_rate: 0.72,
        color_rate: 0.35,
        smudge_dulling: true,
        smudge_overlay: true,
        source_engine: Some("smudge".to_string()),
        pack_id: Some("classic_pack".to_string()),
        pack_name: Some("Classic Pack".to_string()),
        ..BrushPreset::default()
    }
    .sanitized();

    // Build synthetic 1-bpp .gbr + 2-frame .gih
    let make_gbr = |name: &str, px: &[u8]| {
        let mut nb = name.as_bytes().to_vec();
        nb.push(0);
        let hsize = 28 + nb.len() as u32;
        let mut out = Vec::new();
        out.extend_from_slice(&hsize.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(b"GIMP");
        out.extend_from_slice(&10u32.to_be_bytes());
        out.extend_from_slice(&nb);
        out.extend_from_slice(px);
        out
    };
    let gbr1 = make_gbr("f1", &[0, 128, 255, 64]);
    let gbr2 = make_gbr("f2", &[255, 255, 0, 0]);
    let mut gih = Vec::new();
    gih.extend_from_slice(b"TestHose\n2 ncells:2 sel0:pressure\n");
    gih.extend_from_slice(&gbr1);
    gih.extend_from_slice(&gbr2);

    // Roundtrip in both MRB-TEXT and MRB-ZIP
    for as_text in [true, false] {
        let encoded = BrushPackageCodec::encode_with_masked_shape(
            &preset,
            Some(&gih),
            Some("tip_hose.gih"),
            Some(BrushShapeFileType::Gih),
            Some(&gbr1),
            Some("tip_mask.gbr"),
            Some(BrushShapeFileType::Gbr),
            None,
            None,
            as_text,
        )
        .expect("encode mrb with gih + masked gbr");

        let decoded = BrushPackageCodec::decode(&encoded).expect("decode mrb");
        assert!(decoded.preset.is_same_as(&preset));
        assert!(decoded.preset.is_eraser);
        assert!(decoded.preset.smudge_enabled);
        assert!((decoded.preset.smudge_rate - 0.72).abs() < 1e-6);
        assert!((decoded.preset.color_rate - 0.35).abs() < 1e-6);
        assert!(decoded.preset.smudge_dulling);
        assert!(decoded.preset.smudge_overlay);
        assert_eq!(decoded.preset.source_engine.as_deref(), Some("smudge"));
        assert_eq!(decoded.preset.pack_id.as_deref(), Some("classic_pack"));
        assert_eq!(decoded.preset.pack_name.as_deref(), Some("Classic Pack"));
        assert_eq!(decoded.shape_type, Some(BrushShapeFileType::Gih));
        assert_eq!(decoded.shape_bytes.as_deref(), Some(gih.as_slice()));
        assert_eq!(decoded.masked_shape_type, Some(BrushShapeFileType::Gbr));
        assert_eq!(decoded.masked_shape_bytes.as_deref(), Some(gbr1.as_slice()));
    }

    // Rasterize GIH and verify multi-frame + selection mode
    let gih_raster = rasterize_brush_shape("tip_hose", &gih, BrushShapeFileType::Gih, None)
        .expect("rasterize gih");
    assert_eq!(gih_raster.width, 2);
    assert_eq!(gih_raster.height, 2);
    assert_eq!(gih_raster.alpha, vec![0, 128, 255, 64]);
    assert_eq!(gih_raster.extra_frames.len(), 1);
    assert_eq!(gih_raster.extra_frames[0].2, vec![255, 255, 0, 0]);
    assert_eq!(gih_raster.frame_selection_mode, 4); // Pressure

    // Rasterize opaque grayscale PNG -> must extract 255 - luma instead of all 255!
    let mut opaque_gray_png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut opaque_gray_png)
        .write_image(
            &[255, 255, 255, 255, 0, 0, 0, 255],
            2,
            1,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    let png_gray_raster =
        rasterize_brush_shape("gray_png", &opaque_gray_png, BrushShapeFileType::Png, None)
            .expect("rasterize opaque gray png");
    assert_eq!(png_gray_raster.alpha, vec![0, 255]);
    assert!(png_gray_raster.rgba.is_none());

    // Rasterize color RGBA PNG -> must preserve rgba
    let mut color_png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut color_png)
        .write_image(
            &[255, 0, 0, 200, 0, 0, 255, 100],
            2,
            1,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    let png_color_raster =
        rasterize_brush_shape("color_png", &color_png, BrushShapeFileType::Png, None)
            .expect("rasterize color png");
    assert_eq!(png_color_raster.alpha, vec![200, 100]);
    assert_eq!(png_color_raster.rgba, Some(vec![0xC8FF_0000, 0x6400_00FF]));
}

#[test]
fn clean_imported_brush_name_handles_krita_mypaint_and_sanitized_ids() {
    assert_eq!(
        clean_imported_brush_name("a)_Eraser_Circle"),
        "Eraser Circle"
    );
    assert_eq!(
        clean_imported_brush_name("j)_WaterC_Basic_Lines-Dry"),
        "Watercolor Basic Lines-Dry"
    );
    assert_eq!(
        clean_imported_brush_name("m)_RGBA_01_Thick-dry"),
        "RGBA 01 Thick-dry"
    );
    assert_eq!(
        clean_imported_brush_name("c)_Pencil_1_Sketch_(mypaint)"),
        "Pencil 1 Sketch"
    );
    assert_eq!(
        clean_imported_brush_name("a__Eraser_Circle"),
        "Eraser Circle"
    );
    assert_eq!(
        clean_imported_brush_name("c__Pencil_1_Sketch__mypaint_"),
        "Pencil 1 Sketch"
    );
    assert_eq!(
        clean_imported_brush_name("01)_FX_Glow_Add.kpp"),
        "FX Glow Add"
    );
    assert_eq!(
        clean_imported_brush_name("1)_2B_Wet-Dry (mypaint).myb"),
        "2B Wet-Dry"
    );
    assert_eq!(clean_imported_brush_name("   "), "   ");
}

#[test]
fn pack_brush_localization_table_matches_raw_sanitized_and_cleaned_keys_across_five_locales() {
    let json = br#"{
      "schema_version": 1,
      "brushes": {
        "a)_Eraser_Circle": {
          "zh-Hans": "\u5706\u5f62\u6a61\u76ae\u64e6",
          "zh-Hant": "\u5713\u5f62\u6a61\u76ae\u64e6",
          "en": "Circle Eraser",
          "ja": "\u5186\u5f62\u6d88\u3057\u30b4\u30e0",
          "ko": "\uc6d0\ud615 \uc9c0\uc6b0\uac1c"
        },
        "c)_Pencil_1_Sketch_(mypaint)": {
          "zh-Hans": "\u7d20\u63cf\u94c5\u7b14 1",
          "en": "Sketch Pencil 1"
        },
        "j)_WaterC_Basic_Lines-Dry": {
          "zh-Hans": "\u6c34\u5f69\u5e72\u7ebf",
          "en": "Watercolor Dry Lines",
          "ja": "\u6c34\u5f69\u30c9\u30e9\u30a4\u30e9\u30a4\u30f3"
        }
      }
    }"#;
    let table = PackBrushLocalizationTable::from_json_bytes(json).expect("parse pack lang");
    assert_eq!(table.len(), 3);

    // 5-locale exact match on raw key
    assert_eq!(
        table.resolve("a)_Eraser_Circle", "zh-Hans"),
        Some("圆形橡皮擦")
    );
    assert_eq!(
        table.resolve("a)_Eraser_Circle", "zh-Hant"),
        Some("圓形橡皮擦")
    );
    assert_eq!(
        table.resolve("a)_Eraser_Circle", "en"),
        Some("Circle Eraser")
    );
    assert_eq!(
        table.resolve("a)_Eraser_Circle", "ja"),
        Some("円形消しゴム")
    );
    assert_eq!(table.resolve("a)_Eraser_Circle", "ko"), Some("원형 지우개"));

    // Sanitized ID match (legacy installed .mrb on disk)
    assert_eq!(
        table.resolve("a__Eraser_Circle", "zh-Hans"),
        Some("圆形橡皮擦")
    );
    assert_eq!(
        table.resolve("a__Eraser_Circle", "en"),
        Some("Circle Eraser")
    );
    assert_eq!(
        table.resolve("c__Pencil_1_Sketch__mypaint_", "zh-Hans"),
        Some("素描铅笔 1")
    );
    // Fallback chain: zh-Hant -> zh-Hans, ja/ko -> en
    assert_eq!(
        table.resolve("c__Pencil_1_Sketch__mypaint_", "zh-Hant"),
        Some("素描铅笔 1")
    );
    assert_eq!(
        table.resolve("c__Pencil_1_Sketch__mypaint_", "ja"),
        Some("Sketch Pencil 1")
    );
    assert_eq!(
        table.resolve("c__Pencil_1_Sketch__mypaint_", "ko"),
        Some("Sketch Pencil 1")
    );

    // Cleaned key match (new kpp/myb import where preset.name is cleaned)
    assert_eq!(
        table.resolve("Watercolor Basic Lines-Dry", "ja"),
        Some("水彩ドライライン")
    );
    assert_eq!(
        table.resolve("Watercolor Basic Lines-Dry", "zh-Hans"),
        Some("水彩干线")
    );
    assert_eq!(table.resolve("Eraser Circle", "ko"), Some("원형 지우개"));

    // Integration with BrushLibrary::display_name_for + live locale switching
    let temp_dir =
        std::env::temp_dir().join(format!("misarin_pack_loc_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    let mut lib = BrushLibrary::load(
        Path::new("/nonexistent_builtin_brushes"),
        Path::new("/nonexistent_builtin_shapes"),
        Some(&temp_dir),
    )
    .expect("load fallback brush lib");
    lib.set_pack_localizations("classic-collection-brushes", table);

    // Legacy preset on disk with sanitized raw name/id
    let legacy_preset = BrushPreset {
        id: "a__Eraser_Circle".to_string(),
        name: "a__Eraser_Circle".to_string(),
        pack_id: Some("classic-collection-brushes".to_string()),
        ..BrushPreset::default()
    };
    assert_eq!(
        lib.display_name_for(&legacy_preset, "zh-Hans"),
        "圆形橡皮擦"
    );
    assert_eq!(
        lib.display_name_for(&legacy_preset, "zh-Hant"),
        "圓形橡皮擦"
    );
    assert_eq!(lib.display_name_for(&legacy_preset, "en"), "Circle Eraser");
    assert_eq!(lib.display_name_for(&legacy_preset, "ja"), "円形消しゴム");
    assert_eq!(lib.display_name_for(&legacy_preset, "ko"), "원형 지우개");
    assert!(lib.is_name_localized(&legacy_preset, "en"));

    // Pack preset missing from table -> automatically cleaned instead of raw Krita ID
    let unlisted_pack_preset = BrushPreset {
        id: "m__RGBA_01_Thick-dry".to_string(),
        name: "m)_RGBA_01_Thick-dry".to_string(),
        pack_id: Some("classic-collection-brushes".to_string()),
        ..BrushPreset::default()
    };
    assert_eq!(
        lib.display_name_for(&unlisted_pack_preset, "en"),
        "RGBA 01 Thick-dry"
    );

    // Standalone raw Krita/MyPaint brush (no pack_id) -> cleaned
    let standalone_raw = BrushPreset {
        id: "c__Pencil_1_Sketch__mypaint_".to_string(),
        name: "c)_Pencil_1_Sketch_(mypaint)".to_string(),
        pack_id: None,
        ..BrushPreset::default()
    };
    assert_eq!(
        lib.display_name_for(&standalone_raw, "en"),
        "Pencil 1 Sketch"
    );

    // Builtin preset whose name was previously saved as localized default name still switches language
    let mut builtin_saved_zh = BrushPreset {
        id: "pencil".to_string(),
        name: "铅笔".to_string(),
        ..BrushPreset::default()
    };
    lib.sources.insert(
        "pencil".to_string(),
        BrushSource::BuiltIn(PathBuf::from("pencil.mrb")),
    );
    assert_eq!(lib.display_name_for(&builtin_saved_zh, "en"), "Pencil");
    assert_eq!(lib.display_name_for(&builtin_saved_zh, "ja"), "鉛筆");
    assert_eq!(lib.display_name_for(&builtin_saved_zh, "ko"), "연필");
    // User-renamed builtin preset keeps custom name
    builtin_saved_zh.name = "My Favorite Pencil".to_string();
    assert_eq!(
        lib.display_name_for(&builtin_saved_zh, "zh-Hans"),
        "My Favorite Pencil"
    );

    lib.clear_pack_localizations();
    assert_eq!(
        lib.display_name_for(&legacy_preset, "zh-Hans"),
        "Eraser Circle"
    );
    let _ = std::fs::remove_dir_all(&temp_dir);
}
