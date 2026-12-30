#[cfg(not(target_family = "wasm"))]
use std::collections::BTreeMap;
#[cfg(not(target_family = "wasm"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_family = "wasm"))]
use std::sync::{OnceLock, mpsc::Sender};

#[cfg(not(target_family = "wasm"))]
use aimes_plugin_mirror_client::{self as mirror, StoreOrigin, TrustedFileHashes};

#[cfg(not(target_family = "wasm"))]
use crate::native_bridge;

use super::MAX_PACKAGE_BYTES;
use super::models::StoreListing;
#[cfg(not(target_family = "wasm"))]
use super::models::{StoreIndex, StoreIndexCache};
use super::origins::sha256_hex;
#[cfg(not(target_family = "wasm"))]
use super::origins::{
    base_url_from_index, decode_bootstrap_icons_map, default_desktop_origins, is_allowed_http_url,
    is_official_default_index, local_path_from_url_or_path, mirror_candidates_for_package,
    mirror_spec, normalize_origin, read_local_bounded, record_preferred_origin_for_url,
    resolve_effective_sha256, resolve_relative_url, sanitize_cache_filename,
};
#[cfg(not(target_family = "wasm"))]
use super::{
    ICON_FETCH_CONCURRENCY, MAX_ICON_BYTES, MAX_INDEX_BYTES, StoreIconPayload, StoreJobEvent,
};

#[cfg(not(target_family = "wasm"))]
static SHARED_HTTP_AGENT: OnceLock<ureq::Agent> = OnceLock::new();

#[cfg(not(target_family = "wasm"))]
const PROXY_ENV_PRIORITY: &[&str] = &[
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
];

#[cfg(not(target_family = "wasm"))]
fn env_proxy_value<F>(lookup: &F, names: &[&str]) -> Option<String>
where
    F: Fn(&str) -> Option<String>,
{
    names.iter().find_map(|name| {
        lookup(name)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    })
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn build_proxy(raw: &str, no_proxy: Option<&str>) -> Option<ureq::Proxy> {
    let parsed = ureq::Proxy::new(raw.trim()).ok()?;
    let mut builder = ureq::Proxy::builder(parsed.protocol())
        .host(parsed.host())
        .port(parsed.port())
        .resolve_target(parsed.resolve_target());
    if let Some(username) = parsed.username() {
        builder = builder.username(username);
    }
    if let Some(password) = parsed.password() {
        builder = builder.password(password);
    }
    if let Some(entries) = no_proxy {
        for entry in entries.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            builder = builder.no_proxy(entry);
        }
    }
    builder.build().ok()
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn proxy_from_env_vars<F>(lookup: F) -> Option<ureq::Proxy>
where
    F: Fn(&str) -> Option<String>,
{
    // Prefer HTTP(S) CONNECT proxies over ALL_PROXY (ureq's default env lookup gives
    // ALL_PROXY top priority), while preserving native SOCKS4/SOCKS5/SOCKS5H support and
    // falling back to lower-priority proxy vars when a higher-priority value is malformed.
    let no_proxy = env_proxy_value(&lookup, &["NO_PROXY", "no_proxy"]);
    PROXY_ENV_PRIORITY.iter().find_map(|key| {
        let val = lookup(key)?;
        let trimmed = val.trim();
        if trimmed.is_empty() {
            return None;
        }
        build_proxy(trimmed, no_proxy.as_deref())
    })
}

#[cfg(not(target_family = "wasm"))]
fn proxy_from_env() -> Option<ureq::Proxy> {
    proxy_from_env_vars(|name| std::env::var(name).ok())
}

#[cfg(not(target_family = "wasm"))]
fn select_http_proxy() -> Option<ureq::Proxy> {
    if let Some(proxy) = proxy_from_env() {
        return Some(proxy);
    }
    // Keep the Windows registry system-proxy fallback when no proxy env is configured.
    #[cfg(windows)]
    {
        ureq::Proxy::try_from_env()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn shared_http_agent() -> &'static ureq::Agent {
    SHARED_HTTP_AGENT.get_or_init(|| {
        let mut builder = ureq::Agent::config_builder()
            .timeout_connect(Some(std::time::Duration::from_millis(2500)))
            .timeout_global(Some(std::time::Duration::from_secs(20)))
            .http_status_as_error(false)
            .https_only(false)
            .proxy(select_http_proxy());
        #[cfg(not(target_os = "android"))]
        {
            builder = builder.tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            );
        }
        builder.build().into()
    })
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn fetch_http_bytes(
    url: &str,
    timeout_secs: u64,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let allow_http = is_allowed_http_url(url);
    if url.starts_with("http://") && !allow_http {
        return Err("已禁止未授权的明文 HTTP 请求".to_string());
    }

    let agent = shared_http_agent();
    let req = agent.get(url).header(
        "User-Agent",
        concat!("MisaRin2/", env!("CARGO_PKG_VERSION")),
    );

    let mut cfg = req
        .config()
        .timeout_global(Some(std::time::Duration::from_secs(timeout_secs)))
        .http_status_as_error(false)
        .https_only(!allow_http);
    if timeout_secs >= 60 {
        cfg = cfg
            .timeout_connect(Some(std::time::Duration::from_secs(6)))
            .timeout_recv_response(Some(std::time::Duration::from_secs(15)));
    }
    let mut response = cfg.build().call().map_err(|e| format!("请求失败: {e}"))?;

    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("HTTP {status}"));
    }

    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    if let Some(ct) = content_type {
        if mirror::is_html_content_type(Some(&ct)) {
            return Err(format!("返回了非预期页面 ({ct})"));
        }
    }

    let bytes = response
        .body_mut()
        .with_config()
        .limit((max_bytes + 1) as u64)
        .read_to_vec()
        .map_err(|e| format!("读取响应失败: {e}"))?;
    if bytes.len() > max_bytes {
        return Err(format!("文件超出上限 ({max_bytes} bytes)"));
    }

    Ok(bytes)
}

#[cfg(not(target_family = "wasm"))]
fn extract_host_from_url(url: &str) -> &str {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    rest.split('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(url)
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn summarize_candidate_failures(
    candidates_len: usize,
    errors: &[(String, String)],
) -> String {
    if errors.is_empty() {
        return format!("所有下载节点均失败（共尝试 {candidates_len} 个）: 网络不可用");
    }
    let summary = errors
        .iter()
        .map(|(url, reason)| format!("{}: {}", extract_host_from_url(url), reason))
        .collect::<Vec<_>>()
        .join("；");
    format!("所有下载节点均失败（共尝试 {candidates_len} 个）: {summary}")
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn fetch_candidates_with_fallback<F>(
    candidates: &[String],
    timeout_secs: u64,
    max_bytes: usize,
    validate: F,
) -> Result<Vec<u8>, String>
where
    F: Fn(&[u8]) -> Result<(), String>,
{
    let default_origins = default_desktop_origins();
    let mut errors: Vec<(String, String)> = Vec::new();
    for candidate in candidates {
        match fetch_http_bytes(candidate, timeout_secs, max_bytes) {
            Ok(bytes) => match validate(&bytes) {
                Ok(()) => {
                    record_preferred_origin_for_url(candidate, &default_origins);
                    return Ok(bytes);
                }
                Err(reason) => errors.push((candidate.clone(), reason)),
            },
            Err(reason) => errors.push((candidate.clone(), reason)),
        }
    }

    Err(summarize_candidate_failures(candidates.len(), &errors))
}

#[cfg(not(target_family = "wasm"))]
fn disk_index_cache_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("index_cache.json")
}

#[cfg(not(target_family = "wasm"))]
fn disk_icon_cache_path(cache_dir: &Path, plugin_id: &str, rel_name: &str) -> PathBuf {
    let ext = Path::new(rel_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(sanitize_cache_filename)
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| "bin".to_string());
    let safe_id = sanitize_cache_filename(plugin_id);
    cache_dir.join("icons").join(format!("{safe_id}.{ext}"))
}

#[cfg(not(target_family = "wasm"))]
fn atomic_write_bytes(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    if std::fs::write(&tmp, bytes).is_ok() {
        if std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::write(path, bytes);
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn load_disk_index_cache(
    cache_dir: &Path,
    expected_key: &str,
) -> Option<StoreIndexCache> {
    let raw = std::fs::read(disk_index_cache_path(cache_dir)).ok()?;
    let cache: StoreIndexCache = serde_json::from_slice(&raw).ok()?;
    if cache.cache_key != expected_key {
        return None;
    }
    Some(cache)
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn load_disk_cached_icons(
    cache_dir: &Path,
    icon_names: &BTreeMap<String, String>,
) -> Vec<StoreIconPayload> {
    let mut out = Vec::new();
    for (plugin_id, rel_name) in icon_names {
        let p = disk_icon_cache_path(cache_dir, plugin_id, rel_name);
        if let Ok(bytes) = read_local_bounded(&p, MAX_ICON_BYTES) {
            if !bytes.is_empty() {
                out.push(StoreIconPayload {
                    plugin_id: plugin_id.clone(),
                    rel_name: rel_name.clone(),
                    bytes,
                });
            }
        }
    }
    out
}

#[cfg(not(target_family = "wasm"))]
#[allow(clippy::too_many_arguments)]
pub(super) fn save_disk_index_and_icons(
    cache_dir: &Path,
    cache_key: &str,
    etag: Option<String>,
    revision: Option<String>,
    origin: &str,
    base_url: &str,
    index: &StoreIndex,
    icons: &[StoreIconPayload],
    files: &TrustedFileHashes,
) {
    let mut icon_names = load_disk_index_cache(cache_dir, cache_key)
        .map(|c| c.icon_names)
        .unwrap_or_default();
    for icon in icons {
        let p = disk_icon_cache_path(cache_dir, &icon.plugin_id, &icon.rel_name);
        atomic_write_bytes(&p, &icon.bytes);
        icon_names.insert(icon.plugin_id.clone(), icon.rel_name.clone());
    }
    let cache = StoreIndexCache {
        version: 1,
        cache_key: cache_key.to_string(),
        etag,
        revision,
        origin: normalize_origin(origin),
        base_url: normalize_origin(base_url),
        index: index.clone(),
        icon_names,
        inline_icons_b64: BTreeMap::new(),
        files: files.clone(),
    };
    if let Ok(raw) = serde_json::to_vec(&cache) {
        atomic_write_bytes(&disk_index_cache_path(cache_dir), &raw);
    }
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn save_disk_extra_icons(cache_dir: &Path, cache_key: &str, icons: &[StoreIconPayload]) {
    if icons.is_empty() {
        return;
    }
    for icon in icons {
        let p = disk_icon_cache_path(cache_dir, &icon.plugin_id, &icon.rel_name);
        atomic_write_bytes(&p, &icon.bytes);
    }
    if let Some(mut cache) = load_disk_index_cache(cache_dir, cache_key) {
        for icon in icons {
            cache
                .icon_names
                .insert(icon.plugin_id.clone(), icon.rel_name.clone());
        }
        if let Ok(raw) = serde_json::to_vec(&cache) {
            atomic_write_bytes(&disk_index_cache_path(cache_dir), &raw);
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn notify_wake(wake: &Option<bern::wake::Waker>) {
    if let Some(w) = wake {
        w.wake();
    }
    native_bridge::wake_ui();
}

#[cfg(not(target_family = "wasm"))]
struct MissingIconJob {
    plugin_id: String,
    rel_name: String,
    candidates: Vec<String>,
    expected_sha256: Option<String>,
}

#[cfg(not(target_family = "wasm"))]
fn collect_missing_icon_jobs(
    listings: &[StoreListing],
    have_icons: &[StoreIconPayload],
    base_url: &str,
    trusted_files: &TrustedFileHashes,
) -> Vec<MissingIconJob> {
    let have_ids: std::collections::HashSet<&str> =
        have_icons.iter().map(|i| i.plugin_id.as_str()).collect();
    let mut jobs = Vec::new();
    for item in listings {
        if have_ids.contains(item.id.as_str()) {
            continue;
        }
        let Some(ref icon_rel) = item.icon else {
            continue;
        };
        let rel = if item.path.is_empty() {
            icon_rel.clone()
        } else {
            format!("{}/{}", item.path.trim_end_matches('/'), icon_rel)
        };
        let Some(icon_url) = resolve_relative_url(base_url, &rel) else {
            continue;
        };
        let expected_sha256 = resolve_effective_sha256("", &rel, &icon_url, trusted_files);
        let candidates = mirror_candidates_for_package(&icon_url, expected_sha256.is_some());
        jobs.push(MissingIconJob {
            plugin_id: item.id.clone(),
            rel_name: icon_rel.clone(),
            candidates,
            expected_sha256,
        });
    }
    jobs
}

#[cfg(not(target_family = "wasm"))]
fn fetch_icons_concurrently(jobs: Vec<MissingIconJob>) -> Vec<StoreIconPayload> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    if jobs.is_empty() {
        return Vec::new();
    }
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<StoreIconPayload>> = Mutex::new(Vec::new());
    let worker_count = jobs.len().min(ICON_FETCH_CONCURRENCY);

    std::thread::scope(|s| {
        for _ in 0..worker_count {
            let jobs_ref = &jobs;
            let next_ref = &next;
            let res_ref = &results;
            s.spawn(move || {
                loop {
                    let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs_ref.get(idx) else {
                        break;
                    };
                    let expected_sha = job.expected_sha256.as_deref();
                    if let Ok(bytes) =
                        fetch_candidates_with_fallback(&job.candidates, 6, MAX_ICON_BYTES, |b| {
                            if b.is_empty() {
                                return Err("图标为空".to_string());
                            }
                            if mirror::looks_like_html(b) {
                                return Err("图标响应为 HTML 页面".to_string());
                            }
                            if let Some(expected) = expected_sha {
                                mirror::verify_sha256(b, expected)?;
                            }
                            Ok(())
                        })
                    {
                        if let Ok(mut guard) = res_ref.lock() {
                            guard.push(StoreIconPayload {
                                plugin_id: job.plugin_id.clone(),
                                rel_name: job.rel_name.clone(),
                                bytes,
                            });
                        }
                    }
                }
            });
        }
    });

    results.into_inner().unwrap_or_default()
}

#[cfg(not(target_family = "wasm"))]
#[allow(clippy::too_many_arguments)]
pub(super) fn run_native_store_refresh(
    origins_override: Option<Vec<StoreOrigin>>,
    env_index_override: Option<String>,
    cache_dir: Option<PathBuf>,
    cache_key: String,
    if_none_match: Option<String>,
    has_cached_listings: bool,
    pubkey_hex: String,
    silent: bool,
    tx: Sender<StoreJobEvent>,
    wake: Option<bern::wake::Waker>,
) {
    // 1. Handle local file path override (used by local integration tests and offline bundles).
    if let Some(ref custom_url) = env_index_override {
        if let Some(local_path) = local_path_from_url_or_path(custom_url) {
            let base_url = base_url_from_index(custom_url);
            match read_local_bounded(&local_path, MAX_INDEX_BYTES).and_then(|raw| {
                let index: StoreIndex = serde_json::from_slice(&raw)
                    .map_err(|e| format!("解析插件商店索引失败: {e}"))?;
                let mut icons = Vec::new();
                for item in &index.plugins {
                    let Some(ref icon_rel) = item.icon else {
                        continue;
                    };
                    let rel = if item.path.is_empty() {
                        icon_rel.clone()
                    } else {
                        format!("{}/{}", item.path.trim_end_matches('/'), icon_rel)
                    };
                    if let Some(icon_url) = resolve_relative_url(&base_url, &rel) {
                        if let Some(lp) = local_path_from_url_or_path(&icon_url) {
                            if let Ok(bytes) = read_local_bounded(&lp, MAX_ICON_BYTES) {
                                icons.push(StoreIconPayload {
                                    plugin_id: item.id.clone(),
                                    rel_name: icon_rel.clone(),
                                    bytes,
                                });
                            }
                        }
                    }
                }
                Ok((index.plugins, icons))
            }) {
                Ok((listings, icons)) => {
                    let _ = tx.send(StoreJobEvent::IndexLoaded {
                        listings,
                        base_url,
                        icons,
                        trusted_files: TrustedFileHashes::new(),
                        etag: None,
                        revision: None,
                        icons_pending: false,
                    });
                }
                Err(error) => {
                    let _ = tx.send(StoreJobEvent::IndexFailed { error, silent });
                }
            }
            notify_wake(&wake);
            return;
        }
    }

    // 2. Delegate multi-origin bootstrap / fallback / Ed25519 / 304 fetching to `UreqMirrorClient`.
    let mut spec = mirror_spec();
    spec.verifying_key_hex = pubkey_hex;

    let (origins, explicit_single_url) = if let Some(custom_origins) = origins_override {
        (custom_origins, None)
    } else if let Some(ref custom_url) = env_index_override {
        if is_official_default_index(custom_url) {
            (default_desktop_origins(), None)
        } else {
            if custom_url.len() >= 7 && custom_url[..7].eq_ignore_ascii_case("http://") {
                let custom_base = base_url_from_index(custom_url);
                if !custom_base.is_empty() {
                    spec.jp_mirror_root = Some(custom_base);
                }
            }
            (Vec::new(), Some(custom_url.clone()))
        }
    } else {
        (default_desktop_origins(), None)
    };

    let client = mirror::UreqMirrorClient::with_agent(spec, shared_http_agent().clone());
    let cached_etag = if has_cached_listings {
        if_none_match.as_deref()
    } else {
        None
    };

    let fetch_res = if let Some(ref custom_url) = explicit_single_url {
        client.fetch_url_with_fallback(Some(custom_url), &[], cached_etag)
    } else {
        client.fetch_index(&origins, cached_etag)
    };

    match fetch_res {
        Ok(mirror::IndexFetchResult::NotModified { base_url, .. }) => {
            let _ = tx.send(StoreJobEvent::IndexNotModified { base_url });
            notify_wake(&wake);
        }
        Ok(mirror::IndexFetchResult::Loaded(loaded)) => {
            let parsed_val: Result<serde_json::Value, _> = serde_json::from_str(&loaded.index_json);
            if !matches!(
                parsed_val,
                Ok(ref v) if v.get("plugins").is_some_and(|p| p.is_array())
            ) {
                let _ = tx.send(StoreJobEvent::IndexFailed {
                    error: format!("{}: 索引缺少 plugins 数组", loaded.base_url),
                    silent,
                });
                notify_wake(&wake);
                return;
            }
            let index: StoreIndex = match serde_json::from_str(&loaded.index_json) {
                Ok(idx) => idx,
                Err(e) => {
                    let _ = tx.send(StoreJobEvent::IndexFailed {
                        error: format!("{}: 解析插件商店索引失败: {e}", loaded.base_url),
                        silent,
                    });
                    notify_wake(&wake);
                    return;
                }
            };

            let base_url = normalize_origin(&loaded.base_url);
            let trusted_files = loaded.files;

            let icons = if loaded.from_bootstrap {
                let decoded = decode_bootstrap_icons_map(&index.plugins, &loaded.icons);
                if let Some(ref dir) = cache_dir {
                    save_disk_index_and_icons(
                        dir,
                        &cache_key,
                        loaded.etag.clone(),
                        loaded.revision.clone(),
                        &base_url,
                        &base_url,
                        &index,
                        &decoded,
                        &trusted_files,
                    );
                }
                decoded
            } else {
                // Reuse any icons already cached on disk so listings render immediately with icons.
                let cached_icons = cache_dir
                    .as_deref()
                    .and_then(|dir| load_disk_index_cache(dir, &cache_key))
                    .map(|c| load_disk_cached_icons(cache_dir.as_deref().unwrap(), &c.icon_names))
                    .unwrap_or_default();
                if let Some(ref dir) = cache_dir {
                    save_disk_index_and_icons(
                        dir,
                        &cache_key,
                        loaded.etag.clone(),
                        loaded.revision.clone(),
                        &base_url,
                        &base_url,
                        &index,
                        &[],
                        &trusted_files,
                    );
                }
                cached_icons
            };

            let missing_jobs =
                collect_missing_icon_jobs(&index.plugins, &icons, &base_url, &trusted_files);
            let icons_pending = !missing_jobs.is_empty();

            // Emit catalog immediately without blocking on missing icon downloads.
            let _ = tx.send(StoreJobEvent::IndexLoaded {
                listings: index.plugins,
                base_url,
                icons,
                trusted_files,
                etag: loaded.etag,
                revision: loaded.revision,
                icons_pending,
            });
            notify_wake(&wake);

            if icons_pending {
                let extra_icons = fetch_icons_concurrently(missing_jobs);
                if !extra_icons.is_empty() {
                    if let Some(ref dir) = cache_dir {
                        save_disk_extra_icons(dir, &cache_key, &extra_icons);
                    }
                    let _ = tx.send(StoreJobEvent::IconsLoaded { icons: extra_icons });
                    notify_wake(&wake);
                }
            }
        }
        Err(err) => {
            let _ = tx.send(StoreJobEvent::IndexFailed { error: err, silent });
            notify_wake(&wake);
        }
    }
}

// ---------------------------------------------------------------------------
// Web (WASM) async bootstrap / fallback chain with Ed25519 + 304 + localStorage cache
// ---------------------------------------------------------------------------

pub fn validate_package_bytes(bytes: &[u8], listing: &StoreListing) -> Result<(), String> {
    validate_package_bytes_with_sha256(bytes, listing, None)
}

/// Validate downloaded package bytes against magic header expectations and an optional fallback
/// trusted SHA-256 digest (e.g. from a signed `/v1/bootstrap.json` `files` table).
pub fn validate_package_bytes_with_sha256(
    bytes: &[u8],
    listing: &StoreListing,
    fallback_sha256: Option<&str>,
) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("下载的安装包为空".to_string());
    }
    if mirror::looks_like_html(bytes) {
        return Err("返回了非预期 HTML 页面，已拦截安装".to_string());
    }

    let pkg_lower = listing.package.trim().to_ascii_lowercase();
    let kind_lower = listing.kind.trim().to_ascii_lowercase();

    let trimmed_bom = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };

    if pkg_lower.ends_with(".mrb") || kind_lower == "brush_mrb" {
        let is_zip = bytes.len() >= 4 && &bytes[..2] == b"PK";
        let is_mrb_text = trimmed_bom.starts_with(b"MRB-TEXT");
        if !is_zip && !is_mrb_text {
            return Err("不是有效的 .mrb 笔刷文件".to_string());
        }
    } else if pkg_lower.ends_with(".kpp") || kind_lower == "brush_kpp" {
        if bytes.len() < 8 || &bytes[..4] != b"\x89PNG" {
            return Err("不是有效的 .kpp 笔刷文件".to_string());
        }
    } else if pkg_lower.ends_with(".myb") || kind_lower == "brush_myb" {
        let first_non_ws = trimmed_bom
            .iter()
            .copied()
            .find(|b| !b.is_ascii_whitespace());
        if first_non_ws != Some(b'{') {
            return Err("不是有效的 MyPaint .myb 笔刷文件".to_string());
        }
    } else if pkg_lower.ends_with(".gpl") || kind_lower == "palette_gpl" {
        let head = String::from_utf8_lossy(&trimmed_bom[..trimmed_bom.len().min(64)]);
        if !head
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("gimp palette")
        {
            return Err("不是有效的 GIMP .gpl 调色板文件".to_string());
        }
    } else if pkg_lower.ends_with(".ase")
        || pkg_lower.ends_with(".aseprite")
        || kind_lower == "palette_ase"
    {
        if bytes.len() < 128 || u16::from_le_bytes([bytes[4], bytes[5]]) != 0xA5E0 {
            return Err("不是有效的 Aseprite .ase 调色板文件".to_string());
        }
    } else if kind_lower == "palette_json"
        || (pkg_lower.ends_with(".json") && listing.is_palette_package())
    {
        let first_non_ws = trimmed_bom
            .iter()
            .copied()
            .find(|b| !b.is_ascii_whitespace());
        if first_non_ws != Some(b'{') {
            return Err("不是有效的 JSON 调色板文件".to_string());
        }
    } else if bytes.len() < 4 || &bytes[..2] != b"PK" {
        return Err("不是有效的 .msr / .bundle 插件包".to_string());
    }

    let expected_sha = {
        let direct = listing.sha256.trim();
        if !direct.is_empty() {
            Some(direct)
        } else {
            fallback_sha256.map(str::trim).filter(|s| !s.is_empty())
        }
    };
    if let Some(expected) = expected_sha {
        mirror::verify_sha256(bytes, expected).map_err(|_| {
            let actual = sha256_hex(bytes);
            format!(
                "SHA-256 校验失败 (期望 {}，实际 {actual})",
                expected.to_ascii_lowercase()
            )
        })?;
    }
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn fetch_verified_package(
    package_url: &str,
    listing: &StoreListing,
    trusted_sha256: Option<&str>,
) -> Result<Vec<u8>, String> {
    if let Some(local) = local_path_from_url_or_path(package_url) {
        let bytes = read_local_bounded(&local, MAX_PACKAGE_BYTES)?;
        validate_package_bytes_with_sha256(&bytes, listing, trusted_sha256)?;
        return Ok(bytes);
    }
    let has_sha256 = !listing.sha256.trim().is_empty() || trusted_sha256.is_some();
    let candidates = mirror_candidates_for_package(package_url, has_sha256);
    fetch_candidates_with_fallback(&candidates, 120, MAX_PACKAGE_BYTES, |bytes| {
        validate_package_bytes_with_sha256(bytes, listing, trusted_sha256)
    })
}

/// Upload a packaged brush pack JSON payload (with base64 `.msr` bytes) to an HTTP/HTTPS endpoint.
#[cfg(not(target_family = "wasm"))]
pub fn post_brush_pack_upload(url: &str, payload: &serde_json::Value) -> Result<String, String> {
    let agent = shared_http_agent();
    let body = serde_json::to_vec(payload).map_err(|e| format!("序列化上传载荷失败: {e}"))?;
    let mut response = agent
        .post(url)
        .header(
            "User-Agent",
            concat!("MisaRin2/", env!("CARGO_PKG_VERSION")),
        )
        .header("Content-Type", "application/json")
        .config()
        .timeout_connect(Some(std::time::Duration::from_secs(10)))
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .http_status_as_error(false)
        .https_only(false)
        .build()
        .send(body.as_slice())
        .map_err(|e| format!("上传请求失败: {e}"))?;
    let status = response.status().as_u16();
    let resp_text = response
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_string()
        .unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(format!("上传接口返回 HTTP {status}: {}", resp_text.trim()));
    }
    Ok(resp_text)
}
