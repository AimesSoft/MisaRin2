use std::collections::BTreeMap;
use std::sync::Mutex;

use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};

use super::transport::{build_proxy, proxy_from_env_vars, summarize_candidate_failures};
use super::*;

static TEST_ORIGIN_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn mirror_candidates_prioritize_cn_jp_and_sticky_origin() {
    let _guard = TEST_ORIGIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    set_preferred_origin(None);
    let official =
        "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/plugins.json";
    let cands = mirror_candidates(official);
    assert_eq!(cands.len(), 7);
    assert_eq!(cands[0], format!("{CN_MIRROR_ORIGIN}plugins.json"));
    assert_eq!(cands[1], format!("{JP_MIRROR_ORIGIN}plugins.json"));
    assert_eq!(cands[2], format!("{JSDELIVR_ORIGIN}plugins.json"));
    assert_eq!(cands[3], format!("{GITHUB_RAW_ORIGIN}plugins.json"));
    assert_eq!(cands[4], format!("{GHFAST_ORIGIN}plugins.json"));
    assert_eq!(
        cands[5],
        "https://gh-proxy.com/https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/plugins.json"
    );
    assert_eq!(
        cands[6],
        "https://ghproxy.net/https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/plugins.json"
    );

    // Sticky healthy origin moves to position 0
    set_preferred_origin(Some(JP_MIRROR_ORIGIN.to_string()));
    let sticky_cands = mirror_candidates(official);
    assert_eq!(sticky_cands[0], format!("{JP_MIRROR_ORIGIN}plugins.json"));
    assert_eq!(sticky_cands[1], format!("{CN_MIRROR_ORIGIN}plugins.json"));
    set_preferred_origin(None);

    // Web origins exclude plaintext HTTP and prioritize JP HTTPS multi-tenant origin
    let web = default_web_origins(Some("https://app.example.com/plugin-store/"));
    assert!(web.iter().all(|o| !o.base_url.starts_with("http://")));
    assert_eq!(web[0].base_url, JP_MIRROR_ORIGIN);
    assert_eq!(web[1].base_url, "https://app.example.com/plugin-store/");

    let custom = "https://example.com/plugins.json";
    assert_eq!(mirror_candidates(custom), vec![custom.to_string()]);

    let traversal =
        "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/../secret";
    assert!(!is_mirror_eligible(traversal));
    assert_eq!(mirror_candidates(traversal), vec![traversal.to_string()]);
}

#[test]
fn ed25519_signature_verification_and_http_policy() {
    let sk = SigningKey::from_bytes(&[7u8; 32]);
    let pk_hex: String = sk
        .verifying_key()
        .to_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let body = br#"{"version":1,"plugins":[]}"#;
    let sig = sk.sign(body);
    let sig_b64 = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());

    // Plaintext HTTP: missing signature -> rejected
    assert!(
        verify_index_response_security(
            "http://43.142.85.190/plugins/misarin2/v1/bootstrap.json",
            body,
            None,
            &pk_hex
        )
        .is_err()
    );

    // Plaintext HTTP: invalid signature -> rejected
    assert!(
        verify_index_response_security(
            "http://43.142.85.190/plugins/misarin2/v1/bootstrap.json",
            body,
            Some("AAAA"),
            &pk_hex
        )
        .is_err()
    );

    // Plaintext HTTP: tampered body -> rejected
    assert!(
        verify_index_response_security(
            "http://43.142.85.190/plugins/misarin2/v1/bootstrap.json",
            br#"{"version":1,"plugins":[{"id":"evil"}]}"#,
            Some(&sig_b64),
            &pk_hex
        )
        .is_err()
    );

    // Plaintext HTTP: valid signature -> accepted
    assert!(
        verify_index_response_security(
            "http://43.142.85.190/plugins/misarin2/v1/bootstrap.json",
            body,
            Some(&sig_b64),
            &pk_hex
        )
        .is_ok()
    );

    // HTTPS: no signature header (e.g. jsDelivr/GitHub) -> accepted
    assert!(
        verify_index_response_security(
            "https://cdn.jsdelivr.net/gh/AimesSoft/misarin2_plugin@main/plugins.json",
            body,
            None,
            &pk_hex
        )
        .is_ok()
    );

    // HTTPS: bad signature header -> rejected
    assert!(
        verify_index_response_security(
            "https://plugins.aimes-soft.com/misarin2/v1/bootstrap.json",
            body,
            Some("AAAA"),
            &pk_hex
        )
        .is_err()
    );
}

#[test]
fn trusted_files_table_supplies_sha256_for_packages_and_icons() {
    let _guard = TEST_ORIGIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    set_preferred_origin(None);
    let payload = b"PK\x03\x04fake-msr-zip-bytes";
    let digest = sha256_hex(payload);

    let mut files_map = BTreeMap::new();
    files_map.insert(
        "dist/demo.msr".to_string(),
        BootstrapFileEntry {
            size: payload.len() as u64,
            sha256: digest.clone(),
        },
    );
    let trusted = TrustedFileHashes::from_map(files_map);

    let pkg_url = format!("{CN_MIRROR_ORIGIN}dist/demo.msr");
    let resolved = resolve_effective_sha256("", "dist/demo.msr", &pkg_url, &trusted);
    assert_eq!(resolved.as_deref(), Some(digest.as_str()));

    let listing: StoreListing = serde_json::from_value(serde_json::json!({
        "id": "demo",
        "title": "Demo",
        "version": "1.0.0",
        "package": "dist/demo.msr"
    }))
    .unwrap();
    assert!(listing.sha256.is_empty());

    // With trusted SHA-256 fallback, CN HTTP is allowed and hash is enforced
    let cands = mirror_candidates_for_package(&pkg_url, resolved.is_some());
    assert_eq!(cands[0], pkg_url);
    validate_package_bytes_with_sha256(payload, &listing, resolved.as_deref()).unwrap();
    assert!(
        validate_package_bytes_with_sha256(
            b"PK\x03\x04tampered-bytes",
            &listing,
            resolved.as_deref()
        )
        .is_err()
    );
}

#[test]
fn package_candidates_skip_plaintext_http_when_sha256_missing() {
    let _guard = TEST_ORIGIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    set_preferred_origin(None);
    let pkg_url = format!("{CN_MIRROR_ORIGIN}dist/demo.msr");
    let with_sha = mirror_candidates_for_package(&pkg_url, true);
    assert!(with_sha[0].starts_with("http://43.142.85.190/plugins/misarin2/"));

    let without_sha = mirror_candidates_for_package(&pkg_url, false);
    assert!(without_sha.iter().all(|u| u.starts_with("https://")));
    assert_eq!(without_sha[0], format!("{JP_MIRROR_ORIGIN}dist/demo.msr"));
}

#[test]
fn semver_comparisons_work() {
    assert!(host_meets_min_version("0.5.0", "0.5.0"));
    assert!(host_meets_min_version("0.6.0", "0.5.0"));
    assert!(!host_meets_min_version("0.4.9", "0.5.0"));
    assert!(is_newer_version("1.1.0", "1.0.0"));
    assert!(!is_newer_version("1.0.0", "1.0.0"));
}

#[test]
fn store_listing_i18n_resolves_five_locales_and_fallback_chain() {
    let json = serde_json::json!({
        "id": "demo-pack",
        "title": "默认标题",
        "description": "默认说明",
        "version": "1.0.0",
        "readme": "README.md",
        "brush_i18n": "brush_lang.json",
        "menus": [{"id": "open", "label": "打开"}],
        "media": [{"src": "media/demo.gif", "kind": "gif", "caption": "默认图注"}],
        "i18n": {
            "zh-Hans": {
                "title": "简体标题",
                "description": "简体说明",
                "readme": "README.md",
                "menus": {"open": "打开面板"},
                "media": {"media/demo.gif": "简体动图"}
            },
            "zh-Hant": {
                "title": "繁體標題"
            },
            "en": {
                "title": "English Title",
                "description": "English Desc",
                "readme": "README.en.md",
                "menus": {"open": "Open Panel"},
                "media": {"media/demo.gif": "English GIF"}
            },
            "ja": {
                "title": "日本語タイトル",
                "readme": "README.ja.md"
            }
        }
    });
    let listing: StoreListing = serde_json::from_value(json).expect("parse store listing");
    assert_eq!(listing.brush_i18n.as_deref(), Some("brush_lang.json"));

    // Exact matches
    assert_eq!(listing.localized_title("zh-Hans"), "简体标题");
    assert_eq!(listing.localized_title("zh_CN"), "简体标题");
    assert_eq!(listing.localized_title("en-US"), "English Title");
    assert_eq!(listing.localized_description("en"), "English Desc");
    assert_eq!(listing.localized_readme("en"), Some("README.en.md"));
    assert_eq!(
        listing.localized_menu_label("open", "打开", "en"),
        "Open Panel"
    );
    assert_eq!(
        listing.localized_media_caption("media/demo.gif", "默认图注", "en"),
        "English GIF"
    );

    // zh-Hant -> zh-Hans fallback for missing fields
    assert_eq!(listing.localized_title("zh-TW"), "繁體標題");
    assert_eq!(listing.localized_description("zh-Hant"), "简体说明");
    assert_eq!(
        listing.localized_menu_label("open", "打开", "zh-Hant"),
        "打开面板"
    );

    // ja partial & ko missing -> fallback to en
    assert_eq!(listing.localized_title("ja"), "日本語タイトル");
    assert_eq!(listing.localized_readme("ja"), Some("README.ja.md"));
    assert_eq!(listing.localized_description("ja"), "English Desc");
    assert_eq!(listing.localized_title("ko"), "English Title");
    assert_eq!(listing.localized_readme("ko"), Some("README.en.md"));
    assert_eq!(
        listing.localized_media_caption("media/demo.gif", "默认图注", "ko"),
        "English GIF"
    );
}

#[test]
fn summarize_candidate_failures_preserves_all_nodes() {
    let errors = vec![
        (
            "http://43.142.85.190/misarin-plugins/v1/dist/demo.msr".to_string(),
            "读取响应失败: timed out".to_string(),
        ),
        (
            "https://plugins.aimes-soft.com/v1/dist/demo.msr".to_string(),
            "HTTP 504".to_string(),
        ),
        (
            "https://cdn.jsdelivr.net/gh/AimesSoft/misarin2_plugin@main/dist/demo.msr"
                .to_string(),
            "HTTP 403".to_string(),
        ),
        (
            "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/dist/demo.msr"
                .to_string(),
            "请求失败: connection reset".to_string(),
        ),
        (
            "https://ghfast.top/https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/dist/demo.msr"
                .to_string(),
            "HTTP 502".to_string(),
        ),
    ];
    let msg = summarize_candidate_failures(errors.len(), &errors);
    assert!(msg.contains("共尝试 5 个"), "msg={msg}");
    assert!(
        msg.contains("43.142.85.190: 读取响应失败: timed out"),
        "msg={msg}"
    );
    assert!(
        msg.contains("plugins.aimes-soft.com: HTTP 504"),
        "msg={msg}"
    );
    assert!(msg.contains("cdn.jsdelivr.net: HTTP 403"), "msg={msg}");
    assert!(
        msg.contains("raw.githubusercontent.com: 请求失败: connection reset"),
        "msg={msg}"
    );
    assert!(msg.contains("ghfast.top: HTTP 502"), "msg={msg}");
    assert_eq!(
        msg.matches('；').count(),
        4,
        "5 个节点应以 4 个中文分号拼接: {msg}"
    );
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn proxy_env_prefers_http_proxy_over_socks_all_proxy() {
    let proxy = proxy_from_env_vars(|name| match name {
        "http_proxy" | "https_proxy" => Some("http://127.0.0.1:7890".to_string()),
        "all_proxy" => Some("socks5h://127.0.0.1:7890".to_string()),
        _ => None,
    })
    .expect("should select HTTP proxy");
    assert_eq!(proxy.protocol(), ureq::ProxyProtocol::Http);
    assert_eq!(proxy.host(), "127.0.0.1");
    assert_eq!(proxy.port(), 7890);
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn proxy_env_preserves_socks5h_vs_socks5_dns_resolution() {
    let socks5h = proxy_from_env_vars(|name| match name {
        "all_proxy" => Some("socks5h://user:pass@127.0.0.1:7891".to_string()),
        _ => None,
    })
    .expect("should parse socks5h proxy");
    assert_eq!(socks5h.protocol(), ureq::ProxyProtocol::Socks5h);
    assert!(!socks5h.resolve_target());
    assert_eq!(socks5h.host(), "127.0.0.1");
    assert_eq!(socks5h.port(), 7891);
    assert_eq!(socks5h.username(), Some("user"));
    assert_eq!(socks5h.password(), Some("pass"));

    let socks5h_upper = proxy_from_env_vars(|name| match name {
        "ALL_PROXY" => Some("SOCKS5H://127.0.0.1:7891".to_string()),
        _ => None,
    })
    .expect("should parse uppercase SOCKS5H proxy");
    assert_eq!(socks5h_upper.protocol(), ureq::ProxyProtocol::Socks5h);
    assert!(!socks5h_upper.resolve_target());

    let socks5 = proxy_from_env_vars(|name| match name {
        "all_proxy" => Some("socks5://127.0.0.1:7891".to_string()),
        _ => None,
    })
    .expect("should parse socks5 proxy");
    assert_eq!(socks5.protocol(), ureq::ProxyProtocol::Socks5);
    assert!(socks5.resolve_target());
    assert_eq!(socks5.host(), "127.0.0.1");
    assert_eq!(socks5.port(), 7891);
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn proxy_env_falls_back_when_higher_priority_var_is_malformed() {
    let http_fallback = proxy_from_env_vars(|name| match name {
        "HTTPS_PROXY" => Some("://bad-url".to_string()),
        "HTTP_PROXY" => Some("http://127.0.0.1:7890".to_string()),
        "ALL_PROXY" => Some("socks5h://127.0.0.1:7891".to_string()),
        _ => None,
    })
    .expect("should fall back from malformed HTTPS_PROXY to valid HTTP_PROXY");
    assert_eq!(http_fallback.protocol(), ureq::ProxyProtocol::Http);
    assert_eq!(http_fallback.host(), "127.0.0.1");
    assert_eq!(http_fallback.port(), 7890);

    let socks_fallback = proxy_from_env_vars(|name| match name {
        "HTTPS_PROXY" => Some("://bad-url".to_string()),
        "http_proxy" => Some("not a proxy".to_string()),
        "ALL_PROXY" => Some("socks5h://127.0.0.1:7891".to_string()),
        _ => None,
    })
    .expect("should fall back from malformed HTTP(S)_PROXY to valid ALL_PROXY");
    assert_eq!(socks_fallback.protocol(), ureq::ProxyProtocol::Socks5h);
    assert!(!socks_fallback.resolve_target());
    assert_eq!(socks_fallback.port(), 7891);
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn socks5h_agent_connect_returns_error_without_missing_connector_panic() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let port = listener.local_addr().expect("read local addr").port();
    drop(listener);

    let proxy = build_proxy(&format!("socks5h://127.0.0.1:{port}"), None)
        .expect("build socks5h proxy for closed port");
    assert_eq!(proxy.protocol(), ureq::ProxyProtocol::Socks5h);
    assert!(!proxy.resolve_target());

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_millis(500)))
        .timeout_global(Some(std::time::Duration::from_secs(2)))
        .http_status_as_error(false)
        .https_only(false)
        .proxy(Some(proxy))
        .build()
        .into();

    let err = agent
        .get("http://example.invalid/")
        .call()
        .expect_err("closed local SOCKS5H port must return connection error");
    let msg = err.to_string();
    assert!(
        !msg.contains("socks-proxy"),
        "unexpected missing socks-proxy feature error: {msg}"
    );
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn proxy_env_is_none_without_valid_proxy() {
    assert!(proxy_from_env_vars(|_| None).is_none());
    assert!(
        proxy_from_env_vars(|name| match name {
            "https_proxy" => Some("  ".to_string()),
            "http_proxy" => Some("not a proxy".to_string()),
            _ => None,
        })
        .is_none()
    );
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn proxy_env_preserves_no_proxy_bypass() {
    let proxy = proxy_from_env_vars(|name| match name {
        "https_proxy" => Some("http://127.0.0.1:7890".to_string()),
        "no_proxy" => Some("localhost, 127.0.0.1, *.local".to_string()),
        _ => None,
    })
    .expect("should select HTTP proxy with NO_PROXY entries");

    let local: ureq::http::Uri = "http://localhost:8080/".parse().unwrap();
    let lan: ureq::http::Uri = "https://studio.local/health".parse().unwrap();
    let remote: ureq::http::Uri = "https://plugins.aimes-soft.com/misarin2/v1/bootstrap.json"
        .parse()
        .unwrap();
    assert!(proxy.is_no_proxy(&local));
    assert!(proxy.is_no_proxy(&lan));
    assert!(!proxy.is_no_proxy(&remote));
}
