use axum::Router;
use axum::body::Body;
use axum::extract::Path as AxumPath;
use axum::http::{Request, StatusCode, header};
use axum::routing::get;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use hmac::{Hmac, Mac};
use misarin_plugin_mirror::config::{Config, SyncMode};
use misarin_plugin_mirror::crypto::{
    MirrorSigner, parse_verifying_key_hex, sha256_hex, verify_signature_base64,
};
use misarin_plugin_mirror::http::build_router;
use misarin_plugin_mirror::snapshot::{BootstrapPayload, Manifest};
use misarin_plugin_mirror::sync::{AppState, SyncOutcome};
use sha2::Sha256;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;
use tokio::net::TcpListener;
use tower::ServiceExt;

const TEST_SEED_HEX: &str = "11223344556677889900aabbccddeeff00112233445566778899aabbccddeeff";

fn run_git(repo: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(repo)
        .args(["-c", "core.excludesfile=/dev/null"])
        .args(args)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn init_sample_git_repo(dir: &Path) -> String {
    run_git(dir, &["init", "-b", "main"]);
    run_git(dir, &["config", "user.name", "Test"]);
    run_git(dir, &["config", "user.email", "test@example.com"]);

    fs::create_dir_all(dir.join("dist")).unwrap();
    fs::create_dir_all(dir.join("plugins/demo-a")).unwrap();
    fs::create_dir_all(dir.join("brushes/brush-b")).unwrap();
    fs::create_dir_all(dir.join("tools")).unwrap();

    let pkg_a = b"FAKE_MSR_PACKAGE_A_PAYLOAD_1234567890";
    let pkg_b = b"FAKE_MSR_PACKAGE_B_PAYLOAD_ABCDEFGHIJ";
    fs::write(dir.join("dist/demo-a-1.0.0.msr"), pkg_a).unwrap();
    fs::write(dir.join("dist/brush-b-1.0.0.msr"), pkg_b).unwrap();

    let svg_icon = b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\"><rect width=\"16\" height=\"16\" fill=\"#ff0000\"/></svg>";
    let png_icon = b"\x89PNG\r\n\x1a\nFAKEPNGDATA";
    fs::write(dir.join("plugins/demo-a/icon.svg"), svg_icon).unwrap();
    fs::write(dir.join("plugins/demo-a/README.md"), "# Demo A\n").unwrap();
    fs::write(dir.join("brushes/brush-b/icon.png"), png_icon).unwrap();
    fs::write(dir.join("tools/pack.py"), "print('secret tool')\n").unwrap();
    fs::write(dir.join(".gitignore"), "*.tmp\n").unwrap();

    let plugins_json = serde_json::json!({
        "version": 1,
        "plugins": [
            {
                "id": "demo-a",
                "title": "Demo A",
                "version": "1.0.0",
                "path": "plugins/demo-a",
                "icon": "icon.svg",
                "package": "dist/demo-a-1.0.0.msr",
                "sha256": sha256_hex(pkg_a),
                "size": pkg_a.len()
            },
            {
                "id": "brush-b",
                "title": "Brush B",
                "version": "1.0.0",
                "path": "brushes/brush-b",
                "icon": "./icon.png",
                "package": "dist/brush-b-1.0.0.msr",
                "sha256": sha256_hex(pkg_b),
                "size": pkg_b.len()
            }
        ]
    });
    fs::write(
        dir.join("plugins.json"),
        serde_json::to_vec_pretty(&plugins_json).unwrap(),
    )
    .unwrap();

    run_git(dir, &["add", "."]);
    run_git(dir, &["commit", "-m", "initial plugins"]);
    run_git(dir, &["rev-parse", "HEAD"])
}

fn write_test_key_file(dir: &Path) -> PathBuf {
    let key_path = dir.join("signing.key");
    fs::write(&key_path, format!("{TEST_SEED_HEX}\n")).unwrap();
    key_path
}

fn base_config(
    mode: SyncMode,
    node: &str,
    data_dir: PathBuf,
    repo_url: String,
    upstream_url: Option<String>,
    key_file: Option<PathBuf>,
) -> Config {
    Config {
        listen: "127.0.0.1:0".to_string(),
        mode,
        node: node.to_string(),
        data_dir,
        repo_url,
        branch: "main".to_string(),
        upstream_url,
        blob_sources: Vec::new(),
        sync_interval_secs: 3600,
        signing_key_file: key_file,
        verify_pubkey_hex: None,
        webhook_secret: Some("test-webhook-secret".to_string()),
        max_inline_icon_bytes: 262_144,
        max_total_inline_icons_bytes: 2_097_152,
        print_pubkey: false,
    }
}

#[tokio::test]
async fn upstream_sync_tampered_msr_rejected_and_old_snapshot_preserved() {
    let tmp = TempDir::new().unwrap();
    let repo_dir = tmp.path().join("repo");
    fs::create_dir_all(&repo_dir).unwrap();
    let rev1 = init_sample_git_repo(&repo_dir);

    let data_dir = tmp.path().join("data");
    let key_file = write_test_key_file(tmp.path());
    let cfg = base_config(
        SyncMode::Upstream,
        "jp",
        data_dir.clone(),
        repo_dir.to_string_lossy().to_string(),
        None,
        Some(key_file),
    );
    let state = AppState::new(cfg).unwrap();

    // First valid sync succeeds
    let outcome = state.sync_once().await.unwrap();
    assert!(matches!(outcome, SyncOutcome::Updated { ref revision, .. } if revision == &rev1));
    assert_eq!(state.current_snapshot().unwrap().revision, rev1);

    // Tamper .msr in git repo without updating plugins.json sha256
    fs::write(
        repo_dir.join("dist/demo-a-1.0.0.msr"),
        b"TAMPERED_MALICIOUS_BYTES",
    )
    .unwrap();
    run_git(&repo_dir, &["add", "."]);
    run_git(&repo_dir, &["commit", "-m", "tamper msr"]);

    // Next sync MUST fail and preserve rev1!
    let err = state.sync_once().await.unwrap_err();
    assert!(
        err.contains("sha256 mismatch"),
        "expected sha256 mismatch error, got: {err}"
    );
    assert_eq!(
        state.current_snapshot().unwrap().revision,
        rev1,
        "old valid snapshot must remain active after failed sync"
    );
}

#[tokio::test]
async fn bootstrap_icons_inline_and_size_caps_enforced() {
    let tmp = TempDir::new().unwrap();
    let repo_dir = tmp.path().join("repo");
    fs::create_dir_all(&repo_dir).unwrap();
    init_sample_git_repo(&repo_dir);

    // Add a third plugin with oversized icon (500 bytes) and set single cap=300, total cap=400
    fs::create_dir_all(repo_dir.join("plugins/big-icon")).unwrap();
    let pkg_c = b"PKG_C";
    fs::write(repo_dir.join("dist/big-icon-1.0.0.msr"), pkg_c).unwrap();
    fs::write(
        repo_dir.join("plugins/big-icon/icon.png"),
        vec![0xABu8; 500],
    )
    .unwrap();

    // Add a fourth plugin with 220-byte icon that exceeds remaining total budget
    fs::create_dir_all(repo_dir.join("plugins/budget-overflow")).unwrap();
    let pkg_d = b"PKG_D";
    fs::write(repo_dir.join("dist/budget-overflow-1.0.0.msr"), pkg_d).unwrap();
    fs::write(
        repo_dir.join("plugins/budget-overflow/icon.png"),
        vec![0xCDu8; 220],
    )
    .unwrap();

    let mut index: serde_json::Value =
        serde_json::from_slice(&fs::read(repo_dir.join("plugins.json")).unwrap()).unwrap();
    let arr = index["plugins"].as_array_mut().unwrap();
    arr.push(serde_json::json!({
        "id": "big-icon",
        "version": "1.0.0",
        "path": "plugins/big-icon",
        "icon": "icon.png",
        "package": "dist/big-icon-1.0.0.msr",
        "sha256": sha256_hex(pkg_c)
    }));
    arr.push(serde_json::json!({
        "id": "budget-overflow",
        "version": "1.0.0",
        "path": "plugins/budget-overflow",
        "icon": "icon.png",
        "package": "dist/budget-overflow-1.0.0.msr",
        "sha256": sha256_hex(pkg_d)
    }));
    fs::write(
        repo_dir.join("plugins.json"),
        serde_json::to_vec_pretty(&index).unwrap(),
    )
    .unwrap();
    run_git(&repo_dir, &["add", "."]);
    run_git(&repo_dir, &["commit", "-m", "add large icons"]);

    let data_dir = tmp.path().join("data");
    let mut cfg = base_config(
        SyncMode::Upstream,
        "jp",
        data_dir,
        repo_dir.to_string_lossy().to_string(),
        None,
        None,
    );
    cfg.max_inline_icon_bytes = 300;
    cfg.max_total_inline_icons_bytes = 250; // demo-a (~105B) + brush-b (19B) = 124B <= 250; +220B = 344B > 250!

    let state = AppState::new(cfg).unwrap();
    state.sync_once().await.unwrap();

    let snap = state.current_snapshot().unwrap();
    let bootstrap: BootstrapPayload = serde_json::from_slice(&snap.bootstrap_json.body).unwrap();

    assert!(bootstrap.icons.contains_key("demo-a"));
    assert_eq!(bootstrap.icons["demo-a"].path, "plugins/demo-a/icon.svg");
    assert_eq!(bootstrap.icons["demo-a"].mime, "image/svg+xml");
    let decoded = BASE64_STANDARD
        .decode(&bootstrap.icons["demo-a"].base64)
        .unwrap();
    assert!(std::str::from_utf8(&decoded).unwrap().contains("<svg"));

    assert!(bootstrap.icons.contains_key("brush-b"));
    assert_eq!(bootstrap.icons["brush-b"].path, "brushes/brush-b/icon.png");
    assert_eq!(bootstrap.icons["brush-b"].mime, "image/png");

    // Oversized single icon and total-budget overflow icon must both be skipped
    assert!(!bootstrap.icons.contains_key("big-icon"));
    assert!(!bootstrap.icons.contains_key("budget-overflow"));
}

#[tokio::test]
async fn http_signatures_etag_304_cors_traversal_and_webhook() {
    let tmp = TempDir::new().unwrap();
    let repo_dir = tmp.path().join("repo");
    fs::create_dir_all(&repo_dir).unwrap();
    let rev1 = init_sample_git_repo(&repo_dir);

    let data_dir = tmp.path().join("data");
    let key_file = write_test_key_file(tmp.path());
    let signer = MirrorSigner::from_key_file(&key_file).unwrap();
    let vk = parse_verifying_key_hex(signer.pubkey_hex()).unwrap();

    let cfg = base_config(
        SyncMode::Upstream,
        "jp",
        data_dir,
        repo_dir.to_string_lossy().to_string(),
        None,
        Some(key_file),
    );
    let state = AppState::new(cfg).unwrap();
    state.sync_once().await.unwrap();

    let app = build_router(Arc::clone(&state));

    // 1. Verify /plugins.json, /v1/bootstrap.json, /v1/manifest.json signatures, ETags, 304, CORS
    for endpoint in ["/plugins.json", "/v1/bootstrap.json", "/v1/manifest.json"] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(endpoint)
                    .header(header::ORIGIN, "https://app.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "endpoint {endpoint}");
        assert_eq!(
            resp.headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .unwrap(),
            "*"
        );
        let expose = resp
            .headers()
            .get(header::ACCESS_CONTROL_EXPOSE_HEADERS)
            .unwrap()
            .to_str()
            .unwrap()
            .to_ascii_lowercase();
        assert!(expose.contains("etag"));
        assert!(expose.contains("x-misarin-revision"));
        assert!(expose.contains("x-misarin-signature"));

        assert_eq!(
            resp.headers().get("x-misarin-revision").unwrap(),
            rev1.as_str()
        );
        let etag = resp
            .headers()
            .get(header::ETAG)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        let sig = resp
            .headers()
            .get("x-misarin-signature")
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();

        let body_bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        verify_signature_base64(&vk, &body_bytes, &sig)
            .unwrap_or_else(|e| panic!("signature verify failed for {endpoint}: {e}"));

        // Conditional request with If-None-Match -> 304 Not Modified
        let resp_304 = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(endpoint)
                    .header(header::IF_NONE_MATCH, &etag)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_304.status(), StatusCode::NOT_MODIFIED);
        let body_304 = axum::body::to_bytes(resp_304.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(body_304.is_empty());
    }

    // 2. Static file serving: ETag -> 304, ?rev= immutable cache header, correct Content-Type
    let resp_svg = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/plugins/demo-a/icon.svg?rev={rev1}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_svg.status(), StatusCode::OK);
    assert_eq!(
        resp_svg.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/svg+xml"
    );
    assert_eq!(
        resp_svg.headers().get(header::CACHE_CONTROL).unwrap(),
        "public, max-age=31536000, immutable"
    );
    let svg_etag = resp_svg
        .headers()
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    let resp_svg_304 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/plugins/demo-a/icon.svg")
                .header(header::IF_NONE_MATCH, &svg_etag)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_svg_304.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        resp_svg_304.headers().get(header::CACHE_CONTROL).unwrap(),
        "public, max-age=3600"
    );

    // 3. Traversal, backslash, hidden files, excluded tools/ must all be blocked (400 or 404)
    for bad_uri in [
        "/..%2Fetc%2Fpasswd",
        "/plugins/../../etc/passwd",
        "/plugins%5Cdemo-a%5Cicon.svg",
        "/.git/config",
        "/.gitignore",
        "/.mirror-meta/meta.json",
        "/tools/pack.py",
    ] {
        let resp = app
            .clone()
            .oneshot(Request::builder().uri(bad_uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert!(
            resp.status() == StatusCode::BAD_REQUEST || resp.status() == StatusCode::NOT_FOUND,
            "expected 400/404 for {bad_uri}, got {}",
            resp.status()
        );
    }

    // 4. GitHub webhook HMAC-SHA256 verification
    let payload = br#"{"ref":"refs/heads/main"}"#;
    let resp_unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/webhook/github")
                .header("x-hub-signature-256", "sha256=deadbeef")
                .body(Body::from(payload.as_slice()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_unauth.status(), StatusCode::UNAUTHORIZED);

    type HmacSha256 = Hmac<Sha256>;
    let mut mac = HmacSha256::new_from_slice(b"test-webhook-secret").unwrap();
    mac.update(payload);
    let valid_sig = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));

    let resp_ok = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/webhook/github")
                .header("x-hub-signature-256", valid_sig)
                .body(Body::from(payload.as_slice()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_ok.status(), StatusCode::ACCEPTED);
}

#[tokio::test]
async fn downstream_incremental_hardlink_sync_gzip_signature_and_restart_recovery() {
    let tmp = TempDir::new().unwrap();
    let repo_dir = tmp.path().join("repo");
    fs::create_dir_all(&repo_dir).unwrap();
    let rev1 = init_sample_git_repo(&repo_dir);

    let key_file = write_test_key_file(tmp.path());
    let signer = MirrorSigner::from_key_file(&key_file).unwrap();
    let vk = parse_verifying_key_hex(signer.pubkey_hex()).unwrap();

    // Start live upstream mirror server on ephemeral port
    let upstream_data = tmp.path().join("upstream-data");
    let upstream_cfg = base_config(
        SyncMode::Upstream,
        "jp",
        upstream_data,
        repo_dir.to_string_lossy().to_string(),
        None,
        Some(key_file.clone()),
    );
    let upstream_state = AppState::new(upstream_cfg).unwrap();
    upstream_state.sync_once().await.unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let upstream_url = format!("http://{addr}");
    let upstream_router = build_router(Arc::clone(&upstream_state));
    let server_handle = tokio::spawn(async move {
        axum::serve(listener, upstream_router).await.unwrap();
    });

    // Verify gzip + Ed25519 signature via real reqwest client (gzip decompression -> verify sig)
    let client = reqwest::Client::builder().gzip(true).build().unwrap();
    let boot_resp = client
        .get(format!("{upstream_url}/v1/bootstrap.json"))
        .header(header::ACCEPT_ENCODING, "gzip")
        .send()
        .await
        .unwrap();
    assert_eq!(boot_resp.status(), reqwest::StatusCode::OK);
    let boot_sig = boot_resp
        .headers()
        .get("x-misarin-signature")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let boot_raw_bytes = boot_resp.bytes().await.unwrap();
    verify_signature_base64(&vk, &boot_raw_bytes, &boot_sig).unwrap();

    // Create downstream mirror pointing to upstream
    let downstream_data = tmp.path().join("downstream-data");
    let downstream_cfg = base_config(
        SyncMode::Downstream,
        "cn",
        downstream_data.clone(),
        repo_dir.to_string_lossy().to_string(),
        Some(upstream_url.clone()),
        Some(key_file.clone()),
    );
    let downstream_state = AppState::new(downstream_cfg.clone()).unwrap();

    // 1. Initial downstream sync downloads all files from upstream & verifies manifest signature
    let out1 = downstream_state.sync_once().await.unwrap();
    match out1 {
        SyncOutcome::Updated {
            revision,
            source,
            reused_files,
            downloaded_files,
        } => {
            assert_eq!(revision, rev1);
            assert_eq!(source, "upstream");
            assert_eq!(reused_files, 0);
            assert!(downloaded_files >= 5);
        }
        other => panic!("expected Updated, got {other:?}"),
    }

    let snap1_dir = downstream_state
        .current_snapshot()
        .unwrap()
        .release_dir
        .clone();
    let unchanged_path_1 = snap1_dir.join("dist/brush-b-1.0.0.msr");

    // 2. Make a second commit modifying only demo-a README (brush-b.msr and demo-a.msr unchanged!)
    fs::write(repo_dir.join("plugins/demo-a/README.md"), "# Demo A v2\n").unwrap();
    run_git(&repo_dir, &["add", "."]);
    run_git(&repo_dir, &["commit", "-m", "update readme only"]);
    let rev2 = run_git(&repo_dir, &["rev-parse", "HEAD"]);
    assert_ne!(rev1, rev2);

    upstream_state.sync_once().await.unwrap();
    assert_eq!(upstream_state.current_snapshot().unwrap().revision, rev2);

    // Downstream incremental sync: unchanged files hard-linked, only README downloaded!
    let out2 = downstream_state.sync_once().await.unwrap();
    match out2 {
        SyncOutcome::Updated {
            revision,
            source,
            reused_files,
            downloaded_files,
        } => {
            assert_eq!(revision, rev2);
            assert_eq!(source, "upstream");
            assert!(
                reused_files >= 4,
                "expected at least 4 reused files, got {reused_files}"
            );
            assert_eq!(
                downloaded_files, 1,
                "expected only 1 changed file downloaded, got {downloaded_files}"
            );
        }
        other => panic!("expected Updated, got {other:?}"),
    }

    let snap2_dir = downstream_state
        .current_snapshot()
        .unwrap()
        .release_dir
        .clone();
    let unchanged_path_2 = snap2_dir.join("dist/brush-b-1.0.0.msr");

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let ino1 = fs::metadata(&unchanged_path_1).unwrap().ino();
        let ino2 = fs::metadata(&unchanged_path_2).unwrap().ino();
        assert_eq!(
            ino1, ino2,
            "unchanged file should be hard-linked across releases (same inode)"
        );
    }

    // Verify downstream manifest & plugins.json are valid and signed
    let ds_snap = downstream_state.current_snapshot().unwrap();
    let ds_manifest: Manifest = serde_json::from_slice(&ds_snap.manifest_json.body).unwrap();
    assert_eq!(ds_manifest.revision, rev2);
    verify_signature_base64(
        &vk,
        &ds_snap.manifest_json.body,
        ds_snap.manifest_json.signature.as_deref().unwrap(),
    )
    .unwrap();

    // 3. Restart zero-downtime test: brand-new AppState loads snapshot immediately from disk
    let restarted = AppState::new(downstream_cfg).unwrap();
    let loaded = restarted
        .current_snapshot()
        .expect("restarted instance must immediately serve persisted snapshot");
    assert_eq!(loaded.revision, rev2);
    assert_eq!(loaded.source, "disk");

    // 4. Downstream fallback to direct git sync when upstream is dead
    server_handle.abort();
    fs::write(repo_dir.join("plugins/demo-a/README.md"), "# Demo A v3\n").unwrap();
    run_git(&repo_dir, &["add", "."]);
    run_git(&repo_dir, &["commit", "-m", "v3 while upstream down"]);
    let rev3 = run_git(&repo_dir, &["rev-parse", "HEAD"]);

    let fallback_cfg = base_config(
        SyncMode::Downstream,
        "cn",
        tmp.path().join("fallback-data"),
        repo_dir.to_string_lossy().to_string(),
        Some("http://127.0.0.1:1".to_string()), // unreachable upstream
        Some(key_file),
    );
    let fallback_state = AppState::new(fallback_cfg).unwrap();
    // Cold start with no snapshot -> immediate fallback to git
    let fb_out = fallback_state.sync_once().await.unwrap();
    match fb_out {
        SyncOutcome::Updated {
            revision, source, ..
        } => {
            assert_eq!(revision, rev3);
            assert_eq!(source, "fallback_github");
        }
        other => panic!("expected fallback Updated, got {other:?}"),
    }

    // 5. Downstream with existing snapshot: 1st failure does NOT fallback; 2nd consecutive failure DOES fallback
    fs::write(repo_dir.join("plugins/demo-a/README.md"), "# Demo A v4\n").unwrap();
    run_git(&repo_dir, &["add", "."]);
    run_git(&repo_dir, &["commit", "-m", "v4 after upstream down"]);
    let rev4 = run_git(&repo_dir, &["rev-parse", "HEAD"]);

    // `restarted` already has `rev2` loaded from disk and points to the stopped upstream server
    let first_err = restarted.sync_once().await;
    assert!(
        first_err.is_err(),
        "1st upstream failure with existing snapshot should not immediately fallback"
    );
    assert_eq!(restarted.runtime_status().consecutive_failures, 1);
    assert_eq!(restarted.current_snapshot().unwrap().revision, rev2);

    let second_res = restarted.sync_once().await.unwrap();
    match second_res {
        SyncOutcome::Updated {
            revision, source, ..
        } => {
            assert_eq!(revision, rev4);
            assert_eq!(source, "fallback_github");
        }
        other => panic!("expected 2nd consecutive failure to trigger git fallback, got {other:?}"),
    }
}

#[tokio::test]
async fn release_pruning_keeps_latest_three_and_print_pubkey_cli() {
    let tmp = TempDir::new().unwrap();
    let repo_dir = tmp.path().join("repo");
    fs::create_dir_all(&repo_dir).unwrap();
    init_sample_git_repo(&repo_dir);

    let key_file = write_test_key_file(tmp.path());
    let expected_pubkey = MirrorSigner::from_key_file(&key_file)
        .unwrap()
        .pubkey_hex()
        .to_string();

    // Test --print-pubkey CLI output
    let bin = env!("CARGO_BIN_EXE_misarin-plugin-mirror");
    let cli_out = Command::new(bin)
        .args(["--signing-key-file"])
        .arg(&key_file)
        .arg("--print-pubkey")
        .output()
        .expect("run --print-pubkey");
    assert!(cli_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&cli_out.stdout).trim(),
        expected_pubkey
    );

    // Test pruning: 5 sequential commits -> at most 3 release directories retained
    let data_dir = tmp.path().join("prune-data");
    let cfg = base_config(
        SyncMode::Upstream,
        "jp",
        data_dir.clone(),
        repo_dir.to_string_lossy().to_string(),
        None,
        Some(key_file),
    );
    let state = AppState::new(cfg).unwrap();
    state.sync_once().await.unwrap();

    for i in 2..=5 {
        // Brief sleep so filesystem mtime differs cleanly when sorting releases
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        fs::write(
            repo_dir.join("plugins/demo-a/README.md"),
            format!("# Demo A v{i}\n"),
        )
        .unwrap();
        run_git(&repo_dir, &["add", "."]);
        run_git(&repo_dir, &["commit", "-m", &format!("commit {i}")]);
        state.sync_once().await.unwrap();
    }

    let release_count = fs::read_dir(data_dir.join("releases"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .count();
    assert_eq!(
        release_count, 3,
        "releases directory should keep only the latest 3 releases"
    );
}

#[tokio::test]
async fn downstream_rejects_mismatched_upstream_signature() {
    let tmp = TempDir::new().unwrap();
    let repo_dir = tmp.path().join("repo");
    fs::create_dir_all(&repo_dir).unwrap();
    init_sample_git_repo(&repo_dir);

    let key_a = tmp.path().join("key-a.hex");
    let key_b = tmp.path().join("key-b.hex");
    fs::write(&key_a, TEST_SEED_HEX).unwrap();
    fs::write(
        &key_b,
        "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100",
    )
    .unwrap();

    let upstream_cfg = base_config(
        SyncMode::Upstream,
        "jp",
        tmp.path().join("up"),
        repo_dir.to_string_lossy().to_string(),
        None,
        Some(key_a),
    );
    let upstream_state = AppState::new(upstream_cfg).unwrap();
    upstream_state.sync_once().await.unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let upstream_url = format!("http://{addr}");
    let router = build_router(Arc::clone(&upstream_state));
    let handle = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    // Downstream configured with a different key + unreachable git repo so fallback can't mask sig error
    let downstream_cfg = base_config(
        SyncMode::Downstream,
        "cn",
        tmp.path().join("down"),
        tmp.path()
            .join("nonexistent-repo")
            .to_string_lossy()
            .to_string(),
        Some(upstream_url),
        Some(key_b),
    );
    let downstream_state = AppState::new(downstream_cfg).unwrap();
    let err = downstream_state.sync_once().await.unwrap_err();
    assert!(
        err.contains("signature rejected"),
        "expected upstream manifest signature rejection, got: {err}"
    );
    assert!(downstream_state.current_snapshot().is_none());

    handle.abort();
}

#[tokio::test]
async fn snapshot_filters_out_packaging_source_assets_and_keeps_distributable_files() {
    let tmp = TempDir::new().unwrap();
    let repo_dir = tmp.path().join("repo");
    fs::create_dir_all(&repo_dir).unwrap();
    init_sample_git_repo(&repo_dir);

    // Add raw packaging source assets that should be excluded + distributable assets that must be kept
    fs::create_dir_all(repo_dir.join("plugins/demo-a/assets")).unwrap();
    fs::create_dir_all(repo_dir.join("plugins/demo-a/media")).unwrap();
    fs::create_dir_all(repo_dir.join("brushes/brush-b/brushes")).unwrap();
    fs::create_dir_all(repo_dir.join("brushes/brush-b/tips")).unwrap();
    fs::create_dir_all(repo_dir.join("brushes/brush-b/patterns")).unwrap();
    fs::create_dir_all(repo_dir.join("brushes/brush-b/media")).unwrap();

    fs::write(
        repo_dir.join("plugins/demo-a/assets/model.glb"),
        b"GLB_RAW_3D_MODEL",
    )
    .unwrap();
    fs::write(
        repo_dir.join("plugins/demo-a/assets/explicit-preview.png"),
        b"EXPLICIT_MEDIA_PNG",
    )
    .unwrap();
    fs::write(
        repo_dir.join("plugins/demo-a/README.en.md"),
        "# Demo A EN\n",
    )
    .unwrap();
    fs::write(
        repo_dir.join("plugins/demo-a/media/preview.gif"),
        b"GIF89aDEMO",
    )
    .unwrap();

    fs::write(
        repo_dir.join("brushes/brush-b/source.bundle"),
        b"BIG_BUNDLE_SRC",
    )
    .unwrap();
    fs::write(repo_dir.join("brushes/brush-b/brushes/p1.kpp"), b"RAW_KPP").unwrap();
    fs::write(repo_dir.join("brushes/brush-b/tips/t1.png"), b"RAW_TIP").unwrap();
    fs::write(repo_dir.join("brushes/brush-b/patterns/p1.pat"), b"RAW_PAT").unwrap();
    fs::write(
        repo_dir.join("brushes/brush-b/pack.json"),
        b"{\"name\":\"brush-b\"}",
    )
    .unwrap();
    fs::write(repo_dir.join("brushes/brush-b/brush_lang.json"), b"{}").unwrap();
    fs::write(
        repo_dir.join("brushes/brush-b/media/stroke.gif"),
        b"GIF89aBRUSH",
    )
    .unwrap();

    // Update plugins.json to explicitly reference i18n.en.readme and media[].src (including one in assets/)
    let mut index: serde_json::Value =
        serde_json::from_slice(&fs::read(repo_dir.join("plugins.json")).unwrap()).unwrap();
    let demo_a = index["plugins"][0].as_object_mut().unwrap();
    demo_a.insert("readme".to_string(), serde_json::json!("README.md"));
    demo_a.insert(
        "i18n".to_string(),
        serde_json::json!({
            "en": { "readme": "README.en.md" }
        }),
    );
    demo_a.insert(
        "media".to_string(),
        serde_json::json!([
            { "type": "image", "src": "media/preview.gif" },
            { "type": "image", "src": "assets/explicit-preview.png" }
        ]),
    );
    fs::write(
        repo_dir.join("plugins.json"),
        serde_json::to_vec_pretty(&index).unwrap(),
    )
    .unwrap();

    run_git(&repo_dir, &["add", "."]);
    run_git(&repo_dir, &["commit", "-m", "add source and media assets"]);

    let cfg = base_config(
        SyncMode::Upstream,
        "jp",
        tmp.path().join("data"),
        repo_dir.to_string_lossy().to_string(),
        None,
        None,
    );
    let state = AppState::new(cfg).unwrap();
    state.sync_once().await.unwrap();

    let snap = state.current_snapshot().unwrap();
    let files = &snap.manifest.files;

    for kept in [
        "plugins.json",
        "dist/demo-a-1.0.0.msr",
        "dist/brush-b-1.0.0.msr",
        "plugins/demo-a/icon.svg",
        "plugins/demo-a/README.md",
        "plugins/demo-a/README.en.md",
        "plugins/demo-a/media/preview.gif",
        "plugins/demo-a/assets/explicit-preview.png",
        "brushes/brush-b/icon.png",
        "brushes/brush-b/pack.json",
        "brushes/brush-b/brush_lang.json",
        "brushes/brush-b/media/stroke.gif",
    ] {
        assert!(
            files.contains_key(kept),
            "expected distributable file '{kept}' in manifest"
        );
        assert!(
            snap.release_dir.join(kept).is_file(),
            "expected distributable file '{kept}' on disk"
        );
    }

    for skipped in [
        "plugins/demo-a/assets/model.glb",
        "brushes/brush-b/source.bundle",
        "brushes/brush-b/brushes/p1.kpp",
        "brushes/brush-b/tips/t1.png",
        "brushes/brush-b/patterns/p1.pat",
    ] {
        assert!(
            !files.contains_key(skipped),
            "expected source asset '{skipped}' to be excluded from manifest"
        );
        assert!(
            !snap.release_dir.join(skipped).exists(),
            "expected source asset '{skipped}' to be pruned from release dir"
        );
    }
}

#[tokio::test]
async fn downstream_blob_sources_verified_download_tamper_fallback_and_blob_cache_pruning() {
    let tmp = TempDir::new().unwrap();
    let repo_dir = tmp.path().join("repo");
    fs::create_dir_all(&repo_dir).unwrap();
    let rev1 = init_sample_git_repo(&repo_dir);

    let key_file = write_test_key_file(tmp.path());

    // 1. Start live upstream mirror server
    let upstream_cfg = base_config(
        SyncMode::Upstream,
        "jp",
        tmp.path().join("upstream-data"),
        repo_dir.to_string_lossy().to_string(),
        None,
        Some(key_file.clone()),
    );
    let upstream_state = AppState::new(upstream_cfg).unwrap();
    upstream_state.sync_once().await.unwrap();

    let upstream_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_addr = upstream_listener.local_addr().unwrap();
    let upstream_url = format!("http://{upstream_addr}");
    let upstream_handle = tokio::spawn({
        let router = build_router(Arc::clone(&upstream_state));
        async move {
            axum::serve(upstream_listener, router).await.unwrap();
        }
    });

    // 2. Start a healthy blob acceleration server serving `/raw/{rev}/{*path}` from the git repo
    let good_hits = Arc::new(AtomicUsize::new(0));
    let good_repo = repo_dir.clone();
    let good_hits_clone = Arc::clone(&good_hits);
    let good_router = Router::new().route(
        "/raw/{rev}/{*path}",
        get(move |AxumPath((_rev, rel)): AxumPath<(String, String)>| {
            let repo = good_repo.clone();
            let hits = Arc::clone(&good_hits_clone);
            async move {
                hits.fetch_add(1, Ordering::Relaxed);
                match fs::read(repo.join(&rel)) {
                    Ok(bytes) => (StatusCode::OK, bytes),
                    Err(_) => (StatusCode::NOT_FOUND, Vec::new()),
                }
            }
        }),
    );
    let good_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let good_addr = good_listener.local_addr().unwrap();
    let good_handle = tokio::spawn(async move {
        axum::serve(good_listener, good_router).await.unwrap();
    });

    // 3. Downstream downloads through healthy blob_source and populates persistent blobs/<sha256>
    let ds1_data = tmp.path().join("ds-good");
    let mut ds1_cfg = base_config(
        SyncMode::Downstream,
        "cn",
        ds1_data.clone(),
        tmp.path().join("no-git").to_string_lossy().to_string(),
        Some(upstream_url.clone()),
        Some(key_file.clone()),
    );
    ds1_cfg.blob_sources = vec![format!("http://{good_addr}/raw/{{rev}}/{{path}}")];

    let ds1_state = AppState::new(ds1_cfg).unwrap();
    let out1 = ds1_state.sync_once().await.unwrap();
    match out1 {
        SyncOutcome::Updated {
            revision,
            source,
            reused_files,
            downloaded_files,
        } => {
            assert_eq!(revision, rev1);
            assert_eq!(source, "upstream");
            assert_eq!(reused_files, 0);
            assert!(downloaded_files >= 5);
        }
        other => panic!("expected Updated, got {other:?}"),
    }
    assert!(
        good_hits.load(Ordering::Relaxed) >= 5,
        "expected downstream to fetch blobs via blob_sources"
    );

    let snap1 = ds1_state.current_snapshot().unwrap();
    let msr_entry = &snap1.manifest.files["dist/demo-a-1.0.0.msr"];
    let cached_blob_path = ds1_data.join("blobs").join(&msr_entry.sha256);
    assert!(
        cached_blob_path.is_file(),
        "verified blob must persist in data_dir/blobs/<sha256>"
    );

    // Simulate cold-start resume after an earlier partial sync: pre-populate blobs/<sha256> only
    let resume_data = tmp.path().join("ds-resume");
    fs::create_dir_all(resume_data.join("blobs")).unwrap();
    fs::copy(
        &cached_blob_path,
        resume_data.join("blobs").join(&msr_entry.sha256),
    )
    .unwrap();
    let mut resume_cfg = base_config(
        SyncMode::Downstream,
        "cn",
        resume_data.clone(),
        tmp.path().join("no-git").to_string_lossy().to_string(),
        Some(upstream_url.clone()),
        Some(key_file.clone()),
    );
    resume_cfg.blob_sources = vec![format!("http://{good_addr}/raw/{{rev}}/{{path}}")];
    let resume_state = AppState::new(resume_cfg).unwrap();
    let resume_out = resume_state.sync_once().await.unwrap();
    match resume_out {
        SyncOutcome::Updated { reused_files, .. } => {
            assert!(
                reused_files >= 1,
                "expected pre-cached blob to be reused on resume"
            );
        }
        other => panic!("expected Updated, got {other:?}"),
    }

    // 4. Start a malicious/tampered blob_source returning corrupted bytes of identical size
    let tamper_hits = Arc::new(AtomicUsize::new(0));
    let tamper_repo = repo_dir.clone();
    let tamper_hits_clone = Arc::clone(&tamper_hits);
    let tamper_router = Router::new().route(
        "/tampered/{rev}/{*path}",
        get(move |AxumPath((_rev, rel)): AxumPath<(String, String)>| {
            let repo = tamper_repo.clone();
            let hits = Arc::clone(&tamper_hits_clone);
            async move {
                hits.fetch_add(1, Ordering::Relaxed);
                match fs::read(repo.join(&rel)) {
                    Ok(mut bytes) => {
                        // Corrupt the payload while keeping exact byte length so SHA-256 must catch it
                        if let Some(first) = bytes.first_mut() {
                            *first ^= 0xFF;
                        }
                        (StatusCode::OK, bytes)
                    }
                    Err(_) => (StatusCode::NOT_FOUND, Vec::new()),
                }
            }
        }),
    );
    let tamper_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let tamper_addr = tamper_listener.local_addr().unwrap();
    let tamper_handle = tokio::spawn(async move {
        axum::serve(tamper_listener, tamper_router).await.unwrap();
    });

    // Downstream with tampered blob_source must reject corrupted payloads and fallback to upstream_url!
    let ds2_data = tmp.path().join("ds-tamper-fallback");
    let mut ds2_cfg = base_config(
        SyncMode::Downstream,
        "cn",
        ds2_data.clone(),
        tmp.path().join("no-git").to_string_lossy().to_string(),
        Some(upstream_url.clone()),
        Some(key_file.clone()),
    );
    ds2_cfg.blob_sources = vec![format!("http://{tamper_addr}/tampered/{{rev}}/{{path}}")];

    let ds2_state = AppState::new(ds2_cfg).unwrap();
    let out2 = ds2_state.sync_once().await.unwrap();
    assert!(matches!(out2, SyncOutcome::Updated { ref revision, .. } if revision == &rev1));
    assert!(
        tamper_hits.load(Ordering::Relaxed) >= 5,
        "tampered blob_source should have been tried first before fallback"
    );

    let ds2_snap = ds2_state.current_snapshot().unwrap();
    let expected_msr = fs::read(repo_dir.join("dist/demo-a-1.0.0.msr")).unwrap();
    let actual_msr = fs::read(ds2_snap.release_dir.join("dist/demo-a-1.0.0.msr")).unwrap();
    assert_eq!(
        actual_msr, expected_msr,
        "fallback to upstream must deliver authentic uncorrupted file"
    );

    // No leftover .part.* temp files in blobs/
    for entry in fs::read_dir(ds2_data.join("blobs")).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        assert!(
            !name.contains(".part."),
            "unexpected leftover temp file in blobs/: {name}"
        );
    }

    // 5. Verify stale blob pruning after 4 updates (3 releases kept -> rev1-only README blob pruned)
    let rev1_readme_sha =
        ds1_state.current_snapshot().unwrap().manifest.files["plugins/demo-a/README.md"]
            .sha256
            .clone();
    assert!(ds1_data.join("blobs").join(&rev1_readme_sha).is_file());

    for i in 2..=5 {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        fs::write(
            repo_dir.join("plugins/demo-a/README.md"),
            format!("# Demo A v{i}\n"),
        )
        .unwrap();
        run_git(&repo_dir, &["add", "."]);
        run_git(&repo_dir, &["commit", "-m", &format!("readme v{i}")]);
        upstream_state.sync_once().await.unwrap();
        ds1_state.sync_once().await.unwrap();
    }

    assert!(
        !ds1_data.join("blobs").join(&rev1_readme_sha).exists(),
        "stale blob no longer referenced by surviving releases should be pruned"
    );
    // Unchanged .msr blob is still referenced by active releases and must remain cached
    assert!(
        ds1_data.join("blobs").join(&msr_entry.sha256).is_file(),
        "referenced blob must remain in blobs/"
    );

    good_handle.abort();
    tamper_handle.abort();
    upstream_handle.abort();
}
