//! Web (WASM) async bootstrap / fallback chain with Ed25519 + 304 + localStorage cache.

use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::Sender;

use aimes_plugin_mirror_client::{self as mirror, StoreOrigin, TrustedFileHashes};
use base64::Engine as _;

use crate::native_bridge;

use super::models::{StoreBootstrapPayload, StoreIndex, StoreIndexCache};
use super::origins::{
    base_url_from_index, decode_bootstrap_icons_map, mirror_candidates, normalize_origin,
    record_preferred_origin, resolve_relative_url, verify_index_response_security,
};
use super::{
    DEFAULT_STORE_INDEX_URL, MAX_BOOTSTRAP_BYTES, MAX_ICON_BYTES, MAX_INDEX_BYTES, MISARIN_APP_ID,
    StoreIconPayload, StoreJobEvent,
};

#[cfg(target_family = "wasm")]
#[allow(clippy::too_many_arguments)]
pub(super) fn wasm_save_store_cache(
    cache_key: &str,
    etag: Option<String>,
    revision: Option<String>,
    origin: &str,
    base_url: &str,
    index: &StoreIndex,
    icons: &[StoreIconPayload],
    files: &TrustedFileHashes,
) {
    let mut icon_names = BTreeMap::new();
    let mut inline_icons_b64 = BTreeMap::new();
    for icon in icons {
        icon_names.insert(icon.plugin_id.clone(), icon.rel_name.clone());
        // Keep localStorage payload compact: only inline icons <= 64 KiB each.
        if icon.bytes.len() <= 64 * 1024 {
            inline_icons_b64.insert(
                icon.plugin_id.clone(),
                base64::engine::general_purpose::STANDARD.encode(&icon.bytes),
            );
        }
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
        inline_icons_b64,
        files: files.clone(),
    };
    if let Ok(json) = serde_json::to_string(&cache) {
        crate::web_plugin_bridge::store_cache_set(&json);
    }
}

#[cfg(target_family = "wasm")]
#[allow(clippy::too_many_arguments)]
pub(super) fn wasm_fetch_origins_chain(
    idx: usize,
    origins: Vec<StoreOrigin>,
    if_none_match: Option<String>,
    has_cached_listings: bool,
    cache_key: String,
    pubkey_hex: String,
    silent: bool,
    mut errors: Vec<String>,
    tx: Sender<StoreJobEvent>,
    wake: Option<bern::wake::Waker>,
) {
    if idx >= origins.len() {
        let summary = format!(
            "所有下载节点均失败（共尝试 {} 个）: {}",
            origins.len(),
            errors
                .last()
                .cloned()
                .unwrap_or_else(|| "网络不可用".to_string())
        );
        let _ = tx.send(StoreJobEvent::IndexFailed {
            error: summary,
            silent,
        });
        if let Some(w) = wake {
            w.wake();
        }
        native_bridge::wake_ui();
        return;
    }

    let origin = origins[idx].clone();
    let use_bootstrap = origin.supports_bootstrap;
    let url = if use_bootstrap {
        format!("{}v1/bootstrap.json", origin.base_url)
    } else {
        format!("{}plugins.json", origin.base_url)
    };
    let max_bytes = if use_bootstrap {
        MAX_BOOTSTRAP_BYTES
    } else {
        MAX_INDEX_BYTES
    };
    let timeout_ms = if use_bootstrap { 8_000 } else { 10_000 };

    let url_clone = url.clone();
    let if_none_match_clone = if_none_match.clone();
    crate::web_plugin_bridge::fetch_one_with_meta(
        &url,
        if_none_match.as_deref(),
        max_bytes,
        timeout_ms,
        move |res| match res {
            Ok(resp) if resp.status == 304 && has_cached_listings => {
                record_preferred_origin(&origin.base_url);
                let _ = tx.send(StoreJobEvent::IndexNotModified {
                    base_url: origin.base_url,
                });
                if let Some(w) = wake {
                    w.wake();
                }
                native_bridge::wake_ui();
            }
            Ok(resp) => {
                let raw = resp.bytes.unwrap_or_default();
                if let Err(sec_err) = verify_index_response_security(
                    &url_clone,
                    &raw,
                    resp.signature.as_deref(),
                    &pubkey_hex,
                ) {
                    errors.push(format!("{url_clone}: {sec_err}"));
                    wasm_fetch_origins_chain(
                        idx + 1,
                        origins,
                        if_none_match_clone,
                        has_cached_listings,
                        cache_key,
                        pubkey_hex,
                        silent,
                        errors,
                        tx,
                        wake,
                    );
                    return;
                }

                let parsed: Result<
                    (
                        StoreIndex,
                        Vec<StoreIconPayload>,
                        TrustedFileHashes,
                        Option<String>,
                    ),
                    String,
                > = if use_bootstrap {
                    serde_json::from_slice::<StoreBootstrapPayload>(&raw)
                        .map_err(|e| format!("解析 bootstrap JSON 失败: {e}"))
                        .and_then(|p| {
                            if let Some(ref payload_app) = p.app {
                                let trimmed = payload_app.trim();
                                if !trimmed.is_empty() && trimmed != MISARIN_APP_ID {
                                    return Err(format!(
                                        "bootstrap app 字段不匹配: 期望 '{MISARIN_APP_ID}'，实际 '{trimmed}'"
                                    ));
                                }
                            }
                            let icons = decode_bootstrap_icons_map(&p.index.plugins, &p.icons);
                            let trusted_files = TrustedFileHashes::from_map(p.files);
                            let rev = resp.revision.clone().or_else(|| {
                                let r = p.revision.trim();
                                (!r.is_empty()).then(|| r.to_string())
                            });
                            Ok((p.index, icons, trusted_files, rev))
                        })
                } else {
                    let parsed_val: Result<serde_json::Value, _> = serde_json::from_slice(&raw);
                    if !matches!(
                        parsed_val,
                        Ok(ref v) if v.get("plugins").is_some_and(|p| p.is_array())
                    ) {
                        Err("插件商店索引格式无效".to_string())
                    } else {
                        serde_json::from_slice::<StoreIndex>(&raw)
                            .map(|idx| {
                                (
                                    idx,
                                    Vec::new(),
                                    TrustedFileHashes::new(),
                                    resp.revision.clone(),
                                )
                            })
                            .map_err(|e| format!("解析插件商店索引失败: {e}"))
                    }
                };

                match parsed {
                    Ok((index, icons, trusted_files, revision)) => {
                        record_preferred_origin(&origin.base_url);
                        wasm_save_store_cache(
                            &cache_key,
                            resp.etag.clone(),
                            revision.clone(),
                            &origin.base_url,
                            &origin.base_url,
                            &index,
                            &icons,
                            &trusted_files,
                        );

                        let have_ids: std::collections::HashSet<&str> =
                            icons.iter().map(|i| i.plugin_id.as_str()).collect();
                        let official_base = base_url_from_index(DEFAULT_STORE_INDEX_URL);
                        let mut icon_jobs: Vec<(String, String, Vec<String>)> = Vec::new();
                        let mut icon_expected_sha: HashMap<String, String> = HashMap::new();
                        for item in &index.plugins {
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
                            if let Some(sha) = trusted_files.lookup_sha256(&rel) {
                                icon_expected_sha.insert(item.id.clone(), sha.to_ascii_lowercase());
                            }
                            let mut urls = Vec::new();
                            if let Some(primary) = resolve_relative_url(&origin.base_url, &rel) {
                                for u in mirror_candidates(&primary) {
                                    if !u.starts_with("http://") && !urls.contains(&u) {
                                        urls.push(u);
                                    }
                                }
                            }
                            if let Some(official) = resolve_relative_url(&official_base, &rel) {
                                for u in mirror_candidates(&official) {
                                    if !u.starts_with("http://") && !urls.contains(&u) {
                                        urls.push(u);
                                    }
                                }
                            }
                            if !urls.is_empty() {
                                icon_jobs.push((item.id.clone(), icon_rel.clone(), urls));
                            }
                        }

                        let icons_pending = !icon_jobs.is_empty();
                        // Emit catalog immediately without blocking on missing icons!
                        let _ = tx.send(StoreJobEvent::IndexLoaded {
                            listings: index.plugins,
                            base_url: origin.base_url,
                            icons,
                            trusted_files,
                            etag: resp.etag,
                            revision,
                            icons_pending,
                        });
                        if let Some(ref w) = wake {
                            w.wake();
                        }
                        native_bridge::wake_ui();

                        if icons_pending {
                            crate::web_plugin_bridge::fetch_icons(
                                &icon_jobs,
                                MAX_ICON_BYTES,
                                8_000,
                                move |fetched| {
                                    let extra: Vec<StoreIconPayload> = fetched
                                        .into_iter()
                                        .filter(|(plugin_id, _, bytes)| {
                                            if bytes.is_empty() || mirror::looks_like_html(bytes) {
                                                return false;
                                            }
                                            if let Some(expected) = icon_expected_sha.get(plugin_id)
                                            {
                                                mirror::verify_sha256(bytes, expected).is_ok()
                                            } else {
                                                true
                                            }
                                        })
                                        .map(|(plugin_id, rel_name, bytes)| StoreIconPayload {
                                            plugin_id,
                                            rel_name,
                                            bytes,
                                        })
                                        .collect();
                                    if !extra.is_empty() {
                                        let _ =
                                            tx.send(StoreJobEvent::IconsLoaded { icons: extra });
                                        if let Some(w) = wake {
                                            w.wake();
                                        }
                                        native_bridge::wake_ui();
                                    }
                                },
                            );
                        }
                    }
                    Err(err) => {
                        errors.push(format!("{url_clone}: {err}"));
                        wasm_fetch_origins_chain(
                            idx + 1,
                            origins,
                            if_none_match_clone,
                            has_cached_listings,
                            cache_key,
                            pubkey_hex,
                            silent,
                            errors,
                            tx,
                            wake,
                        );
                    }
                }
            }
            Err(err) => {
                errors.push(format!("{url_clone}: {err}"));
                wasm_fetch_origins_chain(
                    idx + 1,
                    origins,
                    if_none_match_clone,
                    has_cached_listings,
                    cache_key,
                    pubkey_hex,
                    silent,
                    errors,
                    tx,
                    wake,
                );
            }
        },
    );
}
