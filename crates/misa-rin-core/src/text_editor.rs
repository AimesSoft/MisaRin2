//! 画布内直接文本编辑器状态机与交互辅助模块（媲美 Photoshop 的文本交互核心）。
//!
//! 职责：
//! - 统一导出跨端键盘动作码 (`TEXT_ACTION_*`) 与修饰键位掩码 (`MOD_*`)，供 C ABI / Swift / C++ / GTK / Android JNI 复用；
//! - 维护安全对齐 UTF-8 字符边界的光标与选区、IME 预编辑组合态 (`preedit_text`)、闪烁重置序号 (`caret_rev`)、
//!   会话内局部撤销/重做栈（上限 64 条）、当前排版几何 (`TextLayoutGeometry`) 与指针拖拽模式 (`TextPointerMode`)；
//! - 提供旋转感知的 8+1 控点命中检测、边框带与内部区域区分以及屏幕缩放无关的光标样式解析。

use misa_rin_creative::{Point2, TextHandleKind, TextLayoutGeometry};
use misa_rin_protocol::misarin::{TextAlign, TextOrientation};

// =============================================================================
// 跨端统一文本编辑操作码与修饰键掩码
// =============================================================================

pub const TEXT_ACTION_LEFT: u32 = 1;
pub const TEXT_ACTION_RIGHT: u32 = 2;
pub const TEXT_ACTION_UP: u32 = 3;
pub const TEXT_ACTION_DOWN: u32 = 4;
pub const TEXT_ACTION_HOME: u32 = 5;
pub const TEXT_ACTION_END: u32 = 6;
pub const TEXT_ACTION_DOC_START: u32 = 7;
pub const TEXT_ACTION_DOC_END: u32 = 8;
pub const TEXT_ACTION_BACKSPACE: u32 = 9;
pub const TEXT_ACTION_DELETE: u32 = 10;
pub const TEXT_ACTION_NEWLINE: u32 = 11;
pub const TEXT_ACTION_TAB: u32 = 12;
pub const TEXT_ACTION_SELECT_ALL: u32 = 13;
pub const TEXT_ACTION_UNDO: u32 = 14;
pub const TEXT_ACTION_REDO: u32 = 15;
pub const TEXT_ACTION_COMMIT: u32 = 16;
pub const TEXT_ACTION_CANCEL: u32 = 17;
pub const TEXT_ACTION_TOGGLE_BOLD: u32 = 18;
pub const TEXT_ACTION_TOGGLE_ITALIC: u32 = 19;
pub const TEXT_ACTION_TOGGLE_UNDERLINE: u32 = 20;
pub const TEXT_ACTION_INCREASE_FONT_SIZE: u32 = 21;
pub const TEXT_ACTION_DECREASE_FONT_SIZE: u32 = 22;
pub const TEXT_ACTION_INCREASE_LETTER_SPACING: u32 = 23;
pub const TEXT_ACTION_DECREASE_LETTER_SPACING: u32 = 24;
pub const TEXT_ACTION_INCREASE_LINE_HEIGHT: u32 = 25;
pub const TEXT_ACTION_DECREASE_LINE_HEIGHT: u32 = 26;
pub const TEXT_ACTION_TOGGLE_STRIKETHROUGH: u32 = 27;

pub const MOD_SHIFT: u32 = 1;
pub const MOD_ALT: u32 = 2;
pub const MOD_CTRL: u32 = 4;
pub const MOD_CMD: u32 = 8;

/// 会话内局部 Undo/Redo 栈上限。
pub const TEXT_DRAFT_UNDO_LIMIT: usize = 64;

/// 文本会话内局部撤销/重做快照。
#[derive(Debug, Clone, PartialEq)]
pub struct TextDraftSnapshot {
    pub text: String,
    pub cursor_byte: usize,
    pub anchor_byte: usize,
    pub origin_x: f64,
    pub origin_y: f64,
    pub font_family: String,
    pub font_size: f64,
    pub line_height: f64,
    pub letter_spacing: f64,
    pub align: TextAlign,
    pub orientation: TextOrientation,
    pub antialias: bool,
    pub stroke_enabled: bool,
    pub stroke_color: u32,
    pub stroke_width: f64,
    pub color: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub rotation_deg: f64,
    pub box_width: Option<f64>,
    pub box_height: Option<f64>,
    pub is_box_mode: bool,
}

/// 活跃文本框指针交互模式。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextPointerMode {
    Idle,
    /// 在文本框内部拖动框选文字。
    Selecting,
    /// 在空白画布按下拖动，超过阈值则创建区域文本框，否则抬手为点文字。
    CreatingBox {
        start: Point2,
        current: Point2,
        is_box: bool,
    },
    /// 拖拽虚线边框带或按住 Cmd/Ctrl 在框内拖动平移文本框。
    Moving {
        start_pointer: Point2,
        start_origin: Point2,
        moved: bool,
    },
    /// 拖拽 8 个缩放控点之一（点文字四角缩放字号 / 边控点转区域框 / 区域框调尺寸或 Cmd+四角等比缩放）。
    Resizing {
        handle: TextHandleKind,
        start_origin: Point2,
        start_box_w: f64,
        start_box_h: f64,
        start_font_size: f64,
        start_rotation_deg: f64,
        start_is_box_mode: bool,
        start_box_width_opt: Option<f64>,
        start_box_height_opt: Option<f64>,
        anchor_local: [f64; 2],
        anchor_canvas: [f64; 2],
        scale_font: bool,
    },
    /// 拖拽旋转控点旋转文本框（Shift 15° 吸附）。
    Rotating {
        center: [f64; 2],
        start_angle_rad: f64,
        start_rotation_deg: f64,
    },
}

impl Default for TextPointerMode {
    fn default() -> Self {
        Self::Idle
    }
}

/// 局部文本框区域命中分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextBoxHit {
    Outside,
    Border,
    Interior,
}

/// 画布文本编辑器实时状态。
#[derive(Debug, Clone)]
pub struct TextEditorState {
    pub cursor_byte: usize,
    pub anchor_byte: usize,
    pub preferred_axis: Option<f32>,
    pub preedit_text: String,
    pub preedit_sel_start: usize,
    pub preedit_sel_end: usize,
    pub caret_rev: u64,
    pub undo_stack: Vec<TextDraftSnapshot>,
    pub redo_stack: Vec<TextDraftSnapshot>,
    /// Snapshot captured when starting a pointer drag on a text move/resize/rotate handle;
    /// pushed onto `undo_stack` on pointer-up ONLY if the draft actually changed.
    pub pointer_drag_initial_snapshot: Option<TextDraftSnapshot>,
    pub geometry: Option<TextLayoutGeometry>,
    pub pointer_mode: TextPointerMode,
    pub hover_cursor: &'static str,
}

impl Default for TextEditorState {
    fn default() -> Self {
        Self {
            cursor_byte: 0,
            anchor_byte: 0,
            preferred_axis: None,
            preedit_text: String::new(),
            preedit_sel_start: 0,
            preedit_sel_end: 0,
            caret_rev: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pointer_drag_initial_snapshot: None,
            geometry: None,
            pointer_mode: TextPointerMode::Idle,
            hover_cursor: "ibeam",
        }
    }
}

impl TextEditorState {
    /// 将任意字节索引向下安全对齐到 `text` 的合法 UTF-8 字符边界。
    #[inline]
    pub fn clamp_char_boundary(text: &str, idx: usize) -> usize {
        let mut i = idx.min(text.len());
        while i > 0 && !text.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    /// 确保 `cursor_byte`、`anchor_byte` 与 `preedit_sel_*` 始终落在合法 UTF-8 边界内。
    pub fn sync_bounds(&mut self, text: &str) {
        self.cursor_byte = Self::clamp_char_boundary(text, self.cursor_byte);
        self.anchor_byte = Self::clamp_char_boundary(text, self.anchor_byte);
        self.preedit_sel_start =
            Self::clamp_char_boundary(&self.preedit_text, self.preedit_sel_start);
        self.preedit_sel_end = Self::clamp_char_boundary(&self.preedit_text, self.preedit_sel_end);
        if self.preedit_sel_start > self.preedit_sel_end {
            std::mem::swap(&mut self.preedit_sel_start, &mut self.preedit_sel_end);
        }
    }

    /// 开启/重开/关闭文本会话时重置编辑器状态。
    pub fn reset_for_text(&mut self, text: &str, place_at_end: bool) {
        let pos = if place_at_end { text.len() } else { 0 };
        self.cursor_byte = pos;
        self.anchor_byte = pos;
        self.preferred_axis = None;
        self.preedit_text.clear();
        self.preedit_sel_start = 0;
        self.preedit_sel_end = 0;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pointer_drag_initial_snapshot = None;
        self.pointer_mode = TextPointerMode::Idle;
        self.hover_cursor = "ibeam";
        self.bump_caret_rev();
    }

    #[inline]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    #[inline]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    #[inline]
    pub fn bump_caret_rev(&mut self) {
        self.caret_rev = self.caret_rev.wrapping_add(1);
    }

    #[inline]
    pub fn has_preedit(&self) -> bool {
        !self.preedit_text.is_empty()
    }

    /// 返回按升序排列且合法对齐的当前选区字节区间 `(start, end)`。
    pub fn selection_range(&self, text: &str) -> (usize, usize) {
        let a = Self::clamp_char_boundary(text, self.anchor_byte);
        let b = Self::clamp_char_boundary(text, self.cursor_byte);
        if a <= b { (a, b) } else { (b, a) }
    }

    #[inline]
    pub fn has_selection(&self, text: &str) -> bool {
        if self.has_preedit() {
            return false;
        }
        let (s, e) = self.selection_range(text);
        s < e
    }

    /// 清空 IME 预编辑状态。
    pub fn clear_preedit(&mut self) -> bool {
        if self.preedit_text.is_empty() && self.preedit_sel_start == 0 && self.preedit_sel_end == 0
        {
            return false;
        }
        self.preedit_text.clear();
        self.preedit_sel_start = 0;
        self.preedit_sel_end = 0;
        true
    }

    /// 压入会话内局部 Undo 快照（上限 `TEXT_DRAFT_UNDO_LIMIT`），同时清空 Redo 栈。
    pub fn push_undo_snapshot(&mut self, snap: TextDraftSnapshot) {
        if self.undo_stack.last().is_some_and(|last| last == &snap) {
            return;
        }
        self.undo_stack.push(snap);
        if self.undo_stack.len() > TEXT_DRAFT_UNDO_LIMIT {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    /// 根据已提交草稿文本与当前 IME 预编辑状态拼接显示文本，返回：
    /// `(display_text, caret_byte_in_display, selection_range_opt, preedit_range_opt)`。
    pub fn display_text(
        &self,
        committed_text: &str,
    ) -> (
        String,
        usize,
        Option<(usize, usize)>,
        Option<(usize, usize)>,
    ) {
        let (sel_start, sel_end) = self.selection_range(committed_text);
        if self.preedit_text.is_empty() {
            let caret = Self::clamp_char_boundary(committed_text, self.cursor_byte);
            let sel = if sel_start < sel_end {
                Some((sel_start, sel_end))
            } else {
                None
            };
            (committed_text.to_string(), caret, sel, None)
        } else {
            let mut combined = String::with_capacity(
                committed_text.len().saturating_sub(sel_end - sel_start) + self.preedit_text.len(),
            );
            combined.push_str(&committed_text[..sel_start]);
            combined.push_str(&self.preedit_text);
            combined.push_str(&committed_text[sel_end..]);

            let preedit_end = sel_start + self.preedit_text.len();
            let preedit_caret = Self::clamp_char_boundary(&self.preedit_text, self.preedit_sel_end);
            let caret = sel_start + preedit_caret;
            (combined, caret, None, Some((sel_start, preedit_end)))
        }
    }

    /// 计算与视口缩放匹配的旋转控点顶部外伸距离（画布像素）。
    #[inline]
    pub fn rotate_handle_offset_canvas(zoom: f64) -> f32 {
        let z = if zoom.is_finite() && zoom > 0.05 {
            zoom
        } else {
            1.0
        };
        (24.0 / z).clamp(10.0, 80.0) as f32
    }

    /// 计算控点命中半径（约 9 屏幕像素对应的画布距离）。
    #[inline]
    pub fn handle_hit_radius_canvas(zoom: f64) -> f64 {
        let z = if zoom.is_finite() && zoom > 0.05 {
            zoom
        } else {
            1.0
        };
        (9.0 / z).clamp(4.5, 48.0)
    }

    /// 计算边框带宽度（约 8 屏幕像素对应的画布距离）。
    #[inline]
    pub fn border_band_canvas(zoom: f64) -> f64 {
        let z = if zoom.is_finite() && zoom > 0.05 {
            zoom
        } else {
            1.0
        };
        (8.0 / z).clamp(4.0, 32.0)
    }

    /// 命中检测旋转控点与 8 个缩放控点（优先旋转控点，其次 8 缩放控点）。
    pub fn hit_test_handles(
        &self,
        pos: Point2,
        zoom: f64,
        drag_dx: f32,
        drag_dy: f32,
    ) -> Option<TextHandleKind> {
        let geom = self.geometry.as_ref()?;
        let rot_offset = Self::rotate_handle_offset_canvas(zoom);
        let radius = Self::handle_hit_radius_canvas(zoom);
        let r2 = radius * radius;
        let handles = geom.handles_canvas(rot_offset);

        // 先检测旋转控点
        if let Some(rot_h) = handles.iter().find(|h| h.kind == TextHandleKind::Rotate) {
            let hx = (rot_h.pos[0] + drag_dx) as f64;
            let hy = (rot_h.pos[1] + drag_dy) as f64;
            let dx = pos.x - hx;
            let dy = pos.y - hy;
            if dx * dx + dy * dy <= r2 {
                return Some(TextHandleKind::Rotate);
            }
        }

        // 再检测 8 个缩放控点（取最近命中者）
        let mut best: Option<(TextHandleKind, f64)> = None;
        for h in handles {
            if h.kind == TextHandleKind::Rotate {
                continue;
            }
            let hx = (h.pos[0] + drag_dx) as f64;
            let hy = (h.pos[1] + drag_dy) as f64;
            let dx = pos.x - hx;
            let dy = pos.y - hy;
            let d2 = dx * dx + dy * dy;
            if d2 <= r2 && best.map(|(_, bd)| d2 < bd).unwrap_or(true) {
                best = Some((h.kind, d2));
            }
        }
        best.map(|(k, _)| k)
    }

    /// 在旋转局部坐标系中判断画布点落在文本框外部、虚线边框带还是内部文字区。
    pub fn hit_test_box(&self, pos: Point2, zoom: f64, drag_dx: f32, drag_dy: f32) -> TextBoxHit {
        let Some(geom) = self.geometry.as_ref() else {
            return TextBoxHit::Outside;
        };
        let [lx, ly] = geom.canvas_to_local(pos.x as f32 - drag_dx, pos.y as f32 - drag_dy);
        let w = geom.box_width.max(1.0);
        let h = geom.box_height.max(1.0);
        let band = Self::border_band_canvas(zoom) as f32;

        let in_outer = lx >= -band && lx <= w + band && ly >= -band && ly <= h + band;
        if !in_outer {
            return TextBoxHit::Outside;
        }
        let in_exact = lx >= 0.0 && lx <= w && ly >= 0.0 && ly <= h;
        if !in_exact {
            return TextBoxHit::Border;
        }
        // 内侧窄边框容差：保证正好点在四条边线上会命中 Border，同时中心始终留给 Interior 点击定位光标。
        let inner_band = (band * 0.45).min(w * 0.2).min(h * 0.2);
        let dist_edge = lx.min(w - lx).min(ly).min(h - ly);
        if dist_edge <= inner_band {
            TextBoxHit::Border
        } else {
            TextBoxHit::Interior
        }
    }

    /// 计算悬停光标类型字符串：`"ibeam"` / `"move"` / `"resize_nwse"` / `"resize_nesw"` / `"resize_ew"` / `"resize_ns"` / `"rotate"`。
    pub fn resolve_hover_cursor(
        &self,
        pos: Point2,
        zoom: f64,
        modifiers: u32,
        drag_dx: f32,
        drag_dy: f32,
    ) -> &'static str {
        if let Some(handle) = self.hit_test_handles(pos, zoom, drag_dx, drag_dy) {
            let rot = self
                .geometry
                .as_ref()
                .map(|g| g.rotation_deg as f64)
                .unwrap_or(0.0);
            return cursor_for_handle(handle, rot);
        }
        match self.hit_test_box(pos, zoom, drag_dx, drag_dy) {
            TextBoxHit::Border => "move",
            TextBoxHit::Interior => {
                if (modifiers & (MOD_CTRL | MOD_CMD)) != 0 {
                    "move"
                } else {
                    "ibeam"
                }
            }
            TextBoxHit::Outside => "ibeam",
        }
    }
}

/// 控点枚举到协议 JSON 名称的稳定映射。
#[inline]
pub fn handle_kind_str(kind: TextHandleKind) -> &'static str {
    match kind {
        TextHandleKind::NorthWest => "nw",
        TextHandleKind::North => "n",
        TextHandleKind::NorthEast => "ne",
        TextHandleKind::East => "e",
        TextHandleKind::SouthEast => "se",
        TextHandleKind::South => "s",
        TextHandleKind::SouthWest => "sw",
        TextHandleKind::West => "w",
        TextHandleKind::Rotate => "rotate",
    }
}

/// 根据控点方位及文本框旋转角度返回最贴合视觉方向的缩放/旋转光标名。
pub fn cursor_for_handle(kind: TextHandleKind, rotation_deg: f64) -> &'static str {
    let base_deg = match kind {
        TextHandleKind::Rotate => return "rotate",
        TextHandleKind::East | TextHandleKind::West => 0.0,
        TextHandleKind::NorthWest | TextHandleKind::SouthEast => 45.0,
        TextHandleKind::North | TextHandleKind::South => 90.0,
        TextHandleKind::NorthEast | TextHandleKind::SouthWest => 135.0,
    };
    let angle = (base_deg + rotation_deg).rem_euclid(180.0);
    if !(22.5..157.5).contains(&angle) {
        "resize_ew"
    } else if angle < 67.5 {
        "resize_nwse"
    } else if angle < 112.5 {
        "resize_ns"
    } else {
        "resize_nesw"
    }
}

/// 返回拖拽某缩放控点时局部坐标系下保持固定的对角/对边锚点 `[ax, ay]`。
pub fn resize_anchor_local(kind: TextHandleKind, w: f64, h: f64) -> [f64; 2] {
    match kind {
        TextHandleKind::NorthWest => [w, h],
        TextHandleKind::North => [w * 0.5, h],
        TextHandleKind::NorthEast => [0.0, h],
        TextHandleKind::East => [0.0, h * 0.5],
        TextHandleKind::SouthEast => [0.0, 0.0],
        TextHandleKind::South => [w * 0.5, 0.0],
        TextHandleKind::SouthWest => [w, 0.0],
        TextHandleKind::West => [w, h * 0.5],
        TextHandleKind::Rotate => [w * 0.5, h * 0.5],
    }
}

/// 是否为四角控点。
#[inline]
pub fn is_corner_handle(kind: TextHandleKind) -> bool {
    matches!(
        kind,
        TextHandleKind::NorthWest
            | TextHandleKind::NorthEast
            | TextHandleKind::SouthEast
            | TextHandleKind::SouthWest
    )
}

/// 给定文本框的局部尺寸 `(box_w, box_h)`、旋转角度 `rotation_deg`、锚点局部比例/坐标 `(ax_local, ay_local)`
/// 及其希望在画布中保持固定的目标坐标 `anchor_canvas`，反算新的左上角 `(origin_x, origin_y)`。
pub fn solve_origin_for_fixed_anchor(
    box_w: f64,
    box_h: f64,
    rotation_deg: f64,
    ax_local: f64,
    ay_local: f64,
    anchor_canvas: [f64; 2],
) -> (f64, f64) {
    if rotation_deg.abs() < 1e-4 {
        return (anchor_canvas[0] - ax_local, anchor_canvas[1] - ay_local);
    }
    let lcx = box_w * 0.5;
    let lcy = box_h * 0.5;
    let dx = ax_local - lcx;
    let dy = ay_local - lcy;
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    let ox = anchor_canvas[0] - lcx - (dx * cos - dy * sin);
    let oy = anchor_canvas[1] - lcy - (dx * sin + dy * cos);
    (ox, oy)
}

/// 规范化旋转角度到 `(-180.0, 180.0]` 区间。
#[inline]
pub fn normalize_rotation_deg(deg: f64) -> f64 {
    if !deg.is_finite() {
        return 0.0;
    }
    let mut r = ((deg + 180.0).rem_euclid(360.0)) - 180.0;
    if r <= -180.0 {
        r = 180.0;
    }
    if r.abs() < 1e-6 { 0.0 } else { r }
}
