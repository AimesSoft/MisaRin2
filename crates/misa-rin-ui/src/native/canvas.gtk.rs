// Co-located GTK 4 native high-refresh painting canvas surface (`id: canvas_surface`).
// Calls `misa_rin_core::native_bridge` directly in-process without C FFI boilerplate.

use super::{Actions, Props, Theme};
use bern_gtk::{gio, glib};
use bern_gtk::gtk::{self, cairo, gdk, prelude::*};
use misa_rin_core::core_state::{
    DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_STYLUS_ERASER, GESTURE_PINCH_PAN_ROTATE,
    MOD_ALT, MOD_SECONDARY, MOD_CTRL, MOD_META, MOD_SHIFT, MOD_SPACE, POINTER_CANCEL, POINTER_DOWN,
    POINTER_HOVER, POINTER_MOVE, POINTER_UP,
};
use misa_rin_core::native_bridge;
use misa_rin_core::native_bridge::gtk_input::{DragInput, EventClock};
use misa_rin_core::native_bridge::gtk_input::xi2::PressureHistory;
use misa_rin_core::text_editor::{
    TEXT_ACTION_BACKSPACE, TEXT_ACTION_CANCEL, TEXT_ACTION_COMMIT, TEXT_ACTION_DECREASE_FONT_SIZE,
    TEXT_ACTION_DECREASE_LETTER_SPACING, TEXT_ACTION_DECREASE_LINE_HEIGHT, TEXT_ACTION_DELETE,
    TEXT_ACTION_DOC_END, TEXT_ACTION_DOC_START, TEXT_ACTION_DOWN, TEXT_ACTION_END,
    TEXT_ACTION_HOME, TEXT_ACTION_INCREASE_FONT_SIZE, TEXT_ACTION_INCREASE_LETTER_SPACING,
    TEXT_ACTION_INCREASE_LINE_HEIGHT, TEXT_ACTION_LEFT, TEXT_ACTION_NEWLINE, TEXT_ACTION_REDO,
    TEXT_ACTION_RIGHT, TEXT_ACTION_SELECT_ALL, TEXT_ACTION_TAB, TEXT_ACTION_TOGGLE_BOLD,
    TEXT_ACTION_TOGGLE_ITALIC, TEXT_ACTION_TOGGLE_UNDERLINE, TEXT_ACTION_UNDO, TEXT_ACTION_UP,
};
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::rc::Rc;
use std::time::{Duration, Instant};

const RULER_SIZE: f64 = 18.0;
const CARET_BLINK_INTERVAL: Duration = Duration::from_millis(530);

// =============================================================================
// Zero-dependency JSON Parser for `native_bridge::overlay_json_string()`
// =============================================================================

#[derive(Debug, Clone)]
enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn parse(input: &str) -> Option<Self> {
        let mut p = JsonParser {
            bytes: input.as_bytes(),
            pos: 0,
        };
        let val = p.parse_value()?;
        p.skip_ws();
        Some(val)
    }

    fn get(&self, key: &str) -> Option<&JsonVal> {
        match self {
            JsonVal::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn is_null(&self) -> bool {
        matches!(self, JsonVal::Null)
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            JsonVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            JsonVal::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            JsonVal::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }

    fn as_u32(&self) -> Option<u32> {
        self.as_f64()
            .map(|n| n.round().clamp(0.0, u32::MAX as f64) as u32)
    }

    fn as_u64(&self) -> Option<u64> {
        self.as_f64()
            .map(|n| n.round().clamp(0.0, u64::MAX as f64) as u64)
    }

    fn as_arr(&self) -> Option<&[JsonVal]> {
        match self {
            JsonVal::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    fn as_pt2(&self) -> Option<(f64, f64)> {
        let arr = self.as_arr()?;
        if arr.len() < 2 {
            return None;
        }
        Some((arr[0].as_f64()?, arr[1].as_f64()?))
    }

    fn as_seg2(&self) -> Option<[(f64, f64); 2]> {
        let arr = self.as_arr()?;
        if arr.len() < 2 {
            return None;
        }
        Some([arr[0].as_pt2()?, arr[1].as_pt2()?])
    }

    fn as_quad4(&self) -> Option<[(f64, f64); 4]> {
        let arr = self.as_arr()?;
        if arr.len() < 4 {
            return None;
        }
        Some([
            arr[0].as_pt2()?,
            arr[1].as_pt2()?,
            arr[2].as_pt2()?,
            arr[3].as_pt2()?,
        ])
    }

    fn as_rect4(&self) -> Option<[f64; 4]> {
        let arr = self.as_arr()?;
        if arr.len() < 4 {
            return None;
        }
        Some([
            arr[0].as_f64()?,
            arr[1].as_f64()?,
            arr[2].as_f64()?,
            arr[3].as_f64()?,
        ])
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\n' | b'\r' | b'\t' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Option<JsonVal> {
        self.skip_ws();
        match self.peek()? {
            b'n' => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Some(JsonVal::Null)
                } else {
                    None
                }
            }
            b't' => {
                if self.bytes[self.pos..].starts_with(b"true") {
                    self.pos += 4;
                    Some(JsonVal::Bool(true))
                } else {
                    None
                }
            }
            b'f' => {
                if self.bytes[self.pos..].starts_with(b"false") {
                    self.pos += 5;
                    Some(JsonVal::Bool(false))
                } else {
                    None
                }
            }
            b'"' => self.parse_string().map(JsonVal::Str),
            b'[' => self.parse_array(),
            b'{' => self.parse_object(),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => None,
        }
    }

    fn parse_hex4(&mut self) -> Option<u16> {
        if self.pos + 4 > self.bytes.len() {
            return None;
        }
        let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4]).ok()?;
        let val = u16::from_str_radix(s, 16).ok()?;
        self.pos += 4;
        Some(val)
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Some(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self.bytes.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code)
                            && self.bytes[self.pos..].starts_with(b"\\u")
                        {
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if (0xDC00..=0xDFFF).contains(&low) {
                                let cp = 0x10000
                                    + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                if let Some(ch) = char::from_u32(cp) {
                                    out.push(ch);
                                }
                            }
                        } else if let Some(ch) = char::from_u32(code as u32) {
                            out.push(ch);
                        }
                    }
                    other => out.push(other as char),
                }
            } else {
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && self.bytes[self.pos] != b'"'
                    && self.bytes[self.pos] != b'\\'
                {
                    self.pos += 1;
                }
                let chunk = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                out.push_str(chunk);
            }
        }
        None
    }

    fn parse_number(&mut self) -> Option<JsonVal> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b'0'..=b'9') = self.peek() {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while let Some(b'0'..=b'9') = self.peek() {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while let Some(b'0'..=b'9') = self.peek() {
                self.pos += 1;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        let n = s.parse::<f64>().ok()?;
        Some(JsonVal::Num(n))
    }

    fn parse_array(&mut self) -> Option<JsonVal> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(JsonVal::Arr(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_object(&mut self) -> Option<JsonVal> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(JsonVal::Obj(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek()? != b':' {
                return None;
            }
            self.pos += 1;
            let val = self.parse_value()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(JsonVal::Obj(entries));
                }
                _ => return None,
            }
        }
    }
}

// =============================================================================
// Full Overlay Data Model (1:1 parity with `core_state::build_overlay_json`)
// =============================================================================

#[derive(Clone, Debug)]
struct SelectionPreviewData {
    shape: String,
    additive: bool,
    closed: bool,
    bounds: [f64; 4],
    points: Vec<(f64, f64)>,
    hover: Option<(f64, f64)>,
}

#[derive(Clone, Debug)]
struct ShapePreviewData {
    variant: String,
    filled: bool,
    stroke_width: f64,
    color_argb: u32,
    start: (f64, f64),
    end: (f64, f64),
    points: Vec<(f64, f64)>,
}

#[derive(Clone, Debug)]
struct PerspectivePenPreviewData {
    anchor: (f64, f64),
    target: (f64, f64),
    snapped: (f64, f64),
    valid: bool,
}

#[derive(Clone, Debug, Default)]
struct CurvePenData {
    active: bool,
    placing: bool,
    anchor: Option<(f64, f64)>,
    end: Option<(f64, f64)>,
    control: Option<(f64, f64)>,
    preview_points: Vec<(f64, f64)>,
}

#[derive(Clone, Debug)]
struct VectorPenAnchorData {
    pos: (f64, f64),
    handle_in: Option<(f64, f64)>,
    handle_out: Option<(f64, f64)>,
    selected: bool,
}

#[derive(Clone, Debug, Default)]
struct VectorPenData {
    active: bool,
    #[allow(dead_code)]
    closed: bool,
    #[allow(dead_code)]
    selected: Option<usize>,
    anchors: Vec<VectorPenAnchorData>,
    curve_points: Vec<(f64, f64)>,
    rubber_points: Vec<(f64, f64)>,
    hover_kind: String,
    hover_point: Option<(f64, f64)>,
}

#[derive(Clone, Debug)]
struct TextHoverData {
    bounds: [f64; 4],
    corners: Option<[(f64, f64); 4]>,
}

#[derive(Clone, Debug)]
struct TextHandleData {
    kind: String,
    pos: (f64, f64),
}

#[derive(Clone, Debug)]
struct TextPreviewData {
    active: bool,
    session_seq: u64,
    #[allow(dead_code)]
    origin: (f64, f64),
    bounds: [f64; 4],
    corners: Option<[(f64, f64); 4]>,
    caret: Option<[(f64, f64); 2]>,
    selection_quads: Vec<[(f64, f64); 4]>,
    preedit_underlines: Vec<[(f64, f64); 2]>,
    handles: Vec<TextHandleData>,
    hover_cursor: String,
    is_box_mode: bool,
    #[allow(dead_code)]
    rotation_deg: f64,
    has_preedit: bool,
    has_selection: bool,
    creating_box: Option<[f64; 4]>,
    caret_rev: u64,
    vertical: bool,
}

#[derive(Clone, Debug)]
struct Scene3dGizmoData {
    mode: String,
    active_axis: Option<String>,
    center: (f64, f64),
    axis_x: (f64, f64),
    axis_y: (f64, f64),
    axis_z: (f64, f64),
}

#[derive(Clone)]
struct OverlayData {
    canvas_width: u32,
    canvas_height: u32,
    active_tool: String,
    cursor_kind: String,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    rotation_deg: f64,
    pixel_grid_visible: bool,
    black_white_preview: bool,
    mirror_preview: bool,
    cursor_visible: bool,
    cursor_resizing: bool,
    cursor_x: f64,
    cursor_y: f64,
    cursor_diameter: f64,
    selection_polygons: Vec<Vec<(f64, f64)>>,
    selection_fill_alpha: f64,
    selection_preview: Option<SelectionPreviewData>,
    shape_preview: Option<ShapePreviewData>,
    perspective_visible: bool,
    perspective_lines: Vec<(f64, f64, f64, f64, bool)>,
    perspective_handles: Vec<(f64, f64)>,
    symmetry_visible: bool,
    symmetry_axis: Option<(f64, f64)>,
    symmetry_lines: Vec<(f64, f64, f64, f64)>,
    perspective_pen_preview: Option<PerspectivePenPreviewData>,
    free_transform_corners: Option<[(f64, f64); 4]>,
    free_transform_handles: Vec<(f64, f64, bool)>,
    curve_points: Vec<(f64, f64)>,
    curve_pen: CurvePenData,
    vector_pen: VectorPenData,
    text_hover: Option<TextHoverData>,
    text_preview: Option<TextPreviewData>,
    scene3d_gizmo: Option<Scene3dGizmoData>,
}

impl OverlayData {
    fn parse_json(json_str: &str) -> Option<Self> {
        let root = JsonVal::parse(json_str)?;
        let view = root.get("view");
        let cursor = root.get("cursor");
        let persp = root.get("perspective");

        let active_tool = root
            .get("active_tool")
            .and_then(JsonVal::as_str)
            .unwrap_or("pen")
            .to_string();
        let cursor_kind = root
            .get("cursor_kind")
            .and_then(JsonVal::as_str)
            .or_else(|| cursor.and_then(|c| c.get("kind")).and_then(JsonVal::as_str))
            .unwrap_or("brush")
            .to_string();

        let mut selection_polygons = Vec::new();
        if let Some(polys) = root.get("selection_polygons").and_then(JsonVal::as_arr) {
            for poly in polys {
                if let Some(arr) = poly.as_arr() {
                    let pts: Vec<(f64, f64)> = arr.iter().filter_map(JsonVal::as_pt2).collect();
                    if pts.len() >= 2 {
                        selection_polygons.push(pts);
                    }
                }
            }
        }

        let selection_fill_alpha = root
            .get("selection_fill_alpha")
            .and_then(JsonVal::as_f64)
            .unwrap_or(0.0);

        let selection_preview = root
            .get("selection_preview")
            .filter(|v| !v.is_null())
            .map(|sp| {
                let shape = sp
                    .get("shape")
                    .and_then(JsonVal::as_str)
                    .unwrap_or("rectangle")
                    .to_string();
                let additive = sp.get("additive").and_then(JsonVal::as_bool).unwrap_or(false);
                let closed = sp.get("closed").and_then(JsonVal::as_bool).unwrap_or(true);
                let bounds = sp
                    .get("bounds")
                    .and_then(JsonVal::as_rect4)
                    .unwrap_or([0.0, 0.0, 0.0, 0.0]);
                let points = sp
                    .get("points")
                    .and_then(JsonVal::as_arr)
                    .map(|a| a.iter().filter_map(JsonVal::as_pt2).collect())
                    .unwrap_or_default();
                let hover = sp.get("hover").and_then(JsonVal::as_pt2);
                SelectionPreviewData {
                    shape,
                    additive,
                    closed,
                    bounds,
                    points,
                    hover,
                }
            });

        let shape_preview = root
            .get("shape_preview")
            .filter(|v| !v.is_null())
            .map(|sp| {
                let variant = sp
                    .get("variant")
                    .and_then(JsonVal::as_str)
                    .unwrap_or("rectangle")
                    .to_string();
                let filled = sp.get("filled").and_then(JsonVal::as_bool).unwrap_or(false);
                let stroke_width = sp
                    .get("stroke_width")
                    .and_then(JsonVal::as_f64)
                    .unwrap_or(2.0);
                let color_argb = sp
                    .get("color_argb")
                    .and_then(JsonVal::as_u32)
                    .unwrap_or(0xFF00_0000);
                let start = sp.get("start").and_then(JsonVal::as_pt2).unwrap_or((0.0, 0.0));
                let end = sp.get("end").and_then(JsonVal::as_pt2).unwrap_or((0.0, 0.0));
                let points = sp
                    .get("points")
                    .and_then(JsonVal::as_arr)
                    .map(|a| a.iter().filter_map(JsonVal::as_pt2).collect())
                    .unwrap_or_default();
                ShapePreviewData {
                    variant,
                    filled,
                    stroke_width,
                    color_argb,
                    start,
                    end,
                    points,
                }
            });

        let perspective_visible = persp
            .and_then(|p| p.get("visible"))
            .and_then(JsonVal::as_bool)
            .unwrap_or(false);
        let mut perspective_lines = Vec::new();
        let mut perspective_handles = Vec::new();
        if perspective_visible {
            if let Some(lines) = persp.and_then(|p| p.get("lines")).and_then(JsonVal::as_arr) {
                for l in lines {
                    if let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
                        l.get("x0").and_then(JsonVal::as_f64),
                        l.get("y0").and_then(JsonVal::as_f64),
                        l.get("x1").and_then(JsonVal::as_f64),
                        l.get("y1").and_then(JsonVal::as_f64),
                    ) {
                        let is_horizon = l
                            .get("is_horizon")
                            .and_then(JsonVal::as_bool)
                            .unwrap_or(false);
                        perspective_lines.push((x0, y0, x1, y1, is_horizon));
                    }
                }
            }
            if let Some(handles) = persp
                .and_then(|p| p.get("handles"))
                .and_then(JsonVal::as_arr)
            {
                for h in handles {
                    if let (Some(hx), Some(hy)) = (
                        h.get("x").and_then(JsonVal::as_f64),
                        h.get("y").and_then(JsonVal::as_f64),
                    ) {
                        perspective_handles.push((hx, hy));
                    }
                }
            }
        }

        let sym = root.get("symmetry").filter(|v| !v.is_null());
        let symmetry_visible = sym
            .and_then(|s| s.get("visible"))
            .and_then(JsonVal::as_bool)
            .unwrap_or(false);
        let mut symmetry_axis = None;
        let mut symmetry_lines = Vec::new();
        if symmetry_visible {
            if let (Some(ax), Some(ay)) = (
                sym.and_then(|s| s.get("axisX")).and_then(JsonVal::as_f64),
                sym.and_then(|s| s.get("axisY")).and_then(JsonVal::as_f64),
            ) {
                if ax.is_finite() && ay.is_finite() {
                    symmetry_axis = Some((ax, ay));
                }
            }
            if let Some(lines) = sym.and_then(|s| s.get("lines")).and_then(JsonVal::as_arr) {
                for l in lines {
                    if let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
                        l.get("x0").and_then(JsonVal::as_f64),
                        l.get("y0").and_then(JsonVal::as_f64),
                        l.get("x1").and_then(JsonVal::as_f64),
                        l.get("y1").and_then(JsonVal::as_f64),
                    ) {
                        symmetry_lines.push((x0, y0, x1, y1));
                    }
                }
            }
        }

        let perspective_pen_preview = root
            .get("perspective_pen_preview")
            .filter(|v| !v.is_null())
            .and_then(|pp| {
                Some(PerspectivePenPreviewData {
                    anchor: pp.get("anchor")?.as_pt2()?,
                    target: pp.get("target")?.as_pt2()?,
                    snapped: pp.get("snapped")?.as_pt2()?,
                    valid: pp.get("valid").and_then(JsonVal::as_bool).unwrap_or(false),
                })
            });

        let mut free_transform_corners = None;
        let mut free_transform_handles = Vec::new();
        if let Some(ft) = root.get("free_transform").filter(|v| !v.is_null()) {
            if ft.get("active").and_then(JsonVal::as_bool).unwrap_or(false) {
                if let Some(c_arr) = ft.get("corners").and_then(JsonVal::as_arr) {
                    let pts: Vec<(f64, f64)> = c_arr.iter().filter_map(JsonVal::as_pt2).collect();
                    if pts.len() == 4 {
                        free_transform_corners = Some([pts[0], pts[1], pts[2], pts[3]]);
                    }
                }
                if let Some(h_arr) = ft.get("handles").and_then(JsonVal::as_arr) {
                    for h in h_arr {
                        if let (Some(hx), Some(hy)) = (
                            h.get("x").and_then(JsonVal::as_f64),
                            h.get("y").and_then(JsonVal::as_f64),
                        ) {
                            let is_rot =
                                h.get("kind").and_then(JsonVal::as_str) == Some("Rotation");
                            free_transform_handles.push((hx, hy, is_rot));
                        }
                    }
                }
            }
        }

        let scene3d_gizmo = root
            .get("scene3d_gizmo")
            .filter(|v| !v.is_null())
            .and_then(|gz| {
                if !gz.get("active").and_then(JsonVal::as_bool).unwrap_or(false) {
                    return None;
                }
                let center = gz.get("center")?.as_pt2()?;
                let axes = gz.get("axes")?;
                let axis_x = axes.get("x")?.as_pt2()?;
                let axis_y = axes.get("y")?.as_pt2()?;
                let axis_z = axes.get("z")?.as_pt2()?;
                let mode = gz
                    .get("mode")
                    .and_then(JsonVal::as_str)
                    .unwrap_or("rotate")
                    .to_string();
                let active_axis = gz
                    .get("active_axis")
                    .and_then(JsonVal::as_str)
                    .map(|s| s.to_string());
                Some(Scene3dGizmoData {
                    mode,
                    active_axis,
                    center,
                    axis_x,
                    axis_y,
                    axis_z,
                })
            });

        let mut curve_points = Vec::new();
        if let Some(cp_arr) = root.get("curve_points").and_then(JsonVal::as_arr) {
            for pt in cp_arr {
                if let (Some(x), Some(y)) = (
                    pt.get("x").and_then(JsonVal::as_f64),
                    pt.get("y").and_then(JsonVal::as_f64),
                ) {
                    curve_points.push((x, y));
                }
            }
        }

        let curve_pen = root
            .get("curve_pen")
            .filter(|v| !v.is_null())
            .map(|cp| CurvePenData {
                active: cp.get("active").and_then(JsonVal::as_bool).unwrap_or(false),
                placing: cp.get("placing").and_then(JsonVal::as_bool).unwrap_or(false),
                anchor: cp.get("anchor").and_then(JsonVal::as_pt2),
                end: cp.get("end").and_then(JsonVal::as_pt2),
                control: cp.get("control").and_then(JsonVal::as_pt2),
                preview_points: cp
                    .get("preview_points")
                    .and_then(JsonVal::as_arr)
                    .map(|a| a.iter().filter_map(JsonVal::as_pt2).collect())
                    .unwrap_or_default(),
            })
            .unwrap_or_default();

        let vector_pen = root
            .get("vector_pen")
            .filter(|v| !v.is_null())
            .map(|vp| {
                let anchors = vp
                    .get("anchors")
                    .and_then(JsonVal::as_arr)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|item| {
                                let pos = item.get("pos").and_then(JsonVal::as_pt2)?;
                                Some(VectorPenAnchorData {
                                    pos,
                                    handle_in: item.get("in").and_then(JsonVal::as_pt2),
                                    handle_out: item.get("out").and_then(JsonVal::as_pt2),
                                    selected: item
                                        .get("selected")
                                        .and_then(JsonVal::as_bool)
                                        .unwrap_or(false),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                VectorPenData {
                    active: vp.get("active").and_then(JsonVal::as_bool).unwrap_or(false),
                    closed: vp.get("closed").and_then(JsonVal::as_bool).unwrap_or(false),
                    selected: vp
                        .get("selected")
                        .and_then(JsonVal::as_f64)
                        .and_then(|v| if v >= 0.0 { Some(v as usize) } else { None }),
                    anchors,
                    curve_points: vp
                        .get("curve_points")
                        .and_then(JsonVal::as_arr)
                        .map(|a| a.iter().filter_map(JsonVal::as_pt2).collect())
                        .unwrap_or_default(),
                    rubber_points: vp
                        .get("rubber_points")
                        .and_then(JsonVal::as_arr)
                        .map(|a| a.iter().filter_map(JsonVal::as_pt2).collect())
                        .unwrap_or_default(),
                    hover_kind: vp
                        .get("hover_kind")
                        .and_then(JsonVal::as_str)
                        .unwrap_or("none")
                        .to_string(),
                    hover_point: vp.get("hover_point").and_then(JsonVal::as_pt2),
                }
            })
            .unwrap_or_default();

        let text_hover = root
            .get("text_hover")
            .filter(|v| !v.is_null())
            .and_then(|th| {
                let bounds = th.get("bounds").and_then(JsonVal::as_rect4);
                let corners = th.get("corners").and_then(JsonVal::as_quad4);
                if bounds.is_none() && corners.is_none() {
                    return None;
                }
                let fallback_bounds = bounds.unwrap_or_else(|| {
                    let c = corners.unwrap();
                    let min_x = c.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
                    let min_y = c.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
                    let max_x = c.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
                    let max_y = c.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
                    [min_x, min_y, max_x, max_y]
                });
                Some(TextHoverData {
                    bounds: fallback_bounds,
                    corners,
                })
            });

        let text_preview = root
            .get("text_preview")
            .filter(|v| !v.is_null())
            .and_then(|tp| {
                let active = tp.get("active").and_then(JsonVal::as_bool).unwrap_or(false);
                if !active {
                    return None;
                }
                let session_seq = tp.get("session_seq").and_then(JsonVal::as_u64).unwrap_or(0);
                let origin = tp.get("origin").and_then(JsonVal::as_pt2).unwrap_or((0.0, 0.0));
                let bounds = tp
                    .get("bounds")
                    .and_then(JsonVal::as_rect4)
                    .unwrap_or([origin.0, origin.1, origin.0 + 48.0, origin.1 + 24.0]);
                let corners = tp.get("corners").and_then(JsonVal::as_quad4);
                let caret = tp.get("caret").and_then(JsonVal::as_seg2);
                let selection_quads = tp
                    .get("selection_quads")
                    .and_then(JsonVal::as_arr)
                    .map(|arr| arr.iter().filter_map(JsonVal::as_quad4).collect())
                    .unwrap_or_default();
                let preedit_underlines = tp
                    .get("preedit_underlines")
                    .and_then(JsonVal::as_arr)
                    .map(|arr| arr.iter().filter_map(JsonVal::as_seg2).collect())
                    .unwrap_or_default();
                let handles = tp
                    .get("handles")
                    .and_then(JsonVal::as_arr)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|h| {
                                let kind = h.get("kind").and_then(JsonVal::as_str)?.to_string();
                                let pos = h.get("pos").and_then(JsonVal::as_pt2)?;
                                Some(TextHandleData { kind, pos })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let hover_cursor = tp
                    .get("hover_cursor")
                    .and_then(JsonVal::as_str)
                    .unwrap_or("ibeam")
                    .to_string();
                let is_box_mode = tp
                    .get("is_box_mode")
                    .and_then(JsonVal::as_bool)
                    .unwrap_or(false);
                let rotation_deg = tp
                    .get("rotation_deg")
                    .and_then(JsonVal::as_f64)
                    .unwrap_or(0.0);
                let has_preedit = tp
                    .get("has_preedit")
                    .and_then(JsonVal::as_bool)
                    .unwrap_or(false);
                let has_selection = tp
                    .get("has_selection")
                    .and_then(JsonVal::as_bool)
                    .unwrap_or(false);
                let creating_box = tp
                    .get("creating_box")
                    .filter(|v| !v.is_null())
                    .and_then(JsonVal::as_rect4);
                let caret_rev = tp.get("caret_rev").and_then(JsonVal::as_u64).unwrap_or(0);
                let vertical = tp
                    .get("vertical")
                    .and_then(JsonVal::as_bool)
                    .unwrap_or(false);
                Some(TextPreviewData {
                    active,
                    session_seq,
                    origin,
                    bounds,
                    corners,
                    caret,
                    selection_quads,
                    preedit_underlines,
                    handles,
                    hover_cursor,
                    is_box_mode,
                    rotation_deg,
                    has_preedit,
                    has_selection,
                    creating_box,
                    caret_rev,
                    vertical,
                })
            });

        Some(OverlayData {
            canvas_width: root
                .get("canvas_width")
                .and_then(JsonVal::as_u32)
                .unwrap_or(0),
            canvas_height: root
                .get("canvas_height")
                .and_then(JsonVal::as_u32)
                .unwrap_or(0),
            active_tool,
            cursor_kind,
            zoom: view
                .and_then(|v| v.get("zoom"))
                .and_then(JsonVal::as_f64)
                .unwrap_or(1.0)
                .max(0.05),
            pan_x: view
                .and_then(|v| v.get("pan_x"))
                .and_then(JsonVal::as_f64)
                .unwrap_or(0.0),
            pan_y: view
                .and_then(|v| v.get("pan_y"))
                .and_then(JsonVal::as_f64)
                .unwrap_or(0.0),
            rotation_deg: view
                .and_then(|v| v.get("rotation_deg"))
                .and_then(JsonVal::as_f64)
                .unwrap_or(0.0),
            pixel_grid_visible: view
                .and_then(|v| v.get("pixel_grid_visible"))
                .and_then(JsonVal::as_bool)
                .unwrap_or(false),
            black_white_preview: view
                .and_then(|v| v.get("black_white_preview"))
                .and_then(JsonVal::as_bool)
                .unwrap_or(false),
            mirror_preview: view
                .and_then(|v| v.get("mirror_preview"))
                .and_then(JsonVal::as_bool)
                .unwrap_or(false),
            cursor_visible: cursor
                .and_then(|c| c.get("visible"))
                .and_then(JsonVal::as_bool)
                .unwrap_or(false),
            cursor_resizing: cursor.and_then(|c| c.get("resizing")).and_then(JsonVal::as_bool).unwrap_or(false),
            cursor_x: cursor
                .and_then(|c| c.get("x"))
                .and_then(JsonVal::as_f64)
                .unwrap_or(0.0),
            cursor_y: cursor
                .and_then(|c| c.get("y"))
                .and_then(JsonVal::as_f64)
                .unwrap_or(0.0),
            cursor_diameter: cursor
                .and_then(|c| c.get("diameter"))
                .and_then(JsonVal::as_f64)
                .unwrap_or(8.0),
            selection_polygons,
            selection_fill_alpha,
            selection_preview,
            shape_preview,
            perspective_visible,
            perspective_lines,
            perspective_handles,
            symmetry_visible,
            symmetry_axis,
            symmetry_lines,
            perspective_pen_preview,
            free_transform_corners,
            free_transform_handles,
            curve_points,
            curve_pen,
            vector_pen,
            text_hover,
            text_preview,
            scene3d_gizmo,
        })
    }
}

fn wrap_angle_rad(mut rad: f64) -> f64 {
    while rad > std::f64::consts::PI {
        rad -= std::f64::consts::TAU;
    }
    while rad <= -std::f64::consts::PI {
        rad += std::f64::consts::TAU;
    }
    rad
}

fn normalize_gdk_rotation_deg(raw: f64) -> f64 {
    if !raw.is_finite() {
        return 0.0;
    }
    if (0.0..=1.0).contains(&raw) {
        raw * 360.0
    } else if raw.abs() <= std::f64::consts::TAU {
        raw.to_degrees()
    } else {
        raw
    }
}

/// Returns `Some((x, y))` when `(x, y)` lies inside the paint area (excluding
/// the top/left ruler strips and anything outside the widget's bounds).
fn hover_pos_in_paint_area(x: f64, y: f64, width: f64, height: f64) -> Option<(f64, f64)> {
    if x >= RULER_SIZE && y >= RULER_SIZE && x < width && y < height {
        Some((x, y))
    } else {
        None
    }
}

fn char_idx_to_utf16(s: &str, char_idx: i32) -> u32 {
    if char_idx <= 0 {
        return 0;
    }
    let mut utf16 = 0u32;
    for (idx, ch) in s.chars().enumerate() {
        if idx >= char_idx as usize {
            break;
        }
        utf16 = utf16.saturating_add(ch.len_utf16() as u32);
    }
    utf16
}

/// Box-filter `src` region into `dst` at exactly 0.5 scale. Cairo's bilinear
/// sampling at 0.5 lands between the 2x2 taps, so this is a cheap box downsample
/// without the pyramid rebuild cost of `cairo::Filter::Good`.
fn downsample_canvas_half(
    src: &cairo::ImageSurface,
    dst: &cairo::ImageSurface,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> bool {
    if w == 0 || h == 0 {
        return true;
    }
    let dx = x / 2;
    let dy = y / 2;
    let dw = w.div_ceil(2);
    let dh = h.div_ceil(2);
    let Ok(cr) = cairo::Context::new(dst) else {
        return false;
    };
    // Clip in destination pixel space so odd source edges still cover whole
    // destination pixels; clipping in scaled source space leaves the last edge
    // pixel partially covered and makes incremental updates blend with old data.
    cr.rectangle(dx as f64, dy as f64, dw as f64, dh as f64);
    cr.clip();
    cr.scale(0.5, 0.5);
    let pattern = cairo::SurfacePattern::create(src);
    pattern.set_extend(cairo::Extend::Pad);
    pattern.set_filter(cairo::Filter::Bilinear);
    cr.set_operator(cairo::Operator::Source);
    if cr.set_source(&pattern).is_err() || cr.paint().is_err() {
        return false;
    }
    drop(cr);
    dst.mark_dirty_rectangle(dx as i32, dy as i32, dw as i32, dh as i32);
    true
}

/// Largest cached mip level kept for qualitative canvas downscaling (1/16).
const MAX_CANVAS_MIP_LEVEL: u32 = 4;

fn resolve_canvas_filter_tier(
    mode: i64,
    effective_scale: f64,
    cw: u32,
    ch: u32,
    rotation_deg: f64,
) -> u8 {
    if mode == 2 {
        return 0;
    }
    let rot_rem = ((rotation_deg % 90.0) + 90.0) % 90.0;
    let is_orthogonal = rot_rem < 0.05 || rot_rem > 89.95;
    let is_exact_one_to_one = is_orthogonal && (effective_scale - 1.0).abs() < 0.01;
    if mode == 0 && cw.max(ch) <= 512 {
        return 0;
    }
    if effective_scale >= 2.0 {
        return 0;
    }
    if is_exact_one_to_one {
        return 0;
    }
    if effective_scale < 1.0 {
        return 2;
    }
    1
}

// =============================================================================
// Zero-dependency Runtime OpenGL 3.2+ / OpenGL ES 3.0+ GPU Canvas Renderer
// =============================================================================
// Uses `dlopen` / `dlsym` + `eglGetProcAddress` / `glXGetProcAddressARB` so Linux
// builds require zero extra build-time dev packages (`libgl-dev`/`libepoxy-dev`).
// Premultiplied BGRA8 dirty rects from `misa-rin-core` are uploaded directly via
// `glTexSubImage2D` as `GL_RGBA8`/`GL_RGBA` and swizzled (`.bgra`) in the fragment
// shader — zero CPU pixel conversion, 100% compatible with both Desktop GL & GLES 3.0
// (including `glGenerateMipmap`), with seamless automatic fallback to Cairo.

const GL_NO_ERROR: c_uint = 0;
const GL_TRIANGLES: c_uint = 0x0004;
const GL_DEPTH_TEST: c_uint = 0x0B71;
const GL_CULL_FACE: c_uint = 0x0B44;
const GL_BLEND: c_uint = 0x0BE2;
const GL_SCISSOR_TEST: c_uint = 0x0C11;
const GL_UNPACK_ROW_LENGTH: c_uint = 0x0CF2;
const GL_UNPACK_SKIP_ROWS: c_uint = 0x0CF3;
const GL_UNPACK_SKIP_PIXELS: c_uint = 0x0CF4;
const GL_UNPACK_ALIGNMENT: c_uint = 0x0CF5;
const GL_MAX_TEXTURE_SIZE: c_uint = 0x0D33;
const GL_TEXTURE_2D: c_uint = 0x0DE1;
const GL_UNSIGNED_BYTE: c_uint = 0x1401;
const GL_RGBA: c_uint = 0x1908;
const GL_VENDOR: c_uint = 0x1F00;
const GL_RENDERER: c_uint = 0x1F01;
const GL_VERSION: c_uint = 0x1F02;
const GL_NEAREST: c_int = 0x2600;
const GL_LINEAR: c_int = 0x2601;
const GL_LINEAR_MIPMAP_LINEAR: c_int = 0x2703;
const GL_TEXTURE_MAG_FILTER: c_uint = 0x2800;
const GL_TEXTURE_MIN_FILTER: c_uint = 0x2801;
const GL_TEXTURE_WRAP_S: c_uint = 0x2802;
const GL_TEXTURE_WRAP_T: c_uint = 0x2803;
const GL_RGBA8: c_int = 0x8058;
const GL_CLAMP_TO_EDGE: c_int = 0x812F;
const GL_MAJOR_VERSION: c_uint = 0x821B;
const GL_MINOR_VERSION: c_uint = 0x821C;
const GL_TEXTURE0: c_uint = 0x84C0;
const GL_FRAGMENT_SHADER: c_uint = 0x8B30;
const GL_VERTEX_SHADER: c_uint = 0x8B31;
const GL_COMPILE_STATUS: c_uint = 0x8B81;
const GL_LINK_STATUS: c_uint = 0x8B82;

const RTLD_LAZY: c_int = 1;

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

fn is_valid_gl_proc(ptr: *const c_void) -> bool {
    let addr = ptr as usize;
    addr > 4 && addr != usize::MAX
}

struct GlFns {
    viewport: unsafe extern "C" fn(c_int, c_int, c_int, c_int),
    disable: unsafe extern "C" fn(c_uint),
    gen_textures: unsafe extern "C" fn(c_int, *mut c_uint),
    delete_textures: unsafe extern "C" fn(c_int, *const c_uint),
    bind_texture: unsafe extern "C" fn(c_uint, c_uint),
    active_texture: unsafe extern "C" fn(c_uint),
    tex_parameteri: unsafe extern "C" fn(c_uint, c_uint, c_int),
    pixel_storei: unsafe extern "C" fn(c_uint, c_int),
    tex_image_2d: unsafe extern "C" fn(
        c_uint,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        c_uint,
        c_uint,
        *const c_void,
    ),
    tex_sub_image_2d: unsafe extern "C" fn(
        c_uint,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        c_uint,
        c_uint,
        *const c_void,
    ),
    generate_mipmap: unsafe extern "C" fn(c_uint),
    create_shader: unsafe extern "C" fn(c_uint) -> c_uint,
    shader_source: unsafe extern "C" fn(c_uint, c_int, *const *const c_char, *const c_int),
    compile_shader: unsafe extern "C" fn(c_uint),
    get_shaderiv: unsafe extern "C" fn(c_uint, c_uint, *mut c_int),
    delete_shader: unsafe extern "C" fn(c_uint),
    create_program: unsafe extern "C" fn() -> c_uint,
    attach_shader: unsafe extern "C" fn(c_uint, c_uint),
    link_program: unsafe extern "C" fn(c_uint),
    get_programiv: unsafe extern "C" fn(c_uint, c_uint, *mut c_int),
    delete_program: unsafe extern "C" fn(c_uint),
    use_program: unsafe extern "C" fn(c_uint),
    get_uniform_location: unsafe extern "C" fn(c_uint, *const c_char) -> c_int,
    uniform1i: unsafe extern "C" fn(c_int, c_int),
    uniform1f: unsafe extern "C" fn(c_int, f32),
    uniform2f: unsafe extern "C" fn(c_int, f32, f32),
    uniform3f: unsafe extern "C" fn(c_int, f32, f32, f32),
    gen_vertex_arrays: unsafe extern "C" fn(c_int, *mut c_uint),
    delete_vertex_arrays: unsafe extern "C" fn(c_int, *const c_uint),
    bind_vertex_array: unsafe extern "C" fn(c_uint),
    draw_arrays: unsafe extern "C" fn(c_uint, c_int, c_int),
    get_integerv: unsafe extern "C" fn(c_uint, *mut c_int),
    get_string: unsafe extern "C" fn(c_uint) -> *const u8,
    get_error: unsafe extern "C" fn() -> c_uint,
}

impl GlFns {
    unsafe fn load(is_gles: bool) -> Result<Self, &'static str> {
        let self_handle = unsafe { dlopen(std::ptr::null(), RTLD_LAZY) };
        let open_lib = |name: &str| -> *mut c_void {
            let Ok(c) = CString::new(name) else {
                return std::ptr::null_mut();
            };
            unsafe { dlopen(c.as_ptr(), RTLD_LAZY) }
        };

        let egl_lib = open_lib("libEGL.so.1");
        let gles_lib = open_lib("libGLESv2.so.2");
        let opengl_lib = open_lib("libOpenGL.so.0");
        let gl_lib = open_lib("libGL.so.1");

        let find_sym = |handles: &[*mut c_void], name: &str| -> *mut c_void {
            let Ok(c) = CString::new(name) else {
                return std::ptr::null_mut();
            };
            for &h in handles {
                if h.is_null() {
                    continue;
                }
                let p = unsafe { dlsym(h, c.as_ptr()) };
                if is_valid_gl_proc(p) {
                    return p;
                }
            }
            std::ptr::null_mut()
        };

        type EglGetCurrentContextFn = unsafe extern "C" fn() -> *mut c_void;
        type GetProcAddrFn = unsafe extern "C" fn(*const c_char) -> *const c_void;

        let egl_cur_ptr = find_sym(&[self_handle, egl_lib], "eglGetCurrentContext");
        let is_egl_current = if !egl_cur_ptr.is_null() {
            let f: EglGetCurrentContextFn = unsafe { std::mem::transmute(egl_cur_ptr) };
            !unsafe { f() }.is_null()
        } else {
            false
        };

        let egl_get_proc: Option<GetProcAddrFn> = if is_egl_current || is_gles {
            let p = find_sym(&[self_handle, egl_lib], "eglGetProcAddress");
            if !p.is_null() {
                Some(unsafe { std::mem::transmute(p) })
            } else {
                None
            }
        } else {
            None
        };

        let glx_get_proc: Option<GetProcAddrFn> = if !is_gles && !is_egl_current {
            let p = find_sym(&[self_handle, gl_lib], "glXGetProcAddressARB");
            let p = if p.is_null() {
                find_sym(&[self_handle, gl_lib], "glXGetProcAddress")
            } else {
                p
            };
            if !p.is_null() {
                Some(unsafe { std::mem::transmute(p) })
            } else {
                None
            }
        } else {
            None
        };

        let dlsym_order: [*mut c_void; 4] = if is_gles {
            [gles_lib, opengl_lib, gl_lib, self_handle]
        } else {
            [opengl_lib, gl_lib, gles_lib, self_handle]
        };

        let load_proc = |name: &str| -> Result<*const c_void, &'static str> {
            let c = CString::new(name).map_err(|_| "invalid GL symbol name")?;
            if let Some(get_proc) = egl_get_proc {
                let p = unsafe { get_proc(c.as_ptr()) };
                if is_valid_gl_proc(p) {
                    return Ok(p);
                }
            }
            if let Some(get_proc) = glx_get_proc {
                let p = unsafe { get_proc(c.as_ptr()) };
                if is_valid_gl_proc(p) {
                    return Ok(p);
                }
            }
            for &h in &dlsym_order {
                if h.is_null() {
                    continue;
                }
                let p = unsafe { dlsym(h, c.as_ptr()) };
                if is_valid_gl_proc(p) {
                    return Ok(p as *const c_void);
                }
            }
            Err("missing required OpenGL symbol")
        };

        macro_rules! resolve {
            ($name:literal) => {
                unsafe { std::mem::transmute(load_proc($name)?) }
            };
        }

        Ok(Self {
            viewport: resolve!("glViewport"),
            disable: resolve!("glDisable"),
            gen_textures: resolve!("glGenTextures"),
            delete_textures: resolve!("glDeleteTextures"),
            bind_texture: resolve!("glBindTexture"),
            active_texture: resolve!("glActiveTexture"),
            tex_parameteri: resolve!("glTexParameteri"),
            pixel_storei: resolve!("glPixelStorei"),
            tex_image_2d: resolve!("glTexImage2D"),
            tex_sub_image_2d: resolve!("glTexSubImage2D"),
            generate_mipmap: resolve!("glGenerateMipmap"),
            create_shader: resolve!("glCreateShader"),
            shader_source: resolve!("glShaderSource"),
            compile_shader: resolve!("glCompileShader"),
            get_shaderiv: resolve!("glGetShaderiv"),
            delete_shader: resolve!("glDeleteShader"),
            create_program: resolve!("glCreateProgram"),
            attach_shader: resolve!("glAttachShader"),
            link_program: resolve!("glLinkProgram"),
            get_programiv: resolve!("glGetProgramiv"),
            delete_program: resolve!("glDeleteProgram"),
            use_program: resolve!("glUseProgram"),
            get_uniform_location: resolve!("glGetUniformLocation"),
            uniform1i: resolve!("glUniform1i"),
            uniform1f: resolve!("glUniform1f"),
            uniform2f: resolve!("glUniform2f"),
            uniform3f: resolve!("glUniform3f"),
            gen_vertex_arrays: resolve!("glGenVertexArrays"),
            delete_vertex_arrays: resolve!("glDeleteVertexArrays"),
            bind_vertex_array: resolve!("glBindVertexArray"),
            draw_arrays: resolve!("glDrawArrays"),
            get_integerv: resolve!("glGetIntegerv"),
            get_string: resolve!("glGetString"),
            get_error: resolve!("glGetError"),
        })
    }

    fn get_string_lossy(&self, name: c_uint) -> String {
        let ptr = unsafe { (self.get_string)(name) };
        if ptr.is_null() {
            return String::new();
        }
        unsafe { CStr::from_ptr(ptr as *const c_char) }
            .to_string_lossy()
            .trim()
            .to_string()
    }
}

const GL_VERT_BODY: &str = r#"
void main() {
    vec2 pos;
    if (gl_VertexID == 0) {
        pos = vec2(-1.0, -1.0);
    } else if (gl_VertexID == 1) {
        pos = vec2(3.0, -1.0);
    } else {
        pos = vec2(-1.0, 3.0);
    }
    gl_Position = vec4(pos, 0.0, 1.0);
}
"#;

const GL_FRAG_BODY: &str = r#"
uniform vec2 u_viewSizePx;
uniform vec2 u_dpr;
uniform float u_rulerSize;
uniform vec2 u_canvasSize;
uniform vec2 u_center;
uniform float u_zoom;
uniform vec2 u_rotSinCos;
uniform vec3 u_backdropColor;
uniform vec3 u_borderColor;
uniform float u_isDark;
uniform float u_showPixelGrid;
uniform float u_hasPixels;
uniform vec2 u_cursorPos;
uniform float u_cursorRadius;
uniform float u_cursorKind;
uniform sampler2D u_tex;

out vec4 outColor;

void main() {
    vec2 vp = vec2(gl_FragCoord.x, u_viewSizePx.y - gl_FragCoord.y) / u_dpr;

    if (vp.x < u_rulerSize || vp.y < u_rulerSize) {
        outColor = vec4(u_backdropColor, 1.0);
        return;
    }

    vec2 d = vp - u_center;
    float s = u_rotSinCos.x;
    float c = u_rotSinCos.y;
    float invZ = 1.0 / u_zoom;
    vec2 cp = vec2(d.x * c + d.y * s, -d.x * s + d.y * c) * invZ + u_canvasSize * 0.5;

    vec3 col = u_backdropColor;

    // Lightweight two-layer paper shadow
    float pad1 = 4.0 * invZ;
    float pad2 = 1.5 * invZ;
    float offY = 2.5 * invZ;
    if (
        cp.x >= -pad1 && cp.x <= u_canvasSize.x + pad1 &&
        cp.y >= -pad1 + offY && cp.y <= u_canvasSize.y + pad1 + offY
    ) {
        float a1 = u_isDark > 0.5 ? 0.22 : 0.06;
        col = mix(col, vec3(0.0), a1);
    }
    if (
        cp.x >= -pad2 && cp.x <= u_canvasSize.x + pad2 &&
        cp.y >= -pad2 + offY * 0.5 && cp.y <= u_canvasSize.y + pad2 + offY * 0.5
    ) {
        float a2 = u_isDark > 0.5 ? 0.34 : 0.10;
        col = mix(col, vec3(0.0), a2);
    }

    bool inside =
        cp.x >= 0.0 && cp.x <= u_canvasSize.x &&
        cp.y >= 0.0 && cp.y <= u_canvasSize.y;

    if (inside) {
        // O(1) checkerboard matching studio light/gray tiles
        float tile = max(4.0, ceil(12.0 / u_zoom));
        vec2 cell = floor(cp / tile);
        float parity = mod(cell.x + cell.y, 2.0);
        vec3 checker = mix(vec3(0.95, 0.95, 0.96), vec3(0.82, 0.82, 0.85), parity);

        if (u_hasPixels > 0.5) {
            vec2 uv = cp / u_canvasSize;
            // Premultiplied BGRA8 uploaded as GL_RGBA8/GL_RGBA -> swizzle .bgra
            vec4 tex = texture(u_tex, uv).bgra;
            col = checker * (1.0 - tex.a) + tex.rgb;
        } else {
            col = checker;
        }

        // O(1) 1-physical-pixel grid when zoomed >= 4x
        if (u_showPixelGrid > 0.5 && u_zoom >= 4.0) {
            float avgDpr = max(min(u_dpr.x, u_dpr.y), 1.0);
            float lineW = invZ / avgDpr;
            vec2 f = fract(cp);
            bool onX = (cp.x >= 0.5 && cp.x <= u_canvasSize.x - 0.5) && (f.x < lineW);
            bool onY = (cp.y >= 0.5 && cp.y <= u_canvasSize.y - 0.5) && (f.y < lineW);
            if (onX || onY) {
                col = mix(col, vec3(0.5, 0.5, 0.55), 0.35);
            }
        }
    }

    // Crisp 1-logical-pixel canvas border
    vec2 halfSize = u_canvasSize * 0.5;
    vec2 q = abs(cp - halfSize) - halfSize;
    float distToEdge = max(q.x, q.y);
    float borderHalf = 0.5 * invZ;
    if (abs(distToEdge) <= borderHalf && q.x <= borderHalf && q.y <= borderHalf) {
        col = u_borderColor;
    }

    // Zero-overhead GPU brush ring / crosshair cursor (zero Cairo redraw on hover)
    if (u_cursorKind > 0.5) {
        float aa = 0.65 / max(min(u_dpr.x, u_dpr.y), 1.0);
        vec2 dv = vp - u_cursorPos;
        if (u_cursorKind < 1.5) {
            float dist = length(dv);
            float r = u_cursorRadius;
            float aOut = 1.0 - smoothstep(0.5 - aa, 0.5 + aa, abs(dist - (r + 1.0)));
            col = mix(col, vec3(1.0), aOut);
            float aMid = 1.0 - smoothstep(0.5 - aa, 0.5 + aa, abs(dist - r));
            col = mix(col, vec3(0.0), aMid);
            if (r > 1.0) {
                float aIn = 1.0 - smoothstep(0.5 - aa, 0.5 + aa, abs(dist - (r - 1.0)));
                col = mix(col, vec3(1.0), aIn);
            } else {
                float aDot = 1.0 - smoothstep(0.5 - aa, 0.5 + aa, max(abs(dv.x), abs(dv.y)));
                col = mix(col, vec3(1.0), aDot);
            }
        } else {
            vec2 ad = abs(dv);
            float armHOuter = (1.0 - smoothstep(1.25 - aa, 1.25 + aa, ad.y))
                * smoothstep(3.0 - aa, 3.0 + aa, ad.x)
                * (1.0 - smoothstep(10.0 - aa, 10.0 + aa, ad.x));
            float armVOuter = (1.0 - smoothstep(1.25 - aa, 1.25 + aa, ad.x))
                * smoothstep(3.0 - aa, 3.0 + aa, ad.y)
                * (1.0 - smoothstep(10.0 - aa, 10.0 + aa, ad.y));
            col = mix(col, vec3(0.0), clamp(max(armHOuter, armVOuter), 0.0, 1.0) * 0.78);

            float armHInner = (1.0 - smoothstep(0.55 - aa, 0.55 + aa, ad.y))
                * smoothstep(3.0 - aa, 3.0 + aa, ad.x)
                * (1.0 - smoothstep(10.0 - aa, 10.0 + aa, ad.x));
            float armVInner = (1.0 - smoothstep(0.55 - aa, 0.55 + aa, ad.x))
                * smoothstep(3.0 - aa, 3.0 + aa, ad.y)
                * (1.0 - smoothstep(10.0 - aa, 10.0 + aa, ad.y));
            float centerDot = 1.0 - smoothstep(1.25 - aa, 1.25 + aa, length(dv));
            col = mix(col, vec3(1.0), clamp(max(max(armHInner, armVInner), centerDot), 0.0, 1.0) * 0.96);
        }
    }

    outColor = vec4(col, 1.0);
}
"#;

struct GlUniforms {
    view_size_px: c_int,
    dpr: c_int,
    ruler_size: c_int,
    canvas_size: c_int,
    center: c_int,
    zoom: c_int,
    rot_sin_cos: c_int,
    backdrop_color: c_int,
    border_color: c_int,
    is_dark: c_int,
    show_pixel_grid: c_int,
    has_pixels: c_int,
    cursor_pos: c_int,
    cursor_radius: c_int,
    cursor_kind: c_int,
    tex: c_int,
}

struct GlCanvasRenderer {
    gl: GlFns,
    program: c_uint,
    vao: c_uint,
    tex: c_uint,
    tex_w: u32,
    tex_h: u32,
    has_pixels: bool,
    mipmaps_dirty: bool,
    last_filter_tier: u8,
    max_tex_size: u32,
    uniforms: GlUniforms,
    backend_label: String,
}

impl GlCanvasRenderer {
    fn new(is_gles: bool) -> Result<Self, String> {
        let gl = unsafe { GlFns::load(is_gles).map_err(|e| e.to_string())? };

        // Clear any pre-existing GL error from GTK context initialization.
        while unsafe { (gl.get_error)() } != GL_NO_ERROR {}

        let mut major: c_int = 0;
        let mut minor: c_int = 0;
        unsafe {
            (gl.get_integerv)(GL_MAJOR_VERSION, &mut major);
            (gl.get_integerv)(GL_MINOR_VERSION, &mut minor);
        }
        if is_gles {
            if major < 3 {
                return Err(format!("OpenGL ES {major}.{minor} < 3.0"));
            }
        } else if major < 3 || (major == 3 && minor < 2) {
            return Err(format!("OpenGL {major}.{minor} < 3.2"));
        }

        let header = if is_gles {
            "#version 300 es\nprecision highp float;\n"
        } else if major == 3 && minor == 2 {
            "#version 150\n"
        } else {
            "#version 330 core\n"
        };
        let vert_src = format!("{header}{GL_VERT_BODY}");
        let frag_src = format!("{header}{GL_FRAG_BODY}");

        let vert = Self::compile_shader(&gl, GL_VERTEX_SHADER, &vert_src)?;
        let frag = match Self::compile_shader(&gl, GL_FRAGMENT_SHADER, &frag_src) {
            Ok(s) => s,
            Err(e) => {
                unsafe { (gl.delete_shader)(vert) };
                return Err(e);
            }
        };

        let program = unsafe { (gl.create_program)() };
        if program == 0 {
            unsafe {
                (gl.delete_shader)(vert);
                (gl.delete_shader)(frag);
            }
            return Err("glCreateProgram failed".to_string());
        }
        unsafe {
            (gl.attach_shader)(program, vert);
            (gl.attach_shader)(program, frag);
            (gl.link_program)(program);
            (gl.delete_shader)(vert);
            (gl.delete_shader)(frag);
        }
        let mut linked: c_int = 0;
        unsafe { (gl.get_programiv)(program, GL_LINK_STATUS, &mut linked) };
        if linked == 0 {
            unsafe { (gl.delete_program)(program) };
            return Err("glLinkProgram failed".to_string());
        }

        let mut vao: c_uint = 0;
        unsafe { (gl.gen_vertex_arrays)(1, &mut vao) };
        if vao == 0 {
            unsafe { (gl.delete_program)(program) };
            return Err("glGenVertexArrays failed".to_string());
        }

        let mut tex: c_uint = 0;
        unsafe { (gl.gen_textures)(1, &mut tex) };
        if tex == 0 {
            unsafe {
                (gl.delete_vertex_arrays)(1, &vao);
                (gl.delete_program)(program);
            }
            return Err("glGenTextures failed".to_string());
        }
        unsafe {
            (gl.bind_texture)(GL_TEXTURE_2D, tex);
            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            (gl.bind_texture)(GL_TEXTURE_2D, 0);
        }

        let mut max_tex: c_int = 0;
        unsafe { (gl.get_integerv)(GL_MAX_TEXTURE_SIZE, &mut max_tex) };
        let max_tex_size = if max_tex > 0 { max_tex as u32 } else { 4096 };

        let loc = |name: &str| -> c_int {
            let Ok(c) = CString::new(name) else {
                return -1;
            };
            unsafe { (gl.get_uniform_location)(program, c.as_ptr()) }
        };

        let uniforms = GlUniforms {
            view_size_px: loc("u_viewSizePx"),
            dpr: loc("u_dpr"),
            ruler_size: loc("u_rulerSize"),
            canvas_size: loc("u_canvasSize"),
            center: loc("u_center"),
            zoom: loc("u_zoom"),
            rot_sin_cos: loc("u_rotSinCos"),
            backdrop_color: loc("u_backdropColor"),
            border_color: loc("u_borderColor"),
            is_dark: loc("u_isDark"),
            show_pixel_grid: loc("u_showPixelGrid"),
            has_pixels: loc("u_hasPixels"),
            cursor_pos: loc("u_cursorPos"),
            cursor_radius: loc("u_cursorRadius"),
            cursor_kind: loc("u_cursorKind"),
            tex: loc("u_tex"),
        };

        let api_name = if is_gles { "OpenGL ES" } else { "OpenGL" };
        let renderer = gl.get_string_lossy(GL_RENDERER);
        let vendor = gl.get_string_lossy(GL_VENDOR);
        let version = gl.get_string_lossy(GL_VERSION);
        let gpu_tag = if !renderer.is_empty() {
            renderer
        } else if !vendor.is_empty() {
            vendor
        } else {
            version
        };
        let backend_label = if gpu_tag.is_empty() {
            format!("{api_name} {major}.{minor}")
        } else {
            format!("{api_name} {major}.{minor} ({gpu_tag})")
        };

        Ok(Self {
            gl,
            program,
            vao,
            tex,
            tex_w: 0,
            tex_h: 0,
            has_pixels: false,
            mipmaps_dirty: false,
            last_filter_tier: 255,
            max_tex_size,
            uniforms,
            backend_label,
        })
    }

    fn compile_shader(gl: &GlFns, kind: c_uint, source: &str) -> Result<c_uint, String> {
        let shader = unsafe { (gl.create_shader)(kind) };
        if shader == 0 {
            return Err("glCreateShader failed".to_string());
        }
        let c_src = CString::new(source).map_err(|_| "shader source contains NUL".to_string())?;
        let ptr = c_src.as_ptr();
        let len = source.len() as c_int;
        unsafe {
            (gl.shader_source)(shader, 1, &ptr, &len);
            (gl.compile_shader)(shader);
        }
        let mut ok: c_int = 0;
        unsafe { (gl.get_shaderiv)(shader, GL_COMPILE_STATUS, &mut ok) };
        if ok == 0 {
            unsafe { (gl.delete_shader)(shader) };
            return Err("glCompileShader failed".to_string());
        }
        Ok(shader)
    }

    /// Upload a full or partial dirty rectangle of Premultiplied BGRA8 bytes directly
    /// into VRAM via `glTexImage2D` (on resize) or `glTexSubImage2D` (for dirty rects).
    /// Returns `Err` if canvas exceeds GPU limits or GL reports an upload error.
    fn upload_dirty_bgra_premul(
        &mut self,
        w: u32,
        h: u32,
        rx: u32,
        ry: u32,
        rw: u32,
        rh: u32,
        pixels: &[u8],
        is_full: bool,
    ) -> Result<(), String> {
        if w > self.max_tex_size || h > self.max_tex_size {
            return Err(format!(
                "canvas {}x{} exceeds GL_MAX_TEXTURE_SIZE {}",
                w, h, self.max_tex_size
            ));
        }
        let required = (rw as usize).saturating_mul(rh as usize).saturating_mul(4);
        if rw == 0 || rh == 0 || pixels.len() < required {
            return Ok(());
        }

        let needs_alloc = self.tex_w != w || self.tex_h != h || !self.has_pixels;
        unsafe {
            while (self.gl.get_error)() != GL_NO_ERROR {}
            (self.gl.active_texture)(GL_TEXTURE0);
            (self.gl.bind_texture)(GL_TEXTURE_2D, self.tex);
            (self.gl.pixel_storei)(GL_UNPACK_ALIGNMENT, 4);
            (self.gl.pixel_storei)(GL_UNPACK_ROW_LENGTH, 0);
            (self.gl.pixel_storei)(GL_UNPACK_SKIP_ROWS, 0);
            (self.gl.pixel_storei)(GL_UNPACK_SKIP_PIXELS, 0);

            if needs_alloc {
                let full_match = is_full && rx == 0 && ry == 0 && rw == w && rh == h;
                if full_match {
                    (self.gl.tex_image_2d)(
                        GL_TEXTURE_2D,
                        0,
                        GL_RGBA8,
                        w as c_int,
                        h as c_int,
                        0,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        pixels.as_ptr() as *const c_void,
                    );
                } else {
                    (self.gl.tex_image_2d)(
                        GL_TEXTURE_2D,
                        0,
                        GL_RGBA8,
                        w as c_int,
                        h as c_int,
                        0,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        std::ptr::null(),
                    );
                    (self.gl.tex_sub_image_2d)(
                        GL_TEXTURE_2D,
                        0,
                        rx as c_int,
                        ry as c_int,
                        rw as c_int,
                        rh as c_int,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        pixels.as_ptr() as *const c_void,
                    );
                }
                let err = (self.gl.get_error)();
                if err != GL_NO_ERROR {
                    (self.gl.bind_texture)(GL_TEXTURE_2D, 0);
                    return Err(format!("glTexImage2D error 0x{err:X}"));
                }
                self.tex_w = w;
                self.tex_h = h;
                self.has_pixels = true;
                self.last_filter_tier = 255;
            } else {
                let copy_w = rw.min(w.saturating_sub(rx));
                let copy_h = rh.min(h.saturating_sub(ry));
                if copy_w > 0 && copy_h > 0 {
                    if copy_w != rw {
                        (self.gl.pixel_storei)(GL_UNPACK_ROW_LENGTH, rw as c_int);
                    }
                    (self.gl.tex_sub_image_2d)(
                        GL_TEXTURE_2D,
                        0,
                        rx as c_int,
                        ry as c_int,
                        copy_w as c_int,
                        copy_h as c_int,
                        GL_RGBA,
                        GL_UNSIGNED_BYTE,
                        pixels.as_ptr() as *const c_void,
                    );
                    if copy_w != rw {
                        (self.gl.pixel_storei)(GL_UNPACK_ROW_LENGTH, 0);
                    }
                }
            }
            (self.gl.bind_texture)(GL_TEXTURE_2D, 0);
        }
        self.mipmaps_dirty = true;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn render_frame(
        &mut self,
        fb_w: i32,
        fb_h: i32,
        dpr_x: f32,
        dpr_y: f32,
        canvas_w: f32,
        canvas_h: f32,
        center_x: f32,
        center_y: f32,
        zoom: f32,
        rot_sin: f32,
        rot_cos: f32,
        backdrop: [f32; 3],
        border: [f32; 3],
        is_dark: bool,
        show_pixel_grid: bool,
        filter_tier: u8,
        cursor_pos: (f32, f32),
        cursor_radius: f32,
        cursor_kind: f32,
    ) {
        if fb_w <= 0 || fb_h <= 0 {
            return;
        }
        unsafe {
            (self.gl.viewport)(0, 0, fb_w, fb_h);
            (self.gl.disable)(GL_DEPTH_TEST);
            (self.gl.disable)(GL_SCISSOR_TEST);
            (self.gl.disable)(GL_CULL_FACE);
            (self.gl.disable)(GL_BLEND);

            (self.gl.use_program)(self.program);
            (self.gl.active_texture)(GL_TEXTURE0);
            (self.gl.bind_texture)(GL_TEXTURE_2D, self.tex);

            if self.has_pixels {
                if filter_tier == 2 && self.mipmaps_dirty {
                    (self.gl.generate_mipmap)(GL_TEXTURE_2D);
                    self.mipmaps_dirty = false;
                }
                if filter_tier != self.last_filter_tier {
                    let (min_f, mag_f) = match filter_tier {
                        0 => (GL_NEAREST, GL_NEAREST),
                        2 => (GL_LINEAR_MIPMAP_LINEAR, GL_LINEAR),
                        _ => (GL_LINEAR, GL_LINEAR),
                    };
                    (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, min_f);
                    (self.gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, mag_f);
                    self.last_filter_tier = filter_tier;
                }
            }

            let u = &self.uniforms;
            (self.gl.uniform2f)(u.view_size_px, fb_w as f32, fb_h as f32);
            (self.gl.uniform2f)(u.dpr, dpr_x.max(0.5), dpr_y.max(0.5));
            (self.gl.uniform1f)(u.ruler_size, RULER_SIZE as f32);
            (self.gl.uniform2f)(u.canvas_size, canvas_w.max(1.0), canvas_h.max(1.0));
            (self.gl.uniform2f)(u.center, center_x, center_y);
            (self.gl.uniform1f)(u.zoom, zoom.max(0.05));
            (self.gl.uniform2f)(u.rot_sin_cos, rot_sin, rot_cos);
            (self.gl.uniform3f)(u.backdrop_color, backdrop[0], backdrop[1], backdrop[2]);
            (self.gl.uniform3f)(u.border_color, border[0], border[1], border[2]);
            (self.gl.uniform1f)(u.is_dark, if is_dark { 1.0 } else { 0.0 });
            (self.gl.uniform1f)(u.show_pixel_grid, if show_pixel_grid { 1.0 } else { 0.0 });
            (self.gl.uniform1f)(u.has_pixels, if self.has_pixels { 1.0 } else { 0.0 });
            (self.gl.uniform2f)(u.cursor_pos, cursor_pos.0, cursor_pos.1);
            (self.gl.uniform1f)(u.cursor_radius, cursor_radius);
            (self.gl.uniform1f)(u.cursor_kind, cursor_kind);
            (self.gl.uniform1i)(u.tex, 0);

            (self.gl.bind_vertex_array)(self.vao);
            (self.gl.draw_arrays)(GL_TRIANGLES, 0, 3);
            (self.gl.bind_vertex_array)(0);
            (self.gl.bind_texture)(GL_TEXTURE_2D, 0);
            (self.gl.use_program)(0);
        }
    }

    fn destroy(&mut self) {
        unsafe {
            if self.tex != 0 {
                (self.gl.delete_textures)(1, &self.tex);
                self.tex = 0;
            }
            if self.vao != 0 {
                (self.gl.delete_vertex_arrays)(1, &self.vao);
                self.vao = 0;
            }
            if self.program != 0 {
                (self.gl.delete_program)(self.program);
                self.program = 0;
            }
        }
        self.tex_w = 0;
        self.tex_h = 0;
        self.has_pixels = false;
        self.mipmaps_dirty = false;
    }
}

// =============================================================================
// Cached HiDPI 18px Studio Rulers & Layered Dirty Scheduling
// =============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
struct TopRulerKey {
    width: i32,
    scale: i32,
    zoom_bits: u64,
    pan_x_bits: u64,
    canvas_w: u32,
    mirror: bool,
    is_dark: bool,
    ruler_rgb: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LeftRulerKey {
    height: i32,
    scale: i32,
    zoom_bits: u64,
    pan_y_bits: u64,
    canvas_h: u32,
    is_dark: bool,
    ruler_rgb: u32,
}

#[derive(Default)]
struct RulerCache {
    top_key: Option<TopRulerKey>,
    top_surface: Option<cairo::ImageSurface>,
    left_key: Option<LeftRulerKey>,
    left_surface: Option<cairo::ImageSurface>,
}

impl RulerCache {
    fn invalidate(&mut self) {
        self.top_key = None;
        self.left_key = None;
    }
}

#[derive(Clone, Copy, Default)]
struct SyncDirty {
    canvas: bool,
    overlay: bool,
    rulers: bool,
}

impl SyncDirty {
    const ALL: Self = Self {
        canvas: true,
        overlay: true,
        rulers: true,
    };

    fn merge(&mut self, other: Self) {
        self.canvas |= other.canvas;
        self.overlay |= other.overlay;
        self.rulers |= other.rulers;
    }

    fn any(self) -> bool {
        self.canvas || self.overlay || self.rulers
    }
}

#[derive(Clone)]
struct CanvasWidgets {
    root: gtk::Overlay,
    base_stack: gtk::Stack,
    gl_area: gtk::GLArea,
    fallback_area: gtk::DrawingArea,
    overlay_area: gtk::DrawingArea,
    top_ruler: gtk::DrawingArea,
    left_ruler: gtk::DrawingArea,
}

impl CanvasWidgets {
    fn width(&self) -> i32 {
        self.root.width()
    }

    fn height(&self) -> i32 {
        self.root.height()
    }

    fn scale_factor(&self) -> i32 {
        self.root.scale_factor()
    }

    fn grab_focus(&self) -> bool {
        self.root.grab_focus()
    }

    fn switch_to_cairo_fallback(&self) {
        self.base_stack.set_visible_child_name("cairo");
        self.fallback_area.queue_draw();
    }

    fn switch_to_gl(&self) {
        self.base_stack.set_visible_child_name("gl");
        self.gl_area.queue_render();
    }

    /// Flush only the layers that actually became dirty this frame.
    /// In steady-state painting without vector overlays, `overlay_area` stays hidden
    /// (`set_visible(false)`) and only `gl_area.queue_render()` runs.
    fn apply_dirty(&self, st: &mut CanvasState) {
        let has_overlay = st.has_vector_overlay();
        if self.overlay_area.is_visible() != has_overlay {
            self.overlay_area.set_visible(has_overlay);
            if has_overlay {
                st.pending_dirty.overlay = true;
            }
        }
        let d = std::mem::take(&mut st.pending_dirty);
        if d.canvas {
            if st.gl_active {
                self.gl_area.queue_render();
            } else {
                self.fallback_area.queue_draw();
            }
        }
        if d.overlay && has_overlay {
            self.overlay_area.queue_draw();
        }
        if d.rulers {
            self.top_ruler.queue_draw();
            self.left_ruler.queue_draw();
        }
    }
}

struct CanvasState {
    dirty_buf: Vec<u8>,
    surface: Option<cairo::ImageSurface>,
    checker_surface: Option<cairo::ImageSurface>,
    /// Cached box-filtered mip chain (`mip_chain[i]` = 1/(2^(i+1)) of the canvas).
    /// Cairo's `Filter::Good` rebuilds its own pyramid on every paint once the source
    /// surface is dirty, which costs tens of milliseconds per frame during strokes.
    /// Keeping our own chain lets us paint with cheap `Bilinear` sampling instead.
    mip_chain: Vec<cairo::ImageSurface>,
    mip_level: u32,
    mip_src_w: u32,
    mip_src_h: u32,
    mip_invalid: bool,
    mip_dirty: Option<(u32, u32, u32, u32)>,
    surface_w: u32,
    surface_h: u32,
    last_bridge_rev: u64,
    last_pixel_rev: u64,
    last_overlay_rev: u64,
    last_viewport_rev: u64,
    last_prop_rev: i64,
    last_prop_zoom: f64,
    last_prop_rot: f64,
    overlay: Option<OverlayData>,
    marching_phase: f64,
    started_at: Instant,

    canvas_width: u32,
    canvas_height: u32,
    last_auto_fit_dims: (u32, u32),
    last_reported_viewport: (f64, f64, f64),
    hover_view_pos: Option<(f64, f64)>,
    hover_canvas_pos: Option<(f64, f64)>,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    rotation_deg: f64,
    show_pixel_grid: bool,
    monochrome_preview: bool,
    mirror_preview: bool,
    canvas_filter_mode: i64,
    touch_drawing_enabled: bool,
    stylus_pressure_enabled: bool,
    is_dark: bool,
    last_dark_canvas_rgb: u32,
    last_dark_ruler_rgb: u32,

    space_pressed: bool,
    modifiers: u32,
    stylus_active: bool,
    stylus_button: u32,
    last_stylus_pressure: f64,
    drag_gesture_active: bool,
    drag_input: DragInput,
    event_clock: EventClock,
    active_drawing: bool,
    view_panning: bool,
    view_rotating: bool,
    rotate_last_angle: Option<f64>,
    last_pinch_scale: f64,
    last_pinch_angle: f64,
    drag_start_x: f64,
    drag_start_y: f64,
    last_drag_x: f64,
    last_drag_y: f64,
    last_cursor_name: Option<Option<&'static str>>,

    // Direct canvas text editing, caret blink (0.53s) & GTK IMMulticontext state
    caret_visible: bool,
    caret_blink_at: Instant,
    last_text_session_active: bool,
    last_text_session_seq: u64,
    last_text_caret_rev: u64,
    im_has_preedit: bool,
    im_focused: bool,
    last_im_cursor_rect: Option<(i32, i32, i32, i32)>,
    text_multiclick_active: bool,

    // GPU GLArea pipeline, cached rulers & layered dirty tracking
    gl_active: bool,
    gl_renderer: Option<GlCanvasRenderer>,
    gl_backend_label: Option<String>,
    gl_fallback_reason: Option<String>,
    gl_fb_w: i32,
    gl_fb_h: i32,
    ruler_cache: RulerCache,
    marching_last_tick: Instant,
    last_marching_quant: i32,
    pending_dirty: SyncDirty,
    pending_sync: bool,
}

impl CanvasState {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            dirty_buf: Vec::new(),
            surface: None,
            checker_surface: None,
            mip_chain: Vec::new(),
            mip_level: 0,
            mip_src_w: 0,
            mip_src_h: 0,
            mip_invalid: true,
            mip_dirty: None,
            surface_w: 0,
            surface_h: 0,
            last_bridge_rev: 0,
            last_pixel_rev: 0,
            last_overlay_rev: 0,
            last_viewport_rev: 0,
            last_prop_rev: -1,
            last_prop_zoom: -1.0,
            last_prop_rot: -9999.0,
            overlay: None,
            marching_phase: 0.0,
            started_at: now,
            canvas_width: 1024,
            canvas_height: 1024,
            last_auto_fit_dims: (0, 0),
            last_reported_viewport: (-1.0, -1.0, -1.0),
            hover_view_pos: None,
            hover_canvas_pos: None,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            rotation_deg: 0.0,
            show_pixel_grid: false,
            monochrome_preview: false,
            mirror_preview: false,
            canvas_filter_mode: 0,
            touch_drawing_enabled: true,
            stylus_pressure_enabled: true,
            is_dark: true,
            last_dark_canvas_rgb: 0x282828,
            last_dark_ruler_rgb: 0x323232,
            space_pressed: false,
            modifiers: 0,
            stylus_active: false,
            stylus_button: 0,
            last_stylus_pressure: 0.0,
            drag_gesture_active: false,
            drag_input: DragInput::default(),
            event_clock: EventClock::default(),
            active_drawing: false,
            view_panning: false,
            view_rotating: false,
            rotate_last_angle: None,
            last_pinch_scale: 1.0,
            last_pinch_angle: 0.0,
            drag_start_x: 0.0,
            drag_start_y: 0.0,
            last_drag_x: 0.0,
            last_drag_y: 0.0,
            last_cursor_name: None,
            caret_visible: true,
            caret_blink_at: now,
            last_text_session_active: false,
            last_text_session_seq: 0,
            last_text_caret_rev: 0,
            im_has_preedit: false,
            im_focused: false,
            last_im_cursor_rect: None,
            text_multiclick_active: false,
            gl_active: true,
            gl_renderer: None,
            gl_backend_label: None,
            gl_fallback_reason: None,
            gl_fb_w: 0,
            gl_fb_h: 0,
            ruler_cache: RulerCache::default(),
            marching_last_tick: now,
            last_marching_quant: -1,
            pending_dirty: SyncDirty::ALL,
            pending_sync: true,
        }
    }

    fn reset_caret_blink(&mut self) {
        self.caret_visible = true;
        self.caret_blink_at = Instant::now();
    }

    fn has_active_text_preedit(&self) -> bool {
        self.im_has_preedit
            || self
                .overlay
                .as_ref()
                .and_then(|o| o.text_preview.as_ref())
                .is_some_and(|tp| tp.active && tp.has_preedit)
    }

    /// Synchronize text editing session lifecycle, 0.53s caret blink phase, and IMMulticontext
    /// focus / cursor-location state. Returns `true` when the canvas needs a redraw.
    fn sync_text_editing_state(
        &mut self,
        area: &impl IsA<gtk::Widget>,
        im: &gtk::IMMulticontext,
    ) -> bool {
        let mut needs_redraw = false;
        let tp_meta = self.overlay.as_ref().and_then(|o| {
            o.text_preview.as_ref().filter(|tp| tp.active).map(|tp| {
                (
                    tp.session_seq,
                    tp.caret_rev,
                    tp.has_selection,
                    tp.has_preedit,
                )
            })
        });
        let editing = native_bridge::text_is_editing();
        let active = editing && tp_meta.is_some();

        if active {
            let (seq, caret_rev, has_sel, has_preedit) = tp_meta.unwrap();
            let newly_activated =
                !self.last_text_session_active || (seq != 0 && seq != self.last_text_session_seq);
            if newly_activated {
                self.space_pressed = false;
                self.view_panning = false;
                self.last_text_session_active = true;
                self.last_text_session_seq = seq;
                self.last_text_caret_rev = caret_rev;
                self.last_im_cursor_rect = None;
                self.reset_caret_blink();
                if !area.has_focus() {
                    area.grab_focus();
                }
                if !self.im_focused {
                    im.focus_in();
                    self.im_focused = true;
                }
                needs_redraw = true;
            } else if caret_rev != self.last_text_caret_rev {
                self.last_text_caret_rev = caret_rev;
                if !self.caret_visible {
                    needs_redraw = true;
                }
                self.reset_caret_blink();
            } else if has_sel && !has_preedit {
                if !self.caret_visible {
                    self.caret_visible = true;
                    needs_redraw = true;
                }
                self.caret_blink_at = Instant::now();
            } else if self.caret_blink_at.elapsed() >= CARET_BLINK_INTERVAL {
                self.caret_visible = !self.caret_visible;
                self.caret_blink_at = Instant::now();
                needs_redraw = true;
            }

            if !self.im_focused && area.has_focus() {
                im.focus_in();
                self.im_focused = true;
            }
            self.update_im_cursor_location(im, area.width() as f64, area.height() as f64);
        } else if self.last_text_session_active || self.im_focused || self.im_has_preedit {
            self.last_text_session_active = false;
            self.last_text_session_seq = 0;
            self.last_text_caret_rev = 0;
            self.last_im_cursor_rect = None;
            if self.im_has_preedit {
                self.im_has_preedit = false;
                im.reset();
            }
            if self.im_focused {
                im.focus_out();
                self.im_focused = false;
            }
            if !self.caret_visible {
                self.caret_visible = true;
                needs_redraw = true;
            }
        }

        needs_redraw
    }

    fn update_im_cursor_location(&mut self, im: &gtk::IMMulticontext, vw: f64, vh: f64) {
        if !native_bridge::text_is_editing() || vw <= 1.0 || vh <= 1.0 {
            return;
        }
        let caret_seg = self
            .overlay
            .as_ref()
            .and_then(|o| o.text_preview.as_ref())
            .filter(|tp| tp.active)
            .and_then(|tp| tp.caret)
            .or_else(|| {
                native_bridge::text_ime_state()
                    .map(|(x0, y0, x1, y1, _, _, _, _)| [(x0 as f64, y0 as f64), (x1 as f64, y1 as f64)])
            });
        let Some([(cx0, cy0), (cx1, cy1)]) = caret_seg else {
            return;
        };
        let (vx0, vy0) = self.canvas_to_view(cx0, cy0, vw, vh);
        let (vx1, vy1) = self.canvas_to_view(cx1, cy1, vw, vh);
        let min_x = vx0.min(vx1).clamp(RULER_SIZE, vw).round() as i32;
        let min_y = vy0.min(vy1).clamp(RULER_SIZE, vh).round() as i32;
        let max_x = vx0.max(vx1).clamp(RULER_SIZE, vw).round() as i32;
        let max_y = vy0.max(vy1).clamp(RULER_SIZE, vh).round() as i32;
        let rect_w = (max_x - min_x).max(2);
        let rect_h = (max_y - min_y).max(16);
        let key = (min_x, min_y, rect_w, rect_h);
        if self.last_im_cursor_rect != Some(key) {
            self.last_im_cursor_rect = Some(key);
            let rect = gdk::Rectangle::new(min_x, min_y, rect_w, rect_h);
            im.set_cursor_location(&rect);
        }
    }

    fn now_ms(&self) -> f64 {
        self.started_at.elapsed().as_secs_f64() * 1000.0
    }

    fn event_ms(&self, time: u32) -> f64 {
        let now = self.now_ms();
        self.event_clock.sample(time, now).unwrap_or(now)
    }

    fn drag_sample(&mut self, g: &gtk::GestureDrag, release: bool) -> (u32, f64, f64, f64) {
        let event = g.current_event();
        let axis = |a| event.as_ref().and_then(|ev| ev.axis(a)).filter(|v| v.is_finite());
        let (device, pressure) = self.drag_input.sample(axis(gdk::AxisUse::Pressure), release);
        if device != DEVICE_STYLUS {
            return (device, pressure, 0.0, 0.0);
        }
        let tilt = |a| axis(a).unwrap_or(0.0).clamp(-1.0, 1.0);
        (device, pressure, tilt(gdk::AxisUse::Xtilt), tilt(gdk::AxisUse::Ytilt))
    }

    fn current_modifiers(&self) -> u32 {
        if self.space_pressed && !native_bridge::text_is_editing() {
            self.modifiers | MOD_SPACE
        } else {
            self.modifiers
        }
    }

    fn active_tool_is(&self, tool: &str) -> bool {
        self.overlay.as_ref().is_some_and(|o| o.active_tool == tool)
    }

    fn viewport_paint_center(vw: f64, vh: f64) -> (f64, f64) {
        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        (RULER_SIZE + paint_w * 0.5, RULER_SIZE + paint_h * 0.5)
    }

    fn is_hovering_active_text_bounds(&self) -> bool {
        let Some((cx, cy)) = self.hover_canvas_pos else {
            return false;
        };
        let Some(tp) = self.overlay.as_ref().and_then(|o| o.text_preview.as_ref()) else {
            return false;
        };
        if !tp.active {
            return false;
        }
        let min_x = tp.bounds[0].min(tp.bounds[2]);
        let max_x = tp.bounds[0].max(tp.bounds[2]);
        let min_y = tp.bounds[1].min(tp.bounds[3]);
        let max_y = tp.bounds[1].max(tp.bounds[3]);
        cx >= min_x && cx <= max_x && cy >= min_y && cy <= max_y
    }

    fn desired_cursor_name(&self) -> Option<&'static str> {
        if self.view_panning || self.view_rotating {
            return Some("grabbing");
        }
        if self.space_pressed && !native_bridge::text_is_editing() {
            return Some("grab");
        }
        if let Some(tp) = self
            .overlay
            .as_ref()
            .and_then(|o| o.text_preview.as_ref())
            .filter(|tp| tp.active)
        {
            return match tp.hover_cursor.as_str() {
                "move" | "rotate" => Some(if self.active_drawing { "grabbing" } else { "grab" }),
                "resize_ew" => Some("ew-resize"),
                "resize_ns" => Some("ns-resize"),
                "resize_nwse" => Some("nwse-resize"),
                "resize_nesw" => Some("nesw-resize"),
                "crosshair" => Some("crosshair"),
                _ => Some(if tp.vertical { "vertical-text" } else { "text" }),
            };
        }
        let kind = self
            .overlay
            .as_ref()
            .map(|o| o.cursor_kind.as_str())
            .unwrap_or("brush");
        match kind {
            "hand" | "rotate" => Some("grab"),
            "text" => {
                if self.is_hovering_active_text_bounds() {
                    Some(if self.active_drawing { "grabbing" } else { "grab" })
                } else {
                    Some("text")
                }
            }
            "brush" | "crosshair" | "eyedropper" | "bucket" | "wand" => {
                // These tools draw their own cursor overlay (brush ring / crosshair)
                // on the canvas. Hide the OS pointer while it is over the paint area
                // (the rulers still show the default cursor) so it does not sit on top
                // of the tool cursor.
                let on_canvas = self.hover_view_pos.is_some()
                    || self.active_drawing
                    || self
                        .overlay
                        .as_ref()
                        .is_some_and(|o| o.cursor_resizing);
                if on_canvas {
                    Some("none")
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn sync_widget_cursor(&mut self, area: &impl IsA<gtk::Widget>) {
        let next = self.desired_cursor_name();
        if self.last_cursor_name != Some(next) {
            self.last_cursor_name = Some(next);
            match next {
                Some("vertical-text") => {
                    let cursor = gdk::Cursor::from_name("vertical-text", None)
                        .or_else(|| gdk::Cursor::from_name("text", None));
                    area.set_cursor(cursor.as_ref());
                }
                Some("none") => {
                    let cursor = bern_gtk::hidden_cursor();
                    area.set_cursor(Some(&cursor));
                }
                Some(name) => {
                    let cursor = gdk::Cursor::from_name(name, None);
                    area.set_cursor(cursor.as_ref());
                }
                None => area.set_cursor(None),
            }
        }
    }

    fn view_to_canvas(&self, vx: f64, vy: f64, vw: f64, vh: f64) -> (f64, f64) {
        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        let cx = RULER_SIZE + paint_w * 0.5 + self.pan_x;
        let cy = RULER_SIZE + paint_h * 0.5 + self.pan_y;
        let dx = vx - cx;
        let dy = vy - cy;
        let rad = -self.rotation_deg.to_radians();
        let (sin_r, cos_r) = rad.sin_cos();
        let inv_z = 1.0 / self.zoom.max(0.05);
        let rx = (dx * cos_r - dy * sin_r) * inv_z;
        let ry = (dx * sin_r + dy * cos_r) * inv_z;
        let mut x = rx + self.canvas_width as f64 * 0.5;
        let y = ry + self.canvas_height as f64 * 0.5;
        if self.mirror_preview {
            x = self.canvas_width as f64 - x;
        }
        (x, y)
    }

    fn canvas_to_view(&self, px: f64, py: f64, vw: f64, vh: f64) -> (f64, f64) {
        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        let lx = if self.mirror_preview {
            self.canvas_width as f64 - px
        } else {
            px
        };
        let ox = (lx - self.canvas_width as f64 * 0.5) * self.zoom;
        let oy = (py - self.canvas_height as f64 * 0.5) * self.zoom;
        let rad = self.rotation_deg.to_radians();
        let (sin_r, cos_r) = rad.sin_cos();
        let vx = RULER_SIZE + paint_w * 0.5 + self.pan_x + (ox * cos_r - oy * sin_r);
        let vy = RULER_SIZE + paint_h * 0.5 + self.pan_y + (ox * sin_r + oy * cos_r);
        (vx, vy)
    }

    fn report_viewport_size_if_needed(&mut self, vw: f64, vh: f64) {
        if !vw.is_finite() || !vh.is_finite() || vw < 1.0 || vh < 1.0 {
            return;
        }
        let r = RULER_SIZE;
        let (lw, lh, lr) = self.last_reported_viewport;
        if (vw - lw).abs() > 1e-3 || (vh - lh).abs() > 1e-3 || (r - lr).abs() > 1e-3 {
            self.last_reported_viewport = (vw, vh, r);
            native_bridge::dispatch_canvas_viewport_size(vw, vh, r);
        }
    }

    fn maybe_auto_fit_viewport(&mut self, vw: f64, vh: f64) {
        self.report_viewport_size_if_needed(vw, vh);
        let paint_w = vw - RULER_SIZE;
        let paint_h = vh - RULER_SIZE;
        if paint_w <= 64.0 || paint_h <= 64.0 {
            return;
        }
        let dims = (self.canvas_width, self.canvas_height);
        if self.last_auto_fit_dims == dims {
            return;
        }
        self.last_auto_fit_dims = dims;
        if native_bridge::dispatch_fit_view(paint_w, paint_h) {
            self.sync_overlay_if_dirty(true);
        }
    }

    fn select_ruler_step(zoom: f64) -> f64 {
        const STEPS: [f64; 16] = [
            1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 400.0, 500.0, 800.0, 1000.0,
            2000.0, 4000.0, 8000.0,
        ];
        let z = zoom.max(0.05);
        for step in STEPS {
            if step * z >= 72.0 {
                return step;
            }
        }
        8000.0
    }

    fn ruler_colors(&self) -> ([f64; 3], [f64; 3], [f64; 3], [f64; 3], [f64; 3], u32) {
        let ruler_rgb = native_bridge::dark_ruler_bg_rgb();
        let rv = (ruler_rgb & 0xFF) as f64;
        let d_bg = rv / 255.0;
        let d_bd = (rv + 36.0).min(255.0) / 255.0;
        let d_mj = (rv + 64.0).min(255.0) / 255.0;
        let d_mn = (rv + 30.0).min(255.0) / 255.0;
        let d_tx = (rv + 128.0).min(255.0) / 255.0;

        if self.is_dark {
            (
                [d_bg, d_bg, d_bg],
                [d_bd, d_bd, d_bd],
                [d_mj, d_mj, d_mj],
                [d_mn, d_mn, d_mn],
                [d_tx, d_tx, d_tx],
                ruler_rgb,
            )
        } else {
            (
                [229.0 / 255.0, 229.0 / 255.0, 233.0 / 255.0],
                [188.0 / 255.0, 188.0 / 255.0, 198.0 / 255.0],
                [142.0 / 255.0, 142.0 / 255.0, 152.0 / 255.0],
                [184.0 / 255.0, 184.0 / 255.0, 194.0 / 255.0],
                [82.0 / 255.0, 82.0 / 255.0, 92.0 / 255.0],
                ruler_rgb,
            )
        }
    }

    fn ruler_indicator_view_pos(&self, vw: f64, vh: f64) -> Option<(f64, f64)> {
        self.hover_view_pos.or_else(|| {
            self.overlay.as_ref().and_then(|ov| {
                if ov.cursor_visible {
                    Some(self.canvas_to_view(ov.cursor_x, ov.cursor_y, vw, vh))
                } else {
                    None
                }
            })
        })
    }

    fn draw_top_ruler(&mut self, cr: &cairo::Context, width: i32, scale_factor: i32, total_vh: f64) {
        let vw = width.max(1) as f64;
        if vw <= RULER_SIZE {
            return;
        }
        let scale = scale_factor.max(1);
        let z = self.zoom.max(0.05);
        let (bg, bd, mj, mn, tx, ruler_rgb) = self.ruler_colors();
        let key = TopRulerKey {
            width,
            scale,
            zoom_bits: z.to_bits(),
            pan_x_bits: self.pan_x.to_bits(),
            canvas_w: self.canvas_width,
            mirror: self.mirror_preview,
            is_dark: self.is_dark,
            ruler_rgb,
        };

        if self.ruler_cache.top_key != Some(key) || self.ruler_cache.top_surface.is_none() {
            let phys_w = (width.max(1)).saturating_mul(scale);
            let phys_h = (RULER_SIZE as i32).saturating_mul(scale);
            if let Ok(surf) = cairo::ImageSurface::create(cairo::Format::ARgb32, phys_w, phys_h) {
                surf.set_device_scale(scale as f64, scale as f64);
                if let Ok(ccr) = cairo::Context::new(&surf) {
                    let paint_w = (vw - RULER_SIZE).max(1.0);
                    let step = Self::select_ruler_step(z);
                    let sub_count: usize = if step >= 4.0 {
                        if (step as i64) % 4 == 0 { 4 } else { 5 }
                    } else {
                        1
                    };
                    let sub_step = step / sub_count as f64;
                    let origin_x = RULER_SIZE + paint_w * 0.5 + self.pan_x
                        - self.canvas_width as f64 * 0.5 * z;

                    ccr.select_font_face(
                        "monospace",
                        cairo::FontSlant::Normal,
                        cairo::FontWeight::Normal,
                    );
                    ccr.set_font_size(8.5);
                    ccr.set_line_width(1.0);

                    // Top ruler strip
                    let _ = ccr.save();
                    ccr.rectangle(RULER_SIZE, 0.0, paint_w, RULER_SIZE);
                    ccr.clip();
                    ccr.set_source_rgb(bg[0], bg[1], bg[2]);
                    let _ = ccr.paint();

                    let min_cx = (RULER_SIZE - origin_x) / z;
                    let max_cx = (vw - origin_x) / z;
                    let mut cx_val = (min_cx / step).floor() * step - step;
                    let end_cx = (max_cx / step).ceil() * step + step;
                    while cx_val <= end_cx {
                        for s in 0..sub_count {
                            let tc = cx_val + s as f64 * sub_step;
                            let sx = (origin_x + tc * z).round() + 0.5;
                            if sx < RULER_SIZE - 1.0 || sx > vw + 1.0 {
                                continue;
                            }
                            let is_major = s == 0;
                            let is_mid = !is_major && sub_count == 4 && s == 2;
                            let tick_h = if is_major {
                                7.0
                            } else if is_mid {
                                5.0
                            } else {
                                3.0
                            };
                            if is_major {
                                ccr.set_source_rgb(mj[0], mj[1], mj[2]);
                            } else {
                                ccr.set_source_rgb(mn[0], mn[1], mn[2]);
                            }
                            ccr.move_to(sx, RULER_SIZE - tick_h);
                            ccr.line_to(sx, RULER_SIZE);
                            let _ = ccr.stroke();
                            if is_major {
                                let display_val = if self.mirror_preview {
                                    self.canvas_width as f64 - tc
                                } else {
                                    tc
                                };
                                ccr.set_source_rgb(tx[0], tx[1], tx[2]);
                                ccr.move_to(sx + 2.5, 9.5);
                                let _ = ccr.show_text(&format!("{}", display_val.round() as i64));
                            }
                        }
                        cx_val += step;
                    }
                    ccr.set_source_rgb(bd[0], bd[1], bd[2]);
                    ccr.move_to(RULER_SIZE, RULER_SIZE - 0.5);
                    ccr.line_to(vw, RULER_SIZE - 0.5);
                    let _ = ccr.stroke();
                    let _ = ccr.restore();

                    // Top-left 18x18 corner box with micro "px"
                    ccr.set_source_rgb(bg[0], bg[1], bg[2]);
                    ccr.rectangle(0.0, 0.0, RULER_SIZE, RULER_SIZE);
                    let _ = ccr.fill();
                    ccr.set_source_rgb(bd[0], bd[1], bd[2]);
                    ccr.move_to(RULER_SIZE - 0.5, 0.0);
                    ccr.line_to(RULER_SIZE - 0.5, RULER_SIZE - 0.5);
                    ccr.line_to(0.0, RULER_SIZE - 0.5);
                    let _ = ccr.stroke();
                    ccr.set_source_rgb(tx[0], tx[1], tx[2]);
                    ccr.set_font_size(8.0);
                    ccr.move_to(3.5, 11.5);
                    let _ = ccr.show_text("px"); // bern-ignore-l10n
                }
                self.ruler_cache.top_surface = Some(surf);
                self.ruler_cache.top_key = Some(key);
            }
        }

        if let Some(ref surf) = self.ruler_cache.top_surface {
            let _ = cr.set_source_surface(surf, 0.0, 0.0);
            let _ = cr.paint();
        }

        if let Some((hx, _)) = self.ruler_indicator_view_pos(vw, total_vh.max(RULER_SIZE + 1.0)) {
            if hx >= RULER_SIZE && hx <= vw {
                if self.is_dark {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.94);
                } else {
                    cr.set_source_rgba(17.0 / 255.0, 17.0 / 255.0, 21.0 / 255.0, 0.92);
                }
                cr.set_line_width(1.0);
                let ix = hx.round() + 0.5;
                cr.move_to(ix, 0.0);
                cr.line_to(ix, RULER_SIZE);
                let _ = cr.stroke();
            }
        }
    }

    fn draw_left_ruler(&mut self, cr: &cairo::Context, height: i32, scale_factor: i32, total_vw: f64) {
        let paint_h = height.max(0) as f64;
        if paint_h < 1.0 {
            return;
        }
        let scale = scale_factor.max(1);
        let z = self.zoom.max(0.05);
        let (bg, bd, mj, mn, tx, ruler_rgb) = self.ruler_colors();
        let key = LeftRulerKey {
            height,
            scale,
            zoom_bits: z.to_bits(),
            pan_y_bits: self.pan_y.to_bits(),
            canvas_h: self.canvas_height,
            is_dark: self.is_dark,
            ruler_rgb,
        };

        if self.ruler_cache.left_key != Some(key) || self.ruler_cache.left_surface.is_none() {
            let phys_w = (RULER_SIZE as i32).saturating_mul(scale);
            let phys_h = (height.max(1)).saturating_mul(scale);
            if let Ok(surf) = cairo::ImageSurface::create(cairo::Format::ARgb32, phys_w, phys_h) {
                surf.set_device_scale(scale as f64, scale as f64);
                if let Ok(ccr) = cairo::Context::new(&surf) {
                    let step = Self::select_ruler_step(z);
                    let sub_count: usize = if step >= 4.0 {
                        if (step as i64) % 4 == 0 { 4 } else { 5 }
                    } else {
                        1
                    };
                    let sub_step = step / sub_count as f64;
                    let origin_y_local =
                        paint_h * 0.5 + self.pan_y - self.canvas_height as f64 * 0.5 * z;

                    ccr.select_font_face(
                        "monospace",
                        cairo::FontSlant::Normal,
                        cairo::FontWeight::Normal,
                    );
                    ccr.set_font_size(8.5);
                    ccr.set_line_width(1.0);
                    ccr.set_source_rgb(bg[0], bg[1], bg[2]);
                    let _ = ccr.paint();

                    let min_cy = -origin_y_local / z;
                    let max_cy = (paint_h - origin_y_local) / z;
                    let mut cy_val = (min_cy / step).floor() * step - step;
                    let end_cy = (max_cy / step).ceil() * step + step;
                    while cy_val <= end_cy {
                        for s in 0..sub_count {
                            let tc = cy_val + s as f64 * sub_step;
                            let sy = (origin_y_local + tc * z).round() + 0.5;
                            if sy < -1.0 || sy > paint_h + 1.0 {
                                continue;
                            }
                            let is_major = s == 0;
                            let is_mid = !is_major && sub_count == 4 && s == 2;
                            let tick_w = if is_major {
                                7.0
                            } else if is_mid {
                                5.0
                            } else {
                                3.0
                            };
                            if is_major {
                                ccr.set_source_rgb(mj[0], mj[1], mj[2]);
                            } else {
                                ccr.set_source_rgb(mn[0], mn[1], mn[2]);
                            }
                            ccr.move_to(RULER_SIZE - tick_w, sy);
                            ccr.line_to(RULER_SIZE, sy);
                            let _ = ccr.stroke();
                            if is_major {
                                let _ = ccr.save();
                                ccr.translate(9.5, sy - 2.5);
                                ccr.rotate(-std::f64::consts::FRAC_PI_2);
                                ccr.set_source_rgb(tx[0], tx[1], tx[2]);
                                ccr.move_to(0.0, 0.0);
                                let _ = ccr.show_text(&format!("{}", tc.round() as i64));
                                let _ = ccr.restore();
                            }
                        }
                        cy_val += step;
                    }
                    ccr.set_source_rgb(bd[0], bd[1], bd[2]);
                    ccr.move_to(RULER_SIZE - 0.5, 0.0);
                    ccr.line_to(RULER_SIZE - 0.5, paint_h);
                    let _ = ccr.stroke();
                }
                self.ruler_cache.left_surface = Some(surf);
                self.ruler_cache.left_key = Some(key);
            }
        }

        if let Some(ref surf) = self.ruler_cache.left_surface {
            let _ = cr.set_source_surface(surf, 0.0, 0.0);
            let _ = cr.paint();
        }

        let total_vh = paint_h + RULER_SIZE;
        if let Some((_, hy)) = self.ruler_indicator_view_pos(total_vw.max(RULER_SIZE + 1.0), total_vh) {
            if hy >= RULER_SIZE && hy <= total_vh {
                if self.is_dark {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.94);
                } else {
                    cr.set_source_rgba(17.0 / 255.0, 17.0 / 255.0, 21.0 / 255.0, 0.92);
                }
                cr.set_line_width(1.0);
                let iy = (hy - RULER_SIZE).round() + 0.5;
                cr.move_to(0.0, iy);
                cr.line_to(RULER_SIZE, iy);
                let _ = cr.stroke();
            }
        }
    }

    fn has_vector_overlay(&self) -> bool {
        let Some(ref ov) = self.overlay else {
            return false;
        };
        (ov.perspective_visible
            && (!ov.perspective_lines.is_empty() || !ov.perspective_handles.is_empty()))
            || (ov.symmetry_visible
                && (ov.symmetry_axis.is_some() || !ov.symmetry_lines.is_empty()))
            || !ov.selection_polygons.is_empty()
            || ov.selection_preview.is_some()
            || ov.shape_preview.is_some()
            || ov.perspective_pen_preview.is_some()
            || ov.free_transform_corners.is_some()
            || !ov.free_transform_handles.is_empty()
            || !ov.curve_points.is_empty()
            || ov.curve_pen.active
            || ov.vector_pen.active
            || ov.text_hover.is_some()
            || ov.text_preview.is_some()
            || ov.scene3d_gizmo.is_some()
    }

    fn cursor_shader_params(&self, vw: f64, vh: f64) -> ((f32, f32), f32, f32) {
        if self.view_panning || self.view_rotating || self.space_pressed {
            return ((0.0, 0.0), 0.0, 0.0);
        }
        let Some(ref ov) = self.overlay else {
            return ((0.0, 0.0), 0.0, 0.0);
        };
        let cursor_view_pos = self.hover_view_pos.filter(|_| !ov.cursor_resizing).or_else(|| {
            if ov.cursor_visible {
                Some(self.canvas_to_view(ov.cursor_x, ov.cursor_y, vw, vh))
            } else {
                None
            }
        });
        let Some((vx, vy)) = cursor_view_pos else {
            return ((0.0, 0.0), 0.0, 0.0);
        };
        if ov.cursor_kind == "brush" {
            let z = self.zoom.max(0.05);
            let screen_diam = if ov.cursor_diameter.is_finite() && ov.cursor_diameter > 0.0 {
                ov.cursor_diameter * z
            } else {
                1.0
            };
            let r = (screen_diam * 0.5).max(0.5);
            ((vx as f32, vy as f32), r as f32, 1.0)
        } else if matches!(
            ov.cursor_kind.as_str(),
            "crosshair" | "eyedropper" | "bucket" | "wand"
        ) {
            ((vx as f32, vy as f32), 0.0, 2.0)
        } else {
            ((0.0, 0.0), 0.0, 0.0)
        }
    }

    /// Synchronize metadata (`overlay_json`, zero-copy `viewport`, palette, marching ants)
    /// and check whether canvas pixels changed, returning per-layer dirty flags.
    /// In GL mode, pixel pulling & `glTexSubImage2D` happen once directly inside
    /// `GLArea::connect_render` with zero intermediate Cairo copy.
    fn sync_metadata_from_bridge(&mut self, force: bool) -> SyncDirty {
        let mut dirty = SyncDirty::default();
        let rev = native_bridge::current_revision();
        let pix_rev = native_bridge::poll_pixel_revision();
        let ov_rev = native_bridge::current_overlay_revision();
        let vp_rev = native_bridge::current_viewport_revision();
        let cur_canvas_rgb = native_bridge::dark_canvas_bg_rgb();
        let cur_ruler_rgb = native_bridge::dark_ruler_bg_rgb();
        let palette_changed = cur_canvas_rgb != self.last_dark_canvas_rgb
            || cur_ruler_rgb != self.last_dark_ruler_rgb;
        if palette_changed {
            self.last_dark_canvas_rgb = cur_canvas_rgb;
            self.last_dark_ruler_rgb = cur_ruler_rgb;
            self.ruler_cache.invalidate();
            dirty.canvas = true;
            dirty.rulers = true;
        }

        let has_ants = self.overlay.as_ref().is_some_and(|o| {
            !o.selection_polygons.is_empty() || o.selection_preview.is_some()
        });
        let now = Instant::now();
        if has_ants {
            let dt = now
                .saturating_duration_since(self.marching_last_tick)
                .as_secs_f64()
                .min(0.1);
            self.marching_last_tick = now;
            self.marching_phase = (self.marching_phase + dt * 14.0) % 12.0;
            let quant = (self.marching_phase * 2.0).floor() as i32;
            if quant != self.last_marching_quant {
                self.last_marching_quant = quant;
                dirty.overlay = true;
            }
        } else {
            self.marching_last_tick = now;
            self.last_marching_quant = -1;
        }

        let has_canvas_backing = if self.gl_active {
            self.gl_renderer.as_ref().is_some_and(|r| r.has_pixels)
        } else {
            self.surface.is_some()
        };
        let pixels_need_pull = !has_canvas_backing || pix_rev != self.last_pixel_rev;
        if pixels_need_pull {
            dirty.canvas = true;
        }

        if !force
            && !palette_changed
            && !pixels_need_pull
            && rev == self.last_bridge_rev
            && ov_rev == self.last_overlay_rev
            && vp_rev == self.last_viewport_rev
        {
            self.pending_dirty.merge(dirty);
            return dirty;
        }

        if !self.gl_active && pixels_need_pull {
            if self.sync_canvas_pixels_if_dirty() {
                dirty.canvas = true;
            }
        }

        let prev_has_overlay = self.has_vector_overlay();
        let overlay_updated = self.sync_overlay_if_dirty(force);
        let viewport_updated = self.sync_viewport_if_dirty(force);
        let cur_has_overlay = self.has_vector_overlay();
        self.last_bridge_rev = rev;

        if overlay_updated {
            dirty.canvas = true;
            if prev_has_overlay || cur_has_overlay {
                dirty.overlay = true;
            }
            dirty.rulers = true;
        }
        if viewport_updated {
            dirty.canvas = true;
            dirty.rulers = true;
            if cur_has_overlay {
                dirty.overlay = true;
            }
        }
        if force {
            dirty = SyncDirty::ALL;
        }

        self.pending_dirty.merge(dirty);
        dirty
    }

    /// Synchronize authoritative zero-copy viewport transform (`zoom`, `pan_x`, `pan_y`,
    /// `rotation_deg`, and display flags) gated by `viewport_revision`.
    fn sync_viewport_if_dirty(&mut self, force: bool) -> bool {
        let vp_rev = native_bridge::current_viewport_revision();
        if !force && vp_rev == self.last_viewport_rev {
            return false;
        }
        let Some(vp) = native_bridge::read_viewport() else {
            return false;
        };
        self.zoom = vp.zoom.max(0.05);
        self.pan_x = vp.pan_x;
        self.pan_y = vp.pan_y;
        self.rotation_deg = vp.rotation_deg;
        if vp.canvas_w > 0 && vp.canvas_h > 0 {
            self.canvas_width = vp.canvas_w;
            self.canvas_height = vp.canvas_h;
        }
        self.show_pixel_grid = (vp.flags & native_bridge::VIEWPORT_FLAG_SHOW_PIXEL_GRID) != 0;
        self.mirror_preview = (vp.flags & native_bridge::VIEWPORT_FLAG_MIRROR_PREVIEW) != 0;
        self.monochrome_preview =
            (vp.flags & native_bridge::VIEWPORT_FLAG_BLACK_WHITE_PREVIEW) != 0;
        self.last_viewport_rev = vp.viewport_rev;
        true
    }

    fn ensure_checker_surface(&mut self) -> Option<&cairo::ImageSurface> {
        if self.checker_surface.is_none() {
            if let Ok(surf) = cairo::ImageSurface::create(cairo::Format::Rgb24, 24, 24) {
                if let Ok(cr) = cairo::Context::new(&surf) {
                    cr.set_source_rgb(0.95, 0.95, 0.96);
                    let _ = cr.paint();
                    cr.set_source_rgb(0.82, 0.82, 0.85);
                    cr.rectangle(12.0, 0.0, 12.0, 12.0);
                    cr.rectangle(0.0, 12.0, 12.0, 12.0);
                    let _ = cr.fill();
                }
                self.checker_surface = Some(surf);
            }
        }
        self.checker_surface.as_ref()
    }

    /// Synchronize overlay JSON only when `overlay_revision` advances (or forced).
    fn sync_overlay_if_dirty(&mut self, force: bool) -> bool {
        let ov_rev = native_bridge::current_overlay_revision();
        if !force && self.overlay.is_some() && ov_rev == self.last_overlay_rev {
            return false;
        }
        let json = native_bridge::overlay_json_string();
        if json.is_empty() {
            return false;
        }
        if let Some(ov) = OverlayData::parse_json(&json) {
            self.zoom = ov.zoom.max(0.05);
            self.pan_x = ov.pan_x;
            self.pan_y = ov.pan_y;
            self.rotation_deg = ov.rotation_deg;
            self.mirror_preview = ov.mirror_preview;
            self.monochrome_preview = ov.black_white_preview;
            if ov.canvas_width > 0 && ov.canvas_height > 0 {
                self.canvas_width = ov.canvas_width;
                self.canvas_height = ov.canvas_height;
            }
            self.overlay = Some(ov);
            self.last_overlay_rev = ov_rev;
            true
        } else {
            false
        }
    }

    /// Pull localized dirty rectangle as Premultiplied BGRA8 and write directly into the
    /// Cairo `ARgb32` surface with zero RGBA->BGRA swizzle and zero full-canvas copy.
    fn sync_canvas_pixels_if_dirty(&mut self) -> bool {
        let pix_rev = native_bridge::poll_pixel_revision();
        if self.surface.is_some() && pix_rev == self.last_pixel_rev {
            return false;
        }
        if self.surface.is_none() {
            let _ = native_bridge::misarin_bridge_invalidate_present();
        }

        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let mut rx: u32 = 0;
        let mut ry: u32 = 0;
        let mut rw: u32 = 0;
        let mut rh: u32 = 0;
        let mut out_pix_rev: u64 = pix_rev;

        let mut status = unsafe {
            if self.dirty_buf.is_empty() {
                native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                    std::ptr::null_mut(),
                    0,
                    &mut out_w,
                    &mut out_h,
                    &mut rx,
                    &mut ry,
                    &mut rw,
                    &mut rh,
                    &mut out_pix_rev,
                )
            } else {
                native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                    self.dirty_buf.as_mut_ptr(),
                    self.dirty_buf.len(),
                    &mut out_w,
                    &mut out_h,
                    &mut rx,
                    &mut ry,
                    &mut rw,
                    &mut rh,
                    &mut out_pix_rev,
                )
            }
        };
        if status < 0 {
            let required = (-status) as usize;
            if required > self.dirty_buf.len() {
                self.dirty_buf.resize(required, 0);
            }
            status = unsafe {
                native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                    self.dirty_buf.as_mut_ptr(),
                    self.dirty_buf.len(),
                    &mut out_w,
                    &mut out_h,
                    &mut rx,
                    &mut ry,
                    &mut rw,
                    &mut rh,
                    &mut out_pix_rev,
                )
            };
        }

        if status == 0 {
            self.last_pixel_rev = out_pix_rev;
            return false;
        }
        if status < 0 || out_w == 0 || out_h == 0 || rw == 0 || rh == 0 {
            return false;
        }

        let size_changed = self.surface.is_none() || self.surface_w != out_w || self.surface_h != out_h;
        if size_changed && status == 1 {
            // Surface dimensions changed; request full canvas upload so new surface is completely populated.
            let _ = native_bridge::misarin_bridge_invalidate_present();
            status = unsafe {
                native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                    self.dirty_buf.as_mut_ptr(),
                    self.dirty_buf.len(),
                    &mut out_w,
                    &mut out_h,
                    &mut rx,
                    &mut ry,
                    &mut rw,
                    &mut rh,
                    &mut out_pix_rev,
                )
            };
            if status < 0 {
                let required = (-status) as usize;
                if required > self.dirty_buf.len() {
                    self.dirty_buf.resize(required, 0);
                }
                status = unsafe {
                    native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                        self.dirty_buf.as_mut_ptr(),
                        self.dirty_buf.len(),
                        &mut out_w,
                        &mut out_h,
                        &mut rx,
                        &mut ry,
                        &mut rw,
                        &mut rh,
                        &mut out_pix_rev,
                    )
                };
            }
            if status <= 0 || out_w == 0 || out_h == 0 || rw == 0 || rh == 0 {
                return false;
            }
        }

        self.canvas_width = out_w;
        self.canvas_height = out_h;
        self.upload_cairo_dirty_bgra_premul(out_w, out_h, rx, ry, rw, rh, status == 2);
        self.last_pixel_rev = out_pix_rev;
        true
    }

    fn upload_cairo_dirty_bgra_premul(
        &mut self,
        w: u32,
        h: u32,
        rx: u32,
        ry: u32,
        rw: u32,
        rh: u32,
        is_full: bool,
    ) {
        let needs_new = self.surface.is_none() || self.surface_w != w || self.surface_h != h;
        if needs_new {
            self.surface =
                cairo::ImageSurface::create(cairo::Format::ARgb32, w as i32, h as i32).ok();
            self.surface_w = w;
            self.surface_h = h;
        }
        let Some(ref mut surface) = self.surface else {
            return;
        };
        let stride = surface.stride() as usize;
        let Ok(mut data) = surface.data() else {
            return;
        };

        let copy_x = (rx as usize).min(w as usize);
        let copy_y = (ry as usize).min(h as usize);
        let copy_w = (rw as usize).min((w as usize).saturating_sub(copy_x));
        let copy_h = (rh as usize).min((h as usize).saturating_sub(copy_y));
        let src_stride = (rw as usize) * 4;
        let copy_bytes = copy_w * 4;

        if copy_w > 0 && copy_h > 0 && self.dirty_buf.len() >= copy_h * src_stride {
            for row in 0..copy_h {
                let src_off = row * src_stride;
                let dst_off = (copy_y + row) * stride + copy_x * 4;
                if dst_off + copy_bytes > data.len() {
                    break;
                }
                let src_row = &self.dirty_buf[src_off..src_off + copy_bytes];
                let dst_row = &mut data[dst_off..dst_off + copy_bytes];
                // On little-endian targets, Cairo ARgb32 memory layout is premultiplied BGRA8,
                // matching `misarin_bridge_pull_dirty_bgra_premul` byte-for-byte.
                #[cfg(target_endian = "little")]
                {
                    dst_row.copy_from_slice(src_row);
                }
                #[cfg(target_endian = "big")]
                {
                    for (src, dst) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                        dst[0] = src[3];
                        dst[1] = src[2];
                        dst[2] = src[1];
                        dst[3] = src[0];
                    }
                }
            }
        }
        drop(data);
        if needs_new || is_full {
            surface.mark_dirty();
        } else {
            surface.mark_dirty_rectangle(
                copy_x as i32,
                copy_y as i32,
                copy_w as i32,
                copy_h as i32,
            );
        }

        if needs_new || is_full || copy_w == 0 || copy_h == 0 {
            self.mark_canvas_mip_dirty(None);
        } else {
            self.mark_canvas_mip_dirty(Some((
                copy_x as u32,
                copy_y as u32,
                copy_w as u32,
                copy_h as u32,
            )));
        }
    }

    /// Record a freshly uploaded canvas region (or a full canvas repaint) for mip upkeep.
    fn mark_canvas_mip_dirty(&mut self, rect: Option<(u32, u32, u32, u32)>) {
        match rect {
            None => {
                self.mip_invalid = true;
                self.mip_dirty = None;
            }
            Some((x, y, w, h)) => {
                if w == 0 || h == 0 {
                    return;
                }
                self.mip_dirty = Some(match self.mip_dirty {
                    None => (x, y, w, h),
                    Some((ox, oy, ow, oh)) => {
                        let x0 = ox.min(x);
                        let y0 = oy.min(y);
                        let x1 = (ox + ow).max(x + w);
                        let y1 = (oy + oh).max(y + h);
                        (x0, y0, x1 - x0, y1 - y0)
                    }
                });
            }
        }
    }

    fn canvas_mip_dim(len: u32, level: u32) -> u32 {
        ((len.max(1) + (1 << level) - 1) >> level).max(1)
    }

    fn rebuild_canvas_mip_chain(&mut self, level: u32) -> bool {
        let Some(src) = self.surface.clone() else {
            return false;
        };
        let (sw, sh) = (self.surface_w, self.surface_h);
        if sw == 0 || sh == 0 || level == 0 {
            return false;
        }
        let mut chain: Vec<cairo::ImageSurface> = Vec::with_capacity(level as usize);
        for l in 1..=level {
            let mw = Self::canvas_mip_dim(sw, l);
            let mh = Self::canvas_mip_dim(sh, l);
            let Ok(dst) = cairo::ImageSurface::create(cairo::Format::ARgb32, mw as i32, mh as i32)
            else {
                return false;
            };
            let pw = Self::canvas_mip_dim(sw, l - 1);
            let ph = Self::canvas_mip_dim(sh, l - 1);
            let prev = chain.last().unwrap_or(&src);
            if !downsample_canvas_half(prev, &dst, 0, 0, pw, ph) {
                return false;
            }
            chain.push(dst);
        }
        self.mip_chain = chain;
        self.mip_level = level;
        self.mip_src_w = sw;
        self.mip_src_h = sh;
        self.mip_invalid = false;
        self.mip_dirty = None;
        true
    }

    fn update_canvas_mip_chain(&mut self, rect: (u32, u32, u32, u32)) -> bool {
        let Some(src) = self.surface.clone() else {
            return false;
        };
        let level = self.mip_level;
        if level == 0 || self.mip_chain.len() != level as usize {
            return false;
        }
        let mut cur = rect;
        let mut prev = src;
        let mut prev_w = self.mip_src_w;
        let mut prev_h = self.mip_src_h;
        for l in 1..=level {
            let dst = self.mip_chain[(l - 1) as usize].clone();
            let x0 = (cur.0 & !1).min(prev_w);
            let y0 = (cur.1 & !1).min(prev_h);
            let x1 = ((cur.0.saturating_add(cur.2).saturating_add(1)) & !1).min(prev_w);
            let y1 = ((cur.1.saturating_add(cur.3).saturating_add(1)) & !1).min(prev_h);
            if x1 <= x0 || y1 <= y0 {
                return true;
            }
            if !downsample_canvas_half(&prev, &dst, x0, y0, x1 - x0, y1 - y0) {
                return false;
            }
            // Use ceil division: a dirty rect ending on an odd edge touches the
            // half-covered last pixel of the next mip level, which must be
            // propagated to deeper levels as well.
            cur = (
                x0 / 2,
                y0 / 2,
                (x1 - x0).div_ceil(2),
                (y1 - y0).div_ceil(2),
            );
            prev = dst;
            prev_w = Self::canvas_mip_dim(self.mip_src_w, l);
            prev_h = Self::canvas_mip_dim(self.mip_src_h, l);
        }
        true
    }

    /// Return the cached mip surface for `level`, rebuilding/refreshing it as needed.
    fn ensure_canvas_mip(&mut self, level: u32) -> Option<cairo::ImageSurface> {
        let level = level.min(MAX_CANVAS_MIP_LEVEL);
        if level == 0 || self.surface.is_none() {
            return None;
        }
        let (sw, sh) = (self.surface_w, self.surface_h);
        let stale = self.mip_level != level
            || self.mip_src_w != sw
            || self.mip_src_h != sh
            || self.mip_chain.len() != level as usize;
        if stale || self.mip_invalid {
            if !self.rebuild_canvas_mip_chain(level) {
                return None;
            }
        } else if let Some(rect) = self.mip_dirty.take() {
            if !self.update_canvas_mip_chain(rect) {
                self.mip_invalid = true;
                if !self.rebuild_canvas_mip_chain(level) {
                    return None;
                }
            }
        }
        self.mip_chain.get(level as usize - 1).cloned()
    }

    /// Pull localized dirty BGRA8 Premul pixels directly from `misa-rin-core` and
    /// upload them straight into VRAM via `glTexSubImage2D` (zero Cairo copy).
    fn sync_canvas_pixels_gl(&mut self) -> Result<bool, String> {
        let Some((has_pixels, tex_w, tex_h)) = self
            .gl_renderer
            .as_ref()
            .map(|r| (r.has_pixels, r.tex_w, r.tex_h))
        else {
            return Ok(false);
        };

        let pix_rev = native_bridge::poll_pixel_revision();
        if has_pixels && pix_rev == self.last_pixel_rev {
            return Ok(false);
        }
        if !has_pixels {
            let _ = native_bridge::misarin_bridge_invalidate_present();
        }

        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let mut rx: u32 = 0;
        let mut ry: u32 = 0;
        let mut rw: u32 = 0;
        let mut rh: u32 = 0;
        let mut out_pix_rev: u64 = pix_rev;

        let mut status = if self.dirty_buf.is_empty() {
            native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                std::ptr::null_mut(),
                0,
                &mut out_w,
                &mut out_h,
                &mut rx,
                &mut ry,
                &mut rw,
                &mut rh,
                &mut out_pix_rev,
            )
        } else {
            native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                self.dirty_buf.as_mut_ptr(),
                self.dirty_buf.len(),
                &mut out_w,
                &mut out_h,
                &mut rx,
                &mut ry,
                &mut rw,
                &mut rh,
                &mut out_pix_rev,
            )
        };
        if status < 0 {
            let required = (-status) as usize;
            if required > self.dirty_buf.len() {
                self.dirty_buf.resize(required, 0);
            }
            status = native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                self.dirty_buf.as_mut_ptr(),
                self.dirty_buf.len(),
                &mut out_w,
                &mut out_h,
                &mut rx,
                &mut ry,
                &mut rw,
                &mut rh,
                &mut out_pix_rev,
            );
        }

        if status == 0 {
            self.last_pixel_rev = out_pix_rev;
            return Ok(false);
        }
        if status < 0 || out_w == 0 || out_h == 0 || rw == 0 || rh == 0 {
            return Ok(false);
        }

        let size_changed = !has_pixels || tex_w != out_w || tex_h != out_h;
        if size_changed && status == 1 {
            let _ = native_bridge::misarin_bridge_invalidate_present();
            status = native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                self.dirty_buf.as_mut_ptr(),
                self.dirty_buf.len(),
                &mut out_w,
                &mut out_h,
                &mut rx,
                &mut ry,
                &mut rw,
                &mut rh,
                &mut out_pix_rev,
            );
            if status < 0 {
                let required = (-status) as usize;
                if required > self.dirty_buf.len() {
                    self.dirty_buf.resize(required, 0);
                }
                status = native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                    self.dirty_buf.as_mut_ptr(),
                    self.dirty_buf.len(),
                    &mut out_w,
                    &mut out_h,
                    &mut rx,
                    &mut ry,
                    &mut rw,
                    &mut rh,
                    &mut out_pix_rev,
                );
            }
            if status <= 0 || out_w == 0 || out_h == 0 || rw == 0 || rh == 0 {
                return Ok(false);
            }
        }

        if let Some(ref mut renderer) = self.gl_renderer {
            renderer.upload_dirty_bgra_premul(
                out_w,
                out_h,
                rx,
                ry,
                rw,
                rh,
                &self.dirty_buf,
                status == 2,
            )?;
        }
        self.canvas_width = out_w;
        self.canvas_height = out_h;
        self.last_pixel_rev = out_pix_rev;
        Ok(true)
    }

    /// Render the base canvas (backdrop, shadow, checkerboard, GPU-sampled canvas texture,
    /// O(1) pixel grid, border, and GPU brush/crosshair cursor) inside `GLArea::connect_render`.
    fn render_gl(
        &mut self,
        logical_w: i32,
        logical_h: i32,
        scale_factor: i32,
    ) -> Result<(), String> {
        let vw = logical_w.max(1) as f64;
        let vh = logical_h.max(1) as f64;
        let scale = scale_factor.max(1);
        let fb_w = if self.gl_fb_w > 0 {
            self.gl_fb_w
        } else {
            logical_w.max(1).saturating_mul(scale)
        };
        let fb_h = if self.gl_fb_h > 0 {
            self.gl_fb_h
        } else {
            logical_h.max(1).saturating_mul(scale)
        };

        self.sync_canvas_pixels_gl()?;
        self.maybe_auto_fit_viewport(vw, vh);

        let dpr_x = (fb_w as f64 / vw).max(0.5);
        let dpr_y = (fb_h as f64 / vh).max(0.5);
        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        let cw = self.canvas_width.max(1);
        let ch = self.canvas_height.max(1);
        let z = self.zoom.max(0.05);
        let center_x = (RULER_SIZE + paint_w * 0.5 + self.pan_x) as f32;
        let center_y = (RULER_SIZE + paint_h * 0.5 + self.pan_y) as f32;
        let (rot_sin, rot_cos) = self.rotation_deg.to_radians().sin_cos();

        let canvas_gray = (native_bridge::dark_canvas_bg_rgb() & 0xFF) as f32;
        let backdrop = if self.is_dark {
            let g = canvas_gray / 255.0;
            [g, g, g]
        } else {
            [236.0 / 255.0, 236.0 / 255.0, 239.0 / 255.0]
        };
        let border = if self.is_dark {
            let fg = (canvas_gray + 46.0).min(255.0) / 255.0;
            [fg, fg, fg]
        } else {
            [188.0 / 255.0, 188.0 / 255.0, 198.0 / 255.0]
        };
        let show_grid = self.show_pixel_grid
            || self.overlay.as_ref().is_some_and(|o| o.pixel_grid_visible);
        let effective_scale = z * dpr_x.max(dpr_y);
        let filter_tier = resolve_canvas_filter_tier(
            self.canvas_filter_mode,
            effective_scale,
            cw,
            ch,
            self.rotation_deg,
        );
        let (cursor_pos, cursor_radius, cursor_kind) = self.cursor_shader_params(vw, vh);

        if let Some(ref mut renderer) = self.gl_renderer {
            renderer.render_frame(
                fb_w,
                fb_h,
                dpr_x as f32,
                dpr_y as f32,
                cw as f32,
                ch as f32,
                center_x,
                center_y,
                z as f32,
                rot_sin as f32,
                rot_cos as f32,
                backdrop,
                border,
                self.is_dark,
                show_grid,
                filter_tier,
                cursor_pos,
                cursor_radius,
                cursor_kind,
            );
        }
        Ok(())
    }

    /// Automatic software Cairo fallback base layer (used only when OpenGL/GLES is
    /// unavailable or canvas dimensions exceed `GL_MAX_TEXTURE_SIZE`).
    fn draw_fallback_base(&mut self, cr: &cairo::Context, width: i32, height: i32, scale_factor: f64) {
        if self.surface.is_none() {
            self.sync_canvas_pixels_if_dirty();
        }
        let vw = width.max(1) as f64;
        let vh = height.max(1) as f64;
        self.maybe_auto_fit_viewport(vw, vh);

        // 1. Neutral darkroom backdrop synced live from `native_bridge::dark_canvas_bg_rgb()`
        let canvas_gray = (native_bridge::dark_canvas_bg_rgb() & 0xFF) as f64;
        if self.is_dark {
            let g = canvas_gray / 255.0;
            cr.set_source_rgb(g, g, g);
        } else {
            cr.set_source_rgb(236.0 / 255.0, 236.0 / 255.0, 239.0 / 255.0);
        }
        let _ = cr.paint();

        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        let cw = self.canvas_width.max(1) as f64;
        let ch = self.canvas_height.max(1) as f64;
        let z = self.zoom.max(0.05);

        // Clip canvas inside paintable region (right/below 18px rulers)
        let _ = cr.save();
        cr.rectangle(RULER_SIZE, RULER_SIZE, paint_w, paint_h);
        cr.clip();

        // 2. Canvas transform space
        let _ = cr.save();
        cr.translate(
            RULER_SIZE + paint_w * 0.5 + self.pan_x,
            RULER_SIZE + paint_h * 0.5 + self.pan_y,
        );
        cr.rotate(self.rotation_deg.to_radians());
        cr.scale(z, z);
        cr.translate(-cw * 0.5, -ch * 0.5);

        // Clip & checkerboard (repeating cached 24x24 pattern scaled to 12px screen tiles)
        cr.rectangle(0.0, 0.0, cw, ch);
        cr.clip();
        if let Some(checker) = self.ensure_checker_surface() {
            let pattern = cairo::SurfacePattern::create(checker);
            pattern.set_extend(cairo::Extend::Repeat);
            pattern.set_filter(cairo::Filter::Nearest);
            pattern.set_matrix(cairo::Matrix::new(z, 0.0, 0.0, z, 0.0, 0.0));
            let _ = cr.set_source(&pattern);
            let _ = cr.paint();
        } else {
            cr.set_source_rgb(0.95, 0.95, 0.96);
            let _ = cr.paint();
        }

        // Composited RGBA canvas image (Smart / Smooth / Nearest viewport filtering)
        let canvas_surface = self.surface.clone();
        if let Some(surface) = canvas_surface {
            let effective_scale = z * scale_factor.max(1.0);
            let tier = resolve_canvas_filter_tier(
                self.canvas_filter_mode,
                effective_scale,
                self.canvas_width.max(1),
                self.canvas_height.max(1),
                self.rotation_deg,
            );
            let mut painted = false;
            // Quality downscaling for the Cairo fallback: sample a cached box-filtered
            // mip so the remaining scale stays in [0.5, 1.0). Using `Filter::Good` here
            // makes cairo/pixman rebuild its own pyramid whenever the source is dirty.
            if tier == 2 && effective_scale > 0.0 {
                let mut level = 0u32;
                let mut remaining = effective_scale;
                while remaining <= 0.5 && level < MAX_CANVAS_MIP_LEVEL {
                    remaining *= 2.0;
                    level += 1;
                }
                if level > 0 {
                    if let Some(mip) = self.ensure_canvas_mip(level) {
                        let inv = 1.0 / f64::from(1u32 << level);
                        let pattern = cairo::SurfacePattern::create(&mip);
                        pattern.set_filter(cairo::Filter::Bilinear);
                        pattern.set_matrix(cairo::Matrix::new(inv, 0.0, 0.0, inv, 0.0, 0.0));
                        let _ = cr.set_source(&pattern);
                        let _ = cr.paint();
                        painted = true;
                    }
                }
            }
            if !painted {
                let filter = match tier {
                    0 => cairo::Filter::Nearest,
                    2 => cairo::Filter::Good,
                    _ => cairo::Filter::Bilinear,
                };
                let _ = cr.set_source_surface(&surface, 0.0, 0.0);
                let pattern = cr.source();
                pattern.set_filter(filter);
                let _ = cr.paint();
            }
        }

        // Viewport-culled pixel grid when zoomed >= 4x
        let show_grid = self.show_pixel_grid
            || self.overlay.as_ref().is_some_and(|o| o.pixel_grid_visible);
        if show_grid && z >= 4.0 {
            let corners = [
                self.view_to_canvas(RULER_SIZE, RULER_SIZE, vw, vh),
                self.view_to_canvas(vw, RULER_SIZE, vw, vh),
                self.view_to_canvas(RULER_SIZE, vh, vw, vh),
                self.view_to_canvas(vw, vh, vw, vh),
            ];
            let min_x = corners
                .iter()
                .map(|c| c.0)
                .fold(f64::INFINITY, f64::min)
                .floor()
                .max(1.0) as u32;
            let max_x = corners
                .iter()
                .map(|c| c.0)
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil()
                .min(self.canvas_width as f64) as u32;
            let min_y = corners
                .iter()
                .map(|c| c.1)
                .fold(f64::INFINITY, f64::min)
                .floor()
                .max(1.0) as u32;
            let max_y = corners
                .iter()
                .map(|c| c.1)
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil()
                .min(self.canvas_height as f64) as u32;
            if min_x < max_x || min_y < max_y {
                let y0 = (min_y.saturating_sub(1)) as f64;
                let y1 = max_y.min(self.canvas_height) as f64;
                let x0 = (min_x.saturating_sub(1)) as f64;
                let x1 = max_x.min(self.canvas_width) as f64;
                cr.set_source_rgba(0.5, 0.5, 0.55, 0.35);
                cr.set_line_width(1.0 / z);
                for gx in min_x..max_x.min(self.canvas_width) {
                    cr.move_to(gx as f64, y0);
                    cr.line_to(gx as f64, y1);
                }
                for gy in min_y..max_y.min(self.canvas_height) {
                    cr.move_to(x0, gy as f64);
                    cr.line_to(x1, gy as f64);
                }
                let _ = cr.stroke();
            }
        }

        // Canvas border
        cr.reset_clip();
        if self.is_dark {
            let fg = (canvas_gray + 46.0).min(255.0) / 255.0;
            cr.set_source_rgba(fg, fg, fg, 1.0);
        } else {
            cr.set_source_rgba(188.0 / 255.0, 188.0 / 255.0, 198.0 / 255.0, 1.0);
        }
        cr.set_line_width(1.0 / z);
        cr.rectangle(0.0, 0.0, cw, ch);
        let _ = cr.stroke();
        let _ = cr.restore();

        // Fallback Cairo cursor (in GL mode the cursor is rendered directly on GPU)
        self.draw_cairo_cursor(cr, vw, vh);
        let _ = cr.restore();
    }

    fn draw_cairo_cursor(&self, cr: &cairo::Context, vw: f64, vh: f64) {
        let Some(ref ov) = self.overlay else {
            return;
        };
        let z = self.zoom.max(0.05);
        let cursor_view_pos = self.hover_view_pos.filter(|_| !ov.cursor_resizing).or_else(|| {
            if ov.cursor_visible {
                Some(self.canvas_to_view(ov.cursor_x, ov.cursor_y, vw, vh))
            } else {
                None
            }
        });
        if let Some((vx, vy)) = cursor_view_pos {
            if !self.view_panning && !self.view_rotating && !self.space_pressed {
                if ov.cursor_kind == "brush" {
                    let screen_diam = if ov.cursor_diameter.is_finite() && ov.cursor_diameter > 0.0
                    {
                        ov.cursor_diameter * z
                    } else {
                        1.0
                    };
                    let r = (screen_diam * 0.5).max(0.5);
                    let outer_r = r + 1.0;
                    let inner_r = (r - 1.0).max(0.0);
                    cr.set_line_width(1.0);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                    cr.arc(vx, vy, outer_r, 0.0, std::f64::consts::TAU);
                    let _ = cr.stroke();
                    cr.set_source_rgba(0.0, 0.0, 0.0, 1.0);
                    cr.arc(vx, vy, r, 0.0, std::f64::consts::TAU);
                    let _ = cr.stroke();
                    if inner_r > 0.0 {
                        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        cr.arc(vx, vy, inner_r, 0.0, std::f64::consts::TAU);
                        let _ = cr.stroke();
                    } else {
                        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        cr.rectangle(vx - 0.5, vy - 0.5, 1.0, 1.0);
                        let _ = cr.fill();
                    }
                } else if matches!(
                    ov.cursor_kind.as_str(),
                    "crosshair" | "eyedropper" | "bucket" | "wand"
                ) {
                    let gap = 3.0;
                    let arm = 10.0;
                    for (r, g, b, a, w) in [
                        (0.0, 0.0, 0.0, 0.78, 2.5),
                        (1.0, 1.0, 1.0, 0.96, 1.1),
                    ] {
                        cr.set_source_rgba(r, g, b, a);
                        cr.set_line_width(w);
                        cr.move_to(vx - arm, vy);
                        cr.line_to(vx - gap, vy);
                        cr.move_to(vx + gap, vy);
                        cr.line_to(vx + arm, vy);
                        cr.move_to(vx, vy - arm);
                        cr.line_to(vx, vy - gap);
                        cr.move_to(vx, vy + gap);
                        cr.line_to(vx, vy + arm);
                        let _ = cr.stroke();
                    }
                    cr.arc(vx, vy, 1.25, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.96);
                    let _ = cr.fill();
                }
            }
        }
    }

    /// Transparent screen-space vector overlay layer (guides, symmetry, marching ants,
    /// selection/shape/pen/transform/text previews). Hidden whenever empty so steady-state
    /// painting incurs zero full-viewport Cairo rasterization.
    fn draw_vector_overlays(&mut self, cr: &cairo::Context, width: i32, height: i32) {
        let vw = width.max(1) as f64;
        let vh = height.max(1) as f64;
        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        let z = self.zoom.max(0.05);

        let _ = cr.save();
        cr.rectangle(RULER_SIZE, RULER_SIZE, paint_w, paint_h);
        cr.clip();

        // 3. Crisp screen-space Cairo vector overlays
        if let Some(ov) = self.overlay.clone() {
            // 3a. Perspective guide lines & VP handles
            if ov.perspective_visible {
                for &(x0, y0, x1, y1, is_horizon) in &ov.perspective_lines {
                    let (vx0, vy0) = self.canvas_to_view(x0, y0, vw, vh);
                    let (vx1, vy1) = self.canvas_to_view(x1, y1, vw, vh);
                    if is_horizon {
                        cr.set_source_rgba(1.0, 0.68, 0.22, 0.85);
                        cr.set_line_width(1.5);
                    } else {
                        cr.set_source_rgba(0.26, 0.78, 1.0, 0.45);
                        cr.set_line_width(1.0);
                    }
                    cr.move_to(vx0, vy0);
                    cr.line_to(vx1, vy1);
                    let _ = cr.stroke();
                }
                for &(hx, hy) in &ov.perspective_handles {
                    let (vx, vy) = self.canvas_to_view(hx, hy, vw, vh);
                    cr.arc(vx, vy, 7.0, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(0.14, 0.66, 1.0, 0.92);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                    cr.set_line_width(1.5);
                    let _ = cr.stroke();
                }
            }

            // 3a2. Symmetry axis guide lines & center reticle
            if ov.symmetry_visible && !ov.symmetry_lines.is_empty() {
                let _ = cr.save();
                cr.set_dash(&[6.0, 4.0], 0.0);
                for &(x0, y0, x1, y1) in &ov.symmetry_lines {
                    let (vx0, vy0) = self.canvas_to_view(x0, y0, vw, vh);
                    let (vx1, vy1) = self.canvas_to_view(x1, y1, vw, vh);
                    cr.set_source_rgba(0.04, 0.06, 0.09, 0.25);
                    cr.set_line_width(2.4);
                    cr.move_to(vx0, vy0);
                    cr.line_to(vx1, vy1);
                    let _ = cr.stroke();

                    cr.set_source_rgba(56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.78);
                    cr.set_line_width(1.4);
                    cr.move_to(vx0, vy0);
                    cr.line_to(vx1, vy1);
                    let _ = cr.stroke();
                }
                if let Some((ax, ay)) = ov.symmetry_axis {
                    cr.set_dash(&[], 0.0);
                    let (vx, vy) = self.canvas_to_view(ax, ay, vw, vh);
                    cr.arc(vx, vy, 5.0, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(0.04, 0.06, 0.09, 0.35);
                    cr.set_line_width(2.6);
                    let _ = cr.stroke_preserve();
                    cr.set_source_rgba(56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.92);
                    cr.set_line_width(1.5);
                    let _ = cr.stroke();

                    cr.set_line_width(1.25);
                    cr.move_to(vx - 3.0, vy);
                    cr.line_to(vx + 3.0, vy);
                    cr.move_to(vx, vy - 3.0);
                    cr.line_to(vx, vy + 3.0);
                    let _ = cr.stroke();
                }
                let _ = cr.restore();
            }

            // 3b. Animated marching ants selection polygons
            if !ov.selection_polygons.is_empty() {
                for poly in &ov.selection_polygons {
                    if poly.len() < 2 {
                        continue;
                    }
                    let (fx, fy) = self.canvas_to_view(poly[0].0, poly[0].1, vw, vh);
                    cr.move_to(fx, fy);
                    for &(px, py) in &poly[1..] {
                        let (vx, vy) = self.canvas_to_view(px, py, vw, vh);
                        cr.line_to(vx, vy);
                    }
                    cr.close_path();
                }
                if ov.selection_fill_alpha > 0.0 {
                    cr.set_fill_rule(cairo::FillRule::EvenOdd);
                    cr.set_source_rgba(
                        138.0 / 255.0,
                        43.0 / 255.0,
                        226.0 / 255.0,
                        ov.selection_fill_alpha,
                    );
                    let _ = cr.fill_preserve();
                    cr.set_fill_rule(cairo::FillRule::Winding);
                }
                cr.set_line_width(1.25);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                let _ = cr.stroke_preserve();
                cr.set_dash(&[6.0, 6.0], self.marching_phase);
                cr.set_source_rgba(0.05, 0.05, 0.08, 0.95);
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }

            // 3c. Live selection preview (rectangle / ellipse / polygon rubber-band)
            if let Some(ref sp) = ov.selection_preview {
                let mut canvas_pts = sp.points.clone();
                if canvas_pts.len() < 2 {
                    let [min_x, min_y, max_x, max_y] = sp.bounds;
                    if (max_x - min_x).abs() > 0.01 || (max_y - min_y).abs() > 0.01 {
                        if sp.shape == "ellipse" {
                            let cx = (min_x + max_x) * 0.5;
                            let cy = (min_y + max_y) * 0.5;
                            let rx = (max_x - min_x).abs() * 0.5;
                            let ry = (max_y - min_y).abs() * 0.5;
                            for i in 0..48 {
                                let a = (i as f64 / 48.0) * std::f64::consts::TAU;
                                canvas_pts.push((cx + rx * a.cos(), cy + ry * a.sin()));
                            }
                        } else {
                            canvas_pts = vec![
                                (min_x, min_y),
                                (max_x, min_y),
                                (max_x, max_y),
                                (min_x, max_y),
                            ];
                        }
                    }
                }
                if canvas_pts.len() >= 2 {
                    let view_pts: Vec<(f64, f64)> = canvas_pts
                        .iter()
                        .map(|&(px, py)| self.canvas_to_view(px, py, vw, vh))
                        .collect();
                    if view_pts.len() >= 3 {
                        cr.move_to(view_pts[0].0, view_pts[0].1);
                        for &(vx, vy) in &view_pts[1..] {
                            cr.line_to(vx, vy);
                        }
                        cr.close_path();
                        cr.set_source_rgba(138.0 / 255.0, 43.0 / 255.0, 226.0 / 255.0, 85.0 / 255.0);
                        let _ = cr.fill();
                    }
                    cr.move_to(view_pts[0].0, view_pts[0].1);
                    for &(vx, vy) in &view_pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    if sp.closed {
                        cr.close_path();
                    }
                    cr.set_line_width(1.4);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.92);
                    let _ = cr.stroke_preserve();
                    cr.set_dash(&[5.0, 5.0], self.marching_phase);
                    cr.set_source_rgba(138.0 / 255.0, 43.0 / 255.0, 226.0 / 255.0, 0.98);
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);

                    if sp.shape == "polygon" && !sp.closed {
                        let vertex_count = if sp.hover.is_some() {
                            view_pts.len().saturating_sub(1)
                        } else {
                            view_pts.len()
                        };
                        for (idx, &(vx, vy)) in view_pts.iter().take(vertex_count).enumerate() {
                            let r = if idx == 0 { 4.5 } else { 3.2 };
                            cr.arc(vx, vy, r, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                            let _ = cr.fill_preserve();
                            cr.set_source_rgba(138.0 / 255.0, 43.0 / 255.0, 226.0 / 255.0, 1.0);
                            cr.set_line_width(1.3);
                            let _ = cr.stroke();
                        }
                    }
                }
            }

            // 3d. Live shape tool preview (rectangle / ellipse / triangle / line)
            if let Some(ref shp) = ov.shape_preview {
                let mut canvas_pts = shp.points.clone();
                if canvas_pts.len() < 2 {
                    canvas_pts = vec![shp.start, shp.end];
                }
                let view_pts: Vec<(f64, f64)> = canvas_pts
                    .iter()
                    .map(|&(px, py)| self.canvas_to_view(px, py, vw, vh))
                    .collect();
                if view_pts.len() >= 2 {
                    let a = (((shp.color_argb >> 24) & 0xFF) as f64 / 255.0).max(0.45);
                    let r = ((shp.color_argb >> 16) & 0xFF) as f64 / 255.0;
                    let g = ((shp.color_argb >> 8) & 0xFF) as f64 / 255.0;
                    let b = (shp.color_argb & 0xFF) as f64 / 255.0;
                    let is_line = shp.variant == "line";

                    cr.move_to(view_pts[0].0, view_pts[0].1);
                    for &(vx, vy) in &view_pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    if !is_line {
                        cr.close_path();
                        if shp.filled {
                            cr.set_source_rgba(r, g, b, (a * 0.72).clamp(0.18, 0.85));
                            let _ = cr.fill_preserve();
                        }
                    }
                    let stroke_w = (shp.stroke_width * z).clamp(1.25, 256.0);
                    cr.set_line_join(cairo::LineJoin::Round);
                    cr.set_line_cap(cairo::LineCap::Round);
                    cr.set_line_width(stroke_w);
                    cr.set_source_rgba(r, g, b, a * 0.85);
                    let _ = cr.stroke_preserve();

                    // High-contrast guide hairline so preview remains visible on matching colors
                    cr.set_line_width(1.0);
                    cr.set_dash(&[4.0, 4.0], 0.0);
                    cr.set_source_rgba(0.24, 0.68, 1.0, 0.90);
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);
                }
            }

            // 3e. Perspective pen live alignment preview (green when snapped valid, red when invalid)
            if let Some(ref pp) = ov.perspective_pen_preview {
                let (ax, ay) = self.canvas_to_view(pp.anchor.0, pp.anchor.1, vw, vh);
                let (tx, ty) = self.canvas_to_view(pp.target.0, pp.target.1, vw, vh);
                let (sx, sy) = self.canvas_to_view(pp.snapped.0, pp.snapped.1, vw, vh);
                let (lr, lg, lb) = if pp.valid {
                    (0.18, 0.84, 0.42)
                } else {
                    (0.96, 0.28, 0.28)
                };

                if (tx - sx).hypot(ty - sy) > 2.0 {
                    cr.set_dash(&[4.0, 4.0], 0.0);
                    cr.set_line_width(1.0);
                    cr.set_source_rgba(lr, lg, lb, 0.42);
                    cr.move_to(ax, ay);
                    cr.line_to(tx, ty);
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);
                }

                // Dark halo + crisp green/red line
                cr.set_line_cap(cairo::LineCap::Round);
                cr.set_line_width(3.2);
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
                cr.move_to(ax, ay);
                cr.line_to(sx, sy);
                let _ = cr.stroke_preserve();
                cr.set_line_width(1.8);
                cr.set_source_rgba(lr, lg, lb, 0.96);
                let _ = cr.stroke();

                // Anchor node
                cr.arc(ax, ay, 4.5, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(lr, lg, lb, 1.0);
                cr.set_line_width(1.6);
                let _ = cr.stroke();

                // Snapped endpoint node
                cr.arc(sx, sy, 4.0, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(lr, lg, lb, 0.95);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                cr.set_line_width(1.3);
                let _ = cr.stroke();
            }

            // 3f. Free transform quad & handles
            if let Some(corners) = ov.free_transform_corners {
                let pts: Vec<(f64, f64)> = corners
                    .iter()
                    .map(|&(x, y)| self.canvas_to_view(x, y, vw, vh))
                    .collect();
                cr.set_source_rgba(0.25, 0.62, 1.0, 0.95);
                cr.set_line_width(1.5);
                cr.move_to(pts[0].0, pts[0].1);
                cr.line_to(pts[1].0, pts[1].1);
                cr.line_to(pts[2].0, pts[2].1);
                cr.line_to(pts[3].0, pts[3].1);
                cr.close_path();
                let _ = cr.stroke();

                for &(hx, hy, is_rot) in &ov.free_transform_handles {
                    let (vx, vy) = self.canvas_to_view(hx, hy, vw, vh);
                    if is_rot {
                        cr.arc(vx, vy, 6.0, 0.0, std::f64::consts::TAU);
                    } else {
                        cr.rectangle(vx - 4.5, vy - 4.5, 9.0, 9.0);
                    }
                    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(0.16, 0.52, 0.98, 1.0);
                    cr.set_line_width(1.5);
                    let _ = cr.stroke();
                }
            }

            // 3f2. 3D Layer Gizmo (X=#FF4D5A, Y=#38D97A, Z=#4DA3FF)
            if let Some(ref gz) = ov.scene3d_gizmo {
                let (cx, cy) = self.canvas_to_view(gz.center.0, gz.center.1, vw, vh);
                let (xx, xy) = self.canvas_to_view(gz.axis_x.0, gz.axis_x.1, vw, vh);
                let (yx, yy) = self.canvas_to_view(gz.axis_y.0, gz.axis_y.1, vw, vh);
                let (zx, zy) = self.canvas_to_view(gz.axis_z.0, gz.axis_z.1, vw, vh);
                let is_scale = gz.mode == "scale";
                let is_translate = gz.mode == "translate";
                let is_rotate = !is_scale && !is_translate;

                cr.set_line_cap(cairo::LineCap::Round);
                cr.set_line_join(cairo::LineJoin::Round);

                if is_rotate {
                    let rx = (xx - cx).hypot(xy - cy);
                    let ry = (yx - cx).hypot(yy - cy);
                    let rz = (zx - cx).hypot(zy - cy);
                    let ring_r = 24.0_f64.max(rx.max(ry.max(rz)));
                    cr.arc(cx, cy, ring_r, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(0.04, 0.04, 0.06, 0.45);
                    cr.set_line_width(2.8);
                    let _ = cr.stroke_preserve();
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
                    cr.set_line_width(1.25);
                    let _ = cr.stroke();
                }

                let axes = [
                    ("x", (xx, xy), (1.0, 77.0 / 255.0, 90.0 / 255.0)),
                    ("y", (yx, yy), (56.0 / 255.0, 217.0 / 255.0, 122.0 / 255.0)),
                    ("z", (zx, zy), (77.0 / 255.0, 163.0 / 255.0, 1.0)),
                ];
                for &(key, (ex, ey), (r, g, b)) in &axes {
                    let is_active = gz.active_axis.as_deref() == Some(key);
                    let line_w = if is_active { 3.8 } else { 2.2 };
                    let alpha = if is_active { 1.0 } else { 0.90 };

                    cr.move_to(cx, cy);
                    cr.line_to(ex, ey);
                    cr.set_source_rgba(0.04, 0.04, 0.06, 0.72);
                    cr.set_line_width(line_w + 2.0);
                    let _ = cr.stroke_preserve();
                    cr.set_source_rgba(r, g, b, alpha);
                    cr.set_line_width(line_w);
                    let _ = cr.stroke();

                    let dx = ex - cx;
                    let dy = ey - cy;
                    let len = dx.hypot(dy);
                    let (ux, uy) = if len > 1e-3 { (dx / len, dy / len) } else { (1.0, 0.0) };
                    let (nx, ny) = (-uy, ux);

                    if is_scale {
                        let hs = if is_active { 6.0 } else { 4.5 };
                        cr.rectangle(ex - hs, ey - hs, hs * 2.0, hs * 2.0);
                        cr.set_source_rgba(r, g, b, alpha);
                        let _ = cr.fill_preserve();
                        if is_active {
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        } else {
                            cr.set_source_rgba(0.05, 0.05, 0.08, 0.95);
                        }
                        cr.set_line_width(1.4);
                        let _ = cr.stroke();
                    } else if is_translate {
                        let ah_len = if is_active { 13.0 } else { 10.5 };
                        let ah_hw = if is_active { 5.8 } else { 4.6 };
                        let tip = (ex + ux * (ah_len * 0.45), ey + uy * (ah_len * 0.45));
                        let base_l = (
                            ex - ux * (ah_len * 0.55) + nx * ah_hw,
                            ey - uy * (ah_len * 0.55) + ny * ah_hw,
                        );
                        let base_r = (
                            ex - ux * (ah_len * 0.55) - nx * ah_hw,
                            ey - uy * (ah_len * 0.55) - ny * ah_hw,
                        );
                        cr.move_to(tip.0, tip.1);
                        cr.line_to(base_l.0, base_l.1);
                        cr.line_to(base_r.0, base_r.1);
                        cr.close_path();
                        cr.set_source_rgba(r, g, b, alpha);
                        let _ = cr.fill_preserve();
                        if is_active {
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        } else {
                            cr.set_source_rgba(0.05, 0.05, 0.08, 0.90);
                        }
                        cr.set_line_width(1.25);
                        let _ = cr.stroke();
                    } else {
                        let hr = if is_active { 6.8 } else { 5.2 };
                        cr.arc(ex, ey, hr, 0.0, std::f64::consts::TAU);
                        cr.set_source_rgba(0.06, 0.06, 0.09, 0.85);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgba(r, g, b, alpha);
                        cr.set_line_width(if is_active { 2.8 } else { 2.1 });
                        let _ = cr.stroke();
                        let dr = if is_active { 2.4 } else { 1.8 };
                        cr.arc(ex, ey, dr, 0.0, std::f64::consts::TAU);
                        if is_active {
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        } else {
                            cr.set_source_rgba(r, g, b, alpha);
                        }
                        let _ = cr.fill();
                    }
                }

                // White origin ring
                cr.arc(cx, cy, 5.5, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(0.05, 0.05, 0.08, 0.82);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
                cr.set_line_width(2.0);
                let _ = cr.stroke();
                cr.arc(cx, cy, 1.8, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
                let _ = cr.fill();
            }

            // 3g. Curve pen committed nodes & interactive smooth Bezier/quadratic preview
            if !ov.curve_points.is_empty() {
                let pts: Vec<(f64, f64)> = ov
                    .curve_points
                    .iter()
                    .map(|&(x, y)| self.canvas_to_view(x, y, vw, vh))
                    .collect();
                if pts.len() >= 2 {
                    cr.set_source_rgba(0.98, 0.48, 0.18, 0.72);
                    cr.set_line_width(1.35);
                    cr.move_to(pts[0].0, pts[0].1);
                    for &(vx, vy) in &pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    let _ = cr.stroke();
                }
                for &(vx, vy) in &pts {
                    cr.arc(vx, vy, 3.8, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(0.98, 0.48, 0.18, 1.0);
                    cr.set_line_width(1.4);
                    let _ = cr.stroke();
                }
            }
            if ov.curve_pen.active || ov.curve_pen.placing || !ov.curve_pen.preview_points.is_empty() {
                let smooth_pts: Vec<(f64, f64)> = ov
                    .curve_pen
                    .preview_points
                    .iter()
                    .map(|&(x, y)| self.canvas_to_view(x, y, vw, vh))
                    .collect();
                if smooth_pts.len() >= 2 {
                    cr.set_line_cap(cairo::LineCap::Round);
                    cr.set_line_join(cairo::LineJoin::Round);
                    cr.move_to(smooth_pts[0].0, smooth_pts[0].1);
                    for &(vx, vy) in &smooth_pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    cr.set_line_width(3.0);
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
                    let _ = cr.stroke_preserve();
                    cr.set_line_width(1.8);
                    cr.set_source_rgba(0.98, 0.48, 0.18, 0.96);
                    let _ = cr.stroke();
                }

                let anchor_v = ov
                    .curve_pen
                    .anchor
                    .map(|(x, y)| self.canvas_to_view(x, y, vw, vh));
                let end_v = ov
                    .curve_pen
                    .end
                    .map(|(x, y)| self.canvas_to_view(x, y, vw, vh));
                let ctrl_v = ov
                    .curve_pen
                    .control
                    .map(|(x, y)| self.canvas_to_view(x, y, vw, vh));

                if let Some((cx, cy)) = ctrl_v {
                    cr.set_dash(&[4.0, 4.0], 0.0);
                    cr.set_line_width(1.1);
                    cr.set_source_rgba(0.28, 0.74, 1.0, 0.85);
                    if let Some((ax, ay)) = anchor_v {
                        cr.move_to(ax, ay);
                        cr.line_to(cx, cy);
                        let _ = cr.stroke();
                    }
                    if let Some((ex, ey)) = end_v {
                        cr.move_to(ex, ey);
                        cr.line_to(cx, cy);
                        let _ = cr.stroke();
                    }
                    cr.set_dash(&[], 0.0);

                    // Control handle diamond/circle
                    cr.arc(cx, cy, 4.2, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(0.24, 0.72, 1.0, 0.95);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
                    cr.set_line_width(1.4);
                    let _ = cr.stroke();
                }

                for pt in [anchor_v, end_v].into_iter().flatten() {
                    cr.arc(pt.0, pt.1, 4.5, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(0.98, 0.48, 0.18, 1.0);
                    cr.set_line_width(1.6);
                    let _ = cr.stroke();
                }
            }

            // 3g-2. Photoshop-style vector pen path, Bezier handles, anchors & hover feedback
            if ov.vector_pen.active {
                let _ = cr.save();
                let ps_r = 30.0 / 255.0;
                let ps_g = 136.0 / 255.0;
                let ps_b = 229.0 / 255.0;

                // 1. Main path curve (contrast halo + PS blue solid stroke)
                let curve_pts: Vec<(f64, f64)> = ov
                    .vector_pen
                    .curve_points
                    .iter()
                    .map(|&(x, y)| self.canvas_to_view(x, y, vw, vh))
                    .collect();
                if curve_pts.len() >= 2 {
                    cr.set_line_cap(cairo::LineCap::Round);
                    cr.set_line_join(cairo::LineJoin::Round);
                    cr.move_to(curve_pts[0].0, curve_pts[0].1);
                    for &(vx, vy) in &curve_pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    cr.set_line_width(2.6);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.55);
                    let _ = cr.stroke_preserve();
                    cr.set_line_width(1.5);
                    cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                    let _ = cr.stroke();
                }

                // 2. Rubber-band live preview curve (dashed PS blue)
                let rubber_pts: Vec<(f64, f64)> = ov
                    .vector_pen
                    .rubber_points
                    .iter()
                    .map(|&(x, y)| self.canvas_to_view(x, y, vw, vh))
                    .collect();
                if rubber_pts.len() >= 2 {
                    cr.set_line_cap(cairo::LineCap::Round);
                    cr.set_line_join(cairo::LineJoin::Round);
                    cr.set_dash(&[5.0, 4.0], 0.0);
                    cr.move_to(rubber_pts[0].0, rubber_pts[0].1);
                    for &(vx, vy) in &rubber_pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    cr.set_line_width(1.3);
                    cr.set_source_rgba(ps_r, ps_g, ps_b, 0.78);
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);
                }

                // 3. Bezier control handles (lines + white/blue knobs)
                let draw_vp_handle = |ax: f64, ay: f64, hx: f64, hy: f64| {
                    cr.set_line_width(1.0);
                    cr.set_source_rgba(ps_r, ps_g, ps_b, 0.85);
                    cr.move_to(ax, ay);
                    cr.line_to(hx, hy);
                    let _ = cr.stroke();

                    cr.arc(hx, hy, 3.2, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                    cr.set_line_width(1.3);
                    let _ = cr.stroke();
                };
                for anc in &ov.vector_pen.anchors {
                    let (ax, ay) = self.canvas_to_view(anc.pos.0, anc.pos.1, vw, vh);
                    if let Some((ix, iy)) = anc.handle_in {
                        let (vx, vy) = self.canvas_to_view(ix, iy, vw, vh);
                        draw_vp_handle(ax, ay, vx, vy);
                    }
                    if let Some((ox, oy)) = anc.handle_out {
                        let (vx, vy) = self.canvas_to_view(ox, oy, vw, vh);
                        draw_vp_handle(ax, ay, vx, vy);
                    }
                }

                // 4. Anchor squares (drawn above control handles)
                cr.set_line_cap(cairo::LineCap::Butt);
                cr.set_line_join(cairo::LineJoin::Miter);
                for anc in &ov.vector_pen.anchors {
                    let (ax, ay) = self.canvas_to_view(anc.pos.0, anc.pos.1, vw, vh);
                    cr.rectangle(ax - 3.0, ay - 3.0, 6.0, 6.0);
                    if anc.selected {
                        cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        cr.set_line_width(1.2);
                        let _ = cr.stroke();
                    } else {
                        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                        cr.set_line_width(1.4);
                        let _ = cr.stroke();
                    }
                }

                // 5. Hover interaction feedback
                if let Some((hcx, hcy)) = ov.vector_pen.hover_point {
                    let (hx, hy) = self.canvas_to_view(hcx, hcy, vw, vh);
                    match ov.vector_pen.hover_kind.as_str() {
                        "close" => {
                            cr.arc(hx, hy, 7.5, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                            cr.set_line_width(1.8);
                            let _ = cr.stroke();
                        }
                        "add" => {
                            cr.arc(hx, hy, 4.5, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                            let _ = cr.fill_preserve();
                            cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                            cr.set_line_width(1.3);
                            let _ = cr.stroke();
                            cr.set_line_cap(cairo::LineCap::Round);
                            cr.set_line_width(1.2);
                            cr.move_to(hx - 2.2, hy);
                            cr.line_to(hx + 2.2, hy);
                            cr.move_to(hx, hy - 2.2);
                            cr.line_to(hx, hy + 2.2);
                            let _ = cr.stroke();
                        }
                        "delete" => {
                            cr.arc(hx, hy, 7.0, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(229.0 / 255.0, 57.0 / 255.0, 53.0 / 255.0, 1.0);
                            cr.set_line_width(1.8);
                            let _ = cr.stroke();
                        }
                        "convert" => {
                            cr.arc(hx, hy, 7.0, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(251.0 / 255.0, 140.0 / 255.0, 0.0, 1.0);
                            cr.set_line_width(1.8);
                            let _ = cr.stroke();
                        }
                        "select" => {
                            cr.arc(hx, hy, 6.5, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(ps_r, ps_g, ps_b, 0.28);
                            let _ = cr.fill_preserve();
                            cr.set_source_rgba(ps_r, ps_g, ps_b, 0.85);
                            cr.set_line_width(1.2);
                            let _ = cr.stroke();
                        }
                        _ => {}
                    }
                }

                let _ = cr.restore();
            }

            // 3h. Text hover highlight border (rotated-aware 1px crisp contrasting solid frame)
            if let Some(ref th) = ov.text_hover {
                let corners = match th.corners {
                    Some([p0, p1, p2, p3]) => [
                        self.canvas_to_view(p0.0, p0.1, vw, vh),
                        self.canvas_to_view(p1.0, p1.1, vw, vh),
                        self.canvas_to_view(p2.0, p2.1, vw, vh),
                        self.canvas_to_view(p3.0, p3.1, vw, vh),
                    ],
                    None => {
                        let [hl, ht, hr, hb] = th.bounds;
                        [
                            self.canvas_to_view(hl, ht, vw, vh),
                            self.canvas_to_view(hr, ht, vw, vh),
                            self.canvas_to_view(hr, hb, vw, vh),
                            self.canvas_to_view(hl, hb, vw, vh),
                        ]
                    }
                };

                cr.move_to(corners[0].0, corners[0].1);
                cr.line_to(corners[1].0, corners[1].1);
                cr.line_to(corners[2].0, corners[2].1);
                cr.line_to(corners[3].0, corners[3].1);
                cr.close_path();
                cr.set_dash(&[], 0.0);
                cr.set_line_join(cairo::LineJoin::Miter);
                cr.set_line_width(2.2);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.72);
                let _ = cr.stroke_preserve();
                cr.set_line_width(1.0);
                cr.set_source_rgba(56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.96);
                let _ = cr.stroke();
            }

            // 3i. Active text session Photoshop-grade vector overlay:
            // creating_box, selection_quads, rotated frame, IME preedit underlines, 8+1 handles, blinking caret.
            // (True text pixels are composited directly by Core `ActiveTextPreview`.)
            if let Some(ref tp) = ov.text_preview {
                if tp.active {
                    let _ = cr.save();

                    // 1. Live rubber-band creation box when dragging to create an area text box
                    if let Some([cx0, cy0, cx1, cy1]) = tp.creating_box {
                        let c_pts = [
                            self.canvas_to_view(cx0, cy0, vw, vh),
                            self.canvas_to_view(cx1, cy0, vw, vh),
                            self.canvas_to_view(cx1, cy1, vw, vh),
                            self.canvas_to_view(cx0, cy1, vw, vh),
                        ];
                        cr.move_to(c_pts[0].0, c_pts[0].1);
                        cr.line_to(c_pts[1].0, c_pts[1].1);
                        cr.line_to(c_pts[2].0, c_pts[2].1);
                        cr.line_to(c_pts[3].0, c_pts[3].1);
                        cr.close_path();
                        cr.set_source_rgba(59.0 / 255.0, 130.0 / 255.0, 246.0 / 255.0, 0.10);
                        let _ = cr.fill_preserve();
                        cr.set_dash(&[], 0.0);
                        cr.set_line_width(2.0);
                        cr.set_source_rgba(1.0, 1.0, 1.0, 0.88);
                        let _ = cr.stroke_preserve();
                        cr.set_dash(&[5.0, 4.0], 0.0);
                        cr.set_line_width(1.25);
                        cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.98);
                        let _ = cr.stroke();
                        cr.set_dash(&[], 0.0);
                    }

                    // Resolve 4 view-space corners (prefer rotated `corners`, fallback to `bounds`)
                    let view_corners = match tp.corners {
                        Some([p0, p1, p2, p3]) => [
                            self.canvas_to_view(p0.0, p0.1, vw, vh),
                            self.canvas_to_view(p1.0, p1.1, vw, vh),
                            self.canvas_to_view(p2.0, p2.1, vw, vh),
                            self.canvas_to_view(p3.0, p3.1, vw, vh),
                        ],
                        None => {
                            let [l, t, r, b] = tp.bounds;
                            [
                                self.canvas_to_view(l, t, vw, vh),
                                self.canvas_to_view(r, t, vw, vh),
                                self.canvas_to_view(r, b, vw, vh),
                                self.canvas_to_view(l, b, vw, vh),
                            ]
                        }
                    };

                    // 2. Multi-line / multi-column selection quads (rotated-aware translucent Photoshop blue)
                    if !tp.selection_quads.is_empty() {
                        cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.28);
                        for quad in &tp.selection_quads {
                            let qp0 = self.canvas_to_view(quad[0].0, quad[0].1, vw, vh);
                            let qp1 = self.canvas_to_view(quad[1].0, quad[1].1, vw, vh);
                            let qp2 = self.canvas_to_view(quad[2].0, quad[2].1, vw, vh);
                            let qp3 = self.canvas_to_view(quad[3].0, quad[3].1, vw, vh);
                            cr.move_to(qp0.0, qp0.1);
                            cr.line_to(qp1.0, qp1.1);
                            cr.line_to(qp2.0, qp2.1);
                            cr.line_to(qp3.0, qp3.1);
                            cr.close_path();
                            let _ = cr.fill();
                        }
                    }

                    // 3. Text box boundary frame
                    cr.move_to(view_corners[0].0, view_corners[0].1);
                    cr.line_to(view_corners[1].0, view_corners[1].1);
                    cr.line_to(view_corners[2].0, view_corners[2].1);
                    cr.line_to(view_corners[3].0, view_corners[3].1);
                    cr.close_path();
                    if tp.is_box_mode {
                        cr.set_source_rgba(59.0 / 255.0, 130.0 / 255.0, 246.0 / 255.0, 0.03);
                        let _ = cr.fill_preserve();
                    }
                    cr.set_line_join(cairo::LineJoin::Miter);
                    cr.set_dash(&[], 0.0);
                    cr.set_line_width(if tp.is_box_mode { 2.0 } else { 1.6 });
                    cr.set_source_rgba(1.0, 1.0, 1.0, if tp.is_box_mode { 0.88 } else { 0.80 });
                    let _ = cr.stroke_preserve();
                    if tp.is_box_mode {
                        cr.set_dash(&[6.0, 3.0], 0.0);
                        cr.set_line_width(1.2);
                        cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.96);
                    } else {
                        cr.set_dash(&[4.0, 4.0], 0.0);
                        cr.set_line_width(1.0);
                        cr.set_source_rgba(59.0 / 255.0, 130.0 / 255.0, 246.0 / 255.0, 0.88);
                    }
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);

                    // 4. IME preedit underlines (thin white halo + 2.0px crisp accent line)
                    if !tp.preedit_underlines.is_empty() {
                        cr.set_line_cap(cairo::LineCap::Round);
                        for seg in &tp.preedit_underlines {
                            let u0 = self.canvas_to_view(seg[0].0, seg[0].1, vw, vh);
                            let u1 = self.canvas_to_view(seg[1].0, seg[1].1, vw, vh);
                            cr.move_to(u0.0, u0.1);
                            cr.line_to(u1.0, u1.1);
                            cr.set_line_width(3.2);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 0.86);
                            let _ = cr.stroke_preserve();
                            cr.set_line_width(2.0);
                            cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.98);
                            let _ = cr.stroke();
                        }
                    }

                    // 5. 8+1 vector transform handles (square scale handles + stalked circular rotation handle)
                    cr.set_dash(&[], 0.0);
                    cr.set_line_cap(cairo::LineCap::Butt);
                    if !tp.handles.is_empty() {
                        let top_mid = (
                            (view_corners[0].0 + view_corners[1].0) * 0.5,
                            (view_corners[0].1 + view_corners[1].1) * 0.5,
                        );
                        if let Some(rot_h) = tp.handles.iter().find(|h| h.kind == "rotate") {
                            let rp = self.canvas_to_view(rot_h.pos.0, rot_h.pos.1, vw, vh);
                            cr.move_to(top_mid.0, top_mid.1);
                            cr.line_to(rp.0, rp.1);
                            cr.set_line_width(2.4);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 0.84);
                            let _ = cr.stroke_preserve();
                            cr.set_line_width(1.1);
                            cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.94);
                            let _ = cr.stroke();
                        }

                        for handle in &tp.handles {
                            let (hx, hy) = self.canvas_to_view(handle.pos.0, handle.pos.1, vw, vh);
                            if handle.kind == "rotate" {
                                cr.arc(hx, hy, 4.5, 0.0, std::f64::consts::TAU);
                                cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                                let _ = cr.fill_preserve();
                                cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 1.0);
                                cr.set_line_width(1.4);
                                let _ = cr.stroke();

                                cr.arc(hx, hy, 1.4, 0.0, std::f64::consts::TAU);
                                cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 1.0);
                                let _ = cr.fill();
                            } else {
                                cr.rectangle(hx - 3.5, hy - 3.5, 7.0, 7.0);
                                cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                                let _ = cr.fill_preserve();
                                cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 1.0);
                                cr.set_line_width(1.3);
                                let _ = cr.stroke();
                            }
                        }
                    } else {
                        for &(hx, hy) in &view_corners {
                            cr.rectangle(hx - 3.5, hy - 3.5, 7.0, 7.0);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                            let _ = cr.fill_preserve();
                            cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 1.0);
                            cr.set_line_width(1.3);
                            let _ = cr.stroke();
                        }
                    }

                    // 6. Blinking vector caret (visible when no selection, or during IME preedit)
                    if (!tp.has_selection || tp.has_preedit) && self.caret_visible {
                        if let Some([(x0, y0), (x1, y1)]) = tp.caret {
                            let p0 = self.canvas_to_view(x0, y0, vw, vh);
                            let p1 = self.canvas_to_view(x1, y1, vw, vh);
                            cr.set_line_cap(cairo::LineCap::Round);
                            cr.move_to(p0.0, p0.1);
                            cr.line_to(p1.0, p1.1);
                            cr.set_line_width(3.2);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 0.90);
                            let _ = cr.stroke_preserve();
                            cr.set_line_width(1.8);
                            cr.set_source_rgba(24.0 / 255.0, 92.0 / 255.0, 232.0 / 255.0, 1.0);
                            let _ = cr.stroke();
                        }
                    }

                    let _ = cr.restore();
                }
            }

        }

        let _ = cr.restore(); // End paintable clip
    }
}

fn report_gtk_render_backend(
    widget: &impl IsA<gtk::Widget>,
    gl_label: Option<&str>,
    fallback_reason: Option<&str>,
) {
    let gsk_env = std::env::var("GSK_RENDERER")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let renderer_name = widget
        .native()
        .and_then(|n| n.renderer())
        .map(|r| r.type_().name().to_string());
    let primary = if let Some(gl) = gl_label {
        gl.to_string()
    } else if let Some(reason) = fallback_reason {
        format!("Cairo (GL fallback: {reason})")
    } else {
        "Cairo".to_string()
    };
    let backend = match (renderer_name, gsk_env) {
        (Some(name), Some(env)) => format!("{primary} · {name} (GSK_RENDERER={env})"),
        (Some(name), None) => format!("{primary} · {name}"),
        (None, Some(env)) => format!("{primary} · GSK_RENDERER={env}"),
        (None, None) => primary,
    };
    native_bridge::set_render_backend_info("Linux", &backend);
}

pub fn build(props: Props, _actions: Actions, theme: Theme) -> impl IsA<gtk::Widget> {
    let root = gtk::Overlay::new();
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.set_focusable(true);
    root.set_can_focus(true);
    root.set_size_request(320, 240);

    // Base layer stack: GPU-accelerated OpenGL/GLES `GLArea` (primary) + automatic Cairo fallback.
    let base_stack = gtk::Stack::new();
    base_stack.set_hexpand(true);
    base_stack.set_vexpand(true);
    base_stack.set_transition_type(gtk::StackTransitionType::None);
    base_stack.set_can_target(false);

    let gl_area = gtk::GLArea::new();
    gl_area.set_hexpand(true);
    gl_area.set_vexpand(true);
    gl_area.set_allowed_apis(gdk::GLAPI::GL | gdk::GLAPI::GLES);
    gl_area.set_auto_render(false);
    gl_area.set_has_depth_buffer(false);
    gl_area.set_has_stencil_buffer(false);
    gl_area.set_can_target(false);

    let fallback_area = gtk::DrawingArea::new();
    fallback_area.set_hexpand(true);
    fallback_area.set_vexpand(true);
    fallback_area.set_can_target(false);

    base_stack.add_named(&gl_area, Some("gl"));
    base_stack.add_named(&fallback_area, Some("cairo"));
    base_stack.set_visible_child_name("gl");
    root.set_child(Some(&base_stack));

    // Transparent vector overlay layer (hidden when empty so steady-state painting does 0 Cairo work).
    let overlay_area = gtk::DrawingArea::new();
    overlay_area.set_hexpand(true);
    overlay_area.set_vexpand(true);
    overlay_area.set_can_target(false);
    overlay_area.set_visible(false);
    root.add_overlay(&overlay_area);

    // Dedicated 18px cached ruler strips (<2% viewport area; zero full-viewport Cairo uploads).
    let top_ruler = gtk::DrawingArea::new();
    top_ruler.set_halign(gtk::Align::Fill);
    top_ruler.set_valign(gtk::Align::Start);
    top_ruler.set_content_height(RULER_SIZE as i32);
    top_ruler.set_can_target(false);
    root.add_overlay(&top_ruler);

    let left_ruler = gtk::DrawingArea::new();
    left_ruler.set_halign(gtk::Align::Start);
    left_ruler.set_valign(gtk::Align::Fill);
    left_ruler.set_content_width(RULER_SIZE as i32);
    left_ruler.set_margin_top(RULER_SIZE as i32);
    left_ruler.set_can_target(false);
    root.add_overlay(&left_ruler);

    let widgets = CanvasWidgets {
        root: root.clone(),
        base_stack,
        gl_area: gl_area.clone(),
        fallback_area: fallback_area.clone(),
        overlay_area: overlay_area.clone(),
        top_ruler: top_ruler.clone(),
        left_ruler: left_ruler.clone(),
    };
    report_gtk_render_backend(&root, Some("OpenGL"), None);

    let state = Rc::new(RefCell::new(CanvasState::new()));

    // 0. GTK4 IMMulticontext for direct in-canvas IME (Fcitx5 / IBus / Wayland text-input)
    let im = gtk::IMMulticontext::new();
    im.set_use_preedit(true);
    im.set_client_widget(Some(&root));
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        im.connect_commit(move |_, text| {
            let mut st = state.borrow_mut();
            st.im_has_preedit = false;
            if native_bridge::dispatch_text_insert(text) {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                st.sync_widget_cursor(&widgets_c.root);
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        im.connect_preedit_changed(move |im_ctx| {
            let (preedit_str, _attrs, cursor_pos) = im_ctx.preedit_string();
            let text = preedit_str.as_str();
            let mut st = state.borrow_mut();
            let changed = if text.is_empty() {
                st.im_has_preedit = false;
                native_bridge::dispatch_text_clear_preedit()
            } else {
                st.im_has_preedit = true;
                let sel_start_utf16 = char_idx_to_utf16(text, cursor_pos);
                native_bridge::dispatch_text_set_preedit(text, sel_start_utf16, 0)
            };
            if changed {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                st.pending_dirty.overlay = true;
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        im.connect_preedit_end(move |_| {
            let mut st = state.borrow_mut();
            st.im_has_preedit = false;
            if native_bridge::dispatch_text_clear_preedit() {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                st.pending_dirty.overlay = true;
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let im_realize = im.clone();
        let state_realize = state.clone();
        root.connect_realize(move |w| {
            im_realize.set_client_widget(Some(w));
            let st = state_realize.borrow();
            report_gtk_render_backend(
                w,
                st.gl_backend_label.as_deref(),
                st.gl_fallback_reason.as_deref(),
            );
        });
        let state_unrealize = state.clone();
        let im_unrealize = im.clone();
        root.connect_unrealize(move |_| {
            native_bridge::reset_frame_clock();
            {
                let mut st = state_unrealize.borrow_mut();
                st.im_focused = false;
                st.im_has_preedit = false;
                st.last_im_cursor_rect = None;
            }
            im_unrealize.reset();
            im_unrealize.focus_out();
            im_unrealize.set_client_widget(gtk::Widget::NONE);
        });
    }
    let focus_ctrl = gtk::EventControllerFocus::new();
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        focus_ctrl.connect_enter(move |_| {
            let mut st = state.borrow_mut();
            if native_bridge::text_is_editing() {
                if !st.im_focused {
                    im_c.focus_in();
                    st.im_focused = true;
                }
                st.reset_caret_blink();
                st.update_im_cursor_location(
                    &im_c,
                    widgets_c.width() as f64,
                    widgets_c.height() as f64,
                );
                st.pending_dirty.overlay = true;
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let state = state.clone();
        let im_c = im.clone();
        focus_ctrl.connect_leave(move |_| {
            let mut st = state.borrow_mut();
            if st.im_focused {
                im_c.focus_out();
                st.im_focused = false;
            }
        });
    }
    root.add_controller(focus_ctrl);

    // 0b. GPU GLArea lifecycle & dirty-rect VRAM rendering
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        gl_area.connect_realize(move |gl| {
            gl.make_current();
            let mut st = state.borrow_mut();
            if let Some(err) = gl.error() {
                let reason = err.message().to_string();
                st.gl_active = false;
                st.gl_renderer = None;
                st.gl_backend_label = None;
                st.gl_fallback_reason = Some(reason);
                let _ = native_bridge::misarin_bridge_invalidate_present();
                st.pending_dirty = SyncDirty::ALL;
                report_gtk_render_backend(
                    &widgets_c.root,
                    None,
                    st.gl_fallback_reason.as_deref(),
                );
                widgets_c.switch_to_cairo_fallback();
                return;
            }
            let is_gles = gl
                .context()
                .is_some_and(|ctx| ctx.api() == gdk::GLAPI::GLES);
            match GlCanvasRenderer::new(is_gles) {
                Ok(renderer) => {
                    let label = renderer.backend_label.clone();
                    st.gl_renderer = Some(renderer);
                    st.gl_backend_label = Some(label);
                    st.gl_fallback_reason = None;
                    st.gl_active = true;
                    let _ = native_bridge::misarin_bridge_invalidate_present();
                    st.pending_dirty = SyncDirty::ALL;
                    report_gtk_render_backend(
                        &widgets_c.root,
                        st.gl_backend_label.as_deref(),
                        None,
                    );
                    widgets_c.switch_to_gl();
                }
                Err(reason) => {
                    st.gl_active = false;
                    st.gl_renderer = None;
                    st.gl_backend_label = None;
                    st.gl_fallback_reason = Some(reason);
                    let _ = native_bridge::misarin_bridge_invalidate_present();
                    st.pending_dirty = SyncDirty::ALL;
                    report_gtk_render_backend(
                        &widgets_c.root,
                        None,
                        st.gl_fallback_reason.as_deref(),
                    );
                    widgets_c.switch_to_cairo_fallback();
                }
            }
        });
    }
    {
        let state = state.clone();
        gl_area.connect_unrealize(move |gl| {
            gl.make_current();
            let mut st = state.borrow_mut();
            if let Some(mut renderer) = st.gl_renderer.take() {
                renderer.destroy();
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        gl_area.connect_resize(move |gl, fb_w, fb_h| {
            let mut st = state.borrow_mut();
            st.gl_fb_w = fb_w.max(1);
            st.gl_fb_h = fb_h.max(1);
            let lw = gl.width().max(1);
            let lh = gl.height().max(1);
            st.report_viewport_size_if_needed(lw as f64, lh as f64);
            st.pending_dirty.rulers = true;
            if st.has_vector_overlay() {
                st.pending_dirty.overlay = true;
            }
            widgets_c.top_ruler.queue_draw();
            widgets_c.left_ruler.queue_draw();
            if st.has_vector_overlay() {
                widgets_c.overlay_area.queue_draw();
            }
            if st.gl_active {
                gl.queue_render();
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_draw = im.clone();
        gl_area.connect_render(move |gl, _ctx| {
            let mut st = state.borrow_mut();
            if !st.gl_active {
                return glib::Propagation::Stop;
            }
            let lw = gl.width().max(1);
            let lh = gl.height().max(1);
            let scale = gl.scale_factor().max(1);
            if let Err(reason) = st.render_gl(lw, lh, scale) {
                if let Some(mut renderer) = st.gl_renderer.take() {
                    renderer.destroy();
                }
                st.gl_active = false;
                st.gl_backend_label = None;
                st.gl_fallback_reason = Some(reason);
                let _ = native_bridge::misarin_bridge_invalidate_present();
                st.pending_dirty = SyncDirty::ALL;
                report_gtk_render_backend(
                    &widgets_c.root,
                    None,
                    st.gl_fallback_reason.as_deref(),
                );
                let widgets_fb = widgets_c.clone();
                glib::idle_add_local_once(move || {
                    widgets_fb.switch_to_cairo_fallback();
                });
            } else {
                st.update_im_cursor_location(&im_draw, lw as f64, lh as f64);
            }
            glib::Propagation::Stop
        });
    }

    // 0c. Fallback Cairo base DrawingArea, vector overlay DrawingArea & cached 18px rulers
    {
        let state = state.clone();
        let im_draw = im.clone();
        fallback_area.set_draw_func(move |da, cr, w, h| {
            let mut st = state.borrow_mut();
            if st.gl_active {
                return;
            }
            let scale_factor = da.scale_factor().max(1) as f64;
            st.draw_fallback_base(cr, w, h, scale_factor);
            st.update_im_cursor_location(&im_draw, w as f64, h as f64);
        });
    }
    {
        let state = state.clone();
        fallback_area.connect_resize(move |_, w, h| {
            if w >= 1 && h >= 1 {
                let mut st = state.borrow_mut();
                if !st.gl_active {
                    st.report_viewport_size_if_needed(w as f64, h as f64);
                }
            }
        });
    }
    {
        let state = state.clone();
        overlay_area.set_draw_func(move |_, cr, w, h| {
            let mut st = state.borrow_mut();
            st.draw_vector_overlays(cr, w, h);
        });
    }
    {
        let state = state.clone();
        let root_c = root.clone();
        top_ruler.set_draw_func(move |da, cr, w, _h| {
            let mut st = state.borrow_mut();
            let scale = da.scale_factor().max(1);
            let total_vh = root_c.height().max(1) as f64;
            st.draw_top_ruler(cr, w, scale, total_vh);
        });
    }
    {
        let state = state.clone();
        let root_c = root.clone();
        left_ruler.set_draw_func(move |da, cr, _w, h| {
            let mut st = state.borrow_mut();
            let scale = da.scale_factor().max(1);
            let total_vw = root_c.width().max(1) as f64;
            st.draw_left_ruler(cr, h, scale, total_vw);
        });
    }

    // Helper: exact GTK4 `GtkGestureStylus` (`stylus_only = true`) predicate.
    // GTK4 stores widget controllers via `g_list_prepend` (LIFO), so `GestureDrag`
    // added after `GestureStylus` runs BEFORE `GestureStylus::down` on the same
    // `GDK_BUTTON_PRESS`. Filtering by `ev.device_tool().is_some()` keeps stylus
    // and mouse/touch controllers strictly mutually exclusive regardless of order.
    fn controller_event_is_stylus(ctrl: &impl IsA<gtk::EventController>) -> bool {
        ctrl.current_event()
            .is_some_and(|ev| ev.device_tool().is_some())
    }
    fn controller_event_button(ctrl: &impl IsA<gtk::EventController>) -> u32 {
        ctrl.current_event()
            .and_then(|ev| ev.downcast::<gdk::ButtonEvent>().ok())
            .map(|b| b.button())
            .unwrap_or(1)
    }

    // 1. Stylus controller (Wacom / Huion / XP-Pen pressure + tilt + eraser end)
    let stylus = gtk::GestureStylus::new();
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        stylus.connect_down(move |g, x, y| {
            widgets_c.grab_focus();
            if x < RULER_SIZE || y < RULER_SIZE {
                return;
            }
            g.set_state(gtk::EventSequenceState::Claimed);
            let mut st = state.borrow_mut();
            if st.stylus_active {
                return;
            }
            let btn = controller_event_button(g);
            st.stylus_active = true;
            st.stylus_button = btn;
            st.hover_view_pos = Some((x, y));
            st.last_drag_x = x;
            st.last_drag_y = y;
            let is_eraser = g
                .device_tool()
                .is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
            let mods_base = st.current_modifiers();
            let alt_held = btn == 3 || (mods_base & MOD_ALT) != 0;

            if btn == 2
                || (!is_eraser
                    && !alt_held
                    && ((st.space_pressed && !native_bridge::text_is_editing())
                        || st.active_tool_is("hand")))
            {
                st.view_panning = true;
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }
            if !is_eraser && !alt_held && st.active_tool_is("rotate") {
                st.view_rotating = true;
                let (cx, cy) = CanvasState::viewport_paint_center(
                    widgets_c.width() as f64,
                    widgets_c.height() as f64,
                );
                st.rotate_last_angle = Some((y - cy).atan2(x - cx));
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }

            let mut mods = mods_base;
            if btn == 3 {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let (cx, cy) =
                st.view_to_canvas(x, y, widgets_c.width() as f64, widgets_c.height() as f64);
            st.hover_canvas_pos = Some((cx, cy));
            // When GTK/Wayland omits the Pressure axis on initial down, pass 0.0 (not 1.0)
            // so CoreState's deferred start stamp waits for the first real pressure sample
            // instead of baking a full-width blob.
            let pressure = if st.stylus_pressure_enabled {
                g.axis(gdk::AxisUse::Pressure).unwrap_or(0.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            st.last_stylus_pressure = pressure;
            let tx = g.axis(gdk::AxisUse::Xtilt).unwrap_or(0.0).clamp(-1.0, 1.0);
            let ty = g.axis(gdk::AxisUse::Ytilt).unwrap_or(0.0).clamp(-1.0, 1.0);
            let barrel_rot = g
                .axis(gdk::AxisUse::Rotation)
                .map(normalize_gdk_rotation_deg)
                .unwrap_or(0.0);
            let dev = if is_eraser {
                DEVICE_STYLUS_ERASER
            } else {
                DEVICE_STYLUS
            };
            let ts = st.now_ms();
            st.event_clock.begin(g.current_event_time(), ts);
            st.active_drawing = true;
            if native_bridge::dispatch_pointer_event_ext(
                POINTER_DOWN,
                cx,
                cy,
                pressure,
                tx,
                ty,
                barrel_rot,
                dev,
                mods,
                ts,
            ) {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        stylus.connect_motion(move |g, x, y| {
            let mut st = state.borrow_mut();
            if !st.stylus_active {
                return;
            }
            st.hover_view_pos = Some((x, y));
            if st.view_panning {
                let dx = x - st.last_drag_x;
                let dy = y - st.last_drag_y;
                st.last_drag_x = x;
                st.last_drag_y = y;
                if native_bridge::dispatch_gesture_at(
                    GESTURE_PINCH_PAN_ROTATE,
                    1.0,
                    0.0,
                    dx,
                    dy,
                    0.0,
                    0.0,
                ) {
                    st.pending_sync = true;
                    st.pending_dirty.canvas = true;
                    st.pending_dirty.rulers = true;
                    if st.has_vector_overlay() {
                        st.pending_dirty.overlay = true;
                    }
                }
                return;
            }
            if st.view_rotating {
                let (cx, cy) = CanvasState::viewport_paint_center(
                    widgets_c.width() as f64,
                    widgets_c.height() as f64,
                );
                if (x - cx).hypot(y - cy) >= 4.0 {
                    let angle = (y - cy).atan2(x - cx);
                    if let Some(prev) = st.rotate_last_angle {
                        let d_angle = wrap_angle_rad(angle - prev);
                        if d_angle.abs() > 1e-6
                            && native_bridge::dispatch_gesture_at(
                                GESTURE_PINCH_PAN_ROTATE,
                                1.0,
                                d_angle,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                            )
                        {
                            st.pending_sync = true;
                            st.pending_dirty.canvas = true;
                            st.pending_dirty.rulers = true;
                            if st.has_vector_overlay() {
                                st.pending_dirty.overlay = true;
                            }
                        }
                    }
                    st.rotate_last_angle = Some(angle);
                }
                return;
            }
            let view_w = widgets_c.width() as f64;
            let view_h = widgets_c.height() as f64;
            let is_eraser = g
                .device_tool()
                .is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
            let dev = if is_eraser {
                DEVICE_STYLUS_ERASER
            } else {
                DEVICE_STYLUS
            };
            let mut mods = st.current_modifiers();
            if st.stylus_button == 3 {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let now = st.now_ms();
            let now_ts = st.event_clock.sample(g.current_event_time(), now).unwrap_or(now);
            let mut any_changed = false;

            // Consume all coalesced high-frequency tablet samples from GTK4's stylus backlog
            // (200-300Hz Wayland/X11 tablet events compressed between 60Hz frames).
            // Skip backlog draining during 3D layer camera drag so only the latest pose is dispatched.
            if !native_bridge::is_scene3d_camera_dragging()
                && let Some(backlog) = g.backlog()
            {
                if !backlog.is_empty() {
                    // GDK4 `GdkTimeCoord.axes` is indexed by `GdkAxisUse` integer values:
                    // Ignore=0, X=1, Y=2, DeltaX=3, DeltaY=4, Pressure=5, Xtilt=6, Ytilt=7.
                    use glib::translate::IntoGlib;
                    let x_idx = gdk::AxisUse::X.into_glib() as usize;
                    let y_idx = gdk::AxisUse::Y.into_glib() as usize;
                    let p_idx = gdk::AxisUse::Pressure.into_glib() as usize;
                    let xt_idx = gdk::AxisUse::Xtilt.into_glib() as usize;
                    let yt_idx = gdk::AxisUse::Ytilt.into_glib() as usize;
                    let rot_idx = gdk::AxisUse::Rotation.into_glib() as usize;
                    for coord in backlog.iter() {
                        let Some(bts) = st.event_clock.sample(coord.time(), now) else {
                            continue;
                        };
                        let flags = coord.flags();
                        if !flags.contains(gdk::AxisFlags::X | gdk::AxisFlags::Y) {
                            continue;
                        }
                        let axes = coord.axes();
                        let bx = axes[x_idx];
                        let by = axes[y_idx];
                        if !bx.is_finite() || !by.is_finite() {
                            continue;
                        }
                        // GDK history excludes the current motion. Stationary
                        // samples can still carry a pressure peak. X11 tools can
                        // have an empty axis mask despite populated axis values.
                        let bp = if st.stylus_pressure_enabled {
                            if axes[p_idx].is_finite()
                                && (flags.contains(gdk::AxisFlags::PRESSURE)
                                    || flags == (gdk::AxisFlags::X | gdk::AxisFlags::Y))
                            {
                                let p = axes[p_idx].clamp(0.0, 1.0);
                                st.last_stylus_pressure = p;
                                p
                            } else {
                                st.last_stylus_pressure
                            }
                        } else {
                            1.0
                        };
                        let btx = if flags.contains(gdk::AxisFlags::XTILT) && axes[xt_idx].is_finite() {
                            axes[xt_idx].clamp(-1.0, 1.0)
                        } else {
                            0.0
                        };
                        let bty = if flags.contains(gdk::AxisFlags::YTILT) && axes[yt_idx].is_finite() {
                            axes[yt_idx].clamp(-1.0, 1.0)
                        } else {
                            0.0
                        };
                        let brot = if flags.contains(gdk::AxisFlags::ROTATION) {
                            axes.get(rot_idx)
                                .copied()
                                .map(normalize_gdk_rotation_deg)
                                .unwrap_or(0.0)
                        } else {
                            0.0
                        };
                        let (bcx, bcy) = st.view_to_canvas(bx, by, view_w, view_h);
                        if native_bridge::dispatch_pointer_event_ext(
                            POINTER_MOVE,
                            bcx,
                            bcy,
                            bp,
                            btx,
                            bty,
                            brot,
                            dev,
                            mods,
                            bts,
                        ) {
                            any_changed = true;
                        }
                    }
                }
            }

            let (cx, cy) = st.view_to_canvas(x, y, view_w, view_h);
            st.hover_canvas_pos = Some((cx, cy));
            let pressure = if st.stylus_pressure_enabled {
                match g.axis(gdk::AxisUse::Pressure) {
                    Some(raw_p) if raw_p.is_finite() => {
                        let p = raw_p.clamp(0.0, 1.0);
                        st.last_stylus_pressure = p;
                        p
                    }
                    _ => st.last_stylus_pressure,
                }
            } else {
                1.0
            };
            let tx = g.axis(gdk::AxisUse::Xtilt).unwrap_or(0.0).clamp(-1.0, 1.0);
            let ty = g.axis(gdk::AxisUse::Ytilt).unwrap_or(0.0).clamp(-1.0, 1.0);
            let barrel_rot = g
                .axis(gdk::AxisUse::Rotation)
                .map(normalize_gdk_rotation_deg)
                .unwrap_or(0.0);
            if native_bridge::dispatch_pointer_event_ext(
                POINTER_MOVE,
                cx,
                cy,
                pressure,
                tx,
                ty,
                barrel_rot,
                dev,
                mods,
                now_ts,
            ) {
                any_changed = true;
            }
            if any_changed {
                // Coalesce pixel sync & GPU upload strictly to the VSync tick callback.
                st.pending_sync = true;
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            } else {
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        stylus.connect_up(move |g, x, y| {
            let mut st = state.borrow_mut();
            if !st.stylus_active {
                return;
            }
            let btn = st.stylus_button;
            st.stylus_active = false;
            st.stylus_button = 0;
            st.active_drawing = false;
            let vw = widgets_c.width() as f64;
            let vh = widgets_c.height() as f64;
            st.hover_view_pos = hover_pos_in_paint_area(x, y, vw, vh);
            if st.hover_view_pos.is_none() {
                st.hover_canvas_pos = None;
            }
            if st.view_panning || st.view_rotating {
                st.view_panning = false;
                st.view_rotating = false;
                st.rotate_last_angle = None;
                st.sync_widget_cursor(&widgets_c.root);
                let _ = native_bridge::dispatch_gesture_at(
                    GESTURE_PINCH_PAN_ROTATE,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                );
                st.sync_metadata_from_bridge(false);
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }
            let (cx, cy) = st.view_to_canvas(x, y, vw, vh);
            let is_eraser = g
                .device_tool()
                .is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
            let dev = if is_eraser {
                DEVICE_STYLUS_ERASER
            } else {
                DEVICE_STYLUS
            };
            let mut mods = st.current_modifiers();
            if btn == 3 {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let ts = st.event_ms(g.current_event_time());
            let up_p = if st.stylus_pressure_enabled {
                g.axis(gdk::AxisUse::Pressure).unwrap_or(0.0).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let up_rot = g
                .axis(gdk::AxisUse::Rotation)
                .map(normalize_gdk_rotation_deg)
                .unwrap_or(0.0);
            st.last_stylus_pressure = 0.0;
            if native_bridge::dispatch_pointer_event_ext(
                POINTER_UP,
                cx,
                cy,
                up_p,
                0.0,
                0.0,
                up_rot,
                dev,
                mods,
                ts,
            ) {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                widgets_c.apply_dirty(&mut st);
            }
            st.sync_widget_cursor(&widgets_c.root);
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        stylus.connect_cancel(move |g, _seq| {
            let mut st = state.borrow_mut();
            if !st.stylus_active {
                return;
            }
            st.stylus_active = false;
            st.stylus_button = 0;
            st.active_drawing = false;
            st.last_stylus_pressure = 0.0;
            st.hover_view_pos = None;
            let (cx, cy) = st.hover_canvas_pos.take().unwrap_or((0.0, 0.0));
            if st.view_panning || st.view_rotating {
                st.view_panning = false;
                st.view_rotating = false;
                st.rotate_last_angle = None;
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }
            let is_eraser = g
                .device_tool()
                .is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
            let dev = if is_eraser {
                DEVICE_STYLUS_ERASER
            } else {
                DEVICE_STYLUS
            };
            let ts = st.now_ms();
            if native_bridge::dispatch_pointer_event(
                POINTER_CANCEL,
                cx,
                cy,
                0.0,
                0.0,
                0.0,
                dev,
                st.current_modifiers(),
                ts,
            ) {
                st.sync_metadata_from_bridge(false);
                widgets_c.apply_dirty(&mut st);
            }
            st.sync_widget_cursor(&widgets_c.root);
        });
    }
    root.add_controller(stylus);

    // 2. Multi-click text selection controller (Capture phase: 2=word, 3=line/column, 4+=select all)
    let text_click = gtk::GestureClick::new();
    text_click.set_button(1);
    text_click.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        text_click.connect_pressed(move |g, n_press, x, y| {
            let mut st = state.borrow_mut();
            if n_press <= 1 {
                st.text_multiclick_active = false;
                return;
            }
            if !native_bridge::text_is_editing()
                || st.stylus_active
                || controller_event_is_stylus(g)
                || x < RULER_SIZE
                || y < RULER_SIZE
                || st.active_tool_is("hand")
                || st.active_tool_is("rotate")
            {
                st.text_multiclick_active = false;
                return;
            }
            let is_touch = g.current_event_device().is_some_and(|d| {
                d.source() == gdk::InputSource::Touchscreen
            });
            if is_touch && !st.touch_drawing_enabled {
                st.text_multiclick_active = false;
                return;
            }
            widgets_c.grab_focus();
            let (cx, cy) =
                st.view_to_canvas(x, y, widgets_c.width() as f64, widgets_c.height() as f64);
            st.hover_view_pos = Some((x, y));
            st.hover_canvas_pos = Some((cx, cy));
            let mods = st.current_modifiers();
            let count = (n_press as u32).clamp(2, 4);
            if native_bridge::dispatch_text_pointer_click(cx, cy, count, mods) {
                st.text_multiclick_active = true;
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.overlay = true;
                widgets_c.apply_dirty(&mut st);
            } else {
                st.text_multiclick_active = false;
            }
        });
    }
    {
        let state = state.clone();
        text_click.connect_released(move |_, _, _, _| {
            state.borrow_mut().text_multiclick_active = false;
        });
    }
    root.add_controller(text_click);

    // 2b. Mouse, touch and XInput2 pens without a GdkDeviceTool.
    // The signal observes only events already delivered to this GTK display.
    // Returning false leaves all event delivery and gesture handling to GTK.
    let display = root.display();
    let xi_history = (display.type_().name() == "GdkX11Display")
        .then(PressureHistory::open)
        .flatten()
        .map(|history| {
            let history = Rc::new(RefCell::new(history));
            let observer = history.clone();
            let handler = display.connect_local("xevent", false, move |args| {
                if let Ok(ptr) = args[1].get::<glib::types::Pointer>()
                    && let Ok(mut queue) = observer.try_borrow_mut()
                {
                    // SAFETY: GDK owns this XEvent until the signal returns.
                    unsafe { queue.observe(ptr) };
                }
                Some(false.to_value())
            });
            let handler = RefCell::new(Some(handler));
            root.connect_destroy(move |_| {
                if let Some(id) = handler.take() {
                    display.disconnect(id);
                }
            });
            history
        });
    let drag = gtk::GestureDrag::new();
    drag.set_button(0);
    {
        let xi_history = xi_history.clone();
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        drag.connect_drag_begin(move |g, start_x, start_y| {
            if controller_event_is_stylus(g) {
                return;
            }
            widgets_c.grab_focus();
            if start_x < RULER_SIZE || start_y < RULER_SIZE {
                return;
            }
            let mut st = state.borrow_mut();
            if st.stylus_active || st.text_multiclick_active {
                return;
            }
            st.hover_view_pos = Some((start_x, start_y));
            st.drag_start_x = start_x;
            st.drag_start_y = start_y;
            st.last_drag_x = start_x;
            st.last_drag_y = start_y;
            let btn = g.current_button();
            let mods_base = st.current_modifiers();
            let alt_held = btn == 3 || (mods_base & MOD_ALT) != 0;

            if btn == 2
                || (!alt_held
                    && ((st.space_pressed && !native_bridge::text_is_editing())
                        || st.active_tool_is("hand")))
            {
                st.drag_gesture_active = true;
                st.view_panning = true;
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }
            if !alt_held && st.active_tool_is("rotate") {
                st.drag_gesture_active = true;
                st.view_rotating = true;
                let (cx, cy) = CanvasState::viewport_paint_center(
                    widgets_c.width() as f64,
                    widgets_c.height() as f64,
                );
                st.rotate_last_angle = Some((start_y - cy).atan2(start_x - cx));
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }

            let source = g.current_event_device().map(|d| d.source());
            let touch = source == Some(gdk::InputSource::Touchscreen)
                || g.current_event().is_some_and(|ev| ev.event_type() == gdk::EventType::TouchBegin);
            if touch && !st.touch_drawing_enabled {
                return;
            }
            // Unlike GDK's zero-filled axis slot, an XI2 pressure valuator
            // present on button press identifies a pen even at zero pressure.
            // Avoid stamping a mouse dot before a light stroke gains pressure.
            let xi_pen = xi_history.as_ref().is_some_and(|history| {
                let scale = widgets_c.scale_factor() as f64;
                g.current_event().and_then(|event| {
                    let (sx, sy) = event.position()?;
                    history.borrow_mut().take(event.time(), sx * scale, sy * scale, true)
                }).is_some()
            });
            st.drag_input.begin(touch, xi_pen || source == Some(gdk::InputSource::Pen));
            let (dev, pressure, tx, ty) = st.drag_sample(g, false);
            let mut mods = mods_base;
            if btn == 3 {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let (cx, cy) = st.view_to_canvas(
                start_x,
                start_y,
                widgets_c.width() as f64,
                widgets_c.height() as f64,
            );
            st.hover_canvas_pos = Some((cx, cy));
            let ts = st.now_ms();
            st.event_clock.begin(g.current_event_time(), ts);
            st.drag_gesture_active = true;
            st.active_drawing = true;
            if native_bridge::dispatch_pointer_event(
                POINTER_DOWN,
                cx,
                cy,
                pressure,
                tx,
                ty,
                dev,
                mods,
                ts,
            ) {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        drag.connect_drag_update(move |g, off_x, off_y| {
            let mut st = state.borrow_mut();
            if st.stylus_active || st.text_multiclick_active || !st.drag_gesture_active {
                return;
            }
            let x = st.drag_start_x + off_x;
            let y = st.drag_start_y + off_y;
            st.hover_view_pos = Some((x, y));
            if st.view_panning {
                let dx = x - st.last_drag_x;
                let dy = y - st.last_drag_y;
                st.last_drag_x = x;
                st.last_drag_y = y;
                if native_bridge::dispatch_gesture_at(
                    GESTURE_PINCH_PAN_ROTATE,
                    1.0,
                    0.0,
                    dx,
                    dy,
                    0.0,
                    0.0,
                ) {
                    st.pending_sync = true;
                    st.pending_dirty.canvas = true;
                    st.pending_dirty.rulers = true;
                    if st.has_vector_overlay() {
                        st.pending_dirty.overlay = true;
                    }
                }
                return;
            }
            if st.view_rotating {
                let (cx, cy) = CanvasState::viewport_paint_center(
                    widgets_c.width() as f64,
                    widgets_c.height() as f64,
                );
                if (x - cx).hypot(y - cy) >= 4.0 {
                    let angle = (y - cy).atan2(x - cx);
                    if let Some(prev) = st.rotate_last_angle {
                        let d_angle = wrap_angle_rad(angle - prev);
                        if d_angle.abs() > 1e-6
                            && native_bridge::dispatch_gesture_at(
                                GESTURE_PINCH_PAN_ROTATE,
                                1.0,
                                d_angle,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                            )
                        {
                            st.pending_sync = true;
                            st.pending_dirty.canvas = true;
                            st.pending_dirty.rulers = true;
                            if st.has_vector_overlay() {
                                st.pending_dirty.overlay = true;
                            }
                        }
                    }
                    st.rotate_last_angle = Some(angle);
                }
                return;
            }
            let mut mods = st.current_modifiers();
            if g.current_button() == 3 {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let (vw, vh) = (widgets_c.width() as f64, widgets_c.height() as f64);
            let mut changed = false;
            // GTK coalesces pointer motion while waiting for a new frame.
            // Replay its position history on both Wayland and X11, even
            // when no tablet axes are available for this pointer.
            if let Some(event) = g.current_event()
                && event.event_type() == gdk::EventType::MotionNotify
                && let Some((sx, sy)) = event.position()
            {
                use glib::translate::IntoGlib;
                let scale = widgets_c.scale_factor() as f64;
                let mut queue = xi_history.as_ref().map(|history| history.borrow_mut());
                let now = st.now_ms();
                for coord in event.history() {
                    let flags = coord.flags();
                    if !flags.contains(gdk::AxisFlags::X | gdk::AxisFlags::Y) {
                        continue;
                    }
                    let axes = coord.axes();
                    let bx = axes[gdk::AxisUse::X.into_glib() as usize];
                    let by = axes[gdk::AxisUse::Y.into_glib() as usize];
                    if !bx.is_finite() || !by.is_finite() {
                        continue;
                    }
                    let Some(ts) = st.event_clock.sample(coord.time(), now) else { continue };
                    let axis = queue.as_mut()
                        .and_then(|q| q.take(coord.time(), bx * scale, by * scale, false))
                        .or_else(|| flags.contains(gdk::AxisFlags::PRESSURE)
                            .then(|| axes[gdk::AxisUse::Pressure.into_glib() as usize]));
                    let (dev, pressure) = st.drag_input.sample(axis, false);
                    // History is in surface coordinates, drag offsets in widget coordinates.
                    let (cx, cy) = st.view_to_canvas(x + bx - sx, y + by - sy, vw, vh);
                    changed |= native_bridge::dispatch_pointer_event(
                        POINTER_MOVE, cx, cy, pressure, 0.0, 0.0, dev, mods, ts,
                    );
                }
                if let Some(queue) = queue.as_mut() {
                    queue.take(event.time(), sx * scale, sy * scale, false);
                }
            }
            let (dev, pressure, tx, ty) = st.drag_sample(g, false);
            let (cx, cy) = st.view_to_canvas(x, y, vw, vh);
            st.hover_canvas_pos = Some((cx, cy));
            let ts = st.event_ms(g.current_event_time());
            changed |= native_bridge::dispatch_pointer_event(
                POINTER_MOVE,
                cx,
                cy,
                pressure,
                tx,
                ty,
                dev,
                mods,
                ts,
            );
            if changed {
                // Coalesce pixel sync & GPU upload strictly to the VSync tick callback.
                st.pending_sync = true;
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            } else {
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        drag.connect_drag_end(move |g, off_x, off_y| {
            let mut st = state.borrow_mut();
            if st.stylus_active {
                return;
            }
            let x = st.drag_start_x + off_x;
            let y = st.drag_start_y + off_y;
            let vw = widgets_c.width() as f64;
            let vh = widgets_c.height() as f64;
            if st.text_multiclick_active {
                st.text_multiclick_active = false;
                st.drag_gesture_active = false;
                st.active_drawing = false;
                st.hover_view_pos = hover_pos_in_paint_area(x, y, vw, vh);
                if st.hover_view_pos.is_none() {
                    st.hover_canvas_pos = None;
                }
                st.sync_widget_cursor(&widgets_c.root);
                return;
            }
            if !st.drag_gesture_active {
                return;
            }
            st.drag_gesture_active = false;
            st.active_drawing = false;
            st.hover_view_pos = hover_pos_in_paint_area(x, y, vw, vh);
            if st.hover_view_pos.is_none() {
                st.hover_canvas_pos = None;
            }
            if st.view_panning || st.view_rotating {
                st.view_panning = false;
                st.view_rotating = false;
                st.rotate_last_angle = None;
                st.sync_widget_cursor(&widgets_c.root);
                let _ = native_bridge::dispatch_gesture_at(
                    GESTURE_PINCH_PAN_ROTATE,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                );
                st.sync_metadata_from_bridge(false);
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }
            let (dev, pressure, tx, ty) = st.drag_sample(g, true);
            let mods = st.current_modifiers();
            let (cx, cy) = st.view_to_canvas(x, y, vw, vh);
            let ts = st.event_ms(g.current_event_time());
            if native_bridge::dispatch_pointer_event(
                POINTER_UP,
                cx,
                cy,
                pressure,
                tx,
                ty,
                dev,
                mods,
                ts,
            ) {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                widgets_c.apply_dirty(&mut st);
            }
            st.sync_widget_cursor(&widgets_c.root);
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        drag.connect_cancel(move |g, _seq| {
            let mut st = state.borrow_mut();
            if st.stylus_active || !st.drag_gesture_active {
                return;
            }
            st.text_multiclick_active = false;
            st.drag_gesture_active = false;
            st.active_drawing = false;
            st.hover_view_pos = None;
            let (cx, cy) = st.hover_canvas_pos.take().unwrap_or((0.0, 0.0));
            if st.view_panning || st.view_rotating {
                st.view_panning = false;
                st.view_rotating = false;
                st.rotate_last_angle = None;
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }
            let (dev, _pressure, tx, ty) = st.drag_sample(g, true);
            let mods = st.current_modifiers();
            let ts = st.now_ms();
            if native_bridge::dispatch_pointer_event(
                POINTER_CANCEL,
                cx,
                cy,
                0.0,
                tx,
                ty,
                dev,
                mods,
                ts,
            ) {
                st.sync_metadata_from_bridge(false);
                widgets_c.apply_dirty(&mut st);
            }
            st.sync_widget_cursor(&widgets_c.root);
        });
    }
    root.add_controller(drag);

    // 3. Hover motion controller (GPU cursor & 18px cached ruler hairlines — zero full-viewport Cairo redraw)
    let motion = gtk::EventControllerMotion::new();
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        motion.connect_motion(move |_, x, y| {
            let mut st = state.borrow_mut();
            let vw = widgets_c.width() as f64;
            let vh = widgets_c.height() as f64;
            st.hover_view_pos = hover_pos_in_paint_area(x, y, vw, vh);
            let (cx, cy) = st.view_to_canvas(x, y, vw, vh);
            st.hover_canvas_pos = if st.hover_view_pos.is_some() {
                Some((cx, cy))
            } else {
                None
            };
            let mods = st.current_modifiers();
            let ts = st.now_ms();
            let _ = native_bridge::dispatch_pointer_event(
                POINTER_HOVER,
                cx,
                cy,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                mods,
                ts,
            );
            let prev_has_ov = st.has_vector_overlay();
            if st.sync_overlay_if_dirty(false) && (prev_has_ov || st.has_vector_overlay()) {
                st.pending_dirty.overlay = true;
            }
            st.sync_widget_cursor(&widgets_c.root);
            st.pending_dirty.canvas = true;
            st.pending_dirty.rulers = true;
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        motion.connect_leave(move |_| {
            let mut st = state.borrow_mut();
            st.hover_view_pos = None;
            st.hover_canvas_pos = None;
            if !st.active_drawing
                && !st.stylus_active
                && !st.drag_gesture_active
                && !st.view_panning
                && !st.view_rotating
            {
                let ts = st.now_ms();
                let _ = native_bridge::dispatch_pointer_event(
                    POINTER_CANCEL,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    DEVICE_MOUSE,
                    0,
                    ts,
                );
            }
            let prev_has_ov = st.has_vector_overlay();
            if st.sync_overlay_if_dirty(false) && (prev_has_ov || st.has_vector_overlay()) {
                st.pending_dirty.overlay = true;
            }
            st.sync_widget_cursor(&widgets_c.root);
            st.pending_dirty.canvas = true;
            st.pending_dirty.rulers = true;
            widgets_c.apply_dirty(&mut st);
        });
    }
    root.add_controller(motion);

    // 4. Focal scroll wheel zoom controller (anchored at pointer relative to viewport center)
    let scroll_settle: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let scroll_settle = Rc::clone(&scroll_settle);
        scroll.connect_scroll(move |_, _dx, dy| {
            if dy.abs() < 1e-4 {
                return glib::Propagation::Proceed;
            }
            let factor = 1.12f64.powf(-dy.clamp(-3.0, 3.0));
            let (center_x, center_y) = CanvasState::viewport_paint_center(
                widgets_c.width() as f64,
                widgets_c.height() as f64,
            );
            let (focal_dx, focal_dy) = {
                let st = state.borrow();
                match st.hover_view_pos {
                    Some((hx, hy)) => (hx - center_x, hy - center_y),
                    None => (0.0, 0.0),
                }
            };
            if native_bridge::dispatch_gesture_at(
                GESTURE_PINCH_PAN_ROTATE,
                factor,
                0.0,
                0.0,
                0.0,
                focal_dx,
                focal_dy,
            ) {
                let mut st = state.borrow_mut();
                st.sync_viewport_if_dirty(true);
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                if st.has_vector_overlay() {
                    st.pending_dirty.overlay = true;
                }
                if let Some(prev) = scroll_settle.borrow_mut().take() {
                    prev.remove();
                }
                let settle_slot = Rc::clone(&scroll_settle);
                *scroll_settle.borrow_mut() = Some(glib::timeout_add_local_once(
                    Duration::from_millis(120),
                    move || {
                        let _ = settle_slot.borrow_mut().take();
                        let _ = native_bridge::dispatch_gesture_at(
                            GESTURE_PINCH_PAN_ROTATE,
                            1.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                        );
                    },
                ));
            }
            glib::Propagation::Stop
        });
    }
    root.add_controller(scroll);

    // 4b. Touchpad / touchscreen pinch-to-zoom controller anchored at gesture centroid
    let pinch_zoom = gtk::GestureZoom::new();
    {
        let state = state.clone();
        pinch_zoom.connect_begin(move |_, _| {
            state.borrow_mut().last_pinch_scale = 1.0;
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        pinch_zoom.connect_scale_changed(move |g, scale| {
            if !scale.is_finite() || scale <= 0.0 {
                return;
            }
            let (center_x, center_y) = CanvasState::viewport_paint_center(
                widgets_c.width() as f64,
                widgets_c.height() as f64,
            );
            let (step, focal_dx, focal_dy) = {
                let mut st = state.borrow_mut();
                let step = scale / st.last_pinch_scale.max(1e-4);
                st.last_pinch_scale = scale;
                let focal = g.bounding_box_center().or(st.hover_view_pos);
                let (fx, fy) = match focal {
                    Some((hx, hy)) => (hx - center_x, hy - center_y),
                    None => (0.0, 0.0),
                };
                (step, fx, fy)
            };
            if (step - 1.0).abs() > 1e-5
                && native_bridge::dispatch_gesture_at(
                    GESTURE_PINCH_PAN_ROTATE,
                    step,
                    0.0,
                    0.0,
                    0.0,
                    focal_dx,
                    focal_dy,
                )
            {
                let mut st = state.borrow_mut();
                st.pending_sync = true;
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                if st.has_vector_overlay() {
                    st.pending_dirty.overlay = true;
                }
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        pinch_zoom.connect_end(move |_, _| {
            state.borrow_mut().last_pinch_scale = 1.0;
            if native_bridge::dispatch_gesture_at(
                GESTURE_PINCH_PAN_ROTATE,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            ) {
                let mut st = state.borrow_mut();
                st.sync_metadata_from_bridge(false);
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    root.add_controller(pinch_zoom);

    // 4c. Touchpad / touchscreen two-finger rotate controller anchored at gesture centroid
    let pinch_rot = gtk::GestureRotate::new();
    {
        let state = state.clone();
        pinch_rot.connect_begin(move |_, _| {
            state.borrow_mut().last_pinch_angle = 0.0;
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        pinch_rot.connect_angle_changed(move |g, _angle, angle_delta| {
            if !angle_delta.is_finite() {
                return;
            }
            let (center_x, center_y) = CanvasState::viewport_paint_center(
                widgets_c.width() as f64,
                widgets_c.height() as f64,
            );
            let (d_angle, focal_dx, focal_dy) = {
                let mut st = state.borrow_mut();
                let d_angle = wrap_angle_rad(angle_delta - st.last_pinch_angle);
                st.last_pinch_angle = angle_delta;
                let focal = g.bounding_box_center().or(st.hover_view_pos);
                let (fx, fy) = match focal {
                    Some((hx, hy)) => (hx - center_x, hy - center_y),
                    None => (0.0, 0.0),
                };
                (d_angle, fx, fy)
            };
            if d_angle.abs() > 1e-5
                && native_bridge::dispatch_gesture_at(
                    GESTURE_PINCH_PAN_ROTATE,
                    1.0,
                    d_angle,
                    0.0,
                    0.0,
                    focal_dx,
                    focal_dy,
                )
            {
                let mut st = state.borrow_mut();
                st.pending_sync = true;
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                if st.has_vector_overlay() {
                    st.pending_dirty.overlay = true;
                }
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        pinch_rot.connect_end(move |_, _| {
            state.borrow_mut().last_pinch_angle = 0.0;
            if native_bridge::dispatch_gesture_at(
                GESTURE_PINCH_PAN_ROTATE,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            ) {
                let mut st = state.borrow_mut();
                st.sync_metadata_from_bridge(false);
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    root.add_controller(pinch_rot);

    // 5. Keyboard modifiers, direct canvas text editing (IME + navigation + clipboard + styles),
    //    and non-text canvas Space pan (Ctrl+Z/Shift+Z/0 are owned by the global MenuBar).
    let key_ctrl = gtk::EventControllerKey::new();
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        key_ctrl.connect_key_pressed(move |ctrl, key, _, mod_state| {
            let mut m = 0u32;
            if mod_state.contains(gdk::ModifierType::SHIFT_MASK) { m |= MOD_SHIFT; }
            if mod_state.contains(gdk::ModifierType::ALT_MASK) { m |= MOD_ALT; }
            if mod_state.contains(gdk::ModifierType::CONTROL_MASK) { m |= MOD_CTRL; }
            if mod_state.contains(gdk::ModifierType::SUPER_MASK) { m |= MOD_META; }
            {
                state.borrow_mut().modifiers = m;
            }

            if native_bridge::text_is_editing() {
                let shift = (m & MOD_SHIFT) != 0;
                let alt = (m & MOD_ALT) != 0;
                let ctrl_down = (m & MOD_CTRL) != 0;
                let super_down = (m & MOD_META) != 0;
                let has_preedit = {
                    let mut st = state.borrow_mut();
                    st.space_pressed = false;
                    if !st.im_focused {
                        im_c.focus_in();
                        st.im_focused = true;
                    }
                    st.has_active_text_preedit()
                };

                let finish_text_mut = |changed: bool| {
                    let mut st = state.borrow_mut();
                    if changed {
                        st.sync_metadata_from_bridge(false);
                        if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                            st.pending_dirty.overlay = true;
                        }
                        st.sync_widget_cursor(&widgets_c.root);
                        st.pending_dirty.overlay = true;
                        widgets_c.apply_dirty(&mut st);
                    } else {
                        st.reset_caret_blink();
                        st.pending_dirty.overlay = true;
                        widgets_c.apply_dirty(&mut st);
                    }
                };

                // When NOT in active IME preedit composition, handle control/style/clipboard
                // shortcuts before IM so system IM backends never swallow Ctrl shortcuts.
                if !has_preedit {
                    // Keypad Enter commits the active text session (Photoshop convention)
                    if key == gdk::Key::KP_Enter && !shift && !alt {
                        finish_text_mut(native_bridge::dispatch_text_key_action(
                            TEXT_ACTION_COMMIT,
                            m,
                        ));
                        return glib::Propagation::Stop;
                    }

                    // Ctrl+Alt+Arrow: letter spacing & line height adjustments
                    if ctrl_down && alt && !super_down {
                        let spacing_action = match key {
                            gdk::Key::Left => Some(TEXT_ACTION_DECREASE_LETTER_SPACING),
                            gdk::Key::Right => Some(TEXT_ACTION_INCREASE_LETTER_SPACING),
                            gdk::Key::Up => Some(TEXT_ACTION_DECREASE_LINE_HEIGHT),
                            gdk::Key::Down => Some(TEXT_ACTION_INCREASE_LINE_HEIGHT),
                            _ => None,
                        };
                        if let Some(act) = spacing_action {
                            finish_text_mut(native_bridge::dispatch_text_key_action(act, m));
                            return glib::Propagation::Stop;
                        }
                    }

                    if ctrl_down && !alt && !super_down {
                        if key == gdk::Key::Return || key == gdk::Key::KP_Enter {
                            finish_text_mut(native_bridge::dispatch_text_key_action(
                                TEXT_ACTION_COMMIT,
                                m,
                            ));
                            return glib::Propagation::Stop;
                        }
                        if shift {
                            let shift_action = match key {
                                gdk::Key::z | gdk::Key::Z => Some(TEXT_ACTION_REDO),
                                gdk::Key::less | gdk::Key::comma => {
                                    Some(TEXT_ACTION_DECREASE_FONT_SIZE)
                                }
                                gdk::Key::greater | gdk::Key::period => {
                                    Some(TEXT_ACTION_INCREASE_FONT_SIZE)
                                }
                                _ => None,
                            };
                            if let Some(act) = shift_action {
                                finish_text_mut(native_bridge::dispatch_text_key_action(act, m));
                                return glib::Propagation::Stop;
                            }
                        } else {
                            match key {
                                gdk::Key::a | gdk::Key::A => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_SELECT_ALL,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::z | gdk::Key::Z => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_UNDO,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::y | gdk::Key::Y => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_REDO,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::b | gdk::Key::B => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_TOGGLE_BOLD,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::i | gdk::Key::I => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_TOGGLE_ITALIC,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::u | gdk::Key::U => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_TOGGLE_UNDERLINE,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::c | gdk::Key::C => {
                                    if let Some(selected) =
                                        native_bridge::dispatch_text_copy_selection(false)
                                    {
                                        if !selected.is_empty() {
                                            widgets_c.root.display().clipboard().set_text(&selected);
                                        }
                                    }
                                    finish_text_mut(false);
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::x | gdk::Key::X => {
                                    let cut_text =
                                        native_bridge::dispatch_text_copy_selection(true);
                                    if let Some(ref selected) = cut_text {
                                        if !selected.is_empty() {
                                            widgets_c.root.display().clipboard().set_text(selected);
                                        }
                                    }
                                    finish_text_mut(cut_text.is_some());
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::v | gdk::Key::V => {
                                    let state_paste = state.clone();
                                    let widgets_paste = widgets_c.clone();
                                    let im_paste = im_c.clone();
                                    widgets_c.root.display().clipboard().read_text_async(
                                        gio::Cancellable::NONE,
                                        move |res| {
                                            if let Ok(Some(gstr)) = res {
                                                let normalized = gstr
                                                    .as_str()
                                                    .replace("\r\n", "\n")
                                                    .replace('\r', "\n");
                                                if !normalized.is_empty()
                                                    && native_bridge::dispatch_text_insert(
                                                        &normalized,
                                                    )
                                                {
                                                    let mut st = state_paste.borrow_mut();
                                                    st.sync_metadata_from_bridge(false);
                                                    if st.sync_text_editing_state(
                                                        &widgets_paste.root,
                                                        &im_paste,
                                                    ) {
                                                        st.pending_dirty.overlay = true;
                                                    }
                                                    st.sync_widget_cursor(&widgets_paste.root);
                                                    st.pending_dirty.overlay = true;
                                                    widgets_paste.apply_dirty(&mut st);
                                                }
                                            }
                                        },
                                    );
                                    return glib::Propagation::Stop;
                                }
                                _ => {}
                            }
                        }
                    }
                }

                // Feed key event to GTK4 IMMulticontext (handles CJK preedit, dead keys, Space,
                // printable characters, and candidate navigation during active composition).
                if let Some(ev) = ctrl.current_event() {
                    if im_c.filter_keypress(&ev) {
                        let mut st = state.borrow_mut();
                        st.update_im_cursor_location(
                            &im_c,
                            widgets_c.width() as f64,
                            widgets_c.height() as f64,
                        );
                        return glib::Propagation::Stop;
                    }
                }

                // Unconsumed navigation / editing actions
                let nav_action = match key {
                    gdk::Key::Left => Some(TEXT_ACTION_LEFT),
                    gdk::Key::Right => Some(TEXT_ACTION_RIGHT),
                    gdk::Key::Up => Some(TEXT_ACTION_UP),
                    gdk::Key::Down => Some(TEXT_ACTION_DOWN),
                    gdk::Key::Home => Some(if ctrl_down {
                        TEXT_ACTION_DOC_START
                    } else {
                        TEXT_ACTION_HOME
                    }),
                    gdk::Key::End => Some(if ctrl_down {
                        TEXT_ACTION_DOC_END
                    } else {
                        TEXT_ACTION_END
                    }),
                    gdk::Key::BackSpace => Some(TEXT_ACTION_BACKSPACE),
                    gdk::Key::Delete | gdk::Key::KP_Delete => Some(TEXT_ACTION_DELETE),
                    gdk::Key::Return => Some(if ctrl_down || super_down {
                        TEXT_ACTION_COMMIT
                    } else {
                        TEXT_ACTION_NEWLINE
                    }),
                    gdk::Key::KP_Enter => Some(TEXT_ACTION_COMMIT),
                    gdk::Key::Tab | gdk::Key::ISO_Left_Tab => Some(TEXT_ACTION_TAB),
                    gdk::Key::Escape => Some(TEXT_ACTION_CANCEL),
                    _ => None,
                };
                if let Some(act) = nav_action {
                    finish_text_mut(native_bridge::dispatch_text_key_action(act, m));
                    return glib::Propagation::Stop;
                }

                // Fallback printable character insertion if an IM backend did not consume it
                if !ctrl_down && !alt && !super_down {
                    if let Some(ch) = key.to_unicode() {
                        if !ch.is_control() {
                            let mut buf = [0u8; 4];
                            let s = ch.encode_utf8(&mut buf);
                            finish_text_mut(native_bridge::dispatch_text_insert(s));
                            return glib::Propagation::Stop;
                        }
                    }
                }

                // Prevent single-key tool shortcuts from firing while editing text
                if !ctrl_down && !alt && !super_down {
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }

            let mut st = state.borrow_mut();
            if key == gdk::Key::space {
                if !st.space_pressed {
                    st.space_pressed = true;
                    st.sync_widget_cursor(&widgets_c.root);
                    st.pending_dirty.canvas = true;
                    widgets_c.apply_dirty(&mut st);
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        key_ctrl.connect_key_released(move |ctrl, key, _, mod_state| {
            let mut m = 0u32;
            if mod_state.contains(gdk::ModifierType::SHIFT_MASK) { m |= MOD_SHIFT; }
            if mod_state.contains(gdk::ModifierType::ALT_MASK) { m |= MOD_ALT; }
            if mod_state.contains(gdk::ModifierType::CONTROL_MASK) { m |= MOD_CTRL; }
            if mod_state.contains(gdk::ModifierType::SUPER_MASK) { m |= MOD_META; }
            {
                state.borrow_mut().modifiers = m;
            }
            if native_bridge::text_is_editing() {
                if let Some(ev) = ctrl.current_event() {
                    let _ = im_c.filter_keypress(&ev);
                }
            }
            if key == gdk::Key::space {
                let mut st = state.borrow_mut();
                if st.space_pressed || st.view_panning {
                    st.space_pressed = false;
                    st.view_panning = false;
                    st.sync_widget_cursor(&widgets_c.root);
                    st.pending_dirty.canvas = true;
                    widgets_c.apply_dirty(&mut st);
                }
            }
        });
    }
    root.add_controller(key_ctrl);

    // 5b. Window-level capture-phase Spacebar interception so focused toolbar/panel buttons
    // never fire Click when holding Space to temporarily activate Hand panning.
    // Releases Space immediately whenever direct canvas text editing is active.
    // Also tracks toplevel SUSPENDED / MINIMIZED transitions so throttled Wayland fallback
    // frame callbacks (e.g. 1 Hz / ~997 ms in niri) never pollute the FPS window.
    {
        let root_key_ctrl: Rc<RefCell<Option<(gtk::Widget, gtk::EventControllerKey)>>> =
            Rc::new(RefCell::new(None));
        let toplevel_state_sig: Rc<RefCell<Option<(gdk::Toplevel, glib::SignalHandlerId)>>> =
            Rc::new(RefCell::new(None));
        let state_map = state.clone();
        let widgets_map = widgets.clone();
        let ctrl_slot_map = root_key_ctrl.clone();
        let toplevel_slot_map = toplevel_state_sig.clone();
        root.connect_map(move |w| {
            native_bridge::reset_frame_clock();
            {
                let st = state_map.borrow();
                report_gtk_render_backend(
                    w,
                    st.gl_backend_label.as_deref(),
                    st.gl_fallback_reason.as_deref(),
                );
            }
            if let Some((old_top, old_id)) = toplevel_slot_map.borrow_mut().take() {
                old_top.disconnect(old_id);
            }
            if let Some(surface) = w.native().and_then(|n| n.surface()) {
                if let Ok(toplevel) = surface.downcast::<gdk::Toplevel>() {
                    let was_suspended = std::cell::Cell::new(
                        toplevel
                            .state()
                            .intersects(gdk::ToplevelState::SUSPENDED | gdk::ToplevelState::MINIMIZED),
                    );
                    let handler_id = toplevel.connect_state_notify(move |top| {
                        let suspended = top.state().intersects(
                            gdk::ToplevelState::SUSPENDED | gdk::ToplevelState::MINIMIZED,
                        );
                        if suspended != was_suspended.replace(suspended) {
                            native_bridge::reset_frame_clock();
                        }
                    });
                    *toplevel_slot_map.borrow_mut() = Some((toplevel, handler_id));
                }
            }
            let Some(win_root) = w.root() else {
                return;
            };
            let root_widget: gtk::Widget = win_root.upcast();
            if let Some((old_w, old_c)) = ctrl_slot_map.borrow_mut().take() {
                old_w.remove_controller(&old_c);
            }
            let cap = gtk::EventControllerKey::new();
            cap.set_propagation_phase(gtk::PropagationPhase::Capture);
            let focus_uses_space = |w: &gtk::Widget| -> bool {
                let Some(root) = w.root() else {
                    return false;
                };
                let Some(focused) = root.focus() else {
                    return false;
                };
                focused.is::<gtk::Editable>()
                    || focused.is::<gtk::TextView>()
                    || focused.is::<gtk::Text>()
                    || focused.has_css_class("misa-streamline")
            };
            {
                let st = state_map.clone();
                let widgets_cap = widgets_map.clone();
                let root_w_ref = root_widget.clone();
                cap.connect_key_pressed(move |_, key, _, mod_state| {
                    if key != gdk::Key::space {
                        return glib::Propagation::Proceed;
                    }
                    if native_bridge::text_is_editing() {
                        return glib::Propagation::Proceed;
                    }
                    if mod_state.contains(gdk::ModifierType::CONTROL_MASK)
                        || mod_state.contains(gdk::ModifierType::ALT_MASK)
                        || mod_state.contains(gdk::ModifierType::SUPER_MASK)
                    {
                        return glib::Propagation::Proceed;
                    }
                    if focus_uses_space(&root_w_ref) {
                        return glib::Propagation::Proceed;
                    }
                    let mut s = st.borrow_mut();
                    if !s.space_pressed {
                        s.space_pressed = true;
                        s.sync_widget_cursor(&widgets_cap.root);
                        s.pending_dirty.canvas = true;
                        widgets_cap.apply_dirty(&mut s);
                    }
                    glib::Propagation::Stop
                });
            }
            {
                let st = state_map.clone();
                let widgets_cap = widgets_map.clone();
                cap.connect_key_released(move |_, key, _, _| {
                    if key != gdk::Key::space {
                        return;
                    }
                    let was_panning = {
                        let mut s = st.borrow_mut();
                        if native_bridge::text_is_editing() && !s.space_pressed && !s.view_panning {
                            return;
                        }
                        let wp = s.view_panning;
                        s.space_pressed = false;
                        s.view_panning = false;
                        s.sync_widget_cursor(&widgets_cap.root);
                        s.pending_dirty.canvas = true;
                        widgets_cap.apply_dirty(&mut s);
                        wp
                    };
                    if was_panning {
                        let _ = native_bridge::dispatch_gesture_at(
                            GESTURE_PINCH_PAN_ROTATE,
                            1.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                        );
                    }
                });
            }
            root_widget.add_controller(cap.clone());
            *ctrl_slot_map.borrow_mut() = Some((root_widget, cap));
        });

        let state_unmap = state.clone();
        let im_unmap = im.clone();
        let scroll_settle_unmap = Rc::clone(&scroll_settle);
        root.connect_unmap(move |w| {
            native_bridge::reset_frame_clock();
            if let Some((old_top, old_id)) = toplevel_state_sig.borrow_mut().take() {
                old_top.disconnect(old_id);
            }
            if let Some(prev) = scroll_settle_unmap.borrow_mut().take() {
                prev.remove();
            }
            {
                let mut s = state_unmap.borrow_mut();
                s.space_pressed = false;
                s.view_panning = false;
                s.view_rotating = false;
                s.rotate_last_angle = None;
                s.active_drawing = false;
                s.stylus_active = false;
                s.drag_gesture_active = false;
                s.hover_view_pos = None;
                s.hover_canvas_pos = None;
                s.text_multiclick_active = false;
                s.im_focused = false;
                s.im_has_preedit = false;
                s.last_im_cursor_rect = None;
                s.sync_widget_cursor(w);
            }
            im_unmap.reset();
            im_unmap.focus_out();
            if let Some((old_w, old_c)) = root_key_ctrl.borrow_mut().take() {
                old_w.remove_controller(&old_c);
            }
        });
    }

    // 6. Reactive Bern Props & Theme sync
    // Never overwrite authoritative full-precision overlay `zoom` / `rotation_deg` with
    // rounded 2-decimal `props.zoom`; instead use prop changes only to trigger bridge sync.
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        bern_gtk::reactive::effect(move || {
            let mut st = state.borrow_mut();
            let next_dark = theme.is_dark();
            if next_dark != st.is_dark {
                st.is_dark = next_dark;
                st.ruler_cache.invalidate();
                st.pending_dirty = SyncDirty::ALL;
            }
            let cw = (props.canvas_width)();
            let ch = (props.canvas_height)();
            if cw > 0 && st.canvas_width != cw as u32 {
                st.canvas_width = cw as u32;
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            }
            if ch > 0 && st.canvas_height != ch as u32 {
                st.canvas_height = ch as u32;
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            }
            let prop_zoom = (props.zoom)().max(0.05);
            let prop_rot = (props.rotation_deg)();
            let view_prop_changed = (prop_zoom - st.last_prop_zoom).abs() > 1e-6
                || (prop_rot - st.last_prop_rot).abs() > 1e-6;
            st.last_prop_zoom = prop_zoom;
            st.last_prop_rot = prop_rot;
            if st.overlay.is_none() {
                st.zoom = prop_zoom;
                st.rotation_deg = prop_rot;
            }
            let next_grid = (props.show_pixel_grid)();
            if next_grid != st.show_pixel_grid {
                st.show_pixel_grid = next_grid;
                st.pending_dirty.canvas = true;
            }
            let next_mono = (props.monochrome_preview)();
            if next_mono != st.monochrome_preview {
                st.monochrome_preview = next_mono;
                st.pending_dirty.canvas = true;
            }
            let next_mirror = (props.mirror_preview)();
            if next_mirror != st.mirror_preview {
                st.mirror_preview = next_mirror;
                st.ruler_cache.invalidate();
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            }
            st.touch_drawing_enabled = (props.touch_drawing_enabled)();
            st.stylus_pressure_enabled = (props.stylus_pressure_enabled)();
            let _ = (props.dark_brightness)();
            let next_filter = (props.canvas_filter_mode)();
            if next_filter != st.canvas_filter_mode {
                st.canvas_filter_mode = next_filter;
                st.pending_dirty.canvas = true;
            }
            let rev = (props.revision)();
            let changed = rev != st.last_prop_rev;
            st.last_prop_rev = rev;
            st.sync_metadata_from_bridge(changed || view_prop_changed);
            if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                st.pending_dirty.overlay = true;
            }
            st.sync_widget_cursor(&widgets_c.root);
            widgets_c.apply_dirty(&mut st);
        });
    }

    // Follow the mapped widget's display clock. All high-frequency pointer/gesture
    // mutations coalesce here once per VSync frame; a clean tick never queues a paint.
    // Skip and reset the frame clock while the surface is unmapped, minimized, or
    // Wayland-suspended so compositor 1 Hz fallback callbacks are never timed as slow frames.
    {
        let is_surface_suspended = |w: &gtk::Overlay| -> bool {
            if !w.is_mapped() {
                return true;
            }
            let Some(surface) = w.native().and_then(|n| n.surface()) else {
                return false;
            };
            let Ok(toplevel) = surface.downcast::<gdk::Toplevel>() else {
                return false;
            };
            toplevel
                .state()
                .intersects(gdk::ToplevelState::SUSPENDED | gdk::ToplevelState::MINIMIZED)
        };
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        let frame_clock_paused = Rc::new(std::cell::Cell::new(false));
        root.add_tick_callback(move |w, clock| {
            if is_surface_suspended(w) {
                if !frame_clock_paused.replace(true) {
                    native_bridge::reset_frame_clock();
                }
                return glib::ControlFlow::Continue;
            }
            if frame_clock_paused.replace(false) {
                native_bridge::reset_frame_clock();
            }
            native_bridge::frame_tick(clock.frame_time() as f64 / 1000.0);
            let mut st = state.borrow_mut();
            let lw = w.width();
            let lh = w.height();
            if lw >= 1 && lh >= 1 {
                st.report_viewport_size_if_needed(lw as f64, lh as f64);
            }
            if st.active_drawing && st.active_tool_is("spray") {
                let ts = st.now_ms();
                if native_bridge::dispatch_spray_tick(ts) {
                    st.pending_sync = true;
                    st.pending_dirty.canvas = true;
                }
            }
            st.pending_sync = false;
            st.sync_metadata_from_bridge(false);
            if st.sync_text_editing_state(w, &im_c) {
                st.pending_dirty.overlay = true;
            }
            st.sync_widget_cursor(w);
            widgets_c.apply_dirty(&mut st);
            glib::ControlFlow::Continue
        });
    }

    root
}

#[cfg(test)]
mod cursor_tests {
    use super::*;

    const SELF_DRAWN_CURSOR_KINDS: [&str; 5] =
        ["brush", "crosshair", "eyedropper", "bucket", "wand"];

    fn state_with_cursor_kind(kind: &str) -> CanvasState {
        let mut st = CanvasState::new();
        st.overlay = OverlayData::parse_json(&format!(r#"{{"cursor_kind":"{kind}"}}"#));
        assert!(st.overlay.is_some(), "overlay JSON should parse");
        st
    }

    #[test]
    fn self_drawn_cursor_tools_hide_pointer_inside_canvas() {
        for kind in SELF_DRAWN_CURSOR_KINDS {
            let mut st = state_with_cursor_kind(kind);
            st.hover_view_pos = Some((120.0, 140.0));
            assert_eq!(
                st.desired_cursor_name(),
                Some("none"),
                "{kind} should hide the OS pointer over the paint area"
            );
        }
    }

    #[test]
    fn self_drawn_cursor_tools_restore_default_cursor_on_ruler() {
        for kind in SELF_DRAWN_CURSOR_KINDS {
            let mut st = state_with_cursor_kind(kind);
            st.hover_view_pos = Some((120.0, 140.0));
            assert_eq!(st.desired_cursor_name(), Some("none"), "{kind} on canvas");

            st.hover_view_pos = None;
            assert_eq!(
                st.desired_cursor_name(),
                None,
                "{kind} on ruler should restore the default OS cursor"
            );
        }
    }

    #[test]
    fn self_drawn_cursor_stays_hidden_while_drawing_or_resizing() {
        let mut st = state_with_cursor_kind("brush");
        st.hover_view_pos = None;

        st.active_drawing = true;
        assert_eq!(st.desired_cursor_name(), Some("none"));

        st.active_drawing = false;
        st.overlay.as_mut().unwrap().cursor_resizing = true;
        assert_eq!(st.desired_cursor_name(), Some("none"));

        st.overlay.as_mut().unwrap().cursor_resizing = false;
        assert_eq!(st.desired_cursor_name(), None);
    }

    #[test]
    fn system_cursor_tools_keep_their_semantic_cursors() {
        for (kind, expected) in [
            ("hand", Some("grab")),
            ("rotate", Some("grab")),
            ("text", Some("text")),
        ] {
            let mut st = state_with_cursor_kind(kind);
            st.hover_view_pos = Some((120.0, 140.0));
            assert_eq!(st.desired_cursor_name(), expected, "cursor kind {kind}");
        }

        let mut st = state_with_cursor_kind("brush");
        st.space_pressed = true;
        assert_eq!(st.desired_cursor_name(), Some("grab"));

        st.space_pressed = false;
        st.view_panning = true;
        assert_eq!(st.desired_cursor_name(), Some("grabbing"));
    }

    #[test]
    fn hover_pos_in_paint_area_excludes_rulers_and_out_of_bounds() {
        let (w, h) = (800.0, 600.0);

        // Paint area interior and inclusive top-left boundary
        assert_eq!(
            hover_pos_in_paint_area(RULER_SIZE, RULER_SIZE, w, h),
            Some((RULER_SIZE, RULER_SIZE))
        );
        assert_eq!(hover_pos_in_paint_area(120.0, 240.0, w, h), Some((120.0, 240.0)));
        assert_eq!(hover_pos_in_paint_area(799.5, 599.5, w, h), Some((799.5, 599.5)));

        // Top ruler, left ruler, corner, and negative coordinates
        assert_eq!(hover_pos_in_paint_area(0.0, 0.0, w, h), None);
        assert_eq!(hover_pos_in_paint_area(RULER_SIZE - 0.1, 100.0, w, h), None);
        assert_eq!(hover_pos_in_paint_area(100.0, RULER_SIZE - 0.1, w, h), None);
        assert_eq!(hover_pos_in_paint_area(-10.0, 100.0, w, h), None);
        assert_eq!(hover_pos_in_paint_area(100.0, -10.0, w, h), None);

        // Exclusive right/bottom edges and past-widget release coordinates
        assert_eq!(hover_pos_in_paint_area(w, 100.0, w, h), None);
        assert_eq!(hover_pos_in_paint_area(100.0, h, w, h), None);
        assert_eq!(hover_pos_in_paint_area(w + 40.0, h + 40.0, w, h), None);

        // Releasing a drag on a ruler or outside the widget restores default cursor
        let mut st = state_with_cursor_kind("brush");
        st.hover_view_pos = hover_pos_in_paint_area(100.0, 100.0, w, h);
        st.active_drawing = true;
        assert_eq!(st.desired_cursor_name(), Some("none"));

        st.active_drawing = false;
        st.hover_view_pos = hover_pos_in_paint_area(w + 25.0, 100.0, w, h);
        assert_eq!(st.desired_cursor_name(), None);
    }
}

#[cfg(test)]
mod mip_tests {
    use super::*;

    fn make_surface(w: u32, h: u32) -> cairo::ImageSurface {
        let mut surface =
            cairo::ImageSurface::create(cairo::Format::ARgb32, w as i32, h as i32).unwrap();
        write_pattern(&mut surface, 0);
        surface
    }

    fn write_pattern(surface: &mut cairo::ImageSurface, seed: u32) {
        let w = surface.width() as usize;
        let h = surface.height() as usize;
        let stride = surface.stride() as usize;
        let mut data = surface.data().unwrap();
        for y in 0..h {
            for x in 0..w {
                let off = y * stride + x * 4;
                let x = x as u32;
                let y = y as u32;
                data[off] = ((x * 37 + y * 17 + seed * 11) % 256) as u8;
                data[off + 1] = ((x * 13 + y * 53 + seed * 7) % 256) as u8;
                data[off + 2] = ((x * 7 + y * 29 + seed * 5) % 256) as u8;
                data[off + 3] = 255;
            }
        }
        drop(data);
        surface.mark_dirty();
    }

    fn mutate_rect(
        surface: &mut cairo::ImageSurface,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        seed: u32,
    ) {
        let stride = surface.stride() as usize;
        let mut data = surface.data().unwrap();
        for yy in y..y + h {
            for xx in x..x + w {
                let off = yy as usize * stride + xx as usize * 4;
                data[off] = ((xx * 31 + yy * 19 + seed * 13) % 256) as u8;
                data[off + 1] = ((xx * 43 + yy * 11 + seed * 17) % 256) as u8;
                data[off + 2] = ((xx * 23 + yy * 47 + seed * 19) % 256) as u8;
                data[off + 3] = 255;
            }
        }
        drop(data);
        surface.mark_dirty_rectangle(x as i32, y as i32, w as i32, h as i32);
    }

    fn clear_rect(surface: &mut cairo::ImageSurface, x: u32, y: u32, w: u32, h: u32) {
        let stride = surface.stride() as usize;
        let mut data = surface.data().unwrap();
        for yy in y..y + h {
            for xx in x..x + w {
                let off = yy as usize * stride + xx as usize * 4;
                data[off..off + 4].fill(0);
            }
        }
        drop(data);
        surface.mark_dirty_rectangle(x as i32, y as i32, w as i32, h as i32);
    }

    fn surface_pixels(surface: &cairo::ImageSurface) -> Vec<u8> {
        let w = surface.width();
        let h = surface.height();
        let mut copy = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).unwrap();
        {
            let cr = cairo::Context::new(&copy).unwrap();
            let _ = cr.set_source_surface(surface, 0.0, 0.0);
            let _ = cr.paint();
        }
        let w = w as usize;
        let h = h as usize;
        let stride = copy.stride() as usize;
        let data = copy.data().unwrap();
        let mut out = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            out.extend_from_slice(&data[y * stride..y * stride + w * 4]);
        }
        out
    }

    fn copy_surface(surface: &cairo::ImageSurface) -> cairo::ImageSurface {
        let w = surface.width();
        let h = surface.height();
        let dst = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).unwrap();
        {
            let cr = cairo::Context::new(&dst).unwrap();
            let _ = cr.set_source_surface(surface, 0.0, 0.0);
            let _ = cr.paint();
        }
        dst
    }

    fn state_with_surface(w: u32, h: u32, surface: cairo::ImageSurface) -> CanvasState {
        let mut st = CanvasState::new();
        st.surface = Some(surface);
        st.surface_w = w;
        st.surface_h = h;
        st.mip_invalid = true;
        st.mip_chain.clear();
        st.mip_level = 0;
        st
    }

    #[test]
    fn mip_dimensions_handle_odd_and_tiny_sizes() {
        assert_eq!(CanvasState::canvas_mip_dim(17, 1), 9);
        assert_eq!(CanvasState::canvas_mip_dim(17, 2), 5);
        assert_eq!(CanvasState::canvas_mip_dim(17, 3), 3);
        assert_eq!(CanvasState::canvas_mip_dim(17, 4), 2);
        assert_eq!(CanvasState::canvas_mip_dim(1, 4), 1);
    }

    #[test]
    fn incremental_mip_update_matches_full_rebuild() {
        let (w, h) = (17u32, 13u32);
        let source = make_surface(w, h);
        let mut incremental = state_with_surface(w, h, source);
        let level = 4;
        let initial = incremental.ensure_canvas_mip(level).unwrap();
        let initial_pixels = surface_pixels(&initial);

        let edits = [(3u32, 2u32, 5u32, 4u32), (10, 7, 1, 1), (0, 11, 17, 2)];
        {
            let src = incremental.surface.as_mut().unwrap();
            for (idx, (x, y, rw, rh)) in edits.into_iter().enumerate() {
                mutate_rect(src, x, y, rw, rh, idx as u32 + 1);
            }
        }
        for (x, y, rw, rh) in edits {
            incremental.mark_canvas_mip_dirty(Some((x, y, rw, rh)));
        }
        let updated = incremental.ensure_canvas_mip(level).unwrap();
        let updated_pixels = surface_pixels(&updated);

        let source_copy = copy_surface(incremental.surface.as_ref().unwrap());
        let mut fresh = state_with_surface(w, h, source_copy);
        let rebuilt = fresh.ensure_canvas_mip(level).unwrap();
        assert_eq!(updated_pixels, surface_pixels(&rebuilt));
        assert_ne!(updated_pixels, initial_pixels);
    }

    #[test]
    fn incremental_mip_update_clears_transparent_erasures() {
        let (w, h) = (16u32, 12u32);
        let source = make_surface(w, h);
        let mut st = state_with_surface(w, h, source);
        let level = 3;
        let before = st.ensure_canvas_mip(level).unwrap();
        let before_pixels = surface_pixels(&before);

        clear_rect(st.surface.as_mut().unwrap(), 4, 4, 4, 4);
        st.mark_canvas_mip_dirty(Some((4, 4, 4, 4)));
        let updated = st.ensure_canvas_mip(level).unwrap();
        let updated_pixels = surface_pixels(&updated);

        let source_copy = copy_surface(st.surface.as_ref().unwrap());
        let mut fresh = state_with_surface(w, h, source_copy);
        let rebuilt = fresh.ensure_canvas_mip(level).unwrap();
        assert_eq!(updated_pixels, surface_pixels(&rebuilt));
        assert_ne!(updated_pixels, before_pixels);
    }

    #[test]
    fn full_dirty_rebuild_refreshes_all_mip_levels() {
        let (w, h) = (19u32, 11u32);
        let source = make_surface(w, h);
        let mut st = state_with_surface(w, h, source);
        let level = 3;
        let before = st.ensure_canvas_mip(level).unwrap();
        let before_pixels = surface_pixels(&before);

        mutate_rect(st.surface.as_mut().unwrap(), 0, 0, w, h, 9);
        st.mark_canvas_mip_dirty(None);
        let after = st.ensure_canvas_mip(level).unwrap();
        let after_pixels = surface_pixels(&after);
        assert_ne!(before_pixels, after_pixels);
        assert_eq!(after.width(), CanvasState::canvas_mip_dim(w, level) as i32);
        assert_eq!(after.height(), CanvasState::canvas_mip_dim(h, level) as i32);
    }
}
