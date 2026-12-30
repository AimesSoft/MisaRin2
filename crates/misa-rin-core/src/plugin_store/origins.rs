use std::collections::{BTreeMap, HashMap};
#[cfg(not(target_family = "wasm"))]
use std::path::{Path, PathBuf};

use aimes_plugin_mirror_client::{
    self as mirror, BootstrapIconEntry, StoreOrigin, TrustedFileHashes,
};

use super::models::StoreListing;
#[cfg(not(target_family = "wasm"))]
use super::transport::fetch_candidates_with_fallback;
use super::{
    DEFAULT_STORE_INDEX_URL, LEGACY_JP_MIRROR_ORIGIN, MAX_ICON_BYTES, MISARIN_APP_ID,
    OFFICIAL_RAW_PREFIX, STORE_VERIFYING_KEY_HEX, StoreIconPayload,
};

/// Shared multi-tenant mirror specification for MisaRin2.
pub fn mirror_spec() -> mirror::AppMirrorSpec {
    mirror::AppMirrorSpec::misarin2()
}

/// Normalize an origin base URL so it always ends with `/`.
pub fn normalize_origin(origin: &str) -> String {
    let trimmed = origin.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.ends_with('/') {
        trimmed.to_string()
    } else {
        format!("{trimmed}/")
    }
}

/// Return the currently remembered healthy origin (ending with `/`), if any.
pub fn preferred_origin() -> Option<String> {
    mirror::preferred_origin(MISARIN_APP_ID)
}

/// Explicitly set or clear the remembered healthy origin.
pub fn set_preferred_origin(origin: Option<String>) {
    mirror::set_preferred_origin(MISARIN_APP_ID, origin);
}

pub(super) fn record_preferred_origin(origin: &str) {
    let norm = normalize_origin(origin);
    if !norm.is_empty() {
        set_preferred_origin(Some(norm));
    }
}

pub(super) fn record_preferred_origin_for_url(url: &str, origins: &[StoreOrigin]) {
    mirror::record_preferred_origin(MISARIN_APP_ID, url, origins);
}

/// Default ordered candidate origins for desktop & mobile platforms.
pub fn default_desktop_origins() -> Vec<StoreOrigin> {
    mirror_spec().default_desktop_origins()
}

/// Default ordered candidate origins for Web (`wasm32`) platforms (excludes plaintext HTTP).
pub fn default_web_origins(same_origin: Option<&str>) -> Vec<StoreOrigin> {
    let mut out = mirror_spec().default_web_origins();
    if let Some(so) = same_origin.map(normalize_origin).filter(|s| !s.is_empty()) {
        if !out.iter().any(|o| o.base_url == so) {
            let insert_idx = usize::from(!out.is_empty());
            out.insert(insert_idx, StoreOrigin::new(so, false));
        }
    }
    out
}

/// Reorder `origins` so the sticky preferred origin (if present in `origins`) is tried first.
pub fn ordered_origins(origins: Vec<StoreOrigin>) -> Vec<StoreOrigin> {
    mirror::ordered_origins(MISARIN_APP_ID, &origins)
}

/// Resolve the active Ed25519 verifying key hex (supports env override `MISARIN_PLUGIN_VERIFYING_KEY`).
pub fn resolve_verifying_key_hex(override_hex: Option<&str>) -> String {
    if let Some(k) = override_hex.map(str::trim).filter(|s| !s.is_empty()) {
        return k.to_string();
    }
    #[cfg(not(target_family = "wasm"))]
    if let Ok(val) = std::env::var("MISARIN_PLUGIN_VERIFYING_KEY") {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    STORE_VERIFYING_KEY_HEX.to_string()
}

pub(super) fn allowed_http_prefixes() -> Vec<String> {
    #[allow(unused_mut)]
    let mut prefixes = mirror_spec().allowed_http_prefixes();
    #[cfg(not(target_family = "wasm"))]
    if let Some(custom) = resolved_index_url_override() {
        if custom.len() >= 7 && custom[..7].eq_ignore_ascii_case("http://") {
            let custom_base = base_url_from_index(&custom);
            if !custom_base.is_empty() && !prefixes.contains(&custom_base) {
                prefixes.push(custom_base);
            }
        }
    }
    prefixes
}

/// Strictly verify an Ed25519 signature against raw body bytes via `aimes-plugin-mirror-client`.
pub fn verify_ed25519_signature(
    body: &[u8],
    signature: &str,
    pubkey_hex: &str,
) -> Result<(), String> {
    mirror::verify_ed25519_signature(body, signature, pubkey_hex)
}

/// Enforce transport + signature security policy for `/plugins.json` and `/v1/bootstrap.json`:
/// - Rejects empty or HTML responses.
/// - Plaintext `http://` MUST be allowlisted and carry a valid `X-Plugin-Signature` /
///   `X-MisaRin-Signature` verified by `pubkey_hex`.
/// - `https://` MUST verify the signature whenever the header is present;
///   third-party HTTPS mirrors without that header pass under TLS trust.
pub fn verify_index_response_security(
    url: &str,
    body: &[u8],
    signature_header: Option<&str>,
    pubkey_hex: &str,
) -> Result<(), String> {
    let prefixes = allowed_http_prefixes();
    mirror::verify_index_response_security(url, None, body, signature_header, pubkey_hex, &prefixes)
}

pub fn format_size_label(bytes: u64) -> String {
    if bytes == 0 {
        return String::new();
    }
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", (bytes as f64 / 1024.0).max(1.0))
    } else {
        format!("{bytes} B")
    }
}

pub(super) fn resolved_index_url_override() -> Option<String> {
    std::env::var("MISARIN_PLUGIN_INDEX")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(super) fn is_official_default_index(url: &str) -> bool {
    if url == DEFAULT_STORE_INDEX_URL
        || url == format!("{LEGACY_JP_MIRROR_ORIGIN}plugins.json")
        || url == format!("{LEGACY_JP_MIRROR_ORIGIN}v1/bootstrap.json")
        || url == format!("{}plugins.json", mirror::LEGACY_MISARIN_CN_ORIGIN)
        || url == format!("{}v1/bootstrap.json", mirror::LEGACY_MISARIN_CN_ORIGIN)
    {
        return true;
    }
    default_desktop_origins().into_iter().any(|origin| {
        url == format!("{}plugins.json", origin.base_url)
            || url == format!("{}v1/bootstrap.json", origin.base_url)
    })
}

pub fn resolved_index_url() -> String {
    resolved_index_url_override().unwrap_or_else(|| DEFAULT_STORE_INDEX_URL.to_string())
}

pub fn base_url_from_index(index_url: &str) -> String {
    if let Some((base, _)) = index_url.rsplit_once('/') {
        // Handle `/v1/bootstrap.json` -> strip trailing `/v1` to get origin root.
        let root = base.strip_suffix("/v1").unwrap_or(base);
        format!("{root}/")
    } else if let Some((base, _)) = index_url.rsplit_once('\\') {
        format!("{base}/")
    } else {
        String::new()
    }
}

/// Derive a browsable GitHub `tree/<branch>/<plugin_path>` URL from a store base URL
/// (official mirrors or raw GitHub URLs).
pub fn derive_github_tree_url(base_url: &str, plugin_path: &str) -> Option<String> {
    let norm = normalize_origin(base_url);
    let is_official_origin = norm == LEGACY_JP_MIRROR_ORIGIN
        || norm == mirror::LEGACY_MISARIN_CN_ORIGIN
        || default_desktop_origins()
            .iter()
            .any(|origin| origin.base_url == norm);
    if is_official_origin {
        let clean_path = plugin_path.trim().trim_matches('/');
        return if clean_path.is_empty() {
            Some("https://github.com/AimesSoft/misarin2_plugin".to_string())
        } else {
            Some(format!(
                "https://github.com/AimesSoft/misarin2_plugin/tree/main/{clean_path}"
            ))
        };
    }

    let rest = base_url.strip_prefix("https://raw.githubusercontent.com/")?;
    let mut parts = rest.trim_matches('/').splitn(3, '/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    let branch = parts.next().unwrap_or("main").trim();
    if owner.is_empty() || repo.is_empty() || branch.is_empty() {
        return None;
    }
    let clean_path = plugin_path.trim().trim_matches('/');
    if clean_path.is_empty() {
        Some(format!("https://github.com/{owner}/{repo}"))
    } else {
        Some(format!(
            "https://github.com/{owner}/{repo}/tree/{branch}/{clean_path}"
        ))
    }
}

/// Resolve an asset path relative to a plugin's directory inside the store repo (or an absolute `https://` URL).
pub fn resolve_plugin_asset_url(
    base_url: &str,
    plugin_path: &str,
    rel_or_url: &str,
) -> Option<String> {
    let trimmed = rel_or_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    if trimmed.starts_with("http://") || trimmed.starts_with('/') || trimmed.contains("..") {
        return None;
    }
    let clean_rel = trimmed.trim_start_matches("./");
    if clean_rel.is_empty() {
        return None;
    }
    let combined = if plugin_path.trim().is_empty() {
        clean_rel.to_string()
    } else {
        format!("{}/{}", plugin_path.trim().trim_matches('/'), clean_rel)
    };
    resolve_relative_url(base_url, &combined)
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn local_path_from_url_or_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("file://") {
        return Some(PathBuf::from(rest));
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return None;
    }
    let p = Path::new(trimmed);
    if p.is_absolute() {
        Some(p.to_path_buf())
    } else {
        None
    }
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn read_local_bounded(path: &Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    let meta =
        std::fs::metadata(path).map_err(|e| format!("无法读取本地文件 {}: {e}", path.display()))?;
    if meta.len() as usize > max_bytes {
        return Err(format!("文件超出上限 ({max_bytes} bytes)"));
    }
    std::fs::read(path).map_err(|e| format!("读取本地文件失败 {}: {e}", path.display()))
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn fetch_store_asset_bytes(
    url: &str,
    timeout_secs: u64,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if let Some(local) = local_path_from_url_or_path(url) {
        return read_local_bounded(&local, max_bytes);
    }
    let candidates = mirror_candidates(url);
    fetch_candidates_with_fallback(&candidates, timeout_secs, max_bytes, |bytes| {
        if bytes.is_empty() {
            return Err("响应内容为空".to_string());
        }
        Ok(())
    })
}

pub fn resolve_relative_url(base_url: &str, rel: &str) -> Option<String> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    if trimmed.starts_with("http://") || trimmed.starts_with('/') || trimmed.contains("..") {
        return None;
    }
    let clean = trimmed.trim_start_matches("./");
    if clean.is_empty() {
        return None;
    }
    let base = if base_url.ends_with('/') || base_url.ends_with('\\') || base_url.is_empty() {
        base_url.to_string()
    } else {
        format!("{base_url}/")
    };
    Some(format!("{base}{clean}"))
}

fn is_safe_relative_repo_path(rest: &str) -> bool {
    if rest.is_empty()
        || rest.contains('%')
        || rest.contains('\\')
        || rest.contains('?')
        || rest.contains('#')
        || rest.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return false;
    }
    for seg in rest.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return false;
        }
    }
    true
}

/// Extract the official repo relative path (under `main/`) if `url` belongs to any known official
/// `AimesSoft/misarin2_plugin` origin (including multi-tenant and legacy CN/JP mirror prefixes).
fn extract_official_main_rel_path(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if !trimmed.contains("://") {
        return None;
    }
    if let Some(rel) = mirror_spec().resolve_relative_path(trimmed) {
        if is_safe_relative_repo_path(&rel) {
            return Some(rel);
        }
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix(LEGACY_JP_MIRROR_ORIGIN) {
        if is_safe_relative_repo_path(rest) {
            return Some(rest.to_string());
        }
    }
    None
}

/// Resolve the effective trusted SHA-256 digest for a package or asset:
/// prefers the explicit listing `sha256`, falling back to the Ed25519-verified
/// bootstrap `TrustedFileHashes` table.
pub fn resolve_effective_sha256(
    explicit_sha256: &str,
    rel_path: &str,
    resolved_url: &str,
    trusted_files: &TrustedFileHashes,
) -> Option<String> {
    let explicit = explicit_sha256.trim().to_ascii_lowercase();
    if !explicit.is_empty() {
        return Some(explicit);
    }
    if let Some(hash) = trusted_files.lookup_sha256(rel_path) {
        return Some(hash.to_ascii_lowercase());
    }
    if let Some(rel) = extract_official_main_rel_path(resolved_url) {
        if let Some(hash) = trusted_files.lookup_sha256(&rel) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Strictly validate whether a URL is an official `AimesSoft/misarin2_plugin` URL
/// eligible to use the official mirror fallback chain.
pub fn is_mirror_eligible(url: &str) -> bool {
    if extract_official_main_rel_path(url).is_some() {
        return true;
    }
    let Some(rest) = url.strip_prefix(OFFICIAL_RAW_PREFIX) else {
        return false;
    };
    is_safe_relative_repo_path(rest)
}

/// Build the ordered candidate URL list for a given asset URL, honoring the sticky preferred origin.
/// Non-official URLs never use third-party mirrors.
pub fn mirror_candidates(url: &str) -> Vec<String> {
    if let Some(rel) = extract_official_main_rel_path(url) {
        #[cfg(target_family = "wasm")]
        let (origins, allow_http) = (
            default_web_origins(crate::web_plugin_bridge::same_origin_store_base().as_deref()),
            false,
        );
        #[cfg(not(target_family = "wasm"))]
        let (origins, allow_http) = (default_desktop_origins(), true);

        return mirror_spec().asset_candidates_for_origins(&origins, &rel, allow_http);
    }

    if !is_mirror_eligible(url) {
        return vec![url.to_string()];
    }

    // Official repo on a non-main branch: direct raw URL + ghfast fallback.
    vec![url.to_string(), format!("https://ghfast.top/{url}")]
}

/// Candidate URLs for `.msr`/brush package downloads.
/// When a package lacks a `sha256` digest, plaintext `http://` mirrors are skipped for safety.
pub fn mirror_candidates_for_package(url: &str, has_sha256: bool) -> Vec<String> {
    if let Some(rel) = extract_official_main_rel_path(url) {
        #[cfg(target_family = "wasm")]
        let (origins, allow_http) = (
            default_web_origins(crate::web_plugin_bridge::same_origin_store_base().as_deref()),
            false,
        );
        #[cfg(not(target_family = "wasm"))]
        let (origins, allow_http) = (default_desktop_origins(), has_sha256);

        let candidates = mirror_spec().asset_candidates_for_origins(&origins, &rel, allow_http);
        if !candidates.is_empty() {
            return candidates;
        }
    }

    let all = mirror_candidates(url);
    if has_sha256 {
        return all;
    }
    let https_only: Vec<String> = all
        .into_iter()
        .filter(|u| !u.starts_with("http://") || is_loopback_http(u))
        .collect();
    if https_only.is_empty() {
        vec![url.to_string()]
    } else {
        https_only
    }
}

fn is_loopback_http(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:")
        || url.starts_with("http://127.0.0.1/")
        || url.starts_with("http://localhost:")
        || url.starts_with("http://localhost/")
        || url.starts_with("http://[::1]:")
}

/// Decide whether a URL is allowed to use plaintext HTTP on a per-request basis.
/// Prevents arbitrary `http://` URLs or HTTPS->HTTP downgrade redirects.
#[cfg(not(target_family = "wasm"))]
pub(super) fn is_allowed_http_url(url: &str) -> bool {
    if is_loopback_http(url) {
        return true;
    }
    let prefixes = allowed_http_prefixes();
    mirror::is_allowed_http_url(url, &prefixes)
}

pub fn parse_semver(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.trim().trim_start_matches('v').split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn host_meets_min_version(host_ver: &str, min_ver: &str) -> bool {
    match (parse_semver(host_ver), parse_semver(min_ver)) {
        (Some(h), Some(m)) => h >= m,
        _ => true,
    }
}

pub fn is_newer_version(remote: &str, installed: &str) -> bool {
    match (parse_semver(remote), parse_semver(installed)) {
        (Some(r), Some(i)) => r > i,
        _ => remote.trim() != installed.trim(),
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    mirror::sha256_hex(bytes)
}

pub(super) fn infer_icon_rel_name(
    listing: Option<&StoreListing>,
    path: &str,
    mime: &str,
) -> String {
    if let Some(fname) = path
        .trim()
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty() && s.contains('.'))
    {
        return fname.to_string();
    }
    if let Some(icon) = listing
        .and_then(|l| l.icon.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return icon.to_string();
    }
    let mime = mime.trim().to_ascii_lowercase();
    if mime.contains("svg") {
        "icon.svg".to_string()
    } else if mime.contains("webp") {
        "icon.webp".to_string()
    } else if mime.contains("jpeg") || mime.contains("jpg") {
        "icon.jpg".to_string()
    } else {
        "icon.png".to_string()
    }
}

pub(super) fn decode_bootstrap_icons_map(
    listings: &[StoreListing],
    icons_map: &BTreeMap<String, BootstrapIconEntry>,
) -> Vec<StoreIconPayload> {
    let listing_map: HashMap<&str, &StoreListing> =
        listings.iter().map(|l| (l.id.as_str(), l)).collect();
    let decoded = mirror::decode_inline_icons(icons_map, MAX_ICON_BYTES);
    let mut icons = Vec::with_capacity(decoded.len());
    for (plugin_id, entry) in decoded {
        let rel_name = infer_icon_rel_name(
            listing_map.get(plugin_id.as_str()).copied(),
            &entry.path,
            &entry.mime,
        );
        icons.push(StoreIconPayload {
            plugin_id,
            rel_name,
            bytes: entry.bytes,
        });
    }
    icons
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn sanitize_cache_filename(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(64));
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch);
        } else {
            out.push('_');
        }
        if out.len() >= 64 {
            break;
        }
    }
    let trimmed = out.trim_matches('.');
    if trimmed.is_empty() {
        "item".to_string()
    } else {
        trimmed.to_string()
    }
}

// ---------------------------------------------------------------------------
// Native (desktop / mobile) HTTP client, disk cache, and bootstrap runner
// ---------------------------------------------------------------------------
