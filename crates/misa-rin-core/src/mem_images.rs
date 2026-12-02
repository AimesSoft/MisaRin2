//! In-memory PNG image service registered via `bern::files::serve("misarin-mem", ...)`.
//!
//! Each logical slot (e.g. `layer/<doc>/<layer>`, `navigator/<doc>`, `bedrock/preview`,
//! `cube3d/preview`, `ref/<id>`) gets a versioned URL `misarin-mem:/<slot>/v<seq>.png` so
//! native Bern `Image(source: ...)` controls refresh immediately while old versions for the
//! same slot are evicted to keep memory bounded.

use std::collections::HashMap;
use std::io::{self, Cursor, Read};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};

use bern::media::MediaSource;
use misa_rin_formats::export::{encode_png_rgba, resize_rgba, ResampleFilter};

const SCHEME: &str = "misarin-mem";

struct MemImageRegistry {
    by_url: HashMap<String, Vec<u8>>,
    slot_latest_url: HashMap<String, String>,
}

static REGISTRY: OnceLock<RwLock<MemImageRegistry>> = OnceLock::new();
static REGISTERED: OnceLock<()> = OnceLock::new();
static NEXT_SEQ: AtomicU64 = AtomicU64::new(1);

fn registry() -> &'static RwLock<MemImageRegistry> {
    REGISTRY.get_or_init(|| {
        RwLock::new(MemImageRegistry {
            by_url: HashMap::new(),
            slot_latest_url: HashMap::new(),
        })
    })
}

/// Register the `misarin-mem:` in-memory image opener with Bern (idempotent).
pub fn ensure_registered() {
    REGISTERED.get_or_init(|| {
        let _ = registry();
        bern::files::serve(SCHEME, |url| {
            let guard = registry()
                .read()
                .unwrap_or_else(|poison| poison.into_inner());
            let Some(bytes) = guard.by_url.get(url) else {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("in-memory image not found: {url}"),
                ));
            };
            Ok(Box::new(Cursor::new(bytes.clone())) as Box<dyn Read + Send>)
        });
    });
}

/// Store pre-encoded PNG bytes under a logical `slot` and return a versioned `MediaSource`.
pub fn put_png(slot: &str, png_bytes: Vec<u8>) -> MediaSource {
    ensure_registered();
    let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
    let clean_slot = slot.trim_matches('/');
    let url = format!("{SCHEME}:/{clean_slot}/v{seq}.png");

    let mut guard = registry()
        .write()
        .unwrap_or_else(|poison| poison.into_inner());
    if let Some(prev) = guard.slot_latest_url.insert(clean_slot.to_string(), url.clone()) {
        guard.by_url.remove(&prev);
    }
    guard.by_url.insert(url.clone(), png_bytes);
    MediaSource::new(url)
}

/// Encode RGBA8 pixels to PNG and store them under `slot`.
pub fn put_rgba(slot: &str, rgba: &[u8], width: u32, height: u32) -> MediaSource {
    ensure_registered();
    if width == 0 || height == 0 || rgba.len() != (width as usize) * (height as usize) * 4 {
        return blank_placeholder();
    }
    match encode_png_rgba(rgba, width, height) {
        Ok(png) => put_png(slot, png),
        Err(_) => blank_placeholder(),
    }
}

/// Downscale RGBA8 pixels to fit within `max_side` (keeping aspect ratio) and publish as PNG.
pub fn put_thumbnail(
    slot: &str,
    rgba: &[u8],
    width: u32,
    height: u32,
    max_side: u32,
) -> MediaSource {
    ensure_registered();
    if width == 0 || height == 0 || rgba.len() != (width as usize) * (height as usize) * 4 {
        return blank_placeholder();
    }
    let max_side = max_side.max(1);
    let longest = width.max(height);
    if longest <= max_side {
        return put_rgba(slot, rgba, width, height);
    }
    let scale = max_side as f64 / longest as f64;
    let dst_w = ((width as f64 * scale).round() as u32).max(1);
    let dst_h = ((height as f64 * scale).round() as u32).max(1);
    match resize_rgba(rgba, width, height, dst_w, dst_h, ResampleFilter::Bilinear) {
        Ok(resized) => put_rgba(slot, &resized, dst_w, dst_h),
        Err(_) => put_rgba(slot, rgba, width, height),
    }
}

/// Remove a logical slot from memory when a layer/card/tab is deleted.
pub fn remove_slot(slot: &str) {
    let clean_slot = slot.trim_matches('/');
    let mut guard = registry()
        .write()
        .unwrap_or_else(|poison| poison.into_inner());
    if let Some(prev) = guard.slot_latest_url.remove(clean_slot) {
        guard.by_url.remove(&prev);
    }
}

/// Return a cached 1×1 transparent PNG `MediaSource` for empty/initial slots.
pub fn blank_placeholder() -> MediaSource {
    static BLANK_URL: OnceLock<String> = OnceLock::new();
    ensure_registered();
    let url = BLANK_URL.get_or_init(|| {
        let rgba = [0u8, 0, 0, 0];
        let png = encode_png_rgba(&rgba, 1, 1).unwrap_or_default();
        put_png("builtin/blank", png).url
    });
    MediaSource::new(url.clone())
}

/// Return `true` when `source` is empty or points to the built-in blank placeholder.
pub fn is_blank_placeholder(source: &MediaSource) -> bool {
    source.url.is_empty() || source.url.starts_with("misarin-mem:/builtin/blank/")
}
