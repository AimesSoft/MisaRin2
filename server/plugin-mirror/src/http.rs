use crate::crypto::verify_github_webhook_signature;
use crate::snapshot::{SignedBlob, mime_for_path, sanitize_repo_rel_path};
use crate::sync::AppState;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::header::{self, HeaderName, HeaderValue};
use axum::http::{HeaderMap, Method, Response, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio_util::io::ReaderStream;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::Predicate;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

pub const HEADER_REVISION: HeaderName = HeaderName::from_static("x-misarin-revision");
pub const HEADER_SIGNATURE: HeaderName = HeaderName::from_static("x-misarin-signature");
const HEADER_GITHUB_SIG: &str = "x-hub-signature-256";

const CACHE_BOOTSTRAP_AND_INDEX: &str = "public, max-age=30, stale-while-revalidate=300";
const CACHE_MANIFEST: &str = "public, max-age=30";
const CACHE_STATIC_DEFAULT: &str = "public, max-age=3600";
const CACHE_STATIC_IMMUTABLE: &str = "public, max-age=31536000, immutable";

#[derive(Clone, Copy, Default)]
struct CompressibleContentPredicate;

impl Predicate for CompressibleContentPredicate {
    fn should_compress<B>(&self, response: &Response<B>) -> bool
    where
        B: axum::body::HttpBody,
    {
        if response.headers().contains_key(header::CONTENT_ENCODING) {
            return false;
        }
        let Some(ct) = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
        else {
            return false;
        };
        let ct_lower = ct.to_ascii_lowercase();
        ct_lower.starts_with("application/json")
            || ct_lower.starts_with("text/")
            || ct_lower.starts_with("image/svg+xml")
            || ct_lower.starts_with("application/javascript")
    }
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::HEAD, Method::POST, Method::OPTIONS])
        .allow_headers([
            header::IF_NONE_MATCH,
            header::CONTENT_TYPE,
            HeaderName::from_static(HEADER_GITHUB_SIG),
        ])
        .expose_headers([header::ETAG, HEADER_REVISION, HEADER_SIGNATURE]);

    let compression = CompressionLayer::new()
        .gzip(true)
        .compress_when(CompressibleContentPredicate);

    let webhook_route = post(handle_github_webhook).layer(DefaultBodyLimit::max(1024 * 1024));

    Router::new()
        .route("/v1/status", get(handle_status))
        .route("/v1/bootstrap.json", get(handle_bootstrap))
        .route("/v1/manifest.json", get(handle_manifest))
        .route("/plugins.json", get(handle_plugins_index))
        .route("/v1/webhook/github", webhook_route)
        .route("/{*path}", get(handle_static_file))
        .with_state(state)
        .layer(compression)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
}

#[derive(Serialize)]
struct StatusResponse {
    status: &'static str,
    node: String,
    mode: &'static str,
    revision: Option<String>,
    synced_at: Option<String>,
    plugin_count: usize,
    file_count: usize,
    inline_icon_count: usize,
    signed: bool,
    pubkey: Option<String>,
    last_sync_attempt_at: Option<String>,
    last_sync_error: Option<String>,
    consecutive_failures: u32,
    sync_source: Option<String>,
}

async fn handle_status(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let snap = state.current_snapshot();
    let rt = state.runtime_status();

    let body = match snap {
        Some(s) => StatusResponse {
            status: "ok",
            node: state.config.node.clone(),
            mode: state.config.mode.as_str(),
            revision: Some(s.revision.clone()),
            synced_at: Some(s.synced_at.clone()),
            plugin_count: s.plugin_count,
            file_count: s.manifest.files.len(),
            inline_icon_count: s.inline_icon_count,
            signed: state.signer.is_some(),
            pubkey: state.signer.as_ref().map(|k| k.pubkey_hex().to_string()),
            last_sync_attempt_at: rt.last_sync_attempt_at,
            last_sync_error: rt.last_sync_error,
            consecutive_failures: rt.consecutive_failures,
            sync_source: Some(s.source.clone()),
        },
        None => StatusResponse {
            status: "initializing",
            node: state.config.node.clone(),
            mode: state.config.mode.as_str(),
            revision: None,
            synced_at: None,
            plugin_count: 0,
            file_count: 0,
            inline_icon_count: 0,
            signed: state.signer.is_some(),
            pubkey: state.signer.as_ref().map(|k| k.pubkey_hex().to_string()),
            last_sync_attempt_at: rt.last_sync_attempt_at,
            last_sync_error: rt.last_sync_error,
            consecutive_failures: rt.consecutive_failures,
            sync_source: None,
        },
    };

    let mut resp = (StatusCode::OK, Json(body)).into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    resp
}

async fn handle_bootstrap(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response<Body> {
    let Some(snap) = state.current_snapshot() else {
        return service_unavailable_response();
    };
    serve_signed_json(
        &snap.bootstrap_json,
        &snap.revision,
        CACHE_BOOTSTRAP_AND_INDEX,
        &headers,
    )
}

async fn handle_manifest(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response<Body> {
    let Some(snap) = state.current_snapshot() else {
        return service_unavailable_response();
    };
    serve_signed_json(
        &snap.manifest_json,
        &snap.revision,
        CACHE_MANIFEST,
        &headers,
    )
}

async fn handle_plugins_index(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response<Body> {
    let Some(snap) = state.current_snapshot() else {
        return service_unavailable_response();
    };
    serve_signed_json(
        &snap.plugins_json,
        &snap.revision,
        CACHE_BOOTSTRAP_AND_INDEX,
        &headers,
    )
}

fn serve_signed_json(
    blob: &SignedBlob,
    revision: &str,
    cache_control: &'static str,
    req_headers: &HeaderMap,
) -> Response<Body> {
    let is_not_modified = if_none_match_hit(req_headers, &blob.etag);

    let mut builder = Response::builder()
        .status(if is_not_modified {
            StatusCode::NOT_MODIFIED
        } else {
            StatusCode::OK
        })
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(header::ETAG, &blob.etag)
        .header(header::CACHE_CONTROL, cache_control)
        .header(HEADER_REVISION, revision);

    if let Some(sig) = &blob.signature {
        builder = builder.header(HEADER_SIGNATURE, sig);
    }

    let body = if is_not_modified {
        Body::empty()
    } else {
        Body::from(blob.body.clone())
    };

    builder
        .body(body)
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

#[derive(Deserialize)]
struct StaticQuery {
    rev: Option<String>,
}

async fn handle_static_file(
    State(state): State<Arc<AppState>>,
    Path(raw_path): Path<String>,
    Query(query): Query<StaticQuery>,
    headers: HeaderMap,
) -> Response<Body> {
    // Explicit traversal / forbidden-character / hidden-file check before snapshot lookup
    if is_malicious_path(&raw_path) {
        return (StatusCode::BAD_REQUEST, "invalid path").into_response();
    }

    let clean_path = match sanitize_repo_rel_path(&raw_path) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "not found").into_response(),
    };

    let Some(snap) = state.current_snapshot() else {
        return service_unavailable_response();
    };

    let Some(entry) = snap.manifest.files.get(&clean_path) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };

    let etag = format!("\"{}\"", entry.sha256);
    let cache_control = match query.rev.as_deref().map(str::trim) {
        Some(r) if !r.is_empty() => CACHE_STATIC_IMMUTABLE,
        _ => CACHE_STATIC_DEFAULT,
    };

    if if_none_match_hit(&headers, &etag) {
        return Response::builder()
            .status(StatusCode::NOT_MODIFIED)
            .header(header::ETAG, &etag)
            .header(header::CACHE_CONTROL, cache_control)
            .header(HEADER_REVISION, &snap.revision)
            .body(Body::empty())
            .unwrap_or_else(|_| Response::new(Body::empty()));
    }

    let file_path = snap.release_dir.join(&clean_path);
    let file = match tokio::fs::File::open(&file_path).await {
        Ok(f) => f,
        Err(err) => {
            tracing::error!(path = %file_path.display(), error = %err, "failed to open snapshot file");
            return (StatusCode::NOT_FOUND, "not found").into_response();
        }
    };

    let stream = ReaderStream::with_capacity(file, 64 * 1024);
    let content_type = mime_for_path(&clean_path);

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CONTENT_LENGTH, entry.size.to_string())
        .header(header::ETAG, &etag)
        .header(header::CACHE_CONTROL, cache_control)
        .header(HEADER_REVISION, &snap.revision)
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

async fn handle_github_webhook(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    if let Some(secret) = state
        .config
        .webhook_secret
        .as_deref()
        .filter(|s| !s.is_empty())
    {
        let Some(sig_val) = headers.get(HEADER_GITHUB_SIG).and_then(|v| v.to_str().ok()) else {
            return (
                StatusCode::UNAUTHORIZED,
                Json(
                    serde_json::json!({ "accepted": false, "error": "missing X-Hub-Signature-256" }),
                ),
            );
        };
        if !verify_github_webhook_signature(secret, &body, sig_val) {
            return (
                StatusCode::UNAUTHORIZED,
                Json(
                    serde_json::json!({ "accepted": false, "error": "invalid webhook signature" }),
                ),
            );
        }
    }

    state.trigger_sync_soon();
    (
        StatusCode::ACCEPTED,
        Json(serde_json::json!({ "accepted": true })),
    )
}

fn service_unavailable_response() -> Response<Body> {
    let mut resp = (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({ "error": "mirror snapshot not ready yet" })),
    )
        .into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    resp
}

fn is_malicious_path(raw: &str) -> bool {
    if raw.is_empty() || raw.starts_with('/') || raw.contains('\\') || raw.contains('\0') {
        return true;
    }
    for seg in raw.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.starts_with('.') {
            return true;
        }
    }
    false
}

/// RFC 9110 weak comparison for `If-None-Match`.
pub fn if_none_match_hit(headers: &HeaderMap, current_etag: &str) -> bool {
    let current_norm = strip_weak_prefix(current_etag.trim());
    for value in headers.get_all(header::IF_NONE_MATCH) {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        for item in raw.split(',') {
            let candidate = item.trim();
            if candidate == "*" {
                return true;
            }
            if strip_weak_prefix(candidate) == current_norm {
                return true;
            }
        }
    }
    false
}

fn strip_weak_prefix(tag: &str) -> &str {
    tag.strip_prefix("W/")
        .or_else(|| tag.strip_prefix("w/"))
        .unwrap_or(tag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn if_none_match_variants() {
        let mut h = HeaderMap::new();
        h.insert(
            header::IF_NONE_MATCH,
            HeaderValue::from_static("\"abc123\""),
        );
        assert!(if_none_match_hit(&h, "\"abc123\""));
        assert!(!if_none_match_hit(&h, "\"def456\""));

        let mut h_weak = HeaderMap::new();
        h_weak.insert(
            header::IF_NONE_MATCH,
            HeaderValue::from_static("\"other\", W/\"abc123\""),
        );
        assert!(if_none_match_hit(&h_weak, "\"abc123\""));

        let mut h_star = HeaderMap::new();
        h_star.insert(header::IF_NONE_MATCH, HeaderValue::from_static("*"));
        assert!(if_none_match_hit(&h_star, "\"anything\""));
    }

    #[test]
    fn malicious_path_detection() {
        assert!(is_malicious_path("../secret"));
        assert!(is_malicious_path("plugins/../secret"));
        assert!(is_malicious_path("/etc/passwd"));
        assert!(is_malicious_path("plugins\\secret"));
        assert!(is_malicious_path(".git/config"));
        assert!(is_malicious_path("plugins/.env"));
        assert!(!is_malicious_path("plugins/demo/icon.svg"));
    }
}
