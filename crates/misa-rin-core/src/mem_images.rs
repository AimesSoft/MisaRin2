//! In-memory PNG image service registered via `bern::files::serve("misarin-mem", ...)`.
//!
//! Each logical slot (e.g. `layer/<doc>/<layer>`, `navigator/<doc>`, `bedrock/preview`,
//! `cube3d/preview`, `ref/<id>`) gets a versioned URL `misarin-mem:/<slot>/v<seq>.png` so
//! native Bern `Image(source: ...)` controls refresh immediately while old versions for the
//! same slot are evicted to keep memory bounded.
//!
//! On `target_family = "wasm"`, PNG bytes are encoded inline as `data:image/png;base64,...`
//! URIs so browser `<img>` elements can render thumbnails and 3D previews directly.

use std::collections::HashMap;
#[cfg(not(target_family = "wasm"))]
use std::collections::VecDeque;
#[cfg(not(target_family = "wasm"))]
use std::io::{self, Cursor, Read};
#[cfg(not(target_family = "wasm"))]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use bern::media::MediaSource;
use misa_rin_formats::export::{
    ResampleFilter, encode_png_rgba, encode_png_rgba_fast, resize_rgba,
};

#[cfg(not(target_family = "wasm"))]
const SCHEME: &str = "misarin-mem";
#[cfg(not(target_family = "wasm"))]
const MAX_RECENT_URLS_PER_SLOT: usize = 3;
#[cfg(not(target_family = "wasm"))]
const MAX_STREAM_URLS_PER_SLOT: usize = 8;

#[cfg(not(target_family = "wasm"))]
pub struct RawImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
}

#[cfg(not(target_family = "wasm"))]
type RenderPreview = Box<dyn FnOnce() -> Option<(RawImage, Vec<u8>)> + Send + Sync>;
#[cfg(not(target_family = "wasm"))]
type DeferredPreview = Arc<std::sync::LazyLock<Option<(RawImage, Vec<u8>)>, RenderPreview>>;

#[cfg(not(target_family = "wasm"))]
struct MemImageRegistry {
    by_url: HashMap<String, Vec<u8>>,
    by_url_rgba: HashMap<String, RawImage>,
    previews: HashMap<String, DeferredPreview>,
    slot_recent_urls: HashMap<String, VecDeque<String>>,
    group_urls: HashMap<String, Vec<String>>,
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
            by_url_rgba: HashMap::new(),
            previews: HashMap::new(),
            slot_recent_urls: HashMap::new(),
            group_urls: HashMap::new(),
        })
    })
}

/// Read the cached pure straight RGBA8 pixel buffer for `url` without PNG re-decoding.
/// Returns `None` on WASM or if `url` has no raw RGBA entry (or was evicted).
pub fn read_raw_rgba(url: &str) -> Option<(u32, u32, Arc<Vec<u8>>)> {
    #[cfg(target_family = "wasm")]
    {
        let _ = url;
        None
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let guard = registry()
            .read()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(raw) = guard.by_url_rgba.get(url) {
            return Some((raw.width, raw.height, Arc::clone(&raw.rgba)));
        }
        let preview = guard.previews.get(url)?.clone();
        drop(guard);
        let (raw, _) = preview.as_ref().as_ref()?;
        Some((raw.width, raw.height, Arc::clone(&raw.rgba)))
    }
}

/// Return whether `url` is still resident in the in-memory image registry.
pub fn has_url(url: &str) -> bool {
    #[cfg(target_family = "wasm")]
    {
        !url.is_empty()
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let guard = registry()
            .read()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.by_url.contains_key(url) || guard.previews.contains_key(url)
    }
}

#[cfg(target_family = "wasm")]
fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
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
            if let Some(bytes) = guard.by_url.get(url) {
                return Ok(Box::new(Cursor::new(bytes.clone())) as Box<dyn Read + Send>);
            }
            let Some(preview) = guard.previews.get(url).cloned() else {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("in-memory image not found: {url}"),
                ));
            };
            // Decoding and rendering must never hold the registry lock. The
            // cloned handle also keeps in-flight reads valid across eviction.
            drop(guard);
            let (_, bytes) = preview.as_ref().as_ref().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "could not render brush preview")
            })?;
            Ok(Box::new(Cursor::new(bytes.clone())) as Box<dyn Read + Send>)
        });
    });
}

#[cfg(not(target_family = "wasm"))]
fn put_png_with_raw(slot: &str, png_bytes: Vec<u8>, raw: Option<RawImage>) -> MediaSource {
    store_image(slot, |reg, url| {
        reg.by_url.insert(url.to_owned(), png_bytes);
        if let Some(raw_img) = raw {
            reg.by_url_rgba.insert(url.to_owned(), raw_img);
        }
    })
}

/// Register a versioned brush thumbnail. Only controls that actually read its
/// URL pay for rasterization, shared by PNG and native raw-pixel readers.
pub(crate) fn put_preview(
    slot: &str,
    width: u32,
    height: u32,
    render: impl FnOnce() -> Vec<u8> + Send + Sync + 'static,
) -> MediaSource {
    #[cfg(target_family = "wasm")]
    {
        put_rgba(slot, &render(), width, height)
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let create: RenderPreview = Box::new(move || {
            let rgba = render();
            if rgba.len() != width as usize * height as usize * 4 {
                return None;
            }
            let png = encode_png_rgba(&rgba, width, height).ok()?;
            Some((
                RawImage {
                    width,
                    height,
                    rgba: Arc::new(rgba),
                },
                png,
            ))
        });
        store_image(slot, |reg, url| {
            reg.previews
                .insert(url.to_owned(), Arc::new(std::sync::LazyLock::new(create)));
        })
    }
}

#[cfg(not(target_family = "wasm"))]
fn store_image(slot: &str, insert: impl FnOnce(&mut MemImageRegistry, &str)) -> MediaSource {
    store_image_with_limit(slot, MAX_RECENT_URLS_PER_SLOT, insert)
}

#[cfg(not(target_family = "wasm"))]
fn store_image_with_limit(
    slot: &str,
    max_recent: usize,
    insert: impl FnOnce(&mut MemImageRegistry, &str),
) -> MediaSource {
    ensure_registered();
    let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
    let clean_slot = slot.trim_matches('/');
    let url = format!("{SCHEME}:/{clean_slot}/v{seq}.png");

    let mut guard = registry()
        .write()
        .unwrap_or_else(|poison| poison.into_inner());
    let reg = &mut *guard;
    insert(reg, &url);
    let queue = reg
        .slot_recent_urls
        .entry(clean_slot.to_string())
        .or_default();
    queue.push_back(url.clone());
    while queue.len() > max_recent {
        if let Some(old_url) = queue.pop_front() {
            reg.by_url.remove(&old_url);
            reg.by_url_rgba.remove(&old_url);
            reg.previews.remove(&old_url);
        }
    }
    MediaSource::new(url)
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
        put_png_with_raw(slot, png_bytes, None)
    }
}

/// Store pre-encoded PNG bytes under a named retention `group` (e.g. `"plugin_detail"`),
/// bypassing per-slot 3-version LRU eviction so multi-frame GIF previews stay resident until
/// [`clear_group`] is called.
pub fn put_group_png(group: &str, slot: &str, png_bytes: Vec<u8>) -> MediaSource {
    #[cfg(target_family = "wasm")]
    {
        let _ = (group, slot);
        let b64 = encode_base64(&png_bytes);
        MediaSource::new(format!("data:image/png;base64,{b64}"))
    }
    #[cfg(not(target_family = "wasm"))]
    {
        ensure_registered();
        let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
        let clean_group = group.trim_matches('/');
        let clean_slot = slot.trim_matches('/');
        let url = format!("{SCHEME}:/group/{clean_group}/{clean_slot}/v{seq}.png");

        let mut guard = registry()
            .write()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.by_url.insert(url.clone(), png_bytes);
        guard
            .group_urls
            .entry(clean_group.to_string())
            .or_default()
            .push(url.clone());
        MediaSource::new(url)
    }
}

/// On WASM targets, wrap raw GIF bytes directly as a `data:image/gif;base64,...` URI so the
/// browser plays animated GIFs natively without frame ticks.
#[cfg(target_family = "wasm")]
pub fn put_group_gif_raw(gif_bytes: &[u8]) -> MediaSource {
    let b64 = encode_base64(gif_bytes);
    MediaSource::new(format!("data:image/gif;base64,{b64}"))
}

/// Evict every in-memory image previously registered under `group` via [`put_group_png`].
pub fn clear_group(group: &str) {
    #[cfg(target_family = "wasm")]
    {
        let _ = group;
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let clean_group = group.trim_matches('/');
        let mut guard = registry()
            .write()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(urls) = guard.group_urls.remove(clean_group) {
            for url in urls {
                guard.by_url.remove(&url);
                guard.by_url_rgba.remove(&url);
            }
        }
    }
}

/// Publish a pixel-art-clean thumbnail under `slot`:
/// - On native targets: encodes `fallback_png_rgba` (`fb_w × fb_h`) as PNG under a versioned
///   `misarin-mem:` URL and stores the pure, un-upscaled straight RGBA8 buffer
///   `(raw_w, raw_h, raw_rgba)` under the exact same URL in `by_url_rgba` for zero-blend
///   physical-pixel native rendering.
/// - On WASM targets: encodes `fallback_png_rgba` inline as a `data:image/png;base64,...` URI.
pub fn put_pixel_thumbnail(
    slot: &str,
    raw_rgba: &[u8],
    raw_w: u32,
    raw_h: u32,
    fallback_png_rgba: &[u8],
    fb_w: u32,
    fb_h: u32,
) -> MediaSource {
    ensure_registered();
    let fb_expected = (fb_w as usize)
        .saturating_mul(fb_h as usize)
        .saturating_mul(4);
    if fb_w == 0 || fb_h == 0 || fallback_png_rgba.len() != fb_expected {
        return blank_placeholder();
    }
    let Ok(png) = encode_png_rgba(fallback_png_rgba, fb_w, fb_h) else {
        return blank_placeholder();
    };
    #[cfg(target_family = "wasm")]
    {
        let _ = (slot, raw_rgba, raw_w, raw_h);
        let b64 = encode_base64(&png);
        MediaSource::new(format!("data:image/png;base64,{b64}"))
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let raw_expected = (raw_w as usize)
            .saturating_mul(raw_h as usize)
            .saturating_mul(4);
        let raw = if raw_w > 0 && raw_h > 0 && raw_rgba.len() == raw_expected {
            Some(RawImage {
                width: raw_w,
                height: raw_h,
                rgba: Arc::new(raw_rgba.to_vec()),
            })
        } else {
            None
        };
        put_png_with_raw(slot, png, raw)
    }
}

/// Encode RGBA8 pixels to PNG and store both PNG and raw RGBA pixels under `slot`.
pub fn put_rgba(slot: &str, rgba: &[u8], width: u32, height: u32) -> MediaSource {
    put_pixel_thumbnail(slot, rgba, width, height, rgba, width, height)
}

/// Low-latency streaming preview image publisher (e.g. timelapse playback & scrubber):
/// encodes standard PNG with `CompressionType::Fast` + `FilterType::NoFilter` and retains up to
/// 8 recent URLs per slot so concurrent async UI decoders never race against eviction.
pub fn put_fast_rgba(slot: &str, rgba: &[u8], width: u32, height: u32) -> MediaSource {
    ensure_registered();
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if width == 0 || height == 0 || rgba.len() != expected {
        return blank_placeholder();
    }
    let Ok(png) = encode_png_rgba_fast(rgba, width, height) else {
        return blank_placeholder();
    };
    #[cfg(target_family = "wasm")]
    {
        let _ = slot;
        let b64 = encode_base64(&png);
        MediaSource::new(format!("data:image/png;base64,{b64}"))
    }
    #[cfg(not(target_family = "wasm"))]
    {
        store_image_with_limit(slot, MAX_STREAM_URLS_PER_SLOT, |reg, url| {
            reg.by_url.insert(url.to_owned(), png);
        })
    }
}

/// Resize RGBA8 pixels using strict nearest-neighbor sampling (proportional downscale for large
/// images, integer upscale for small pixel-art images up to `max_side`) and publish as PNG.
/// For small images (`width.max(height) <= max_side`), `by_url_rgba` retains the original
/// un-upscaled `(width, height, rgba)` pixels while the fallback PNG uses integer upscaling.
pub fn put_thumbnail(
    slot: &str,
    rgba: &[u8],
    width: u32,
    height: u32,
    max_side: u32,
) -> MediaSource {
    ensure_registered();
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if width == 0 || height == 0 || rgba.len() != expected {
        return blank_placeholder();
    }
    let (dst_w, dst_h) = crate::document::thumbnail_dimensions_nearest(width, height, max_side);
    if dst_w == width && dst_h == height {
        return put_rgba(slot, rgba, width, height);
    }
    let is_small = width.max(height) <= max_side.max(1);
    match resize_rgba(rgba, width, height, dst_w, dst_h, ResampleFilter::Nearest) {
        Ok(resized) => {
            if is_small {
                put_pixel_thumbnail(slot, rgba, width, height, &resized, dst_w, dst_h)
            } else {
                put_rgba(slot, &resized, dst_w, dst_h)
            }
        }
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
        let reg = &mut *guard;
        if let Some(urls) = reg.slot_recent_urls.remove(clean_slot) {
            for old_url in urls {
                reg.by_url.remove(&old_url);
                reg.by_url_rgba.remove(&old_url);
                reg.previews.remove(&old_url);
            }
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

/// Return a deterministic, permanently cached 16×16 swatch PNG `MediaSource` for `argb`.
///
/// - Opaque colors (`alpha == 255`) fill all 16×16 pixels solidly with no outer border.
/// - Semi-transparent colors (`alpha < 255`) composite cleanly over a subtle 4×4 neutral checkerboard.
/// - Native builds permanently cache at `misarin-mem:/swatch/{argb:08X}.png` (never evicted by LRU,
///   no monotonic revision counter) so WinUI 3 / SwiftUI / GTK swatch lists never re-decode or flicker.
/// - WASM builds memoize `data:image/png;base64,...` by `argb`.
pub fn put_or_get_swatch_png(argb: u32) -> MediaSource {
    #[cfg(not(target_family = "wasm"))]
    {
        ensure_registered();
        let url = swatch_url_for_argb(argb);
        {
            let guard = registry()
                .read()
                .unwrap_or_else(|poison| poison.into_inner());
            if guard.by_url.contains_key(&url) {
                return MediaSource::new(url);
            }
        }
        let png = encode_swatch_png_bytes(argb);
        {
            let mut guard = registry()
                .write()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.by_url.entry(url.clone()).or_insert(png);
        }
        MediaSource::new(url)
    }
    #[cfg(target_family = "wasm")]
    {
        static WASM_SWATCH_CACHE: OnceLock<RwLock<HashMap<u32, String>>> = OnceLock::new();
        let cache = WASM_SWATCH_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
        {
            let guard = cache.read().unwrap_or_else(|poison| poison.into_inner());
            if let Some(url) = guard.get(&argb) {
                return MediaSource::new(url.clone());
            }
        }
        let png = encode_swatch_png_bytes(argb);
        let url = format!("data:image/png;base64,{}", encode_base64(&png));
        {
            let mut guard = cache.write().unwrap_or_else(|poison| poison.into_inner());
            guard.entry(argb).or_insert_with(|| url.clone());
        }
        MediaSource::new(url)
    }
}

/// Deterministic Native URL for a swatch color (`misarin-mem:/swatch/{argb:08X}.png`).
#[cfg(not(target_family = "wasm"))]
pub fn swatch_url_for_argb(argb: u32) -> String {
    format!("{SCHEME}:/swatch/{argb:08X}.png")
}

/// Build 16×16 RGBA bytes for a swatch and encode them to PNG.
pub fn encode_swatch_png_bytes(argb: u32) -> Vec<u8> {
    const SIDE: u32 = 16;
    const CHECK_CELL: u32 = 4;
    let a = ((argb >> 24) & 0xFF) as u8;
    let r = ((argb >> 16) & 0xFF) as u8;
    let g = ((argb >> 8) & 0xFF) as u8;
    let b = (argb & 0xFF) as u8;

    let mut rgba = vec![0u8; (SIDE * SIDE * 4) as usize];
    if a == 0xFF {
        for px in rgba.chunks_exact_mut(4) {
            px[0] = r;
            px[1] = g;
            px[2] = b;
            px[3] = 0xFF;
        }
    } else {
        let a_u32 = a as u32;
        let inv_a = 255 - a_u32;
        for y in 0..SIDE {
            for x in 0..SIDE {
                let bg = if ((x / CHECK_CELL) + (y / CHECK_CELL)) % 2 == 0 {
                    0xCCu32
                } else {
                    0x88u32
                };
                let out_r = ((r as u32 * a_u32 + bg * inv_a + 127) / 255) as u8;
                let out_g = ((g as u32 * a_u32 + bg * inv_a + 127) / 255) as u8;
                let out_b = ((b as u32 * a_u32 + bg * inv_a + 127) / 255) as u8;
                let off = ((y * SIDE + x) * 4) as usize;
                rgba[off] = out_r;
                rgba[off + 1] = out_g;
                rgba[off + 2] = out_b;
                rgba[off + 3] = 0xFF;
            }
        }
    }
    encode_png_rgba(&rgba, SIDE, SIDE).unwrap_or_default()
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

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[test]
    fn deferred_preview_is_shared_by_raw_and_png_readers_and_evicted() {
        let slot = "test/lazy-tip";
        let calls = Arc::new(AtomicU64::new(0));
        let counter = calls.clone();
        let image = put_preview(slot, 1, 1, move || {
            // Re-entrant registration would deadlock under the registry lock.
            let _ = put_or_get_swatch_png(0xff00_1926);
            counter.fetch_add(1, Ordering::SeqCst);
            vec![10, 20, 30, 40]
        });
        assert!(has_url(&image.url));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    let (w, h, pixels) = read_raw_rgba(&image.url).unwrap();
                    assert_eq!((w, h), (1, 1));
                    assert_eq!(pixels.as_slice(), &[10, 20, 30, 40]);
                });
                s.spawn(|| {
                    let bytes = bern::files::read_served(&image.url).unwrap();
                    let png = image::load_from_memory(&bytes).unwrap().to_rgba8();
                    assert_eq!(png.as_raw(), &[10, 20, 30, 40]);
                });
            }
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let mut latest = String::new();
        for _ in 0..MAX_RECENT_URLS_PER_SLOT {
            latest = put_preview(slot, 1, 1, || panic!("unused")).url;
        }
        assert!(!has_url(&image.url));
        assert!(read_raw_rgba(&image.url).is_none());
        assert!(bern::files::read_served(&image.url).is_none());
        remove_slot(slot);
        assert!(!has_url(&latest));
    }

    #[test]
    fn slot_retains_three_recent_urls_and_evicts_oldest_and_clears_on_remove() {
        let slot = "test/recent-slot-eviction";
        remove_slot(slot);

        let s1 = put_png(slot, vec![1, 1, 1]);
        let s2 = put_png(slot, vec![2, 2, 2]);
        let s3 = put_png(slot, vec![3, 3, 3]);
        let s4 = put_png(slot, vec![4, 4, 4]);

        {
            let guard = registry()
                .read()
                .unwrap_or_else(|poison| poison.into_inner());
            assert!(
                guard.by_url.get(&s1.url).is_none(),
                "oldest 1st URL must be evicted once 4th version is written"
            );
            assert_eq!(
                guard.by_url.get(&s2.url).map(Vec::as_slice),
                Some(&[2, 2, 2][..])
            );
            assert_eq!(
                guard.by_url.get(&s3.url).map(Vec::as_slice),
                Some(&[3, 3, 3][..])
            );
            assert_eq!(
                guard.by_url.get(&s4.url).map(Vec::as_slice),
                Some(&[4, 4, 4][..])
            );
        }

        assert!(bern::files::read_served(&s1.url).is_none());
        assert_eq!(bern::files::read_served(&s2.url).unwrap(), vec![2, 2, 2]);
        assert_eq!(bern::files::read_served(&s3.url).unwrap(), vec![3, 3, 3]);
        assert_eq!(bern::files::read_served(&s4.url).unwrap(), vec![4, 4, 4]);

        remove_slot(slot);

        {
            let guard = registry()
                .read()
                .unwrap_or_else(|poison| poison.into_inner());
            assert!(guard.by_url.get(&s2.url).is_none());
            assert!(guard.by_url.get(&s3.url).is_none());
            assert!(guard.by_url.get(&s4.url).is_none());
            assert!(!guard.slot_recent_urls.contains_key(slot));
        }

        assert!(bern::files::read_served(&s2.url).is_none());
        assert!(bern::files::read_served(&s3.url).is_none());
        assert!(bern::files::read_served(&s4.url).is_none());
    }

    #[test]
    fn swatch_png_is_deterministic_permanently_cached_and_supports_alpha_checker() {
        let opaque = 0xFFE6_3946u32;
        let s1 = put_or_get_swatch_png(opaque);
        let s2 = put_or_get_swatch_png(opaque);
        assert_eq!(s1.url, "misarin-mem:/swatch/FFE63946.png");
        assert_eq!(s1, s2);

        let bytes = bern::files::read_served(&s1.url).expect("opaque swatch PNG served");
        assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]));
        let decoded = image::load_from_memory(&bytes)
            .expect("decode opaque swatch")
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (16, 16));
        assert_eq!(decoded.get_pixel(0, 0).0, [0xE6, 0x39, 0x46, 0xFF]);
        assert_eq!(decoded.get_pixel(15, 15).0, [0xE6, 0x39, 0x46, 0xFF]);

        // Semi-transparent swatch composites over 4×4 checkerboard
        let translucent = 0x8000_0000u32;
        let t1 = put_or_get_swatch_png(translucent);
        assert_eq!(t1.url, "misarin-mem:/swatch/80000000.png");
        let t_bytes = bern::files::read_served(&t1.url).expect("translucent swatch PNG served");
        let t_dec = image::load_from_memory(&t_bytes)
            .expect("decode translucent swatch")
            .to_rgba8();
        assert_eq!(t_dec.dimensions(), (16, 16));
        assert_ne!(t_dec.get_pixel(0, 0).0, t_dec.get_pixel(4, 0).0);
        assert_eq!(t_dec.get_pixel(0, 0).0[3], 0xFF);
        assert_eq!(t_dec.get_pixel(4, 0).0[3], 0xFF);

        // Unrelated slot eviction must not evict permanent swatches
        for i in 0..8 {
            let _ = put_png("test/other-slot", vec![i]);
        }
        assert!(bern::files::read_served(&s1.url).is_some());
        assert!(bern::files::read_served(&t1.url).is_some());
    }

    #[test]
    fn put_thumbnail_uses_nearest_upscale_and_downscale_without_bilinear_blur() {
        const COL_A: [u8; 4] = [0x10, 0x20, 0xF0, 0xFF];
        const COL_B: [u8; 4] = [0xF0, 0xD0, 0x10, 0xFF];

        // 1. Small 64×64 checkerboard upscales cleanly 4× -> 256×256 with zero blended pixels.
        let mut small = vec![0u8; 64 * 64 * 4];
        for y in 0..64usize {
            for x in 0..64usize {
                let c = if (x + y) & 1 == 0 { COL_A } else { COL_B };
                let off = (y * 64 + x) * 4;
                small[off..off + 4].copy_from_slice(&c);
            }
        }
        let up_src = put_thumbnail("test/nearest-up", &small, 64, 64, 256);
        let up_png = bern::files::read_served(&up_src.url).expect("upscaled thumb served");
        let up_dec = image::load_from_memory(&up_png)
            .expect("decode upscaled thumb")
            .to_rgba8();
        assert_eq!(up_dec.dimensions(), (256, 256));
        for (x, y, px) in up_dec.enumerate_pixels() {
            assert!(
                px.0 == COL_A || px.0 == COL_B,
                "upscaled put_thumbnail pixel ({x},{y})={:?} must not be interpolated",
                px.0
            );
        }

        // 2. Large 512×256 stripe image downscales proportionally -> 128×64 with zero blended pixels.
        let mut large = vec![0u8; 512 * 256 * 4];
        for y in 0..256usize {
            for x in 0..512usize {
                let c = if ((x / 4) + (y / 4)) & 1 == 0 {
                    COL_A
                } else {
                    COL_B
                };
                let off = (y * 512 + x) * 4;
                large[off..off + 4].copy_from_slice(&c);
            }
        }
        let down_src = put_thumbnail("test/nearest-down", &large, 512, 256, 128);
        let down_png = bern::files::read_served(&down_src.url).expect("downscaled thumb served");
        let down_dec = image::load_from_memory(&down_png)
            .expect("decode downscaled thumb")
            .to_rgba8();
        assert_eq!(down_dec.dimensions(), (128, 64));
        for (x, y, px) in down_dec.enumerate_pixels() {
            assert!(
                px.0 == COL_A || px.0 == COL_B,
                "downscaled put_thumbnail pixel ({x},{y})={:?} must not be interpolated",
                px.0
            );
        }

        remove_slot("test/nearest-up");
        remove_slot("test/nearest-down");
    }

    #[test]
    fn put_pixel_thumbnail_caches_raw_rgba_syncs_eviction_and_serves_c_ffi() {
        let slot = "test/pixel-thumbnail-raw-ffi";
        remove_slot(slot);

        // Build a 64×64 ARGB pixel-art image containing fully transparent, semi-transparent,
        // and opaque pixels so we can verify zero checkerboard/border contamination in raw RGBA.
        let (w, h) = (64u32, 64u32);
        let mut argb = vec![0x0000_0000u32; (w * h) as usize];
        // Opaque red at (0, 0) (border position in fallback PNG must stay pure red in raw RGBA)
        argb[0] = 0xFFFF_1020;
        // Transparent pixel at (1, 0) (must stay alpha=0 in raw RGBA, no checkerboard)
        argb[1] = 0x0000_0000;
        // Semi-transparent cyan at (32, 32)
        argb[32 * 64 + 32] = 0x8010_C0E0;
        // Opaque green at (63, 63)
        argb[63 * 64 + 63] = 0xFF20_E040;

        let (raw_w, raw_h, raw_rgba) = crate::document::sample_argb_raw_nearest(&argb, w, h, 128);
        assert_eq!((raw_w, raw_h), (64, 64));
        assert_eq!(&raw_rgba[0..4], &[0xFF, 0x10, 0x20, 0xFF]);
        assert_eq!(&raw_rgba[4..8], &[0x00, 0x00, 0x00, 0x00]);
        let mid = (32 * 64 + 32) * 4;
        assert_eq!(&raw_rgba[mid..mid + 4], &[0x10, 0xC0, 0xE0, 0x80]);

        let (fb_w, fb_h, fb_rgba) = crate::document::render_fallback_thumbnail_from_raw(
            &raw_rgba,
            raw_w,
            raw_h,
            128,
            crate::document::LAYER_THUMB_CHECKER_CELL,
        );
        assert_eq!((fb_w, fb_h), (128, 128));

        let s1 = put_pixel_thumbnail(slot, &raw_rgba, raw_w, raw_h, &fb_rgba, fb_w, fb_h);

        // 1. `read_raw_rgba` returns exact un-upscaled 64×64 pure RGBA without checkerboard/border.
        let (got_w, got_h, got_rgba) = read_raw_rgba(&s1.url).expect("raw RGBA must be cached");
        assert_eq!((got_w, got_h), (64, 64));
        assert_eq!(got_rgba.as_slice(), raw_rgba.as_slice());

        // Fallback PNG still serves the 128×128 framed image.
        let fb_png = bern::files::read_served(&s1.url).expect("fallback PNG must be served");
        let fb_dec = image::load_from_memory(&fb_png)
            .expect("decode fallback PNG")
            .to_rgba8();
        assert_eq!(fb_dec.dimensions(), (128, 128));
        assert_eq!(fb_dec.get_pixel(0, 0).0, [62, 62, 72, 255]); // 1px border only in fallback

        // 2. Verify C ABI `misarin_pixel_image_meta` and `misarin_pixel_image_copy_rgba`.
        let url_bytes = s1.url.as_bytes();
        let mut ffi_w: u32 = 0;
        let mut ffi_h: u32 = 0;
        let meta_ok = crate::native_bridge::misarin_pixel_image_meta(
            url_bytes.as_ptr(),
            url_bytes.len(),
            &mut ffi_w,
            &mut ffi_h,
        );
        assert_eq!(meta_ok, 1);
        assert_eq!((ffi_w, ffi_h), (64, 64));

        // Too-small destination buffer must fail safely with 0.
        let mut small_buf = vec![0u8; 16];
        let copy_too_small = crate::native_bridge::misarin_pixel_image_copy_rgba(
            url_bytes.as_ptr(),
            url_bytes.len(),
            small_buf.as_mut_ptr(),
            small_buf.len(),
            &mut ffi_w,
            &mut ffi_h,
        );
        assert_eq!(copy_too_small, 0);

        // Exact buffer copies raw RGBA bytes faithfully.
        let mut ffi_buf = vec![0u8; (64 * 64 * 4) as usize];
        ffi_w = 0;
        ffi_h = 0;
        let copy_ok = crate::native_bridge::misarin_pixel_image_copy_rgba(
            url_bytes.as_ptr(),
            url_bytes.len(),
            ffi_buf.as_mut_ptr(),
            ffi_buf.len(),
            &mut ffi_w,
            &mut ffi_h,
        );
        assert_eq!(copy_ok, 1);
        assert_eq!((ffi_w, ffi_h), (64, 64));
        assert_eq!(ffi_buf, raw_rgba);

        // 3. `put_thumbnail` keeps un-upscaled raw RGBA for small images (<= max_side).
        let small_thumb = put_thumbnail("test/pixel-thumb-small", &raw_rgba, 64, 64, 256);
        let (st_w, st_h, st_raw) =
            read_raw_rgba(&small_thumb.url).expect("put_thumbnail must cache raw RGBA");
        assert_eq!((st_w, st_h), (64, 64));
        assert_eq!(st_raw.as_slice(), raw_rgba.as_slice());
        remove_slot("test/pixel-thumb-small");
        assert!(read_raw_rgba(&small_thumb.url).is_none());

        // 4. LRU eviction & `remove_slot` must evict `by_url_rgba` synchronously with `by_url`.
        let s2 = put_pixel_thumbnail(slot, &raw_rgba, raw_w, raw_h, &fb_rgba, fb_w, fb_h);
        let s3 = put_pixel_thumbnail(slot, &raw_rgba, raw_w, raw_h, &fb_rgba, fb_w, fb_h);
        let s4 = put_pixel_thumbnail(slot, &raw_rgba, raw_w, raw_h, &fb_rgba, fb_w, fb_h);

        assert!(
            read_raw_rgba(&s1.url).is_none(),
            "evicted 1st URL must be removed from by_url_rgba"
        );
        assert!(bern::files::read_served(&s1.url).is_none());
        assert_eq!(
            crate::native_bridge::misarin_pixel_image_meta(
                s1.url.as_ptr(),
                s1.url.len(),
                &mut ffi_w,
                &mut ffi_h,
            ),
            0
        );
        assert!(read_raw_rgba(&s2.url).is_some());
        assert!(read_raw_rgba(&s3.url).is_some());
        assert!(read_raw_rgba(&s4.url).is_some());

        remove_slot(slot);
        assert!(read_raw_rgba(&s2.url).is_none());
        assert!(read_raw_rgba(&s3.url).is_none());
        assert!(read_raw_rgba(&s4.url).is_none());
    }
}
