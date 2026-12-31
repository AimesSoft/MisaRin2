use super::layout_geometry::{TextLayoutCell, TextLayoutGeometry, TextLayoutLine};
use super::raster::{RasterizedGlyph, rotate_alpha_90_cw};
use super::{BOX_DIM_MAX, CanvasTextAlign, CanvasTextData, CanvasTextOrientation, TextEngine};

impl TextEngine {
    pub(super) fn compute_layout(
        &mut self,
        data: &CanvasTextData,
        render_bitmaps: bool,
    ) -> PlacedTextLayout {
        let font_size = data.clamped_font_size();
        let line_height_mult = data.clamped_line_height();
        let letter_spacing = data.clamped_letter_spacing();
        let rotation_deg = data.clamped_rotation_deg();

        let requested = self.query_family_styled(&data.font_family, data.bold, data.italic);
        let requested_id = requested.map(|(id, _, _)| id);
        let (ascent, descent) = self.primary_metrics(requested_id, font_size);

        let max_width = data
            .max_width
            .filter(|w| w.is_finite() && *w > 1.0)
            .map(|w| w.clamp(1.0, BOX_DIM_MAX));
        let box_height = data
            .box_height
            .filter(|h| h.is_finite() && *h > 1.0)
            .map(|h| h.clamp(1.0, BOX_DIM_MAX));

        if data.text.is_empty() {
            return match data.orientation {
                CanvasTextOrientation::Horizontal => {
                    let base_line_h = (ascent + descent).max(font_size);
                    let line_step = (base_line_h * line_height_mult).max(font_size * 0.5);
                    let bw = max_width.unwrap_or_else(|| font_size.ceil().max(1.0));
                    let bh = box_height
                        .map(|h| h.max(base_line_h))
                        .unwrap_or_else(|| base_line_h.ceil().max(1.0));
                    let align_x = match data.align {
                        CanvasTextAlign::Left => 0.0,
                        CanvasTextAlign::Center => bw * 0.5,
                        CanvasTextAlign::Right => bw,
                    };
                    let line = TextLayoutLine {
                        line_index: 0,
                        byte_start: 0,
                        byte_end: 0,
                        rect: [align_x, 0.0, 0.0, base_line_h],
                        baseline: ascent,
                        cells: Vec::new(),
                    };
                    PlacedTextLayout {
                        geometry: TextLayoutGeometry {
                            origin_x: data.origin_x,
                            origin_y: data.origin_y,
                            box_width: bw,
                            box_height: bh,
                            rotation_deg,
                            vertical: false,
                            ascent,
                            descent,
                            line_step,
                            text_len_bytes: 0,
                            lines: vec![line],
                        },
                        first_baseline_y: ascent,
                        glyphs: Vec::new(),
                        decorations: Vec::new(),
                    }
                }
                CanvasTextOrientation::Vertical => {
                    let col_advance = (font_size * line_height_mult).max(font_size * 0.65);
                    let bw = max_width
                        .map(|w| w.max(font_size))
                        .unwrap_or_else(|| font_size.ceil().max(1.0));
                    let bh = box_height
                        .map(|h| h.max(font_size))
                        .unwrap_or_else(|| (ascent + descent).max(font_size).ceil().max(1.0));
                    let col_x = bw - font_size;
                    let align_y = match data.align {
                        CanvasTextAlign::Left => 0.0,
                        CanvasTextAlign::Center => bh * 0.5,
                        CanvasTextAlign::Right => bh,
                    };
                    let line = TextLayoutLine {
                        line_index: 0,
                        byte_start: 0,
                        byte_end: 0,
                        rect: [col_x, align_y, font_size, 0.0],
                        baseline: col_x + font_size * 0.5,
                        cells: Vec::new(),
                    };
                    PlacedTextLayout {
                        geometry: TextLayoutGeometry {
                            origin_x: data.origin_x,
                            origin_y: data.origin_y,
                            box_width: bw,
                            box_height: bh,
                            rotation_deg,
                            vertical: true,
                            ascent,
                            descent,
                            line_step: col_advance,
                            text_len_bytes: 0,
                            lines: vec![line],
                        },
                        first_baseline_y: ascent,
                        glyphs: Vec::new(),
                        decorations: Vec::new(),
                    }
                }
            };
        }

        match data.orientation {
            CanvasTextOrientation::Horizontal => self.layout_horizontal(
                data,
                requested,
                font_size,
                line_height_mult,
                letter_spacing,
                ascent,
                descent,
                max_width,
                box_height,
                rotation_deg,
                render_bitmaps,
            ),
            CanvasTextOrientation::Vertical => self.layout_vertical(
                data,
                requested,
                font_size,
                line_height_mult,
                letter_spacing,
                ascent,
                descent,
                max_width,
                box_height,
                rotation_deg,
                render_bitmaps,
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn layout_horizontal(
        &mut self,
        data: &CanvasTextData,
        requested: Option<(fontdb::ID, bool, bool)>,
        font_size: f32,
        line_height_mult: f32,
        letter_spacing: f32,
        ascent: f32,
        descent: f32,
        max_width: Option<f32>,
        box_height: Option<f32>,
        rotation_deg: f32,
        render_bitmaps: bool,
    ) -> PlacedTextLayout {
        let base_line_h = (ascent + descent).max(font_size);
        let line_step = (base_line_h * line_height_mult).max(font_size * 0.5);

        struct MeasuredChar {
            ch: char,
            byte_start: usize,
            byte_end: usize,
            glyph: Option<RasterizedGlyph>,
            advance: f32,
        }
        struct WrappedLine {
            chars: Vec<MeasuredChar>,
            width: f32,
            byte_start: usize,
            byte_end: usize,
        }

        let mut wrapped_lines: Vec<WrappedLine> = Vec::new();
        let mut para_start = 0usize;

        for raw_line in data.text.split('\n') {
            let mut measured: Vec<MeasuredChar> = Vec::new();
            for (rel_idx, ch) in raw_line.char_indices() {
                if ch == '\r' {
                    continue;
                }
                let byte_start = para_start + rel_idx;
                let byte_end = byte_start + ch.len_utf8();
                let glyph = if let Some((fid, gid, s_bold, s_italic)) =
                    self.resolve_glyph_face_styled(ch, requested, data.bold, data.italic)
                {
                    self.rasterize_glyph_for_char(
                        fid,
                        Some(ch),
                        gid,
                        font_size,
                        data.antialias,
                        s_bold,
                        s_italic,
                        render_bitmaps,
                    )
                } else {
                    None
                };
                let adv = glyph.as_ref().map(|g| g.advance).unwrap_or_else(|| {
                    if ch == ' ' {
                        font_size * 0.35
                    } else {
                        font_size
                    }
                });
                measured.push(MeasuredChar {
                    ch,
                    byte_start,
                    byte_end,
                    glyph,
                    advance: adv,
                });
            }

            if measured.is_empty() {
                wrapped_lines.push(WrappedLine {
                    chars: Vec::new(),
                    width: 0.0,
                    byte_start: para_start,
                    byte_end: para_start,
                });
            } else if let Some(limit) = max_width {
                // 词级分块：拉丁单词整体打包（允许连字符/斜杠后断行），CJK 与空白单字可断
                let mut chunks: Vec<(Vec<MeasuredChar>, bool /*is_space*/)> = Vec::new();
                let mut cur_word: Vec<MeasuredChar> = Vec::new();
                for mc in measured {
                    if mc.ch.is_whitespace() {
                        if !cur_word.is_empty() {
                            chunks.push((std::mem::take(&mut cur_word), false));
                        }
                        chunks.push((vec![mc], true));
                    } else if is_cjk_or_fullwidth(mc.ch) {
                        if !cur_word.is_empty() {
                            chunks.push((std::mem::take(&mut cur_word), false));
                        }
                        chunks.push((vec![mc], false));
                    } else {
                        let break_after = matches!(mc.ch, '-' | '/');
                        cur_word.push(mc);
                        if break_after {
                            chunks.push((std::mem::take(&mut cur_word), false));
                        }
                    }
                }
                if !cur_word.is_empty() {
                    chunks.push((cur_word, false));
                }

                let mut cur_line: Vec<MeasuredChar> = Vec::new();
                let mut cur_w = 0.0_f32;

                let flush_line =
                    |buf: &mut Vec<MeasuredChar>, w: &mut f32, out: &mut Vec<WrappedLine>| {
                        if buf.is_empty() {
                            return;
                        }
                        let bs = buf.first().unwrap().byte_start;
                        let be = buf.last().unwrap().byte_end;
                        out.push(WrappedLine {
                            chars: std::mem::take(buf),
                            width: w.max(0.0),
                            byte_start: bs,
                            byte_end: be,
                        });
                        *w = 0.0;
                    };

                let push_char_breaking =
                    |chunk: Vec<MeasuredChar>,
                     cur_line: &mut Vec<MeasuredChar>,
                     cur_w: &mut f32,
                     out: &mut Vec<WrappedLine>| {
                        for mc in chunk {
                            let step = if cur_line.is_empty() {
                                mc.advance
                            } else {
                                mc.advance + letter_spacing
                            };
                            if !cur_line.is_empty() && *cur_w + step > limit {
                                flush_line(cur_line, cur_w, out);
                            }
                            if !cur_line.is_empty() {
                                *cur_w += letter_spacing;
                            }
                            *cur_w += mc.advance;
                            cur_line.push(mc);
                        }
                    };

                for (chunk, is_space) in chunks {
                    let chunk_len = chunk.len();
                    let chunk_adv_sum: f32 = chunk.iter().map(|c| c.advance).sum();
                    let extra_spacing = if cur_line.is_empty() {
                        (chunk_len.saturating_sub(1) as f32) * letter_spacing
                    } else {
                        (chunk_len as f32) * letter_spacing
                    };
                    let projected_w = cur_w + chunk_adv_sum + extra_spacing;

                    if cur_line.is_empty() {
                        if projected_w <= limit || chunk_len == 1 {
                            cur_w = projected_w;
                            cur_line.extend(chunk);
                        } else {
                            push_char_breaking(
                                chunk,
                                &mut cur_line,
                                &mut cur_w,
                                &mut wrapped_lines,
                            );
                        }
                    } else if projected_w <= limit {
                        cur_w = projected_w;
                        cur_line.extend(chunk);
                    } else if is_space && !cur_line.last().unwrap().ch.is_whitespace() {
                        // 单个尾随空格保留在当前行，避免下一行以多余前导空格开头
                        cur_w = projected_w;
                        cur_line.extend(chunk);
                    } else {
                        flush_line(&mut cur_line, &mut cur_w, &mut wrapped_lines);
                        let fresh_w =
                            chunk_adv_sum + (chunk_len.saturating_sub(1) as f32) * letter_spacing;
                        if fresh_w <= limit || chunk_len == 1 {
                            cur_w = fresh_w;
                            cur_line.extend(chunk);
                        } else {
                            push_char_breaking(
                                chunk,
                                &mut cur_line,
                                &mut cur_w,
                                &mut wrapped_lines,
                            );
                        }
                    }
                }
                flush_line(&mut cur_line, &mut cur_w, &mut wrapped_lines);
            } else {
                let mut line_w = 0.0_f32;
                for (i, mc) in measured.iter().enumerate() {
                    if i > 0 {
                        line_w += letter_spacing;
                    }
                    line_w += mc.advance;
                }
                let bs = measured.first().unwrap().byte_start;
                let be = measured.last().unwrap().byte_end;
                wrapped_lines.push(WrappedLine {
                    chars: measured,
                    width: line_w.max(0.0),
                    byte_start: bs,
                    byte_end: be,
                });
            }

            para_start += raw_line.len() + 1;
        }

        let max_line_w = wrapped_lines
            .iter()
            .map(|l| l.width)
            .fold(0.0_f32, f32::max)
            .max(1.0);
        let container_w = max_width.unwrap_or(max_line_w).max(max_line_w);
        let content_h = if wrapped_lines.is_empty() {
            base_line_h
        } else {
            base_line_h + (wrapped_lines.len().saturating_sub(1) as f32) * line_step
        };
        let container_h = box_height.map(|h| h.max(content_h)).unwrap_or(content_h);

        let mut glyphs = Vec::new();
        let mut decorations = Vec::new();
        let mut geom_lines = Vec::with_capacity(wrapped_lines.len());
        let deco_thickness = (font_size * 0.065).max(1.0);

        for (line_idx, line) in wrapped_lines.into_iter().enumerate() {
            let align_offset_x = match data.align {
                CanvasTextAlign::Left => 0.0,
                CanvasTextAlign::Center => ((container_w - line.width) * 0.5).max(0.0),
                CanvasTextAlign::Right => (container_w - line.width).max(0.0),
            };
            let line_y = (line_idx as f32) * line_step;
            let baseline_y = line_y + ascent;
            let mut pen_x = align_offset_x;
            let mut cells = Vec::with_capacity(line.chars.len());

            for (ci, item) in line.chars.into_iter().enumerate() {
                if ci > 0 {
                    pen_x += letter_spacing;
                }
                let cell_w = item.advance.max(0.0);
                cells.push(TextLayoutCell {
                    byte_start: item.byte_start,
                    byte_end: item.byte_end,
                    rect: [pen_x, line_y, cell_w, base_line_h],
                });
                if render_bitmaps {
                    if let Some(g) = item.glyph {
                        if g.width > 0 && g.height > 0 {
                            glyphs.push(PlacedGlyphBitmap {
                                x: pen_x.round() as i32 + g.left,
                                y: baseline_y.round() as i32 - g.top,
                                width: g.width,
                                height: g.height,
                                alpha: g.alpha,
                            });
                        }
                    }
                }
                pen_x += item.advance;
            }

            if render_bitmaps && (data.underline || data.strikethrough) && !cells.is_empty() {
                let span_x0 = cells.first().unwrap().rect[0];
                let last = cells.last().unwrap();
                let span_x1 = last.rect[0] + last.rect[2];
                let span_w = (span_x1 - span_x0).max(0.0);
                if span_w > 0.0 {
                    if data.underline {
                        let uy = baseline_y + (descent * 0.35).max(deco_thickness * 0.6);
                        decorations.push([
                            span_x0,
                            uy - deco_thickness * 0.5,
                            span_w,
                            deco_thickness,
                        ]);
                    }
                    if data.strikethrough {
                        let sy = baseline_y - ascent * 0.36;
                        decorations.push([
                            span_x0,
                            sy - deco_thickness * 0.5,
                            span_w,
                            deco_thickness,
                        ]);
                    }
                }
            }

            geom_lines.push(TextLayoutLine {
                line_index: line_idx,
                byte_start: line.byte_start,
                byte_end: line.byte_end,
                rect: [align_offset_x, line_y, line.width, base_line_h],
                baseline: baseline_y,
                cells,
            });
        }

        PlacedTextLayout {
            geometry: TextLayoutGeometry {
                origin_x: data.origin_x,
                origin_y: data.origin_y,
                box_width: container_w,
                box_height: container_h,
                rotation_deg,
                vertical: false,
                ascent,
                descent,
                line_step,
                text_len_bytes: data.text.len(),
                lines: geom_lines,
            },
            first_baseline_y: ascent,
            glyphs,
            decorations,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn layout_vertical(
        &mut self,
        data: &CanvasTextData,
        requested: Option<(fontdb::ID, bool, bool)>,
        font_size: f32,
        line_height_mult: f32,
        letter_spacing: f32,
        ascent: f32,
        descent: f32,
        max_width: Option<f32>,
        box_height: Option<f32>,
        rotation_deg: f32,
        render_bitmaps: bool,
    ) -> PlacedTextLayout {
        // 漫画竖排：列从右向左排布（第 0 列位于最右侧，后续列向左推进）
        let col_advance = (font_size * line_height_mult).max(font_size * 0.65);

        struct ColGlyph {
            byte_start: usize,
            byte_end: usize,
            bitmap: Option<PlacedGlyphBitmap>,
            cell_height: f32,
        }
        struct WrappedCol {
            items: Vec<ColGlyph>,
            content_h: f32,
            visual_h: f32,
            byte_start: usize,
            byte_end: usize,
        }

        let mut columns: Vec<WrappedCol> = Vec::new();
        let mut para_start = 0usize;

        for raw_col in data.text.split('\n') {
            let mut cur_items: Vec<ColGlyph> = Vec::new();
            let mut cur_h = 0.0_f32;
            let mut had_any_char = false;

            for (rel_idx, ch) in raw_col.char_indices() {
                if ch == '\r' {
                    continue;
                }
                had_any_char = true;
                let byte_start = para_start + rel_idx;
                let byte_end = byte_start + ch.len_utf8();

                let rotate_90_cw = should_rotate_vertical(ch);
                let is_corner_punct = is_vertical_corner_punctuation(ch);
                let cell_h = if ch.is_ascii_whitespace() {
                    font_size * 0.55
                } else {
                    font_size * 1.02
                };

                let step_y = if cur_items.is_empty() {
                    cell_h
                } else {
                    cell_h + letter_spacing
                };
                if let Some(limit_h) = box_height {
                    if !cur_items.is_empty() && cur_h + step_y > limit_h {
                        let bs = cur_items.first().unwrap().byte_start;
                        let be = cur_items.last().unwrap().byte_end;
                        let ch_val = cur_h.max(0.0);
                        columns.push(WrappedCol {
                            items: std::mem::take(&mut cur_items),
                            content_h: ch_val,
                            visual_h: ch_val.max(font_size),
                            byte_start: bs,
                            byte_end: be,
                        });
                        cur_h = 0.0;
                    }
                }

                let placed_bmp = if render_bitmaps {
                    let rendered = if let Some((fid, gid, s_bold, s_italic)) =
                        self.resolve_glyph_face_styled(ch, requested, data.bold, data.italic)
                    {
                        self.rasterize_glyph_for_char(
                            fid,
                            Some(ch),
                            gid,
                            font_size,
                            data.antialias,
                            s_bold,
                            s_italic,
                            true,
                        )
                    } else {
                        None
                    };
                    rendered.and_then(|g| {
                        if g.width == 0 || g.height == 0 {
                            return None;
                        }
                        let (w, h, alpha) = if rotate_90_cw {
                            rotate_alpha_90_cw(&g.alpha, g.width, g.height)
                        } else {
                            (g.width, g.height, g.alpha)
                        };
                        let (offset_x, offset_y) = if is_corner_punct {
                            // 句号/顿号在竖排格内偏向右上角（传统日漫/中文竖排习惯）
                            let ox = (font_size * 0.62 - w as f32 * 0.5).round() as i32;
                            let oy = (font_size * 0.28 - h as f32 * 0.5).round() as i32;
                            (ox, oy)
                        } else {
                            let ox = ((font_size - w as f32) * 0.5).round() as i32;
                            let oy = ((cell_h - h as f32) * 0.5).round() as i32;
                            (ox, oy)
                        };
                        Some(PlacedGlyphBitmap {
                            x: offset_x,
                            y: offset_y,
                            width: w,
                            height: h,
                            alpha,
                        })
                    })
                } else {
                    None
                };

                if !cur_items.is_empty() {
                    cur_h += letter_spacing;
                }
                cur_h += cell_h;
                cur_items.push(ColGlyph {
                    byte_start,
                    byte_end,
                    bitmap: placed_bmp,
                    cell_height: cell_h,
                });
            }

            if !had_any_char {
                columns.push(WrappedCol {
                    items: Vec::new(),
                    content_h: 0.0,
                    visual_h: font_size,
                    byte_start: para_start,
                    byte_end: para_start,
                });
            } else if !cur_items.is_empty() {
                let bs = cur_items.first().unwrap().byte_start;
                let be = cur_items.last().unwrap().byte_end;
                let ch_val = cur_h.max(0.0);
                columns.push(WrappedCol {
                    items: cur_items,
                    content_h: ch_val,
                    visual_h: ch_val.max(font_size),
                    byte_start: bs,
                    byte_end: be,
                });
            }

            para_start += raw_col.len() + 1;
        }

        let num_cols = columns.len().max(1);
        let max_col_h = columns.iter().map(|c| c.visual_h).fold(font_size, f32::max);
        let content_w = font_size + (num_cols.saturating_sub(1) as f32) * col_advance;
        let container_w = max_width
            .map(|w| w.max(content_w))
            .unwrap_or(content_w)
            .max(font_size);
        let container_h = box_height
            .map(|h| h.max(max_col_h))
            .unwrap_or(max_col_h)
            .max(font_size);

        let mut glyphs = Vec::new();
        let mut decorations = Vec::new();
        let mut geom_lines = Vec::with_capacity(columns.len());
        let deco_thickness = (font_size * 0.065).max(1.0);

        for (col_idx, col) in columns.into_iter().enumerate() {
            // 第 0 列在最右侧，后续列逐列向左排布
            let col_x = container_w - font_size - (col_idx as f32) * col_advance;
            let align_offset_y = match data.align {
                CanvasTextAlign::Left => 0.0,
                CanvasTextAlign::Center => ((container_h - col.content_h) * 0.5).max(0.0),
                CanvasTextAlign::Right => (container_h - col.content_h).max(0.0),
            };
            let mut pen_y = align_offset_y;
            let mut cells = Vec::with_capacity(col.items.len());

            for (ci, item) in col.items.into_iter().enumerate() {
                if ci > 0 {
                    pen_y += letter_spacing;
                }
                cells.push(TextLayoutCell {
                    byte_start: item.byte_start,
                    byte_end: item.byte_end,
                    rect: [col_x, pen_y, font_size, item.cell_height],
                });
                if let Some(mut bmp) = item.bitmap {
                    bmp.x += col_x.round() as i32;
                    bmp.y += pen_y.round() as i32;
                    glyphs.push(bmp);
                }
                pen_y += item.cell_height;
            }

            if render_bitmaps && (data.underline || data.strikethrough) && !cells.is_empty() {
                let span_y0 = cells.first().unwrap().rect[1];
                let last = cells.last().unwrap();
                let span_y1 = last.rect[1] + last.rect[3];
                let span_h = (span_y1 - span_y0).max(0.0);
                if span_h > 0.0 {
                    if data.underline {
                        // 竖排下划线（傍线）绘制在列右侧
                        let ux = col_x + font_size - deco_thickness * 0.5;
                        decorations.push([ux, span_y0, deco_thickness, span_h]);
                    }
                    if data.strikethrough {
                        // 竖排删除线绘制在列中轴
                        let sx = col_x + font_size * 0.5 - deco_thickness * 0.5;
                        decorations.push([sx, span_y0, deco_thickness, span_h]);
                    }
                }
            }

            geom_lines.push(TextLayoutLine {
                line_index: col_idx,
                byte_start: col.byte_start,
                byte_end: col.byte_end,
                rect: [col_x, align_offset_y, font_size, col.content_h],
                baseline: col_x + font_size * 0.5,
                cells,
            });
        }

        PlacedTextLayout {
            geometry: TextLayoutGeometry {
                origin_x: data.origin_x,
                origin_y: data.origin_y,
                box_width: container_w,
                box_height: container_h,
                rotation_deg,
                vertical: true,
                ascent,
                descent,
                line_step: col_advance,
                text_len_bytes: data.text.len(),
                lines: geom_lines,
            },
            first_baseline_y: ascent,
            glyphs,
            decorations,
        }
    }
}

pub(super) struct PlacedGlyphBitmap {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) alpha: Vec<u8>,
}

pub(super) struct PlacedTextLayout {
    pub(super) geometry: TextLayoutGeometry,
    pub(super) first_baseline_y: f32,
    pub(super) glyphs: Vec<PlacedGlyphBitmap>,
    pub(super) decorations: Vec<[f32; 4]>,
}

pub(super) fn is_cjk_or_fullwidth(ch: char) -> bool {
    let c = ch as u32;
    (0x2E80..=0x9FFF).contains(&c)
        || (0xF900..=0xFAFF).contains(&c)
        || (0xFE10..=0xFE6F).contains(&c)
        || (0xFF00..=0xFFEF).contains(&c)
        || (0x20000..=0x2FA1F).contains(&c)
        || matches!(
            ch,
            '—' | '…' | '～' | '〜' | '「' | '」' | '『' | '』' | '【' | '】' | '《' | '》'
        )
}

/// 竖排时需要顺时针旋转 90° 的括号、破折号、省略号、长音符等标点。
pub(super) fn should_rotate_vertical(ch: char) -> bool {
    matches!(
        ch,
        '「' | '」'
            | '『'
            | '』'
            | '（'
            | '）'
            | '【'
            | '】'
            | '《'
            | '》'
            | '〈'
            | '〉'
            | '〔'
            | '〕'
            | '—'
            | '…'
            | 'ー'
            | '～'
            | '〜'
            | '('
            | ')'
            | '['
            | ']'
            | '{'
            | '}'
            | '-'
            | '–'
            | '~'
    )
}

/// 竖排中应偏向格子右上角的句号/逗号/顿号。
pub(super) fn is_vertical_corner_punctuation(ch: char) -> bool {
    matches!(ch, '。' | '、' | '，' | '．' | '｡' | '､')
}
