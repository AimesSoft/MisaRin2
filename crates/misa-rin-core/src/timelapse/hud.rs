//! 纯 Rust 零外部依赖作画过程（Timelapse）极简 HUD 合成渲染器。
//!
//! 负责将录制轨道 1（纯净画布帧）与轨道 2（图层栈快照、32×32 迷你缩略图、操作事件流）
//! 按用户配置的画幅（原画幅 / 16:9 / 9:16）与 HUD 布局（外置留白侧栏 / 悬浮叠画 / 四角）
//! 动态合成为最终预览帧或导出视频帧，保证五端视觉像素级一致。

mod raster;

use std::collections::HashMap;

use self::raster::{
    blit_hud_text, blit_scaled_alpha, blit_scaled_bilinear, draw_mini_checkerboard,
    draw_rect_border, fill_rect_alpha, fill_rounded_rect_alpha, fit_rect_centered,
};

use misa_rin_creative::text_engine::{CanvasTextData, TextEngine};
use misa_rin_formats::timelapse::{
    TimelapseActionCategory, TimelapseActionEvent, TimelapseLayerChangeKind, TimelapseLayerSummary,
};
use misa_rin_protocol::misarin::{
    TimelapseActionHudPosition, TimelapseAspectRatio, TimelapseLayerHudLayout,
    TimelapseLayerHudPosition, TimelapseLayerHudScope, TimelapseResolution,
};

/// 导出与实时预览共享的构图与 HUD 配置。
#[derive(Debug, Clone, PartialEq)]
pub struct TimelapseRenderConfig {
    pub export_resolution: TimelapseResolution,
    pub aspect_ratio: TimelapseAspectRatio,
    pub layer_hud_position: TimelapseLayerHudPosition,
    pub layer_hud_layout: TimelapseLayerHudLayout,
    pub layer_hud_scope: TimelapseLayerHudScope,
    pub layer_hud_opacity: f64,
    pub action_hud_position: TimelapseActionHudPosition,
    /// 当前应用界面语言区域（`zh-Hans` / `zh-Hant` / `en` / `ja` / `ko`），
    /// 用于自动匹配系统 UI 字体与 HUD 本地化标签。
    pub locale: String,
}

impl Default for TimelapseRenderConfig {
    fn default() -> Self {
        Self {
            export_resolution: TimelapseResolution::P1080,
            aspect_ratio: TimelapseAspectRatio::Original,
            layer_hud_position: TimelapseLayerHudPosition::Right,
            layer_hud_layout: TimelapseLayerHudLayout::Overlay,
            layer_hud_scope: TimelapseLayerHudScope::Focused,
            layer_hud_opacity: 0.78,
            action_hud_position: TimelapseActionHudPosition::BottomLeft,
            locale: "zh-Hans".to_string(),
        }
    }
}

/// 某一播放时刻重建好的完整 HUD 状态（已做高频合并与缩略图累积）。
#[derive(Debug, Clone, Default)]
pub struct TimelapseHudFrameState {
    /// 当前帧图层栈（自底向上顺序与 `LiveDocument::layers` 一致；渲染时自顶向下展示）。
    pub layers: Vec<TimelapseLayerSummary>,
    /// 各图层最近一次更新的 `32×32` 迷你直通 RGBA 缩略图。
    pub thumbs: HashMap<String, (u16, u16, Vec<u8>)>,
    /// 最近 1–3 条合并后的角落操作事件（最新在末尾），附带“距今经过的帧数”用于淡出衰减。
    pub recent_actions: Vec<(TimelapseActionEvent, u32)>,
}

/// 栅格化后的 HUD 文本位图，附带精确可见墨水包围盒（供像素级居中与胶囊自适应宽度）。
#[derive(Clone)]
struct CachedHudText {
    width: u32,
    height: u32,
    ink_x0: i32,
    ink_y0: i32,
    ink_w: i32,
    ink_h: i32,
    pixels: Vec<u8>,
}

/// 轻量文本位图缓存：导出几百上千帧时同一图层名/标签只需光栅化一次，并固定使用当前系统 UI 字体。
#[derive(Default)]
pub struct HudTextCache {
    system_font_by_locale: HashMap<String, String>,
    entries: HashMap<(String, String, u16, [u8; 4], bool), Option<CachedHudText>>,
}

impl HudTextCache {
    fn resolve_system_font(&mut self, engine: &TextEngine, locale: &str) -> String {
        if let Some(cached) = self.system_font_by_locale.get(locale) {
            return cached.clone();
        }
        let resolved = engine.system_ui_font_family(locale);
        self.system_font_by_locale
            .insert(locale.to_string(), resolved.clone());
        resolved
    }

    fn rasterize_cached(
        &mut self,
        engine: &mut TextEngine,
        locale: &str,
        text: &str,
        font_size: f32,
        color: [u8; 4],
        bold: bool,
    ) -> Option<CachedHudText> {
        if text.trim().is_empty() {
            return None;
        }
        let font_family = self.resolve_system_font(engine, locale);
        let key = (
            font_family.clone(),
            text.to_string(),
            (font_size * 10.0).round().clamp(60.0, 2000.0) as u16,
            color,
            bold,
        );
        if self.entries.len() > 512 && !self.entries.contains_key(&key) {
            self.entries.clear();
        }
        self.entries
            .entry(key)
            .or_insert_with(|| {
                let mut data = CanvasTextData::default();
                data.text = text.to_string();
                data.font_family = font_family;
                data.font_size = font_size;
                data.color = color;
                data.bold = bold;
                data.line_height = 1.15;
                data.antialias = true;
                let bmp = engine
                    .rasterize(&data)
                    .ok()
                    .filter(|b| b.width > 0 && b.height > 0)?;
                let (ink_x0, ink_y0, ink_w, ink_h) =
                    measure_ink_bounds(&bmp.pixels, bmp.width, bmp.height);
                Some(CachedHudText {
                    width: bmp.width,
                    height: bmp.height,
                    ink_x0,
                    ink_y0,
                    ink_w,
                    ink_h,
                    pixels: bmp.pixels,
                })
            })
            .clone()
    }

    /// 光栅化并自动在 `max_w` 像素内做字符级省略号截断（`…`），杜绝半字腰斩。
    fn rasterize_fitting(
        &mut self,
        engine: &mut TextEngine,
        locale: &str,
        text: &str,
        font_size: f32,
        color: [u8; 4],
        bold: bool,
        max_w: i32,
    ) -> Option<CachedHudText> {
        let full = self.rasterize_cached(engine, locale, text, font_size, color, bold)?;
        if max_w <= 0 || full.ink_w <= max_w {
            return Some(full);
        }
        let chars: Vec<char> = text.chars().collect();
        if chars.len() <= 1 {
            return Some(full);
        }
        let mut lo = 1usize;
        let mut hi = chars.len() - 1;
        let mut best: Option<CachedHudText> = None;
        while lo <= hi {
            let mid = (lo + hi) / 2;
            let mut candidate: String = chars[..mid].iter().collect();
            while candidate.ends_with(' ') && candidate.len() > 1 {
                candidate.pop();
            }
            candidate.push('…');
            if let Some(bmp) =
                self.rasterize_cached(engine, locale, &candidate, font_size, color, bold)
            {
                if bmp.ink_w <= max_w {
                    best = Some(bmp);
                    lo = mid + 1;
                } else if mid == 0 {
                    break;
                } else {
                    hi = mid - 1;
                }
            } else {
                break;
            }
        }
        best.or_else(|| self.rasterize_cached(engine, locale, "…", font_size, color, bold))
            .or(Some(full))
    }
}

fn measure_ink_bounds(pixels: &[u8], w: u32, h: u32) -> (i32, i32, i32, i32) {
    let mut min_x = w as i32;
    let mut min_y = h as i32;
    let mut max_x = -1i32;
    let mut max_y = -1i32;
    for y in 0..h as i32 {
        let row = (y as usize) * (w as usize);
        for x in 0..w as i32 {
            let a = pixels[(row + x as usize) * 4 + 3];
            if a > 0 {
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x > max_x {
                    max_x = x;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
    }
    if max_x >= min_x && max_y >= min_y {
        (min_x, min_y, max_x - min_x + 1, max_y - min_y + 1)
    } else {
        (0, 0, w as i32, h as i32)
    }
}

/// 计算目标导出/预览输出帧尺寸（强制偶数宽高，满足 H.264 4:2:0 编码要求）。
pub fn compute_output_dimensions(
    src_w: u32,
    src_h: u32,
    resolution: TimelapseResolution,
    aspect: TimelapseAspectRatio,
    max_preview_edge: Option<u32>,
) -> (u32, u32) {
    let long_edge = match resolution {
        TimelapseResolution::P720 => 1280u32,
        TimelapseResolution::P1080 => 1920u32,
        TimelapseResolution::K2 => 2560u32,
    };
    let cap = max_preview_edge.map_or(long_edge, |m| long_edge.min(m));
    let (mut ow, mut oh) = match aspect {
        TimelapseAspectRatio::Original => {
            let sw = src_w.max(2);
            let sh = src_h.max(2);
            let s_long = sw.max(sh);
            if s_long <= cap {
                (sw, sh)
            } else {
                let scale = cap as f64 / s_long as f64;
                (
                    ((sw as f64 * scale).round() as u32).max(2),
                    ((sh as f64 * scale).round() as u32).max(2),
                )
            }
        }
        TimelapseAspectRatio::Landscape16x9 => {
            let w = cap;
            let h = ((cap as f64 * 9.0 / 16.0).round() as u32).max(2);
            (w, h)
        }
        TimelapseAspectRatio::Portrait9x16 => {
            let h = cap;
            let w = ((cap as f64 * 9.0 / 16.0).round() as u32).max(2);
            (w, h)
        }
    };
    if ow % 2 != 0 {
        ow += 1;
    }
    if oh % 2 != 0 {
        oh += 1;
    }
    (ow.max(2), oh.max(2))
}

/// 将源画布 RGBA 帧与可配置极简图层 HUD、角落操作提示 HUD 合成为目标 RGBA8 输出帧。
#[allow(clippy::too_many_arguments)]
pub fn compose_timelapse_output_frame(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    out_w: u32,
    out_h: u32,
    config: &TimelapseRenderConfig,
    hud_state: &TimelapseHudFrameState,
    text_engine: &mut TextEngine,
    text_cache: &mut HudTextCache,
) -> Vec<u8> {
    let ow = out_w as usize;
    let oh = out_h as usize;
    let mut out = vec![0u8; ow * oh * 4];
    // 暗房背景底色 `#121316`
    for px in out.chunks_exact_mut(4) {
        px[0] = 18;
        px[1] = 19;
        px[2] = 22;
        px[3] = 255;
    }

    let scale_unit = (out_w.min(out_h) as f32 / 720.0).clamp(0.55, 2.2);
    let sidecar_active = config.layer_hud_layout == TimelapseLayerHudLayout::AutoSidecar
        && matches!(
            config.layer_hud_position,
            TimelapseLayerHudPosition::Left | TimelapseLayerHudPosition::Right
        )
        && !hud_state.layers.is_empty();

    let sidecar_w = if sidecar_active {
        ((out_w as f32 * 0.20).round() as u32)
            .clamp((168.0 * scale_unit) as u32, (320.0 * scale_unit) as u32)
            .min(out_w / 3)
    } else {
        0
    };

    // 计算画布放置区域（外置侧栏模式下画布自动让出侧栏空间，零遮挡主体画面）
    let (avail_x, avail_y, avail_w, avail_h) = match (sidecar_active, &config.layer_hud_position) {
        (true, TimelapseLayerHudPosition::Left) => (sidecar_w, 0, out_w - sidecar_w, out_h),
        (true, TimelapseLayerHudPosition::Right) => (0, 0, out_w - sidecar_w, out_h),
        _ => (0, 0, out_w, out_h),
    };

    let (dst_x, dst_y, dst_w, dst_h) =
        fit_rect_centered(src_w, src_h, avail_x, avail_y, avail_w, avail_h);
    blit_scaled_bilinear(
        src_rgba, src_w, src_h, &mut out, out_w, out_h, dst_x, dst_y, dst_w, dst_h,
    );

    // 侧栏与画布区域间的极细分割线
    if sidecar_active {
        let div_x = if config.layer_hud_position == TimelapseLayerHudPosition::Left {
            sidecar_w.saturating_sub(1)
        } else {
            out_w.saturating_sub(sidecar_w)
        };
        fill_rect_alpha(
            &mut out,
            out_w,
            out_h,
            div_x as i32,
            0,
            1,
            out_h as i32,
            [255, 255, 255, 26],
        );
    }

    // 1. 绘制极简图层列表 HUD（返回其占用区域供操作提示 HUD 自动避让）
    let layer_hud_rect = if config.layer_hud_position != TimelapseLayerHudPosition::Off
        && !hud_state.layers.is_empty()
    {
        draw_layer_hud(
            &mut out,
            out_w,
            out_h,
            sidecar_active,
            sidecar_w,
            scale_unit,
            config,
            hud_state,
            text_engine,
            text_cache,
        )
    } else {
        None
    };

    // 2. 绘制角落操作提示 HUD（自动按真实字宽贴合胶囊并避让图层 HUD 区域）
    if config.action_hud_position != TimelapseActionHudPosition::Off
        && !hud_state.recent_actions.is_empty()
    {
        draw_action_hud(
            &mut out,
            out_w,
            out_h,
            avail_x,
            avail_w,
            sidecar_active,
            layer_hud_rect,
            scale_unit,
            config,
            hud_state,
            text_engine,
            text_cache,
        );
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn draw_layer_hud(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    sidecar_active: bool,
    sidecar_w: u32,
    su: f32,
    config: &TimelapseRenderConfig,
    hud_state: &TimelapseHudFrameState,
    text_engine: &mut TextEngine,
    text_cache: &mut HudTextCache,
) -> Option<(i32, i32, i32, i32)> {
    let locale = config.locale.as_str();
    let margin = (14.0 * su).round() as i32;
    let pad = if sidecar_active {
        (10.0 * su).round() as i32
    } else {
        (8.0 * su).round() as i32
    };
    let row_h = if sidecar_active {
        (36.0 * su).round() as i32
    } else {
        (28.0 * su).round() as i32
    };
    let row_gap = if sidecar_active {
        (4.0 * su).round() as i32
    } else {
        (3.0 * su).round() as i32
    };
    let header_h = if sidecar_active {
        (24.0 * su).round() as i32
    } else {
        (20.0 * su).round() as i32
    };
    let thumb_sz = if sidecar_active {
        (24.0 * su).round().max(14.0) as i32
    } else {
        (18.0 * su).round().max(12.0) as i32
    };
    let alpha_scale = config.layer_hud_opacity.clamp(0.2, 1.0) as f32;

    // 视觉上图层栈自顶向下展示（反转存储顺序）
    let mut display_layers: Vec<&TimelapseLayerSummary> = hud_state.layers.iter().rev().collect();

    // 决定显示的最大行数
    let is_corner = matches!(
        config.layer_hud_position,
        TimelapseLayerHudPosition::TopLeft
            | TimelapseLayerHudPosition::TopRight
            | TimelapseLayerHudPosition::BottomLeft
            | TimelapseLayerHudPosition::BottomRight
    );
    let max_rows = if sidecar_active {
        (((out_h as i32 - margin * 2 - header_h - pad * 2) / (row_h + row_gap)).max(3)) as usize
    } else if is_corner || config.layer_hud_scope == TimelapseLayerHudScope::Focused {
        6usize
    } else {
        (((out_h as i32 * 70 / 100 - header_h - pad * 2) / (row_h + row_gap)).max(4)) as usize
    };

    if config.layer_hud_scope == TimelapseLayerHudScope::Focused && display_layers.len() > max_rows
    {
        let active_idx = display_layers.iter().position(|l| l.is_active).unwrap_or(0);
        let half = max_rows / 2;
        let start = active_idx
            .saturating_sub(half)
            .min(display_layers.len().saturating_sub(max_rows));
        display_layers = display_layers[start..start + max_rows].to_vec();
    } else if display_layers.len() > max_rows {
        display_layers.truncate(max_rows);
    }

    let panel_w = if sidecar_active {
        sidecar_w as i32
    } else {
        ((out_w as f32 * 0.17).round() as i32)
            .clamp((168.0 * su) as i32, (236.0 * su) as i32)
            .min(out_w as i32 - margin * 2)
    };
    let content_h = header_h
        + pad * 2
        + (display_layers.len() as i32) * row_h
        + (display_layers.len().saturating_sub(1) as i32) * row_gap;
    let panel_h = if sidecar_active {
        out_h as i32
    } else {
        content_h.min(out_h as i32 - margin * 2)
    };

    let (panel_x, panel_y) = if sidecar_active {
        if config.layer_hud_position == TimelapseLayerHudPosition::Left {
            (0, 0)
        } else {
            (out_w as i32 - panel_w, 0)
        }
    } else {
        match config.layer_hud_position {
            TimelapseLayerHudPosition::Left => (margin, (out_h as i32 - panel_h) / 2),
            TimelapseLayerHudPosition::Right => (
                out_w as i32 - panel_w - margin,
                (out_h as i32 - panel_h) / 2,
            ),
            TimelapseLayerHudPosition::TopLeft => (margin, margin),
            TimelapseLayerHudPosition::TopRight => (out_w as i32 - panel_w - margin, margin),
            TimelapseLayerHudPosition::BottomLeft => (margin, out_h as i32 - panel_h - margin),
            TimelapseLayerHudPosition::BottomRight => (
                out_w as i32 - panel_w - margin,
                out_h as i32 - panel_h - margin,
            ),
            TimelapseLayerHudPosition::Off => return None,
        }
    };

    // 面板背景与 1px 细腻描边（悬浮模式采用更稳重的暗房半透明层，确保文字对比度清晰）
    let bg_a = if sidecar_active {
        245u8
    } else {
        (192.0 * alpha_scale).round().clamp(52.0, 232.0) as u8
    };
    if sidecar_active {
        fill_rect_alpha(
            out,
            out_w,
            out_h,
            panel_x,
            panel_y,
            panel_w,
            panel_h,
            [20, 21, 25, bg_a],
        );
    } else {
        fill_rounded_rect_alpha(
            out,
            out_w,
            out_h,
            panel_x,
            panel_y,
            panel_w,
            panel_h,
            (8.0 * su).round(),
            [18, 19, 24, bg_a],
            Some([255, 255, 255, (32.0 * alpha_scale) as u8]),
        );
    }

    // 极简顶栏标题（跟随应用语言区域）
    let header_title = localized_layers_header(locale, hud_state.layers.len());
    let header_font = if sidecar_active {
        (11.0 * su).max(10.0)
    } else {
        (10.5 * su).max(9.5)
    };
    let header_box_h = (header_h - (4.0 * su) as i32).max(12);
    if let Some(bmp) = text_cache.rasterize_fitting(
        text_engine,
        locale,
        &header_title,
        header_font,
        [
            184,
            190,
            204,
            (238.0 * alpha_scale).clamp(110.0, 245.0) as u8,
        ],
        true,
        (panel_w - pad * 2).max(16),
    ) {
        let ty = panel_y + pad + (header_box_h - bmp.ink_h) / 2;
        blit_hud_text(
            out,
            out_w,
            out_h,
            &bmp,
            panel_x + pad,
            ty,
            panel_x + panel_w - pad,
        );
    }

    let mut y = panel_y + pad + header_h;
    let inner_w = panel_w - pad * 2;
    for layer in display_layers {
        if y + row_h > panel_y + panel_h - pad / 2 {
            break;
        }
        let row_x = panel_x + pad;
        let clip_indent = if layer.clipping_mask {
            (14.0 * su).round() as i32
        } else {
            0
        };

        // 根据变化类型和激活态决定行底色与左侧强调条
        let (row_bg, accent_bar) = match layer.change_kind {
            TimelapseLayerChangeKind::Created => (
                [42, 118, 86, (125.0 * alpha_scale) as u8],
                Some([74, 222, 148, 255]),
            ),
            TimelapseLayerChangeKind::Merged => (
                [135, 96, 36, (125.0 * alpha_scale) as u8],
                Some([245, 178, 66, 255]),
            ),
            TimelapseLayerChangeKind::BlendMode
            | TimelapseLayerChangeKind::Opacity
            | TimelapseLayerChangeKind::Clipping => (
                [48, 76, 130, (125.0 * alpha_scale) as u8],
                Some([110, 174, 255, 255]),
            ),
            _ if layer.is_active => (
                [255, 255, 255, (30.0 * alpha_scale) as u8],
                Some([124, 178, 255, 255]),
            ),
            _ => ([255, 255, 255, (12.0 * alpha_scale) as u8], None),
        };

        fill_rounded_rect_alpha(
            out,
            out_w,
            out_h,
            row_x + clip_indent,
            y,
            (inner_w - clip_indent).max(20),
            row_h,
            (5.0 * su).round(),
            row_bg,
            if layer.is_active {
                Some([124, 178, 255, (125.0 * alpha_scale) as u8])
            } else {
                None
            },
        );

        // 剪贴蒙版连线 `↳`（清晰表达层级从属变化关系）
        if layer.clipping_mask {
            let lx = row_x + (4.0 * su).round() as i32;
            let ly = y + (8.0 * su).round() as i32;
            let mid_y = y + row_h / 2;
            let line_col = [156, 190, 248, (210.0 * alpha_scale) as u8];
            fill_rect_alpha(out, out_w, out_h, lx, ly, 1, (mid_y - ly).max(2), line_col);
            fill_rect_alpha(
                out,
                out_w,
                out_h,
                lx,
                mid_y,
                (clip_indent - (6.0 * su) as i32).max(4),
                1,
                line_col,
            );
        }

        // 左侧 2px 强调色竖条
        if let Some(bar_col) = accent_bar {
            fill_rect_alpha(
                out,
                out_w,
                out_h,
                row_x + clip_indent,
                y + (4.0 * su) as i32,
                (2.5 * su).round().max(2.0) as i32,
                (row_h - (8.0 * su) as i32).max(6),
                bar_col,
            );
        }

        // 迷你缩略图（亮棋盘底 + 32×32 图层小图）
        let tx = row_x + clip_indent + (6.0 * su).round() as i32;
        let ty = y + (row_h - thumb_sz) / 2;
        let vis_mul = if layer.visible { 1.0f32 } else { 0.48f32 };
        draw_mini_checkerboard(
            out,
            out_w,
            out_h,
            tx,
            ty,
            thumb_sz,
            (alpha_scale * vis_mul * 220.0) as u8,
        );
        if let Some((tw, th, rgba)) = hud_state.thumbs.get(&layer.id) {
            blit_scaled_alpha(
                rgba,
                *tw as u32,
                *th as u32,
                out,
                out_w,
                out_h,
                tx,
                ty,
                thumb_sz as u32,
                thumb_sz as u32,
                alpha_scale * vis_mul,
            );
        } else if layer.is_3d {
            fill_rect_alpha(
                out,
                out_w,
                out_h,
                tx + 3,
                ty + 3,
                thumb_sz - 6,
                thumb_sz - 6,
                [95, 160, 255, 180],
            );
        } else if layer.is_text {
            fill_rect_alpha(
                out,
                out_w,
                out_h,
                tx + 4,
                ty + 4,
                thumb_sz - 8,
                2,
                [235, 238, 244, 210],
            );
        }
        draw_rect_border(
            out,
            out_w,
            out_h,
            tx,
            ty,
            thumb_sz,
            thumb_sz,
            [255, 255, 255, (52.0 * alpha_scale) as u8],
        );

        // 右侧紧凑属性胶囊（先按系统字体真实光栅化，再按真实墨水宽高绘制胶囊并双轴居中）
        let op_pct = (layer.opacity * 100.0).round().clamp(0.0, 100.0) as i32;
        let blend_short = short_blend_label_for_locale(&layer.blend_mode, locale);
        let badge_text = if !layer.visible {
            localized_hidden_label(locale).to_string()
        } else if blend_short.is_empty() && op_pct >= 100 {
            String::new()
        } else if blend_short.is_empty() {
            format!("{op_pct}%")
        } else if op_pct >= 100 {
            blend_short.to_string()
        } else {
            format!("{blend_short} {op_pct}%")
        };

        let badge_font = if sidecar_active {
            (10.0 * su).max(9.5)
        } else {
            (9.5 * su).max(9.0)
        };
        let name_font = if sidecar_active {
            (12.0 * su).max(10.5)
        } else {
            (11.0 * su).max(10.0)
        };
        let text_x = tx + thumb_sz + (7.0 * su).round() as i32;
        let right_edge = row_x + inner_w - (6.0 * su).round() as i32;
        let min_name_w = (36.0 * su).round() as i32;
        let badge_gap = (6.0 * su).round() as i32;

        let name_max_w = if badge_text.is_empty() {
            (right_edge - text_x).max(20)
        } else {
            let badge_pad_x = (5.5 * su).round().max(4.0) as i32;
            let badge_pad_y = (3.0 * su).round().max(2.0) as i32;
            let max_badge_w = (right_edge - text_x - min_name_w - badge_gap).max(28);
            let badge_col = if layer.visible {
                [
                    242,
                    245,
                    252,
                    (245.0 * alpha_scale).clamp(150.0, 250.0) as u8,
                ]
            } else {
                [
                    198,
                    204,
                    216,
                    (220.0 * alpha_scale).clamp(135.0, 230.0) as u8,
                ]
            };
            if let Some(badge_bmp) = text_cache.rasterize_fitting(
                text_engine,
                locale,
                &badge_text,
                badge_font,
                badge_col,
                false,
                (max_badge_w - badge_pad_x * 2).max(12),
            ) {
                let badge_w = (badge_bmp.ink_w + badge_pad_x * 2).min(max_badge_w);
                let bh = (badge_bmp.ink_h + badge_pad_y * 2)
                    .max((16.0 * su).round() as i32)
                    .min(row_h - (4.0 * su).round().max(2.0) as i32);
                let bx = right_edge - badge_w;
                let by = y + (row_h - bh) / 2;
                let badge_bg = if matches!(
                    layer.change_kind,
                    TimelapseLayerChangeKind::BlendMode | TimelapseLayerChangeKind::Opacity
                ) {
                    [
                        78,
                        142,
                        246,
                        (205.0 * alpha_scale).clamp(120.0, 225.0) as u8,
                    ]
                } else {
                    [255, 255, 255, (32.0 * alpha_scale).clamp(18.0, 44.0) as u8]
                };
                fill_rounded_rect_alpha(
                    out,
                    out_w,
                    out_h,
                    bx,
                    by,
                    badge_w,
                    bh,
                    (3.5 * su).round(),
                    badge_bg,
                    None,
                );
                let btx = bx + (badge_w - badge_bmp.ink_w) / 2;
                let bty = by + (bh - badge_bmp.ink_h) / 2;
                blit_hud_text(out, out_w, out_h, &badge_bmp, btx, bty, bx + badge_w - 1);
                (bx - text_x - badge_gap).max(20)
            } else {
                (right_edge - text_x).max(20)
            }
        };

        // 图层名称（真实墨水包围盒垂直居中 + 超长自动 `…` 截断）
        let name_col = if layer.visible {
            [
                244,
                246,
                250,
                (250.0 * alpha_scale).clamp(160.0, 255.0) as u8,
            ]
        } else {
            [
                184,
                190,
                202,
                (220.0 * alpha_scale).clamp(135.0, 230.0) as u8,
            ]
        };
        if let Some(name_bmp) = text_cache.rasterize_fitting(
            text_engine,
            locale,
            &layer.name,
            name_font,
            name_col,
            layer.is_active,
            name_max_w,
        ) {
            let nty = y + (row_h - name_bmp.ink_h) / 2;
            blit_hud_text(
                out,
                out_w,
                out_h,
                &name_bmp,
                text_x,
                nty,
                text_x + name_max_w,
            );
        }

        y += row_h + row_gap;
    }

    Some((panel_x, panel_y, panel_w, panel_h))
}

#[allow(clippy::too_many_arguments)]
fn draw_action_hud(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    avail_x: u32,
    avail_w: u32,
    sidecar_active: bool,
    layer_hud_rect: Option<(i32, i32, i32, i32)>,
    su: f32,
    config: &TimelapseRenderConfig,
    hud_state: &TimelapseHudFrameState,
    text_engine: &mut TextEngine,
    text_cache: &mut HudTextCache,
) {
    let locale = config.locale.as_str();
    let margin = (14.0 * su).round() as i32;
    let gap_hud = (10.0 * su).round() as i32;
    let min_pill_h = (28.0 * su).round() as i32;
    let pill_gap = (6.0 * su).round() as i32;
    let dot_sz = (9.0 * su).round().max(7.0) as i32;
    let dot_gap = (8.0 * su).round() as i32;
    let pad_x = (11.0 * su).round() as i32;
    let pad_y = (6.0 * su).round().max(4.0) as i32;
    let action_font = (12.0 * su).max(10.5);

    let items = &hud_state.recent_actions;
    let count = items.len().min(3);
    if count == 0 {
        return;
    }
    let slice = &items[items.len() - count..];
    let is_bottom = matches!(
        config.action_hud_position,
        TimelapseActionHudPosition::BottomLeft | TimelapseActionHudPosition::BottomRight
    );
    let is_right = matches!(
        config.action_hud_position,
        TimelapseActionHudPosition::BottomRight | TimelapseActionHudPosition::TopRight
    );

    let mut base_left = avail_x as i32 + margin;
    let mut base_right = (avail_x + avail_w) as i32 - margin;

    // 当图层 HUD 与操作提示 HUD 在悬浮模式下占据同一侧且垂直区域重叠时，自动水平让出图层 HUD 宽度
    if !sidecar_active && let Some((lx, ly, lw, lh)) = layer_hud_rect {
        let est_stack_h = (count as i32) * min_pill_h + (count.saturating_sub(1) as i32) * pill_gap;
        let stack_y0 = if is_bottom {
            out_h as i32 - margin - est_stack_h
        } else {
            margin
        };
        let stack_y1 = stack_y0 + est_stack_h;
        let v_overlap = stack_y0 < ly + lh + gap_hud && stack_y1 > ly - gap_hud;
        if v_overlap {
            if !is_right && lx < base_left + (180.0 * su) as i32 && lx + lw > base_left {
                base_left = (lx + lw + gap_hud).min(out_w as i32 - margin - (120.0 * su) as i32);
            } else if is_right && lx < base_right && lx + lw > base_right - (180.0 * su) as i32 {
                base_right = (lx - gap_hud).max(margin + (120.0 * su) as i32);
            }
        }
    }

    let max_avail_span = (base_right - base_left).max((120.0 * su) as i32);
    let max_pill_w = ((avail_w as f32 * 0.44).round() as i32)
        .clamp((160.0 * su) as i32, (360.0 * su) as i32)
        .min(max_avail_span);
    let max_text_w = (max_pill_w - pad_x * 2 - dot_sz - dot_gap).max(24);

    // 预光栅化每条胶囊的真实文本尺寸，避免用字符数估算导致右侧大块空洞或截断
    let mut rendered: Vec<(f32, &TimelapseActionEvent, CachedHudText, i32, i32)> =
        Vec::with_capacity(count);
    for (idx, (evt, age_frames)) in slice.iter().enumerate() {
        let recency = if idx + 1 == count {
            1.0f32
        } else if idx + 2 == count {
            0.84f32
        } else {
            0.66f32
        };
        let age_fade = (1.0 - (*age_frames as f32 / 120.0)).clamp(0.68, 1.0);
        let alpha = (recency * age_fade).clamp(0.55, 1.0);

        let label = if evt.detail.is_empty() {
            evt.title.clone()
        } else {
            format!("{} · {}", evt.title, evt.detail)
        };
        let text_col = [244, 246, 250, (250.0 * alpha).clamp(150.0, 255.0) as u8];
        if let Some(bmp) = text_cache.rasterize_fitting(
            text_engine,
            locale,
            &label,
            action_font,
            text_col,
            idx + 1 == count,
            max_text_w,
        ) {
            let pill_w = (pad_x * 2 + dot_sz + dot_gap + bmp.ink_w).min(max_pill_w);
            let pill_h = (bmp.ink_h + pad_y * 2).max(min_pill_h);
            rendered.push((alpha, evt, bmp, pill_w, pill_h));
        }
    }

    let mut cursor_y = if is_bottom {
        out_h as i32 - margin
    } else {
        margin
    };

    if is_bottom {
        for (alpha, evt, bmp, pill_w, pill_h) in rendered.into_iter().rev() {
            let py = cursor_y - pill_h;
            let px = if is_right {
                base_right - pill_w
            } else {
                base_left
            };
            draw_action_pill(
                out, out_w, out_h, px, py, pill_w, pill_h, pad_x, dot_sz, dot_gap, su, alpha, evt,
                &bmp,
            );
            cursor_y = py - pill_gap;
        }
    } else {
        for (alpha, evt, bmp, pill_w, pill_h) in rendered {
            let py = cursor_y;
            let px = if is_right {
                base_right - pill_w
            } else {
                base_left
            };
            draw_action_pill(
                out, out_w, out_h, px, py, pill_w, pill_h, pad_x, dot_sz, dot_gap, su, alpha, evt,
                &bmp,
            );
            cursor_y = py + pill_h + pill_gap;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_action_pill(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    px: i32,
    py: i32,
    pill_w: i32,
    pill_h: i32,
    pad_x: i32,
    dot_sz: i32,
    dot_gap: i32,
    su: f32,
    alpha: f32,
    evt: &TimelapseActionEvent,
    bmp: &CachedHudText,
) {
    fill_rounded_rect_alpha(
        out,
        out_w,
        out_h,
        px,
        py,
        pill_w,
        pill_h,
        (6.0 * su).round(),
        [18, 20, 25, (218.0 * alpha).clamp(125.0, 235.0) as u8],
        Some([255, 255, 255, (42.0 * alpha) as u8]),
    );

    let dot_rgba = if let Some(argb) = evt.color_argb {
        [
            ((argb >> 16) & 0xff) as u8,
            ((argb >> 8) & 0xff) as u8,
            (argb & 0xff) as u8,
            (255.0 * alpha) as u8,
        ]
    } else {
        let [r, g, b] = category_accent_rgb(evt.category);
        [r, g, b, (245.0 * alpha) as u8]
    };
    let dx = px + pad_x;
    let dy = py + (pill_h - dot_sz) / 2;
    fill_rounded_rect_alpha(
        out,
        out_w,
        out_h,
        dx,
        dy,
        dot_sz,
        dot_sz,
        (dot_sz as f32) * 0.5,
        dot_rgba,
        Some([255, 255, 255, (145.0 * alpha) as u8]),
    );

    let tx = dx + dot_sz + dot_gap;
    let ty = py + (pill_h - bmp.ink_h) / 2;
    blit_hud_text(out, out_w, out_h, bmp, tx, ty, px + pill_w - pad_x + 1);
}

fn localized_layers_header(locale: &str, count: usize) -> String {
    match locale {
        "zh-Hant" => format!("圖層 · {count}"),
        "en" => format!("LAYERS · {count}"),
        "ja" => format!("レイヤー · {count}"),
        "ko" => format!("레이어 · {count}"),
        _ => format!("图层 · {count}"),
    }
}

fn localized_hidden_label(locale: &str) -> &'static str {
    match locale {
        "zh-Hant" => "隱藏",
        "en" => "Hidden",
        "ja" => "非表示",
        "ko" => "숨김",
        _ => "隐藏",
    }
}

fn short_blend_label_for_locale(mode: &str, locale: &str) -> &'static str {
    match locale {
        "zh-Hant" => match mode {
            "Normal" | "normal" => "",
            "Multiply" => "色彩增值",
            "Screen" => "濾色",
            "Overlay" => "覆蓋",
            "SoftLight" => "柔光",
            "HardLight" => "實光",
            "Darken" => "變暗",
            "Lighten" => "變亮",
            "ColorDodge" => "加亮顏色",
            "ColorBurn" => "加深顏色",
            "LinearDodge" | "Add" => "線性加亮",
            "LinearBurn" => "線性加深",
            "Difference" => "差異化",
            "Exclusion" => "排除",
            "Hue" => "色相",
            "Saturation" => "飽和度",
            "Color" => "顏色",
            "Luminosity" => "明度",
            _ => "",
        },
        "en" => match mode {
            "Normal" | "normal" => "",
            "Multiply" => "Multiply",
            "Screen" => "Screen",
            "Overlay" => "Overlay",
            "SoftLight" => "Soft Light",
            "HardLight" => "Hard Light",
            "Darken" => "Darken",
            "Lighten" => "Lighten",
            "ColorDodge" => "Dodge",
            "ColorBurn" => "Burn",
            "LinearDodge" | "Add" => "Add",
            "LinearBurn" => "Lin Burn",
            "Difference" => "Diff",
            "Exclusion" => "Excl",
            "Hue" => "Hue",
            "Saturation" => "Sat",
            "Color" => "Color",
            "Luminosity" => "Lum",
            _ => "",
        },
        "ja" => match mode {
            "Normal" | "normal" => "",
            "Multiply" => "乗算",
            "Screen" => "スクリーン",
            "Overlay" => "オーバーレイ",
            "SoftLight" => "ソフトライト",
            "HardLight" => "ハードライト",
            "Darken" => "比較(暗)",
            "Lighten" => "比較(明)",
            "ColorDodge" => "覆い焼き",
            "ColorBurn" => "焼き込み",
            "LinearDodge" | "Add" => "加算",
            "LinearBurn" => "焼き込み(リニア)",
            "Difference" => "差の絶対値",
            "Exclusion" => "除外",
            "Hue" => "色相",
            "Saturation" => "彩度",
            "Color" => "カラー",
            "Luminosity" => "輝度",
            _ => "",
        },
        "ko" => match mode {
            "Normal" | "normal" => "",
            "Multiply" => "곱하기",
            "Screen" => "스크린",
            "Overlay" => "오버레이",
            "SoftLight" => "소프트 라이트",
            "HardLight" => "하드 라이트",
            "Darken" => "어둡게",
            "Lighten" => "밝게",
            "ColorDodge" => "색상 닷지",
            "ColorBurn" => "색상 번",
            "LinearDodge" | "Add" => "선형 닷지",
            "LinearBurn" => "선형 번",
            "Difference" => "차이",
            "Exclusion" => "제외",
            "Hue" => "색조",
            "Saturation" => "채도",
            "Color" => "색상",
            "Luminosity" => "광도",
            _ => "",
        },
        _ => short_blend_label(mode),
    }
}

fn category_accent_rgb(cat: TimelapseActionCategory) -> [u8; 3] {
    match cat {
        TimelapseActionCategory::Tool => [116, 178, 255],
        TimelapseActionCategory::Filter => [186, 134, 252],
        TimelapseActionCategory::Layer => [86, 214, 152],
        TimelapseActionCategory::Transform => [246, 186, 84],
        TimelapseActionCategory::Selection => [102, 218, 232],
        TimelapseActionCategory::Canvas => [235, 148, 128],
        TimelapseActionCategory::Undo => [166, 174, 190],
    }
}

pub fn blend_mode_short_label(mode: &str) -> &'static str {
    let s = short_blend_label(mode);
    if s.is_empty() { "正常" } else { s }
}

fn short_blend_label(mode: &str) -> &'static str {
    match mode {
        "Normal" | "normal" => "",
        "Multiply" => "正片叠底",
        "Screen" => "滤色",
        "Overlay" => "叠加",
        "SoftLight" => "柔光",
        "HardLight" => "强光",
        "Darken" => "变暗",
        "Lighten" => "变亮",
        "ColorDodge" => "颜色减淡",
        "ColorBurn" => "颜色加深",
        "LinearDodge" | "Add" => "线性减淡",
        "LinearBurn" => "线性加深",
        "Difference" => "差值",
        "Exclusion" => "排除",
        "Hue" => "色相",
        "Saturation" => "饱和度",
        "Color" => "颜色",
        "Luminosity" => "明度",
        _ => "",
    }
}
