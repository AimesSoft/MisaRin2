//! Deterministic local mock-HTTP integration tests for MisaRin2's accelerated plugin store:
//! 1. Unsigned / badly-signed plaintext HTTP mirrors are strictly rejected and fall back.
//! 2. Valid Ed25519-signed `/v1/bootstrap.json` parses catalog + inline icons in 1 request,
//!    persists disk cache, and fetches non-inlined icons concurrently without blocking listing.
//! 3. Second open hydrates immediately (0 ms) from disk cache, sends `If-None-Match`,
//!    and preserves cache on `304 Not Modified`.
//! 4. Sticky healthy mirror (`PREFERRED_ORIGIN`) skips previously-failed nodes on subsequent requests.
//! 5. Plugin detail prefers installed local files (0 network hits) and caches remote README/media
//!    under `store_cache/detail/<plugin_id>/<version>/` so reopening hits disk cache directly.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};
use misa_rin_core::plugin_detail::{DetailFetchRequest, PluginDetailLoader};
use misa_rin_core::plugin_manager::PluginManager;
use misa_rin_core::plugin_store::{self, PluginMediaManifest, StoreOrigin};

/// Serialize tests that touch global `PREFERRED_ORIGIN` so parallel test threads stay deterministic.
static STICKY_TEST_GUARD: Mutex<()> = Mutex::new(());

fn unique_temp_dir(tag: &str) -> PathBuf {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "misarin_store_accel_{tag}_{}_{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_signing_key(seed: u8) -> (SigningKey, String) {
    let sk = SigningKey::from_bytes(&[seed; 32]);
    let pk_hex: String = sk
        .verifying_key()
        .to_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    (sk, pk_hex)
}

fn sign_body_b64(sk: &SigningKey, body: &[u8]) -> String {
    let sig = sk.sign(body);
    base64::engine::general_purpose::STANDARD.encode(sig.to_bytes())
}

fn make_png_bytes(rgb: [u8; 3]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for _ in 0..(16 * 16) {
        rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    misa_rin_formats::export::encode_png_rgba(&rgba, 16, 16).unwrap()
}

struct MockResponse {
    status: u16,
    content_type: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl MockResponse {
    fn ok_json(body: Vec<u8>, headers: Vec<(String, String)>) -> Self {
        Self {
            status: 200,
            content_type: "application/json; charset=utf-8".to_string(),
            headers,
            body,
        }
    }

    fn ok_bytes(content_type: &str, body: Vec<u8>) -> Self {
        Self {
            status: 200,
            content_type: content_type.to_string(),
            headers: Vec::new(),
            body,
        }
    }

    fn not_modified(etag: &str) -> Self {
        Self {
            status: 304,
            content_type: String::new(),
            headers: vec![("ETag".to_string(), etag.to_string())],
            body: Vec::new(),
        }
    }

    fn status_only(status: u16) -> Self {
        Self {
            status,
            content_type: "text/plain".to_string(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }
}

struct MockHttpServer {
    origin: String,
    hits: Arc<AtomicUsize>,
    seen_if_none_match: Arc<Mutex<Vec<Option<String>>>>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl MockHttpServer {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(&str, &HashMap<String, String>) -> MockResponse + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();

        let hits = Arc::new(AtomicUsize::new(0));
        let seen_if_none_match = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));

        let hits_bg = Arc::clone(&hits);
        let seen_bg = Arc::clone(&seen_if_none_match);
        let stop_bg = Arc::clone(&stop);

        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                        let mut reader = BufReader::new(stream.try_clone().unwrap());
                        let mut req_line = String::new();
                        if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                            continue;
                        }
                        let path = req_line
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/")
                            .to_string();
                        let mut headers = HashMap::new();
                        loop {
                            let mut line = String::new();
                            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                                break;
                            }
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                break;
                            }
                            if let Some((k, v)) = trimmed.split_once(':') {
                                headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                            }
                        }

                        hits_bg.fetch_add(1, Ordering::SeqCst);
                        if let Ok(mut guard) = seen_bg.lock() {
                            guard.push(headers.get("if-none-match").cloned());
                        }

                        let resp = handler(&path, &headers);
                        let reason = match resp.status {
                            200 => "OK",
                            304 => "Not Modified",
                            404 => "Not Found",
                            503 => "Service Unavailable",
                            _ => "Error",
                        };
                        let mut head = format!(
                            "HTTP/1.1 {} {}\r\nConnection: close\r\n",
                            resp.status, reason
                        );
                        if !resp.content_type.is_empty() {
                            head.push_str(&format!("Content-Type: {}\r\n", resp.content_type));
                        }
                        if resp.status != 304 {
                            head.push_str(&format!("Content-Length: {}\r\n", resp.body.len()));
                        }
                        for (k, v) in &resp.headers {
                            head.push_str(&format!("{k}: {v}\r\n"));
                        }
                        head.push_str("\r\n");
                        let _ = stream.write_all(head.as_bytes());
                        if resp.status != 304 && !resp.body.is_empty() {
                            let _ = stream.write_all(&resp.body);
                        }
                        let _ = stream.flush();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        Self {
            origin: format!("http://127.0.0.1:{}/", addr.port()),
            hits,
            seen_if_none_match,
            stop,
            handle: Some(handle),
        }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }

    fn seen_if_none_match(&self) -> Vec<Option<String>> {
        self.seen_if_none_match.lock().unwrap().clone()
    }
}

impl Drop for MockHttpServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn wait_store_idle(mgr: &mut PluginManager, timeout: Duration) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        mgr.poll_background_work();
        if !mgr.store.loading {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn unsigned_and_badly_signed_http_nodes_are_rejected_and_fall_back() {
    let _guard = STICKY_TEST_GUARD.lock().unwrap();
    plugin_store::set_preferred_origin(None);

    let (sk, pk_hex) = make_signing_key(11);
    let (wrong_sk, _) = make_signing_key(99);

    let evil_body = serde_json::to_vec(&serde_json::json!({
        "version": 1,
        "revision": "evil",
        "index": {
            "version": 1,
            "plugins": [{
                "id": "hijacked-plugin",
                "title": "Hijacked",
                "version": "9.9.9",
                "package": "dist/evil.msr"
            }]
        },
        "icons": {}
    }))
    .unwrap();

    let good_body = serde_json::to_vec(&serde_json::json!({
        "version": 1,
        "revision": "abc123",
        "synced_at": "2026-12-14T00:00:00Z",
        "index": {
            "version": 1,
            "plugins": [{
                "id": "legit-plugin",
                "title": "Legit Plugin",
                "version": "1.0.0",
                "package": "dist/legit.msr",
                "sha256": "deadbeef"
            }]
        },
        "icons": {}
    }))
    .unwrap();
    let good_sig = sign_body_b64(&sk, &good_body);
    let bad_sig = sign_body_b64(&wrong_sk, &evil_body);

    // Node 1: plaintext HTTP without signature -> MUST be rejected.
    let unsigned_body = evil_body.clone();
    let server_unsigned = MockHttpServer::start(move |path, _| {
        if path == "/v1/bootstrap.json" {
            MockResponse::ok_json(unsigned_body.clone(), vec![])
        } else {
            MockResponse::status_only(404)
        }
    });

    // Node 2: plaintext HTTP with wrong Ed25519 signature -> MUST be rejected.
    let wrong_sig_body = evil_body.clone();
    let server_bad_sig = MockHttpServer::start(move |path, _| {
        if path == "/v1/bootstrap.json" {
            MockResponse::ok_json(
                wrong_sig_body.clone(),
                vec![("X-MisaRin-Signature".to_string(), bad_sig.clone())],
            )
        } else {
            MockResponse::status_only(404)
        }
    });

    // Node 3: plaintext HTTP with valid Ed25519 signature -> MUST succeed.
    let valid_body = good_body.clone();
    let server_good = MockHttpServer::start(move |path, _| {
        if path == "/v1/bootstrap.json" {
            MockResponse::ok_json(
                valid_body.clone(),
                vec![
                    ("X-MisaRin-Signature".to_string(), good_sig.clone()),
                    ("X-MisaRin-Revision".to_string(), "abc123".to_string()),
                    ("ETag".to_string(), "\"rev-abc123\"".to_string()),
                ],
            )
        } else {
            MockResponse::status_only(404)
        }
    });

    let user_dir = unique_temp_dir("sig_fallback");
    let mut mgr = PluginManager::initialize(&user_dir);
    mgr.store.set_verifying_key_hex(Some(pk_hex.clone()));
    mgr.store.set_origins_override(Some(vec![
        StoreOrigin::new(&server_unsigned.origin, true),
        StoreOrigin::new(&server_bad_sig.origin, true),
        StoreOrigin::new(&server_good.origin, true),
    ]));

    mgr.refresh_store();
    wait_store_idle(&mut mgr, Duration::from_secs(5));

    assert!(mgr.store.loaded);
    assert!(
        mgr.store.error.is_empty(),
        "unexpected error: {}",
        mgr.store.error
    );
    assert_eq!(mgr.store.listings.len(), 1);
    assert_eq!(mgr.store.listings[0].id, "legit-plugin");
    assert_eq!(server_unsigned.hits(), 1);
    assert_eq!(server_bad_sig.hits(), 1);
    assert_eq!(server_good.hits(), 1);

    // Also verify that if ONLY unsigned/bad-sig nodes exist, refresh fails cleanly.
    plugin_store::set_preferred_origin(None);
    let user_dir2 = unique_temp_dir("sig_reject_all");
    let mut mgr2 = PluginManager::initialize(&user_dir2);
    mgr2.store.set_verifying_key_hex(Some(pk_hex));
    mgr2.store.set_origins_override(Some(vec![
        StoreOrigin::new(&server_unsigned.origin, true),
        StoreOrigin::new(&server_bad_sig.origin, true),
    ]));
    mgr2.refresh_store();
    wait_store_idle(&mut mgr2, Duration::from_secs(5));
    assert!(!mgr2.store.loaded);
    assert!(mgr2.store.listings.is_empty());
    assert!(!mgr2.store.error.is_empty());

    let _ = fs::remove_dir_all(&user_dir);
    let _ = fs::remove_dir_all(&user_dir2);
}

#[test]
fn signed_bootstrap_caches_to_disk_and_second_open_uses_swr_with_304() {
    let _guard = STICKY_TEST_GUARD.lock().unwrap();
    plugin_store::set_preferred_origin(None);

    let (sk, pk_hex) = make_signing_key(23);
    let svg_icon = br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#4a90e2"/></svg>"##;
    let svg_b64 = base64::engine::general_purpose::STANDARD.encode(svg_icon);
    let extra_png = make_png_bytes([220, 90, 60]);

    let bootstrap_body = serde_json::to_vec(&serde_json::json!({
        "version": 1,
        "revision": "rev-42",
        "synced_at": "2026-12-14T12:00:00Z",
        "index": {
            "version": 1,
            "plugins": [
                {
                    "id": "inline-icon-plugin",
                    "title": "Inline Icon Plugin",
                    "version": "1.0.0",
                    "path": "plugins/inline-icon-plugin",
                    "icon": "icon.svg",
                    "package": "dist/inline.msr",
                    "sha256": "1111"
                },
                {
                    "id": "large-icon-plugin",
                    "title": "Large Icon Plugin",
                    "version": "1.0.0",
                    "path": "plugins/large-icon-plugin",
                    "icon": "icon.png",
                    "package": "dist/large.msr",
                    "sha256": "2222"
                }
            ]
        },
        "icons": {
            "inline-icon-plugin": {
                "path": "plugins/inline-icon-plugin/icon.svg",
                "mime": "image/svg+xml",
                "base64": svg_b64
            }
        }
    }))
    .unwrap();
    let sig_b64 = sign_body_b64(&sk, &bootstrap_body);
    let etag = "\"etag-bootstrap-42\"".to_string();

    let body_clone = bootstrap_body.clone();
    let sig_clone = sig_b64.clone();
    let etag_clone = etag.clone();
    let png_clone = extra_png.clone();
    let server = MockHttpServer::start(move |path, headers| {
        if path == "/v1/bootstrap.json" {
            if headers.get("if-none-match").map(String::as_str) == Some(etag_clone.as_str()) {
                return MockResponse::not_modified(&etag_clone);
            }
            return MockResponse::ok_json(
                body_clone.clone(),
                vec![
                    ("X-MisaRin-Signature".to_string(), sig_clone.clone()),
                    ("X-MisaRin-Revision".to_string(), "rev-42".to_string()),
                    ("ETag".to_string(), etag_clone.clone()),
                ],
            );
        }
        if path == "/plugins/large-icon-plugin/icon.png" {
            return MockResponse::ok_bytes("image/png", png_clone.clone());
        }
        MockResponse::status_only(404)
    });

    let user_dir = unique_temp_dir("bootstrap_swr_304");

    // --- First open: fetch bootstrap + fallback concurrent icon, persist to disk ---
    {
        let mut mgr = PluginManager::initialize(&user_dir);
        mgr.store.set_verifying_key_hex(Some(pk_hex.clone()));
        mgr.store
            .set_origins_override(Some(vec![StoreOrigin::new(&server.origin, true)]));
        mgr.refresh_store();

        // Wait until catalog + both icons (inline + concurrently fetched) arrive.
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            mgr.poll_background_work();
            if mgr.store.loaded && mgr.store.icon_urls.len() == 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        assert!(mgr.store.loaded);
        assert_eq!(mgr.store.listings.len(), 2);
        assert!(mgr.store.icon_urls.contains_key("inline-icon-plugin"));
        assert!(mgr.store.icon_urls.contains_key("large-icon-plugin"));
        assert_eq!(mgr.store.cached_etag.as_deref(), Some(etag.as_str()));
        assert!(user_dir.join("store_cache/index_cache.json").is_file());
    }

    let hits_after_first = server.hits();
    assert_eq!(
        hits_after_first, 2,
        "expected 1 bootstrap + 1 non-inlined icon"
    );

    // --- Second open (fresh PluginManager): 0 ms instant hydrate + 304 Not Modified ---
    {
        let mut mgr2 = PluginManager::initialize(&user_dir);
        mgr2.store.set_verifying_key_hex(Some(pk_hex));
        mgr2.store
            .set_origins_override(Some(vec![StoreOrigin::new(&server.origin, true)]));

        mgr2.refresh_store_silent();
        // Immediately (before background HTTP completes), disk cache must already populate listings & icons!
        assert_eq!(
            mgr2.store.listings.len(),
            2,
            "second open must synchronously show cached listings at 0 ms"
        );
        assert_eq!(
            mgr2.store.icon_urls.len(),
            2,
            "second open must synchronously show cached icons at 0 ms"
        );

        wait_store_idle(&mut mgr2, Duration::from_secs(5));
        assert!(mgr2.store.loaded);
        assert!(mgr2.store.error.is_empty());
        assert_eq!(mgr2.store.listings.len(), 2);
    }

    // Only 1 conditional revalidation request (returning 304); no icon re-downloads.
    assert_eq!(server.hits(), hits_after_first + 1);
    let seen = server.seen_if_none_match();
    assert_eq!(
        seen.last().and_then(|v| v.as_deref()),
        Some(etag.as_str()),
        "second refresh must send If-None-Match header"
    );

    let _ = fs::remove_dir_all(&user_dir);
}

#[test]
fn sticky_origin_skips_failed_mirror_on_subsequent_requests() {
    let _guard = STICKY_TEST_GUARD.lock().unwrap();
    plugin_store::set_preferred_origin(None);

    let (sk, pk_hex) = make_signing_key(37);
    let body = serde_json::to_vec(&serde_json::json!({
        "version": 1,
        "app": "misarin2",
        "revision": "sticky-1",
        "synced_at": "2026-12-14T12:00:00Z",
        "index": {
            "version": 1,
            "plugins": [{
                "id": "sticky-demo",
                "title": "Sticky Demo",
                "version": "1.0.0",
                "package": "dist/sticky.msr",
                "sha256": "aaaa"
            }]
        },
        "icons": {}
    }))
    .unwrap();
    let sig = sign_body_b64(&sk, &body);

    let server_down = MockHttpServer::start(|_, _| MockResponse::status_only(503));
    let body_clone = body.clone();
    let server_healthy = MockHttpServer::start(move |path, _| {
        if path == "/v1/bootstrap.json" {
            MockResponse::ok_json(
                body_clone.clone(),
                vec![
                    ("X-Plugin-Signature".to_string(), sig.clone()),
                    ("X-Plugin-Revision".to_string(), "sticky-1".to_string()),
                ],
            )
        } else {
            MockResponse::status_only(404)
        }
    });

    let origins = vec![
        StoreOrigin::new(&server_down.origin, true),
        StoreOrigin::new(&server_healthy.origin, true),
    ];

    let user_dir = unique_temp_dir("sticky_mirror");
    let mut mgr = PluginManager::initialize(&user_dir);
    mgr.store.set_verifying_key_hex(Some(pk_hex));
    mgr.store.set_origins_override(Some(origins.clone()));

    // First refresh: tries server_down (fails), falls back to server_healthy (succeeds & sticks).
    mgr.refresh_store();
    wait_store_idle(&mut mgr, Duration::from_secs(5));
    assert!(mgr.store.loaded);
    assert_eq!(server_down.hits(), 1);
    assert_eq!(server_healthy.hits(), 1);
    assert_eq!(
        plugin_store::preferred_origin().as_deref(),
        Some(server_healthy.origin.as_str())
    );

    // Second refresh with the same origin order: hits server_healthy directly, server_down untouched!
    mgr.refresh_store();
    wait_store_idle(&mut mgr, Duration::from_secs(5));
    assert!(mgr.store.loaded);
    assert_eq!(
        server_down.hits(),
        1,
        "sticky healthy origin must prevent retrying previously-failed node"
    );
    assert_eq!(server_healthy.hits(), 2);

    plugin_store::set_preferred_origin(None);
    let _ = fs::remove_dir_all(&user_dir);
}

#[test]
fn detail_prefers_local_installed_files_and_caches_remote_assets_on_disk() {
    let _guard = STICKY_TEST_GUARD.lock().unwrap();
    plugin_store::set_preferred_origin(None);

    let png1 = make_png_bytes([30, 160, 90]);
    let png2 = make_png_bytes([90, 80, 210]);
    let remote_readme = b"# Remote Detail\n\n![Inline Shot](media/inline.png)\n".to_vec();

    let r_md = remote_readme.clone();
    let r_p1 = png1.clone();
    let r_p2 = png2.clone();
    let server = MockHttpServer::start(move |path, _| match path {
        "/plugins/demo/README.md" => MockResponse::ok_bytes("text/markdown", r_md.clone()),
        "/plugins/demo/media/shot1.png" => MockResponse::ok_bytes("image/png", r_p1.clone()),
        "/plugins/demo/media/inline.png" => MockResponse::ok_bytes("image/png", r_p2.clone()),
        _ => MockResponse::status_only(404),
    });

    let base = unique_temp_dir("detail_local_and_cache");
    let local_plugin_dir = base.join("installed_plugin");
    let cache_dir = base.join("store_cache/detail");
    fs::create_dir_all(local_plugin_dir.join("media")).unwrap();
    fs::write(
        local_plugin_dir.join("README.md"),
        "# Local Installed Readme\n",
    )
    .unwrap();
    fs::write(local_plugin_dir.join("media/shot1.png"), &png1).unwrap();

    // --- Part A: Installed plugin reads local README + media first (0 network requests) ---
    let mut loader_local = PluginDetailLoader::new();
    loader_local.open_plugin(
        DetailFetchRequest {
            plugin_id: "demo".to_string(),
            version: "1.0.0".to_string(),
            base_url: server.origin.clone(),
            plugin_path: "plugins/demo".to_string(),
            readme_rel: "README.md".to_string(),
            local_dir: Some(local_plugin_dir),
            cache_dir: Some(cache_dir.clone()),
            bypass_cache: false,
            media: vec![PluginMediaManifest {
                src: "media/shot1.png".to_string(),
                kind: "image".to_string(),
                caption: "Shot 1".to_string(),
                alt: String::new(),
            }],
        },
        true,
    );
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        loader_local.drain_events();
        if !loader_local.has_active_jobs() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!loader_local.has_active_jobs());
    assert_eq!(
        server.hits(),
        0,
        "installed plugin must read local README and media without hitting network"
    );

    // --- Part B: Remote plugin downloads README + gallery + inline image and caches on disk ---
    let remote_req = DetailFetchRequest {
        plugin_id: "demo".to_string(),
        version: "2.0.0".to_string(),
        base_url: server.origin.clone(),
        plugin_path: "plugins/demo".to_string(),
        readme_rel: "README.md".to_string(),
        local_dir: None,
        cache_dir: Some(cache_dir.clone()),
        bypass_cache: false,
        media: vec![PluginMediaManifest {
            src: "media/shot1.png".to_string(),
            kind: "image".to_string(),
            caption: "Shot 1".to_string(),
            alt: String::new(),
        }],
    };
    let mut loader_remote = PluginDetailLoader::new();
    loader_remote.open_plugin(remote_req.clone(), true);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        loader_remote.drain_events();
        if !loader_remote.has_active_jobs() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!loader_remote.has_active_jobs());
    assert_eq!(server.hits(), 3, "README + gallery shot + inline image");
    assert!(
        cache_dir.join("demo/2.0.0").is_dir(),
        "detail cache directory store_cache/detail/<id>/<version> must be created"
    );

    // --- Part C: Reopening with a fresh loader hits disk cache with 0 extra network hits ---
    let mut loader_cached = PluginDetailLoader::new();
    loader_cached.open_plugin(remote_req, true);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        loader_cached.drain_events();
        if !loader_cached.has_active_jobs() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!loader_cached.has_active_jobs());
    assert_eq!(
        server.hits(),
        3,
        "reopening cached plugin detail must serve README and media from disk without re-downloading"
    );

    let _ = fs::remove_dir_all(&base);
}
