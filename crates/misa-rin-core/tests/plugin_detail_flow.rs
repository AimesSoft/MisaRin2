//! End-to-end tests for the Plugin Detail window flow:
//! - Loading store listings with `readme`, `repository`, `license`, `media`, `menus`, `permissions`
//! - Opening plugin detail, bumping `detail_open_revision`, fetching README Markdown + screenshots + animated GIFs
//! - Multi-frame GIF playback tick (`plugin_detail_tick_gif`), pause/resume, and gallery media switching
//! - External URL validation (`open_external_url`)

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use misa_rin_core::MisaRinEngine;
use misa_rin_protocol::misarin::{Engine, PluginDetailBlockKind, SystemCommands};

fn make_two_frame_gif_bytes() -> Vec<u8> {
    use std::io::Cursor;
    let mut out = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(Cursor::new(&mut out));
        let f1 = image::RgbaImage::from_pixel(32, 24, image::Rgba([220, 60, 60, 255]));
        let f2 = image::RgbaImage::from_pixel(32, 24, image::Rgba([60, 120, 220, 255]));
        encoder
            .encode_frame(image::Frame::from_parts(
                f1,
                0,
                0,
                image::Delay::from_numer_denom_ms(80, 1),
            ))
            .unwrap();
        encoder
            .encode_frame(image::Frame::from_parts(
                f2,
                0,
                0,
                image::Delay::from_numer_denom_ms(80, 1),
            ))
            .unwrap();
    }
    out
}

fn make_png_bytes(rgb: [u8; 3]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(32 * 24 * 4);
    for _ in 0..(32 * 24) {
        rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    misa_rin_formats::export::encode_png_rgba(&rgba, 32, 24).unwrap()
}

fn poll_until(
    engine: &mut MisaRinEngine,
    timeout: Duration,
    pred: impl Fn(&MisaRinEngine) -> bool,
) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        engine.wake();
        if pred(engine) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn plugin_detail_loads_markdown_screenshots_and_animates_gif() {
    let base =
        std::env::temp_dir().join(format!("misarin_plugin_detail_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let repo_dir = base.join("repo");
    let plugin_dir = repo_dir.join("plugins/demo-3d");
    let media_dir = plugin_dir.join("media");
    let user_dir = base.join("user_data");
    fs::create_dir_all(&media_dir).unwrap();
    fs::create_dir_all(&user_dir).unwrap();

    fs::write(media_dir.join("demo.gif"), make_two_frame_gif_bytes()).unwrap();
    fs::write(media_dir.join("shot.png"), make_png_bytes([40, 180, 120])).unwrap();
    fs::write(
        plugin_dir.join("README.md"),
        r#"# Demo 3D Plugin

完整说明段落，包含 [GitHub 主页](https://github.com/AimesSoft/misarin2_plugin)。

![内联截图](media/shot.png)

## 特性

- 支持实时旋转
- 支持动图预览
"#,
    )
    .unwrap();

    let index_json = serde_json::json!({
        "version": 1,
        "plugins": [{
            "id": "demo-3d",
            "title": "Demo 3D",
            "name": "Demo 3D",
            "description": "用于测试详情大窗口的完整插件简介",
            "version": "1.2.3",
            "author": "MisaRin",
            "kind": "plugin",
            "category": "3d",
            "license": "MIT",
            "minHostVersion": "0.5.0",
            "permissions": ["host3d", "canvas.insert_layer"],
            "menus": [{"id": "open", "label": "打开演示", "menu": "reference"}],
            "readme": "README.md",
            "repository": "https://github.com/AimesSoft/misarin2_plugin/tree/main/plugins/demo-3d",
            "media": [
                {"src": "media/demo.gif", "kind": "gif", "caption": "动态预览"},
                {"src": "media/shot.png", "kind": "image", "caption": "静态截图"}
            ],
            "package": "dist/demo-3d-1.2.3.msr",
            "path": "plugins/demo-3d",
            "sha256": "deadbeef",
            "size": 102400
        }]
    });
    let index_path = repo_dir.join("plugins.json");
    fs::write(
        &index_path,
        serde_json::to_string_pretty(&index_json).unwrap(),
    )
    .unwrap();

    // SAFETY: isolated test process setting MISARIN_PLUGIN_INDEX before refresh_plugin_store
    unsafe {
        std::env::set_var("MISARIN_PLUGIN_INDEX", index_path.to_str().unwrap());
    }

    let mut engine = MisaRinEngine::with_user_data_dir(Some(user_dir));
    engine.refresh_plugin_store().unwrap();
    poll_until(&mut engine, Duration::from_secs(5), |e| {
        e.state().plugins.store_loaded && e.state().plugins.has_store_items
    });
    assert_eq!(engine.state().plugins.store_items.len(), 1);
    assert_eq!(engine.state().plugins.store_items[0].license, "MIT");

    engine.open_plugin_detail("demo-3d".to_string()).unwrap();
    assert!(engine.state().plugins.detail_open_revision > 0);

    poll_until(&mut engine, Duration::from_secs(5), |e| {
        let d = &e.state().plugins.detail;
        d.has_readme_blocks && d.media.iter().all(|m| !m.loading)
    });

    let d = &engine.state().plugins.detail;
    assert_eq!(d.plugin_id, "demo-3d");
    assert_eq!(d.license, "MIT");
    assert_eq!(d.min_host_version, "0.5.0");
    assert_eq!(d.permissions.len(), 2);
    assert_eq!(d.menus.len(), 1);
    assert_eq!(
        d.repository_url,
        "https://github.com/AimesSoft/misarin2_plugin/tree/main/plugins/demo-3d"
    );
    assert!(
        d.blocks
            .iter()
            .any(|b| b.kind == PluginDetailBlockKind::Heading1)
    );
    assert!(
        d.blocks
            .iter()
            .any(|b| b.kind == PluginDetailBlockKind::Image)
    );
    assert_eq!(d.media.len(), 2);
    assert!(d.selected_media_is_gif);
    assert_eq!(d.selected_media_frame_count, 2);
    assert!(d.has_playing_gif);

    // Tick GIF and verify frame URL advances!
    let frame0_url = d.selected_media_url.url.clone();
    engine.plugin_detail_tick_gif(90).unwrap();
    let frame1_url = engine.state().plugins.detail.selected_media_url.url.clone();
    assert_ne!(frame0_url, frame1_url, "GIF frame URL must advance on tick");

    // Pause GIF playback
    engine.toggle_plugin_detail_gif_playing().unwrap();
    assert!(!engine.state().plugins.detail.gif_playing);
    assert!(!engine.state().plugins.detail.has_playing_gif);

    // Switch gallery to static screenshot
    engine.select_plugin_detail_media(1).unwrap();
    assert_eq!(engine.state().plugins.detail.selected_media_index, 1);
    assert!(!engine.state().plugins.detail.selected_media_is_gif);
    assert_eq!(
        engine.state().plugins.detail.selected_media_caption,
        "静态截图"
    );

    // Reject non-https external URL
    assert!(
        engine
            .open_external_url("http://example.com".to_string())
            .is_err()
    );
    assert!(
        engine
            .open_external_url("javascript:alert(1)".to_string())
            .is_err()
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn real_misarin2_plugin_repo_index_parses_cleanly() {
    let real_index = PathBuf::from("/Library/Afolder/RustProject/misarin2_plugin/plugins.json");
    if !real_index.is_file() {
        return;
    }
    let raw = fs::read(&real_index).unwrap();
    let idx: misa_rin_core::plugin_store::StoreIndex = serde_json::from_slice(&raw).unwrap();
    let source: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let listings = source["plugins"].as_array().unwrap();
    assert!(!listings.is_empty());
    assert_eq!(idx.plugins.len(), listings.len());
    let mut ids = std::collections::HashSet::new();
    for (p, listing) in idx.plugins.iter().zip(listings) {
        assert_eq!(listing["id"], p.id);
        assert!(!p.id.trim().is_empty());
        assert!(ids.insert(&p.id), "duplicate plugin id: {}", p.id);
        assert!(
            p.readme.as_deref() == Some("README.md"),
            "{} missing readme",
            p.id
        );
        assert!(
            p.repository
                .as_deref()
                .is_some_and(|r| r.starts_with("https://github.com/AimesSoft/misarin2_plugin/")),
            "{} missing github repository url",
            p.id
        );
        assert!(
            !p.media.is_empty(),
            "{} should have showcase media assets",
            p.id
        );
    }
}

#[test]
fn plugin_detail_switches_localized_readme_and_falls_back_cleanly() {
    use misa_rin_core::plugin_manager::{PluginManager, default_plugin_modal_state};
    use misa_rin_core::plugin_store::StoreIndex;

    let base = std::env::temp_dir().join(format!(
        "misarin_plugin_detail_i18n_flow_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&base);
    let repo_dir = base.join("repo");
    let plugin_dir = repo_dir.join("plugins/demo-i18n");
    let media_dir = plugin_dir.join("media");
    let user_dir = base.join("user_data");
    fs::create_dir_all(&media_dir).unwrap();
    fs::create_dir_all(&user_dir).unwrap();

    fs::write(media_dir.join("shot.png"), make_png_bytes([80, 140, 220])).unwrap();
    fs::write(plugin_dir.join("README.md"), "# 中文默认文档\n\n默认段落。").unwrap();
    fs::write(
        plugin_dir.join("README.en.md"),
        "# English Documentation\n\nEnglish paragraph.",
    )
    .unwrap();

    let index_json = serde_json::json!({
        "version": 1,
        "plugins": [{
            "id": "demo-i18n",
            "title": "默认插件",
            "description": "默认简介",
            "version": "1.0.0",
            "author": "MisaRin",
            "kind": "plugin",
            "category": "3d",
            "readme": "README.md",
            "menus": [{"id": "open", "label": "打开", "menu": "reference"}],
            "media": [{"src": "media/shot.png", "kind": "image", "caption": "默认图注"}],
            "i18n": {
                "zh-Hans": {
                    "title": "多语言演示插件",
                    "description": "简体简介",
                    "readme": "README.md",
                    "menus": {"open": "打开演示"},
                    "media": {"media/shot.png": "简体截图"}
                },
                "zh-Hant": {
                    "title": "多語言演示外掛"
                },
                "en": {
                    "title": "Localized Demo Plugin",
                    "description": "English summary",
                    "readme": "README.en.md",
                    "menus": {"open": "Open Demo"},
                    "media": {"media/shot.png": "English screenshot"}
                },
                "ja": {
                    "title": "多言語デモプラグイン",
                    "readme": "README.ja.md"
                }
            },
            "package": "dist/demo-i18n-1.0.0.msr",
            "path": "plugins/demo-i18n",
            "sha256": "deadbeef",
            "size": 2048
        }]
    });
    let idx: StoreIndex = serde_json::from_value(index_json).unwrap();

    let mut mgr = PluginManager::initialize(&user_dir);
    mgr.store.listings = idx.plugins;
    mgr.store.base_url = format!("{}/", repo_dir.display());
    mgr.store.loaded = true;

    let wait_detail = |m: &mut PluginManager| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            m.poll_background_work();
            if !m.detail.has_active_jobs() {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    };

    mgr.open_detail("demo-i18n").unwrap();
    wait_detail(&mut mgr);

    let modal = default_plugin_modal_state();
    let st_zh = mgr.build_protocol_state(&[], &modal);
    assert_eq!(st_zh.store_items[0].title, "多语言演示插件");
    assert_eq!(st_zh.detail.title, "多语言演示插件");
    assert_eq!(st_zh.detail.menus[0].label, "打开演示");
    assert_eq!(st_zh.detail.selected_media_caption, "简体截图");
    assert_eq!(st_zh.detail.blocks[0].text, "中文默认文档");

    // Switch to English -> loads README.en.md and localized captions
    mgr.set_locale("en");
    wait_detail(&mut mgr);
    let st_en = mgr.build_protocol_state(&[], &modal);
    assert_eq!(st_en.store_items[0].title, "Localized Demo Plugin");
    assert_eq!(st_en.store_items[0].description, "English summary");
    assert_eq!(st_en.detail.title, "Localized Demo Plugin");
    assert_eq!(st_en.detail.menus[0].label, "Open Demo");
    assert_eq!(st_en.detail.selected_media_caption, "English screenshot");
    assert_eq!(st_en.detail.readme_path, "README.en.md");
    assert_eq!(st_en.detail.blocks[0].text, "English Documentation");

    // Switch to Japanese -> README.ja.md does not exist, falls back cleanly to README.md
    mgr.set_locale("ja");
    wait_detail(&mut mgr);
    let st_ja = mgr.build_protocol_state(&[], &modal);
    assert_eq!(st_ja.store_items[0].title, "多言語デモプラグイン");
    assert_eq!(st_ja.store_items[0].description, "English summary");
    assert_eq!(st_ja.detail.readme_path, "README.md");
    assert!(st_ja.detail.readme_error.is_empty());
    assert_eq!(st_ja.detail.blocks[0].text, "中文默认文档");

    // Switch to zh-Hant -> title from zh-Hant, description/menu fall back to zh-Hans
    mgr.set_locale("zh-Hant");
    wait_detail(&mut mgr);
    let st_hant = mgr.build_protocol_state(&[], &modal);
    assert_eq!(st_hant.store_items[0].title, "多語言演示外掛");
    assert_eq!(st_hant.store_items[0].description, "简体简介");
    assert_eq!(st_hant.detail.menus[0].label, "打开演示");

    let _ = fs::remove_dir_all(&base);
}
