//! End-to-end regression tests for the Palette (色板) system:
//! - Built-in presets (`基础常用色` 16, `人物肤色` 12, `灰度阶` 10) & deterministic swatch PNG URLs
//! - Create, rename, select, open-in-floating-window, and delete palette cards (with auto-fallback)
//! - Add primary / arbitrary colors (opaque + translucent) and remove swatches by index
//! - Recent colors & `recent_swatches` synchronization + secondary color assignment
//! - Blank / single-color canvas extraction rejection vs multi-color canvas extraction & count clamping
//! - Primary-color gradient palette generation
//! - `.gpl` / `.ase` / `.aseprite` / `.json` export with local-path extension normalization + roundtrip import & `open_file` routing
//! - Disk persistence (`user_data_dir/palettes/palettes_library.json`) across engine restart

use std::fs;
use std::path::PathBuf;

use misa_rin_core::{MisaRinEngine, mem_images};
use misa_rin_protocol::misarin::{
    CanvasCommands, Engine, PaletteExportFormat, ShapeVariant, SystemCommands, WorkspaceCommands,
};

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-palette-test-{}-{}-{}",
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

#[test]
fn test_builtin_palettes_and_deterministic_swatch_cache() {
    let dir = temp_test_dir("builtin");
    let engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let state = engine.state();

    assert_eq!(state.color.palette_cards.len(), 4);
    assert_eq!(state.color.palette_cards[0].id, "builtin_basic");
    assert_eq!(state.color.palette_cards[0].name, "基础常用色");
    assert!(state.color.palette_cards[0].is_builtin);
    assert_eq!(state.color.palette_cards[0].swatches.len(), 16);
    assert_eq!(state.color.palette_cards[0].color_count, 16);

    assert_eq!(state.color.palette_cards[1].id, "builtin_skin");
    assert_eq!(state.color.palette_cards[1].name, "人物肤色");
    assert!(state.color.palette_cards[1].is_builtin);
    assert_eq!(state.color.palette_cards[1].swatches.len(), 12);

    assert_eq!(state.color.palette_cards[2].id, "builtin_cel_rgb");
    assert_eq!(state.color.palette_cards[2].name, "赛璐璐色线");
    assert!(state.color.palette_cards[2].is_builtin);
    assert_eq!(state.color.palette_cards[2].swatches.len(), 3);
    assert_eq!(state.color.palette_cards[2].swatches[0].hex, "#FF0000");
    assert_eq!(state.color.palette_cards[2].swatches[1].hex, "#00FF00");
    assert_eq!(state.color.palette_cards[2].swatches[2].hex, "#0000FF");

    assert_eq!(state.color.palette_cards[3].id, "builtin_grayscale");
    assert_eq!(state.color.palette_cards[3].name, "灰度阶");
    assert!(state.color.palette_cards[3].is_builtin);
    assert_eq!(state.color.palette_cards[3].swatches.len(), 10);

    // `builtin_basic` remains active by default
    assert_eq!(state.color.active_palette_id, "builtin_basic");
    assert_eq!(state.color.active_palette_name, "基础常用色");
    assert_eq!(state.color.active_palette_color_count, 16);
    assert_eq!(state.color.active_palette_swatches.len(), 16);
    assert_eq!(state.panels.palette_open_revision, 0);

    // Swatch PNG URLs are deterministic and readable via bern::files::read_served
    let first = &state.color.active_palette_swatches[0];
    assert_eq!(first.index, 0);
    assert_eq!(first.argb, 0xFF14_1416u32 as i64);
    assert_eq!(first.hex, "#141416");
    assert_eq!(first.image_url.url, "misarin-mem:/swatch/FF141416.png");
    let repeated = mem_images::put_or_get_swatch_png(0xFF14_1416u32);
    assert_eq!(repeated.url, first.image_url.url);

    let png_bytes = bern::files::read_served(&first.image_url.url).expect("served swatch png");
    let decoded = image::load_from_memory(&png_bytes)
        .expect("decode swatch png")
        .to_rgba8();
    assert_eq!(decoded.dimensions(), (16, 16));
    assert_eq!(decoded.get_pixel(8, 8).0, [0x14, 0x14, 0x16, 0xFF]);

    // Recent swatches are populated on startup too
    assert!(!state.color.recent_swatches.is_empty());
    assert_eq!(
        state.color.recent_swatches.len(),
        state.color.recent_colors_argb.len()
    );
    for swatch in &state.color.recent_swatches {
        assert!(swatch.image_url.url.starts_with("misarin-mem:/swatch/"));
        assert!(bern::files::read_served(&swatch.image_url.url).is_some());
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_palette_crud_swatch_edits_recent_colors_and_persistence() {
    let dir = temp_test_dir("crud-persist");
    let created_id: String;

    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        assert!(engine.state().color.active_palette_is_builtin);

        // Create new palette -> activates & bumps palette_open_revision
        engine
            .create_palette_card("角色主色".into())
            .expect("create palette card");
        let s1 = engine.state();
        assert_eq!(s1.color.palette_cards.len(), 5);
        assert!(!s1.color.active_palette_is_builtin);
        created_id = s1.color.active_palette_id.clone();
        assert_eq!(s1.color.active_palette_name, "角色主色");
        assert_eq!(s1.color.active_palette_color_count, 0);
        assert_eq!(s1.panels.palette_open_revision, 1);

        // Rename palette (reject empty, accept valid)
        assert!(
            engine
                .rename_palette_card(created_id.clone(), "   ".into())
                .is_err()
        );
        engine
            .rename_palette_card(created_id.clone(), "女主配色".into())
            .expect("rename palette");
        assert_eq!(engine.state().color.active_palette_name, "女主配色");

        // Set primary & secondary colors -> recent_swatches updates deterministically
        engine
            .set_primary_color_argb(0xFFE8_4C6Fu32 as i64)
            .expect("set primary");
        engine
            .set_secondary_color_argb(0xFF33_6699u32 as i64)
            .expect("set secondary");
        {
            let s = engine.state();
            assert_eq!(s.color.primary_hex, "#E84C6F");
            assert_eq!(s.color.secondary_hex, "#336699");
            assert_eq!(s.color.recent_swatches[0].hex, "#E84C6F");
            assert_eq!(
                s.color.recent_swatches[0].image_url.url,
                "misarin-mem:/swatch/FFE84C6F.png"
            );
        }

        // Add primary color with empty card_id -> targets active palette
        engine
            .add_primary_color_to_palette(String::new())
            .expect("add primary to active");
        // Add explicit opaque and semi-transparent colors
        engine
            .add_color_to_palette(created_id.clone(), 0xFF4E_A8DEu32 as i64)
            .expect("add opaque color");
        engine
            .add_color_to_palette(created_id.clone(), 0x80FF_AA00u32 as i64)
            .expect("add translucent color");

        {
            let s = engine.state();
            assert_eq!(s.color.active_palette_swatches.len(), 3);
            assert_eq!(s.color.active_palette_swatches[0].hex, "#E84C6F");
            assert_eq!(s.color.active_palette_swatches[1].hex, "#4EA8DE");
            assert_eq!(
                s.color.active_palette_swatches[2].argb,
                0x80FF_AA00u32 as i64
            );
            assert_eq!(
                s.color.active_palette_swatches[2].image_url.url,
                "misarin-mem:/swatch/80FFAA00.png"
            );
            // Verify translucent swatch has checkerboard contrast
            let png = bern::files::read_served(&s.color.active_palette_swatches[2].image_url.url)
                .expect("translucent swatch served");
            let dec = image::load_from_memory(&png).unwrap().to_rgba8();
            assert_ne!(dec.get_pixel(0, 0).0, dec.get_pixel(4, 0).0);
        }

        // Remove middle swatch -> remaining swatches re-indexed 0, 1
        assert!(
            engine
                .remove_color_from_palette(created_id.clone(), 99)
                .is_err()
        );
        engine
            .remove_color_from_palette(created_id.clone(), 1)
            .expect("remove middle swatch");
        {
            let s = engine.state();
            assert_eq!(s.color.active_palette_swatches.len(), 2);
            assert_eq!(s.color.active_palette_swatches[0].index, 0);
            assert_eq!(s.color.active_palette_swatches[0].hex, "#E84C6F");
            assert_eq!(s.color.active_palette_swatches[1].index, 1);
            assert_eq!(
                s.color.active_palette_swatches[1].argb,
                0x80FF_AA00u32 as i64
            );
        }

        // Select built-in card silently (does not bump revision); open_palette_card bumps revision
        let rev_before = engine.state().panels.palette_open_revision;
        engine
            .select_palette_card("builtin_skin".into())
            .expect("select builtin_skin");
        assert_eq!(engine.state().color.active_palette_id, "builtin_skin");
        assert_eq!(engine.state().panels.palette_open_revision, rev_before);

        engine
            .open_palette_card(created_id.clone())
            .expect("open created card");
        assert_eq!(engine.state().color.active_palette_id, created_id);
        assert_eq!(engine.state().panels.palette_open_revision, rev_before + 1);

        // Verify disk file was written
        let lib_file = dir.join("palettes").join("palettes_library.json");
        assert!(
            lib_file.is_file(),
            "palettes_library.json must be persisted"
        );
    }

    // Restart engine on same user_data_dir and verify persistence roundtrip
    {
        let mut reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        let s = reloaded.state();
        assert_eq!(s.color.palette_cards.len(), 5);
        assert_eq!(s.color.active_palette_id, created_id);
        assert_eq!(s.color.active_palette_name, "女主配色");
        assert_eq!(s.color.active_palette_swatches.len(), 2);
        assert_eq!(s.color.active_palette_swatches[0].hex, "#E84C6F");
        assert_eq!(
            s.color.active_palette_swatches[1].argb,
            0x80FF_AA00u32 as i64
        );

        // Deleting active card falls back to remaining card & persists
        reloaded
            .remove_palette_card(created_id)
            .expect("remove active card");
        assert_eq!(reloaded.state().color.palette_cards.len(), 4);
        assert_eq!(reloaded.state().color.active_palette_id, "builtin_basic");
        assert!(reloaded.state().color.active_palette_is_builtin);

        // Built-in palette cards cannot be deleted
        let builtin_ids: Vec<String> = reloaded
            .state()
            .color
            .palette_cards
            .iter()
            .map(|c| c.id.clone())
            .collect();
        for id in builtin_ids {
            assert!(
                reloaded.remove_palette_card(id.clone()).is_err(),
                "built-in palette '{id}' must not be removable"
            );
        }
        assert_eq!(reloaded.state().color.palette_cards.len(), 4);

        // Adding primary color with empty card id appends to currently active palette card
        let swatches_before = reloaded.state().color.active_palette_swatches.len();
        reloaded
            .add_primary_color_to_palette(String::new())
            .expect("add primary color to active palette");
        assert_eq!(reloaded.state().color.palette_cards.len(), 4);
        assert!(reloaded.state().color.active_palette_is_builtin);
        assert_eq!(
            reloaded.state().color.active_palette_swatches.len(),
            swatches_before + 1
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_canvas_extraction_rejects_empty_and_extracts_multicolor_and_gradient() {
    let dir = temp_test_dir("extract-gradient");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // 1. Blank transparent canvas: MUST NOT create an empty card or bump open revision
    engine
        .new_canvas_with_options("Blank".into(), 64, 64, 0x0000_0000)
        .expect("new transparent canvas");
    let count_before = engine.state().color.palette_cards.len();
    let rev_before = engine.state().panels.palette_open_revision;
    engine
        .extract_palette_from_canvas(8)
        .expect("extract on blank canvas returns cleanly with notice");
    assert_eq!(engine.state().color.palette_cards.len(), count_before);
    assert_eq!(engine.state().panels.palette_open_revision, rev_before);
    assert!(
        engine.state().status_notice.contains("不足"),
        "expected clear insufficient-color notice, got: {}",
        engine.state().status_notice
    );

    // 2. Single uniform white canvas: still < 2 distinct colors, must not create card
    engine
        .new_canvas_with_options("White".into(), 64, 64, 0xFFFF_FFFFu32 as i64)
        .expect("new white canvas");
    engine
        .extract_palette_from_canvas(8)
        .expect("extract on single-color canvas");
    assert_eq!(engine.state().color.palette_cards.len(), count_before);
    assert_eq!(engine.state().panels.palette_open_revision, rev_before);

    // 3. Paint 4 distinct colored quadrants -> extraction succeeds, activates & opens floating window
    let quadrants = [
        (0xFFFF_0000u32, 0.0, 0.0, 31.0, 31.0),
        (0xFF00_CC44u32, 32.0, 0.0, 63.0, 31.0),
        (0xFF11_44FFu32, 0.0, 32.0, 31.0, 63.0),
        (0xFFFF_CC00u32, 32.0, 32.0, 63.0, 63.0),
    ];
    for (argb, x1, y1, x2, y2) in quadrants {
        engine.set_primary_color_argb(argb as i64).unwrap();
        engine
            .canvas_draw_shape(ShapeVariant::Rectangle, true, x1, y1, x2, y2, 1.0, false)
            .unwrap();
    }

    // Clamp test: requesting 1 clamps to 2
    engine
        .extract_palette_from_canvas(1)
        .expect("clamped extract");
    assert_eq!(engine.state().color.palette_cards.len(), count_before + 1);
    assert_eq!(engine.state().color.active_palette_color_count, 2);
    assert_eq!(engine.state().panels.palette_open_revision, rev_before + 1);

    // Request 4 colors
    engine.extract_palette_from_canvas(4).expect("extract 4");
    assert_eq!(engine.state().color.palette_cards.len(), count_before + 2);
    assert!(engine.state().color.active_palette_color_count >= 4);
    assert_eq!(engine.state().panels.palette_open_revision, rev_before + 2);

    // 4. Primary-color gradient palette
    engine
        .set_primary_color_argb(0xFF40_8CDCu32 as i64)
        .unwrap();
    engine
        .generate_gradient_palette()
        .expect("gradient palette");
    let s_grad = engine.state();
    assert_eq!(s_grad.color.palette_cards.len(), count_before + 3);
    assert!(s_grad.color.active_palette_color_count >= 10);
    assert_eq!(s_grad.color.active_palette_swatches[0].hex, "#408CDC");
    assert_eq!(s_grad.panels.palette_open_revision, rev_before + 3);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_palette_export_extension_normalization_and_roundtrip_import_and_open_file() {
    let dir = temp_test_dir("io-roundtrip");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    let source_card_id = "builtin_skin".to_string();
    let expected_argbs: Vec<i64> = engine
        .state()
        .color
        .palette_cards
        .iter()
        .find(|c| c.id == source_card_id)
        .unwrap()
        .colors_argb
        .clone();

    // Deliberately pass mismatched `.gpl` suffix for all 4 formats to verify local extension normalization
    let cases = [
        (
            PaletteExportFormat::Gpl,
            dir.join("exp_gpl"),
            dir.join("exp_gpl.gpl"),
        ),
        (
            PaletteExportFormat::Ase,
            dir.join("exp_ase.gpl"),
            dir.join("exp_ase.ase"),
        ),
        (
            PaletteExportFormat::Aseprite,
            dir.join("exp_aseprite.gpl"),
            dir.join("exp_aseprite.aseprite"),
        ),
        (
            PaletteExportFormat::Json,
            dir.join("exp_json.gpl"),
            dir.join("exp_json.json"),
        ),
    ];

    for (fmt, requested_path, expected_path) in &cases {
        engine
            .export_palette_file(
                source_card_id.clone(),
                fmt.clone(),
                requested_path.to_string_lossy().into_owned(),
            )
            .expect("export palette");
        assert!(
            expected_path.is_file(),
            "expected normalized export file at {}",
            expected_path.display()
        );
        if requested_path != expected_path {
            assert!(
                !requested_path.exists(),
                "must not write mismatched extension file {}",
                requested_path.display()
            );
        }
    }

    // Roundtrip via import_palette_file for all 4 formats
    for (_, _, exported_path) in &cases {
        let before_len = engine.state().color.palette_cards.len();
        let before_rev = engine.state().panels.palette_open_revision;
        engine
            .import_palette_file(exported_path.to_string_lossy().into_owned())
            .expect("import exported palette");
        let s = engine.state();
        assert_eq!(s.color.palette_cards.len(), before_len + 1);
        assert_eq!(s.panels.palette_open_revision, before_rev + 1);
        let imported = s
            .color
            .palette_cards
            .iter()
            .find(|c| c.id == s.color.active_palette_id)
            .unwrap();
        assert_eq!(imported.colors_argb, expected_argbs);
        assert_eq!(imported.swatches.len(), expected_argbs.len());
    }

    // Route `.gpl`, `.ase`, `.aseprite` through `open_file` (file association / drag-drop)
    for (_, _, exported_path) in &cases[..3] {
        let before_len = engine.state().color.palette_cards.len();
        let before_rev = engine.state().panels.palette_open_revision;
        engine
            .open_file(exported_path.to_string_lossy().into_owned())
            .expect("open_file palette");
        assert_eq!(engine.state().color.palette_cards.len(), before_len + 1);
        assert_eq!(engine.state().panels.palette_open_revision, before_rev + 1);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn regrouping_a_legacy_swatch_keeps_its_name_without_the_old_group() {
    let dir = temp_test_dir("legacy-regroup");
    let file = dir.join("one.json");
    fs::write(
        &file,
        r##"{"colors":[{"hex":"#C7E4FA","group":"冰蓝发","name":"底色"}]}"##,
    )
    .unwrap();
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .import_palette_file(file.to_string_lossy().into_owned())
        .unwrap();
    let card = engine.state().color.palette_cards.last().unwrap();
    assert_eq!(card.swatches[0].tooltip, "冰蓝发 · 底色 · #C7E4FA");
    engine
        .set_palette_swatch_group(
            card.id.clone(),
            card.swatches[0].id.clone(),
            "眼珠".into(),
            "浅蓝".into(),
            "midtone".into(),
        )
        .unwrap();
    let swatch = &engine.state().color.active_palette_swatches[0];
    assert_eq!(swatch.name, "底色");
    assert!(!swatch.tooltip.contains("冰蓝发"));
    assert!(swatch.tooltip.contains("眼珠 · 浅蓝"));
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn grouped_palette_edit_reindex_and_json_roundtrip() {
    let dir = temp_test_dir("group-edit");
    let file = dir.join("ink.json");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.create_palette_card("水色".into()).unwrap();
    let id = engine.state().color.active_palette_id.clone();
    for argb in [0xFF9A_BCE0_u32, 0x80C7_E4FA, 0xFFEB_F5FF, 0xFF9A_BCE0] {
        engine
            .add_color_to_palette(id.clone(), argb as i64)
            .unwrap();
    }
    let original = engine.state().color.active_palette_swatches.clone();
    engine
        .edit_palette_swatch(id.clone(), original[0].id.clone())
        .unwrap();
    let card = engine.state().color.palette_cards.last().unwrap();
    assert_eq!(card.editing_swatch.as_ref().unwrap().hex, "#9ABCE0");
    engine
        .edit_palette_swatch(id.clone(), String::new())
        .unwrap();
    let card = engine.state().color.palette_cards.last().unwrap();
    assert!(card.editing_swatch.is_none() && !card.has_groups);

    for (swatch, tone) in original.iter().zip(["shadow", "midtone", "light"]) {
        engine
            .set_palette_swatch_group(
                id.clone(),
                swatch.id.clone(),
                " 头发 ".into(),
                " 冰蓝 ".into(),
                tone.into(),
            )
            .unwrap();
    }
    let card = engine.state().color.palette_cards.last().unwrap();
    assert_eq!(card.categories.len(), 2);
    assert_eq!(card.categories[0].name, "头发");
    assert!(card.show_tone_header);
    assert_eq!(card.groups[0].name, "冰蓝");
    let shades = &card.groups[0].swatches;
    assert_eq!(
        shades.iter().map(|s| s.index).collect::<Vec<_>>(),
        [2, 1, 0]
    );
    assert_eq!(shades[1].argb, 0x80C7_E4FA);
    let ungrouped = card.categories[1].id.clone();
    engine
        .select_palette_category(id.clone(), ungrouped)
        .unwrap();
    let card = engine.state().color.palette_cards.last().unwrap();
    assert_eq!(card.groups[0].swatches[0].index, 3);
    assert!(!card.show_tone_header);
    assert!(
        engine
            .select_palette_category(id.clone(), "missing".into())
            .is_err()
    );
    engine.remove_color_from_palette(id.clone(), 3).unwrap();
    engine
        .export_palette_file(
            id.clone(),
            PaletteExportFormat::Json,
            file.to_string_lossy().into_owned(),
        )
        .unwrap();
    drop(engine);

    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let stored = engine.state().color.palette_cards.last().unwrap();
    assert!(stored.show_tone_header);
    assert_eq!(stored.groups[0].swatches[0].tone, "light");
    assert_eq!(stored.swatches[0].tone, "shadow");
    engine
        .import_palette_file(file.to_string_lossy().into_owned())
        .unwrap();
    let card = engine.state().color.palette_cards.last().unwrap();
    assert_eq!(card.categories[0].name, "头发");
    assert_eq!(card.groups[0].name, "冰蓝");
    assert_eq!(card.groups[0].swatches[1].argb, 0x80C7_E4FA);
    let imported_id = card.id.clone();
    engine
        .remove_color_from_palette(imported_id.clone(), 1)
        .unwrap();
    let card = engine.state().color.palette_cards.last().unwrap();
    assert!(!card.show_tone_header);
    assert_eq!(card.groups[0].swatches[0].index, 1);
    assert_eq!(card.groups[0].swatches[1].tone, "shadow");
    assert_eq!(card.groups[0].swatches[0].hex, "#EBF5FF");
    engine
        .add_primary_color_to_palette(imported_id.clone())
        .unwrap();
    let card = engine.state().color.palette_cards.last().unwrap();
    assert_eq!(card.groups[0].swatches[0].index, 2);
    assert!(card.swatches[2].category.is_empty());
    for swatch in card.swatches[..2].to_vec() {
        engine
            .set_palette_swatch_group(
                imported_id.clone(),
                swatch.id,
                String::new(),
                String::new(),
                String::new(),
            )
            .unwrap();
    }
    assert!(
        !engine
            .state()
            .color
            .palette_cards
            .last()
            .unwrap()
            .has_groups
    );
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}
