use std::io::Write;

use super::loader::load_plugin_from_zip_bytes;
use super::*;

#[test]
fn in_memory_msr_zip_loads_manifest_icon_and_vfs_assets() {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("pack.json", opts).unwrap();
        zw.write_all(
            br#"{
              "id": "demo-vfs-plugin",
              "title": "Demo VFS",
              "version": "1.0.0",
              "entry": "main.js",
              "icon": "icon.svg",
              "permissions": ["host3d"],
              "menus": [{"id": "open", "label": "Open", "menu": "reference"}]
            }"#,
        )
        .unwrap();
        zw.start_file("main.js", opts).unwrap();
        zw.write_all(b"globalThis.onMenuAction = async () => {};")
            .unwrap();
        zw.start_file("icon.svg", opts).unwrap();
        zw.write_all(b"<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'></svg>")
            .unwrap();
        zw.start_file("assets/materials/index.json", opts).unwrap();
        zw.write_all(br#"["default"]"#).unwrap();
        zw.start_file("assets/font/Demo_Font.json", opts).unwrap();
        zw.write_all(br#"{"glyphs":{}}"#).unwrap();
        zw.finish().unwrap();
    }
    let zip_bytes = cursor.into_inner();
    let persisted = PersistedPluginsState::default();
    let loaded = load_plugin_from_zip_bytes(&zip_bytes, None, &persisted).unwrap();
    assert_eq!(loaded.manifest.id, "demo-vfs-plugin");
    assert!(!loaded.has_error);
    let vfs = loaded.assets_vfs.expect("assets_vfs populated");
    assert!(vfs.contains_key("materials/index.json"));
    assert!(vfs.contains_key("font/Demo_Font.json"));

    let cube_host = crate::cube3d_host::Cube3dHost::load_with_plugin_assets(
        Path::new("/nonexistent"),
        None,
        Some(vfs),
        false,
    );
    assert!(cube_host.available_fonts().iter().any(|f| f == "Demo_Font"));
}

#[test]
fn plugin_manager_locale_switch_and_pack_brush_localization_collection() {
    let base = std::env::temp_dir().join(format!(
        "misarin_plugin_mgr_i18n_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let pack_dir = base.join("plugins/demo-brush-pack");
    std::fs::create_dir_all(&pack_dir).unwrap();
    std::fs::write(
        pack_dir.join("pack.json"),
        r#"{
          "schema_version": 1,
          "id": "demo-brush-pack",
          "title": "默认笔刷包",
          "description": "默认描述",
          "version": "1.0.0",
          "kind": "brush_pack",
          "category": "brush",
          "readme": "README.md",
          "brush_i18n": "brush_lang.json",
          "media": [{"src": "media/demo.png", "kind": "image", "caption": "默认图注"}],
          "menus": [{"id": "open", "label": "默认菜单", "menu": "tools"}],
          "i18n": {
            "zh-Hans": {
              "title": "经典笔刷包",
              "description": "简体描述",
              "readme": "README.md",
              "menus": {"open": "打开笔刷包"},
              "media": {"media/demo.png": "简体预览"}
            },
            "en": {
              "title": "Classic Brush Pack",
              "description": "English description",
              "readme": "README.en.md",
              "menus": {"open": "Open Brush Pack"},
              "media": {"media/demo.png": "English preview"}
            },
            "ja": {
              "title": "クラシックブラシパック",
              "readme": "README.ja.md"
            }
          }
        }"#,
    )
    .unwrap();
    std::fs::write(
        pack_dir.join("brush_lang.json"),
        r#"{
          "schema_version": 1,
          "brushes": {
            "a)_Eraser_Circle": {
              "zh-Hans": "圆形橡皮擦",
              "en": "Circle Eraser",
              "ja": "円形消しゴム"
            }
          }
        }"#,
    )
    .unwrap();
    std::fs::write(pack_dir.join("README.md"), "# 简体说明").unwrap();
    std::fs::write(pack_dir.join("README.en.md"), "# English Readme").unwrap();

    let mut mgr = PluginManager::initialize(&base);

    // Verify brush_lang.json collection
    let tables = mgr.collect_pack_brush_localizations();
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].0, "demo-brush-pack");
    assert_eq!(
        tables[0].1.resolve("a__Eraser_Circle", "ja"),
        Some("円形消しゴム")
    );

    // Verify localized_pack_title
    assert_eq!(
        mgr.localized_pack_title("demo-brush-pack", "zh-Hans")
            .as_deref(),
        Some("经典笔刷包")
    );
    assert_eq!(
        mgr.localized_pack_title("demo-brush-pack", "en").as_deref(),
        Some("Classic Brush Pack")
    );
    assert_eq!(
        mgr.localized_pack_title("demo-brush-pack", "ja").as_deref(),
        Some("クラシックブラシパック")
    );

    // Open detail in zh-Hans, verify protocol state
    mgr.open_detail("demo-brush-pack").unwrap();
    let rev_after_open = mgr.detail.open_revision;
    let wait_readme = |m: &mut PluginManager| {
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(3) {
            m.poll_background_work();
            if !m.detail.has_active_jobs() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    };
    wait_readme(&mut mgr);

    let modal = default_plugin_modal_state();
    let state_zh = mgr.build_protocol_state(&[], &modal);
    let item_zh = state_zh
        .items
        .iter()
        .find(|i| i.id == "demo-brush-pack")
        .unwrap();
    assert_eq!(item_zh.title, "经典笔刷包");
    assert_eq!(item_zh.description, "简体描述");
    assert_eq!(item_zh.menus[0].label, "打开笔刷包");
    assert_eq!(state_zh.detail.title, "经典笔刷包");
    assert_eq!(state_zh.detail.selected_media_caption, "简体预览");
    assert_eq!(state_zh.detail.blocks[0].text, "简体说明");

    // Switch locale to English -> reloads README.en.md & media caption WITHOUT bumping open_revision
    mgr.set_locale("en-US");
    assert_eq!(mgr.detail.open_revision, rev_after_open);
    wait_readme(&mut mgr);
    let state_en = mgr.build_protocol_state(&[], &modal);
    let item_en = state_en
        .items
        .iter()
        .find(|i| i.id == "demo-brush-pack")
        .unwrap();
    assert_eq!(item_en.title, "Classic Brush Pack");
    assert_eq!(item_en.description, "English description");
    assert_eq!(item_en.menus[0].label, "Open Brush Pack");
    assert_eq!(state_en.detail.title, "Classic Brush Pack");
    assert_eq!(state_en.detail.selected_media_caption, "English preview");
    assert_eq!(state_en.detail.readme_path, "README.en.md");
    assert_eq!(state_en.detail.blocks[0].text, "English Readme");

    // Switch locale to Japanese (README.ja.md does NOT exist) -> falls back to README.md without error!
    mgr.set_locale("ja");
    wait_readme(&mut mgr);
    let state_ja = mgr.build_protocol_state(&[], &modal);
    assert_eq!(state_ja.detail.title, "クラシックブラシパック");
    assert_eq!(state_ja.detail.description, "English description");
    assert_eq!(state_ja.detail.readme_path, "README.md");
    assert!(state_ja.detail.readme_error.is_empty());
    assert_eq!(state_ja.detail.blocks[0].text, "简体说明");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn zip_plugin_loads_bucket_textures_with_plugin_id_and_blocks_traversal() {
    use std::io::Write as _;

    let build_zip = |bucket_textures_field: &str| -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("pack.json", opts).unwrap();
            let manifest = format!(
                r#"{{
                    "schema_version": 1,
                    "id": "zip-plaid-pack",
                    "title": "Zip Plaid",
                    "version": "1.0.0",
                    "default_enabled": true,
                    "bucketTextures": "{bucket_textures_field}"
                }}"#
            );
            zip.write_all(manifest.as_bytes()).unwrap();
            zip.start_file("textures/bucket_textures.json", opts)
                .unwrap();
            zip.write_all(
                br##"{
                    "schema_version": 1,
                    "presets": [
                        {
                            "id": "zip_tartan",
                            "name": "Zip Tartan",
                            "structure_id": "tartan_classic",
                            "base_color": "#8B1E2D",
                            "primary_color": "#1E2D42",
                            "secondary_color": "#1F4D36",
                            "accent_color": "#E8C96B",
                            "is_custom": true,
                            "bands": [
                                { "center": 0.25, "width": 0.2, "role": "primary", "opacity": 0.9, "axis": "both" }
                            ]
                        }
                    ]
                }"##,
            )
            .unwrap();
            zip.finish().unwrap();
        }
        cursor.into_inner()
    };

    let persisted = PersistedPluginsState::default();
    let ok_bytes = build_zip("textures/bucket_textures.json");
    let loaded = super::loader::load_plugin_from_zip_bytes(&ok_bytes, None, &persisted).unwrap();
    assert!(!loaded.has_error);
    assert_eq!(loaded.bucket_textures.len(), 1);
    assert_eq!(loaded.bucket_textures[0].id, "zip_tartan");
    assert_eq!(
        loaded.bucket_textures[0].plugin_id.as_deref(),
        Some("zip-plaid-pack")
    );
    assert!(!loaded.bucket_textures[0].is_custom);

    let bad_bytes = build_zip("../textures/bucket_textures.json");
    let bad_loaded =
        super::loader::load_plugin_from_zip_bytes(&bad_bytes, None, &persisted).unwrap();
    assert!(bad_loaded.bucket_textures.is_empty());
}
