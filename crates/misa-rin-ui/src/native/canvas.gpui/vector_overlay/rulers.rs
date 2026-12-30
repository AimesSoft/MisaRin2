use super::super::{CanvasChrome, CanvasState, RULER_SIZE};
use super::{fill_rect, rgba, win_pt};
use bern_gpui::gpui::{
    self, Bounds, ContentMask, Corners, Hsla, Pixels, Point, Rgba, Window, fill, point, px, size,
};
use std::sync::Arc;

// =============================================================================
// Top & Left 18px Studio Rulers + Corner Box + Cursor Indicator Lines
// =============================================================================

fn select_ruler_step(zoom: f64) -> f64 {
    const STEPS: [f64; 16] = [
        1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 400.0, 500.0, 800.0, 1000.0, 2000.0,
        4000.0, 8000.0,
    ];
    let z = zoom.max(0.05);
    for step in STEPS {
        if step * z >= 72.0 {
            return step;
        }
    }
    8000.0
}

/// 3x5 pixel glyphs for the rotated left-ruler numerals.
fn micro_glyph_3x5(ch: u8) -> [u8; 5] {
    match ch {
        b'0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        b'1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        b'2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        b'3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        b'4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        b'5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        b'6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        b'7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        b'8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        b'9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        b'-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        _ => [0; 5],
    }
}

/// 5x7 pixel glyphs for the horizontal top-ruler numerals and corner label.
fn ruler_glyph_5x7(ch: u8) -> [u8; 7] {
    match ch {
        b'0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        b'1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        b'2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        b'3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        b'4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        b'5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        b'6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        b'7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        b'8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        b'9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        b'-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        b'p' => [
            0b00000, 0b00000, 0b11110, 0b10001, 0b11110, 0b10000, 0b10000,
        ],
        b'x' => [
            0b00000, 0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001,
        ],
        _ => [0; 7],
    }
}

fn bgra_ruler_color(rgb: [f32; 3]) -> [u8; 4] {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    [b, g, r, 255]
}

const TOP_GLYPH_CHARS: &[u8] = b"0123456789-px";
const LEFT_GLYPH_CHARS: &[u8] = b"0123456789-";
const TOP_GLYPH_W: u32 = 5;
const TOP_GLYPH_H: u32 = 7;
const LEFT_GLYPH_W: u32 = 5;
const LEFT_GLYPH_H: u32 = 3;

fn glyph_index(chars: &[u8], ch: u8) -> Option<usize> {
    chars.iter().position(|&c| c == ch)
}

fn glyph_bgra_buffer(
    width: u32,
    height: u32,
    color: [u8; 4],
    lit: impl Fn(u32, u32) -> bool,
) -> Vec<u8> {
    let mut buf = vec![0u8; width as usize * height as usize * 4];
    for y in 0..height {
        for x in 0..width {
            if lit(x, y) {
                let idx = ((y * width + x) * 4) as usize;
                buf[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }
    buf
}

fn top_glyph_buffer(ch: u8, color: [u8; 4]) -> Vec<u8> {
    let rows = ruler_glyph_5x7(ch);
    glyph_bgra_buffer(TOP_GLYPH_W, TOP_GLYPH_H, color, |x, y| {
        rows[y as usize] & (1u8 << (4 - x as u8)) != 0
    })
}

/// Rotate a 3x5 left-ruler glyph into a 5x3 image. Columns follow the old
/// rasterizer's row-major placement (`x = row`, `y = bit`).
fn left_glyph_buffer(ch: u8, color: [u8; 4]) -> Vec<u8> {
    let rows = micro_glyph_3x5(ch);
    glyph_bgra_buffer(LEFT_GLYPH_W, LEFT_GLYPH_H, color, |x, y| {
        rows[x as usize] & (1u8 << y as u8) != 0
    })
}

/// Identifies the only property that changes the raster content of ruler glyph
/// sprites: the text color. Pan, zoom, viewport size and DPR are intentionally
/// absent because the tiny source glyphs are sampled nearest-neighbor at draw
/// time and never need re-rasterizing for geometry changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RulerGlyphCacheKey {
    text_bgra: [u8; 4],
}

impl RulerGlyphCacheKey {
    fn from_text_rgb(rgb: [f32; 3]) -> Self {
        Self {
            text_bgra: bgra_ruler_color(rgb),
        }
    }
}

/// Tiny cached text-colored glyph sprites for the rulers. Rebuilt only when
/// `key` changes; pan/zoom never touches these textures.
pub struct RulerGlyphCache {
    key: RulerGlyphCacheKey,
    top: Vec<Arc<gpui::RenderImage>>,
    left: Vec<Arc<gpui::RenderImage>>,
}

impl RulerGlyphCache {
    fn new(key: RulerGlyphCacheKey) -> Self {
        let text_bgra = key.text_bgra;
        let top = TOP_GLYPH_CHARS
            .iter()
            .map(|&ch| {
                bern_gpui::bgra_render_image(
                    TOP_GLYPH_W,
                    TOP_GLYPH_H,
                    top_glyph_buffer(ch, text_bgra),
                )
                .expect("ruler glyph image is non-empty")
            })
            .collect();
        let left = LEFT_GLYPH_CHARS
            .iter()
            .map(|&ch| {
                bern_gpui::bgra_render_image(
                    LEFT_GLYPH_W,
                    LEFT_GLYPH_H,
                    left_glyph_buffer(ch, text_bgra),
                )
                .expect("ruler glyph image is non-empty")
            })
            .collect();
        Self { key, top, left }
    }

    fn images(&self) -> impl Iterator<Item = Arc<gpui::RenderImage>> + '_ {
        self.top.iter().chain(self.left.iter()).cloned()
    }
}

/// Rebuild the glyph cache only when `key` changes. Returns `true` when a new
/// cache was built and every previously cached image was passed to `drop_image`.
fn sync_ruler_glyph_cache(
    cache: &mut Option<RulerGlyphCache>,
    key: RulerGlyphCacheKey,
    mut drop_image: impl FnMut(Arc<gpui::RenderImage>),
) -> bool {
    if cache.as_ref().is_some_and(|cache| cache.key == key) {
        return false;
    }
    let old = cache.replace(RulerGlyphCache::new(key));
    if let Some(old) = old {
        for image in old.images() {
            drop_image(image);
        }
    }
    true
}

fn ensure_ruler_glyph_cache(st: &mut CanvasState, key: RulerGlyphCacheKey, window: &mut Window) {
    let _ = sync_ruler_glyph_cache(&mut st.ruler_glyphs, key, |image| {
        let _ = window.drop_image(image);
    });
}

fn hsla_ruler_color(rgb: [f32; 3]) -> Hsla {
    let bgra = bgra_ruler_color(rgb);
    rgba(
        bgra[2] as f32 / 255.0,
        bgra[1] as f32 / 255.0,
        bgra[0] as f32 / 255.0,
        1.0,
    )
}

/// Match the old CPU rasterizer's logical-to-device pixel snapping for 1px
/// ticks and borders, returning strip-local logical rectangles.
fn logical_rect_to_device(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    offset_y: f64,
) -> (f64, f64, f64, f64) {
    let x0 = (x * scale).round();
    let y0 = ((y - offset_y) * scale).round();
    let x1 = ((x + w) * scale).round();
    let y1 = ((y + h - offset_y) * scale).round();
    (
        x0 / scale,
        y0 / scale,
        (x1 - x0).max(1.0) / scale,
        (y1 - y0).max(1.0) / scale,
    )
}

fn paint_logical_rect(
    window: &mut Window,
    origin: Point<Pixels>,
    scale: f64,
    offset_y: f64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    color: Hsla,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let (x0, y0, w0, h0) = logical_rect_to_device(x, y, w, h, scale, offset_y);
    fill_rect(window, origin, x0, y0, w0, h0, color);
}

fn paint_physical_glyph(
    window: &mut Window,
    origin: Point<Pixels>,
    image: &Arc<gpui::RenderImage>,
    x_px: i32,
    y_px: i32,
    w_px: i32,
    h_px: i32,
    scale: f64,
) {
    if w_px <= 0 || h_px <= 0 {
        return;
    }
    let inv_scale = 1.0 / scale;
    let bounds = Bounds::new(
        win_pt(origin, x_px as f64 * inv_scale, y_px as f64 * inv_scale),
        size(
            px(w_px as f32 * inv_scale as f32),
            px(h_px as f32 * inv_scale as f32),
        ),
    );
    let _ = window.paint_image_nearest(
        bounds,
        bounds,
        Corners::default(),
        Arc::clone(image),
        0,
        false,
    );
}

fn paint_top_ruler_text(
    window: &mut Window,
    origin: Point<Pixels>,
    glyphs: &RulerGlyphCache,
    text: &str,
    x_px: i32,
    y_px: i32,
    font: i32,
    scale: f64,
) {
    let mut cursor_x = x_px;
    for byte in text.bytes() {
        if let Some(index) = glyph_index(TOP_GLYPH_CHARS, byte) {
            paint_physical_glyph(
                window,
                origin,
                &glyphs.top[index],
                cursor_x,
                y_px,
                5 * font,
                7 * font,
                scale,
            );
        }
        cursor_x += 6 * font;
    }
}

fn paint_left_ruler_text(
    window: &mut Window,
    origin: Point<Pixels>,
    glyphs: &RulerGlyphCache,
    text: &str,
    mut cursor_y: f64,
    scale: f64,
) {
    let x0 = (4.0 * scale).round() as i32;
    let x1 = (9.0 * scale).round() as i32;
    for byte in text.bytes() {
        if let Some(index) = glyph_index(LEFT_GLYPH_CHARS, byte) {
            let top = (cursor_y - RULER_SIZE - 2.0) * scale;
            let y0 = top.round() as i32;
            let y1 = (top + 3.0 * scale).round() as i32;
            paint_physical_glyph(
                window,
                origin,
                &glyphs.left[index],
                x0,
                y0,
                (x1 - x0).max(1),
                (y1 - y0).max(1),
                scale,
            );
        }
        cursor_y -= 4.0;
    }
}

fn ruler_glyph_scale(scale: f64) -> i32 {
    scale.floor().max(1.0) as i32
}

fn sub_ruler_tick_count(step: f64) -> usize {
    if step >= 4.0 {
        if (step as i64) % 4 == 0 { 4 } else { 5 }
    } else {
        1
    }
}

/// Tick coordinates along one ruler axis: `(canvas_coordinate, snapped_view_coordinate, subdivision_index)`.
fn ruler_axis_ticks(
    origin: f64,
    viewport_min: f64,
    viewport_max: f64,
    z: f64,
    step: f64,
    sub_count: usize,
) -> Vec<(f64, f64, usize)> {
    let min_val = (viewport_min - origin) / z;
    let max_val = (viewport_max - origin) / z;
    let sub_step = step / sub_count as f64;
    let mut val = (min_val / step).floor() * step - step;
    let end = (max_val / step).ceil() * step + step;
    let mut ticks = Vec::new();
    while val <= end {
        for s in 0..sub_count {
            let tc = val + s as f64 * sub_step;
            let coord = (origin + tc * z).round();
            if coord < viewport_min - 1.0 || coord > viewport_max + 1.0 {
                continue;
            }
            ticks.push((tc, coord, s));
        }
        val += step;
    }
    ticks
}

fn ruler_tick_label(tc: f64, mirror: bool, canvas_width: u32) -> String {
    let display_val = if mirror { canvas_width as f64 - tc } else { tc };
    format!("{}", display_val.round() as i64)
}

pub fn paint_rulers(
    st: &mut CanvasState,
    bounds: Bounds<Pixels>,
    vw: f64,
    vh: f64,
    window: &mut Window,
) {
    if vw <= RULER_SIZE || vh <= RULER_SIZE {
        return;
    }
    let origin = bounds.origin;
    let paint_w = (vw - RULER_SIZE).max(1.0);
    let paint_h = (vh - RULER_SIZE).max(1.0);
    let scale = (f64::from(window.scale_factor())).max(1.0);
    let (bg_rgb, bd_rgb, mj_rgb, mn_rgb, tx_rgb) = st.ruler_colors();
    ensure_ruler_glyph_cache(st, RulerGlyphCacheKey::from_text_rgb(tx_rgb), window);
    let bg = hsla_ruler_color(bg_rgb);
    let bd = hsla_ruler_color(bd_rgb);
    let mj = hsla_ruler_color(mj_rgb);
    let mn = hsla_ruler_color(mn_rgb);

    let st = &*st;
    let glyphs = st
        .ruler_glyphs
        .as_ref()
        .expect("ruler glyph cache was ensured above");
    let z = st.zoom.max(0.05);
    let step = select_ruler_step(z);
    let sub_count = sub_ruler_tick_count(step);
    let top_glyph_s = ruler_glyph_scale(scale);

    // Top strip (including the 18x18 corner box).
    let top_bounds = Bounds::new(origin, size(px(vw as f32), px(RULER_SIZE as f32)));
    window.with_content_mask(Some(ContentMask { bounds: top_bounds }), |window| {
        fill_rect(window, origin, 0.0, 0.0, vw, RULER_SIZE, bg);
        let origin_x = RULER_SIZE + paint_w * 0.5 + st.pan_x - st.canvas_width as f64 * 0.5 * z;
        for (tc, sx, s) in ruler_axis_ticks(origin_x, RULER_SIZE, vw, z, step, sub_count) {
            let is_major = s == 0;
            let is_mid = !is_major && sub_count == 4 && s == 2;
            let tick_h = if is_major {
                7.0
            } else if is_mid {
                5.0
            } else {
                3.0
            };
            paint_logical_rect(
                window,
                origin,
                scale,
                0.0,
                sx,
                RULER_SIZE - tick_h,
                1.0,
                tick_h,
                if is_major { mj } else { mn },
            );
            if is_major {
                let label = ruler_tick_label(tc, st.mirror_preview, st.canvas_width);
                let label_px = (((origin_x + tc * z).round() + 3.0) * scale).round() as i32;
                paint_top_ruler_text(
                    window,
                    origin,
                    glyphs,
                    &label,
                    label_px,
                    top_glyph_s,
                    top_glyph_s,
                    scale,
                );
            }
        }
        paint_logical_rect(
            window,
            origin,
            scale,
            0.0,
            RULER_SIZE - 1.0,
            0.0,
            1.0,
            RULER_SIZE,
            bd,
        );
        paint_logical_rect(
            window,
            origin,
            scale,
            0.0,
            0.0,
            RULER_SIZE - 1.0,
            vw,
            1.0,
            bd,
        );
        let corner_inner = ((RULER_SIZE - 1.0) * scale).round() as i32;
        let px_w = 11 * top_glyph_s;
        let px_h = 7 * top_glyph_s;
        if px_w <= corner_inner && px_h <= corner_inner {
            let px_x = ((corner_inner - px_w) / 2).max(0);
            let px_y = ((corner_inner - px_h) / 2 - top_glyph_s).max(0);
            paint_top_ruler_text(
                window,
                origin,
                glyphs,
                "px", // bern-ignore-l10n
                px_x,
                px_y,
                top_glyph_s,
                scale,
            );
        }
    });

    // Left strip (below the corner box).
    let left_origin = win_pt(origin, 0.0, RULER_SIZE);
    let left_bounds = Bounds::new(left_origin, size(px(RULER_SIZE as f32), px(paint_h as f32)));
    window.with_content_mask(
        Some(ContentMask {
            bounds: left_bounds,
        }),
        |window| {
            fill_rect(window, left_origin, 0.0, 0.0, RULER_SIZE, paint_h, bg);
            let origin_y =
                RULER_SIZE + paint_h * 0.5 + st.pan_y - st.canvas_height as f64 * 0.5 * z;
            for (tc, sy, s) in ruler_axis_ticks(origin_y, RULER_SIZE, vh, z, step, sub_count) {
                let is_major = s == 0;
                let is_mid = !is_major && sub_count == 4 && s == 2;
                let tick_w = if is_major {
                    7.0
                } else if is_mid {
                    5.0
                } else {
                    3.0
                };
                paint_logical_rect(
                    window,
                    left_origin,
                    scale,
                    RULER_SIZE,
                    RULER_SIZE - tick_w,
                    sy,
                    tick_w,
                    1.0,
                    if is_major { mj } else { mn },
                );
                if is_major {
                    let label = ruler_tick_label(tc, false, 0);
                    paint_left_ruler_text(window, left_origin, glyphs, &label, sy - 4.0, scale);
                }
            }
            paint_logical_rect(
                window,
                left_origin,
                scale,
                RULER_SIZE,
                RULER_SIZE - 1.0,
                RULER_SIZE,
                1.0,
                paint_h,
                bd,
            );
        },
    );

    let indicator_c = if st.is_dark {
        rgba(1.0, 1.0, 1.0, 0.94)
    } else {
        rgba(17.0 / 255.0, 17.0 / 255.0, 21.0 / 255.0, 0.92)
    };
    if let Some((hx, hy)) = st.ruler_indicator_view_pos(vw, vh) {
        if hx >= RULER_SIZE && hx <= vw {
            let ix = hx.round().clamp(RULER_SIZE, (vw - 1.0).max(RULER_SIZE));
            fill_rect(window, origin, ix, 0.0, 1.0, RULER_SIZE, indicator_c);
        }
        if hy >= RULER_SIZE && hy <= vh {
            let iy = hy.round().clamp(RULER_SIZE, (vh - 1.0).max(RULER_SIZE));
            fill_rect(window, origin, 0.0, iy, RULER_SIZE, 1.0, indicator_c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruler_glyph_images_are_transparent_outside_ink() {
        let color = [10u8, 20, 30, 255];
        let pixel = |buf: &[u8], width: u32, x: u32, y: u32| -> [u8; 4] {
            let idx = ((y * width + x) * 4) as usize;
            buf[idx..idx + 4].try_into().expect("4-byte pixel")
        };

        let top = top_glyph_buffer(b'1', color);
        assert_eq!(top.len(), (TOP_GLYPH_W * TOP_GLYPH_H * 4) as usize);
        let top_rows = ruler_glyph_5x7(b'1');
        for y in 0..TOP_GLYPH_H {
            for x in 0..TOP_GLYPH_W {
                let lit = top_rows[y as usize] & (1u8 << (4 - x as u8)) != 0;
                let expected = if lit { color } else { [0, 0, 0, 0] };
                assert_eq!(pixel(&top, TOP_GLYPH_W, x, y), expected);
            }
        }

        let left = left_glyph_buffer(b'1', color);
        assert_eq!(left.len(), (LEFT_GLYPH_W * LEFT_GLYPH_H * 4) as usize);
        let left_rows = micro_glyph_3x5(b'1');
        for y in 0..LEFT_GLYPH_H {
            for x in 0..LEFT_GLYPH_W {
                let lit = left_rows[x as usize] & (1u8 << y as u8) != 0;
                let expected = if lit { color } else { [0, 0, 0, 0] };
                assert_eq!(pixel(&left, LEFT_GLYPH_W, x, y), expected);
            }
        }
    }

    #[test]
    fn ruler_glyph_cache_contains_every_supported_character() {
        let cache = RulerGlyphCache::new(RulerGlyphCacheKey {
            text_bgra: [1, 2, 3, 255],
        });
        assert_eq!(cache.top.len(), TOP_GLYPH_CHARS.len());
        assert_eq!(cache.left.len(), LEFT_GLYPH_CHARS.len());
        assert_eq!(
            cache.images().count(),
            TOP_GLYPH_CHARS.len() + LEFT_GLYPH_CHARS.len()
        );
        for ch in b"0123456789-px" {
            assert!(glyph_index(TOP_GLYPH_CHARS, *ch).is_some());
        }
        for ch in b"0123456789-" {
            assert!(glyph_index(LEFT_GLYPH_CHARS, *ch).is_some());
        }
        assert!(glyph_index(LEFT_GLYPH_CHARS, b'p').is_none());
    }

    #[test]
    fn ruler_glyph_cache_reuses_images_for_same_color_and_ignores_view_geometry() {
        let mut st = CanvasState::new();
        let key = RulerGlyphCacheKey::from_text_rgb(st.ruler_colors().4);
        let mut cache = None;
        let mut drops = 0usize;
        assert!(sync_ruler_glyph_cache(&mut cache, key, |_| drops += 1));
        assert_eq!(drops, 0);
        let initial_top = Arc::clone(&cache.as_ref().expect("cache built").top[0]);
        let initial_left = Arc::clone(&cache.as_ref().expect("cache built").left[0]);

        // Same color: no rebuild, no dropped sprites, identical GPU images.
        assert!(!sync_ruler_glyph_cache(&mut cache, key, |_| drops += 1));
        assert_eq!(drops, 0);
        let cached = cache.as_ref().expect("cache retained");
        assert!(Arc::ptr_eq(&initial_top, &cached.top[0]));
        assert!(Arc::ptr_eq(&initial_left, &cached.left[0]));

        // Pan, zoom and canvas dimensions do not participate in the glyph key.
        st.zoom = 7.5;
        st.pan_x = -320.0;
        st.pan_y = 840.0;
        st.canvas_width = 4096;
        st.canvas_height = 2048;
        let after_view_change = RulerGlyphCacheKey::from_text_rgb(st.ruler_colors().4);
        assert_eq!(after_view_change, key);
        assert!(!sync_ruler_glyph_cache(
            &mut cache,
            after_view_change,
            |_| { drops += 1 }
        ));
        assert_eq!(drops, 0);
        let cached = cache.as_ref().expect("cache retained");
        assert!(Arc::ptr_eq(&initial_top, &cached.top[0]));
        assert!(Arc::ptr_eq(&initial_left, &cached.left[0]));
    }

    #[test]
    fn ruler_glyph_cache_rebuilds_and_drops_all_old_images_when_color_changes() {
        let key_a = RulerGlyphCacheKey::from_text_rgb([0.2, 0.3, 0.4]);
        let key_b = RulerGlyphCacheKey::from_text_rgb([0.9, 0.8, 0.7]);
        assert_ne!(key_a, key_b);

        let mut cache = None;
        assert!(sync_ruler_glyph_cache(&mut cache, key_a, |_| {}));
        let expected_images = cache.as_ref().expect("initial cache").images().count();
        assert_eq!(
            expected_images,
            TOP_GLYPH_CHARS.len() + LEFT_GLYPH_CHARS.len()
        );
        let old_top = Arc::clone(&cache.as_ref().expect("initial cache").top[0]);
        let old_left = Arc::clone(&cache.as_ref().expect("initial cache").left[0]);

        let mut dropped = 0usize;
        assert!(sync_ruler_glyph_cache(&mut cache, key_b, |_| {
            dropped += 1
        }));
        assert_eq!(dropped, expected_images);
        let rebuilt = cache.as_ref().expect("rebuilt cache");
        assert_eq!(rebuilt.key, key_b);
        assert!(!Arc::ptr_eq(&old_top, &rebuilt.top[0]));
        assert!(!Arc::ptr_eq(&old_left, &rebuilt.left[0]));

        // Repeating the new color again is a no-op.
        assert!(!sync_ruler_glyph_cache(&mut cache, key_b, |_| {
            dropped += 1
        }));
        assert_eq!(dropped, expected_images);
    }

    #[test]
    fn ruler_axis_ticks_follow_zoom_pan_and_subdivisions() {
        assert_eq!(sub_ruler_tick_count(2.0), 1);
        assert_eq!(sub_ruler_tick_count(4.0), 4);
        assert_eq!(sub_ruler_tick_count(25.0), 5);

        let ticks = ruler_axis_ticks(100.0, RULER_SIZE, 300.0, 1.0, 40.0, 4);
        assert_eq!(ticks.len(), 29);
        assert_eq!(ticks.first().copied(), Some((-80.0, 20.0, 0)));
        assert_eq!(ticks.last().copied(), Some((200.0, 300.0, 0)));
        let majors: Vec<_> = ticks.iter().filter(|tick| tick.2 == 0).collect();
        assert_eq!(majors.len(), 8);
        for major in majors {
            assert!((100.0 + major.0).fract().abs() < 1e-9);
        }
        assert_eq!(
            ruler_axis_ticks(100.0, RULER_SIZE, 300.0, 1.0, 40.0, 5).len(),
            36
        );
    }

    #[test]
    fn ruler_tick_labels_mirror_with_canvas_width() {
        assert_eq!(ruler_tick_label(120.0, false, 1000), "120");
        assert_eq!(ruler_tick_label(120.0, true, 1000), "880");
        assert_eq!(ruler_tick_label(120.4, true, 1000), "880");
        assert_eq!(ruler_tick_label(-7.0, false, 1000), "-7");
    }

    #[test]
    fn logical_ruler_rects_snap_to_device_pixels() {
        let (x, y, w, h) = logical_rect_to_device(3.0, 20.0, 1.0, 1.0, 2.0, 18.0);
        assert_eq!((x, y, w, h), (3.0, 2.0, 1.0, 1.0));

        let (x, y, w, h) = logical_rect_to_device(1.0, 1.0, 0.25, 0.25, 1.25, 0.0);
        for (actual, expected) in [(x, 0.8), (y, 0.8), (w, 0.8), (h, 0.8)] {
            assert!((actual - expected).abs() < 1e-9, "{actual} vs {expected}");
        }

        // Degenerate logical spans still produce a one-device-pixel stroke.
        let (_, _, w, h) = logical_rect_to_device(0.0, 0.0, 0.0, 0.0, 1.5, 0.0);
        assert!((w - 1.0 / 1.5).abs() < 1e-9);
        assert!((h - 1.0 / 1.5).abs() < 1e-9);
    }

    #[test]
    fn ruler_glyph_scale_keeps_corner_label_inside_box_at_fractional_hidpi() {
        assert_eq!(ruler_glyph_scale(1.0), 1);
        assert_eq!(ruler_glyph_scale(1.5), 1);
        assert_eq!(ruler_glyph_scale(1.99), 1);
        assert_eq!(ruler_glyph_scale(2.0), 2);

        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let s = ruler_glyph_scale(scale);
            let corner_inner = ((RULER_SIZE - 1.0) * scale).round() as i32;
            let px_w = 11 * s;
            let px_h = 7 * s;
            assert!(px_w <= corner_inner, "px width overflow at scale {scale}");
            assert!(px_h <= corner_inner, "px height overflow at scale {scale}");
        }
    }
}
