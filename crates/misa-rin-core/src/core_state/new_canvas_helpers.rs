//! Slider logarithmic/linear mapping helpers and New Canvas preset/preview builders.

use super::*;

pub fn format_stroke_size_label(size: f64) -> String {
    let clean = round_stroke_width(size);
    if (clean - clean.round()).abs() < 1e-6 {
        format!("{}", clean.round() as i64)
    } else {
        format!("{clean:.1}")
    }
}

pub const VIEW_ZOOM_SLIDER_MIN: f64 = 0.05;
pub const VIEW_ZOOM_SLIDER_MAX: f64 = 32.0;

/// Map canvas view zoom (`0.05..=32.0`) logarithmically into slider position (`0.0..=1.0`),
/// allocating ~68% of the slider comfort range to the frequently used `5%–400%` zone.
pub fn zoom_to_log_pos(zoom: f64) -> f64 {
    if !zoom.is_finite() {
        return 0.0;
    }
    let clamped = zoom.clamp(VIEW_ZOOM_SLIDER_MIN, VIEW_ZOOM_SLIDER_MAX);
    let t =
        (clamped / VIEW_ZOOM_SLIDER_MIN).ln() / (VIEW_ZOOM_SLIDER_MAX / VIEW_ZOOM_SLIDER_MIN).ln();
    let pos = (t.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0;
    if pos == 0.0 { 0.0 } else { pos }
}

/// Inverse of `zoom_to_log_pos`: map slider position (`0.0..=1.0`) back to canvas view zoom (`0.05..=32.0`).
pub fn log_pos_to_zoom(pos: f64) -> f64 {
    if !pos.is_finite() {
        return 1.0;
    }
    let t = pos.clamp(0.0, 1.0);
    let raw = VIEW_ZOOM_SLIDER_MIN * (VIEW_ZOOM_SLIDER_MAX / VIEW_ZOOM_SLIDER_MIN).powf(t);
    raw.clamp(VIEW_ZOOM_SLIDER_MIN, VIEW_ZOOM_SLIDER_MAX)
}

pub fn size_to_log_pos(size: f64, min: f64, max: f64) -> f64 {
    if !size.is_finite() || max <= min || min <= 0.0 {
        return 0.0;
    }
    let clamped = size.clamp(min, max);
    let t = (clamped / min).ln() / (max / min).ln();
    let pos = (t.clamp(0.0, 1.0) * 10_000.0).round() / 100.0;
    if pos == 0.0 { 0.0 } else { pos }
}

pub fn log_pos_to_size(pos: f64, min: f64, max: f64) -> f64 {
    if !pos.is_finite() || max <= min || min <= 0.0 {
        return min;
    }
    let t = pos.clamp(0.0, 100.0) / 100.0;
    let raw = min * (max / min).powf(t);
    round_stroke_width_clamped(raw, min, max)
}

pub fn int_to_linear_pos(value: u8, max_val: u8) -> f64 {
    if max_val == 0 {
        return 0.0;
    }
    let t = (value.min(max_val) as f64) / (max_val as f64);
    let pos = (t * 10_000.0).round() / 100.0;
    if pos == 0.0 { 0.0 } else { pos }
}

pub fn linear_pos_to_int(pos: f64, max_val: u8) -> u8 {
    if !pos.is_finite() {
        return 0;
    }
    let t = pos.clamp(0.0, 100.0) / 100.0;
    (t * max_val as f64).round().clamp(0.0, max_val as f64) as u8
}

pub fn ratio_to_pct(ratio: f64) -> i64 {
    if !ratio.is_finite() {
        return 0;
    }
    (ratio.clamp(0.0, 1.0) * 100.0).round() as i64
}

pub fn pct_to_ratio(pct: f64) -> f64 {
    if !pct.is_finite() {
        return 0.0;
    }
    let p = pct.clamp(0.0, 100.0).round();
    if p == 0.0 { 0.0 } else { p / 100.0 }
}

pub fn step_ratio_by_delta(current_ratio: f64, delta: f64) -> f64 {
    if !delta.is_finite() || delta == 0.0 {
        return round_ratio(current_ratio);
    }
    let delta_pct = if delta.abs() < 1.0 {
        delta * 100.0
    } else {
        delta
    };
    let next_pct = (ratio_to_pct(current_ratio) as f64 + delta_pct)
        .round()
        .clamp(0.0, 100.0);
    pct_to_ratio(next_pct)
}

pub fn _keep_argb_helper(_pixels: &[u32]) -> Vec<u8> {
    argb_to_rgba(_pixels)
}

pub(super) fn new_canvas_gcd(mut a: i64, mut b: i64) -> i64 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

pub(super) fn format_new_canvas_ratio(w: i64, h: i64) -> String {
    let w = w.max(1);
    let h = h.max(1);
    let g = new_canvas_gcd(w, h);
    let rw = w / g;
    let rh = h / g;
    if rw <= 21 && rh <= 21 {
        return format!("{rw}:{rh}");
    }
    let trim = |v: f64| -> String {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    if w >= h {
        format!("{}:1", trim(w as f64 / h as f64))
    } else {
        format!("1:{}", trim(h as f64 / w as f64))
    }
}

pub(crate) fn compute_new_canvas_preview_metrics(w: i64, h: i64) -> (f64, f64, f64, f64, String) {
    const WELL_W: f64 = 629.0;
    const WELL_H: f64 = 356.0;
    const MAX_W: f64 = 516.0;
    const MAX_H: f64 = 274.0;

    let wf = w.clamp(1, 16000) as f64;
    let hf = h.clamp(1, 16000) as f64;
    let ratio = wf / hf;
    let (draw_w, draw_h) = if ratio >= MAX_W / MAX_H {
        (MAX_W, (MAX_W / ratio).round().max(4.0))
    } else {
        ((MAX_H * ratio).round().max(4.0), MAX_H)
    };
    let x = ((WELL_W - draw_w) * 0.5).round();
    let y = (((WELL_H - 16.0) - draw_h) * 0.5).round();
    let meta = format!(
        "{} × {} · {}",
        w.clamp(1, 16000),
        h.clamp(1, 16000),
        format_new_canvas_ratio(w, h)
    );
    (x, y, draw_w, draw_h, meta)
}

pub(crate) fn match_new_canvas_preset_id(w: i64, h: i64, clip_w: i64, clip_h: i64) -> String {
    const BUILTIN: &[(&str, i64, i64)] = &[
        ("sq-1024", 1024, 1024),
        ("sq-2048", 2048, 2048),
        ("sq-4096", 4096, 4096),
        ("scr-1080", 1920, 1080),
        ("scr-1440", 2560, 1440),
        ("scr-2160", 3840, 2160),
        ("prt-a4", 2480, 3508),
        ("prt-a5", 1748, 2480),
        ("prt-b5", 2150, 3035),
        ("px-128", 128, 128),
        ("px-64", 64, 64),
        ("px-32", 32, 32),
        ("px-16", 16, 16),
        ("px-8", 8, 8),
    ];
    for &(id, pw, ph) in BUILTIN {
        if w == pw && h == ph {
            return id.to_string();
        }
    }
    if clip_w > 0 && clip_h > 0 && w == clip_w && h == clip_h {
        return "clipboard".to_string();
    }
    String::new()
}

pub(crate) fn compute_new_canvas_thumb_size(w: i64, h: i64) -> (f64, f64) {
    const MAX_W: f64 = 30.0;
    const MAX_H: f64 = 26.0;
    let wf = w.clamp(1, 16000) as f64;
    let hf = h.clamp(1, 16000) as f64;
    let ratio = wf / hf;
    if ratio >= MAX_W / MAX_H {
        (MAX_W, (MAX_W / ratio).round().max(4.0))
    } else {
        ((MAX_H * ratio).round().max(4.0), MAX_H)
    }
}

pub(crate) fn build_new_canvas_presets(
    locale: &str,
    category: &NewCanvasCategory,
    selected_id: &str,
    clip_w: i64,
    clip_h: i64,
) -> Vec<NewCanvasPresetItem> {
    let pick = |zh_hans: &str, zh_hant: &str, en: &str, ja: &str, ko: &str| -> String {
        match locale {
            "zh-Hant" => zh_hant,
            "en" => en,
            "ja" => ja,
            "ko" => ko,
            _ => zh_hans,
        }
        .to_string()
    };

    let mut out = Vec::with_capacity(15);
    let show_all = *category == NewCanvasCategory::All;

    if show_all && clip_w > 0 && clip_h > 0 {
        let (tw, th) = compute_new_canvas_thumb_size(clip_w, clip_h);
        out.push(NewCanvasPresetItem {
            id: "clipboard".to_string(),
            name: pick(
                "剪贴板",
                "剪貼簿",
                "Clipboard",
                "クリップボード",
                "클립보드",
            ),
            size_label: format!("{clip_w}×{clip_h}"),
            width: clip_w,
            height: clip_h,
            thumb_width: tw,
            thumb_height: th,
            selected: selected_id == "clipboard",
            divider_after: true,
        });
    }

    let mut push_item = |id: &str, name: String, w: i64, h: i64| {
        let (tw, th) = compute_new_canvas_thumb_size(w, h);
        out.push(NewCanvasPresetItem {
            id: id.to_string(),
            name,
            size_label: format!("{w}×{h}"),
            width: w,
            height: h,
            thumb_width: tw,
            thumb_height: th,
            selected: selected_id == id,
            divider_after: false,
        });
    };

    if show_all || *category == NewCanvasCategory::Square {
        push_item(
            "sq-1024",
            pick("标准方形", "標準方形", "Square", "正方形", "정사각형"),
            1024,
            1024,
        );
        push_item(
            "sq-2048",
            pick(
                "高清方形",
                "高畫質方形",
                "HD Square",
                "高精細正方形",
                "고화질 정사각형",
            ),
            2048,
            2048,
        );
        push_item(
            "sq-4096",
            pick(
                "超清方形",
                "超清方形",
                "4K Square",
                "4K 正方形",
                "4K 정사각형",
            ),
            4096,
            4096,
        );
    }

    if show_all || *category == NewCanvasCategory::Screen {
        push_item(
            "scr-1080",
            pick(
                "1080p 宽屏",
                "1080p 寬螢幕",
                "1080p Widescreen",
                "1080p ワイド",
                "1080p 와이드",
            ),
            1920,
            1080,
        );
        push_item(
            "scr-1440",
            pick(
                "2K 宽屏",
                "2K 寬螢幕",
                "2K Widescreen",
                "2K ワイド",
                "2K 와이드",
            ),
            2560,
            1440,
        );
        push_item(
            "scr-2160",
            pick("4K 超清", "4K 超清", "4K UHD", "4K UHD", "4K UHD"),
            3840,
            2160,
        );
    }

    if show_all || *category == NewCanvasCategory::Print {
        push_item("prt-a4", "A4".to_string(), 2480, 3508);
        push_item("prt-a5", "A5".to_string(), 1748, 2480);
        push_item("prt-b5", "B5".to_string(), 2150, 3035);
    }

    if show_all || *category == NewCanvasCategory::Pixel {
        let px_name = pick(
            "像素画布",
            "像素畫布",
            "Pixel Canvas",
            "ピクセルキャンバス",
            "픽셀 캔버스",
        );
        push_item("px-128", px_name.clone(), 128, 128);
        push_item("px-64", px_name.clone(), 64, 64);
        push_item("px-32", px_name.clone(), 32, 32);
        push_item("px-16", px_name.clone(), 16, 16);
        push_item("px-8", px_name, 8, 8);
    }

    out
}

pub(super) fn build_new_canvas_checker_png(pw: u32, ph: u32) -> Option<Vec<u8>> {
    let w = (pw.max(4) * 2).min(1080);
    let h = (ph.max(4) * 2).min(572);
    let cell: u32 = 16;
    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    for y in 0..h {
        let cy = y / cell;
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let is_border = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
            let lum = if is_border {
                0x52u8
            } else if ((x / cell) + cy) % 2 == 0 {
                0xDCu8
            } else {
                0xB4u8
            };
            rgba[idx] = lum;
            rgba[idx + 1] = lum;
            rgba[idx + 2] = lum;
            rgba[idx + 3] = 0xFF;
        }
    }
    misa_rin_formats::export::encode_png_rgba_fast(&rgba, w, h).ok()
}

impl CoreState {
    pub fn prepare_new_canvas_dialog(&mut self) {
        let mut w = (self.prefs.new_canvas_width as i64).clamp(1, 16000);
        let mut h = (self.prefs.new_canvas_height as i64).clamp(1, 16000);
        let mut bg = self.prefs.new_canvas_background_color as i64;
        let mut title = String::new();

        if self.actions.modal_prefill.active {
            if self.actions.modal_prefill.width > 0 && self.actions.modal_prefill.height > 0 {
                w = self.actions.modal_prefill.width.clamp(1, 16000);
                h = self.actions.modal_prefill.height.clamp(1, 16000);
            }
            bg = self.actions.modal_prefill.background_argb;
            title = self.actions.modal_prefill.title.clone();
        }

        // Detect clipboard bitmap dimensions (OS clipboard first, then internal pixel cache).
        let (mut clip_w, mut clip_h) = (0i64, 0i64);
        if let Ok(Some(bytes)) = bern::platform::read_clipboard_image() {
            if !bytes.is_empty() {
                if let Ok(decoded) = misa_rin_formats::export::decode_bitmap_or_svg(
                    &bytes,
                    Some(self.svg_raster_size_px as u32),
                ) {
                    if decoded.width > 0
                        && decoded.height > 0
                        && decoded.width <= 16000
                        && decoded.height <= 16000
                    {
                        clip_w = decoded.width as i64;
                        clip_h = decoded.height as i64;
                    }
                }
            }
        }
        if clip_w == 0 {
            if let Some(ref cb) = self.clipboard {
                if cb.width > 0 && cb.height > 0 && cb.width <= 16000 && cb.height <= 16000 {
                    clip_w = cb.width as i64;
                    clip_h = cb.height as i64;
                }
            }
        }

        self.new_canvas.category = NewCanvasCategory::All;
        self.new_canvas.title = title;
        self.new_canvas.width = w;
        self.new_canvas.height = h;
        self.new_canvas.background_argb = bg;
        self.new_canvas.lock_aspect = false;
        self.new_canvas_aspect_ratio = w as f64 / h as f64;
        self.new_canvas.clipboard_width = clip_w;
        self.new_canvas.clipboard_height = clip_h;
        self.sync_new_canvas_preview(true);
    }

    pub fn sync_new_canvas_preview(&mut self, rematch_preset: bool) {
        let w = self.new_canvas.width.clamp(1, 16000);
        let h = self.new_canvas.height.clamp(1, 16000);
        self.new_canvas.width = w;
        self.new_canvas.height = h;
        let (px, py, pw, ph, meta) = compute_new_canvas_preview_metrics(w, h);
        self.new_canvas.preview_x = px;
        self.new_canvas.preview_y = py;
        self.new_canvas.preview_width = pw;
        self.new_canvas.preview_height = ph;
        self.new_canvas.preview_meta = meta;
        if rematch_preset {
            self.new_canvas.selected_preset_id = match_new_canvas_preset_id(
                w,
                h,
                self.new_canvas.clipboard_width,
                self.new_canvas.clipboard_height,
            );
        }
        self.ensure_new_canvas_checker_preview();
    }

    pub fn ensure_new_canvas_checker_preview(&mut self) {
        if self.new_canvas.background_argb != 0
            && !self.new_canvas.checker_preview_url.url.is_empty()
        {
            return;
        }
        let key = (
            self.new_canvas.preview_width.round().max(4.0) as u32,
            self.new_canvas.preview_height.round().max(4.0) as u32,
        );
        if self.new_canvas_checker_key == key && !self.new_canvas.checker_preview_url.url.is_empty()
        {
            return;
        }
        if let Some(png) = build_new_canvas_checker_png(key.0, key.1) {
            self.new_canvas.checker_preview_url =
                crate::mem_images::put_png("new_canvas/checker", png);
            self.new_canvas_checker_key = key;
        }
    }
}
