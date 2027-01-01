use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;

use misa_rin_formats::brush_library::{
    BrushLibrary, BrushLocalizationTable, BrushPackageCodec, BrushPreset, BrushShape,
    BrushShapeFileType, BrushShapeLibrary, DEFAULT_BUILTIN_BRUSH_FILES, convert_abr_bytes_to_mrb,
    rasterize_brush_shape,
};
use misa_rin_formats::color_range::{
    count_layer_colors, count_unique_colors_rgba, reduce_color_range,
};
use misa_rin_formats::export::{
    BitmapFormat, ExportMode, ExportOptions, ResampleFilter, apply_edge_softening_rgba,
    decode_bitmap_image, decode_bitmap_or_svg, encode_png_rgba, encode_webp_rgba, export_document,
    export_to_svg, import_image_as_document, rasterize_svg, resize_rgba,
};
use misa_rin_formats::palette::{
    PaletteColor, PaletteFormat, build_gradient_palette_from_primary,
    default_builtin_palette_library, export_palette, extract_palette_from_rgba, import_palette,
    parse_palette_library_json, serialize_palette_library_json,
};
use misa_rin_formats::preferences::{
    AppPreferences, BucketSwallowColorLineMode, COLOR_LINE_PRESETS, EncloseFillPreferences,
    EncloseMode, LocaleOverride, PREFERENCES_V45_BYTE_LEN, PREFERENCES_V52_BYTE_LEN,
    PREFERENCES_V60_MIN_BYTE_LEN, PREFERENCES_VERSION, PenStrokeSliderRange, ShapeOriginPreference,
    SprayMode, StrokePressureProfile, ThemeMode, WorkspaceLayoutPreference,
};
use misa_rin_formats::project_store::{ProjectStore, RecentProjectsIndex};
use misa_rin_formats::psd_export::{export_psd_bytes, import_psd_bytes};
use misa_rin_formats::rin::{
    self, CanvasCreationLogic, CanvasLayerBlendMode, CanvasLayerData, CanvasSettings,
    CanvasTextAlign, CanvasTextData, CanvasTextOrientation, PerspectiveGuideMode,
    PerspectiveGuideState, PointF, ProjectDocument, RIN_MAGIC,
};
use misa_rin_formats::sai2::{
    SAI2_MAGIC, Sai2Codec, Sai2LayerData, export_sai2_bytes, import_sai2_bytes,
};

fn workspace_assets_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("assets")
}

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misa_rin_formats_test_{tag}_{}_{}",
        std::process::id(),
        rin::now_micros()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

// =========================================================================
// 1. .rin v4-v10 原生工程编解码 & decode_summary
// =========================================================================

#[test]
fn rin_v10_full_roundtrip_and_summary() {
    let mut bg = CanvasLayerData::new("layer_bg", "背景层");
    bg.fill_color = Some(0xFFFF_F8EE);

    // 带偏移量与可压缩位图的图层
    let mut paint = CanvasLayerData::new("layer_paint", "线稿 & 上色");
    paint.opacity = 0.75;
    paint.locked = true;
    paint.clipping_mask = true;
    paint.blend_mode = CanvasLayerBlendMode::Multiply;
    let w = 32u32;
    let h = 16u32;
    let mut bmp = vec![0u8; (w * h * 4) as usize];
    for (i, px) in bmp.chunks_exact_mut(4).enumerate() {
        px[0] = (i % 256) as u8;
        px[1] = 120;
        px[2] = 200;
        px[3] = 255;
    }
    paint.bitmap = Some(bmp.clone());
    paint.bitmap_width = Some(w);
    paint.bitmap_height = Some(h);
    paint.bitmap_left = Some(-5);
    paint.bitmap_top = Some(12);

    // 文本层 1（全字段，含 v10 样式、旋转、区域高度）
    let mut text_layer = CanvasLayerData::new("layer_text", "标题文字");
    text_layer.visible = false;
    text_layer.blend_mode = CanvasLayerBlendMode::Overlay;
    text_layer.text = Some(CanvasTextData {
        text: "你好 MisaRin2!".to_string(),
        origin_x: 42.5,
        origin_y: 88.25,
        font_size: 36.0,
        font_family: "PingFang SC".to_string(),
        color: 0xFF11_2233,
        line_height: 1.4,
        letter_spacing: 2.5,
        max_width: Some(640.0),
        align: CanvasTextAlign::Center,
        orientation: CanvasTextOrientation::Vertical,
        antialias: true,
        stroke_enabled: true,
        stroke_width: 3.5,
        stroke_color: 0xFFFF_AA00,
        bold: true,
        italic: true,
        underline: true,
        strikethrough: true,
        rotation_deg: -18.75,
        box_height: Some(420.5),
    });

    // 文本层 2（box_height = None，仅部分样式开启）
    let mut text_layer2 = CanvasLayerData::new("layer_text_2", "副标题");
    text_layer2.text = Some(CanvasTextData {
        text: "Subtitle".to_string(),
        origin_x: 10.0,
        origin_y: 20.0,
        font_size: 24.0,
        font_family: "Helvetica".to_string(),
        color: 0xFF00_0000,
        line_height: 1.2,
        letter_spacing: 0.0,
        max_width: None,
        align: CanvasTextAlign::Left,
        orientation: CanvasTextOrientation::Horizontal,
        antialias: false,
        stroke_enabled: false,
        stroke_width: 1.0,
        stroke_color: 0xFFFF_FFFF,
        bold: false,
        italic: true,
        underline: false,
        strikethrough: true,
        rotation_deg: 45.0,
        box_height: None,
    });

    let guide = PerspectiveGuideState {
        mode: PerspectiveGuideMode::ThreePoint,
        enabled: true,
        visible: true,
        horizon_y: 540.0,
        vp1: PointF::new(100.0, 540.0),
        vp2: Some(PointF::new(1820.0, 540.0)),
        vp3: Some(PointF::new(960.0, -400.0)),
        snap_angle_tolerance_degrees: 12.5,
    };

    let preview = vec![0x89, 0x50, 0x4E, 0x47, 1, 2, 3, 4, 5, 6, 7, 8];

    let doc = ProjectDocument {
        id: "proj_001".to_string(),
        name: "测试工程_v10".to_string(),
        settings: CanvasSettings {
            width: 1920.0,
            height: 1080.0,
            background_color: 0xFFFF_FFFF,
            creation_logic: CanvasCreationLogic::MultiThread,
        },
        created_at_micros: 1_700_000_000_000_123,
        updated_at_micros: 1_700_000_100_000_456,
        layers: vec![bg, paint, text_layer, text_layer2],
        preview_bytes: Some(preview.clone()),
        path: Some("/tmp/test.rin".to_string()),
        perspective_guide: Some(guide.clone()),
        timelapse_bundle: None,
    };

    let encoded = rin::encode(&doc).expect("encode .rin v10");
    assert_eq!(&encoded[..7], RIN_MAGIC);
    assert_eq!(u16::from_be_bytes([encoded[7], encoded[8]]), 10);

    let decoded =
        rin::decode(&encoded, Some("/tmp/test.rin".to_string())).expect("decode .rin v10");
    assert_eq!(decoded.id, doc.id);
    assert_eq!(decoded.name, doc.name);
    assert_eq!(decoded.created_at_micros, doc.created_at_micros);
    assert_eq!(decoded.updated_at_micros, doc.updated_at_micros);
    assert_eq!(decoded.settings, doc.settings);
    assert_eq!(decoded.layers.len(), 4);
    assert_eq!(decoded.layers[0].fill_color, Some(0xFFFF_F8EE));
    assert_eq!(decoded.layers[1].bitmap_left, Some(-5));
    assert_eq!(decoded.layers[1].bitmap_top, Some(12));
    assert_eq!(decoded.layers[1].bitmap.as_deref(), Some(bmp.as_slice()));
    assert_eq!(decoded.layers[1].blend_mode, CanvasLayerBlendMode::Multiply);
    assert!(decoded.layers[1].clipping_mask);
    assert!(decoded.layers[1].locked);
    assert_eq!(decoded.layers[2].text, doc.layers[2].text);
    assert_eq!(decoded.layers[3].text, doc.layers[3].text);
    assert_eq!(decoded.perspective_guide, Some(guide));
    assert_eq!(decoded.preview_bytes, Some(preview.clone()));

    let summary =
        rin::decode_summary(&encoded, "/tmp/test.rin", Some(1_700_000_200_000_000)).unwrap();
    assert_eq!(summary.id, doc.id);
    assert_eq!(summary.name, doc.name);
    assert_eq!(summary.updated_at_micros, doc.updated_at_micros);
    assert_eq!(summary.last_opened_micros, 1_700_000_200_000_000);
    assert_eq!(summary.preview_bytes, Some(preview));
}

#[test]
fn rin_v9_legacy_text_decode_compatibility() {
    // 手工构造 .rin v9 字节流（含文本层，不含 v10 flags/box_height/rotation_deg）
    let mut buf = Vec::new();
    buf.extend_from_slice(RIN_MAGIC);
    buf.extend_from_slice(&9u16.to_be_bytes());
    let write_str = |b: &mut Vec<u8>, s: &str| {
        b.extend_from_slice(&(s.len() as u32).to_be_bytes());
        b.extend_from_slice(s.as_bytes());
    };
    write_str(&mut buf, "v9_id");
    write_str(&mut buf, "v9文本工程");
    buf.extend_from_slice(&1000i64.to_be_bytes());
    buf.extend_from_slice(&2000i64.to_be_bytes());
    buf.extend_from_slice(&800.0f32.to_be_bytes());
    buf.extend_from_slice(&600.0f32.to_be_bytes());
    buf.extend_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
    buf.push(0); // creation_logic = MultiThread

    // 1 layer with v9 text block
    buf.extend_from_slice(&1u32.to_be_bytes());
    write_str(&mut buf, "l_text");
    write_str(&mut buf, "旧文本图层");
    buf.push(1); // visible
    buf.extend_from_slice(&1.0f32.to_be_bytes());
    buf.push(0); // locked
    buf.push(0); // clipping
    buf.push(0); // blend normal
    buf.push(0); // no fill
    buf.push(0); // no bitmap
    buf.push(1); // has text (v9 layout)
    buf.extend_from_slice(&12.5f32.to_be_bytes()); // origin_x
    buf.extend_from_slice(&34.0f32.to_be_bytes()); // origin_y
    buf.extend_from_slice(&28.0f32.to_be_bytes()); // font_size
    buf.extend_from_slice(&1.3f32.to_be_bytes()); // line_height
    buf.extend_from_slice(&1.5f32.to_be_bytes()); // letter_spacing
    buf.push(1); // has max_width
    buf.extend_from_slice(&320.0f32.to_be_bytes()); // max_width
    buf.push(2); // align = Center
    buf.push(1); // orientation = Vertical
    buf.push(1); // antialias
    buf.push(1); // stroke_enabled
    buf.extend_from_slice(&2.0f32.to_be_bytes()); // stroke_width
    buf.extend_from_slice(&0xFF22_3344u32.to_be_bytes()); // color
    buf.extend_from_slice(&0xFFFF_FFFFu32.to_be_bytes()); // stroke_color
    write_str(&mut buf, "PingFang SC"); // font_family
    write_str(&mut buf, "旧版本文字"); // text

    // perspective guide (v9): none
    buf.push(0);
    // preview: raw 4 bytes
    buf.push(1);
    buf.push(0); // raw
    buf.extend_from_slice(&4u32.to_be_bytes());
    buf.extend_from_slice(&[9, 8, 7, 6]);

    let decoded = rin::decode(&buf, Some("/tmp/v9.rin".to_string())).expect("decode v9");
    assert_eq!(decoded.id, "v9_id");
    assert_eq!(decoded.layers.len(), 1);
    let txt = decoded.layers[0].text.as_ref().expect("text block");
    assert_eq!(txt.text, "旧版本文字");
    assert_eq!(txt.origin_x, 12.5);
    assert_eq!(txt.origin_y, 34.0);
    assert_eq!(txt.max_width, Some(320.0));
    assert_eq!(txt.align, CanvasTextAlign::Center);
    assert_eq!(txt.orientation, CanvasTextOrientation::Vertical);
    assert!(!txt.bold);
    assert!(!txt.italic);
    assert!(!txt.underline);
    assert!(!txt.strikethrough);
    assert_eq!(txt.rotation_deg, 0.0);
    assert_eq!(txt.box_height, None);
    assert_eq!(decoded.preview_bytes.as_deref(), Some(&[9, 8, 7, 6][..]));

    let summary = rin::decode_summary(&buf, "/tmp/v9.rin", None).expect("decode_summary v9");
    assert_eq!(summary.id, "v9_id");
    assert_eq!(summary.preview_bytes.as_deref(), Some(&[9, 8, 7, 6][..]));

    // serde 向后兼容（JSON 缺失 v10 新增字段时自动回填默认值）
    let legacy_json = r#"{
        "text": "hello",
        "origin_x": 1.0,
        "origin_y": 2.0,
        "font_size": 20.0,
        "font_family": "",
        "color": 4278190080,
        "line_height": 1.2,
        "letter_spacing": 0.0,
        "max_width": null,
        "align": "Left",
        "orientation": "Horizontal",
        "antialias": true,
        "stroke_enabled": false,
        "stroke_width": 1.0,
        "stroke_color": 4278190080
    }"#;
    let parsed: CanvasTextData = serde_json::from_str(legacy_json).expect("legacy json decode");
    assert!(!parsed.bold);
    assert!(!parsed.italic);
    assert!(!parsed.underline);
    assert!(!parsed.strikethrough);
    assert_eq!(parsed.rotation_deg, 0.0);
    assert_eq!(parsed.box_height, None);
}

#[test]
fn rin_v4_legacy_decode_compatibility() {
    // 手工构造最小 v4 格式（无 creation_logic、无 bitmap left/top、无 text、无 perspective_guide）
    let mut buf = Vec::new();
    buf.extend_from_slice(RIN_MAGIC);
    buf.extend_from_slice(&4u16.to_be_bytes());
    let write_str = |b: &mut Vec<u8>, s: &str| {
        b.extend_from_slice(&(s.len() as u32).to_be_bytes());
        b.extend_from_slice(s.as_bytes());
    };
    write_str(&mut buf, "v4_id");
    write_str(&mut buf, "旧工程");
    buf.extend_from_slice(&1000i64.to_be_bytes());
    buf.extend_from_slice(&2000i64.to_be_bytes());
    buf.extend_from_slice(&640.0f32.to_be_bytes());
    buf.extend_from_slice(&480.0f32.to_be_bytes());
    buf.extend_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
    // 1 layer
    buf.extend_from_slice(&1u32.to_be_bytes());
    write_str(&mut buf, "l1");
    write_str(&mut buf, "Layer 1");
    buf.push(1); // visible
    buf.extend_from_slice(&1.0f32.to_be_bytes());
    buf.push(0); // locked
    buf.push(0); // clipping
    buf.push(0); // normal
    buf.push(0); // no fill
    buf.push(1); // has bitmap (v4: no left/top)
    buf.extend_from_slice(&1u32.to_be_bytes()); // w=1
    buf.extend_from_slice(&1u32.to_be_bytes()); // h=1
    buf.push(0); // raw
    buf.extend_from_slice(&4u32.to_be_bytes());
    buf.extend_from_slice(&[255, 0, 0, 255]);
    buf.push(0); // no preview

    let decoded = rin::decode(&buf, None).expect("decode v4");
    assert_eq!(decoded.id, "v4_id");
    assert_eq!(decoded.settings.width, 640.0);
    assert_eq!(decoded.layers.len(), 1);
    assert_eq!(decoded.layers[0].bitmap_left, Some(0));
    assert_eq!(
        decoded.layers[0].bitmap.as_deref(),
        Some(&[255, 0, 0, 255][..])
    );
    assert!(decoded.perspective_guide.is_some());
}

// =========================================================================
// 2. ProjectStore 项目管理、自动保存清理与最近项目索引
// =========================================================================

#[test]
fn project_store_save_list_recent_cleanup_and_batch_delete() {
    let root = temp_test_dir("project_store");
    let store = ProjectStore::new(&root).expect("init ProjectStore");

    let doc1 = ProjectDocument::new_project(CanvasSettings::default(), "画作 Alpha");
    let doc2 = ProjectDocument::new_project(CanvasSettings::default(), "画作 Beta");
    let saved1 = store.save_document(&doc1).expect("save doc1");
    let saved2 = store.save_document(&doc2).expect("save doc2");

    let p1 = PathBuf::from(saved1.path.as_ref().unwrap());
    let p2 = PathBuf::from(saved2.path.as_ref().unwrap());
    assert!(p1.exists() && p2.exists());

    let loaded1 = store.load_document(&p1).expect("load doc1");
    assert_eq!(loaded1.name, "画作 Alpha");

    let stored = store.list_stored_projects().expect("list stored");
    assert_eq!(stored.len(), 2);

    // 最近项目索引包含两条记录，且失效条目能被自动清理
    let recent_idx = RecentProjectsIndex::new(&root);
    recent_idx.touch("/nonexistent/stale_project.rin").unwrap();
    let recent = store.list_recent_projects().expect("list recent");
    assert_eq!(recent.len(), 2);
    assert!(
        recent_idx
            .entries()
            .iter()
            .all(|e| e.path != "/nonexistent/stale_project.rin")
    );

    // 按字节阈值清理（保护 p2，仅删 p1）
    let p2_size = fs::metadata(&p2).unwrap().len();
    let report = store
        .cleanup_autosaves_by_threshold_bytes(p2_size, &[p2.as_path()])
        .expect("cleanup");
    assert_eq!(report.deleted_paths, vec![p1.clone()]);
    assert!(!p1.exists());
    assert!(p2.exists());

    // 批量删除剩余
    let deleted = store.delete_projects(&[p2.clone()]).expect("batch delete");
    assert_eq!(deleted, 1);
    assert_eq!(store.autosave_directory_size_bytes(), 0);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn project_store_relocates_ios_rotated_container_paths_and_recovers_cleared_index() {
    let base = temp_test_dir("project_store_ios_relocate");
    let container_new = base
        .join("Containers")
        .join("Data")
        .join("Application")
        .join("NEW-UUID-2222");
    let project_root = container_new.join("Documents").join("Projects");
    let store = ProjectStore::new(&project_root).expect("init ProjectStore");

    let doc1 = ProjectDocument::new_project(CanvasSettings::default(), "插画一");
    let saved1 = store.save_document(&doc1).expect("save doc1");
    let saved1_path = PathBuf::from(saved1.path.as_ref().unwrap());
    let file_name = saved1_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    // 1. 新写入的容器内路径应已归一化为相对路径
    let stored_entries = store.recent_index().entries();
    assert_eq!(stored_entries.len(), 1);
    assert_eq!(stored_entries[0].path, format!("autosaves/{file_name}"));

    // 2. 模拟旧版写入带旧 iOS 容器 UUID 的绝对路径，验证重定位成功且自动重写为相对路径
    let stale_ios_path = format!(
        "/private/var/mobile/Containers/Data/Application/OLD-UUID-1111/Documents/Projects/autosaves/{file_name}"
    );
    let legacy_json =
        format!(r#"[{{"path":"{stale_ios_path}","lastOpened":"2026-12-27T18:36:43.264337Z"}}]"#);
    fs::write(store.recent_index().index_file_path(), legacy_json).unwrap();

    let recents = store.list_recent_projects().expect("relocate recent");
    assert_eq!(recents.len(), 1);
    assert_eq!(recents[0].name, "插画一");
    assert_eq!(PathBuf::from(&recents[0].path), saved1_path);
    assert_eq!(
        store.recent_index().entries()[0].path,
        format!("autosaves/{file_name}")
    );

    // 3. 模拟此前已被旧版清空成 `[]` 的 recent_projects.json，验证磁盘上的已有工程可自动恢复
    fs::write(store.recent_index().index_file_path(), "[]").unwrap();
    let recovered = store.list_recent_projects().expect("recover recent");
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].name, "插画一");
    assert_eq!(store.recent_index().entries().len(), 1);

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn project_store_migrates_legacy_ios_root_preserving_timestamps() {
    let base = temp_test_dir("project_store_legacy_migrate");
    let legacy_root = base.join("Library/Application Support/com.misarin.studio/projects");
    let new_root = base.join("Documents/Projects");

    let legacy_store = ProjectStore::new(&legacy_root).expect("legacy store");
    let doc = ProjectDocument::new_project(CanvasSettings::default(), "早期作品");
    let saved = legacy_store.save_document(&doc).expect("save legacy");
    let file_name = std::path::Path::new(saved.path.as_ref().unwrap())
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    let new_store = ProjectStore::new(&new_root).expect("new store");
    new_store.migrate_legacy_root(&legacy_root);

    let migrated_path = new_store.autosave_dir().join(&file_name);
    assert!(
        migrated_path.is_file(),
        "legacy .rin should be migrated to new autosaves dir"
    );
    let recents = new_store.list_recent_projects().expect("list migrated");
    assert_eq!(recents.len(), 1);
    assert_eq!(recents[0].name, "早期作品");
    assert_eq!(PathBuf::from(&recents[0].path), migrated_path);

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn project_store_structured_rin_naming_and_collision_numbering() {
    use misa_rin_formats::project_store::{
        format_timestamp_yyyymmdd_hhmm, is_default_untitled_title, is_legacy_gibberish_rin_stem,
        sanitize_file_stem, suggest_document_file_name,
    };

    let root = temp_test_dir("project_store_structured_naming");
    let store = ProjectStore::new(&root).expect("init ProjectStore");

    // 1. 用户自定义中文标题：保留中文原文，不再加十六进制 ID 前缀，也不再被折成下划线
    let mut custom1 = ProjectDocument::new_project(CanvasSettings::default(), "角色草稿");
    let saved1 = store.save_document(&custom1).expect("save custom1");
    let p1 = PathBuf::from(saved1.path.as_ref().unwrap());
    assert_eq!(p1.file_name().unwrap().to_string_lossy(), "角色草稿.rin");

    // 2. 同一文档再次以 path=None 自动保存：命中相同 doc.id，原位更新，不会无休止生成 _2/_3
    custom1.path = None;
    let saved1_again = store
        .save_document(&custom1)
        .expect("autosave custom1 again");
    assert_eq!(
        PathBuf::from(saved1_again.path.as_ref().unwrap()),
        p1,
        "repeated autosave of the same document id should update in place"
    );

    // 3. 另一个不同 doc.id 但同名画布：自动递增序号 _2、_3
    let custom2 = ProjectDocument::new_project(CanvasSettings::default(), "角色草稿");
    let custom3 = ProjectDocument::new_project(CanvasSettings::default(), "角色草稿");
    let saved2 = store.save_document(&custom2).expect("save custom2");
    let saved3 = store.save_document(&custom3).expect("save custom3");
    assert_eq!(
        PathBuf::from(saved2.path.as_ref().unwrap())
            .file_name()
            .unwrap()
            .to_string_lossy(),
        "角色草稿_2.rin"
    );
    assert_eq!(
        PathBuf::from(saved3.path.as_ref().unwrap())
            .file_name()
            .unwrap()
            .to_string_lossy(),
        "角色草稿_3.rin"
    );

    // 4. 默认未命名画布：紧凑标题 + 本地时间戳 YYYYMMDD_HHMM，重名同样自动递增序号
    let mut untitled1 = ProjectDocument::new_project(CanvasSettings::default(), "未命名画布 1");
    untitled1.created_at_micros = 1_798_502_640_000_000;
    let expected_stamp = format_timestamp_yyyymmdd_hhmm(untitled1.created_at_micros);
    let saved_u1 = store.save_document(&untitled1).expect("save untitled1");
    assert_eq!(
        PathBuf::from(saved_u1.path.as_ref().unwrap())
            .file_name()
            .unwrap()
            .to_string_lossy(),
        format!("未命名画布1_{expected_stamp}.rin")
    );
    let mut untitled2 = ProjectDocument::new_project(CanvasSettings::default(), "未命名画布 1");
    untitled2.created_at_micros = untitled1.created_at_micros;
    let saved_u2 = store.save_document(&untitled2).expect("save untitled2");
    assert_eq!(
        PathBuf::from(saved_u2.path.as_ref().unwrap())
            .file_name()
            .unwrap()
            .to_string_lossy(),
        format!("未命名画布1_{expected_stamp}_2.rin")
    );

    // 5. 非法文件系统字符过滤与旧乱码检测
    assert_eq!(
        sanitize_file_stem("角色:草稿/v1?*最终"),
        "角色_草稿_v1_最终"
    );
    assert_eq!(sanitize_file_stem("CON"), "CON_file");
    assert!(is_default_untitled_title("未命名画布 1"));
    assert!(is_default_untitled_title("Untitled Canvas 2"));
    assert!(is_default_untitled_title("名称未設定キャンバス 1"));
    assert!(!is_default_untitled_title("未命名画布 角色设计"));

    assert!(is_legacy_gibberish_rin_stem("648b7c12a9e04-71f3a2c9__1"));
    assert!(is_legacy_gibberish_rin_stem("648b7c12a9e04-71f3a2c9__"));
    assert!(is_legacy_gibberish_rin_stem(
        "648b7c12a9e04-71f3a2c9_project"
    ));
    assert!(!is_legacy_gibberish_rin_stem("未命名画布1_20261229_0804"));
    assert!(!is_legacy_gibberish_rin_stem("20261229-0804_草稿"));

    // 6. 旧版乱码命名与旧版硬编码 project.rin 在「另存为」与导出时自动重算为规范建议名
    assert_eq!(
        suggest_document_file_name(
            "角色草稿",
            Some("648b7c12a9e04-71f3a2c9__"),
            untitled1.created_at_micros,
            "rin",
        ),
        "角色草稿.rin"
    );
    assert_eq!(
        suggest_document_file_name(
            "未命名画布 1",
            Some("648b7c12a9e04-71f3a2c9__1"),
            untitled1.created_at_micros,
            "rin",
        ),
        format!("未命名画布1_{expected_stamp}.rin")
    );
    assert_eq!(
        suggest_document_file_name(
            "角色草稿",
            Some("project"),
            untitled1.created_at_micros,
            "psd",
        ),
        "角色草稿.psd"
    );
    assert_eq!(
        suggest_document_file_name(
            "未命名画布 1",
            Some("小樱立绘_v2"),
            untitled1.created_at_micros,
            "webp",
        ),
        "小樱立绘_v2.webp"
    );

    let _ = fs::remove_dir_all(&root);
}

// =========================================================================
// 3. .sai2 完整导入与导出往返
// =========================================================================

#[test]
fn sai2_dpcm_and_multilayer_roundtrip() {
    let width = 64u32;
    let height = 64u32;

    // 32x32 实色分块测试：四个象限不同颜色，便于验证 lpix 分块精度和 intg DPCM 无损性
    let mut layer1_rgba = vec![0u8; (width * height * 4) as usize];
    let mut layer2_rgba = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            let (r, g, b) = match (x < 32, y < 32) {
                (true, true) => (220, 40, 40),
                (false, true) => (40, 200, 60),
                (true, false) => (40, 80, 230),
                (false, false) => (240, 210, 50),
            };
            layer1_rgba[idx] = r;
            layer1_rgba[idx + 1] = g;
            layer1_rgba[idx + 2] = b;
            layer1_rgba[idx + 3] = 255;

            layer2_rgba[idx] = 100;
            layer2_rgba[idx + 1] = 150;
            layer2_rgba[idx + 2] = 200;
            layer2_rgba[idx + 3] = 255;
        }
    }

    // 1. intg DPCM 4 通道无损往返
    let single_sai2 =
        Sai2Codec::encode_from_rgba(&layer1_rgba, width, height, true, 0x00FF_FFFF, "norm")
            .expect("encode sai2 single");
    assert_eq!(&single_sai2[..16], SAI2_MAGIC);
    let decoded_single = Sai2Codec::decode_from_bytes(&single_sai2).expect("decode sai2 single");
    assert_eq!(decoded_single.width, width);
    assert_eq!(decoded_single.height, height);
    assert_eq!(decoded_single.rgba_bytes, layer1_rgba);

    // 2. 多图层 ProjectDocument 导出与回读
    let mut l1 = CanvasLayerData::new("l1", "底层背景");
    l1.bitmap = Some(layer1_rgba.clone());
    l1.bitmap_width = Some(width);
    l1.bitmap_height = Some(height);
    l1.bitmap_left = Some(0);
    l1.bitmap_top = Some(0);

    let mut l2 = CanvasLayerData::new("l2", "正片叠底阴影");
    l2.opacity = 0.6;
    l2.blend_mode = CanvasLayerBlendMode::Multiply;
    l2.clipping_mask = true;
    l2.visible = true;
    l2.bitmap = Some(layer2_rgba);
    l2.bitmap_width = Some(width);
    l2.bitmap_height = Some(height);
    l2.bitmap_left = Some(0);
    l2.bitmap_top = Some(0);

    let doc = ProjectDocument {
        id: "sai_proj".into(),
        name: "SAI2测试".into(),
        settings: CanvasSettings {
            width: width as f32,
            height: height as f32,
            background_color: 0xFFFF_FFFF,
            creation_logic: CanvasCreationLogic::MultiThread,
        },
        created_at_micros: 0,
        updated_at_micros: 0,
        layers: vec![l1, l2],
        preview_bytes: None,
        path: None,
        perspective_guide: None,
        timelapse_bundle: None,
    };

    let sai2_bytes = export_sai2_bytes(&doc).expect("export sai2");
    let imported = import_sai2_bytes(&sai2_bytes, Some("导入SAI2")).expect("import sai2");
    assert_eq!(imported.layers.len(), 2);
    assert_eq!(imported.layers[0].name, "底层背景");
    assert_eq!(imported.layers[1].name, "正片叠底阴影");
    assert_eq!(
        imported.layers[1].blend_mode,
        CanvasLayerBlendMode::Multiply
    );
    assert!(imported.layers[1].clipping_mask);
    assert!((imported.layers[1].opacity - 0.6).abs() < 0.02);

    // 验证四象限 lpix 颜色恢复准确
    let dec_bmp = imported.layers[0].bitmap.as_ref().unwrap();
    let check_px = |x: u32, y: u32, er: u8, eg: u8, eb: u8| {
        let i = ((y * width + x) * 4) as usize;
        assert!((dec_bmp[i] as i32 - er as i32).abs() <= 1);
        assert!((dec_bmp[i + 1] as i32 - eg as i32).abs() <= 1);
        assert!((dec_bmp[i + 2] as i32 - eb as i32).abs() <= 1);
    };
    check_px(10, 10, 220, 40, 40);
    check_px(40, 10, 40, 200, 60);
    check_px(10, 40, 40, 80, 230);
    check_px(40, 40, 240, 210, 50);

    // 确认直接使用 Sai2LayerData 也能编码解码
    let direct = Sai2Codec::encode_from_layers(
        width,
        height,
        &layer1_rgba,
        &[Sai2LayerData {
            name: "测试层".into(),
            rgba_bytes: layer1_rgba.clone(),
            opacity: 1.0,
            blend_mode: "scrn".into(),
            visible: true,
            clipping_mask: false,
        }],
        0x00FF_FFFF,
        "norm",
    )
    .unwrap();
    let direct_dec = Sai2Codec::decode_from_bytes(&direct).unwrap();
    assert_eq!(direct_dec.layers.len(), 1);
    assert_eq!(direct_dec.layers[0].blend_mode, "scrn");
}

// =========================================================================
// 4. .psd 8BPS 导出 + misa-rin-engine 回读
// =========================================================================

#[test]
fn psd_export_and_reimport_roundtrip() {
    let width = 16u32;
    let height = 12u32;

    let mut bg = CanvasLayerData::new("bg", "背景底色");
    bg.fill_color = Some(0xFFFF_FFCC);

    let mut fg_bmp = vec![0u8; (width * height * 4) as usize];
    for px in fg_bmp.chunks_exact_mut(4) {
        px[0] = 30;
        px[1] = 144;
        px[2] = 255;
        px[3] = 200;
    }
    let mut fg = CanvasLayerData::new("fg", "高光叠加层 ✨");
    fg.opacity = 0.5;
    fg.blend_mode = CanvasLayerBlendMode::Screen;
    fg.clipping_mask = true;
    fg.visible = false;
    fg.bitmap = Some(fg_bmp.clone());
    fg.bitmap_width = Some(width);
    fg.bitmap_height = Some(height);
    fg.bitmap_left = Some(0);
    fg.bitmap_top = Some(0);

    let doc = ProjectDocument {
        id: "psd_test".into(),
        name: "PSD 导出测试".into(),
        settings: CanvasSettings {
            width: width as f32,
            height: height as f32,
            background_color: 0xFFFF_FFFF,
            creation_logic: CanvasCreationLogic::MultiThread,
        },
        created_at_micros: 0,
        updated_at_micros: 0,
        layers: vec![bg, fg],
        preview_bytes: None,
        path: None,
        perspective_guide: None,
        timelapse_bundle: None,
    };

    let psd_bytes = export_psd_bytes(&doc).expect("export PSD");
    assert_eq!(&psd_bytes[..4], b"8BPS");

    let reimported = import_psd_bytes(&psd_bytes, Some("回读PSD")).expect("import PSD");
    assert_eq!(reimported.settings.width as u32, width);
    assert_eq!(reimported.settings.height as u32, height);
    assert_eq!(reimported.layers.len(), 2);
    assert_eq!(reimported.layers[0].name, "背景底色");
    assert_eq!(reimported.layers[1].name, "高光叠加层 ✨");
    assert_eq!(
        reimported.layers[1].blend_mode,
        CanvasLayerBlendMode::Screen
    );
    assert!(reimported.layers[1].clipping_mask);
    assert!(!reimported.layers[1].visible);
    assert!((reimported.layers[1].opacity - 0.5).abs() < 0.02);
    assert_eq!(
        reimported.layers[1].bitmap.as_deref(),
        Some(fg_bmp.as_slice())
    );
}

// =========================================================================
// 5. 笔刷库：真实 10 个内置 .mrb、4 个 .svg 笔尖、ZIP/TEXT 往返与 .abr 转换
// =========================================================================

#[test]
fn brush_library_loads_all_10_builtin_mrb_and_4_svg_shapes() {
    let assets = workspace_assets_dir();
    let brushes_dir = assets.join("brushes");
    let shapes_dir = assets.join("brush_shapes");

    let mut lib =
        BrushLibrary::load(&brushes_dir, &shapes_dir, None).expect("load builtin brush library");
    assert_eq!(lib.presets().len(), DEFAULT_BUILTIN_BRUSH_FILES.len());
    assert_eq!(lib.presets().len(), 11);

    // 验证中文/英文本地化名称解析
    let pencil = lib.presets().iter().find(|p| p.id == "pencil").unwrap();
    assert_eq!(lib.display_name_for(pencil, "zh_CN"), "铅笔");
    assert_eq!(lib.display_name_for(pencil, "en"), "Pencil");

    let screentone = lib.presets().iter().find(|p| p.id == "screentone").unwrap();
    assert!(screentone.screentone_enabled);

    // 验证所有 4 个内置 SVG 笔尖均可栅格化出有效 Alpha 遮罩
    for shape_id in ["circle", "square", "triangle", "star"] {
        let raster = lib
            .shape_library_mut()
            .load_raster(shape_id, Some(64))
            .expect("rasterize builtin svg");
        assert_eq!(raster.width, 64);
        assert_eq!(raster.height, 64);
        assert_eq!(raster.alpha.len(), 64 * 64);
        assert_eq!(raster.soft_alpha.len(), 64 * 64);
        assert_eq!(raster.packed_mask().len(), 64 * 64 * 2);
        assert!(
            raster.alpha.iter().any(|&a| a > 200),
            "shape {shape_id} should have opaque pixels"
        );
    }

    // 验证含内嵌 PNG 笔尖的笔刷（chalk / sumi_e）也能栅格化
    let chalk = lib
        .presets()
        .iter()
        .find(|p| p.id == "chalk")
        .unwrap()
        .clone();
    let chalk_raster = lib
        .shape_library_mut()
        .load_raster(&chalk.resolved_shape_id(), None)
        .expect("rasterize chalk png shape");
    assert!(chalk_raster.width > 0 && chalk_raster.height > 0);
    assert!(chalk_raster.alpha.iter().any(|&a| a > 0));
}

#[test]
fn brush_mrb_text_zip_and_abr_conversion_roundtrip() {
    let preset = BrushPreset {
        id: "custom_ink".into(),
        name: "custom_ink".into(),
        shape: BrushShape::Star,
        shape_id: Some("star".into()),
        author: Some("Tester".into()),
        version: Some("2.0.0".into()),
        spacing: 0.22,
        hardness: 0.9,
        flow: 0.85,
        scatter: 0.15,
        random_rotation: true,
        smooth_rotation: true,
        rotation_jitter: 0.5,
        antialias_level: 3,
        hollow_enabled: true,
        hollow_ratio: 0.65,
        hollow_erase_occluded_parts: true,
        auto_sharp_taper: true,
        snap_to_pixel: false,
        screentone_enabled: true,
        screentone_spacing: 14.0,
        screentone_dot_size: 0.7,
        screentone_rotation: 30.0,
        screentone_softness: 0.2,
        screentone_shape: BrushShape::Square,
        hfade: 0.9,
        vfade: 0.9,
        ..BrushPreset::default()
    };

    let mut loc_entries = BTreeMap::new();
    let mut inner = BTreeMap::new();
    inner.insert("zh_cn".to_string(), "自定义墨水笔".to_string());
    inner.insert("en".to_string(), "Custom Ink".to_string());
    loc_entries.insert("custom_ink".to_string(), inner);
    let loc = BrushLocalizationTable {
        entries: loc_entries,
    };

    let svg_bytes =
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><circle cx="50" cy="50" r="40" fill="black"/></svg>"#;

    // MRB-TEXT 1 往返（含 CRLF 容错）
    let text_pkg = BrushPackageCodec::encode(
        &preset,
        Some(svg_bytes),
        Some("star.svg"),
        Some(BrushShapeFileType::Svg),
        Some(&loc),
        None,
        true,
    )
    .expect("encode text mrb");
    let dec_text = BrushPackageCodec::decode(&text_pkg).expect("decode text mrb");
    assert!(dec_text.preset.is_same_as(&preset));
    assert_eq!(
        dec_text
            .localizations
            .as_ref()
            .unwrap()
            .resolve("custom_ink", "zh-CN"),
        Some("自定义墨水笔")
    );
    assert_eq!(dec_text.shape_bytes.as_deref(), Some(svg_bytes.as_slice()));

    // ZIP 往返
    let zip_pkg = BrushPackageCodec::encode(
        &preset,
        Some(svg_bytes),
        Some("star.svg"),
        Some(BrushShapeFileType::Svg),
        Some(&loc),
        None,
        false,
    )
    .expect("encode zip mrb");
    let dec_zip = BrushPackageCodec::decode(&zip_pkg).expect("decode zip mrb");
    assert!(dec_zip.preset.is_same_as(&preset));
    assert_eq!(dec_zip.shape_bytes.as_deref(), Some(svg_bytes.as_slice()));

    // 构造最小合法 ABR v2 样本并转为原生 MRB
    let mut abr = Vec::new();
    abr.extend_from_slice(&2i16.to_be_bytes()); // version 2
    abr.extend_from_slice(&1i16.to_be_bytes()); // count 1
    abr.extend_from_slice(&2i16.to_be_bytes()); // sampled brush
    abr.extend_from_slice(&46i32.to_be_bytes()); // payload size
    abr.extend_from_slice(&0i32.to_be_bytes()); // unknown
    abr.extend_from_slice(&25i16.to_be_bytes()); // spacing 25%
    abr.extend_from_slice(&2u32.to_be_bytes()); // UCS-2 len = 2 ("T\0")
    abr.extend_from_slice(&(b'T' as u16).to_be_bytes());
    abr.extend_from_slice(&0u16.to_be_bytes());
    abr.push(1); // antialias = true
    for v in [0i16, 0, 2, 2] {
        abr.extend_from_slice(&v.to_be_bytes());
    }
    for v in [0i32, 0, 2, 2] {
        abr.extend_from_slice(&v.to_be_bytes());
    }
    abr.extend_from_slice(&8i16.to_be_bytes()); // depth 8
    abr.push(0); // uncompressed
    abr.extend_from_slice(&[0, 64, 192, 255]); // 2x2 alpha mask

    let mut used_ids = HashSet::new();
    let mut used_names = HashSet::new();
    let conv = convert_abr_bytes_to_mrb(&abr, Some("sample.abr"), &mut used_ids, &mut used_names)
        .expect("convert abr to mrb");
    assert_eq!(conv.version, 2);
    assert_eq!(conv.packages.len(), 1);
    let mrb_from_abr =
        BrushPackageCodec::decode(&conv.packages[0].package_bytes).expect("decode converted mrb");
    assert_eq!(mrb_from_abr.preset.name, "T");
    assert!((mrb_from_abr.preset.spacing - 0.25).abs() < 1e-6);
    assert_eq!(mrb_from_abr.shape_type, Some(BrushShapeFileType::Png));

    let tip_raster = rasterize_brush_shape(
        "abr_tip",
        mrb_from_abr.shape_bytes.as_deref().unwrap(),
        BrushShapeFileType::Png,
        None,
    )
    .expect("rasterize abr png");
    assert_eq!(tip_raster.width, 2);
    assert_eq!(tip_raster.height, 2);
    assert_eq!(tip_raster.alpha, vec![0, 64, 192, 255]);

    // 验证 BrushShapeLibrary 独立加载
    let shape_lib =
        BrushShapeLibrary::load(Some(&workspace_assets_dir().join("brush_shapes")), None).unwrap();
    assert_eq!(shape_lib.shapes().len(), 4);
}

// =========================================================================
// 6. 调色盘读写（.gpl / .ase / .json）+ 智能提色 + 渐变调色盘
// =========================================================================

#[test]
fn palette_formats_roundtrip_and_extraction() {
    let colors = vec![
        PaletteColor::from_rgb(255, 0, 0),
        PaletteColor::from_rgb(0, 180, 90),
        PaletteColor::from_rgb(30, 60, 240),
        PaletteColor::from_rgb(245, 220, 40),
    ];

    // GPL
    let gpl = export_palette(PaletteFormat::Gimp, "日落色板", &colors).unwrap();
    let gpl_dec = import_palette(&gpl, "gpl", None).unwrap();
    assert_eq!(gpl_dec.name, "日落色板");
    assert_eq!(gpl_dec.colors, colors);

    // ASE / ASEPRITE (0x2019)
    let ase = export_palette(PaletteFormat::Aseprite, "像素色板", &colors).unwrap();
    let ase_dec = import_palette(&ase, "aseprite", Some("my_pal")).unwrap();
    assert_eq!(ase_dec.name, "my_pal");
    assert_eq!(ase_dec.colors, colors);

    // JSON
    let json = export_palette(PaletteFormat::Json, "JSON色板", &colors).unwrap();
    let json_dec = import_palette(&json, "json", None).unwrap();
    assert_eq!(json_dec.name, "JSON色板");
    assert_eq!(json_dec.colors, colors);

    // JSON 混合格式解析（#RGB, {r,g,b,a}, [r,g,b]）
    let mixed_json = br##"{
        "name": "Mixed",
        "colors": ["#F0A", {"r": 10, "g": 20, "b": 30, "a": 0.5}, [200, 100, 50]]
    }"##;
    let mixed_dec = import_palette(mixed_json, "json", None).unwrap();
    assert_eq!(mixed_dec.colors.len(), 3);
    assert_eq!(mixed_dec.colors[0], PaletteColor::from_rgb(255, 0, 170));
    assert_eq!(mixed_dec.colors[1].a, 128);
    assert_eq!(mixed_dec.colors[2], PaletteColor::from_rgb(200, 100, 50));

    // 画布智能提色（4 块高区分度色块）
    let mut rgba = Vec::with_capacity(40 * 40 * 4);
    for y in 0..40 {
        for x in 0..40 {
            let c = match (x < 20, y < 20) {
                (true, true) => [250, 20, 20, 255],
                (false, true) => [20, 220, 40, 255],
                (true, false) => [20, 40, 240, 255],
                (false, false) => [250, 230, 20, 255],
            };
            rgba.extend_from_slice(&c);
        }
    }
    let extracted = extract_palette_from_rgba(&rgba, 40, 40, 4);
    assert_eq!(extracted.len(), 4);

    // 主色渐变调色盘
    let grad = build_gradient_palette_from_primary(PaletteColor::from_rgb(64, 140, 220));
    assert!(grad.len() >= 10 && grad.len() <= 32);
    assert_eq!(grad[0], PaletteColor::from_rgb(64, 140, 220));
}

// =========================================================================
// 7. 位图 PNG/WebP 导出、缩放、柔化、SVG 矢量化与 SVG 栅格化导入
// =========================================================================

#[test]
fn export_png_webp_resize_softening_svg_and_import() {
    let w = 24u32;
    let h = 24u32;
    let mut bmp = vec![0u8; (w * h * 4) as usize];
    for y in 4..20 {
        for x in 4..20 {
            let i = ((y * w + x) * 4) as usize;
            if x < 12 {
                bmp[i..i + 4].copy_from_slice(&[220, 50, 40, 255]);
            } else {
                bmp[i..i + 4].copy_from_slice(&[30, 120, 230, 255]);
            }
        }
    }

    let mut layer = CanvasLayerData::new("l1", "图形");
    layer.bitmap = Some(bmp.clone());
    layer.bitmap_width = Some(w);
    layer.bitmap_height = Some(h);
    layer.bitmap_left = Some(0);
    layer.bitmap_top = Some(0);

    let doc = ProjectDocument {
        id: "exp".into(),
        name: "导出测试".into(),
        settings: CanvasSettings {
            width: w as f32,
            height: h as f32,
            background_color: 0x0000_0000,
            creation_logic: CanvasCreationLogic::MultiThread,
        },
        created_at_micros: 0,
        updated_at_micros: 0,
        layers: vec![layer],
        preview_bytes: None,
        path: None,
        perspective_guide: None,
        timelapse_bundle: None,
    };

    // PNG 2x 导出 + 回读
    let png_bytes = export_document(
        &doc,
        &ExportOptions {
            mode: ExportMode::Bitmap,
            scale: 2.0,
            bitmap_format: BitmapFormat::Png,
            resample: ResampleFilter::Nearest,
            edge_softening_enabled: true,
            edge_softening_level: 3,
            ..Default::default()
        },
    )
    .expect("export png");
    let dec_png = decode_bitmap_image(&png_bytes).expect("decode exported png");
    assert_eq!(dec_png.width, 48);
    assert_eq!(dec_png.height, 48);

    // WebP 纯 Rust 无损 + 有损导出及回读校验
    let webp_lossy = encode_webp_rgba(&bmp, w, h, false, 80).expect("encode lossy webp");
    assert_eq!(&webp_lossy[..4], b"RIFF");
    assert_eq!(&webp_lossy[8..12], b"WEBP");
    let dec_lossy = decode_bitmap_image(&webp_lossy).expect("decode lossy webp");
    assert_eq!((dec_lossy.width, dec_lossy.height), (w, h));
    assert_eq!(dec_lossy.rgba[3], 0, "透明外框应保持 alpha=0");
    assert_eq!(
        dec_lossy.rgba[((10 * w + 10) * 4 + 3) as usize],
        255,
        "不透明内部应保持 alpha=255"
    );

    let webp_lossless = encode_webp_rgba(&bmp, w, h, true, 100).expect("encode lossless webp");
    assert_eq!(&webp_lossless[..4], b"RIFF");
    assert_eq!(&webp_lossless[8..12], b"WEBP");
    let dec_lossless = decode_bitmap_image(&webp_lossless).expect("decode lossless webp");
    assert_eq!((dec_lossless.width, dec_lossless.height), (w, h));
    assert_eq!(dec_lossless.rgba, bmp);

    // 双线性缩放
    let half = resize_rgba(&bmp, w, h, 12, 12, ResampleFilter::Bilinear).unwrap();
    assert_eq!(half.len(), 12 * 12 * 4);

    // 独立二次边缘柔化
    let softened = apply_edge_softening_rgba(&bmp, w, h, 4);
    assert_eq!(softened.len(), bmp.len());
    assert_ne!(softened, bmp);

    // 矢量化 SVG 导出 + SVG 栅格化导入
    let svg_bytes = export_to_svg(&doc.settings, &doc.layers, 4, 1.0).expect("export svg");
    let svg_text = String::from_utf8(svg_bytes.clone()).unwrap();
    assert!(svg_text.contains("<svg "));
    assert!(svg_text.contains("<path "));

    let rast = rasterize_svg(&svg_bytes, Some(128)).expect("rasterize svg");
    assert_eq!(rast.width, 128);
    assert_eq!(rast.height, 128);
    assert!(rast.is_svg_rasterized);
    assert!(rast.rgba.chunks_exact(4).any(|px| px[3] > 200));

    let auto_dec = decode_bitmap_or_svg(&svg_bytes, Some(64)).expect("auto decode svg");
    assert_eq!(auto_dec.width, 64);
    assert!(auto_dec.is_svg_rasterized);

    let imported_doc =
        import_image_as_document(&png_bytes, Some("导入PNG"), None, true).expect("import png doc");
    assert_eq!(imported_doc.settings.width as u32, 48);
    assert!(!imported_doc.layers[0].visible);
    assert_eq!(imported_doc.layers[1].name, "导入PNG");

    let raw_png = encode_png_rgba(&bmp, w, h).unwrap();
    assert_eq!(&raw_png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
}

#[test]
fn webp_lossless_and_lossy_alpha_and_quality_compression() {
    // 默认导出配置恢复为有损 WebP q=85
    let def = ExportOptions::default();
    assert!(!def.webp_lossless);
    assert_eq!(def.webp_quality, 85);

    // 构造 128x128 连续色彩渐变 + 细粒度纹理图像（包含全透明、半透明、全不透明三类 Alpha 区域）
    let (w, h) = (128u32, 128u32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let noise = (((x * 37 + y * 91) ^ (x * y * 13)) & 0x1F) as u8;
            let r = ((x * 2).min(255) as u8).saturating_add(noise / 2);
            let g = ((y * 2).min(255) as u8).saturating_add((noise * 3) / 4);
            let b = (((x + y) % 256) as u8).saturating_add(noise / 3);
            let a = if x < 32 && y < 32 {
                0
            } else if (32..96).contains(&x) && (32..96).contains(&y) {
                128
            } else {
                255
            };
            rgba[i..i + 4].copy_from_slice(&[r, g, b, a]);
        }
    }

    // 1. 无损 WebP：100% 像素精确往返
    let webp_ll = encode_webp_rgba(&rgba, w, h, true, 100).expect("encode lossless webp");
    assert_eq!(&webp_ll[..4], b"RIFF");
    assert_eq!(&webp_ll[8..12], b"WEBP");
    let dec_ll = decode_bitmap_image(&webp_ll).expect("decode lossless webp");
    assert_eq!((dec_ll.width, dec_ll.height), (w, h));
    assert_eq!(dec_ll.rgba, rgba, "无损 WebP 应 100% 精确往返");

    // 2. 有损 WebP (q=30 vs q=90)：解码正确、保留透明/半透明区域、体积梯度显著
    let webp_q90 = encode_webp_rgba(&rgba, w, h, false, 90).expect("encode lossy webp q90");
    let webp_q30 = encode_webp_rgba(&rgba, w, h, false, 30).expect("encode lossy webp q30");
    assert_eq!(&webp_q90[..4], b"RIFF");
    assert_eq!(&webp_q90[8..12], b"WEBP");
    assert_eq!(
        &webp_q90[12..16],
        b"VP8X",
        "含透明通道时应写出 VP8X 扩展容器"
    );
    assert_eq!(&webp_q30[..4], b"RIFF");
    assert_eq!(&webp_q30[8..12], b"WEBP");

    for (label, bytes) in [("q90", &webp_q90), ("q30", &webp_q30)] {
        let dec = decode_bitmap_image(bytes).expect("decode lossy webp");
        assert_eq!((dec.width, dec.height), (w, h), "{label} 尺寸应一致");
        // 检查透明区 (10,10)、半透明区 (64,64)、不透明区 (110,110) 的 Alpha 保留
        let alpha_at = |x: u32, y: u32| dec.rgba[((y * w + x) * 4 + 3) as usize];
        assert_eq!(alpha_at(10, 10), 0, "{label} 全透明区域 Alpha 应保持 0");
        assert_eq!(alpha_at(64, 64), 128, "{label} 半透明区域 Alpha 应精确保留");
        assert_eq!(
            alpha_at(110, 110),
            255,
            "{label} 全不透明区域 Alpha 应保持 255"
        );
    }

    assert!(
        webp_q30.len() < webp_q90.len(),
        "有损 q=30 ({} B) 应小于 q=90 ({} B)",
        webp_q30.len(),
        webp_q90.len()
    );
    assert!(
        webp_q30.len() * 2 < webp_ll.len(),
        "有损 q=30 ({} B) 应显著小于无损 ({} B)",
        webp_q30.len(),
        webp_ll.len()
    );
    assert!(
        webp_q90.len() < webp_ll.len(),
        "有损 q=90 ({} B) 应小于无损 ({} B)",
        webp_q90.len(),
        webp_ll.len()
    );

    // 3. 全不透明图像有损编码：应自动采用紧凑单块 VP8 容器（无多余 ALPH）
    let mut opaque = rgba.clone();
    for px in opaque.chunks_exact_mut(4) {
        px[3] = 255;
    }
    let webp_opaque = encode_webp_rgba(&opaque, w, h, false, 75).expect("encode opaque lossy webp");
    assert_eq!(
        &webp_opaque[12..16],
        b"VP8 ",
        "全不透明有损 WebP 应使用紧凑 VP8 布局"
    );
    let dec_opaque = decode_bitmap_image(&webp_opaque).expect("decode opaque lossy webp");
    assert_eq!((dec_opaque.width, dec_opaque.height), (w, h));
    assert!(dec_opaque.rgba.chunks_exact(4).all(|px| px[3] == 255));

    println!(
        "128x128 RGBA WebP sizes: lossless={} B, lossy(q=90)={} B, lossy(q=30)={} B, opaque(q=75)={} B",
        webp_ll.len(),
        webp_q90.len(),
        webp_q30.len(),
        webp_opaque.len(),
    );
}

// =========================================================================
// 8. 色彩范围 5-bit 分桶量化减色
// =========================================================================

#[test]
fn color_range_count_and_reduction() {
    // 构造 8 种明显分离的颜色，每种 10 像素
    let palette_src = [
        [240, 10, 10, 255],
        [200, 30, 20, 255],
        [10, 240, 10, 255],
        [30, 200, 40, 255],
        [10, 10, 240, 255],
        [40, 30, 200, 255],
        [240, 240, 10, 255],
        [10, 240, 240, 255],
    ];
    let mut rgba = Vec::new();
    for &c in &palette_src {
        for _ in 0..10 {
            rgba.extend_from_slice(&c);
        }
    }
    // 加 4 个透明像素（应忽略）
    rgba.extend_from_slice(&[0, 0, 0, 0, 100, 100, 100, 0, 255, 255, 255, 0, 1, 2, 3, 0]);

    assert_eq!(count_unique_colors_rgba(&rgba), 8);
    assert_eq!(count_layer_colors(Some(&rgba), None), 8);

    let reduced = reduce_color_range(Some(&rgba), Some(0xFF_F0_10_10), 3);
    let out_bmp = reduced.bitmap.unwrap();
    assert_eq!(reduced.palette.len(), 3);
    assert!(count_unique_colors_rgba(&out_bmp) <= 3);
    // 透明像素应保持 alpha == 0
    assert_eq!(out_bmp[out_bmp.len() - 1], 0);
    assert!(reduced.fill_color.is_some());
}

// =========================================================================
// 9. app_preferences.rinconfig 偏好设置持久化
// =========================================================================

#[test]
fn enclose_settings_legacy_preferences_and_action_json() {
    let legacy: EncloseFillPreferences =
        serde_json::from_str(r#"{"target":"Transparent","gap":7,"expand":-3}"#).unwrap();
    assert_eq!(legacy.mode, EncloseMode::Enclose);
    assert!(legacy.ignore_exterior);
    let cross = EncloseFillPreferences {
        mode: EncloseMode::Cross,
        ignore_exterior: false,
        ..legacy
    };
    let json = serde_json::to_string(&cross).unwrap();
    assert_eq!(
        serde_json::from_str::<EncloseFillPreferences>(&json).unwrap(),
        cross
    );

    let mut bytes = AppPreferences {
        enclose: cross,
        ..AppPreferences::default()
    }
    .encode();
    bytes.truncate(PREFERENCES_V52_BYTE_LEN);
    assert_eq!(AppPreferences::decode(&bytes).enclose, legacy);
    bytes[0] = 52;
    assert_eq!(AppPreferences::decode(&bytes).enclose, legacy);
}

#[test]
fn preferences_v45_binary_roundtrip_and_file_persistence() {
    let mut prefs = AppPreferences::default();
    prefs.bucket_sample_all_layers = true;
    prefs.bucket_contiguous = false;
    prefs.history_limit = 128;
    prefs.theme_mode = ThemeMode::Dark;
    prefs.locale_override = Some(LocaleOverride::ZhCn);
    prefs.pen_stroke_width = 42.5;
    prefs.simulate_pen_pressure = true;
    prefs.pen_pressure_profile = StrokePressureProfile::TaperCenter;
    prefs.pen_antialias_level = 5;
    prefs.stylus_pressure_enabled = false;
    prefs.stylus_pressure_curve = 2.1;
    prefs.auto_sharp_peak_enabled = true;
    prefs.pen_stroke_slider_range = PenStrokeSliderRange::Full;
    prefs.spray_stroke_slider_range = PenStrokeSliderRange::Medium;
    prefs.eraser_stroke_slider_range = PenStrokeSliderRange::Compact;
    prefs.stroke_stabilizer_strength = 0.6;
    prefs.streamline_strength = 0.4;
    prefs.brush_shape = BrushShape::Star;
    prefs.brush_random_rotation_enabled = true;
    prefs.hollow_stroke_enabled = true;
    prefs.hollow_stroke_ratio = 0.55;
    prefs.hollow_stroke_erase_occluded_parts = true;
    prefs.spray_stroke_width = 320.0;
    prefs.eraser_stroke_width = 48.0;
    prefs.liquify_stroke_width = 140.0;
    prefs.liquify_strength = 0.7;
    prefs.liquify_softness = 0.5;
    prefs.liquify_mix = 0.3;
    prefs.smudge_stroke_width = 96.0;
    prefs.smudge_strength = 0.65;
    prefs.smudge_softness = 0.85;
    prefs.spray_mode = SprayMode::Splatter;
    prefs.new_canvas_width = 2560;
    prefs.new_canvas_height = 1440;
    prefs.new_canvas_background_color = 0xFF20_2428;
    prefs.layer_adjust_crop_outside = true;
    prefs.color_line_color = COLOR_LINE_PRESETS[1];
    prefs.bucket_swallow_color_line = true;
    prefs.bucket_swallow_color_line_mode = BucketSwallowColorLineMode::Blue;
    prefs.primary_color = 0xFF33_6699;
    prefs.shape_tool_fill_enabled = true;
    prefs.shape_tool_origin = ShapeOriginPreference::Center;
    prefs.bucket_tolerance = 32;
    prefs.enclose.mode = EncloseMode::Cross;
    prefs.enclose.ignore_exterior = false;
    prefs.enclose.gap = 17;
    prefs.enclose.target = misa_rin_formats::preferences::EncloseTarget::Transparent;
    prefs.enclose.tolerance = 89;
    prefs.enclose.expand = -3;
    prefs.enclose.antialias = 0;
    prefs.enclose.all_layers = false;
    prefs.enclose.canvas_edge = false;
    prefs.bucket_fill_gap = 12;
    prefs.magic_wand_tolerance = 18;
    prefs.brush_tools_eraser_mode = true;
    prefs.touch_drawing_enabled = false;
    prefs.block_ui_touch_while_drawing = false;
    prefs.selection_pen_pressure_enabled = false;
    prefs.brush_cursor_follows_pressure = false;
    prefs.eyedropper_ignore_layer_effects = true;
    prefs.lasso_mask_enabled = false;
    prefs.bucket_antialias_level = 4;
    prefs.show_fps_overlay = true;
    prefs.pixel_grid_visible = true;
    prefs.auto_save_cleanup_threshold_mb = 1200;
    prefs.workspace_layout = WorkspaceLayoutPreference::Sai2;
    prefs.floating_color_panel_height = Some(340.0);
    prefs.sai2_color_panel_height = Some(280.0);
    prefs.sai2_tool_panel_split = 0.45;
    prefs.sai2_layer_panel_width_split = 0.62;

    let bytes = prefs.encode();
    assert_eq!(bytes.len(), PREFERENCES_V60_MIN_BYTE_LEN);
    assert_eq!(bytes[0], PREFERENCES_VERSION);

    let decoded = AppPreferences::decode(&bytes);
    assert_eq!(decoded.selection_pen_pressure_enabled, false);
    assert_eq!(decoded.brush_cursor_follows_pressure, false);
    assert_eq!(decoded.eyedropper_ignore_layer_effects, true);
    assert_eq!(decoded.lasso_mask_enabled, false);
    assert_eq!(decoded.enclose, prefs.enclose);
    assert_eq!(decoded.bucket_sample_all_layers, true);
    assert_eq!(decoded.bucket_contiguous, false);
    assert_eq!(decoded.history_limit, 128);
    assert_eq!(decoded.theme_mode, ThemeMode::Dark);
    assert_eq!(decoded.locale_override, Some(LocaleOverride::ZhCn));
    assert!((decoded.pen_stroke_width - 42.5).abs() < 0.05);
    assert_eq!(decoded.simulate_pen_pressure, true);
    assert_eq!(
        decoded.pen_pressure_profile,
        StrokePressureProfile::TaperCenter
    );
    assert_eq!(decoded.pen_antialias_level, 5);
    assert_eq!(decoded.stylus_pressure_enabled, false);
    assert!((decoded.stylus_pressure_curve - 2.1).abs() < 0.02);
    assert_eq!(decoded.auto_sharp_peak_enabled, true);
    assert_eq!(decoded.pen_stroke_slider_range, PenStrokeSliderRange::Full);
    assert_eq!(
        decoded.spray_stroke_slider_range,
        PenStrokeSliderRange::Medium
    );
    assert_eq!(
        decoded.eraser_stroke_slider_range,
        PenStrokeSliderRange::Compact
    );
    assert!((decoded.stroke_stabilizer_strength - 0.6).abs() < 0.01);
    assert!((decoded.streamline_strength - 0.4).abs() < 0.01);
    assert_eq!(decoded.brush_shape, BrushShape::Star);
    assert_eq!(decoded.brush_random_rotation_enabled, true);
    assert_eq!(decoded.hollow_stroke_enabled, true);
    assert!((decoded.hollow_stroke_ratio - 0.55).abs() < 0.01);
    assert_eq!(decoded.hollow_stroke_erase_occluded_parts, true);
    assert_eq!(decoded.spray_stroke_width, 320.0);
    assert_eq!(decoded.eraser_stroke_width, 48.0);
    assert_eq!(decoded.liquify_stroke_width, 140.0);
    assert!((decoded.liquify_strength - 0.7).abs() < 0.01);
    assert!((decoded.liquify_softness - 0.5).abs() < 0.01);
    assert!((decoded.liquify_mix - 0.3).abs() < 0.01);
    assert_eq!(decoded.smudge_stroke_width, 96.0);
    assert!((decoded.smudge_strength - 0.65).abs() < 0.01);
    assert!((decoded.smudge_softness - 0.85).abs() < 0.01);
    assert_eq!(decoded.spray_mode, SprayMode::Splatter);
    assert_eq!(decoded.new_canvas_width, 2560);
    assert_eq!(decoded.new_canvas_height, 1440);
    assert_eq!(decoded.new_canvas_background_color, 0xFF20_2428);
    assert_eq!(decoded.layer_adjust_crop_outside, true);
    assert_eq!(decoded.color_line_color, COLOR_LINE_PRESETS[1]);
    assert_eq!(decoded.bucket_swallow_color_line, true);
    assert_eq!(
        decoded.bucket_swallow_color_line_mode,
        BucketSwallowColorLineMode::Blue
    );
    assert_eq!(decoded.primary_color, 0xFF33_6699);
    assert_eq!(decoded.shape_tool_fill_enabled, true);
    assert_eq!(decoded.shape_tool_origin, ShapeOriginPreference::Center);
    assert_eq!(decoded.bucket_tolerance, 32);
    assert_eq!(decoded.bucket_fill_gap, 12);
    assert_eq!(decoded.magic_wand_tolerance, 18);
    assert_eq!(decoded.brush_tools_eraser_mode, true);
    assert_eq!(decoded.touch_drawing_enabled, false);
    assert_eq!(decoded.block_ui_touch_while_drawing, false);

    // v45 历史文件向后兼容：未携带第 76 字节时默认开启作画防误触。
    let mut v45_bytes = bytes[..PREFERENCES_V45_BYTE_LEN].to_vec();
    v45_bytes[0] = 45;
    let decoded_v45 = AppPreferences::decode(&v45_bytes);
    assert_eq!(decoded_v45.block_ui_touch_while_drawing, true);
    assert_eq!(decoded.bucket_antialias_level, 4);
    assert_eq!(decoded.show_fps_overlay, true);
    assert_eq!(decoded.pixel_grid_visible, true);
    assert_eq!(decoded.auto_save_cleanup_threshold_mb, 1200);
    assert_eq!(decoded.workspace_layout, WorkspaceLayoutPreference::Sai2);
    assert_eq!(decoded.floating_color_panel_height, Some(340.0));
    assert_eq!(decoded.sai2_color_panel_height, Some(280.0));
    assert!((decoded.sai2_tool_panel_split - 0.45).abs() < 0.01);
    assert!((decoded.sai2_layer_panel_width_split - 0.62).abs() < 0.01);

    // 磁盘持久化往返
    let dir = temp_test_dir("prefs");
    let file = dir.join("app_preferences.rinconfig");
    prefs.save_to_path(&file).expect("save prefs");
    let from_disk = AppPreferences::load_from_path(&file).expect("load prefs");
    assert_eq!(from_disk.history_limit, 128);
    assert_eq!(from_disk.auto_save_cleanup_threshold_mb, 1200);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn palette_aseprite_old_chunks_0x0004_and_0x0011() {
    let build_old_ase = |chunk_type: u16, rgb: [u8; 3]| -> Vec<u8> {
        let mut out = Vec::new();
        let mut header = [0u8; 128];
        header[4..6].copy_from_slice(&0xA5E0u16.to_le_bytes());
        header[6..8].copy_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&header);
        // frame header (16 bytes)
        let chunk_size: u32 = 6 + 2 + 2 + 3;
        out.extend_from_slice(&(16 + chunk_size).to_le_bytes());
        out.extend_from_slice(&0xF1FAu16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        // chunk header
        out.extend_from_slice(&chunk_size.to_le_bytes());
        out.extend_from_slice(&chunk_type.to_le_bytes());
        // packet_count=1, skip=0, count=1, rgb
        out.extend_from_slice(&1u16.to_le_bytes());
        out.push(0);
        out.push(1);
        out.extend_from_slice(&rgb);
        out
    };

    let c0004 = build_old_ase(0x0004, [120, 180, 240]);
    let dec4 = import_palette(&c0004, "ase", None).unwrap();
    assert_eq!(dec4.colors, vec![PaletteColor::from_rgb(120, 180, 240)]);

    // 6-bit (0..63) -> 8-bit (0..255)
    let c0011 = build_old_ase(0x0011, [63, 31, 0]);
    let dec11 = import_palette(&c0011, "ase", None).unwrap();
    assert_eq!(dec11.colors, vec![PaletteColor::from_rgb(255, 125, 0)]);
}

#[test]
fn preferences_legacy_and_bounds_clamping() {
    // v1 最小配置
    let v1 = AppPreferences::decode(&[1, 1, 0]);
    assert!(v1.bucket_sample_all_layers);
    assert!(!v1.bucket_contiguous);

    // 越界值应被正确裁剪
    let mut extreme = AppPreferences::default();
    extreme.history_limit = 9999;
    extreme.stylus_pressure_curve = 99.0;
    extreme.auto_save_cleanup_threshold_mb = 50; // < 100 应裁剪至 100
    let dec = AppPreferences::decode(&extreme.encode());
    assert_eq!(dec.history_limit, 200);
    assert!((dec.stylus_pressure_curve - 3.2).abs() < 0.02);
    assert_eq!(dec.auto_save_cleanup_threshold_mb, 100);
}

#[test]
fn brush_library_user_import_export_and_remove() {
    let assets = workspace_assets_dir();
    let user_root = temp_test_dir("brush_user");
    let mut lib = BrushLibrary::load(
        &assets.join("brushes"),
        &assets.join("brush_shapes"),
        Some(&user_root),
    )
    .unwrap();

    let exported = lib.export_mrb_bytes("pencil", true).unwrap();
    let imported = lib.import_mrb_bytes(&exported).unwrap();
    assert!(!lib.is_built_in(&imported.id));
    assert!(lib.source_path(&imported.id).unwrap().exists());
    assert_eq!(lib.presets().len(), 12);

    assert!(!lib.remove_preset("pencil").unwrap());
    assert!(lib.remove_preset(&imported.id).unwrap());
    assert_eq!(lib.presets().len(), 11);

    let _ = fs::remove_dir_all(&user_root);
}

#[test]
fn brush_localization_builtin_overrides_reset_and_new() {
    let assets = workspace_assets_dir();
    let user_root = temp_test_dir("brush_studio");
    let mut lib = BrushLibrary::load(
        &assets.join("brushes"),
        &assets.join("brush_shapes"),
        Some(&user_root),
    )
    .unwrap();

    let locales = ["zh-Hans", "zh-Hant", "en", "ja", "ko"];
    assert_eq!(lib.presets().len(), 11);
    for preset in lib.presets() {
        for loc in locales {
            let localized = lib.display_name_for(preset, loc);
            assert!(
                !localized.trim().is_empty(),
                "brush '{}' empty localization in {}",
                preset.id,
                loc
            );
        }
        assert_ne!(
            lib.display_name_for(preset, "zh-Hans"),
            lib.display_name_for(preset, "en"),
            "builtin brush '{}' zh-Hans should differ from en",
            preset.id
        );
    }

    let shape_lib = lib.shape_library();
    assert!(shape_lib.shapes().len() >= 4);
    for shape in shape_lib.shapes() {
        for loc in locales {
            let localized = shape_lib.display_name_for(&shape.id, loc);
            assert!(
                !localized.trim().is_empty(),
                "shape '{}' empty localization in {}",
                shape.id,
                loc
            );
        }
    }
    for builtin_id in ["circle", "triangle", "square", "star"] {
        assert_ne!(
            shape_lib.display_name_for(builtin_id, "zh-Hans"),
            shape_lib.display_name_for(builtin_id, "en"),
            "builtin shape '{}' zh-Hans should differ from en",
            builtin_id
        );
    }

    // Modifying a built-in preset updates in-place, persists via state JSON, and resets cleanly
    let mut pencil = lib
        .presets()
        .iter()
        .find(|p| p.id == "pencil")
        .unwrap()
        .clone();
    assert!(!lib.is_preset_modified("pencil"));
    pencil.spacing = 0.42;
    pencil.hollow_enabled = true;
    pencil.hollow_ratio = 0.55;
    let saved = lib.save_preset(pencil).unwrap();
    assert_eq!(saved.id, "pencil");
    assert_eq!(lib.presets().len(), 11);
    assert!(lib.is_preset_modified("pencil"));

    let state_json = lib.export_state_json().unwrap();
    let mut reloaded = BrushLibrary::load(
        &assets.join("brushes"),
        &assets.join("brush_shapes"),
        Some(&user_root),
    )
    .unwrap();
    reloaded.apply_state_json(&state_json).unwrap();
    assert!(reloaded.is_preset_modified("pencil"));
    let reloaded_pencil = reloaded
        .presets()
        .iter()
        .find(|p| p.id == "pencil")
        .unwrap();
    assert!((reloaded_pencil.spacing - 0.42).abs() < 1e-4);
    assert!(reloaded_pencil.hollow_enabled);

    let reset = reloaded.reset_preset("pencil").unwrap().unwrap();
    assert!(!reloaded.is_preset_modified("pencil"));
    assert!(!reset.hollow_enabled);

    // Create a brand-new custom brush
    let created = reloaded.create_new_preset("MyBrush").unwrap();
    assert!(!reloaded.is_built_in(&created.id));
    assert_eq!(reloaded.presets().len(), 12);

    let _ = fs::remove_dir_all(&user_root);
}

#[test]
fn cel_rgb_builtin_palette_and_v1_migration() {
    let lib = default_builtin_palette_library();
    assert_eq!(lib.cards.len(), 4);
    assert_eq!(lib.cards[0].id, "builtin_basic");
    assert_eq!(lib.cards[1].id, "builtin_skin");
    assert_eq!(lib.cards[2].id, "builtin_cel_rgb");
    assert!(lib.cards[2].is_builtin);
    let argbs: Vec<u32> = lib.cards[2].swatches.iter().map(|s| s.argb).collect();
    assert_eq!(argbs, vec![0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF]);
    assert_eq!(lib.cards[3].id, "builtin_grayscale");

    // Simulate v1 JSON missing `builtin_cel_rgb` and verify auto-migration inserts it after `builtin_skin`
    let mut v1 = default_builtin_palette_library();
    v1.version = 1;
    v1.cards.retain(|p| p.id != "builtin_cel_rgb");
    let raw_v1 = serialize_palette_library_json(&v1).unwrap();
    let migrated_v1 = parse_palette_library_json(&raw_v1).unwrap();
    assert_eq!(migrated_v1.version, 3);
    assert_eq!(migrated_v1.cards.len(), 4);
    assert_eq!(migrated_v1.cards[2].id, "builtin_cel_rgb");
    assert_eq!(migrated_v1.cards[2].swatches.len(), 3);

    // Simulate v2 JSON with `builtin_cel_rgb` at index 0 and verify migration moves it after `builtin_skin`
    let mut v2 = default_builtin_palette_library();
    v2.version = 2;
    let cel = v2.cards.remove(2);
    v2.cards.insert(0, cel);
    let raw_v2 = serialize_palette_library_json(&v2).unwrap();
    let migrated_v2 = parse_palette_library_json(&raw_v2).unwrap();
    assert_eq!(migrated_v2.version, 3);
    let ids: Vec<&str> = migrated_v2.cards.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "builtin_basic",
            "builtin_skin",
            "builtin_cel_rgb",
            "builtin_grayscale"
        ]
    );
}

#[test]
fn builtin_brushes_never_duplicate_analytical_shapes_and_heal_stale_cache() {
    let assets = workspace_assets_dir();
    let user_root = temp_test_dir("brush_no_circle_2");

    // 1. Embedded/WASM-style load (`user_root_dir = None` -> `register_embedded_shape` path)
    let mut embedded_lib =
        BrushLibrary::load(&assets.join("brushes"), &assets.join("brush_shapes"), None).unwrap();
    // 2. Native load (`user_root_dir = Some(...)`)
    let native_lib = BrushLibrary::load(
        &assets.join("brushes"),
        &assets.join("brush_shapes"),
        Some(&user_root),
    )
    .unwrap();

    let expected_shapes = [
        ("pencil", "circle"),
        ("pen", "circle"),
        ("cel", "circle"),
        ("foam", "circle"),
        ("screentone", "circle"),
        ("pixel", "square"),
        ("square", "square"),
        ("triangle", "triangle"),
        ("star", "star"),
    ];

    for (label, lib) in [("embedded", &embedded_lib), ("native", &native_lib)] {
        for shape in lib.shape_library().shapes() {
            assert!(
                !shape.id.ends_with("_2"),
                "[{label}] 内置笔刷加载不应产生重复形状 ID: {}",
                shape.id
            );
        }
        for (brush_id, expected_shape) in expected_shapes {
            let preset = lib
                .presets()
                .iter()
                .find(|p| p.id == brush_id)
                .unwrap_or_else(|| panic!("[{label}] missing built-in brush {brush_id}"));
            assert_eq!(
                preset.resolved_shape_id(),
                expected_shape,
                "[{label}] brush '{brush_id}' shape_id drifted to {:?} (would bypass EllipticalTipMask!)",
                preset.shape_id
            );
        }
    }

    // 3. Stale persisted WASM/disk override containing `"shapeId": "circle_2"` must auto-heal to `"circle"`.
    let mut stale_pencil = embedded_lib
        .presets()
        .iter()
        .find(|p| p.id == "pencil")
        .unwrap()
        .to_json_map();
    stale_pencil.insert(
        "shapeId".to_string(),
        serde_json::Value::String("circle_2".to_string()),
    );
    let stale_state = serde_json::json!({
        "version": 1,
        "selectedId": "pencil",
        "overrides": {
            "pencil": stale_pencil,
        }
    });
    embedded_lib
        .apply_state_json(&serde_json::to_vec(&stale_state).unwrap())
        .unwrap();
    let healed = embedded_lib
        .presets()
        .iter()
        .find(|p| p.id == "pencil")
        .unwrap();
    assert_eq!(
        healed.resolved_shape_id(),
        "circle",
        "旧缓存中的 circle_2 应自动修复回 circle"
    );

    let _ = fs::remove_dir_all(&user_root);
}

#[test]
fn appearance_tuning_canvas_filter_mode_persistence_and_compat() {
    use misa_rin_formats::preferences::{AppearanceTuning, CanvasFilterMode, DarkThemeTone};

    // Legacy appearance_tuning.json without `canvas_filter_mode` must default to Smart.
    let legacy_json = r#"{"dark_tone":"BalancedGray","dark_brightness":0.5}"#;
    let parsed: AppearanceTuning = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(parsed.canvas_filter_mode, CanvasFilterMode::Smart);
    assert_eq!(parsed.canvas_filter_mode.as_code(), 0);

    // Updating dark tone/brightness must preserve canvas_filter_mode.
    let mut tuning = AppearanceTuning::default();
    tuning.canvas_filter_mode = CanvasFilterMode::Nearest;
    tuning.set_tone(DarkThemeTone::DeepGraphite);
    assert_eq!(tuning.canvas_filter_mode, CanvasFilterMode::Nearest);
    tuning.set_brightness(0.75);
    assert_eq!(tuning.canvas_filter_mode, CanvasFilterMode::Nearest);

    // Round-trip all three modes cleanly.
    for (mode, code) in [
        (CanvasFilterMode::Smart, 0),
        (CanvasFilterMode::Smooth, 1),
        (CanvasFilterMode::Nearest, 2),
    ] {
        tuning.canvas_filter_mode = mode;
        assert_eq!(mode.as_code(), code);
        let raw = serde_json::to_string(&tuning).unwrap();
        let back: AppearanceTuning = serde_json::from_str(&raw).unwrap();
        assert_eq!(back.canvas_filter_mode, mode);
    }
}
