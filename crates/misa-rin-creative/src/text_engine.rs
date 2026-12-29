//! 漫画横排/竖排文本排版、交互布局几何与描边栅格化引擎（纯 Rust 实现）。
//!
//! - 基于 `fontdb` + `swash` 自动加载系统字体（完整支持 `.ttf` / `.otf` / `.ttc` 字体集与 CJK 回退）；
//! - 完整属性：字体家族、字号 `6–1000 px`、行高 `0.50–3.00`、字距 `-100.0..200.0 px`、左/中/右对齐；
//! - 真实/合成粗体与斜体（优先匹配真粗体/真斜体字体面，缺失时自动启用轮廓斜切与水平偏置合成）；
//! - 下划线与删除线装饰（先写入正文蒙版再参与描边膨胀，确保描边包裹装饰线）；
//! - 横排 (`Horizontal`) 词级自动换行与漫画竖排 (`Vertical`) 区域高度自动换列；
//! - 旋转渲染（`rotation_deg == 0` 零开销直通，非零时围绕局部中心高质量旋转）；
//! - 完整交互布局几何 (`TextLayoutGeometry`)：命中测试、光标线段、跨行/跨列选区、IME 预编辑下划线、
//!   8+1 变换控点与 UTF-8/UTF-16/词边界导航辅助函数。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use swash::FontRef;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::{Format, Transform};
use thiserror::Error;

pub const TEXT_FONT_SIZE_MIN: f32 = 6.0;
pub const TEXT_FONT_SIZE_MAX: f32 = 1000.0;
pub const TEXT_LINE_HEIGHT_MIN: f32 = 0.50;
pub const TEXT_LINE_HEIGHT_MAX: f32 = 3.00;
pub const TEXT_LETTER_SPACING_MIN: f32 = -100.0;
pub const TEXT_LETTER_SPACING_MAX: f32 = 200.0;
pub const TEXT_STROKE_WIDTH_MIN: f32 = 0.5;
pub const TEXT_STROKE_WIDTH_MAX: f32 = 20.0;

/// 合成斜体倾斜因子（tan(12°) ≈ 0.21255656）。
/// `swash` 轮廓坐标系为 Y-up（`Origin::BottomLeft`），正值使字形顶部向右倾斜。
const SYNTH_ITALIC_SHEAR: f32 = 0.21255656;

const BOX_DIM_MAX: f32 = 16384.0;

#[derive(Debug, Error)]
pub enum TextEngineError {
    #[error("未找到任何可用字体（系统字体库为空且未注册内置字体）")]
    NoAvailableFont,
}

/// 文本排布方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CanvasTextOrientation {
    #[default]
    Horizontal,
    Vertical,
}

/// 文本对齐方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CanvasTextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// 文本图层数据模型（对应 `CanvasTextData`，可直接序列化保存以支持二次编辑）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasTextData {
    pub text: String,
    pub origin_x: f32,
    pub origin_y: f32,
    pub font_size: f32,
    pub font_family: String,
    /// 正文颜色 RGBA8。
    pub color: [u8; 4],
    pub line_height: f32,
    pub letter_spacing: f32,
    pub max_width: Option<f32>,
    pub align: CanvasTextAlign,
    pub orientation: CanvasTextOrientation,
    pub antialias: bool,
    pub stroke_enabled: bool,
    pub stroke_width: f32,
    /// 描边颜色 RGBA8。
    pub stroke_color: [u8; 4],
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strikethrough: bool,
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default)]
    pub box_height: Option<f32>,
}

impl Default for CanvasTextData {
    fn default() -> Self {
        Self {
            text: String::new(),
            origin_x: 0.0,
            origin_y: 0.0,
            font_size: 24.0,
            font_family: String::new(),
            color: [0, 0, 0, 255],
            line_height: 1.2,
            letter_spacing: 0.0,
            max_width: None,
            align: CanvasTextAlign::Left,
            orientation: CanvasTextOrientation::Horizontal,
            antialias: true,
            stroke_enabled: false,
            stroke_width: 2.0,
            stroke_color: [255, 255, 255, 255],
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            rotation_deg: 0.0,
            box_height: None,
        }
    }
}

impl CanvasTextData {
    pub fn clamped_font_size(&self) -> f32 {
        if self.font_size.is_finite() {
            self.font_size.clamp(TEXT_FONT_SIZE_MIN, TEXT_FONT_SIZE_MAX)
        } else {
            16.0
        }
    }

    pub fn clamped_line_height(&self) -> f32 {
        if self.line_height.is_finite() {
            self.line_height
                .clamp(TEXT_LINE_HEIGHT_MIN, TEXT_LINE_HEIGHT_MAX)
        } else {
            1.2
        }
    }

    pub fn clamped_letter_spacing(&self) -> f32 {
        if self.letter_spacing.is_finite() {
            self.letter_spacing
                .clamp(TEXT_LETTER_SPACING_MIN, TEXT_LETTER_SPACING_MAX)
        } else {
            0.0
        }
    }

    pub fn clamped_stroke_width(&self) -> f32 {
        if self.stroke_width.is_finite() {
            self.stroke_width
                .clamp(TEXT_STROKE_WIDTH_MIN, TEXT_STROKE_WIDTH_MAX)
        } else {
            1.0
        }
    }

    pub fn clamped_rotation_deg(&self) -> f32 {
        if self.rotation_deg.is_finite() {
            self.rotation_deg
        } else {
            0.0
        }
    }
}

/// 栅格化后的文本位图输出（Straight RGBA8，可直接贴入画布文本图层）。
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedTextBitmap {
    /// 像素缓冲宽度。
    pub width: u32,
    /// 像素缓冲高度。
    pub height: u32,
    /// 在画布中的左上角 X 坐标（像素）。
    pub left: i32,
    /// 在画布中的左上角 Y 坐标（像素）。
    pub top: i32,
    /// 首行基线相对位图顶部的 Y 偏移（像素）。
    pub baseline_y: f32,
    /// 逻辑排版包围盒宽度。
    pub bounds_width: f32,
    /// 逻辑排版包围盒高度。
    pub bounds_height: f32,
    /// RGBA8 像素数据，长度为 `width * height * 4`。
    pub pixels: Vec<u8>,
}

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

// =========================================================================
// 文本排版与栅格化引擎
// =========================================================================

#[derive(Clone)]
struct CachedFace {
    data: Arc<Vec<u8>>,
    index: u32,
}

/// 进程级共享系统字体数据库（避免反复扫描系统目录）。
static SYSTEM_FONT_DB: OnceLock<Arc<fontdb::Database>> = OnceLock::new();

/// 中日韩优先字体家族名（覆盖 macOS / iOS / Windows / Linux / Android 常见系统 UI 字体）。
const PREFERRED_CJK_FAMILIES: &[&str] = &[
    "PingFang SC",
    "PingFang TC",
    "PingFang HK",
    "Microsoft YaHei UI",
    "Microsoft YaHei",
    "Hiragino Sans GB",
    "Hiragino Sans",
    "STHeiti",
    "Heiti SC",
    "Songti SC",
    "SimHei",
    "SimSun",
    "Yu Gothic UI",
    "Yu Gothic",
    "Meiryo",
    "Apple SD Gothic Neo",
    "Malgun Gothic",
    "Noto Sans CJK SC",
    "Noto Sans SC",
    "Noto Sans CJK TC",
    "Noto Sans CJK JP",
    "Noto Sans CJK KR",
    "Source Han Sans SC",
    "WenQuanYi Micro Hei",
    "Arial Unicode MS",
];

/// 拉丁优先字体家族名（优先匹配当前操作系统的系统 UI 无衬线字体）。
#[cfg(any(target_os = "macos", target_os = "ios"))]
const PREFERRED_LATIN_FAMILIES: &[&str] = &[
    ".SF NS",
    "System Font",
    ".SFUI",
    "SF Pro Text",
    "Helvetica Neue",
    "Helvetica",
    "Arial",
    "Segoe UI",
    "Roboto",
    "Noto Sans",
];

#[cfg(target_os = "windows")]
const PREFERRED_LATIN_FAMILIES: &[&str] = &[
    "Segoe UI",
    "Arial",
    "Helvetica Neue",
    "Helvetica",
    "Roboto",
    "Noto Sans",
];

#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
const PREFERRED_LATIN_FAMILIES: &[&str] = &[
    "Roboto",
    "Inter",
    "Cantarell",
    "Ubuntu",
    "Noto Sans",
    "DejaVu Sans",
    "Liberation Sans",
    "Arial",
    "Helvetica Neue",
];

/// 系统已安装的可用矢量轮廓字体元数据（用于 3D 艺术字按需懒转换）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemOutlineFontInfo {
    pub family: String,
    pub path: Option<std::path::PathBuf>,
    pub face_index: u32,
    pub is_cjk_preferred: bool,
}

// Keep the same root, directory and face order as fontdb 0.23. Font
// selection breaks ties by insertion order. Fall back for linked trees.
#[cfg(any(windows, target_os = "macos"))]
fn load_system_fonts_parallel() -> Option<fontdb::Database> {
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    fn collect(dir: &Path, paths: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>) -> Option<()> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Some(());
        };
        for entry in entries.flatten() {
            let kind = entry.file_type().ok()?;
            let mut path = entry.path();
            if kind.is_symlink() {
                path = path.canonicalize().ok()?;
                if !path.is_file() {
                    return None;
                }
                if !seen.insert(path.clone()) {
                    continue;
                }
            } else if !seen.is_empty() && !seen.insert(path.clone()) {
                continue;
            }
            if kind.is_dir() {
                collect(&path, paths, seen)?;
            } else if (kind.is_file() || kind.is_symlink())
                && matches!(
                    path.extension().and_then(|s| s.to_str()),
                    Some("ttf" | "TTF" | "ttc" | "TTC" | "otf" | "OTF" | "otc" | "OTC")
                )
            {
                paths.push(path);
            }
        }
        Some(())
    }

    #[cfg(windows)]
    let dirs = {
        let system = std::env::var_os("SYSTEMROOT").unwrap_or_else(|| r"C:\Windows".into());
        let mut dirs = vec![PathBuf::from(system).join("Fonts")];
        if let Ok(profile) = std::env::var("USERPROFILE") {
            for area in ["Local", "Roaming"] {
                dirs.push(
                    PathBuf::from(&profile)
                        .join("AppData")
                        .join(area)
                        .join(r"Microsoft\Windows\Fonts"),
                );
            }
        }
        dirs
    };
    #[cfg(target_os = "macos")]
    let dirs = {
        let mut dirs = vec![
            PathBuf::from("/Library/Fonts"),
            PathBuf::from("/System/Library/Fonts"),
        ];
        if let Ok(entries) = std::fs::read_dir("/System/Library/AssetsV2") {
            for entry in entries.flatten() {
                if entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("com_apple_MobileAsset_Font")
                {
                    dirs.push(entry.path());
                }
            }
        }
        dirs.push(PathBuf::from("/Network/Library/Fonts"));
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Fonts"));
        }
        dirs
    };

    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        collect(&dir, &mut paths, &mut seen)?;
    }
    // Use a bounded set of scoped workers. The shared OnceLock may also be
    // requested by a Rayon worker, so it must never wait on that pool.
    let workers = std::thread::available_parallelism()
        .ok()?
        .get()
        .min(8)
        .min(paths.len().div_ceil(32));
    if workers < 2 || paths.len() < 64 {
        return None;
    }
    // A collection can cost much more than a single face. Hand out short
    // batches, then insert them in directory order, regardless of completion.
    let batch = paths.len().div_ceil(workers * 8).max(4);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let scan = || {
        let mut groups = Vec::new();
        loop {
            let start = next.fetch_add(batch, std::sync::atomic::Ordering::Relaxed);
            if start >= paths.len() {
                break;
            }
            let mut db = fontdb::Database::new();
            for path in &paths[start..(start + batch).min(paths.len())] {
                if let Err(e) = db.load_font_file(path) {
                    log::warn!("Failed to load font {}: {e}", path.display());
                }
            }
            groups.push((start, db));
        }
        groups
    };
    std::thread::scope(|scope| {
        let helpers: Vec<_> = (1..workers)
            .filter_map(|_| std::thread::Builder::new().spawn_scoped(scope, scan).ok())
            .collect();
        let mut groups = scan();
        for helper in helpers {
            groups.extend(helper.join().ok()?);
        }
        groups.sort_unstable_by_key(|part| part.0);
        let mut db = fontdb::Database::new();
        for (_, group) in groups {
            for face in group.faces() {
                db.push_face_info(face.clone());
            }
        }
        Some(db)
    })
}

#[cfg(all(any(windows, target_os = "macos"), test))]
#[test]
fn parallel_scan_preserves_the_system_font_database() {
    let Some(actual) = load_system_fonts_parallel() else {
        return;
    };
    let mut expected = fontdb::Database::new();
    expected.load_system_fonts();
    assert_eq!(actual.faces().count(), expected.faces().count());
    for (a, b) in actual.faces().zip(expected.faces()) {
        assert_eq!(a.id, b.id);
        assert_eq!(a.index, b.index);
        assert_eq!(a.families, b.families);
        assert_eq!(a.post_script_name, b.post_script_name);
        assert_eq!(
            (a.style, a.weight, a.stretch, a.monospaced),
            (b.style, b.weight, b.stretch, b.monospaced)
        );
        let (fontdb::Source::File(first), fontdb::Source::File(second)) = (&a.source, &b.source)
        else {
            panic!("expected system font files");
        };
        assert_eq!(first, second);
    }
}

fn shared_system_font_db() -> Arc<fontdb::Database> {
    SYSTEM_FONT_DB
        .get_or_init(|| {
            #[cfg(any(windows, target_os = "macos"))]
            if let Some(db) = load_system_fonts_parallel() {
                return Arc::new(db);
            }
            #[cfg(not(target_family = "wasm"))]
            let db = {
                let mut db = fontdb::Database::new();
                db.load_system_fonts();
                #[cfg(target_os = "ios")]
                for dir in [
                    "/System/Library/Fonts/Core",
                    "/System/Library/Fonts/CoreUI",
                    "/System/Library/Fonts/CoreAddition",
                ] {
                    db.load_fonts_dir(dir);
                }
                db
            };
            #[cfg(target_family = "wasm")]
            let db = fontdb::Database::new();
            Arc::new(db)
        })
        .clone()
}

fn is_cjk_family_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if PREFERRED_CJK_FAMILIES
        .iter()
        .any(|f| f.eq_ignore_ascii_case(name))
    {
        return true;
    }
    const KEYWORDS: &[&str] = &[
        "pingfang",
        "songti",
        "heiti",
        "kaiti",
        "fangsong",
        "yahei",
        "simsun",
        "simhei",
        "nsimsun",
        "dengxian",
        "youyuan",
        "lishu",
        "hiragino",
        "noto sans cjk",
        "noto serif cjk",
        "noto sans sc",
        "noto serif sc",
        "source han",
        "wenquanyi",
        "yu gothic",
        "meiryo",
        "malgun",
        "jhenghei",
        "cjk",
        "sc",
    ];
    if KEYWORDS.iter().any(|kw| {
        if *kw == "sc" {
            lower.ends_with(" sc")
        } else {
            lower.contains(kw)
        }
    }) {
        return true;
    }
    // 包含中文/日文假名/韩文字母的家族名本身通常即 CJK 字体
    name.chars().any(|ch| {
        ('\u{4E00}'..='\u{9FFF}').contains(&ch)
            || ('\u{3400}'..='\u{4DBF}').contains(&ch)
            || ('\u{3040}'..='\u{30FF}').contains(&ch)
            || ('\u{AC00}'..='\u{D7AF}').contains(&ch)
    })
}

fn is_skipped_outline_font(name: &str, path: Option<&std::path::Path>) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const BLOCKED_SUBSTRINGS: &[&str] = &[
        "emoji",
        "lastresort",
        "last resort",
        "apple braille",
        "keyboard",
        "webdings",
        "wingdings",
        "zapf dingbats",
    ];
    if BLOCKED_SUBSTRINGS.iter().any(|s| lower.contains(s)) {
        return true;
    }
    if let Some(p) = path {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        match ext.as_deref() {
            Some("ttf" | "otf" | "ttc" | "otc") => {}
            _ => return true,
        }
    }
    false
}

fn outline_face_preference_score(face: &fontdb::FaceInfo) -> i32 {
    let mut score = 0i32;
    if face.style == fontdb::Style::Normal {
        score += 40;
    }
    if face.stretch == fontdb::Stretch::Normal {
        score += 20;
    }
    let weight_diff = (i32::from(face.weight.0) - 400).abs();
    score -= weight_diff / 25;
    #[cfg(not(target_family = "wasm"))]
    if let fontdb::Source::File(p) | fontdb::Source::SharedFile(p, _) = &face.source {
        if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf") {
                score += 4;
            }
        }
    }
    score
}

/// 枚举系统已安装的可用矢量轮廓字体（去重、跳过隐藏/非轮廓字体，常用中文字体排在最前）。
pub fn list_system_outline_fonts() -> Vec<SystemOutlineFontInfo> {
    let db = shared_system_font_db();
    let mut best_by_key: HashMap<String, (i32, SystemOutlineFontInfo)> = HashMap::new();

    for face in db.faces() {
        let path: Option<std::path::PathBuf> = match &face.source {
            #[cfg(not(target_family = "wasm"))]
            fontdb::Source::File(p) | fontdb::Source::SharedFile(p, _) => Some(p.clone()),
            fontdb::Source::Binary(_) => None,
        };
        let Some(family) = face
            .families
            .iter()
            .find(|(n, _)| !n.trim().is_empty() && n.is_ascii())
            .or_else(|| face.families.iter().find(|(n, _)| !n.trim().is_empty()))
            .map(|(n, _)| n.trim().to_string())
        else {
            continue;
        };
        if is_skipped_outline_font(&family, path.as_deref()) {
            continue;
        }
        let key = family.to_ascii_lowercase();
        let score = outline_face_preference_score(face);
        let replace = best_by_key
            .get(&key)
            .map(|(prev_score, _)| score > *prev_score)
            .unwrap_or(true);
        if replace {
            let is_cjk = is_cjk_family_name(&family);
            best_by_key.insert(
                key,
                (
                    score,
                    SystemOutlineFontInfo {
                        family,
                        path,
                        face_index: face.index,
                        is_cjk_preferred: is_cjk,
                    },
                ),
            );
        }
    }

    let mut list: Vec<SystemOutlineFontInfo> =
        best_by_key.into_values().map(|(_, info)| info).collect();

    let rank = |info: &SystemOutlineFontInfo| -> (u8, usize, String) {
        if let Some(pos) = PREFERRED_CJK_FAMILIES
            .iter()
            .position(|f| f.eq_ignore_ascii_case(&info.family))
        {
            (0, pos, info.family.to_ascii_lowercase())
        } else if info.is_cjk_preferred {
            (1, 0, info.family.to_ascii_lowercase())
        } else if let Some(pos) = PREFERRED_LATIN_FAMILIES
            .iter()
            .position(|f| f.eq_ignore_ascii_case(&info.family))
        {
            (2, pos, info.family.to_ascii_lowercase())
        } else {
            (3, 0, info.family.to_ascii_lowercase())
        }
    };
    list.sort_by_cached_key(rank);
    list
}

/// 按家族名（及可选 `preferred_face_index`）从共享系统字体库读取原始 TTF/OTF/TTC 字节与面索引。
pub fn read_system_font_face_bytes(
    family: &str,
    preferred_face_index: Option<u32>,
) -> Option<(Vec<u8>, u32)> {
    with_system_font_face(family, preferred_face_index, |bytes, index| {
        (bytes.to_vec(), index)
    })
}

/// 借用指定字体及其面索引，探测单个字形时无需复制整个字体集。
pub fn with_system_font_face<T>(
    family: &str,
    preferred_face_index: Option<u32>,
    read: impl FnOnce(&[u8], u32) -> T,
) -> Option<T> {
    let trimmed = family.trim();
    if trimmed.is_empty() {
        return None;
    }
    let db = shared_system_font_db();
    let mut best: Option<(i32, fontdb::ID)> = None;
    for face in db.faces() {
        let matches = face
            .families
            .iter()
            .any(|(n, _)| n.trim().eq_ignore_ascii_case(trimmed));
        if !matches {
            continue;
        }
        let mut score = outline_face_preference_score(face);
        if preferred_face_index == Some(face.index) {
            score += 100;
        }
        if best.map(|(s, _)| score > s).unwrap_or(true) {
            best = Some((score, face.id));
        }
    }
    let (_, id) = best?;
    db.with_face_data(id, read)
}

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn font_probe_matches_owned_face_data() {
    assert_eq!(with_system_font_face("", None, |_, _| true), None);
    let db = shared_system_font_db();
    let mut checked = false;
    for face in db
        .faces()
        .filter(|face| face.index != 0)
        .take(1)
        .chain(db.faces().take(1))
    {
        let Some((family, _)) = face.families.first() else {
            continue;
        };
        let Some((owned, index)) = read_system_font_face_bytes(family, Some(face.index)) else {
            continue;
        };
        assert_eq!(index, face.index);
        let same = with_system_font_face(family, Some(face.index), |bytes, selected| {
            selected == index && bytes == owned.as_slice()
        });
        assert_eq!(same, Some(true));
        checked = true;
    }
    assert!(checked || db.faces().next().is_none());
}

/// 漫画横竖排文本排版与栅格化引擎。
pub struct TextEngine {
    db: Arc<fontdb::Database>,
    face_cache: HashMap<fontdb::ID, CachedFace>,
    preferred_cjk_ids: Vec<fontdb::ID>,
    preferred_latin_ids: Vec<fontdb::ID>,
    all_face_ids: Vec<fontdb::ID>,
    scale_ctx: ScaleContext,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new_with_system_fonts()
    }
}

impl TextEngine {
    /// 使用系统字体库初始化文本引擎。
    pub fn new_with_system_fonts() -> Self {
        let db = shared_system_font_db();
        let mut engine = Self {
            db,
            face_cache: HashMap::new(),
            preferred_cjk_ids: Vec::new(),
            preferred_latin_ids: Vec::new(),
            all_face_ids: Vec::new(),
            scale_ctx: ScaleContext::new(),
        };
        engine.rebuild_fallback_lists();
        engine
    }

    /// 创建空字体库实例（配合 `add_font_bytes` 手动注册自定义字体）。
    pub fn new_empty() -> Self {
        Self {
            db: Arc::new(fontdb::Database::new()),
            face_cache: HashMap::new(),
            preferred_cjk_ids: Vec::new(),
            preferred_latin_ids: Vec::new(),
            all_face_ids: Vec::new(),
            scale_ctx: ScaleContext::new(),
        }
    }

    /// 注册内存字体数据（`.ttf` / `.otf` / `.ttc`）。
    pub fn add_font_bytes(&mut self, bytes: Vec<u8>) {
        self.add_font_batch([bytes]);
    }

    /// 按给定顺序注册多份内存字体，仅重建一次回退列表。空批次继续共享系统字体库。
    pub fn add_font_batch(&mut self, fonts: impl IntoIterator<Item = Vec<u8>>) {
        let mut fonts = fonts.into_iter();
        let Some(first) = fonts.next() else {
            return;
        };
        let db = Arc::make_mut(&mut self.db);
        db.load_font_data(first);
        for bytes in fonts {
            db.load_font_data(bytes);
        }
        self.rebuild_fallback_lists();
    }

    /// 列出已加载的去重字体家族名称。
    pub fn available_families(&self) -> Vec<String> {
        let mut seen = std::collections::BTreeSet::new();
        for face in self.db.faces() {
            for (name, _) in &face.families {
                if !name.trim().is_empty() {
                    seen.insert(name.clone());
                }
            }
        }
        seen.into_iter().collect()
    }

    /// 返回最匹配当前操作系统与语言区域（`zh-Hans` / `zh-Hant` / `ja` / `ko` / `en`）的系统 UI 字体家族名。
    /// 直接命中系统默认无衬线界面字体，避免回退时出现中英文字体混排错位或错误地区字形。
    pub fn system_ui_font_family(&self, locale: &str) -> String {
        let loc = locale.trim().to_ascii_lowercase();
        let is_zh_hant = loc.starts_with("zh-hant")
            || loc.starts_with("zh-tw")
            || loc.starts_with("zh-hk")
            || loc.starts_with("zh-mo");
        let is_zh_hans = loc.starts_with("zh") && !is_zh_hant;
        let is_ja = loc.starts_with("ja");
        let is_ko = loc.starts_with("ko");

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let candidates: &[&str] = if is_zh_hant {
            &[
                "PingFang TC",
                "PingFang HK",
                "PingFang SC",
                ".SF NS",
                "System Font",
            ]
        } else if is_zh_hans {
            &[
                "PingFang SC",
                "Hiragino Sans GB",
                "STHeiti",
                ".SF NS",
                "System Font",
            ]
        } else if is_ja {
            &[
                "Hiragino Sans",
                "Hiragino Kaku Gothic ProN",
                "PingFang SC",
                ".SF NS",
                "System Font",
            ]
        } else if is_ko {
            &[
                "Apple SD Gothic Neo",
                "PingFang SC",
                ".SF NS",
                "System Font",
            ]
        } else {
            &[
                ".SF NS",
                "System Font",
                ".SFUI",
                "SF Pro Text",
                "PingFang SC",
                "Helvetica Neue",
            ]
        };

        #[cfg(target_os = "windows")]
        let candidates: &[&str] = if is_zh_hant {
            &[
                "Microsoft JhengHei UI",
                "Microsoft JhengHei",
                "Microsoft YaHei UI",
                "Segoe UI",
            ]
        } else if is_zh_hans {
            &["Microsoft YaHei UI", "Microsoft YaHei", "Segoe UI", "SimHei"]
        } else if is_ja {
            &["Yu Gothic UI", "Meiryo UI", "Meiryo", "Segoe UI"]
        } else if is_ko {
            &["Malgun Gothic", "Segoe UI"]
        } else {
            &["Segoe UI", "Microsoft YaHei UI", "Arial"]
        };

        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
        let candidates: &[&str] = if is_zh_hant {
            &[
                "Noto Sans CJK TC",
                "Noto Sans TC",
                "Source Han Sans TC",
                "Noto Sans CJK SC",
                "Roboto",
                "Noto Sans",
            ]
        } else if is_zh_hans {
            &[
                "Noto Sans CJK SC",
                "Noto Sans SC",
                "Source Han Sans SC",
                "WenQuanYi Micro Hei",
                "Roboto",
                "Noto Sans",
            ]
        } else if is_ja {
            &[
                "Noto Sans CJK JP",
                "Noto Sans JP",
                "Source Han Sans JP",
                "Roboto",
                "Noto Sans",
            ]
        } else if is_ko {
            &[
                "Noto Sans CJK KR",
                "Noto Sans KR",
                "Source Han Sans KR",
                "Roboto",
                "Noto Sans",
            ]
        } else {
            &[
                "Roboto",
                "Inter",
                "Cantarell",
                "Ubuntu",
                "Noto Sans",
                "DejaVu Sans",
                "Liberation Sans",
            ]
        };

        for &family in candidates {
            if self.query_family(family).is_some() {
                return family.to_string();
            }
        }
        String::new()
    }

    fn rebuild_fallback_lists(&mut self) {
        self.preferred_cjk_ids.clear();
        self.preferred_latin_ids.clear();
        self.all_face_ids.clear();

        for &family in PREFERRED_CJK_FAMILIES {
            if let Some(id) = self.query_family(family) {
                if !self.preferred_cjk_ids.contains(&id) {
                    self.preferred_cjk_ids.push(id);
                }
            }
        }
        for &family in PREFERRED_LATIN_FAMILIES {
            if let Some(id) = self.query_family(family) {
                if !self.preferred_latin_ids.contains(&id) {
                    self.preferred_latin_ids.push(id);
                }
            }
        }
        // A face ID is unique. Keep regular faces first in two stable,
        // linear passes without searching the growing output vector.
        for regular in [true, false] {
            for face in self.db.faces() {
                let normal =
                    face.style == fontdb::Style::Normal && face.weight == fontdb::Weight::NORMAL;
                if normal == regular {
                    self.all_face_ids.push(face.id);
                }
            }
        }
    }

    fn face_style_flags(&self, id: fontdb::ID) -> (bool, bool) {
        let Some(face) = self.db.face(id) else {
            return (false, false);
        };
        let has_bold = face.weight.0 >= 600;
        let has_italic = matches!(face.style, fontdb::Style::Italic | fontdb::Style::Oblique);
        (has_bold, has_italic)
    }

    fn query_family(&self, family: &str) -> Option<fontdb::ID> {
        self.query_family_styled(family, false, false)
            .map(|(id, _, _)| id)
    }

    /// 优先匹配带有真实粗体/斜体的字体面，返回 `(face_id, has_bold, has_italic)`。
    fn query_family_styled(
        &self,
        family: &str,
        bold: bool,
        italic: bool,
    ) -> Option<(fontdb::ID, bool, bool)> {
        let trimmed = family.trim();
        if trimmed.is_empty() {
            return None;
        }
        let desired_weight = if bold {
            fontdb::Weight::BOLD
        } else {
            fontdb::Weight::NORMAL
        };
        let desired_style = if italic {
            fontdb::Style::Italic
        } else {
            fontdb::Style::Normal
        };

        let query = fontdb::Query {
            families: &[fontdb::Family::Name(trimmed)],
            weight: desired_weight,
            stretch: fontdb::Stretch::Normal,
            style: desired_style,
        };
        let mut matched = self.db.query(&query);

        // 若请求斜体但 Italic 未命中真实斜体，额外尝试 Oblique
        if italic {
            let needs_oblique = matched
                .map(|id| !self.face_style_flags(id).1)
                .unwrap_or(true);
            if needs_oblique {
                let oblique_query = fontdb::Query {
                    families: &[fontdb::Family::Name(trimmed)],
                    weight: desired_weight,
                    stretch: fontdb::Stretch::Normal,
                    style: fontdb::Style::Oblique,
                };
                if let Some(ob_id) = self.db.query(&oblique_query) {
                    let (ob_bold, ob_italic) = self.face_style_flags(ob_id);
                    if ob_italic {
                        let cur_bold = matched
                            .map(|id| self.face_style_flags(id).0)
                            .unwrap_or(false);
                        if !bold || ob_bold || !cur_bold {
                            matched = Some(ob_id);
                        }
                    }
                }
            }
        }

        if let Some(id) = matched {
            let (has_bold, has_italic) = self.face_style_flags(id);
            return Some((id, has_bold, has_italic));
        }

        // 大小写不敏感匹配并按粗体/斜体贴合度择优
        let lower = trimmed.to_lowercase();
        let mut best: Option<(i32, fontdb::ID, bool, bool)> = None;
        for face in self.db.faces() {
            if !face
                .families
                .iter()
                .any(|(name, _)| name.to_lowercase() == lower)
            {
                continue;
            }
            let has_bold = face.weight.0 >= 600;
            let has_italic = matches!(face.style, fontdb::Style::Italic | fontdb::Style::Oblique);
            let mut score = 0i32;
            if has_bold == bold {
                score += 4000;
            }
            if has_italic == italic {
                score += 4000;
            }
            if face.stretch == fontdb::Stretch::Normal {
                score += 200;
            }
            score -= (face.weight.0 as i32 - desired_weight.0 as i32).abs();
            if best.map(|(s, _, _, _)| score > s).unwrap_or(true) {
                best = Some((score, face.id, has_bold, has_italic));
            }
        }
        best.map(|(_, id, hb, hi)| (id, hb, hi))
    }

    fn load_face_data(&mut self, id: fontdb::ID) -> Option<CachedFace> {
        if let Some(cached) = self.face_cache.get(&id) {
            return Some(cached.clone());
        }
        let loaded = self.db.with_face_data(id, |bytes, index| CachedFace {
            data: Arc::new(bytes.to_vec()),
            index,
        })?;
        self.face_cache.insert(id, loaded.clone());
        Some(loaded)
    }

    fn try_face_glyph(&mut self, id: fontdb::ID, ch: char) -> Option<(fontdb::ID, u16)> {
        let cached = self.load_face_data(id)?;
        let font = FontRef::from_index(&cached.data, cached.index as usize)?;
        let gid = font.charmap().map(ch);
        if gid != 0 { Some((id, gid)) } else { None }
    }

    /// 尝试为回退字体寻找同家族中匹配的真粗体/真斜体面，否则保留原面并标记合成标志。
    fn upgrade_face_style_for_char(
        &mut self,
        base_id: fontdb::ID,
        base_gid: u16,
        ch: char,
        bold: bool,
        italic: bool,
    ) -> (fontdb::ID, u16, bool, bool) {
        let (has_bold, has_italic) = self.face_style_flags(base_id);
        let need_bold = bold && !has_bold;
        let need_italic = italic && !has_italic;
        if !need_bold && !need_italic {
            return (base_id, base_gid, false, false);
        }

        let family_name = self
            .db
            .face(base_id)
            .and_then(|f| f.families.first().map(|(n, _)| n.clone()));
        if let Some(fam) = family_name {
            if let Some((styled_id, shb, shi)) = self.query_family_styled(&fam, bold, italic) {
                if styled_id != base_id {
                    if let Some((fid, gid)) = self.try_face_glyph(styled_id, ch) {
                        return (fid, gid, bold && !shb, italic && !shi);
                    }
                }
            }
        }
        (base_id, base_gid, need_bold, need_italic)
    }

    fn resolve_glyph_face_styled(
        &mut self,
        ch: char,
        requested: Option<(fontdb::ID, bool, bool)>,
        bold: bool,
        italic: bool,
    ) -> Option<(
        fontdb::ID,
        u16,
        bool, /*synth_bold*/
        bool, /*synth_italic*/
    )> {
        let requested_id = requested.map(|(id, _, _)| id);
        if let Some((req_id, has_bold, has_italic)) = requested {
            if let Some((fid, gid)) = self.try_face_glyph(req_id, ch) {
                return Some((fid, gid, bold && !has_bold, italic && !has_italic));
            }
        }

        let is_cjk = is_cjk_or_fullwidth(ch);
        let primary_list: Vec<fontdb::ID> = if is_cjk {
            self.preferred_cjk_ids.clone()
        } else {
            self.preferred_latin_ids.clone()
        };
        for id in primary_list {
            if Some(id) == requested_id {
                continue;
            }
            if let Some((fid, gid)) = self.try_face_glyph(id, ch) {
                return Some(self.upgrade_face_style_for_char(fid, gid, ch, bold, italic));
            }
        }

        let secondary_list: Vec<fontdb::ID> = if is_cjk {
            self.preferred_latin_ids.clone()
        } else {
            self.preferred_cjk_ids.clone()
        };
        for id in secondary_list {
            if Some(id) == requested_id {
                continue;
            }
            if let Some((fid, gid)) = self.try_face_glyph(id, ch) {
                return Some(self.upgrade_face_style_for_char(fid, gid, ch, bold, italic));
            }
        }

        // 最后兜底扫描系统字体库中的其余字体（限制扫描前 160 个常规面避免极端耗时）
        let scan_ids: Vec<fontdb::ID> = self.all_face_ids.iter().take(160).copied().collect();
        for id in scan_ids {
            if Some(id) == requested_id {
                continue;
            }
            if let Some((fid, gid)) = self.try_face_glyph(id, ch) {
                return Some(self.upgrade_face_style_for_char(fid, gid, ch, bold, italic));
            }
        }

        None
    }

    fn primary_metrics(&mut self, requested_id: Option<fontdb::ID>, font_size: f32) -> (f32, f32) {
        let candidate = requested_id
            .or_else(|| self.preferred_cjk_ids.first().copied())
            .or_else(|| self.preferred_latin_ids.first().copied())
            .or_else(|| self.all_face_ids.first().copied());
        if let Some(id) = candidate {
            if let Some(cached) = self.load_face_data(id) {
                if let Some(font) = FontRef::from_index(&cached.data, cached.index as usize) {
                    let m = font.metrics(&[]).scale(font_size);
                    if m.ascent > 0.0 {
                        return (m.ascent, m.descent.abs());
                    }
                }
            }
        }
        (font_size * 0.82, font_size * 0.18)
    }

    #[allow(clippy::too_many_arguments)]
    fn rasterize_glyph(
        &mut self,
        face_id: fontdb::ID,
        glyph_id: u16,
        font_size: f32,
        antialias: bool,
        synth_bold: bool,
        synth_italic: bool,
        render_bitmap: bool,
    ) -> Option<RasterizedGlyph> {
        let cached = self.load_face_data(face_id)?;
        let font = FontRef::from_index(&cached.data, cached.index as usize)?;
        let mut advance = font
            .glyph_metrics(&[])
            .scale(font_size)
            .advance_width(glyph_id);
        let bold_radius = synth_bold_radius(font_size);
        if synth_bold {
            advance += bold_radius * 0.5;
        }

        if !render_bitmap {
            return Some(RasterizedGlyph {
                advance,
                left: 0,
                top: 0,
                width: 0,
                height: 0,
                alpha: Vec::new(),
            });
        }

        let mut scaler = self
            .scale_ctx
            .builder(font)
            .size(font_size)
            .hint(antialias && !synth_italic)
            .build();
        let mut render = Render::new(&[Source::Outline]);
        render.format(Format::Alpha);
        if synth_italic {
            render.transform(Some(Transform::new(
                1.0,
                0.0,
                SYNTH_ITALIC_SHEAR,
                1.0,
                0.0,
                0.0,
            )));
        }
        let image = render.render(&mut scaler, glyph_id);

        match image {
            Some(img) => {
                let (width, height, alpha) =
                    if synth_bold && img.placement.width > 0 && img.placement.height > 0 {
                        apply_synthetic_bold_alpha(
                            &img.data,
                            img.placement.width,
                            img.placement.height,
                            bold_radius,
                            antialias,
                        )
                    } else {
                        (img.placement.width, img.placement.height, img.data)
                    };
                Some(RasterizedGlyph {
                    advance,
                    left: img.placement.left,
                    top: img.placement.top,
                    width,
                    height,
                    alpha,
                })
            }
            None => Some(RasterizedGlyph {
                advance,
                left: 0,
                top: 0,
                width: 0,
                height: 0,
                alpha: Vec::new(),
            }),
        }
    }

    /// 排版并栅格化文本，返回带包围盒和 RGBA8 像素的 `RenderedTextBitmap`。
    pub fn rasterize(
        &mut self,
        data: &CanvasTextData,
    ) -> Result<RenderedTextBitmap, TextEngineError> {
        self.rasterize_with_geometry(data).map(|(bmp, _)| bmp)
    }

    /// 仅计算文本交互布局几何（空文本及无字体库环境下亦永不失败）。
    pub fn layout_geometry(&mut self, data: &CanvasTextData) -> TextLayoutGeometry {
        self.compute_layout(data, false).geometry
    }

    /// 同时返回栅格化 RGBA8 位图与完整交互布局几何（保证渲染与交互坐标 100% 一致）。
    pub fn rasterize_with_geometry(
        &mut self,
        data: &CanvasTextData,
    ) -> Result<(RenderedTextBitmap, TextLayoutGeometry), TextEngineError> {
        if self.all_face_ids.is_empty() {
            return Err(TextEngineError::NoAvailableFont);
        }

        let placed = self.compute_layout(data, true);
        let geom = placed.geometry;

        if data.text.is_empty() {
            let w = (geom.box_width.ceil() as u32).max(1);
            let h = (geom.box_height.ceil() as u32).max(1);
            return Ok((
                RenderedTextBitmap {
                    width: w,
                    height: h,
                    left: data.origin_x.floor() as i32,
                    top: data.origin_y.floor() as i32,
                    baseline_y: geom.ascent,
                    bounds_width: geom.box_width,
                    bounds_height: geom.box_height,
                    pixels: vec![0u8; (w * h * 4) as usize],
                },
                geom,
            ));
        }

        let stroke_pad = if data.stroke_enabled {
            data.clamped_stroke_width().ceil() as i32 + 2
        } else {
            1
        };

        // 计算覆盖所有实际字形位图 + 装饰线 + 排版逻辑框 + 描边扩展的安全像素包围盒
        let mut min_x = 0.0_f32;
        let mut min_y = 0.0_f32;
        let mut max_x = geom.box_width.max(1.0);
        let mut max_y = geom.box_height.max(1.0);

        for g in &placed.glyphs {
            if g.width > 0 && g.height > 0 {
                min_x = min_x.min(g.x as f32);
                min_y = min_y.min(g.y as f32);
                max_x = max_x.max((g.x + g.width as i32) as f32);
                max_y = max_y.max((g.y + g.height as i32) as f32);
            }
        }
        for d in &placed.decorations {
            if d[2] > 0.0 && d[3] > 0.0 {
                min_x = min_x.min(d[0]);
                min_y = min_y.min(d[1]);
                max_x = max_x.max(d[0] + d[2]);
                max_y = max_y.max(d[1] + d[3]);
            }
        }

        let box_left = min_x.floor() as i32 - stroke_pad;
        let box_top = min_y.floor() as i32 - stroke_pad;
        let box_right = max_x.ceil() as i32 + stroke_pad;
        let box_bottom = max_y.ceil() as i32 + stroke_pad;
        let width = (box_right - box_left).max(1) as u32;
        let height = (box_bottom - box_top).max(1) as u32;
        let pixel_count = (width as usize) * (height as usize);

        // 1. 栅格化正文填充 Alpha 蒙版（含字形与下划线/删除线）
        let mut fill_mask = vec![0u8; pixel_count];
        for g in &placed.glyphs {
            if g.width == 0 || g.height == 0 {
                continue;
            }
            let dst_x0 = g.x - box_left;
            let dst_y0 = g.y - box_top;
            for gy in 0..g.height as i32 {
                let dy = dst_y0 + gy;
                if dy < 0 || dy >= height as i32 {
                    continue;
                }
                let src_row = (gy as usize) * (g.width as usize);
                let dst_row = (dy as usize) * (width as usize);
                for gx in 0..g.width as i32 {
                    let dx = dst_x0 + gx;
                    if dx < 0 || dx >= width as i32 {
                        continue;
                    }
                    let mut a = g.alpha[src_row + gx as usize];
                    if !data.antialias {
                        a = if a >= 128 { 255 } else { 0 };
                    }
                    if a == 0 {
                        continue;
                    }
                    let idx = dst_row + dx as usize;
                    // Max/union 合并防止字距为负时相邻字形重叠产生暗边
                    if a > fill_mask[idx] {
                        fill_mask[idx] = a;
                    }
                }
            }
        }

        for rect in &placed.decorations {
            rasterize_rect_into_mask(
                &mut fill_mask,
                width as usize,
                height as usize,
                rect[0] - box_left as f32,
                rect[1] - box_top as f32,
                rect[2],
                rect[3],
                data.antialias,
            );
        }

        // 2. 若启用描边，基于正文 Alpha 蒙版（含装饰线）做精准圆盘距离场膨胀，先铺描边层再叠正文填充层
        let mut pixels = vec![0u8; pixel_count * 4];
        if data.stroke_enabled {
            let stroke_radius = data.clamped_stroke_width();
            let stroke_mask = dilate_alpha_disk(
                &fill_mask,
                width as usize,
                height as usize,
                stroke_radius,
                data.antialias,
            );
            composite_fill_and_stroke(
                &mut pixels,
                &fill_mask,
                Some(&stroke_mask),
                data.color,
                data.stroke_color,
            );
        } else {
            composite_fill_and_stroke(&mut pixels, &fill_mask, None, data.color, data.stroke_color);
        }

        let base_left = data.origin_x.floor() as i32 + box_left;
        let base_top = data.origin_y.floor() as i32 + box_top;
        let rotation_deg = data.clamped_rotation_deg();

        if rotation_deg.abs() < 1e-4 {
            return Ok((
                RenderedTextBitmap {
                    width,
                    height,
                    left: base_left,
                    top: base_top,
                    baseline_y: placed.first_baseline_y - box_top as f32,
                    bounds_width: geom.box_width,
                    bounds_height: geom.box_height,
                    pixels,
                },
                geom,
            ));
        }

        // 3. 非零旋转：围绕局部中心高质量旋转渲染后的 RGBA 位图
        let pivot_x = data.origin_x + geom.box_width * 0.5;
        let pivot_y = data.origin_y + geom.box_height * 0.5;
        let (rot_left, rot_top, rot_w, rot_h, rot_pixels) = rotate_rgba_around_pivot(
            &pixels,
            width,
            height,
            base_left,
            base_top,
            pivot_x,
            pivot_y,
            rotation_deg,
            data.antialias,
        );
        let baseline_canvas = geom.local_to_canvas(0.0, placed.first_baseline_y);

        Ok((
            RenderedTextBitmap {
                width: rot_w,
                height: rot_h,
                left: rot_left,
                top: rot_top,
                baseline_y: baseline_canvas[1] - rot_top as f32,
                bounds_width: geom.box_width,
                bounds_height: geom.box_height,
                pixels: rot_pixels,
            },
            geom,
        ))
    }

    fn compute_layout(&mut self, data: &CanvasTextData, render_bitmaps: bool) -> PlacedTextLayout {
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
                    self.rasterize_glyph(
                        fid,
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
                        self.rasterize_glyph(
                            fid,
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

struct RasterizedGlyph {
    advance: f32,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    alpha: Vec<u8>,
}

struct PlacedGlyphBitmap {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    alpha: Vec<u8>,
}

struct PlacedTextLayout {
    geometry: TextLayoutGeometry,
    first_baseline_y: f32,
    glyphs: Vec<PlacedGlyphBitmap>,
    decorations: Vec<[f32; 4]>,
}

fn synth_bold_radius(font_size: f32) -> f32 {
    (font_size * 0.028).clamp(0.6, 3.0)
}

/// 合成粗体：按字号自适应半径做水平偏置 max-union 叠加（无暗边，抗锯齿平滑）。
fn apply_synthetic_bold_alpha(
    src: &[u8],
    width: u32,
    height: u32,
    radius: f32,
    antialias: bool,
) -> (u32, u32, Vec<u8>) {
    let extra_w = radius.ceil() as u32;
    let new_w = width + extra_w;
    let mut dst = vec![0u8; (new_w * height) as usize];
    let full_steps = if antialias {
        radius.floor() as u32
    } else {
        radius.round().max(1.0) as u32
    };
    let frac = if antialias {
        (radius - radius.floor()).clamp(0.0, 1.0)
    } else {
        0.0
    };

    for y in 0..height {
        let s_row = (y * width) as usize;
        let d_row = (y * new_w) as usize;
        for x in 0..width {
            let a = src[s_row + x as usize];
            if a == 0 {
                continue;
            }
            for step in 0..=full_steps {
                let dx = x + step;
                if dx < new_w {
                    let idx = d_row + dx as usize;
                    if a > dst[idx] {
                        dst[idx] = a;
                    }
                }
            }
            if frac > 1e-4 {
                let dx = x + full_steps + 1;
                if dx < new_w {
                    let contrib = ((a as f32) * frac).round().clamp(0.0, 255.0) as u8;
                    let idx = d_row + dx as usize;
                    if contrib > dst[idx] {
                        dst[idx] = contrib;
                    }
                }
            }
        }
    }

    (new_w, height, dst)
}

#[allow(clippy::too_many_arguments)]
fn rasterize_rect_into_mask(
    mask: &mut [u8],
    mask_w: usize,
    mask_h: usize,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    antialias: bool,
) {
    if rw <= 0.0 || rh <= 0.0 {
        return;
    }
    let rx2 = rx + rw;
    let ry2 = ry + rh;
    let x_start = (rx.floor() as isize).max(0) as usize;
    let x_end = (rx2.ceil() as isize).min(mask_w as isize).max(0) as usize;
    let y_start = (ry.floor() as isize).max(0) as usize;
    let y_end = (ry2.ceil() as isize).min(mask_h as isize).max(0) as usize;

    for y in y_start..y_end {
        let py0 = y as f32;
        let py1 = py0 + 1.0;
        let cov_y = (py1.min(ry2) - py0.max(ry)).clamp(0.0, 1.0);
        if cov_y <= 0.0 {
            continue;
        }
        let row = y * mask_w;
        for x in x_start..x_end {
            let px0 = x as f32;
            let px1 = px0 + 1.0;
            let cov_x = (px1.min(rx2) - px0.max(rx)).clamp(0.0, 1.0);
            let cov = cov_x * cov_y;
            let a = if antialias {
                (cov * 255.0).round().clamp(0.0, 255.0) as u8
            } else if cov >= 0.5 {
                255
            } else {
                0
            };
            if a > mask[row + x] {
                mask[row + x] = a;
            }
        }
    }
}

/// 围绕画布空间支点 `(pivot_x, pivot_y)` 旋转 Straight RGBA8 位图。
/// 抗锯齿模式在预乘 Alpha 空间做双线性插值（杜绝半透明黑边）；非抗锯齿模式使用最近邻采样（保持二值 Alpha）。
#[allow(clippy::too_many_arguments)]
fn rotate_rgba_around_pivot(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    src_left: i32,
    src_top: i32,
    pivot_x: f32,
    pivot_y: f32,
    rotation_deg: f32,
    antialias: bool,
) -> (i32, i32, u32, u32, Vec<u8>) {
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    let x0 = src_left as f32;
    let y0 = src_top as f32;
    let x1 = x0 + src_w as f32;
    let y1 = y0 + src_h as f32;
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (cx, cy) in corners {
        let dx = cx - pivot_x;
        let dy = cy - pivot_y;
        let rx = pivot_x + dx * cos - dy * sin;
        let ry = pivot_y + dx * sin + dy * cos;
        min_x = min_x.min(rx);
        min_y = min_y.min(ry);
        max_x = max_x.max(rx);
        max_y = max_y.max(ry);
    }

    let pad = if antialias { 1 } else { 0 };
    let dst_left = min_x.floor() as i32 - pad;
    let dst_top = min_y.floor() as i32 - pad;
    let dst_right = max_x.ceil() as i32 + pad;
    let dst_bottom = max_y.ceil() as i32 + pad;
    let dst_w = (dst_right - dst_left).max(1) as u32;
    let dst_h = (dst_bottom - dst_top).max(1) as u32;
    let mut dst = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];

    let sw_i = src_w as i32;
    let sh_i = src_h as i32;
    let sample_premul = |ix: i32, iy: i32| -> [f32; 4] {
        if ix < 0 || iy < 0 || ix >= sw_i || iy >= sh_i {
            return [0.0; 4];
        }
        let idx = ((iy as usize) * (src_w as usize) + (ix as usize)) * 4;
        let a = src[idx + 3] as f32 / 255.0;
        [
            src[idx] as f32 * a,
            src[idx + 1] as f32 * a,
            src[idx + 2] as f32 * a,
            a,
        ]
    };

    for dy in 0..dst_h {
        let pcy = (dst_top + dy as i32) as f32 + 0.5;
        let ry = pcy - pivot_y;
        for dx in 0..dst_w {
            let pcx = (dst_left + dx as i32) as f32 + 0.5;
            let rx = pcx - pivot_x;

            // 逆旋转回原图画布空间
            let scx = pivot_x + rx * cos + ry * sin;
            let scy = pivot_y - rx * sin + ry * cos;
            let fx = scx - x0 - 0.5;
            let fy = scy - y0 - 0.5;

            let dst_idx = ((dy as usize) * (dst_w as usize) + (dx as usize)) * 4;
            if !antialias {
                let ix = fx.round() as i32;
                let iy = fy.round() as i32;
                if ix >= 0 && iy >= 0 && ix < sw_i && iy < sh_i {
                    let s_idx = ((iy as usize) * (src_w as usize) + (ix as usize)) * 4;
                    dst[dst_idx..dst_idx + 4].copy_from_slice(&src[s_idx..s_idx + 4]);
                }
            } else {
                let x_lo = fx.floor() as i32;
                let y_lo = fy.floor() as i32;
                if x_lo + 1 < 0 || y_lo + 1 < 0 || x_lo >= sw_i || y_lo >= sh_i {
                    continue;
                }
                let tx = fx - x_lo as f32;
                let ty = fy - y_lo as f32;
                let w00 = (1.0 - tx) * (1.0 - ty);
                let w10 = tx * (1.0 - ty);
                let w01 = (1.0 - tx) * ty;
                let w11 = tx * ty;

                let p00 = sample_premul(x_lo, y_lo);
                let p10 = sample_premul(x_lo + 1, y_lo);
                let p01 = sample_premul(x_lo, y_lo + 1);
                let p11 = sample_premul(x_lo + 1, y_lo + 1);

                let a = p00[3] * w00 + p10[3] * w10 + p01[3] * w01 + p11[3] * w11;
                if a <= 1e-6 {
                    continue;
                }
                let inv_a = 1.0 / a;
                let r = (p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11) * inv_a;
                let g = (p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11) * inv_a;
                let b = (p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11) * inv_a;

                dst[dst_idx] = r.round().clamp(0.0, 255.0) as u8;
                dst[dst_idx + 1] = g.round().clamp(0.0, 255.0) as u8;
                dst[dst_idx + 2] = b.round().clamp(0.0, 255.0) as u8;
                dst[dst_idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    (dst_left, dst_top, dst_w, dst_h, dst)
}

fn is_cjk_or_fullwidth(ch: char) -> bool {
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
fn should_rotate_vertical(ch: char) -> bool {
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
fn is_vertical_corner_punctuation(ch: char) -> bool {
    matches!(ch, '。' | '、' | '，' | '．' | '｡' | '､')
}

/// 将单通道 Alpha 位图顺时针旋转 90°。
fn rotate_alpha_90_cw(src: &[u8], w: u32, h: u32) -> (u32, u32, Vec<u8>) {
    let new_w = h;
    let new_h = w;
    let mut dst = vec![0u8; (new_w * new_h) as usize];
    for y in 0..h {
        for x in 0..w {
            let val = src[(y * w + x) as usize];
            let nx = h - 1 - y;
            let ny = x;
            dst[(ny * new_w + nx) as usize] = val;
        }
    }
    (new_w, new_h, dst)
}

/// 精准圆盘距离场膨胀（支持亚像素半径与抗锯齿柔边）。
fn dilate_alpha_disk(
    src: &[u8],
    width: usize,
    height: usize,
    radius: f32,
    antialias: bool,
) -> Vec<u8> {
    let r_ceil = radius.ceil() as isize;
    let mut kernel: Vec<(isize, isize, f32)> = Vec::new();
    let max_d = if antialias { radius + 0.75 } else { radius };
    for dy in -r_ceil..=r_ceil {
        for dx in -r_ceil..=r_ceil {
            let dist = ((dx * dx + dy * dy) as f32).sqrt();
            if dist <= max_d {
                let weight = if antialias {
                    (radius + 0.5 - dist).clamp(0.0, 1.0)
                } else if dist <= radius {
                    1.0
                } else {
                    0.0
                };
                if weight > 0.0 {
                    kernel.push((dx, dy, weight));
                }
            }
        }
    }

    let mut dst = vec![0u8; width * height];
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let s = src[row + x];
            if s == 0 {
                continue;
            }
            let s_f = s as f32;
            for &(dx, dy, w) in &kernel {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx < 0 || ny < 0 || nx >= width as isize || ny >= height as isize {
                    continue;
                }
                let contrib = (s_f * w).round().clamp(0.0, 255.0) as u8;
                let n_idx = (ny as usize) * width + (nx as usize);
                if contrib > dst[n_idx] {
                    dst[n_idx] = contrib;
                }
            }
        }
    }
    if !antialias {
        for v in &mut dst {
            *v = if *v >= 128 { 255 } else { 0 };
        }
    }
    dst
}

/// 先绘制描边层，再用 Porter-Duff `src-over` 合成正文填充层到 Straight RGBA8 缓冲。
fn composite_fill_and_stroke(
    out_rgba: &mut [u8],
    fill_mask: &[u8],
    stroke_mask: Option<&[u8]>,
    fill_color: [u8; 4],
    stroke_color: [u8; 4],
) {
    let f_alpha_mul = fill_color[3] as f32 / 255.0;
    let s_alpha_mul = stroke_color[3] as f32 / 255.0;

    for i in 0..fill_mask.len() {
        let fa = (fill_mask[i] as f32 / 255.0) * f_alpha_mul;
        let sa = stroke_mask
            .map(|m| (m[i] as f32 / 255.0) * s_alpha_mul)
            .unwrap_or(0.0);

        if fa <= 0.0 && sa <= 0.0 {
            continue;
        }

        // 先底色 = stroke，再前景 = fill 覆盖在 stroke 之上
        let out_a = fa + sa * (1.0 - fa);
        if out_a <= 1e-6 {
            continue;
        }
        let inv_out_a = 1.0 / out_a;
        let r = (fill_color[0] as f32 * fa + stroke_color[0] as f32 * sa * (1.0 - fa)) * inv_out_a;
        let g = (fill_color[1] as f32 * fa + stroke_color[1] as f32 * sa * (1.0 - fa)) * inv_out_a;
        let b = (fill_color[2] as f32 * fa + stroke_color[2] as f32 * sa * (1.0 - fa)) * inv_out_a;

        let base = i * 4;
        out_rgba[base] = r.round().clamp(0.0, 255.0) as u8;
        out_rgba[base + 1] = g.round().clamp(0.0, 255.0) as u8;
        out_rgba[base + 2] = b.round().clamp(0.0, 255.0) as u8;
        out_rgba[base + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn batch_registration_keeps_system_faces_private_and_in_order() {
        let shared = shared_system_font_db();
        let mut batch = TextEngine::new_with_system_fonts();
        batch.add_font_batch([]);
        assert!(Arc::ptr_eq(&batch.db, &shared));
        let system_faces = shared.faces().count();
        let mut individual = TextEngine::new_with_system_fonts();
        let mut fonts = vec![Vec::new()];
        // Use small installed fonts when available. Include malformed data
        // between valid files to exercise continuation after a parse error.
        for face in shared.faces() {
            if let Some(Some(data)) = shared.with_face_data(face.id, |bytes, _| {
                (bytes.len() < 2_000_000).then(|| bytes.to_vec())
            }) {
                fonts.push(data);
                fonts.push(vec![0, 1, 2]);
                if fonts.len() >= 5 {
                    break;
                }
            }
        }
        let have_font = fonts.len() > 1;
        for bytes in &fonts {
            individual.add_font_bytes(bytes.clone());
        }
        batch.add_font_batch(fonts);
        assert_eq!(shared.faces().count(), system_faces);
        if have_font {
            assert!(batch.db.faces().count() > system_faces);
        }
        assert_eq!(batch.available_families(), individual.available_families());
        assert_eq!(batch.preferred_cjk_ids, individual.preferred_cjk_ids);
        assert_eq!(batch.preferred_latin_ids, individual.preferred_latin_ids);
        assert_eq!(batch.all_face_ids, individual.all_face_ids);
        let mut expected: Vec<_> = batch.db.faces().collect();
        expected.sort_by_key(|f| {
            f.style != fontdb::Style::Normal || f.weight != fontdb::Weight::NORMAL
        });
        let ids: Vec<_> = expected.iter().map(|f| f.id).collect();
        assert_eq!(batch.all_face_ids, ids);
    }

    fn count_nonzero_alpha(bmp: &RenderedTextBitmap) -> usize {
        bmp.pixels.chunks_exact(4).filter(|px| px[3] > 0).count()
    }

    fn sum_alpha(bmp: &RenderedTextBitmap) -> u64 {
        bmp.pixels.chunks_exact(4).map(|px| px[3] as u64).sum()
    }

    #[test]
    fn test_horizontal_text_with_stroke_and_cjk() {
        let mut engine = TextEngine::new_with_system_fonts();
        let data = CanvasTextData {
            text: "你好世界\nHello Manga!".to_string(),
            origin_x: 20.0,
            origin_y: 30.0,
            font_size: 32.0,
            color: [20, 20, 20, 255],
            line_height: 1.3,
            letter_spacing: 2.0,
            align: CanvasTextAlign::Center,
            orientation: CanvasTextOrientation::Horizontal,
            antialias: true,
            stroke_enabled: true,
            stroke_width: 3.0,
            stroke_color: [255, 255, 255, 255],
            ..Default::default()
        };

        let bmp = engine
            .rasterize(&data)
            .expect("horizontal rasterize failed");
        assert!(bmp.width > 40 && bmp.height > 40);
        assert_eq!(bmp.pixels.len(), (bmp.width * bmp.height * 4) as usize);
        let filled = count_nonzero_alpha(&bmp);
        assert!(
            filled > 200,
            "expected substantial painted pixels, got {filled}"
        );

        // 检查同时存在白色描边像素与深色正文像素
        let has_stroke_white = bmp
            .pixels
            .chunks_exact(4)
            .any(|p| p[3] > 200 && p[0] > 230 && p[1] > 230 && p[2] > 230);
        let has_fill_dark = bmp
            .pixels
            .chunks_exact(4)
            .any(|p| p[3] > 200 && p[0] < 60 && p[1] < 60 && p[2] < 60);
        assert!(has_stroke_white, "expected visible white stroke pixels");
        assert!(has_fill_dark, "expected visible dark fill pixels");
    }

    #[test]
    fn test_vertical_manga_text_and_hard_edge_no_antialias() {
        let mut engine = TextEngine::new_with_system_fonts();
        let data = CanvasTextData {
            text: "「漫画竖排测试。」\n第二列AB".to_string(),
            font_size: 28.0,
            color: [0, 0, 0, 255],
            line_height: 1.25,
            letter_spacing: 1.0,
            orientation: CanvasTextOrientation::Vertical,
            antialias: false,
            stroke_enabled: true,
            stroke_width: 2.0,
            stroke_color: [255, 0, 0, 255],
            ..Default::default()
        };

        let bmp = engine.rasterize(&data).expect("vertical rasterize failed");
        assert!(
            bmp.height > bmp.width,
            "vertical manga text should be taller than wide"
        );
        assert!(count_nonzero_alpha(&bmp) > 150);

        // 关闭抗锯齿时，所有像素 Alpha 必须为二值 0 或 255
        for px in bmp.pixels.chunks_exact(4) {
            assert!(
                px[3] == 0 || px[3] == 255,
                "non-antialiased text must produce binary alpha, got {}",
                px[3]
            );
        }
    }

    #[test]
    fn test_font_size_max_and_bold_italic_underline_strikethrough() {
        assert_eq!(TEXT_FONT_SIZE_MAX, 1000.0);
        let big = CanvasTextData {
            font_size: 800.0,
            ..Default::default()
        };
        assert_eq!(big.clamped_font_size(), 800.0);

        let mut engine = TextEngine::new_with_system_fonts();
        let base = CanvasTextData {
            text: "Hello 世界".to_string(),
            font_size: 36.0,
            color: [0, 0, 0, 255],
            ..Default::default()
        };
        let base_bmp = engine.rasterize(&base).unwrap();
        let base_alpha = sum_alpha(&base_bmp);

        // 粗体应增加墨量
        let bold_data = CanvasTextData {
            bold: true,
            ..base.clone()
        };
        let bold_bmp = engine.rasterize(&bold_data).unwrap();
        assert!(
            sum_alpha(&bold_bmp) > base_alpha,
            "bold text should have more inked alpha than regular"
        );

        // 下划线 + 删除线应增加墨量，且描边应包住装饰线
        let deco_data = CanvasTextData {
            underline: true,
            strikethrough: true,
            stroke_enabled: true,
            stroke_width: 2.0,
            stroke_color: [255, 0, 0, 255],
            ..base.clone()
        };
        let deco_bmp = engine.rasterize(&deco_data).unwrap();
        assert!(sum_alpha(&deco_bmp) > base_alpha);
        let has_red_stroke = deco_bmp
            .pixels
            .chunks_exact(4)
            .any(|p| p[3] > 200 && p[0] > 220 && p[1] < 40 && p[2] < 40);
        assert!(has_red_stroke);

        // 合成斜体方向校验：对竖杆字符 'I'，上半部质心 X 必须大于下半部质心 X（向右前倾 '/'）
        let synth_italic_test = CanvasTextData {
            text: "I".to_string(),
            font_size: 80.0,
            font_family: "NonExistentFamilyFallback".to_string(),
            italic: true,
            ..Default::default()
        };
        let italic_bmp = engine.rasterize(&synth_italic_test).unwrap();
        let mid_y = italic_bmp.height / 2;
        let mut top_wx = 0.0_f64;
        let mut top_w = 0.0_f64;
        let mut bot_wx = 0.0_f64;
        let mut bot_w = 0.0_f64;
        for y in 0..italic_bmp.height {
            for x in 0..italic_bmp.width {
                let a = italic_bmp.pixels[((y * italic_bmp.width + x) * 4 + 3) as usize] as f64;
                if a > 0.0 {
                    if y < mid_y {
                        top_wx += x as f64 * a;
                        top_w += a;
                    } else {
                        bot_wx += x as f64 * a;
                        bot_w += a;
                    }
                }
            }
        }
        assert!(top_w > 0.0 && bot_w > 0.0);
        let top_cx = top_wx / top_w;
        let bot_cx = bot_wx / bot_w;
        assert!(
            top_cx > bot_cx + 1.0,
            "italic glyph top ({top_cx:.2}) should lean right of bottom ({bot_cx:.2})"
        );

        // 竖排下划线 + 删除线也应正常增加墨量
        let vert_base = CanvasTextData {
            text: "竖排装饰".to_string(),
            font_size: 32.0,
            orientation: CanvasTextOrientation::Vertical,
            ..Default::default()
        };
        let vert_deco = CanvasTextData {
            underline: true,
            strikethrough: true,
            ..vert_base.clone()
        };
        assert!(
            sum_alpha(&engine.rasterize(&vert_deco).unwrap())
                > sum_alpha(&engine.rasterize(&vert_base).unwrap())
        );
    }

    #[test]
    fn test_word_wrap_horizontal_and_auto_column_wrap_vertical() {
        let mut engine = TextEngine::new_with_system_fonts();

        // 横排词级换行：拉丁单词不应被腰斩
        let h_data = CanvasTextData {
            text: "Hello world manga".to_string(),
            font_size: 24.0,
            max_width: Some(120.0),
            box_height: Some(200.0),
            ..Default::default()
        };
        let h_geom = engine.layout_geometry(&h_data);
        assert!(
            h_geom.lines.len() >= 2,
            "expected word wrap into multiple lines, got {}",
            h_geom.lines.len()
        );
        assert!(h_geom.box_width >= 120.0);
        assert!(h_geom.box_height >= 200.0);
        // 第一行不应在 "world" 中间截断（应在 "Hello " 之后断行）
        let first_slice = &h_data.text[h_geom.lines[0].byte_start..h_geom.lines[0].byte_end];
        assert!(
            first_slice.trim_end() == "Hello" || first_slice.trim_end() == "Hello world",
            "unexpected word wrap boundary: {first_slice:?}"
        );

        // 竖排区域高度自动换列：超出 box_height 时换到左侧下一列
        let v_data = CanvasTextData {
            text: "甲乙丙丁戊己庚辛".to_string(),
            font_size: 30.0,
            line_height: 1.2,
            orientation: CanvasTextOrientation::Vertical,
            box_height: Some(100.0),
            max_width: Some(200.0),
            ..Default::default()
        };
        let v_geom = engine.layout_geometry(&v_data);
        assert!(
            v_geom.lines.len() >= 2,
            "expected vertical auto column wrap, got {} cols",
            v_geom.lines.len()
        );
        assert!(v_geom.box_width >= 200.0);
        assert!(v_geom.box_height >= 100.0);
        // 第 0 列在最右侧，第 1 列在其左侧
        assert!(
            v_geom.lines[0].rect[0] > v_geom.lines[1].rect[0],
            "col 0 (x={}) should be to the right of col 1 (x={})",
            v_geom.lines[0].rect[0],
            v_geom.lines[1].rect[0]
        );
    }

    #[test]
    fn test_rotation_rendering_and_zero_rotation_compat() {
        let mut engine = TextEngine::new_with_system_fonts();
        let data_zero = CanvasTextData {
            text: "ROTATE TEST".to_string(),
            origin_x: 100.0,
            origin_y: 80.0,
            font_size: 36.0,
            color: [10, 20, 30, 255],
            rotation_deg: 0.0,
            ..Default::default()
        };
        let (bmp0, geom0) = engine.rasterize_with_geometry(&data_zero).unwrap();
        assert!(bmp0.width > bmp0.height);

        // 旋转 90° 后，宽高应近似互换
        let data_90 = CanvasTextData {
            rotation_deg: 90.0,
            ..data_zero.clone()
        };
        let (bmp90, geom90) = engine.rasterize_with_geometry(&data_90).unwrap();
        assert!(
            bmp90.height > bmp90.width,
            "90-deg rotated horizontal text should become taller ({}x{})",
            bmp90.width,
            bmp90.height
        );
        assert!(count_nonzero_alpha(&bmp90) > 100);

        // 旋转 + 非抗锯齿仍保持二值 Alpha
        let data_45_hard = CanvasTextData {
            rotation_deg: 45.0,
            antialias: false,
            ..data_zero.clone()
        };
        let bmp45 = engine.rasterize(&data_45_hard).unwrap();
        for px in bmp45.pixels.chunks_exact(4) {
            assert!(px[3] == 0 || px[3] == 255);
        }

        // local_to_canvas <-> canvas_to_local 往返精度
        let pt = geom90.local_to_canvas(12.5, 18.25);
        let back = geom90.canvas_to_local(pt[0], pt[1]);
        assert!((back[0] - 12.5).abs() < 1e-3 && (back[1] - 18.25).abs() < 1e-3);

        // 旋转控点距离顶部中点严格等于 rotate_offset_canvas
        let handles = geom90.handles_canvas(28.0);
        assert_eq!(handles.len(), 9);
        let north = handles
            .iter()
            .find(|h| h.kind == TextHandleKind::North)
            .unwrap()
            .pos;
        let rot = handles
            .iter()
            .find(|h| h.kind == TextHandleKind::Rotate)
            .unwrap()
            .pos;
        let dist = ((rot[0] - north[0]).powi(2) + (rot[1] - north[1]).powi(2)).sqrt();
        assert!(
            (dist - 28.0).abs() < 1e-3,
            "rotate handle distance was {dist}"
        );
        assert_eq!(geom0.box_corners_canvas().len(), 4);
    }

    #[test]
    fn test_horizontal_geometry_hit_test_caret_selection_preedit_and_cross_line() {
        let mut engine = TextEngine::new_with_system_fonts();
        let data = CanvasTextData {
            text: "Hello\n\nWorld!".to_string(),
            origin_x: 50.0,
            origin_y: 40.0,
            font_size: 28.0,
            rotation_deg: 25.0,
            ..Default::default()
        };
        let geom = engine.layout_geometry(&data);
        assert_eq!(geom.lines.len(), 3);
        assert_eq!(geom.line_bounds_for_offset(0), (0, 5));
        assert_eq!(geom.line_bounds_for_offset(6), (6, 6)); // 空行
        assert_eq!(geom.line_bounds_for_offset(7), (7, 13));

        // 命中测试：点击首字左半格 -> 0，右半格 -> 1（含旋转！）
        let c0 = &geom.lines[0].cells[0];
        let left_pt =
            geom.local_to_canvas(c0.rect[0] + c0.rect[2] * 0.2, c0.rect[1] + c0.rect[3] * 0.5);
        let right_pt =
            geom.local_to_canvas(c0.rect[0] + c0.rect[2] * 0.8, c0.rect[1] + c0.rect[3] * 0.5);
        assert_eq!(geom.hit_test_canvas(left_pt[0], left_pt[1]), 0);
        assert_eq!(geom.hit_test_canvas(right_pt[0], right_pt[1]), 1);

        // 点击行末右侧外部 -> 返回该行 byte_end (5)
        let after_l0 = geom.local_to_canvas(geom.box_width + 40.0, geom.lines[0].rect[1] + 5.0);
        assert_eq!(geom.hit_test_canvas(after_l0[0], after_l0[1]), 5);

        // 跨行移动（经过空行仍保留 preferred_axis）
        let (at_empty, axis) = geom.move_cross_line(3, 1, None);
        assert_eq!(at_empty, 6);
        let (at_line2, _) = geom.move_cross_line(at_empty, 1, Some(axis));
        assert!(at_line2 > 7 && at_line2 <= 13);

        // 跨多行选区 quads（包含空行）
        let quads = geom.selection_quads_canvas(2, 10);
        assert_eq!(quads.len(), 3);

        // IME 预编辑下划线
        let preedit = geom.preedit_underlines_canvas(7, 12);
        assert_eq!(preedit.len(), 1);

        // 空文本几何与光标永不失败
        let empty = CanvasTextData {
            text: String::new(),
            origin_x: 15.0,
            origin_y: 25.0,
            font_size: 32.0,
            max_width: Some(240.0),
            box_height: Some(120.0),
            ..Default::default()
        };
        let empty_geom = engine.layout_geometry(&empty);
        assert_eq!(empty_geom.box_width, 240.0);
        assert_eq!(empty_geom.box_height, 120.0);
        let (p0, p1) = empty_geom.caret_segment_canvas(0);
        assert!((p0[0] - 15.0).abs() < 1e-3);
        assert!(p1[1] - p0[1] >= 30.0);
    }

    #[test]
    fn test_vertical_geometry_hit_test_caret_selection_and_cross_column() {
        let mut engine = TextEngine::new_with_system_fonts();
        let data = CanvasTextData {
            text: "甲乙丙\n丁戊己".to_string(),
            origin_x: 100.0,
            origin_y: 60.0,
            font_size: 30.0,
            orientation: CanvasTextOrientation::Vertical,
            ..Default::default()
        };
        let geom = engine.layout_geometry(&data);
        assert!(geom.vertical);
        assert_eq!(geom.lines.len(), 2);
        // 第 0 列在最右侧
        assert!(geom.lines[0].rect[0] > geom.lines[1].rect[0]);

        // 竖排上半格 / 下半格命中测试
        let c0 = &geom.lines[0].cells[0]; // '甲' (0..3)
        let top_pt =
            geom.local_to_canvas(c0.rect[0] + c0.rect[2] * 0.5, c0.rect[1] + c0.rect[3] * 0.2);
        let bot_pt =
            geom.local_to_canvas(c0.rect[0] + c0.rect[2] * 0.5, c0.rect[1] + c0.rect[3] * 0.8);
        assert_eq!(geom.hit_test_canvas(top_pt[0], top_pt[1]), 0);
        assert_eq!(geom.hit_test_canvas(bot_pt[0], bot_pt[1]), "甲".len());

        // 竖排光标为横线
        let (cp0, cp1) = geom.caret_segment_canvas("甲".len());
        assert!((cp0[1] - cp1[1]).abs() < 1e-3);
        assert!((cp1[0] - cp0[0] - 30.0).abs() < 1e-3);

        // 竖排向左（delta_lines = +1）移动至下一列，保持 Y 位置
        let col0_second = "甲".len(); // 第 0 列第 2 字 '乙' 起点
        let (col1_target, axis_y) = geom.move_cross_line(col0_second, 1, None);
        let col1_expected = "甲乙丙\n丁".len(); // 第 1 列第 2 字 '戊' 起点
        assert_eq!(col1_target, col1_expected);
        let (back_col0, _) = geom.move_cross_line(col1_target, -1, Some(axis_y));
        assert_eq!(back_col0, col0_second);

        // 竖排跨列选区与右侧预编辑下划线
        let quads = geom.selection_quads_canvas(3, "甲乙丙\n丁戊".len());
        assert_eq!(quads.len(), 2);
        let preedit = geom.preedit_underlines_canvas(0, "甲乙".len());
        assert_eq!(preedit.len(), 1);
        // 预编辑线应在列右侧（x == col0.x + col0.w）
        let expected_x = data.origin_x + geom.lines[0].rect[0] + geom.lines[0].rect[2];
        assert!((preedit[0].0[0] - expected_x).abs() < 1e-3);
        assert!(preedit[0].1[1] > preedit[0].0[1]);
    }

    #[test]
    fn test_word_char_and_utf16_navigation_helpers() {
        let s = "Hello 世界! foo_bar\nA😀B";
        // prev/next char
        let p_world = "Hello ".len();
        let after_shi = next_char_offset(s, p_world);
        assert_eq!(&s[p_world..after_shi], "世");
        assert_eq!(prev_char_offset(s, after_shi), p_world);

        // word bounds
        assert_eq!(word_bounds_at(s, 2), (0, 5)); // "Hello"
        assert_eq!(
            word_bounds_at(s, p_world),
            (p_world, p_world + "世界".len())
        );
        let foo_pos = s.find("foo_bar").unwrap();
        assert_eq!(word_bounds_at(s, foo_pos + 3), (foo_pos, foo_pos + 7));

        // prev/next word
        let n1 = next_word_offset("hello world  foo", 0);
        assert_eq!(n1, 5);
        let n2 = next_word_offset("hello world  foo", n1);
        assert_eq!(n2, 11);
        let n3 = next_word_offset("hello world  foo", n2);
        assert_eq!(n3, 16);
        assert_eq!(prev_word_offset("hello world  foo", 16), 13);
        assert_eq!(prev_word_offset("hello world  foo", 13), 6);
        assert_eq!(prev_word_offset("hello world  foo", 6), 0);

        // UTF-8 <-> UTF-16 含 CJK 与 Emoji 代理对
        let mixed = "A你😀B";
        assert_eq!(utf8_offset_to_utf16(mixed, 0), 0);
        assert_eq!(utf8_offset_to_utf16(mixed, 1), 1);
        assert_eq!(utf8_offset_to_utf16(mixed, 4), 2);
        assert_eq!(utf8_offset_to_utf16(mixed, 8), 4);
        assert_eq!(utf8_offset_to_utf16(mixed, 9), 5);

        assert_eq!(utf16_offset_to_utf8(mixed, 0), 0);
        assert_eq!(utf16_offset_to_utf8(mixed, 1), 1);
        assert_eq!(utf16_offset_to_utf8(mixed, 2), 4);
        assert_eq!(utf16_offset_to_utf8(mixed, 3), 4); // 代理对中点安全回退至边界
        assert_eq!(utf16_offset_to_utf8(mixed, 4), 8);
        assert_eq!(utf16_offset_to_utf8(mixed, 5), 9);
        assert_eq!(utf16_offset_to_utf8(mixed, 99), 9);
    }

    #[test]
    fn test_synthetic_italic_bold_empty_engine_and_wrap_edge_cases() {
        let mut engine = TextEngine::new_with_system_fonts();

        // 1. 直接验证合成斜体路径（在缺失真斜体的 CJK 字符上触发 synth_italic = true，且顶部向右倾斜 '/'）
        let resolved = engine
            .resolve_glyph_face_styled('中', None, false, true)
            .expect("CJK glyph should resolve");
        let (fid, gid, _, is_synth_italic) = resolved;
        let synth_glyph = engine
            .rasterize_glyph(fid, gid, 80.0, true, false, true, true)
            .expect("synth italic glyph");
        assert!(synth_glyph.width > 0 && synth_glyph.height > 0);
        let mid_y = synth_glyph.height / 2;
        let (mut top_wx, mut top_w, mut bot_wx, mut bot_w) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
        for y in 0..synth_glyph.height {
            for x in 0..synth_glyph.width {
                let a = synth_glyph.alpha[(y * synth_glyph.width + x) as usize] as f64;
                if a > 0.0 {
                    if y < mid_y {
                        top_wx += x as f64 * a;
                        top_w += a;
                    } else {
                        bot_wx += x as f64 * a;
                        bot_w += a;
                    }
                }
            }
        }
        assert!(
            top_wx / top_w > bot_wx / bot_w + 1.0,
            "synthetic italic (synth_flag={is_synth_italic}) must lean right"
        );

        // 2. 直接验证合成粗体 max-union 水平偏置
        let src = vec![0, 255, 0, 0, 255, 0]; // 3x2 竖线
        let (bw, bh, bold_alpha) = apply_synthetic_bold_alpha(&src, 3, 2, 1.4, true);
        assert_eq!((bw, bh), (5, 2));
        assert_eq!(bold_alpha[1], 255);
        assert_eq!(bold_alpha[2], 255);
        assert!(bold_alpha[3] > 80 && bold_alpha[3] < 130); // 0.4 分数边缘平滑

        // 3. 空字体库下 layout_geometry 永不失败
        let mut empty_engine = TextEngine::new_empty();
        let g_empty_h = empty_engine.layout_geometry(&CanvasTextData {
            text: String::new(),
            font_size: 24.0,
            max_width: Some(180.0),
            box_height: Some(90.0),
            ..Default::default()
        });
        assert_eq!(g_empty_h.box_width, 180.0);
        assert_eq!(g_empty_h.box_height, 90.0);
        assert_eq!(g_empty_h.lines.len(), 1);

        let g_empty_v = empty_engine.layout_geometry(&CanvasTextData {
            text: String::new(),
            font_size: 24.0,
            orientation: CanvasTextOrientation::Vertical,
            max_width: Some(150.0),
            box_height: Some(200.0),
            ..Default::default()
        });
        assert!(g_empty_v.vertical);
        assert_eq!(g_empty_v.box_width, 150.0);
        assert_eq!(g_empty_v.box_height, 200.0);

        // 4. 连字符断行、超长单词强制断行、CJK 按字断行
        let hyphen = CanvasTextData {
            text: "auto-wrap".to_string(),
            font_size: 24.0,
            max_width: Some(80.0),
            ..Default::default()
        };
        let gh = engine.layout_geometry(&hyphen);
        assert_eq!(gh.lines.len(), 2);
        assert_eq!(
            &hyphen.text[gh.lines[0].byte_start..gh.lines[0].byte_end],
            "auto-"
        );
        assert_eq!(
            &hyphen.text[gh.lines[1].byte_start..gh.lines[1].byte_end],
            "wrap"
        );

        let long_word = CanvasTextData {
            text: "ABCDEFGHIJKLMN".to_string(),
            font_size: 24.0,
            max_width: Some(75.0),
            ..Default::default()
        };
        let glw = engine.layout_geometry(&long_word);
        assert!(glw.lines.len() >= 3, "super-long word should char-break");

        let cjk_wrap = CanvasTextData {
            text: "你好世界测试".to_string(),
            font_size: 24.0,
            max_width: Some(75.0),
            ..Default::default()
        };
        let gcjk = engine.layout_geometry(&cjk_wrap);
        assert!(gcjk.lines.len() >= 2, "CJK text should wrap by char");

        // 5. CanvasTextData serde 默认字段兼容
        let legacy_json = r#"{
            "text": "abc",
            "origin_x": 0.0,
            "origin_y": 0.0,
            "font_size": 24.0,
            "font_family": "",
            "color": [0, 0, 0, 255],
            "line_height": 1.2,
            "letter_spacing": 0.0,
            "max_width": null,
            "align": "left",
            "orientation": "horizontal",
            "antialias": true,
            "stroke_enabled": false,
            "stroke_width": 2.0,
            "stroke_color": [255, 255, 255, 255]
        }"#;
        let parsed: CanvasTextData = serde_json::from_str(legacy_json).expect("legacy serde");
        assert!(!parsed.bold && !parsed.italic && !parsed.underline && !parsed.strikethrough);
        assert_eq!(parsed.rotation_deg, 0.0);
        assert_eq!(parsed.box_height, None);
    }
}
