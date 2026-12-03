//! In-memory PNG image service registered via `bern::files::serve("misarin-mem", ...)`.
//!
//! Each logical slot (e.g. `layer/<doc>/<layer>`, `navigator/<doc>`, `bedrock/preview`,
//! `cube3d/preview`, `ref/<id>`) gets a versioned URL `misarin-mem:/<slot>/v<seq>.png` so
//! native Bern `Image(source: ...)` controls refresh immediately while old versions for the
//! same slot are evicted to keep memory bounded.
//!
//! On `target_family = "wasm"`, PNG bytes are encoded inline as `data:image/png;base64,...`
//! URIs so browser `<img>` elements can render thumbnails and 3D previews directly.

#[cfg(not(target_family = "wasm"))]
use std::collections::HashMap;
#[cfg(not(target_family = "wasm"))]
use std::io::{self, Cursor, Read};
#[cfg(not(target_family = "wasm"))]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
#[cfg(not(target_family = "wasm"))]
use std::sync::RwLock;

use bern::media::MediaSource;
use misa_rin_formats::export::{encode_png_rgba, resize_rgba, ResampleFilter};

#[cfg(not(target_family = "wasm"))]
const SCHEME: &str = "misarin-mem";

#[cfg(not(target_family = "wasm"))]
struct MemImageRegistry {
    by_url: HashMap<String, Vec<u8>>,
    slot_latest_url: HashMap<String, String>,
}

#[cfg(not(target_family = "wasm"))]
static REGISTRY: OnceLock<RwLock<MemImageRegistry>> = OnceLock::new();
#[cfg(not(target_family = "wasm"))]
static REGISTERED: OnceLock<()> = OnceLock::new();
#[cfg(not(target_family = "wasm"))]
static NEXT_SEQ: AtomicU64 = AtomicU64::new(1);

#[cfg(not(target_family = "wasm"))]
fn registry() -> &'static RwLock<MemImageRegistry> {
    REGISTRY.get_or_init(|| {
        RwLock::new(MemImageRegistry {
            by_url: HashMap::new(),
            slot_latest_url: HashMap::new(),
        })
    })
}

#[cfg(target_family = "wasm")]
fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut chunks = input.chunks_exact(3);
    for chunk in &mut chunks {
        let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(n & 0x3f) as usize] as char);
    }
    let rem = chunks.remainder();
    match rem.len() {
        1 => {
            let n = (rem[0] as u32) << 16;
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push('=');
            out.push('=');
        }
        2 => {
            let n = ((rem[0] as u32) << 16) | ((rem[1] as u32) << 8);
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

/// Register the `misarin-mem:` in-memory image opener with Bern (idempotent).
pub fn ensure_registered() {
    #[cfg(not(target_family = "wasm"))]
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
    #[cfg(target_family = "wasm")]
    {
        let _ = slot;
        let b64 = encode_base64(&png_bytes);
        MediaSource::new(format!("data:image/png;base64,{b64}"))
    }
    #[cfg(not(target_family = "wasm"))]
    {
        ensure_registered();
        let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
        let clean_slot = slot.trim_matches('/');
        let url = format!("{SCHEME}:/{clean_slot}/v{seq}.png");

        let mut guard = registry()
            .write()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(prev) = guard
            .slot_latest_url
            .insert(clean_slot.to_string(), url.clone())
        {
            guard.by_url.remove(&prev);
        }
        guard.by_url.insert(url.clone(), png_bytes);
        MediaSource::new(url)
    }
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
    #[cfg(target_family = "wasm")]
    {
        let _ = slot;
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let clean_slot = slot.trim_matches('/');
        let mut guard = registry()
            .write()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(prev) = guard.slot_latest_url.remove(clean_slot) {
            guard.by_url.remove(&prev);
        }
    }
}

fn blank_placeholder_url() -> &'static str {
    static BLANK_URL: OnceLock<String> = OnceLock::new();
    ensure_registered();
    BLANK_URL
        .get_or_init(|| {
            let rgba = [0u8, 0, 0, 0];
            let png = encode_png_rgba(&rgba, 1, 1).unwrap_or_default();
            put_png("builtin/blank", png).url
        })
        .as_str()
}

/// Return a cached 1×1 transparent PNG `MediaSource` for empty/initial slots.
pub fn blank_placeholder() -> MediaSource {
    MediaSource::new(blank_placeholder_url().to_string())
}

/// Return `true` when `source` is empty or points to the built-in blank placeholder.
pub fn is_blank_placeholder(source: &MediaSource) -> bool {
    if source.url.is_empty() {
        return true;
    }
    #[cfg(not(target_family = "wasm"))]
    {
        source.url.starts_with("misarin-mem:/builtin/blank/")
    }
    #[cfg(target_family = "wasm")]
    {
        source.url == blank_placeholder_url()
    }
}
