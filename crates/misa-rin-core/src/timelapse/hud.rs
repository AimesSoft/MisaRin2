//! 纯 Rust 零外部依赖作画过程（Timelapse）极简 HUD 合成渲染器。
//!
//! 负责将录制轨道 1（纯净画布帧）与轨道 2（图层栈快照、32×32 迷你缩略图、操作事件流）
//! 按用户配置的画幅（原画幅 / 16:9 / 9:16）与 HUD 布局（外置留白侧栏 / 悬浮叠画 / 四角）
//! 动态合成为最终预览帧或导出视频帧，保证五端视觉像素级一致。

use std::collections::HashMap;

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

/// 轻量文本位图缓存：导出几百上千帧时同一图层名/标签只需光栅化一次。
#[derive(Default)]
pub struct HudTextCache {
    entries: HashMap<(String, u16, [u8; 4], bool), Option<(u32, u32, Vec<u8>)>>,
}

impl HudTextCache {
    pub fn rasterize<'a>(
        &'a mut self,
        engine: &mut TextEngine,
        text: &str,
        font_size: f32,
        color: [u8; 4],
        bold: bool,
    ) -> Option<&'a (u32, u32, Vec<u8>)> {
        if text.trim().is_empty() {
            return None;
        }
        let key = (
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
                data.font_size = font_size;
                data.color = color;
                data.bold = bold;
                data.line_height = 1.15;
                data.antialias = true;
                engine
                    .rasterize(&data)
                    .ok()
                    .filter(|b| b.width > 0 && b.height > 0)
                    .map(|b| (b.width, b.height, b.pixels))
            })
            .as_ref()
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

    // 1. 绘制极简图层列表 HUD
    if config.layer_hud_position != TimelapseLayerHudPosition::Off && !hud_state.layers.is_empty() {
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
        );
    }

    // 2. 绘制角落操作提示 HUD
    if config.action_hud_position != TimelapseActionHudPosition::Off
        && !hud_state.recent_actions.is_empty()
    {
        draw_action_hud(
            &mut out,
            out_w,
            out_h,
            avail_x,
            avail_w,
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
) {
    let margin = (14.0 * su).round() as i32;
    let pad = if sidecar_active {
        (10.0 * su).round() as i32
    } else {
        (7.5 * su).round() as i32
    };
    let row_h = if sidecar_active {
        (34.0 * su).round() as i32
    } else {
        (26.0 * su).round() as i32
    };
    let row_gap = if sidecar_active {
        (4.0 * su).round() as i32
    } else {
        (3.0 * su).round() as i32
    };
    let header_h = if sidecar_active {
        (22.0 * su).round() as i32
    } else {
        (18.0 * su).round() as i32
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
        ((out_w as f32 * 0.15).round() as i32)
            .clamp((148.0 * su) as i32, (206.0 * su) as i32)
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
            TimelapseLayerHudPosition::Off => return,
        }
    };

    // 面板背景与 1px 细腻描边（悬浮模式采用更轻盈的半透明暗色玻璃）
    let bg_a = if sidecar_active {
        245u8
    } else {
        (165.0 * alpha_scale).round().clamp(36.0, 225.0) as u8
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
            Some([255, 255, 255, (28.0 * alpha_scale) as u8]),
        );
    }

    // 极简顶栏标题：`LAYERS · N`
    let header_title = format!("LAYERS · {}", hud_state.layers.len());
    let header_font = if sidecar_active {
        (10.5 * su).max(9.0)
    } else {
        (9.5 * su).max(8.5)
    };
    draw_text_cached(
        out,
        out_w,
        out_h,
        text_engine,
        text_cache,
        &header_title,
        header_font,
        [168, 174, 188, (225.0 * alpha_scale) as u8],
        true,
        panel_x + pad,
        panel_y + pad + (2.0 * su) as i32,
        (panel_w - pad * 2).max(16),
    );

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
                [42, 118, 86, (115.0 * alpha_scale) as u8],
                Some([74, 222, 148, 255]),
            ),
            TimelapseLayerChangeKind::Merged => (
                [135, 96, 36, (120.0 * alpha_scale) as u8],
                Some([245, 178, 66, 255]),
            ),
            TimelapseLayerChangeKind::BlendMode
            | TimelapseLayerChangeKind::Opacity
            | TimelapseLayerChangeKind::Clipping => (
                [48, 76, 130, (120.0 * alpha_scale) as u8],
                Some([110, 174, 255, 255]),
            ),
            _ if layer.is_active => (
                [255, 255, 255, (28.0 * alpha_scale) as u8],
                Some([124, 178, 255, 255]),
            ),
            _ => ([255, 255, 255, (10.0 * alpha_scale) as u8], None),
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
                Some([124, 178, 255, (115.0 * alpha_scale) as u8])
            } else {
                None
            },
        );

        // 剪贴蒙版连线 `↳`（清晰表达层级从属变化关系）
        if layer.clipping_mask {
            let lx = row_x + (4.0 * su).round() as i32;
            let ly = y + (8.0 * su).round() as i32;
            let mid_y = y + row_h / 2;
            let line_col = [150, 185, 245, (200.0 * alpha_scale) as u8];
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
        let vis_mul = if layer.visible { 1.0f32 } else { 0.35f32 };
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
            [255, 255, 255, (50.0 * alpha_scale) as u8],
        );

        // 右侧紧凑属性胶囊（仅当非 Normal 或 < 100% 或刚变化，或隐藏状态时显示）
        let op_pct = (layer.opacity * 100.0).round().clamp(0.0, 100.0) as i32;
        let blend_short = short_blend_label(&layer.blend_mode);
        let badge_text = if !layer.visible {
            "隐藏".to_string()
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
            (9.5 * su).max(8.5)
        } else {
            (8.5 * su).max(8.0)
        };
        let name_font = if sidecar_active {
            (11.5 * su).max(9.5)
        } else {
            (10.0 * su).max(8.8)
        };
        let text_x = tx + thumb_sz + (6.0 * su).round() as i32;
        let right_edge = row_x + inner_w - (5.0 * su).round() as i32;
        let name_max_w = if badge_text.is_empty() {
            (right_edge - text_x).max(20)
        } else {
            let badge_char_w = if sidecar_active { 8.5 } else { 7.4 };
            let badge_w =
                ((badge_text.chars().count() as f32 * badge_char_w + 11.0) * su).round() as i32;
            let bx = (right_edge - badge_w).max(text_x + 24);
            let badge_bg = if matches!(
                layer.change_kind,
                TimelapseLayerChangeKind::BlendMode | TimelapseLayerChangeKind::Opacity
            ) {
                [88, 152, 255, (180.0 * alpha_scale) as u8]
            } else {
                [255, 255, 255, (24.0 * alpha_scale) as u8]
            };
            let bh = if sidecar_active {
                (16.0 * su).round().max(13.0) as i32
            } else {
                (14.0 * su).round().max(12.0) as i32
            };
            let by = y + (row_h - bh) / 2;
            fill_rounded_rect_alpha(
                out,
                out_w,
                out_h,
                bx,
                by,
                (right_edge - bx).max(16),
                bh,
                (3.5 * su).round(),
                badge_bg,
                None,
            );
            draw_text_cached(
                out,
                out_w,
                out_h,
                text_engine,
                text_cache,
                &badge_text,
                badge_font,
                [235, 240, 250, (235.0 * alpha_scale * vis_mul) as u8],
                false,
                bx + (4.5 * su) as i32,
                by + (2.0 * su) as i32,
                (right_edge - bx - (7.0 * su) as i32).max(10),
            );
            (bx - text_x - (4.0 * su) as i32).max(20)
        };

        // 图层名称
        let name_col = if layer.visible {
            [240, 242, 247, (245.0 * alpha_scale) as u8]
        } else {
            [140, 146, 158, (180.0 * alpha_scale) as u8]
        };
        let name_h_est = (name_font * 1.2) as i32;
        draw_text_cached(
            out,
            out_w,
            out_h,
            text_engine,
            text_cache,
            &layer.name,
            name_font,
            name_col,
            layer.is_active,
            text_x,
            y + (row_h - name_h_est) / 2,
            name_max_w,
        );

        y += row_h + row_gap;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_action_hud(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    avail_x: u32,
    avail_w: u32,
    su: f32,
    config: &TimelapseRenderConfig,
    hud_state: &TimelapseHudFrameState,
    text_engine: &mut TextEngine,
    text_cache: &mut HudTextCache,
) {
    let margin = (14.0 * su).round() as i32;
    let pill_h = (28.0 * su).round() as i32;
    let pill_gap = (6.0 * su).round() as i32;
    let max_pill_w =
        ((avail_w as f32 * 0.42).round() as i32).clamp((160.0 * su) as i32, (340.0 * su) as i32);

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

    let base_left = avail_x as i32 + margin;
    let base_right = (avail_x + avail_w) as i32 - margin;

    for (idx, (evt, age_frames)) in slice.iter().enumerate() {
        // 越老的条目越淡，保持清爽视觉层次
        let recency = if idx + 1 == count {
            1.0f32
        } else if idx + 2 == count {
            0.70f32
        } else {
            0.44f32
        };
        let age_fade = (1.0 - (*age_frames as f32 / 90.0)).clamp(0.45, 1.0);
        let alpha = (recency * age_fade).clamp(0.25, 1.0);

        let label = if evt.detail.is_empty() {
            evt.title.clone()
        } else {
            format!("{}  ·  {}", evt.title, evt.detail)
        };
        let approx_text_w = ((label.chars().count() as f32 * 10.2) * su).round() as i32;
        let dot_sz = (10.0 * su).round().max(7.0) as i32;
        let pad_x = (11.0 * su).round() as i32;
        let pill_w = (pad_x * 2 + dot_sz + (8.0 * su) as i32 + approx_text_w)
            .clamp((110.0 * su) as i32, max_pill_w);

        let px = if is_right {
            base_right - pill_w
        } else {
            base_left
        };
        let py = if is_bottom {
            let from_bottom = (count - 1 - idx) as i32;
            out_h as i32 - margin - pill_h - from_bottom * (pill_h + pill_gap)
        } else {
            margin + (idx as i32) * (pill_h + pill_gap)
        };

        fill_rounded_rect_alpha(
            out,
            out_w,
            out_h,
            px,
            py,
            pill_w,
            pill_h,
            (6.0 * su).round(),
            [18, 20, 25, (205.0 * alpha) as u8],
            Some([255, 255, 255, (38.0 * alpha) as u8]),
        );

        // 左侧色点：画笔工具显示真实前景色，其他操作显示分类强调色
        let dot_rgba = if let Some(argb) = evt.color_argb {
            [
                ((argb >> 16) & 0xff) as u8,
                ((argb >> 8) & 0xff) as u8,
                (argb & 0xff) as u8,
                (255.0 * alpha) as u8,
            ]
        } else {
            let [r, g, b] = category_accent_rgb(evt.category);
            [r, g, b, (240.0 * alpha) as u8]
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
            Some([255, 255, 255, (140.0 * alpha) as u8]),
        );

        let tx = dx + dot_sz + (8.0 * su).round() as i32;
        let tw = (px + pill_w - pad_x - tx).max(16);
        draw_text_cached(
            out,
            out_w,
            out_h,
            text_engine,
            text_cache,
            &label,
            (11.5 * su).max(9.5),
            [242, 244, 249, (245.0 * alpha) as u8],
            idx + 1 == count,
            tx,
            py + (pill_h - (14.0 * su) as i32) / 2,
            tw,
        );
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

fn fit_rect_centered(
    src_w: u32,
    src_h: u32,
    avail_x: u32,
    avail_y: u32,
    avail_w: u32,
    avail_h: u32,
) -> (u32, u32, u32, u32) {
    let sw = src_w.max(1) as f64;
    let sh = src_h.max(1) as f64;
    let aw = avail_w.max(1) as f64;
    let ah = avail_h.max(1) as f64;
    let scale = (aw / sw).min(ah / sh);
    let dw = (sw * scale).round().clamp(1.0, aw) as u32;
    let dh = (sh * scale).round().clamp(1.0, ah) as u32;
    let dx = avail_x + (avail_w.saturating_sub(dw)) / 2;
    let dy = avail_y + (avail_h.saturating_sub(dh)) / 2;
    (dx, dy, dw, dh)
}

#[allow(clippy::too_many_arguments)]
fn draw_text_cached(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    engine: &mut TextEngine,
    cache: &mut HudTextCache,
    text: &str,
    font_size: f32,
    color: [u8; 4],
    bold: bool,
    dst_x: i32,
    dst_y: i32,
    max_w: i32,
) {
    let Some((tw, th, pixels)) = cache.rasterize(engine, text, font_size, color, bold) else {
        return;
    };
    let copy_w = (*tw as i32).min(max_w.max(0));
    let copy_h = *th as i32;
    for y in 0..copy_h {
        let oy = dst_y + y;
        if oy < 0 || oy >= out_h as i32 {
            continue;
        }
        for x in 0..copy_w {
            let ox = dst_x + x;
            if ox < 0 || ox >= out_w as i32 {
                continue;
            }
            let soff = ((y as usize) * (*tw as usize) + (x as usize)) * 4;
            let sa = pixels[soff + 3];
            if sa == 0 {
                continue;
            }
            let doff = ((oy as usize) * (out_w as usize) + (ox as usize)) * 4;
            blend_over_rgba(
                &mut out[doff..doff + 4],
                [pixels[soff], pixels[soff + 1], pixels[soff + 2], sa],
            );
        }
    }
}

#[inline]
fn blend_over_rgba(dst: &mut [u8], src: [u8; 4]) {
    let sa = src[3] as u32;
    if sa == 0 {
        return;
    }
    if sa == 255 {
        dst[0] = src[0];
        dst[1] = src[1];
        dst[2] = src[2];
        dst[3] = 255;
        return;
    }
    let inv = 255 - sa;
    dst[0] = ((src[0] as u32 * sa + dst[0] as u32 * inv + 127) / 255) as u8;
    dst[1] = ((src[1] as u32 * sa + dst[1] as u32 * inv + 127) / 255) as u8;
    dst[2] = ((src[2] as u32 * sa + dst[2] as u32 * inv + 127) / 255) as u8;
    dst[3] = 255;
}

#[allow(clippy::too_many_arguments)]
fn fill_rect_alpha(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: [u8; 4],
) {
    if w <= 0 || h <= 0 || color[3] == 0 {
        return;
    }
    let x0 = x.max(0).min(out_w as i32);
    let y0 = y.max(0).min(out_h as i32);
    let x1 = (x + w).max(0).min(out_w as i32);
    let y1 = (y + h).max(0).min(out_h as i32);
    for py in y0..y1 {
        let row = (py as usize) * (out_w as usize);
        for px in x0..x1 {
            let off = (row + px as usize) * 4;
            blend_over_rgba(&mut out[off..off + 4], color);
        }
    }
}

fn draw_rect_border(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: [u8; 4],
) {
    fill_rect_alpha(out, out_w, out_h, x, y, w, 1, color);
    fill_rect_alpha(out, out_w, out_h, x, y + h - 1, w, 1, color);
    fill_rect_alpha(out, out_w, out_h, x, y + 1, 1, h - 2, color);
    fill_rect_alpha(out, out_w, out_h, x + w - 1, y + 1, 1, h - 2, color);
}

fn draw_mini_checkerboard(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    x: i32,
    y: i32,
    size: i32,
    alpha: u8,
) {
    let cell = (size / 4).max(3);
    for py in 0..size {
        let oy = y + py;
        if oy < 0 || oy >= out_h as i32 {
            continue;
        }
        for px in 0..size {
            let ox = x + px;
            if ox < 0 || ox >= out_w as i32 {
                continue;
            }
            let light = ((px / cell) + (py / cell)) % 2 == 0;
            let v = if light { 232 } else { 196 };
            let off = ((oy as usize) * (out_w as usize) + (ox as usize)) * 4;
            blend_over_rgba(&mut out[off..off + 4], [v, v, v, alpha]);
        }
    }
}

/// 抗锯齿圆角矩形 SDF 填充 + 可选 1px 内描边。
#[allow(clippy::too_many_arguments)]
fn fill_rounded_rect_alpha(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    radius: f32,
    fill: [u8; 4],
    border: Option<[u8; 4]>,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let r = radius.clamp(0.0, (w.min(h) as f32) * 0.5);
    let x0 = x.max(0).min(out_w as i32);
    let y0 = y.max(0).min(out_h as i32);
    let x1 = (x + w).max(0).min(out_w as i32);
    let y1 = (y + h).max(0).min(out_h as i32);
    let cx = x as f32 + w as f32 * 0.5;
    let cy = y as f32 + h as f32 * 0.5;
    let hx = w as f32 * 0.5 - r;
    let hy = h as f32 * 0.5 - r;

    for py in y0..y1 {
        let dy = ((py as f32 + 0.5 - cy).abs() - hy).max(0.0);
        let row = (py as usize) * (out_w as usize);
        for px in x0..x1 {
            let dx = ((px as f32 + 0.5 - cx).abs() - hx).max(0.0);
            let dist = (dx * dx + dy * dy).sqrt() - r;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.001 {
                continue;
            }
            let off = (row + px as usize) * 4;
            if fill[3] > 0 {
                let fa = (fill[3] as f32 * cov).round() as u8;
                blend_over_rgba(&mut out[off..off + 4], [fill[0], fill[1], fill[2], fa]);
            }
            if let Some(bc) = border {
                if dist > -1.25 && dist < 0.35 && bc[3] > 0 {
                    let bcov = (1.0 - (dist + 0.5).abs() * 1.1).clamp(0.0, 1.0) * cov;
                    let ba = (bc[3] as f32 * bcov).round() as u8;
                    blend_over_rgba(&mut out[off..off + 4], [bc[0], bc[1], bc[2], ba]);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_scaled_bilinear(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst: &mut [u8],
    dst_stride_w: u32,
    dst_stride_h: u32,
    dst_x: u32,
    dst_y: u32,
    dst_w: u32,
    dst_h: u32,
) {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let ow = dst_stride_w as usize;
    let oh = dst_stride_h as usize;

    if sw == dw && sh == dh {
        for y in 0..dh {
            let oy = dst_y as usize + y;
            if oy >= oh {
                break;
            }
            let copy_px = dw.min(ow.saturating_sub(dst_x as usize));
            let s_off = y * sw * 4;
            let d_off = (oy * ow + dst_x as usize) * 4;
            dst[d_off..d_off + copy_px * 4].copy_from_slice(&src[s_off..s_off + copy_px * 4]);
        }
        return;
    }

    let copy_w = dw.min(ow.saturating_sub(dst_x as usize));
    if copy_w == 0 {
        return;
    }

    let x_ratio = sw as f32 / dw as f32;
    let y_ratio = sh as f32 / dh as f32;
    let max_x = (sw - 1) as f32;
    let max_y = (sh - 1) as f32;

    // 预计算水平采样表（8-bit 定点权重），消除内层循环浮点运算与边界 clamp。
    let mut x_table: Vec<(usize, usize, u32, u32)> = Vec::with_capacity(copy_w);
    for x in 0..copy_w {
        let fx = ((x as f32 + 0.5) * x_ratio - 0.5).clamp(0.0, max_x);
        let x0 = fx as usize;
        let x1 = (x0 + 1).min(sw - 1);
        let wx = (((fx - x0 as f32) * 256.0 + 0.5) as u32).min(256);
        x_table.push((x0 * 4, x1 * 4, 256 - wx, wx));
    }

    let row_stride = sw * 4;
    let dst_x_off = dst_x as usize;
    for y in 0..dh {
        let oy = dst_y as usize + y;
        if oy >= oh {
            break;
        }
        let fy = ((y as f32 + 0.5) * y_ratio - 0.5).clamp(0.0, max_y);
        let y0 = fy as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = (((fy - y0 as f32) * 256.0 + 0.5) as u32).min(256);
        let wy0 = 256 - wy;

        let r0 = &src[y0 * row_stride..y0 * row_stride + row_stride];
        let r1 = &src[y1 * row_stride..y1 * row_stride + row_stride];
        let dst_row_start = (oy * ow + dst_x_off) * 4;
        let dst_row = &mut dst[dst_row_start..dst_row_start + copy_w * 4];

        for (x, &(x0_off, x1_off, wx0, wx1)) in x_table.iter().enumerate() {
            let doff = x * 4;
            let p00 = &r0[x0_off..x0_off + 4];
            let p10 = &r0[x1_off..x1_off + 4];
            let p01 = &r1[x0_off..x0_off + 4];
            let p11 = &r1[x1_off..x1_off + 4];

            let top0 = p00[0] as u32 * wx0 + p10[0] as u32 * wx1;
            let bot0 = p01[0] as u32 * wx0 + p11[0] as u32 * wx1;
            dst_row[doff] = ((top0 * wy0 + bot0 * wy + 32768) >> 16) as u8;

            let top1 = p00[1] as u32 * wx0 + p10[1] as u32 * wx1;
            let bot1 = p01[1] as u32 * wx0 + p11[1] as u32 * wx1;
            dst_row[doff + 1] = ((top1 * wy0 + bot1 * wy + 32768) >> 16) as u8;

            let top2 = p00[2] as u32 * wx0 + p10[2] as u32 * wx1;
            let bot2 = p01[2] as u32 * wx0 + p11[2] as u32 * wx1;
            dst_row[doff + 2] = ((top2 * wy0 + bot2 * wy + 32768) >> 16) as u8;

            let top3 = p00[3] as u32 * wx0 + p10[3] as u32 * wx1;
            let bot3 = p01[3] as u32 * wx0 + p11[3] as u32 * wx1;
            dst_row[doff + 3] = ((top3 * wy0 + bot3 * wy + 32768) >> 16) as u8;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_scaled_alpha(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst: &mut [u8],
    dst_stride_w: u32,
    dst_stride_h: u32,
    dst_x: i32,
    dst_y: i32,
    dst_w: u32,
    dst_h: u32,
    alpha_mul: f32,
) {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    for y in 0..dh {
        let oy = dst_y + y as i32;
        if oy < 0 || oy >= dst_stride_h as i32 {
            continue;
        }
        let sy = (y * sh) / dh;
        for x in 0..dw {
            let ox = dst_x + x as i32;
            if ox < 0 || ox >= dst_stride_w as i32 {
                continue;
            }
            let sx = (x * sw) / dw;
            let soff = (sy * sw + sx) * 4;
            let sa = (src[soff + 3] as f32 * alpha_mul).round().clamp(0.0, 255.0) as u8;
            if sa == 0 {
                continue;
            }
            let doff = ((oy as usize) * (dst_stride_w as usize) + (ox as usize)) * 4;
            blend_over_rgba(
                &mut dst[doff..doff + 4],
                [src[soff], src[soff + 1], src[soff + 2], sa],
            );
        }
    }
}
