//! Photoshop Layer Effects (`lfx2`, `lmfx`, `lfxs`, legacy `lrFX`) and Pattern (`Patt`/`Pat2`/`Pat3`, `PtFl`) parsers.

use crate::sections::image_resources_section::{
    DescriptorField, DescriptorStructure, EnumeratedDescriptor,
};
use crate::sections::layer_and_mask_information_section::layer::{
    GradientColorStop, GradientFillData, GradientOpacityStop,
};
use crate::sections::layer_and_mask_information_section::{
    descriptor_field_f64, extract_color_rgb, extract_gradient_stop_color, lab_d50_to_srgb_u8,
};
use crate::sections::PsdCursor;

/// Parsed Pattern Fill (`PtFl`) or Pattern Overlay reference descriptor.
#[derive(Debug, Clone)]
pub struct PatternFillData {
    /// Referenced pattern UUID / identifier (`Ptrn.Idnt`).
    pub pattern_id: String,
    /// Referenced pattern display name (`Ptrn.Nm  `).
    pub pattern_name: String,
    /// Pattern scale percentage (`Scl `, default `100.0`).
    pub scale: f64,
    /// Horizontal phase offset in pixels (`phase.Hrzn`, default `0.0`).
    pub phase_x: f64,
    /// Vertical phase offset in pixels (`phase.Vrtc`, default `0.0`).
    pub phase_y: f64,
    /// Whether pattern alignment is linked with the layer (`Lnkd`, default `true`).
    pub linked: bool,
}

/// Decoded document-level Photoshop Pattern (`Patt` / `Pat2` / `Pat3`) bitmap.
#[derive(Debug, Clone)]
pub struct PatternData {
    /// Pattern unique identifier (`Idnt`).
    pub id: String,
    /// Pattern display name.
    pub name: String,
    /// Pattern tile width in pixels.
    pub width: u32,
    /// Pattern tile height in pixels.
    pub height: u32,
    /// Straight RGBA8888 pixel buffer (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

/// Stroke alignment position (`FrFX.Styl`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokePosition {
    /// Outside stroke (`OutF`).
    Outside,
    /// Inside stroke (`InsF`).
    Inside,
    /// Center stroke (`CtrF`).
    Center,
}

/// Stroke fill content (`FrFX.PntT`).
#[derive(Debug, Clone)]
pub enum StrokePaint {
    /// Solid sRGB color (`SClr`).
    SolidColor([u8; 3]),
    /// Gradient fill (`GrFl`).
    Gradient(GradientFillData),
    /// Pattern fill (`Ptrn`).
    Pattern(PatternFillData),
}

/// Drop Shadow layer effect (`DrSh` / `dropShadowMulti`).
#[derive(Debug, Clone)]
pub struct DropShadowEffect {
    /// Whether this effect instance is enabled.
    pub enabled: bool,
    /// PSD 4-byte blend mode key (e.g. `b"mul "`, `b"norm"`).
    pub blend_mode: [u8; 4],
    /// Shadow color in 8-bit sRGB `[r, g, b]`.
    pub color: [u8; 3],
    /// Opacity in `0.0..=1.0`.
    pub opacity: f64,
    /// Whether to use the document global light angle (`uglg`).
    pub use_global_light: bool,
    /// Local light angle in degrees (`lagl`).
    pub angle: f64,
    /// Shadow offset distance in pixels (`Dstn`).
    pub distance: f64,
    /// Shadow spread percentage (`Ckmt`, `0.0..=100.0`).
    pub spread: f64,
    /// Shadow blur size in pixels (`blur`).
    pub size: f64,
    /// Whether layer knocks out drop shadow (`layerConceals`, default `true`).
    pub layer_conceals: bool,
}

/// Inner Shadow layer effect (`IrSh` / `innerShadowMulti`).
#[derive(Debug, Clone)]
pub struct InnerShadowEffect {
    /// Whether this effect instance is enabled.
    pub enabled: bool,
    /// PSD 4-byte blend mode key.
    pub blend_mode: [u8; 4],
    /// Shadow color in 8-bit sRGB `[r, g, b]`.
    pub color: [u8; 3],
    /// Opacity in `0.0..=1.0`.
    pub opacity: f64,
    /// Whether to use the document global light angle (`uglg`).
    pub use_global_light: bool,
    /// Local light angle in degrees (`lagl`).
    pub angle: f64,
    /// Shadow offset distance in pixels (`Dstn`).
    pub distance: f64,
    /// Choke percentage (`Ckmt`, `0.0..=100.0`).
    pub choke: f64,
    /// Blur size in pixels (`blur`).
    pub size: f64,
}

/// Outer Glow layer effect (`OrGl`).
#[derive(Debug, Clone)]
pub struct OuterGlowEffect {
    /// Whether this effect is enabled.
    pub enabled: bool,
    /// PSD 4-byte blend mode key.
    pub blend_mode: [u8; 4],
    /// Glow color in 8-bit sRGB `[r, g, b]`.
    pub color: [u8; 3],
    /// Optional gradient ramp for gradient glow.
    pub gradient: Option<GradientFillData>,
    /// Opacity in `0.0..=1.0`.
    pub opacity: f64,
    /// Spread percentage (`Ckmt`, `0.0..=100.0`).
    pub spread: f64,
    /// Blur size in pixels (`blur`).
    pub size: f64,
    /// Range percentage (`Inpr`, default `50.0`).
    pub range: f64,
    /// Whether Precise technique (`PrBL`) is used instead of Softer (`SfBL`).
    pub technique_precise: bool,
}

/// Inner Glow layer effect (`IrGl`).
#[derive(Debug, Clone)]
pub struct InnerGlowEffect {
    /// Whether this effect is enabled.
    pub enabled: bool,
    /// PSD 4-byte blend mode key.
    pub blend_mode: [u8; 4],
    /// Glow color in 8-bit sRGB `[r, g, b]`.
    pub color: [u8; 3],
    /// Optional gradient ramp for gradient glow.
    pub gradient: Option<GradientFillData>,
    /// Opacity in `0.0..=1.0`.
    pub opacity: f64,
    /// Choke percentage (`Ckmt`, `0.0..=100.0`).
    pub choke: f64,
    /// Blur size in pixels (`blur`).
    pub size: f64,
    /// True if glow originates from center (`SrcC`), false if from edge (`SrcE`).
    pub from_center: bool,
    /// Range percentage (`Inpr`, default `50.0`).
    pub range: f64,
    /// Whether Precise technique (`PrBL`) is used instead of Softer (`SfBL`).
    pub technique_precise: bool,
}

/// Stroke layer effect (`FrFX` / `frameFXMulti`).
#[derive(Debug, Clone)]
pub struct StrokeEffect {
    /// Whether this stroke instance is enabled.
    pub enabled: bool,
    /// Stroke alignment (`OutF` / `InsF` / `CtrF`).
    pub position: StrokePosition,
    /// PSD 4-byte blend mode key.
    pub blend_mode: [u8; 4],
    /// Opacity in `0.0..=1.0`.
    pub opacity: f64,
    /// Stroke width in pixels (`Sz  `).
    pub size: f64,
    /// Stroke paint (solid color, gradient, or pattern).
    pub paint: StrokePaint,
    /// Whether overprint is enabled (`overprint`).
    pub overprint: bool,
}

/// Color Overlay layer effect (`SoFi` / `solidFillMulti`).
#[derive(Debug, Clone)]
pub struct ColorOverlayEffect {
    /// Whether this overlay instance is enabled.
    pub enabled: bool,
    /// PSD 4-byte blend mode key.
    pub blend_mode: [u8; 4],
    /// Overlay color in 8-bit sRGB `[r, g, b]`.
    pub color: [u8; 3],
    /// Opacity in `0.0..=1.0`.
    pub opacity: f64,
}

/// Gradient Overlay layer effect (`GrFl` / `gradientFillMulti`).
#[derive(Debug, Clone)]
pub struct GradientOverlayEffect {
    /// Whether this overlay instance is enabled.
    pub enabled: bool,
    /// PSD 4-byte blend mode key.
    pub blend_mode: [u8; 4],
    /// Opacity in `0.0..=1.0`.
    pub opacity: f64,
    /// Gradient geometry and stops.
    pub gradient: GradientFillData,
}

/// Pattern Overlay layer effect (`patternFill`).
#[derive(Debug, Clone)]
pub struct PatternOverlayEffect {
    /// Whether this overlay is enabled.
    pub enabled: bool,
    /// PSD 4-byte blend mode key.
    pub blend_mode: [u8; 4],
    /// Opacity in `0.0..=1.0`.
    pub opacity: f64,
    /// Referenced pattern and transform.
    pub pattern: PatternFillData,
}

/// Satin layer effect (`ChFX`).
#[derive(Debug, Clone)]
pub struct SatinEffect {
    /// Whether Satin is enabled.
    pub enabled: bool,
    /// PSD 4-byte blend mode key.
    pub blend_mode: [u8; 4],
    /// Satin color in 8-bit sRGB `[r, g, b]`.
    pub color: [u8; 3],
    /// Opacity in `0.0..=1.0`.
    pub opacity: f64,
    /// Angle in degrees (`lagl`).
    pub angle: f64,
    /// Offset distance in pixels (`Dstn`).
    pub distance: f64,
    /// Blur size in pixels (`blur`).
    pub size: f64,
    /// Whether contour is inverted (`Invr`).
    pub invert: bool,
}

/// Bevel & Emboss style (`ebbl.bvlS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BevelStyle {
    /// Outer Bevel (`OtrB`).
    OuterBevel,
    /// Inner Bevel (`InrB`).
    InnerBevel,
    /// Emboss (`Embs`).
    Emboss,
    /// Pillow Emboss (`PlEb`).
    PillowEmboss,
    /// Stroke Emboss (`strokeEmboss`).
    StrokeEmboss,
}

/// Bevel & Emboss direction (`ebbl.bvlD`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BevelDirection {
    /// Up (`In  `).
    Up,
    /// Down (`Out `).
    Down,
}

/// Bevel & Emboss layer effect (`ebbl`).
#[derive(Debug, Clone)]
pub struct BevelEmbossEffect {
    /// Whether Bevel & Emboss is enabled.
    pub enabled: bool,
    /// Bevel style (`bvlS`).
    pub style: BevelStyle,
    /// Bevel direction (`bvlD`).
    pub direction: BevelDirection,
    /// Depth percentage (`srgR`, default `100.0`).
    pub depth: f64,
    /// Size in pixels (`blur`).
    pub size: f64,
    /// Soften in pixels (`Sftn`).
    pub soften: f64,
    /// Whether to use the document global light angle & altitude (`uglg`).
    pub use_global_light: bool,
    /// Local light angle in degrees (`lagl`).
    pub angle: f64,
    /// Local light altitude in degrees (`Lald`, default `30.0`).
    pub altitude: f64,
    /// Highlight blend mode key (`hglM`).
    pub highlight_mode: [u8; 4],
    /// Highlight color (`hglC`).
    pub highlight_color: [u8; 3],
    /// Highlight opacity in `0.0..=1.0` (`hglO`).
    pub highlight_opacity: f64,
    /// Shadow blend mode key (`sdwM`).
    pub shadow_mode: [u8; 4],
    /// Shadow color (`sdwC`).
    pub shadow_color: [u8; 3],
    /// Shadow opacity in `0.0..=1.0` (`sdwO`).
    pub shadow_opacity: f64,
}

/// Aggregated layer styles (`lfx2`, `lmfx`, `lfxs`, or fallback `lrFX`) on a layer or group.
#[derive(Debug, Clone)]
pub struct LayerEffects {
    /// Master effects visibility switch (`masterFXSwitch`, default `true`).
    pub master_switch: bool,
    /// Global effects scale percentage (`Scl `, default `100.0`).
    pub scale: f64,
    /// Drop shadow instances (ordered top-to-bottom as in Photoshop UI).
    pub drop_shadows: Vec<DropShadowEffect>,
    /// Inner shadow instances.
    pub inner_shadows: Vec<InnerShadowEffect>,
    /// Outer glow effect.
    pub outer_glow: Option<OuterGlowEffect>,
    /// Inner glow effect.
    pub inner_glow: Option<InnerGlowEffect>,
    /// Stroke instances (ordered top-to-bottom as in Photoshop UI).
    pub strokes: Vec<StrokeEffect>,
    /// Color overlay instances.
    pub color_overlays: Vec<ColorOverlayEffect>,
    /// Gradient overlay instances.
    pub gradient_overlays: Vec<GradientOverlayEffect>,
    /// Pattern overlay effect.
    pub pattern_overlay: Option<PatternOverlayEffect>,
    /// Satin effect.
    pub satin: Option<SatinEffect>,
    /// Bevel & Emboss effect.
    pub bevel_emboss: Option<BevelEmbossEffect>,
}

impl Default for LayerEffects {
    fn default() -> Self {
        Self {
            master_switch: true,
            scale: 100.0,
            drop_shadows: Vec::new(),
            inner_shadows: Vec::new(),
            outer_glow: None,
            inner_glow: None,
            strokes: Vec::new(),
            color_overlays: Vec::new(),
            gradient_overlays: Vec::new(),
            pattern_overlay: None,
            satin: None,
            bevel_emboss: None,
        }
    }
}

impl LayerEffects {
    /// Returns true if master switch is enabled and at least one child effect is enabled.
    pub fn has_any_enabled(&self) -> bool {
        if !self.master_switch {
            return false;
        }
        self.drop_shadows.iter().any(|e| e.enabled)
            || self.inner_shadows.iter().any(|e| e.enabled)
            || self.outer_glow.as_ref().map_or(false, |e| e.enabled)
            || self.inner_glow.as_ref().map_or(false, |e| e.enabled)
            || self.strokes.iter().any(|e| e.enabled)
            || self.color_overlays.iter().any(|e| e.enabled)
            || self.gradient_overlays.iter().any(|e| e.enabled)
            || self.pattern_overlay.as_ref().map_or(false, |e| e.enabled)
            || self.satin.as_ref().map_or(false, |e| e.enabled)
            || self.bevel_emboss.as_ref().map_or(false, |e| e.enabled)
    }

    /// Returns true if any enabled interior effect (Color/Gradient/Pattern Overlay, Inner Shadow,
    /// Inner Glow, Satin, or Inner/Pillow Bevel) is present.
    pub fn has_interior_effects(&self) -> bool {
        if !self.master_switch {
            return false;
        }
        self.inner_shadows.iter().any(|e| e.enabled)
            || self.inner_glow.as_ref().map_or(false, |e| e.enabled)
            || self.color_overlays.iter().any(|e| e.enabled)
            || self.gradient_overlays.iter().any(|e| e.enabled)
            || self.pattern_overlay.as_ref().map_or(false, |e| e.enabled)
            || self.satin.as_ref().map_or(false, |e| e.enabled)
            || self.bevel_emboss.as_ref().map_or(false, |e| {
                e.enabled
                    && matches!(
                        e.style,
                        BevelStyle::InnerBevel | BevelStyle::Emboss | BevelStyle::PillowEmboss
                    )
            })
    }
}

/// Convert a Photoshop Descriptor `BlnM` enumerated value (either 4-char code or full name)
/// to a standard 4-byte PSD blend mode key.
pub(super) fn parse_descriptor_blend_mode(ed: &EnumeratedDescriptor) -> [u8; 4] {
    match ed.enum_field.as_slice() {
        b"Nrml" | b"normal" | b"norm" => *b"norm",
        b"Dslv" | b"dissolve" | b"diss" => *b"diss",
        b"Drkn" | b"darken" | b"dark" => *b"dark",
        b"Mltp" | b"multiply" | b"mul " => *b"mul ",
        b"CBrn" | b"colorBurn" | b"idiv" => *b"idiv",
        b"linearBurn" | b"lbrn" => *b"lbrn",
        b"darkerColor" | b"dkCl" => *b"dkCl",
        b"Lghn" | b"lighten" | b"lite" => *b"lite",
        b"Scrn" | b"screen" | b"scrn" => *b"scrn",
        b"CDdg" | b"colorDodge" | b"div " => *b"div ",
        b"linearDodge" | b"lddg" => *b"lddg",
        b"lighterColor" | b"lgCl" => *b"lgCl",
        b"Ovrl" | b"overlay" | b"over" => *b"over",
        b"SftL" | b"softLight" | b"sLit" => *b"sLit",
        b"HrdL" | b"hardLight" | b"hLit" => *b"hLit",
        b"vividLight" | b"vLit" => *b"vLit",
        b"linearLight" | b"lLit" => *b"lLit",
        b"pinLight" | b"pLit" => *b"pLit",
        b"hardMix" | b"hMix" => *b"hMix",
        b"Dfrn" | b"difference" | b"diff" => *b"diff",
        b"Xclu" | b"exclusion" | b"smud" => *b"smud",
        b"blendSubtraction" | b"subtract" | b"fsub" => *b"fsub",
        b"blendDivide" | b"divide" | b"fdiv" => *b"fdiv",
        b"H   " | b"hue" | b"hue " => *b"hue ",
        b"Strt" | b"saturation" | b"sat " => *b"sat ",
        b"Clr " | b"color" | b"colr" => *b"colr",
        b"Lmns" | b"luminosity" | b"lum " => *b"lum ",
        b"passThrough" | b"pass" => *b"pass",
        _ => *b"norm",
    }
}

fn get_blend_mode(desc: &DescriptorStructure, key: &str, default: [u8; 4]) -> [u8; 4] {
    match desc.fields.get(key) {
        Some(DescriptorField::EnumeratedDescriptor(ed)) => parse_descriptor_blend_mode(ed),
        _ => default,
    }
}

fn get_color(desc: &DescriptorStructure, key: &str, default: [u8; 3]) -> [u8; 3] {
    match desc.fields.get(key) {
        Some(DescriptorField::Descriptor(c)) => extract_color_rgb(c).unwrap_or(default),
        _ => default,
    }
}

fn get_f64(desc: &DescriptorStructure, key: &str, default: f64) -> f64 {
    desc.fields
        .get(key)
        .and_then(descriptor_field_f64)
        .unwrap_or(default)
}

fn get_bool(desc: &DescriptorStructure, key: &str, default: bool) -> bool {
    match desc.fields.get(key) {
        Some(DescriptorField::Boolean(v)) => *v,
        _ => default,
    }
}

fn is_effect_enabled(desc: &DescriptorStructure) -> bool {
    let enab = get_bool(desc, "enab", false);
    let present = get_bool(desc, "present", true);
    enab && present
}

/// Extract a `GradientFillData` from any descriptor containing `Grad`, `Type`, `Angl`, `Scl `, etc.
pub(super) fn parse_gradient_from_descriptor(
    desc: &DescriptorStructure,
) -> Option<GradientFillData> {
    let grad_desc = match desc.fields.get("Grad") {
        Some(DescriptorField::Descriptor(d)) => d,
        _ => return None,
    };

    if let Some(DescriptorField::EnumeratedDescriptor(ed)) = grad_desc.fields.get("GrdF") {
        if ed.enum_field.as_slice() != b"CstS" {
            return None;
        }
    }

    let mut gradient_type = *b"Lnr ";
    if let Some(DescriptorField::EnumeratedDescriptor(ed)) = desc.fields.get("Type") {
        if ed.enum_field.len() == 4 {
            gradient_type.copy_from_slice(&ed.enum_field);
        } else {
            gradient_type = match ed.enum_field.as_slice() {
                b"linear" => *b"Lnr ",
                b"radial" => *b"Rdl ",
                b"angle" => *b"Angl",
                b"reflected" => *b"Rflc",
                b"diamond" => *b"Dmnd",
                b"shapeBurst" => *b"ShpB",
                _ => *b"Lnr ",
            };
        }
    }

    let angle = get_f64(desc, "Angl", 90.0);
    let scale = get_f64(desc, "Scl ", 100.0);
    let reverse = get_bool(desc, "Rvrs", false);
    let align_with_layer = get_bool(desc, "Algn", true);

    let (offset_x, offset_y) = match desc.fields.get("Ofst") {
        Some(DescriptorField::Descriptor(ofst)) => {
            (get_f64(ofst, "Hrzn", 0.0), get_f64(ofst, "Vrtc", 0.0))
        }
        _ => (0.0, 0.0),
    };

    let mut color_stops = Vec::new();
    if let Some(DescriptorField::List(items)) = grad_desc.fields.get("Clrs") {
        for item in items {
            if let DescriptorField::Descriptor(stop) = item {
                let parsed = match stop.fields.get("Clr ") {
                    Some(DescriptorField::Descriptor(c)) => extract_gradient_stop_color(c),
                    _ => None,
                };
                if let Some((color, raw_color)) = parsed {
                    let loc = get_f64(stop, "Lctn", 0.0) / 4096.0;
                    let mid = get_f64(stop, "Mdpn", 50.0);
                    color_stops.push(GradientColorStop {
                        color,
                        raw_color,
                        location: loc.clamp(0.0, 1.0),
                        midpoint: mid.clamp(5.0, 95.0),
                    });
                }
            }
        }
    }
    if color_stops.is_empty() {
        return None;
    }
    color_stops.sort_by(|a, b| {
        a.location
            .partial_cmp(&b.location)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut opacity_stops = Vec::new();
    if let Some(DescriptorField::List(items)) = grad_desc.fields.get("Trns") {
        for item in items {
            if let DescriptorField::Descriptor(stop) = item {
                let opacity = get_f64(stop, "Opct", 100.0) / 100.0;
                let loc = get_f64(stop, "Lctn", 0.0) / 4096.0;
                let mid = get_f64(stop, "Mdpn", 50.0);
                opacity_stops.push(GradientOpacityStop {
                    opacity: opacity.clamp(0.0, 1.0),
                    location: loc.clamp(0.0, 1.0),
                    midpoint: mid.clamp(5.0, 95.0),
                });
            }
        }
    }
    opacity_stops.sort_by(|a, b| {
        a.location
            .partial_cmp(&b.location)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    Some(GradientFillData {
        gradient_type,
        angle,
        scale,
        reverse,
        align_with_layer,
        offset_x,
        offset_y,
        color_stops,
        opacity_stops,
    })
}

fn parse_pattern_from_descriptor(desc: &DescriptorStructure) -> Option<PatternFillData> {
    let ptrn = match desc.fields.get("Ptrn") {
        Some(DescriptorField::Descriptor(d)) => d,
        _ => return None,
    };
    let pattern_id = match ptrn.fields.get("Idnt") {
        Some(DescriptorField::String(s)) => s.trim_end_matches('\0').to_string(),
        _ => String::new(),
    };
    let pattern_name = match ptrn.fields.get("Nm  ") {
        Some(DescriptorField::String(s)) => s.trim_end_matches('\0').to_string(),
        _ => String::new(),
    };
    if pattern_id.is_empty() && pattern_name.is_empty() {
        return None;
    }
    let scale = get_f64(desc, "Scl ", 100.0);
    let (phase_x, phase_y) = match desc.fields.get("phase") {
        Some(DescriptorField::Descriptor(ph)) => {
            (get_f64(ph, "Hrzn", 0.0), get_f64(ph, "Vrtc", 0.0))
        }
        _ => (0.0, 0.0),
    };
    let linked = get_bool(desc, "Lnkd", true);
    Some(PatternFillData {
        pattern_id,
        pattern_name,
        scale: scale.max(1.0),
        phase_x,
        phase_y,
        linked,
    })
}

/// Parse a `PtFl` (Pattern Fill) layer tagged block.
pub(super) fn parse_ptfl_block(bytes: &[u8]) -> Option<PatternFillData> {
    if bytes.len() < 4 {
        return None;
    }
    let mut sub = PsdCursor::new(bytes);
    let version = sub.try_read_u32().ok()?;
    if version != 16 {
        return None;
    }
    let desc = DescriptorStructure::read_descriptor_structure(&mut sub).ok()?;
    parse_pattern_from_descriptor(&desc)
}

fn parse_drop_shadow_desc(d: &DescriptorStructure) -> DropShadowEffect {
    DropShadowEffect {
        enabled: is_effect_enabled(d),
        blend_mode: get_blend_mode(d, "Md  ", *b"mul "),
        color: get_color(d, "Clr ", [0, 0, 0]),
        opacity: (get_f64(d, "Opct", 75.0) / 100.0).clamp(0.0, 1.0),
        use_global_light: get_bool(d, "uglg", true),
        angle: get_f64(d, "lagl", 120.0),
        distance: get_f64(d, "Dstn", 5.0).max(0.0),
        spread: get_f64(d, "Ckmt", 0.0).clamp(0.0, 100.0),
        size: get_f64(d, "blur", 5.0).max(0.0),
        layer_conceals: get_bool(d, "layerConceals", true),
    }
}

fn parse_inner_shadow_desc(d: &DescriptorStructure) -> InnerShadowEffect {
    InnerShadowEffect {
        enabled: is_effect_enabled(d),
        blend_mode: get_blend_mode(d, "Md  ", *b"mul "),
        color: get_color(d, "Clr ", [0, 0, 0]),
        opacity: (get_f64(d, "Opct", 75.0) / 100.0).clamp(0.0, 1.0),
        use_global_light: get_bool(d, "uglg", true),
        angle: get_f64(d, "lagl", 120.0),
        distance: get_f64(d, "Dstn", 5.0).max(0.0),
        choke: get_f64(d, "Ckmt", 0.0).clamp(0.0, 100.0),
        size: get_f64(d, "blur", 5.0).max(0.0),
    }
}

fn parse_outer_glow_desc(d: &DescriptorStructure) -> OuterGlowEffect {
    let technique_precise = match d.fields.get("GlwT") {
        Some(DescriptorField::EnumeratedDescriptor(ed)) => {
            ed.enum_field.as_slice() == b"PrBL" || ed.enum_field.as_slice() == b"preciseMatte"
        }
        _ => false,
    };
    OuterGlowEffect {
        enabled: is_effect_enabled(d),
        blend_mode: get_blend_mode(d, "Md  ", *b"scrn"),
        color: get_color(d, "Clr ", [255, 255, 190]),
        gradient: parse_gradient_from_descriptor(d),
        opacity: (get_f64(d, "Opct", 75.0) / 100.0).clamp(0.0, 1.0),
        spread: get_f64(d, "Ckmt", 0.0).clamp(0.0, 100.0),
        size: get_f64(d, "blur", 5.0).max(0.0),
        range: get_f64(d, "Inpr", 50.0).clamp(1.0, 100.0),
        technique_precise,
    }
}

fn parse_inner_glow_desc(d: &DescriptorStructure) -> InnerGlowEffect {
    let from_center = match d.fields.get("glwS") {
        Some(DescriptorField::EnumeratedDescriptor(ed)) => {
            ed.enum_field.as_slice() == b"SrcC" || ed.enum_field.as_slice() == b"centerGlow"
        }
        _ => false,
    };
    let technique_precise = match d.fields.get("GlwT") {
        Some(DescriptorField::EnumeratedDescriptor(ed)) => {
            ed.enum_field.as_slice() == b"PrBL" || ed.enum_field.as_slice() == b"preciseMatte"
        }
        _ => false,
    };
    InnerGlowEffect {
        enabled: is_effect_enabled(d),
        blend_mode: get_blend_mode(d, "Md  ", *b"scrn"),
        color: get_color(d, "Clr ", [255, 255, 190]),
        gradient: parse_gradient_from_descriptor(d),
        opacity: (get_f64(d, "Opct", 75.0) / 100.0).clamp(0.0, 1.0),
        choke: get_f64(d, "Ckmt", 0.0).clamp(0.0, 100.0),
        size: get_f64(d, "blur", 5.0).max(0.0),
        from_center,
        range: get_f64(d, "Inpr", 50.0).clamp(1.0, 100.0),
        technique_precise,
    }
}

fn parse_stroke_desc(d: &DescriptorStructure) -> StrokeEffect {
    let position = match d.fields.get("Styl") {
        Some(DescriptorField::EnumeratedDescriptor(ed)) => match ed.enum_field.as_slice() {
            b"InsF" | b"insetFrame" => StrokePosition::Inside,
            b"CtrF" | b"centeredFrame" => StrokePosition::Center,
            _ => StrokePosition::Outside,
        },
        _ => StrokePosition::Outside,
    };

    let paint_type = match d.fields.get("PntT") {
        Some(DescriptorField::EnumeratedDescriptor(ed)) => ed.enum_field.as_slice(),
        _ => b"SClr",
    };

    let paint = match paint_type {
        b"GrFl" | b"gradientFill" => match parse_gradient_from_descriptor(d) {
            Some(g) => StrokePaint::Gradient(g),
            None => StrokePaint::SolidColor(get_color(d, "Clr ", [0, 0, 0])),
        },
        b"Ptrn" | b"pattern" => match parse_pattern_from_descriptor(d) {
            Some(p) => StrokePaint::Pattern(p),
            None => StrokePaint::SolidColor(get_color(d, "Clr ", [0, 0, 0])),
        },
        _ => StrokePaint::SolidColor(get_color(d, "Clr ", [0, 0, 0])),
    };

    StrokeEffect {
        enabled: is_effect_enabled(d),
        position,
        blend_mode: get_blend_mode(d, "Md  ", *b"norm"),
        opacity: (get_f64(d, "Opct", 100.0) / 100.0).clamp(0.0, 1.0),
        size: get_f64(d, "Sz  ", 3.0).max(0.0),
        paint,
        overprint: get_bool(d, "overprint", false),
    }
}

fn parse_color_overlay_desc(d: &DescriptorStructure) -> ColorOverlayEffect {
    ColorOverlayEffect {
        enabled: is_effect_enabled(d),
        blend_mode: get_blend_mode(d, "Md  ", *b"norm"),
        color: get_color(d, "Clr ", [255, 0, 0]),
        opacity: (get_f64(d, "Opct", 100.0) / 100.0).clamp(0.0, 1.0),
    }
}

fn parse_gradient_overlay_desc(d: &DescriptorStructure) -> Option<GradientOverlayEffect> {
    let gradient = parse_gradient_from_descriptor(d)?;
    Some(GradientOverlayEffect {
        enabled: is_effect_enabled(d),
        blend_mode: get_blend_mode(d, "Md  ", *b"norm"),
        opacity: (get_f64(d, "Opct", 100.0) / 100.0).clamp(0.0, 1.0),
        gradient,
    })
}

fn parse_pattern_overlay_desc(d: &DescriptorStructure) -> Option<PatternOverlayEffect> {
    let pattern = parse_pattern_from_descriptor(d)?;
    Some(PatternOverlayEffect {
        enabled: is_effect_enabled(d),
        blend_mode: get_blend_mode(d, "Md  ", *b"norm"),
        opacity: (get_f64(d, "Opct", 100.0) / 100.0).clamp(0.0, 1.0),
        pattern,
    })
}

fn parse_satin_desc(d: &DescriptorStructure) -> SatinEffect {
    SatinEffect {
        enabled: is_effect_enabled(d),
        blend_mode: get_blend_mode(d, "Md  ", *b"mul "),
        color: get_color(d, "Clr ", [0, 0, 0]),
        opacity: (get_f64(d, "Opct", 50.0) / 100.0).clamp(0.0, 1.0),
        angle: get_f64(d, "lagl", 19.0),
        distance: get_f64(d, "Dstn", 11.0).max(0.0),
        size: get_f64(d, "blur", 14.0).max(0.0),
        invert: get_bool(d, "Invr", true),
    }
}

fn parse_bevel_emboss_desc(d: &DescriptorStructure) -> BevelEmbossEffect {
    let style = match d.fields.get("bvlS") {
        Some(DescriptorField::EnumeratedDescriptor(ed)) => match ed.enum_field.as_slice() {
            b"OtrB" | b"outerBevel" => BevelStyle::OuterBevel,
            b"InrB" | b"innerBevel" => BevelStyle::InnerBevel,
            b"Embs" | b"emboss" => BevelStyle::Emboss,
            b"PlEb" | b"pillowEmboss" => BevelStyle::PillowEmboss,
            b"strokeEmboss" => BevelStyle::StrokeEmboss,
            _ => BevelStyle::InnerBevel,
        },
        _ => BevelStyle::InnerBevel,
    };
    let direction = match d.fields.get("bvlD") {
        Some(DescriptorField::EnumeratedDescriptor(ed)) => match ed.enum_field.as_slice() {
            b"Out " | b"out" => BevelDirection::Down,
            _ => BevelDirection::Up,
        },
        _ => BevelDirection::Up,
    };
    BevelEmbossEffect {
        enabled: is_effect_enabled(d),
        style,
        direction,
        depth: get_f64(d, "srgR", 100.0).clamp(1.0, 1000.0),
        size: get_f64(d, "blur", 5.0).max(0.0),
        soften: get_f64(d, "Sftn", 0.0).max(0.0),
        use_global_light: get_bool(d, "uglg", true),
        angle: get_f64(d, "lagl", 120.0),
        altitude: get_f64(d, "Lald", 30.0),
        highlight_mode: get_blend_mode(d, "hglM", *b"scrn"),
        highlight_color: get_color(d, "hglC", [255, 255, 255]),
        highlight_opacity: (get_f64(d, "hglO", 75.0) / 100.0).clamp(0.0, 1.0),
        shadow_mode: get_blend_mode(d, "sdwM", *b"mul "),
        shadow_color: get_color(d, "sdwC", [0, 0, 0]),
        shadow_opacity: (get_f64(d, "sdwO", 75.0) / 100.0).clamp(0.0, 1.0),
    }
}

fn collect_single_or_multi<'a>(
    desc: &'a DescriptorStructure,
    single_key: &str,
    multi_key: &str,
) -> Vec<&'a DescriptorStructure> {
    let mut out = Vec::new();
    // Multi-instance list supersedes single key when present and non-empty
    if let Some(DescriptorField::List(items)) = desc.fields.get(multi_key) {
        for item in items {
            if let DescriptorField::Descriptor(d) = item {
                out.push(d);
            }
        }
    }
    if out.is_empty() {
        if let Some(DescriptorField::Descriptor(d)) = desc.fields.get(single_key) {
            out.push(d);
        }
    }
    out
}

/// Parse an Object-based Effects block (`lfx2`, `lmfx`, or group-level `lfxs`).
pub(super) fn parse_lfx2_block(bytes: &[u8]) -> Option<LayerEffects> {
    if bytes.len() < 8 {
        return None;
    }
    let mut sub = PsdCursor::new(bytes);
    let _version = sub.try_read_u32().ok()?;
    let desc_version = sub.try_read_u32().ok()?;
    if desc_version != 16 {
        return None;
    }
    let desc = DescriptorStructure::read_descriptor_structure(&mut sub).ok()?;

    let master_switch = get_bool(&desc, "masterFXSwitch", true);
    let scale = get_f64(&desc, "Scl ", 100.0).max(1.0);

    let drop_shadows = collect_single_or_multi(&desc, "DrSh", "dropShadowMulti")
        .into_iter()
        .map(parse_drop_shadow_desc)
        .filter(|e| e.enabled)
        .collect();

    let inner_shadows = collect_single_or_multi(&desc, "IrSh", "innerShadowMulti")
        .into_iter()
        .map(parse_inner_shadow_desc)
        .filter(|e| e.enabled)
        .collect();

    let outer_glow = match desc.fields.get("OrGl") {
        Some(DescriptorField::Descriptor(d)) => {
            let e = parse_outer_glow_desc(d);
            if e.enabled {
                Some(e)
            } else {
                None
            }
        }
        _ => None,
    };

    let inner_glow = match desc.fields.get("IrGl") {
        Some(DescriptorField::Descriptor(d)) => {
            let e = parse_inner_glow_desc(d);
            if e.enabled {
                Some(e)
            } else {
                None
            }
        }
        _ => None,
    };

    let strokes = collect_single_or_multi(&desc, "FrFX", "frameFXMulti")
        .into_iter()
        .map(parse_stroke_desc)
        .filter(|e| e.enabled)
        .collect();

    let color_overlays = collect_single_or_multi(&desc, "SoFi", "solidFillMulti")
        .into_iter()
        .map(parse_color_overlay_desc)
        .filter(|e| e.enabled)
        .collect();

    let gradient_overlays = collect_single_or_multi(&desc, "GrFl", "gradientFillMulti")
        .into_iter()
        .filter_map(parse_gradient_overlay_desc)
        .filter(|e| e.enabled)
        .collect();

    let pattern_overlay = match desc.fields.get("patternFill") {
        Some(DescriptorField::Descriptor(d)) => parse_pattern_overlay_desc(d).filter(|e| e.enabled),
        _ => None,
    };

    let satin = match desc.fields.get("ChFX") {
        Some(DescriptorField::Descriptor(d)) => {
            let e = parse_satin_desc(d);
            if e.enabled {
                Some(e)
            } else {
                None
            }
        }
        _ => None,
    };

    let bevel_emboss = match desc.fields.get("ebbl") {
        Some(DescriptorField::Descriptor(d)) => {
            let e = parse_bevel_emboss_desc(d);
            if e.enabled {
                Some(e)
            } else {
                None
            }
        }
        _ => None,
    };

    Some(LayerEffects {
        master_switch,
        scale,
        drop_shadows,
        inner_shadows,
        outer_glow,
        inner_glow,
        strokes,
        color_overlays,
        gradient_overlays,
        pattern_overlay,
        satin,
        bevel_emboss,
    })
}

fn read_lrfx_color(cursor: &mut PsdCursor) -> Option<[u8; 3]> {
    let space = cursor.try_read_u16().ok()?;
    let c0 = cursor.try_read_u16().ok()?;
    let c1 = cursor.try_read_u16().ok()?;
    let c2 = cursor.try_read_u16().ok()?;
    let c3 = cursor.try_read_u16().ok()?;
    match space {
        0 => Some([(c0 >> 8) as u8, (c1 >> 8) as u8, (c2 >> 8) as u8]),
        2 => {
            let k = c3 as f64 / 65535.0;
            Some([
                ((c0 as f64 / 65535.0) * k * 255.0).round() as u8,
                ((c1 as f64 / 65535.0) * k * 255.0).round() as u8,
                ((c2 as f64 / 65535.0) * k * 255.0).round() as u8,
            ])
        }
        8 => {
            let v = ((1.0 - (c0 as f64 / 10000.0).clamp(0.0, 1.0)) * 255.0).round() as u8;
            Some([v, v, v])
        }
        _ => Some([(c0 >> 8) as u8, (c1 >> 8) as u8, (c2 >> 8) as u8]),
    }
}

/// Fallback parser for legacy Photoshop 5.x `lrFX` effects block (used only when `lfx2`/`lmfx`/`lfxs` is absent).
pub(super) fn parse_lrfx_block(bytes: &[u8]) -> Option<LayerEffects> {
    if bytes.len() < 4 {
        return None;
    }
    let mut cursor = PsdCursor::new(bytes);
    let _version = cursor.try_read_u16().ok()?;
    let count = cursor.try_read_u16().ok()? as usize;
    let mut fx = LayerEffects::default();

    for _ in 0..count {
        if cursor.remaining() < 12 {
            break;
        }
        let sig = cursor.try_read_4().ok()?;
        if sig != b"8BIM" {
            break;
        }
        let mut key = [0u8; 4];
        key.copy_from_slice(cursor.try_read_4().ok()?);
        let size = cursor.try_read_u32().ok()? as usize;
        let payload = cursor.try_read(size).ok()?;
        let mut sub = PsdCursor::new(payload);

        match &key {
            b"cmnS" => {
                // Common state: u32 version, u8 visible, u16 unused
                if payload.len() >= 5 {
                    fx.master_switch = payload[4] != 0;
                }
            }
            b"dsdw" | b"isdw" => {
                if let (Ok(ver), Ok(blur_raw), Ok(_intensity), Ok(angle_raw), Ok(dist_raw)) = (
                    sub.try_read_u32(),
                    sub.try_read_u32(),
                    sub.try_read_u32(),
                    sub.try_read_i32(),
                    sub.try_read_u32(),
                ) {
                    let Some(color) = read_lrfx_color(&mut sub) else {
                        continue;
                    };
                    let _bm_sig = sub.try_read_4().ok();
                    let mut bm_key = *b"mul ";
                    if let Ok(k) = sub.try_read_4() {
                        bm_key.copy_from_slice(k);
                    }
                    let enabled = sub.try_read_u8().unwrap_or(0) != 0;
                    let use_global_light = sub.try_read_u8().unwrap_or(1) != 0;
                    let opacity = sub.try_read_u8().unwrap_or(191) as f64 / 255.0;
                    let native_color = if ver >= 2 {
                        read_lrfx_color(&mut sub).unwrap_or(color)
                    } else {
                        color
                    };
                    if enabled {
                        let blur = (blur_raw as f64) / 65536.0;
                        let angle = (angle_raw as f64) / 65536.0;
                        let distance = (dist_raw as f64) / 65536.0;
                        if &key == b"dsdw" {
                            fx.drop_shadows.push(DropShadowEffect {
                                enabled: true,
                                blend_mode: bm_key,
                                color: native_color,
                                opacity,
                                use_global_light,
                                angle,
                                distance,
                                spread: 0.0,
                                size: blur,
                                layer_conceals: true,
                            });
                        } else {
                            fx.inner_shadows.push(InnerShadowEffect {
                                enabled: true,
                                blend_mode: bm_key,
                                color: native_color,
                                opacity,
                                use_global_light,
                                angle,
                                distance,
                                choke: 0.0,
                                size: blur,
                            });
                        }
                    }
                }
            }
            b"oglw" | b"iglw" => {
                if let (Ok(ver), Ok(blur_raw), Ok(_intensity)) =
                    (sub.try_read_u32(), sub.try_read_u32(), sub.try_read_u32())
                {
                    let Some(color) = read_lrfx_color(&mut sub) else {
                        continue;
                    };
                    let _bm_sig = sub.try_read_4().ok();
                    let mut bm_key = *b"scrn";
                    if let Ok(k) = sub.try_read_4() {
                        bm_key.copy_from_slice(k);
                    }
                    let enabled = sub.try_read_u8().unwrap_or(0) != 0;
                    let opacity = sub.try_read_u8().unwrap_or(191) as f64 / 255.0;
                    let mut from_center = false;
                    let mut native_color = color;
                    if ver >= 2 {
                        if &key == b"iglw" {
                            from_center = sub.try_read_u8().unwrap_or(0) != 0;
                        }
                        native_color = read_lrfx_color(&mut sub).unwrap_or(color);
                    }
                    if enabled {
                        let size = (blur_raw as f64) / 65536.0;
                        if &key == b"oglw" {
                            fx.outer_glow = Some(OuterGlowEffect {
                                enabled: true,
                                blend_mode: bm_key,
                                color: native_color,
                                gradient: None,
                                opacity,
                                spread: 0.0,
                                size,
                                range: 50.0,
                                technique_precise: false,
                            });
                        } else {
                            fx.inner_glow = Some(InnerGlowEffect {
                                enabled: true,
                                blend_mode: bm_key,
                                color: native_color,
                                gradient: None,
                                opacity,
                                choke: 0.0,
                                size,
                                from_center,
                                range: 50.0,
                                technique_precise: false,
                            });
                        }
                    }
                }
            }
            b"sofi" => {
                if let Ok(_ver) = sub.try_read_u32() {
                    let mut bm_key = *b"norm";
                    if let Ok(k) = sub.try_read_4() {
                        bm_key.copy_from_slice(k);
                    }
                    let Some(color) = read_lrfx_color(&mut sub) else {
                        continue;
                    };
                    let opacity = sub.try_read_u8().unwrap_or(255) as f64 / 255.0;
                    let enabled = sub.try_read_u8().unwrap_or(0) != 0;
                    let native_color = read_lrfx_color(&mut sub).unwrap_or(color);
                    if enabled {
                        fx.color_overlays.push(ColorOverlayEffect {
                            enabled: true,
                            blend_mode: bm_key,
                            color: native_color,
                            opacity,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    if fx.has_any_enabled() {
        Some(fx)
    } else {
        None
    }
}

/// Cap initial RLE output preallocation to avoid OOM on malformed pattern headers.
const MAX_RLE_PREALLOC_BYTES: usize = 64 * 1024 * 1024;

/// Decompress Photoshop PackBits RLE for a single channel with 16-bit scanline lengths.
fn decompress_rle_channel(data: &[u8], height: usize, expected_len: usize) -> Vec<u8> {
    let table_bytes = height.saturating_mul(2);
    if data.len() < table_bytes {
        return Vec::new();
    }
    let payload_len = data.len() - table_bytes;
    let prealloc = expected_len
        .min(payload_len.saturating_mul(64))
        .min(MAX_RLE_PREALLOC_BYTES);
    let mut out = Vec::with_capacity(prealloc);
    let mut pos = table_bytes;
    for row in 0..height {
        let row_len = u16::from_be_bytes([data[row * 2], data[row * 2 + 1]]) as usize;
        let row_end = pos.saturating_add(row_len).min(data.len());
        let mut p = pos;
        while p < row_end {
            let header = data[p] as i8;
            p += 1;
            if header >= 0 {
                let count = header as usize + 1;
                let end = p.saturating_add(count).min(row_end);
                out.extend_from_slice(&data[p..end]);
                p = end;
            } else if header != -128 {
                let count = (1 - header as i32) as usize;
                if p < row_end {
                    let byte = data[p];
                    p += 1;
                    out.resize(out.len().saturating_add(count), byte);
                }
            }
        }
        pos = row_end;
    }
    out
}

fn channel_bytes_to_u8(raw: &[u8], depth: u16, pixel_count: usize) -> Vec<u8> {
    match depth {
        8 => {
            let mut out = vec![0u8; pixel_count];
            let n = raw.len().min(pixel_count);
            out[..n].copy_from_slice(&raw[..n]);
            out
        }
        16 => {
            let mut out = vec![0u8; pixel_count];
            for i in 0..pixel_count {
                let off = i * 2;
                if off + 1 < raw.len() {
                    let v16 = u16::from_be_bytes([raw[off], raw[off + 1]]);
                    out[i] = ((v16 as u32 * 255 + 32767) / 65535) as u8;
                }
            }
            out
        }
        32 => {
            let mut out = vec![0u8; pixel_count];
            for i in 0..pixel_count {
                let off = i * 4;
                if off + 3 < raw.len() {
                    let f =
                        f32::from_be_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]]);
                    let c = f.clamp(0.0, 1.0);
                    let s = if c <= 0.003_130_8 {
                        c * 12.92
                    } else {
                        1.055 * c.powf(1.0 / 2.4) - 0.055
                    };
                    out[i] = (s.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            out
        }
        1 => {
            let mut out = vec![0u8; pixel_count];
            for i in 0..pixel_count {
                let b = raw.get(i / 8).copied().unwrap_or(0);
                let bit = (b >> (7 - (i % 8))) & 1;
                out[i] = if bit != 0 { 0 } else { 255 };
            }
            out
        }
        _ => vec![0u8; pixel_count],
    }
}

/// Parse a section-level `Patt` / `Pat2` / `Pat3` tagged block into decoded `PatternData` entries.
pub(super) fn parse_patt_block(bytes: &[u8]) -> Vec<PatternData> {
    let mut patterns = Vec::new();
    let mut sp = 0usize;

    while sp + 4 <= bytes.len() {
        let plen =
            u32::from_be_bytes([bytes[sp], bytes[sp + 1], bytes[sp + 2], bytes[sp + 3]]) as usize;
        sp += 4;
        if plen == 0 || sp + plen > bytes.len() {
            break;
        }
        let pend = sp + plen;
        if let Some(pat) = parse_single_pattern(&bytes[sp..pend]) {
            patterns.push(pat);
        }
        sp = pend;
        let rem = sp % 4;
        if rem != 0 {
            sp = sp.saturating_add(4 - rem);
        }
    }

    patterns
}

fn parse_single_pattern(sub: &[u8]) -> Option<PatternData> {
    let mut cursor = PsdCursor::new(sub);
    let version = cursor.try_read_u32().ok()?;
    if version != 1 {
        return None;
    }
    let image_mode = cursor.try_read_u32().ok()?;
    let height = cursor.try_read_u16().ok()? as u32;
    let width = cursor.try_read_u16().ok()? as u32;
    if width == 0 || height == 0 {
        return None;
    }
    let name = cursor
        .try_read_unicode_string_padding(1)
        .ok()?
        .trim_end_matches('\0')
        .to_string();
    let id_len = cursor.try_read_u8().ok()? as usize;
    let id_bytes = cursor.try_read(id_len).ok()?;
    let id = String::from_utf8_lossy(id_bytes)
        .trim_end_matches('\0')
        .to_string();

    // Indexed color mode (2) embeds a 768-byte RGB color table (+ optional 4-byte count/transparency)
    let mut palette: Option<[u8; 768]> = None;
    if image_mode == 2 {
        let pal_bytes = cursor.try_read(768).ok()?;
        let mut pal = [0u8; 768];
        pal.copy_from_slice(pal_bytes);
        palette = Some(pal);
        // Check if 4 extra bytes (valid colors + transparent index) precede VirtualMemoryArrayList version (3)
        if cursor.remaining() >= 8 {
            if let Ok(peek) = cursor.try_peek_u32() {
                if peek != 3 {
                    let _ = cursor.try_read_u32();
                }
            }
        }
    }

    // Virtual Memory Array List header
    let vma_ver = cursor.try_read_u32().ok()?;
    if vma_ver != 3 {
        return None;
    }
    let _vma_len = cursor.try_read_u32().ok()?;
    let _vma_top = cursor.try_read_i32().ok()?;
    let _vma_left = cursor.try_read_i32().ok()?;
    let _vma_bottom = cursor.try_read_i32().ok()?;
    let _vma_right = cursor.try_read_i32().ok()?;
    let num_channels = cursor.try_read_u32().ok()? as usize;
    if num_channels > 64 {
        return None;
    }

    let pixel_count = (width as usize).checked_mul(height as usize)?;
    let total_slots = num_channels + 2; // color channels + user mask + sheet transparency
    let mut slot_planes: Vec<Option<Vec<u8>>> = vec![None; total_slots];

    for slot in 0..total_slots {
        if cursor.remaining() < 4 {
            break;
        }
        let is_written = cursor.try_read_u32().ok()?;
        if is_written == 0 {
            continue;
        }
        if cursor.remaining() < 4 {
            break;
        }
        let ch_len = cursor.try_read_u32().ok()? as usize;
        if ch_len == 0 || ch_len > cursor.remaining() as usize {
            break;
        }
        let ch_slice = cursor.try_read(ch_len).ok()?;
        if ch_slice.len() < 23 {
            continue;
        }
        let _depth1 = u32::from_be_bytes([ch_slice[0], ch_slice[1], ch_slice[2], ch_slice[3]]);
        let ct = i32::from_be_bytes([ch_slice[4], ch_slice[5], ch_slice[6], ch_slice[7]]);
        let cl = i32::from_be_bytes([ch_slice[8], ch_slice[9], ch_slice[10], ch_slice[11]]);
        let cb = i32::from_be_bytes([ch_slice[12], ch_slice[13], ch_slice[14], ch_slice[15]]);
        let cr = i32::from_be_bytes([ch_slice[16], ch_slice[17], ch_slice[18], ch_slice[19]]);
        let depth2 = u16::from_be_bytes([ch_slice[20], ch_slice[21]]);
        let compression = ch_slice[22];
        let payload = &ch_slice[23..];

        let ch_w = (cr as i64 - cl as i64).max(0) as usize;
        let ch_h = (cb as i64 - ct as i64).max(0) as usize;
        let ch_pixels = ch_w.saturating_mul(ch_h);
        if ch_pixels == 0 {
            continue;
        }
        let row_bytes = match depth2 {
            1 => (ch_w + 7) / 8,
            8 => ch_w,
            16 => ch_w * 2,
            32 => ch_w * 4,
            _ => ch_w,
        };
        let expected_bytes = row_bytes.saturating_mul(ch_h);
        let decoded_raw = if compression == 1 {
            decompress_rle_channel(payload, ch_h, expected_bytes)
        } else {
            payload.to_vec()
        };
        let plane_u8 = channel_bytes_to_u8(&decoded_raw, depth2, ch_pixels);

        // Place channel plane into pattern (0..width, 0..height)
        if cl == 0 && ct == 0 && ch_w == width as usize && ch_h == height as usize {
            slot_planes[slot] = Some(plane_u8);
        } else {
            let mut full = vec![0u8; pixel_count];
            for y in 0..ch_h {
                let dy = ct + y as i32;
                if dy < 0 || dy >= height as i32 {
                    continue;
                }
                for x in 0..ch_w {
                    let dx = cl + x as i32;
                    if dx < 0 || dx >= width as i32 {
                        continue;
                    }
                    full[dy as usize * width as usize + dx as usize] = plane_u8[y * ch_w + x];
                }
            }
            slot_planes[slot] = Some(full);
        }
    }

    let alpha_plane = slot_planes.get(num_channels + 1).and_then(|o| o.as_deref());

    let mut rgba = vec![0u8; pixel_count.checked_mul(4)?];
    match image_mode {
        3 => {
            // RGB
            let r = slot_planes.get(0).and_then(|o| o.as_deref())?;
            let g = slot_planes.get(1).and_then(|o| o.as_deref()).unwrap_or(r);
            let b = slot_planes.get(2).and_then(|o| o.as_deref()).unwrap_or(r);
            for i in 0..pixel_count {
                rgba[i * 4] = r[i];
                rgba[i * 4 + 1] = g[i];
                rgba[i * 4 + 2] = b[i];
                rgba[i * 4 + 3] = alpha_plane.map_or(255, |a| a[i]);
            }
        }
        0 | 1 | 8 => {
            // Bitmap / Grayscale / Duotone
            let g = slot_planes.get(0).and_then(|o| o.as_deref())?;
            for i in 0..pixel_count {
                rgba[i * 4] = g[i];
                rgba[i * 4 + 1] = g[i];
                rgba[i * 4 + 2] = g[i];
                rgba[i * 4 + 3] = alpha_plane.map_or(255, |a| a[i]);
            }
        }
        2 => {
            // Indexed
            let idx_plane = slot_planes.get(0).and_then(|o| o.as_deref())?;
            let pal = palette?;
            for i in 0..pixel_count {
                let idx = idx_plane[i] as usize;
                rgba[i * 4] = pal[idx];
                rgba[i * 4 + 1] = pal[256 + idx];
                rgba[i * 4 + 2] = pal[512 + idx];
                rgba[i * 4 + 3] = alpha_plane.map_or(255, |a| a[i]);
            }
        }
        4 => {
            // CMYK (Photoshop inverted: 255 = 0% ink)
            let c = slot_planes.get(0).and_then(|o| o.as_deref())?;
            let m = slot_planes.get(1).and_then(|o| o.as_deref())?;
            let y = slot_planes.get(2).and_then(|o| o.as_deref())?;
            let k = slot_planes.get(3).and_then(|o| o.as_deref())?;
            for i in 0..pixel_count {
                let kf = k[i] as f64 / 255.0;
                rgba[i * 4] = (c[i] as f64 * kf).round().clamp(0.0, 255.0) as u8;
                rgba[i * 4 + 1] = (m[i] as f64 * kf).round().clamp(0.0, 255.0) as u8;
                rgba[i * 4 + 2] = (y[i] as f64 * kf).round().clamp(0.0, 255.0) as u8;
                rgba[i * 4 + 3] = alpha_plane.map_or(255, |a| a[i]);
            }
        }
        9 => {
            // Lab
            let l_ch = slot_planes.get(0).and_then(|o| o.as_deref())?;
            let a_ch = slot_planes.get(1).and_then(|o| o.as_deref())?;
            let b_ch = slot_planes.get(2).and_then(|o| o.as_deref())?;
            for i in 0..pixel_count {
                let l = l_ch[i] as f32 * (100.0 / 255.0);
                let a = a_ch[i] as f32 - 128.0;
                let b = b_ch[i] as f32 - 128.0;
                let [r, g, bl] = lab_d50_to_srgb_u8(l, a, b);
                rgba[i * 4] = r;
                rgba[i * 4 + 1] = g;
                rgba[i * 4 + 2] = bl;
                rgba[i * 4 + 3] = alpha_plane.map_or(255, |ap| ap[i]);
            }
        }
        7 => {
            // Multichannel: map first 3 written channels directly as RGB (matching Photoshop's
            // Multichannel pattern projection onto RGB documents), or grayscale if fewer than 3.
            let c0 = slot_planes.get(0).and_then(|o| o.as_deref())?;
            let c1 = slot_planes.get(1).and_then(|o| o.as_deref());
            let c2 = slot_planes.get(2).and_then(|o| o.as_deref());
            match (c1, c2) {
                (Some(g), Some(b)) => {
                    for i in 0..pixel_count {
                        rgba[i * 4] = c0[i];
                        rgba[i * 4 + 1] = g[i];
                        rgba[i * 4 + 2] = b[i];
                        rgba[i * 4 + 3] = alpha_plane.map_or(255, |a| a[i]);
                    }
                }
                _ => {
                    for i in 0..pixel_count {
                        rgba[i * 4] = c0[i];
                        rgba[i * 4 + 1] = c0[i];
                        rgba[i * 4 + 2] = c0[i];
                        rgba[i * 4 + 3] = alpha_plane.map_or(255, |a| a[i]);
                    }
                }
            }
        }
        _ => return None,
    }

    Some(PatternData {
        id,
        name,
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_unicode_str(buf: &mut Vec<u8>, s: &str) {
        let units: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
        buf.extend_from_slice(&(units.len() as u32).to_be_bytes());
        for u in units {
            buf.extend_from_slice(&u.to_be_bytes());
        }
    }

    fn push_key4(buf: &mut Vec<u8>, k: &[u8; 4]) {
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(k);
    }

    #[test]
    fn parse_lfx2_solid_overlay_and_master_switch() {
        let mut b = Vec::new();
        b.extend_from_slice(&0u32.to_be_bytes()); // lfx2 version
        b.extend_from_slice(&16u32.to_be_bytes()); // descriptor version
        push_unicode_str(&mut b, "");
        push_key4(&mut b, b"Lefx");
        b.extend_from_slice(&2u32.to_be_bytes()); // 2 fields: masterFXSwitch + SoFi

        // masterFXSwitch = true
        let key_m = b"masterFXSwitch";
        b.extend_from_slice(&(key_m.len() as u32).to_be_bytes());
        b.extend_from_slice(key_m);
        b.extend_from_slice(b"bool");
        b.push(1);

        // SoFi descriptor
        push_key4(&mut b, b"SoFi");
        b.extend_from_slice(b"Objc");
        push_unicode_str(&mut b, "");
        push_key4(&mut b, b"SoFi");
        b.extend_from_slice(&4u32.to_be_bytes()); // enab, Md  , Opct, Clr

        push_key4(&mut b, b"enab");
        b.extend_from_slice(b"bool");
        b.push(1);

        push_key4(&mut b, b"Md  ");
        b.extend_from_slice(b"enum");
        push_key4(&mut b, b"BlnM");
        push_key4(&mut b, b"Mltp");

        push_key4(&mut b, b"Opct");
        b.extend_from_slice(b"UntF");
        b.extend_from_slice(b"#Prc");
        b.extend_from_slice(&50.0f64.to_be_bytes());

        push_key4(&mut b, b"Clr ");
        b.extend_from_slice(b"Objc");
        push_unicode_str(&mut b, "");
        push_key4(&mut b, b"RGBC");
        b.extend_from_slice(&3u32.to_be_bytes());
        push_key4(&mut b, b"Rd  ");
        b.extend_from_slice(b"doub");
        b.extend_from_slice(&12.0f64.to_be_bytes());
        push_key4(&mut b, b"Grn ");
        b.extend_from_slice(b"doub");
        b.extend_from_slice(&34.0f64.to_be_bytes());
        push_key4(&mut b, b"Bl  ");
        b.extend_from_slice(b"doub");
        b.extend_from_slice(&56.0f64.to_be_bytes());

        let fx = parse_lfx2_block(&b).expect("should parse synthetic lfx2");
        assert!(fx.master_switch);
        assert!(fx.has_any_enabled());
        assert_eq!(fx.color_overlays.len(), 1);
        assert_eq!(fx.color_overlays[0].blend_mode, *b"mul ");
        assert_eq!(fx.color_overlays[0].color, [12, 34, 56]);
        assert!((fx.color_overlays[0].opacity - 0.5).abs() < 1e-6);
    }

    #[test]
    fn parse_patt_block_rgb_with_alpha() {
        let mut pat = Vec::new();
        pat.extend_from_slice(&1u32.to_be_bytes()); // version 1
        pat.extend_from_slice(&3u32.to_be_bytes()); // RGB mode
        pat.extend_from_slice(&1u16.to_be_bytes()); // height = 1
        pat.extend_from_slice(&2u16.to_be_bytes()); // width = 2
        push_unicode_str(&mut pat, "TestPat");
        let id = b"pat-uuid-1";
        pat.push(id.len() as u8);
        pat.extend_from_slice(id);

        // Virtual Memory Array List header (v3, 3 channels -> total_slots = 5; slot 4 is sheet alpha)
        pat.extend_from_slice(&3u32.to_be_bytes());
        pat.extend_from_slice(&0u32.to_be_bytes()); // vma_len placeholder
        pat.extend_from_slice(&0i32.to_be_bytes()); // top
        pat.extend_from_slice(&0i32.to_be_bytes()); // left
        pat.extend_from_slice(&1i32.to_be_bytes()); // bottom
        pat.extend_from_slice(&2i32.to_be_bytes()); // right
        pat.extend_from_slice(&3u32.to_be_bytes()); // num_channels = 3

        let push_ch = |buf: &mut Vec<u8>, bytes: &[u8; 2]| {
            buf.extend_from_slice(&1u32.to_be_bytes()); // written
            buf.extend_from_slice(&25u32.to_be_bytes()); // 23 header + 2 pixels
            buf.extend_from_slice(&8u32.to_be_bytes()); // depth1
            buf.extend_from_slice(&0i32.to_be_bytes());
            buf.extend_from_slice(&0i32.to_be_bytes());
            buf.extend_from_slice(&1i32.to_be_bytes());
            buf.extend_from_slice(&2i32.to_be_bytes());
            buf.extend_from_slice(&8u16.to_be_bytes()); // depth2
            buf.push(0); // raw compression
            buf.extend_from_slice(bytes);
        };

        push_ch(&mut pat, &[10, 20]); // R
        push_ch(&mut pat, &[30, 40]); // G
        push_ch(&mut pat, &[50, 60]); // B
        pat.extend_from_slice(&0u32.to_be_bytes()); // slot 3 user mask = not written
        push_ch(&mut pat, &[255, 128]); // slot 4 sheet alpha

        let mut block = Vec::new();
        block.extend_from_slice(&(pat.len() as u32).to_be_bytes());
        block.extend_from_slice(&pat);

        let parsed = parse_patt_block(&block);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "pat-uuid-1");
        assert_eq!(parsed[0].width, 2);
        assert_eq!(parsed[0].height, 1);
        assert_eq!(parsed[0].rgba, vec![10, 30, 50, 255, 20, 40, 60, 128]);
    }
}
