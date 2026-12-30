use serde::{Deserialize, Serialize};

/// 单个排版字符格子的布局几何信息（局部文本框坐标系）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLayoutCell {
    pub byte_start: usize,
    pub byte_end: usize,
    /// `[x, y, w, h]`（局部坐标系）。
    pub rect: [f32; 4],
}

/// 单行（横排）或单列（竖排）的布局几何信息（局部文本框坐标系）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLayoutLine {
    pub line_index: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    /// `[x, y, w, h]`（局部坐标系）。
    pub rect: [f32; 4],
    /// 横排时为基线 Y；竖排时为列中轴 X。
    pub baseline: f32,
    pub cells: Vec<TextLayoutCell>,
}

/// 文本框交互变换控点类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextHandleKind {
    NorthWest,
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    Rotate,
}

/// 画布空间中的文本框变换控点位置。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TextTransformHandle {
    pub kind: TextHandleKind,
    pub pos: [f32; 2],
}

/// 完整文本交互排版几何结构（支持横排/竖排、旋转坐标变换、光标定位、选区与 IME 下划线）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLayoutGeometry {
    pub origin_x: f32,
    pub origin_y: f32,
    pub box_width: f32,
    pub box_height: f32,
    pub rotation_deg: f32,
    pub vertical: bool,
    pub ascent: f32,
    pub descent: f32,
    pub line_step: f32,
    pub text_len_bytes: usize,
    pub lines: Vec<TextLayoutLine>,
}

impl TextLayoutGeometry {
    /// 将文本框局部坐标 `(lx, ly)` 映射到画布坐标 `[cx, cy]`。
    pub fn local_to_canvas(&self, lx: f32, ly: f32) -> [f32; 2] {
        if self.rotation_deg.abs() < 1e-4 {
            return [self.origin_x + lx, self.origin_y + ly];
        }
        let lcx = self.box_width * 0.5;
        let lcy = self.box_height * 0.5;
        let dx = lx - lcx;
        let dy = ly - lcy;
        let (sin, cos) = self.rotation_deg.to_radians().sin_cos();
        [
            self.origin_x + lcx + dx * cos - dy * sin,
            self.origin_y + lcy + dx * sin + dy * cos,
        ]
    }

    /// 将画布坐标 `(cx, cy)` 逆映射回文本框局部坐标 `[lx, ly]`。
    pub fn canvas_to_local(&self, cx: f32, cy: f32) -> [f32; 2] {
        if self.rotation_deg.abs() < 1e-4 {
            return [cx - self.origin_x, cy - self.origin_y];
        }
        let lcx = self.box_width * 0.5;
        let lcy = self.box_height * 0.5;
        let rx = cx - (self.origin_x + lcx);
        let ry = cy - (self.origin_y + lcy);
        let (sin, cos) = self.rotation_deg.to_radians().sin_cos();
        [lcx + rx * cos + ry * sin, lcy - rx * sin + ry * cos]
    }

    /// 返回文本框四角在画布空间中的坐标（顺时针：TL, TR, BR, BL）。
    pub fn box_corners_canvas(&self) -> [[f32; 2]; 4] {
        [
            self.local_to_canvas(0.0, 0.0),
            self.local_to_canvas(self.box_width, 0.0),
            self.local_to_canvas(self.box_width, self.box_height),
            self.local_to_canvas(0.0, self.box_height),
        ]
    }

    /// 返回 8 个缩放控点 + 1 个顶部中心上方 `rotate_offset_canvas` 处的旋转控点。
    pub fn handles_canvas(&self, rotate_offset_canvas: f32) -> Vec<TextTransformHandle> {
        let w = self.box_width;
        let h = self.box_height;
        let hw = w * 0.5;
        let hh = h * 0.5;
        let offset = if rotate_offset_canvas.is_finite() {
            rotate_offset_canvas.max(0.0)
        } else {
            0.0
        };
        let specs = [
            (TextHandleKind::NorthWest, 0.0, 0.0),
            (TextHandleKind::North, hw, 0.0),
            (TextHandleKind::NorthEast, w, 0.0),
            (TextHandleKind::East, w, hh),
            (TextHandleKind::SouthEast, w, h),
            (TextHandleKind::South, hw, h),
            (TextHandleKind::SouthWest, 0.0, h),
            (TextHandleKind::West, 0.0, hh),
            (TextHandleKind::Rotate, hw, -offset),
        ];
        specs
            .into_iter()
            .map(|(kind, lx, ly)| TextTransformHandle {
                kind,
                pos: self.local_to_canvas(lx, ly),
            })
            .collect()
    }

    /// 在画布坐标 `(cx, cy)` 处执行精确命中测试，返回最贴近的 UTF-8 字节索引。
    pub fn hit_test_canvas(&self, cx: f32, cy: f32) -> usize {
        if self.lines.is_empty() {
            return 0;
        }
        let [lx, ly] = self.canvas_to_local(cx, cy);
        let line_idx = self.pick_line_index_local(lx, ly);
        let line = &self.lines[line_idx];
        self.hit_test_in_line_local(line, if self.vertical { ly } else { lx })
    }

    /// 计算指定字节偏移处的光标线段（横排为竖线，竖排为横线，返回画布空间起止点）。
    pub fn caret_segment_canvas(&self, byte_offset: usize) -> ([f32; 2], [f32; 2]) {
        if self.lines.is_empty() {
            let len = (self.ascent + self.descent).max(1.0);
            return if self.vertical {
                (
                    self.local_to_canvas(0.0, 0.0),
                    self.local_to_canvas(len, 0.0),
                )
            } else {
                (
                    self.local_to_canvas(0.0, 0.0),
                    self.local_to_canvas(0.0, len),
                )
            };
        }
        let clamped = byte_offset.min(self.text_len_bytes);
        let line_idx = self.find_line_index_for_offset(clamped);
        let line = &self.lines[line_idx];
        let axis = self.caret_axis_in_line_local(line, clamped);
        if self.vertical {
            let x0 = line.rect[0];
            let x1 = line.rect[0] + line.rect[2].max(1.0);
            (
                self.local_to_canvas(x0, axis),
                self.local_to_canvas(x1, axis),
            )
        } else {
            let y0 = line.rect[1];
            let y1 = line.rect[1] + line.rect[3].max((self.ascent + self.descent).max(1.0));
            (
                self.local_to_canvas(axis, y0),
                self.local_to_canvas(axis, y1),
            )
        }
    }

    /// 计算字节区间 `[start_byte, end_byte)` 的跨行/跨列选区四边形列表（画布空间，TL/TR/BR/BL）。
    pub fn selection_quads_canvas(&self, start_byte: usize, end_byte: usize) -> Vec<[[f32; 2]; 4]> {
        let (s, e) = normalize_byte_range(start_byte, end_byte, self.text_len_bytes);
        if s == e {
            return Vec::new();
        }
        let mut quads = Vec::new();
        let empty_marker = (self.ascent * 0.35).max(4.0);
        for line in &self.lines {
            let mut first_cell: Option<&TextLayoutCell> = None;
            let mut last_cell: Option<&TextLayoutCell> = None;
            for cell in &line.cells {
                if cell.byte_end > s && cell.byte_start < e {
                    if first_cell.is_none() {
                        first_cell = Some(cell);
                    }
                    last_cell = Some(cell);
                }
            }
            if let (Some(first), Some(last)) = (first_cell, last_cell) {
                let (x0, y0, x1, y1) = if self.vertical {
                    (
                        line.rect[0],
                        first.rect[1],
                        line.rect[0] + line.rect[2],
                        last.rect[1] + last.rect[3],
                    )
                } else {
                    (
                        first.rect[0],
                        line.rect[1],
                        last.rect[0] + last.rect[2],
                        line.rect[1] + line.rect[3],
                    )
                };
                quads.push([
                    self.local_to_canvas(x0, y0),
                    self.local_to_canvas(x1, y0),
                    self.local_to_canvas(x1, y1),
                    self.local_to_canvas(x0, y1),
                ]);
            } else if line.cells.is_empty() && s <= line.byte_start && line.byte_end < e {
                // 跨行选区覆盖空行时，绘制窄高亮条以便用户感知选中了换行符
                let (x0, y0, x1, y1) = if self.vertical {
                    (
                        line.rect[0],
                        line.rect[1],
                        line.rect[0] + line.rect[2],
                        line.rect[1] + empty_marker,
                    )
                } else {
                    (
                        line.rect[0],
                        line.rect[1],
                        line.rect[0] + empty_marker,
                        line.rect[1] + line.rect[3],
                    )
                };
                quads.push([
                    self.local_to_canvas(x0, y0),
                    self.local_to_canvas(x1, y0),
                    self.local_to_canvas(x1, y1),
                    self.local_to_canvas(x0, y1),
                ]);
            }
        }
        quads
    }

    /// 计算 IME 预编辑区间的下划线线段列表（横排在行底部、竖排在列右侧，画布空间）。
    pub fn preedit_underlines_canvas(
        &self,
        start_byte: usize,
        end_byte: usize,
    ) -> Vec<([f32; 2], [f32; 2])> {
        let (s, e) = normalize_byte_range(start_byte, end_byte, self.text_len_bytes);
        if s == e {
            return Vec::new();
        }
        let mut segments = Vec::new();
        for line in &self.lines {
            let mut first_cell: Option<&TextLayoutCell> = None;
            let mut last_cell: Option<&TextLayoutCell> = None;
            for cell in &line.cells {
                if cell.byte_end > s && cell.byte_start < e {
                    if first_cell.is_none() {
                        first_cell = Some(cell);
                    }
                    last_cell = Some(cell);
                }
            }
            if let (Some(first), Some(last)) = (first_cell, last_cell) {
                if self.vertical {
                    let x = line.rect[0] + line.rect[2];
                    let y0 = first.rect[1];
                    let y1 = last.rect[1] + last.rect[3];
                    segments.push((self.local_to_canvas(x, y0), self.local_to_canvas(x, y1)));
                } else {
                    let y = line.rect[1] + line.rect[3];
                    let x0 = first.rect[0];
                    let x1 = last.rect[0] + last.rect[2];
                    segments.push((self.local_to_canvas(x0, y), self.local_to_canvas(x1, y)));
                }
            }
        }
        segments
    }

    /// 跨行（横排上下）或跨列（竖排左右，第 0 列在最右侧，`delta_lines = +1` 向左移至下一列）导航，
    /// 保持行内主轴坐标（横排为局部 X，竖排为局部 Y），返回 `(new_byte_offset, preserved_axis)`。
    pub fn move_cross_line(
        &self,
        byte_offset: usize,
        delta_lines: i32,
        preferred_axis: Option<f32>,
    ) -> (usize, f32) {
        if self.lines.is_empty() {
            return (0, preferred_axis.unwrap_or(0.0));
        }
        let clamped = byte_offset.min(self.text_len_bytes);
        let cur_idx = self.find_line_index_for_offset(clamped);
        let cur_axis = self.caret_axis_in_line_local(&self.lines[cur_idx], clamped);
        let target_axis = preferred_axis.filter(|v| v.is_finite()).unwrap_or(cur_axis);

        let target_idx_i = cur_idx as isize + delta_lines as isize;
        if target_idx_i < 0 {
            return (self.lines[0].byte_start, target_axis);
        }
        if target_idx_i >= self.lines.len() as isize {
            return (self.lines.last().unwrap().byte_end, target_axis);
        }
        let target_line = &self.lines[target_idx_i as usize];
        let new_offset = self.hit_test_in_line_local(target_line, target_axis);
        (new_offset, target_axis)
    }

    /// 返回 `byte_offset` 所在行/列的 `(byte_start, byte_end)`（用于 Home/End 及三击选行）。
    pub fn line_bounds_for_offset(&self, byte_offset: usize) -> (usize, usize) {
        if self.lines.is_empty() {
            return (0, 0);
        }
        let clamped = byte_offset.min(self.text_len_bytes);
        let line = &self.lines[self.find_line_index_for_offset(clamped)];
        (line.byte_start, line.byte_end)
    }

    fn pick_line_index_local(&self, lx: f32, ly: f32) -> usize {
        let mut best_idx = 0usize;
        let mut best_dist = f32::INFINITY;
        for (idx, line) in self.lines.iter().enumerate() {
            let (start, size, query) = if self.vertical {
                (line.rect[0], line.rect[2].max(1.0), lx)
            } else {
                (line.rect[1], line.rect[3].max(1.0), ly)
            };
            let end = start + size;
            if query >= start && query <= end {
                return idx;
            }
            let center = start + size * 0.5;
            let dist = (query - center).abs();
            if dist < best_dist {
                best_dist = dist;
                best_idx = idx;
            }
        }
        best_idx
    }

    fn hit_test_in_line_local(&self, line: &TextLayoutLine, axis_pos: f32) -> usize {
        if line.cells.is_empty() {
            return line.byte_start;
        }
        for cell in &line.cells {
            let (start, size) = if self.vertical {
                (cell.rect[1], cell.rect[3])
            } else {
                (cell.rect[0], cell.rect[2])
            };
            if axis_pos < start + size * 0.5 {
                return cell.byte_start;
            }
        }
        line.byte_end
    }

    fn find_line_index_for_offset(&self, clamped_offset: usize) -> usize {
        // 1. 优先匹配严格落在非空行区间 [byte_start, byte_end) 内的行（软换行边界优先归属下一行行首）
        for (idx, line) in self.lines.iter().enumerate() {
            if clamped_offset >= line.byte_start && clamped_offset < line.byte_end {
                return idx;
            }
        }
        // 2. 精确匹配空行（byte_start == byte_end == offset）
        for (idx, line) in self.lines.iter().enumerate() {
            if line.byte_start == clamped_offset && line.byte_end == clamped_offset {
                return idx;
            }
        }
        // 3. 匹配行尾（byte_end == offset）
        for (idx, line) in self.lines.iter().enumerate() {
            if line.byte_end == clamped_offset {
                return idx;
            }
        }
        // 4. 兜底：取最后一个 byte_start <= offset 的行
        let mut fallback = 0usize;
        for (idx, line) in self.lines.iter().enumerate() {
            if line.byte_start <= clamped_offset {
                fallback = idx;
            }
        }
        fallback
    }

    fn caret_axis_in_line_local(&self, line: &TextLayoutLine, clamped_offset: usize) -> f32 {
        if line.cells.is_empty() {
            return if self.vertical {
                line.rect[1]
            } else {
                line.rect[0]
            };
        }
        if clamped_offset <= line.byte_start {
            let first = &line.cells[0];
            return if self.vertical {
                first.rect[1]
            } else {
                first.rect[0]
            };
        }
        if clamped_offset >= line.byte_end {
            let last = line.cells.last().unwrap();
            return if self.vertical {
                last.rect[1] + last.rect[3]
            } else {
                last.rect[0] + last.rect[2]
            };
        }
        for cell in &line.cells {
            if clamped_offset <= cell.byte_start || clamped_offset < cell.byte_end {
                return if self.vertical {
                    cell.rect[1]
                } else {
                    cell.rect[0]
                };
            }
        }
        let last = line.cells.last().unwrap();
        if self.vertical {
            last.rect[1] + last.rect[3]
        } else {
            last.rect[0] + last.rect[2]
        }
    }
}

fn normalize_byte_range(start: usize, end: usize, max_len: usize) -> (usize, usize) {
    let a = start.min(max_len);
    let b = end.min(max_len);
    if a <= b { (a, b) } else { (b, a) }
}


// =========================================================================
// 文本导航与编码偏移纯函数
// =========================================================================

fn clamp_to_char_boundary_floor(text: &str, byte_offset: usize) -> usize {
    let mut idx = byte_offset.min(text.len());
    while idx > 0 && !text.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WordCharClass {
    Newline,
    Whitespace,
    LatinWord,
    CjkWord,
    Punctuation,
}

fn classify_word_char(ch: char) -> WordCharClass {
    if ch == '\n' || ch == '\r' {
        WordCharClass::Newline
    } else if ch.is_whitespace() {
        WordCharClass::Whitespace
    } else if is_cjk_word_char(ch) {
        WordCharClass::CjkWord
    } else if ch.is_alphanumeric() || ch == '_' {
        WordCharClass::LatinWord
    } else {
        WordCharClass::Punctuation
    }
}

fn is_cjk_word_char(ch: char) -> bool {
    let c = ch as u32;
    (0x3040..=0x30FF).contains(&c) // Hiragana & Katakana
        || (0x3400..=0x4DBF).contains(&c) // CJK Extension A
        || (0x4E00..=0x9FFF).contains(&c) // CJK Unified Ideographs
        || (0xAC00..=0xD7AF).contains(&c) // Hangul Syllables
        || (0xF900..=0xFAFF).contains(&c) // CJK Compatibility Ideographs
        || (0x20000..=0x2FA1F).contains(&c) // CJK Extensions B+
}

/// 返回前一个 UTF-8 字符起始字节偏移。
pub fn prev_char_offset(text: &str, byte_offset: usize) -> usize {
    let idx = clamp_to_char_boundary_floor(text, byte_offset);
    if idx == 0 {
        return 0;
    }
    text[..idx]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

/// 返回后一个 UTF-8 字符起始字节偏移。
pub fn next_char_offset(text: &str, byte_offset: usize) -> usize {
    let idx = clamp_to_char_boundary_floor(text, byte_offset);
    if idx >= text.len() {
        return text.len();
    }
    idx + text[idx..]
        .chars()
        .next()
        .map(|c| c.len_utf8())
        .unwrap_or(0)
}

/// 返回 `byte_offset` 所在词的 `(byte_start, byte_end)`（用于双击选词）。
pub fn word_bounds_at(text: &str, byte_offset: usize) -> (usize, usize) {
    if text.is_empty() {
        return (0, 0);
    }
    let mut idx = clamp_to_char_boundary_floor(text, byte_offset);
    if idx >= text.len() {
        idx = prev_char_offset(text, text.len());
    }
    let Some(pivot) = text[idx..].chars().next() else {
        return (0, 0);
    };
    let cls = classify_word_char(pivot);
    if cls == WordCharClass::Newline {
        return (idx, idx + pivot.len_utf8());
    }

    let mut start = idx;
    for (ci, ch) in text[..idx].char_indices().rev() {
        if classify_word_char(ch) == cls {
            start = ci;
        } else {
            break;
        }
    }

    let mut end = idx + pivot.len_utf8();
    for (rel, ch) in text[end..].char_indices() {
        if classify_word_char(ch) == cls {
            end = idx + pivot.len_utf8() + rel + ch.len_utf8();
        } else {
            break;
        }
    }
    (start, end)
}

/// 向左按词跳转（跳过左侧空白后越过前一个词/符号组）。
pub fn prev_word_offset(text: &str, byte_offset: usize) -> usize {
    let mut idx = clamp_to_char_boundary_floor(text, byte_offset);
    if idx == 0 {
        return 0;
    }
    // 跳过左侧空白与换行
    while idx > 0 {
        let prev = prev_char_offset(text, idx);
        let ch = text[prev..idx].chars().next().unwrap();
        let cls = classify_word_char(ch);
        if cls == WordCharClass::Whitespace || cls == WordCharClass::Newline {
            idx = prev;
        } else {
            break;
        }
    }
    if idx == 0 {
        return 0;
    }
    let prev = prev_char_offset(text, idx);
    let target_cls = classify_word_char(text[prev..idx].chars().next().unwrap());
    idx = prev;
    while idx > 0 {
        let p = prev_char_offset(text, idx);
        let ch = text[p..idx].chars().next().unwrap();
        if classify_word_char(ch) == target_cls {
            idx = p;
        } else {
            break;
        }
    }
    idx
}

/// 向右按词跳转（跳过右侧空白后越过当前/下一个词/符号组）。
pub fn next_word_offset(text: &str, byte_offset: usize) -> usize {
    let mut idx = clamp_to_char_boundary_floor(text, byte_offset);
    if idx >= text.len() {
        return text.len();
    }
    // 跳过右侧空白与换行
    while idx < text.len() {
        let ch = text[idx..].chars().next().unwrap();
        let cls = classify_word_char(ch);
        if cls == WordCharClass::Whitespace || cls == WordCharClass::Newline {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    if idx >= text.len() {
        return text.len();
    }
    let target_cls = classify_word_char(text[idx..].chars().next().unwrap());
    while idx < text.len() {
        let ch = text[idx..].chars().next().unwrap();
        if classify_word_char(ch) == target_cls {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    idx
}

/// 将 UTF-16 码元偏移转换为安全的 UTF-8 字节偏移（代理对中间位置安全对齐至字符起点）。
pub fn utf16_offset_to_utf8(text: &str, utf16_idx: usize) -> usize {
    if utf16_idx == 0 {
        return 0;
    }
    let mut acc = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        let next_acc = acc + ch.len_utf16();
        if utf16_idx < next_acc {
            return byte_idx;
        }
        if utf16_idx == next_acc {
            return byte_idx + ch.len_utf8();
        }
        acc = next_acc;
    }
    text.len()
}

/// 将 UTF-8 字节偏移转换为对应的 UTF-16 码元偏移。
pub fn utf8_offset_to_utf16(text: &str, utf8_idx: usize) -> usize {
    let idx = clamp_to_char_boundary_floor(text, utf8_idx);
    text[..idx].encode_utf16().count()
}

