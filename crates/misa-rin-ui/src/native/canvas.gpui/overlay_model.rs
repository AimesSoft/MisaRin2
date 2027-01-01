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
pub(super) struct SelectionPreviewData {
    pub(super) shape: String,
    #[allow(dead_code)]
    pub(super) additive: bool,
    pub(super) subtract: bool,
    pub(super) fill: bool,
    pub(super) closed: bool,
    pub(super) bounds: [f64; 4],
    pub(super) points: Vec<(f64, f64)>,
    pub(super) hover: Option<(f64, f64)>,
}

#[derive(Clone, Debug)]
pub(super) struct ShapePreviewData {
    pub(super) variant: String,
    pub(super) filled: bool,
    pub(super) stroke_width: f64,
    pub(super) color_argb: u32,
    pub(super) start: (f64, f64),
    pub(super) end: (f64, f64),
    pub(super) points: Vec<(f64, f64)>,
}

#[derive(Clone, Debug)]
pub(super) struct PerspectivePenPreviewData {
    pub(super) anchor: (f64, f64),
    pub(super) target: (f64, f64),
    pub(super) snapped: (f64, f64),
    pub(super) valid: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct CurvePenData {
    pub(super) active: bool,
    pub(super) placing: bool,
    pub(super) anchor: Option<(f64, f64)>,
    pub(super) end: Option<(f64, f64)>,
    pub(super) control: Option<(f64, f64)>,
    pub(super) preview_points: Vec<(f64, f64)>,
}

#[derive(Clone, Debug)]
pub(super) struct VectorPenAnchorData {
    pub(super) pos: (f64, f64),
    pub(super) handle_in: Option<(f64, f64)>,
    pub(super) handle_out: Option<(f64, f64)>,
    pub(super) selected: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct VectorPenData {
    pub(super) active: bool,
    #[allow(dead_code)]
    pub(super) closed: bool,
    #[allow(dead_code)]
    pub(super) selected: Option<usize>,
    pub(super) anchors: Vec<VectorPenAnchorData>,
    pub(super) curve_points: Vec<(f64, f64)>,
    pub(super) rubber_points: Vec<(f64, f64)>,
    pub(super) hover_kind: String,
    pub(super) hover_point: Option<(f64, f64)>,
}

#[derive(Clone, Debug)]
pub(super) struct TextHoverData {
    pub(super) bounds: [f64; 4],
    pub(super) corners: Option<[(f64, f64); 4]>,
}

#[derive(Clone, Debug)]
pub(super) struct TextHandleData {
    pub(super) kind: String,
    pub(super) pos: (f64, f64),
}

#[derive(Clone, Debug)]
pub(super) struct TextPreviewData {
    pub(super) active: bool,
    pub(super) session_seq: u64,
    #[allow(dead_code)]
    pub(super) origin: (f64, f64),
    pub(super) bounds: [f64; 4],
    pub(super) corners: Option<[(f64, f64); 4]>,
    pub(super) caret: Option<[(f64, f64); 2]>,
    pub(super) selection_quads: Vec<[(f64, f64); 4]>,
    pub(super) preedit_underlines: Vec<[(f64, f64); 2]>,
    pub(super) handles: Vec<TextHandleData>,
    pub(super) hover_cursor: String,
    pub(super) is_box_mode: bool,
    #[allow(dead_code)]
    pub(super) rotation_deg: f64,
    pub(super) has_preedit: bool,
    pub(super) has_selection: bool,
    pub(super) creating_box: Option<[f64; 4]>,
    pub(super) caret_rev: u64,
    pub(super) vertical: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Scene3dGizmoData {
    pub(super) mode: String,
    pub(super) active_axis: Option<String>,
    pub(super) center: (f64, f64),
    pub(super) axis_x: (f64, f64),
    pub(super) axis_y: (f64, f64),
    pub(super) axis_z: (f64, f64),
}

#[derive(Clone, Debug)]
pub(super) struct BucketPlaidDragPreviewData {
    pub(super) origin: (f64, f64),
    pub(super) current: (f64, f64),
    pub(super) angle_deg: f64,
    pub(super) tile_size: f64,
    pub(super) dragged: bool,
    pub(super) scale_unlocked: bool,
}

#[derive(Clone)]
pub(super) struct OverlayData {
    pub(super) canvas_width: u32,
    pub(super) canvas_height: u32,
    pub(super) active_tool: String,
    pub(super) cursor_kind: String,
    pub(super) zoom: f64,
    pub(super) pan_x: f64,
    pub(super) pan_y: f64,
    pub(super) rotation_deg: f64,
    pub(super) pixel_grid_visible: bool,
    pub(super) black_white_preview: bool,
    pub(super) mirror_preview: bool,
    pub(super) cursor_visible: bool,
    pub(super) cursor_resizing: bool,
    pub(super) cursor_x: f64,
    pub(super) cursor_y: f64,
    pub(super) cursor_diameter: f64,
    pub(super) selection_polygons: Vec<Vec<(f64, f64)>>,
    pub(super) selection_fill_alpha: f64,
    pub(super) selection_preview: Option<SelectionPreviewData>,
    pub(super) shape_preview: Option<ShapePreviewData>,
    pub(super) perspective_visible: bool,
    pub(super) perspective_lines: Vec<(f64, f64, f64, f64, bool)>,
    pub(super) perspective_handles: Vec<(f64, f64)>,
    pub(super) symmetry_visible: bool,
    pub(super) symmetry_axis: Option<(f64, f64)>,
    pub(super) symmetry_lines: Vec<(f64, f64, f64, f64)>,
    pub(super) perspective_pen_preview: Option<PerspectivePenPreviewData>,
    pub(super) crop: Vec<[f64; 6]>,
    pub(super) free_transform_corners: Option<[(f64, f64); 4]>,
    pub(super) free_transform_handles: Vec<(f64, f64, bool)>,
    pub(super) curve_points: Vec<(f64, f64)>,
    pub(super) curve_pen: CurvePenData,
    pub(super) vector_pen: VectorPenData,
    pub(super) text_hover: Option<TextHoverData>,
    pub(super) text_preview: Option<TextPreviewData>,
    pub(super) scene3d_gizmo: Option<Scene3dGizmoData>,
    pub(super) bucket_plaid_drag_preview: Option<BucketPlaidDragPreviewData>,
}

impl OverlayData {
    pub(super) fn parse_json(json_str: &str) -> Option<Self> {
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
                let additive = sp
                    .get("additive")
                    .and_then(JsonVal::as_bool)
                    .unwrap_or(false);
                let subtract = sp
                    .get("subtract")
                    .and_then(JsonVal::as_bool)
                    .unwrap_or(false);
                let fill = sp.get("fill").and_then(JsonVal::as_bool).unwrap_or(true);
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
                    subtract,
                    fill,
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
                let start = sp
                    .get("start")
                    .and_then(JsonVal::as_pt2)
                    .unwrap_or((0.0, 0.0));
                let end = sp
                    .get("end")
                    .and_then(JsonVal::as_pt2)
                    .unwrap_or((0.0, 0.0));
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

        let bucket_plaid_drag_preview = root
            .get("bucket_plaid_drag_preview")
            .filter(|v| !v.is_null())
            .and_then(|bp| {
                let origin_x = bp.get("origin_x").and_then(JsonVal::as_f64)?;
                let origin_y = bp.get("origin_y").and_then(JsonVal::as_f64)?;
                let current_x = bp
                    .get("current_x")
                    .and_then(JsonVal::as_f64)
                    .unwrap_or(origin_x);
                let current_y = bp
                    .get("current_y")
                    .and_then(JsonVal::as_f64)
                    .unwrap_or(origin_y);
                let angle_deg = bp
                    .get("angle_deg")
                    .and_then(JsonVal::as_f64)
                    .unwrap_or(0.0);
                let tile_size = bp
                    .get("tile_size")
                    .and_then(JsonVal::as_f64)
                    .unwrap_or(64.0)
                    .max(1.0);
                let dragged = bp
                    .get("dragged")
                    .and_then(JsonVal::as_bool)
                    .unwrap_or(false);
                let scale_unlocked = bp
                    .get("scale_unlocked")
                    .and_then(JsonVal::as_bool)
                    .unwrap_or(false);
                Some(BucketPlaidDragPreviewData {
                    origin: (origin_x, origin_y),
                    current: (current_x, current_y),
                    angle_deg,
                    tile_size,
                    dragged,
                    scale_unlocked,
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
                placing: cp
                    .get("placing")
                    .and_then(JsonVal::as_bool)
                    .unwrap_or(false),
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
                let origin = tp
                    .get("origin")
                    .and_then(JsonVal::as_pt2)
                    .unwrap_or((0.0, 0.0));
                let bounds = tp.get("bounds").and_then(JsonVal::as_rect4).unwrap_or([
                    origin.0,
                    origin.1,
                    origin.0 + 48.0,
                    origin.1 + 24.0,
                ]);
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
            cursor_resizing: cursor
                .and_then(|c| c.get("resizing"))
                .and_then(JsonVal::as_bool)
                .unwrap_or(false),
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
            crop: root
                .get("crop")
                .and_then(JsonVal::as_arr)
                .unwrap_or_default()
                .iter()
                .filter_map(|row| {
                    let a = row.as_arr()?;
                    if a.len() != 6 {
                        return None;
                    }
                    Some([
                        a[0].as_f64()?,
                        a[1].as_f64()?,
                        a[2].as_f64()?,
                        a[3].as_f64()?,
                        a[4].as_f64()?,
                        a[5].as_f64()?,
                    ])
                })
                .collect(),
            free_transform_corners,
            free_transform_handles,
            curve_points,
            curve_pen,
            vector_pen,
            text_hover,
            text_preview,
            scene3d_gizmo,
            bucket_plaid_drag_preview,
        })
    }
}
