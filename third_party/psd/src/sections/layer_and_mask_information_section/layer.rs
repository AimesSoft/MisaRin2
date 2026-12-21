use std::collections::HashMap;
use std::ops::{Deref, Range};

use thiserror::Error;

use crate::psd_channel::IntoRgba;
use crate::psd_channel::PsdChannelCompression;
use crate::psd_channel::PsdChannelError;
use crate::psd_channel::PsdChannelKind;
use crate::sections::image_data_section::ChannelBytes;
use crate::sections::layer_and_mask_information_section::adjustment::{
    AdjustmentLayerData, ArtboardData,
};
use crate::sections::layer_and_mask_information_section::effects::{
    LayerEffects, PatternFillData,
};

/// Parsed Layer Mask / Adjustment Layer Data (Photoshop spec).
#[derive(Debug, Clone)]
pub struct LayerMaskData {
    /// Mask bounding rectangle top (inclusive).
    pub top: i32,
    /// Mask bounding rectangle left (inclusive).
    pub left: i32,
    /// Mask bounding rectangle bottom (exclusive).
    pub bottom: i32,
    /// Mask bounding rectangle right (exclusive).
    pub right: i32,
    /// Default color outside the mask rectangle (0 or 255).
    pub default_color: u8,
    /// Raw mask flags byte:
    /// - bit 0 (`0x01`): position relative to layer
    /// - bit 1 (`0x02`): layer mask disabled
    /// - bit 2 (`0x04`): invert layer mask when blending
    /// - bit 3 (`0x08`): mask came from rendering other data (e.g. vector mask / combined)
    /// - bit 4 (`0x10`): user and/or vector masks have parameters applied
    pub flags: u8,
    /// Real user mask flags (present when channel `-3` / extended real mask data exists).
    pub real_flags: Option<u8>,
    /// Real user mask default color outside `real_rect` (0 or 255).
    pub real_default_color: Option<u8>,
    /// Real user mask bounding rectangle `(top, left, bottom, right)` for channel `-3`.
    pub real_rect: Option<(i32, i32, i32, i32)>,
    /// User mask density (`0..=255`, default `255`).
    pub user_mask_density: Option<u8>,
    /// User mask feather radius in pixels.
    pub user_mask_feather: Option<f64>,
    /// Vector mask density (`0..=255`, default `255`).
    pub vector_mask_density: Option<u8>,
    /// Vector mask feather radius in pixels.
    pub vector_mask_feather: Option<f64>,
}

impl LayerMaskData {
    /// Mask rectangle width in pixels.
    pub fn width(&self) -> u32 {
        (self.right as i64 - self.left as i64).max(0) as u32
    }

    /// Mask rectangle height in pixels.
    pub fn height(&self) -> u32 {
        (self.bottom as i64 - self.top as i64).max(0) as u32
    }

    /// Whether mask position is relative to the layer.
    pub fn is_relative(&self) -> bool {
        (self.flags & 0x01) != 0
    }

    /// Whether the layer mask is disabled.
    pub fn is_disabled(&self) -> bool {
        (self.flags & 0x02) != 0
    }

    /// Whether the layer mask is inverted.
    pub fn is_inverted(&self) -> bool {
        (self.flags & 0x04) != 0
    }

    /// Whether the mask came from rendering other data (e.g. vector mask or combined mask).
    pub fn is_from_rendering_other_data(&self) -> bool {
        (self.flags & 0x08) != 0
    }

    /// Whether mask parameters (density/feather) were recorded.
    pub fn has_parameters(&self) -> bool {
        (self.flags & 0x10) != 0
    }

    /// Whether the real user mask (`-3`) is disabled.
    pub fn is_real_disabled(&self) -> bool {
        self.real_flags.map_or(false, |f| (f & 0x02) != 0)
    }

    /// Whether the real user mask (`-3`) is inverted.
    pub fn is_real_inverted(&self) -> bool {
        self.real_flags.map_or(false, |f| (f & 0x04) != 0)
    }
}

/// Raw color-space representation of a Photoshop gradient stop (`GdFl`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GradientStopColor {
    /// RGB values in `0.0..=255.0` (linear RGB in 32-bit float documents).
    Rgb([f64; 3]),
    /// CMYK ink percentages in `0.0..=100.0`.
    Cmyk([f64; 4]),
    /// CIE L*a*b*: L in `0.0..=100.0`, a/b in `-128.0..=127.0`.
    Lab([f64; 3]),
    /// Grayscale black ink percentage in `0.0..=100.0` (`0` = white, `100` = black).
    Gray(f64),
}

/// A color stop in a Photoshop gradient fill (`GdFl`).
#[derive(Debug, Clone)]
pub struct GradientColorStop {
    /// 8-bit sRGB color of this stop.
    pub color: [u8; 3],
    /// Raw color in the stop's native descriptor color space for accurate interpolation.
    pub raw_color: GradientStopColor,
    /// Normalized stop location in `0.0..=1.0`.
    pub location: f64,
    /// Midpoint percentage in `0.0..=100.0` (default `50.0`).
    pub midpoint: f64,
}

/// An opacity stop in a Photoshop gradient fill (`GdFl`).
#[derive(Debug, Clone)]
pub struct GradientOpacityStop {
    /// Opacity in `0.0..=1.0`.
    pub opacity: f64,
    /// Normalized stop location in `0.0..=1.0`.
    pub location: f64,
    /// Midpoint percentage in `0.0..=100.0` (default `50.0`).
    pub midpoint: f64,
}

/// Parsed Gradient Fill (`GdFl`) descriptor metadata.
#[derive(Debug, Clone)]
pub struct GradientFillData {
    /// Gradient type key (`b"Lnr "`, `b"Rdl "`, `b"Angl"`, `b"Rflc"`, `b"Dmnd"`).
    pub gradient_type: [u8; 4],
    /// Gradient angle in degrees (default `90.0`).
    pub angle: f64,
    /// Gradient scale percentage (default `100.0`).
    pub scale: f64,
    /// Whether the gradient is reversed (`Rvrs`).
    pub reverse: bool,
    /// Whether the gradient is aligned with the layer (`Algn`).
    pub align_with_layer: bool,
    /// Horizontal offset percentage (`Ofst.Hrzn`).
    pub offset_x: f64,
    /// Vertical offset percentage (`Ofst.Vrtc`).
    pub offset_y: f64,
    /// Color stops sorted by location.
    pub color_stops: Vec<GradientColorStop>,
    /// Opacity stops sorted by location.
    pub opacity_stops: Vec<GradientOpacityStop>,
}

/// A single cubic Bezier knot in a Photoshop vector mask subpath (normalized `[0..1]` coords).
#[derive(Debug, Clone, Copy)]
pub struct VectorBezierKnot {
    /// Incoming control point `(x, y)` in normalized document coordinates.
    pub ctrl_in: (f64, f64),
    /// Anchor point `(x, y)` in normalized document coordinates.
    pub anchor: (f64, f64),
    /// Outgoing control point `(x, y)` in normalized document coordinates.
    pub ctrl_out: (f64, f64),
}

/// A subpath inside a Photoshop `vmsk`/`vsms` vector mask.
#[derive(Debug, Clone)]
pub struct VectorSubpath {
    /// Whether the subpath is closed.
    pub closed: bool,
    /// Boolean operation (`0`=Xor/Exclude, `1`=Combine/Union, `2`=Subtract, `3`=Intersect, `-1`=Combine).
    pub operation: i16,
    /// Ordered cubic Bezier knots along the subpath.
    pub knots: Vec<VectorBezierKnot>,
}

/// Parsed Photoshop `vmsk`/`vsms` vector mask path records.
#[derive(Debug, Clone)]
pub struct VectorMaskData {
    /// Whether the vector mask is inverted (`flags & 0x01`).
    pub invert: bool,
    /// Whether the vector mask is disabled (`flags & 0x04`).
    pub disabled: bool,
    /// Initial fill rule (`0` = outside transparent, `1` = initial all-filled).
    pub initial_fill_rule: u16,
    /// Ordered vector subpaths.
    pub subpaths: Vec<VectorSubpath>,
}

/// A node in the ordered PSD layer tree (top-to-bottom order, matching Photoshop Layers panel).
#[derive(Debug, Clone)]
pub enum PsdNode {
    /// A leaf layer (index into `Psd::layers()`).
    Layer(usize),
    /// A layer group containing ordered child nodes (top-to-bottom).
    Group {
        /// Group ID (key into `Psd::groups()`).
        group_id: u32,
        /// Ordered child nodes inside this group (top-to-bottom).
        children: Vec<PsdNode>,
    },
}

/// Information about a layer in a PSD/PSB file.
#[derive(Debug, Clone)]
pub struct LayerProperties {
    /// The name of this layer
    pub(crate) name: String,
    /// The position of the top of the layer (inclusive, Photoshop half-open [top, bottom))
    pub(crate) layer_top: i32,
    /// The position of the left of the layer (inclusive, Photoshop half-open [left, right))
    pub(crate) layer_left: i32,
    /// The position of the bottom of the layer (exclusive, Photoshop half-open [top, bottom))
    pub(crate) layer_bottom: i32,
    /// The position of the right of the layer (exclusive, Photoshop half-open [left, right))
    pub(crate) layer_right: i32,
    /// If true, the layer is marked as visible
    pub(crate) visible: bool,
    /// The opacity of the layer
    pub(crate) opacity: u8,
    /// Fill opacity of the layer (`iOpa`, 0..=255, default 255)
    pub(crate) fill_opacity: u8,
    /// Knockout setting (`knko`, 0=None, 1=Shallow, 2=Deep)
    pub(crate) knockout: u8,
    /// Blend clipped layers as group (`clbl`, default true)
    pub(crate) blend_clipped_elements: bool,
    /// Blend interior effects as group (`infx`, default false)
    pub(crate) blend_interior_effects_as_group: bool,
    /// Layer mask hides effects (`lmgm`, default false)
    pub(crate) layer_mask_hides_effects: bool,
    /// Vector mask hides effects (`vmgm`, default false)
    pub(crate) vector_mask_hides_effects: bool,
    /// Whether layer transparency is protected (flags bit 0; true on locked Background)
    pub(crate) transparency_protected: bool,
    /// If true, the layer is clipping mask
    pub(crate) clipping_mask: bool,
    /// The width of the PSD
    pub(crate) psd_width: u32,
    /// The height of the PSD
    pub(crate) psd_height: u32,
    /// Blending mode of the layer
    pub(crate) blend_mode: BlendMode,
    /// If layer is nested, contains parent group ID, otherwise `None`
    pub(crate) group_id: Option<u32>,
    /// Optional layer mask metadata
    pub(crate) mask_data: Option<LayerMaskData>,
    /// Optional solid color fill (`SoCo`) converted to 8-bit RGB
    pub(crate) solid_color: Option<[u8; 3]>,
    /// Optional gradient fill (`GdFl`) descriptor
    pub(crate) gradient_fill: Option<GradientFillData>,
    /// Optional pattern fill (`PtFl`) descriptor
    pub(crate) pattern_fill: Option<PatternFillData>,
    /// Whether a vector mask (`vmsk`/`vsms`) tagged block is present
    pub(crate) has_vector_mask: bool,
    /// Whether the vector mask is disabled (vmsk flags bit 1)
    pub(crate) vector_mask_disabled: bool,
    /// Whether the vector mask is inverted (vmsk flags bit 0)
    pub(crate) vector_mask_invert: bool,
    /// Parsed vector mask path data (`vmsk`/`vsms`)
    pub(crate) vector_mask: Option<VectorMaskData>,
    /// Optional parsed adjustment layer payload (`nvrt`/`thrs`/`post`/`brit`/`CgEd`/`expA`/`levl`/`curv`/`hue2`/`blnc`/`blwh`/`mixr`/`phfl`/`vibA`/`grdm`/`selc`)
    pub(crate) adjustment: Option<AdjustmentLayerData>,
    /// Optional parsed artboard metadata (`artb`/`artd`/`abdd`)
    pub(crate) artboard: Option<ArtboardData>,
    /// Optional parsed layer/group effects (`lfx2`/`lmfx`/`lfxs`/`lrFX`)
    pub(crate) effects: Option<LayerEffects>,
    /// Whether this layer carries CS6+ vector shape stroke/content blocks (`vstk` / `vscg`).
    pub(crate) has_vector_shape_content: bool,
    /// Optional layer reference point (`fxrp`) in document coordinates `(x, y)`
    pub(crate) reference_point: Option<(f64, f64)>,
}

impl LayerProperties {
    /// Construct `LayerProperties` from a parsed `LayerRecord`.
    pub fn from_layer_record(
        name: String,
        layer_record: &LayerRecord,
        psd_width: u32,
        psd_height: u32,
        group_id: Option<u32>,
    ) -> Self {
        let resolved_blend = layer_record
            .divider_blend_mode
            .unwrap_or(layer_record.blend_mode);
        LayerProperties {
            name,
            layer_top: layer_record.top,
            layer_left: layer_record.left,
            layer_bottom: layer_record.bottom,
            layer_right: layer_record.right,
            opacity: layer_record.opacity,
            fill_opacity: layer_record.fill_opacity,
            knockout: layer_record.knockout,
            blend_clipped_elements: layer_record.blend_clipped_elements,
            blend_interior_effects_as_group: layer_record.blend_interior_effects_as_group,
            layer_mask_hides_effects: layer_record.layer_mask_hides_effects,
            vector_mask_hides_effects: layer_record.vector_mask_hides_effects,
            transparency_protected: layer_record.transparency_protected,
            clipping_mask: layer_record.clipping_base,
            visible: layer_record.visible,
            blend_mode: resolved_blend,
            psd_width,
            psd_height,
            group_id,
            mask_data: layer_record.mask_data.clone(),
            solid_color: layer_record.solid_color,
            gradient_fill: layer_record.gradient_fill.clone(),
            pattern_fill: layer_record.pattern_fill.clone(),
            has_vector_mask: layer_record.has_vector_mask,
            vector_mask_disabled: layer_record.vector_mask_disabled,
            vector_mask_invert: layer_record.vector_mask_invert,
            vector_mask: layer_record.vector_mask.clone(),
            adjustment: layer_record.adjustment.clone(),
            artboard: layer_record.artboard.clone(),
            effects: layer_record.effects.clone(),
            has_vector_shape_content: layer_record.has_vector_shape_content,
            reference_point: layer_record.reference_point,
        }
    }

    /// Get the name of the layer
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The width of the layer in pixels (half-open `[left, right)`).
    pub fn width(&self) -> u32 {
        (self.layer_right as i64 - self.layer_left as i64).max(0) as u32
    }

    /// The height of the layer in pixels (half-open `[top, bottom)`).
    pub fn height(&self) -> u32 {
        (self.layer_bottom as i64 - self.layer_top as i64).max(0) as u32
    }

    /// If true, the layer is marked as visible
    pub fn visible(&self) -> bool {
        self.visible
    }

    /// The position of the top of the layer
    pub fn layer_top(&self) -> i32 {
        self.layer_top
    }

    /// The position of the left of the layer
    pub fn layer_left(&self) -> i32 {
        self.layer_left
    }

    /// The position of the bottom of the layer (exclusive)
    pub fn layer_bottom(&self) -> i32 {
        self.layer_bottom
    }

    /// The position of the right of the layer (exclusive)
    pub fn layer_right(&self) -> i32 {
        self.layer_right
    }

    /// The opacity of the layer
    pub fn opacity(&self) -> u8 {
        self.opacity
    }

    /// The fill opacity of the layer (`iOpa`, `0..=255`, default `255`).
    pub fn fill_opacity(&self) -> u8 {
        self.fill_opacity
    }

    /// Knockout setting (`knko`: `0` = None, `1` = Shallow, `2` = Deep).
    pub fn knockout(&self) -> u8 {
        self.knockout
    }

    /// Whether clipped layers are blended as a group (`clbl`, default `true`).
    pub fn blend_clipped_elements(&self) -> bool {
        self.blend_clipped_elements
    }

    /// Whether interior effects are blended as a group (`infx`, default `false`).
    pub fn blend_interior_effects_as_group(&self) -> bool {
        self.blend_interior_effects_as_group
    }

    /// Whether the raster layer mask hides layer effects (`lmgm`, default `false`).
    pub fn layer_mask_hides_effects(&self) -> bool {
        self.layer_mask_hides_effects
    }

    /// Whether the vector mask hides layer effects (`vmgm`, default `false`).
    pub fn vector_mask_hides_effects(&self) -> bool {
        self.vector_mask_hides_effects
    }

    /// Whether transparency is protected (flags bit 0; true on locked Background layer).
    pub fn is_transparency_protected(&self) -> bool {
        self.transparency_protected
    }

    /// If true, the layer is clipping mask
    pub fn is_clipping_mask(&self) -> bool {
        self.clipping_mask
    }

    /// Returns blending mode of the layer
    pub fn blend_mode(&self) -> BlendMode {
        self.blend_mode
    }

    /// Return the PSD 4-byte blend mode key (e.g. `b"norm"`, `b"mul "`, `b"pass"`).
    pub fn blend_mode_key(&self) -> [u8; 4] {
        self.blend_mode.key_bytes()
    }

    /// If layer is nested, returns parent group ID, otherwise `None`
    pub fn parent_id(&self) -> Option<u32> {
        self.group_id
    }

    /// Optional layer mask metadata (bounding rect, flags, density, feather, real mask).
    pub fn mask_data(&self) -> Option<&LayerMaskData> {
        self.mask_data.as_ref()
    }

    /// Optional solid color fill (`SoCo`) converted to 8-bit sRGB `[r, g, b]`.
    pub fn solid_color(&self) -> Option<[u8; 3]> {
        self.solid_color
    }

    /// Optional gradient fill (`GdFl`) metadata.
    pub fn gradient_fill(&self) -> Option<&GradientFillData> {
        self.gradient_fill.as_ref()
    }

    /// Optional pattern fill (`PtFl`) metadata.
    pub fn pattern_fill(&self) -> Option<&PatternFillData> {
        self.pattern_fill.as_ref()
    }

    /// Whether a vector mask (`vmsk` / `vsms`) tagged block is present.
    pub fn has_vector_mask(&self) -> bool {
        self.has_vector_mask
    }

    /// Whether the vector mask is disabled.
    pub fn is_vector_mask_disabled(&self) -> bool {
        self.vector_mask_disabled
    }

    /// Whether the vector mask is inverted.
    pub fn is_vector_mask_inverted(&self) -> bool {
        self.vector_mask_invert
    }

    /// Parsed vector mask path data (`vmsk`/`vsms`), if present.
    pub fn vector_mask(&self) -> Option<&VectorMaskData> {
        self.vector_mask.as_ref()
    }

    /// Parsed adjustment layer data, if this is an adjustment layer.
    pub fn adjustment(&self) -> Option<&AdjustmentLayerData> {
        self.adjustment.as_ref()
    }

    /// Parsed artboard metadata (`artb`/`artd`/`abdd`), if this layer/group is an artboard.
    pub fn artboard(&self) -> Option<&ArtboardData> {
        self.artboard.as_ref()
    }

    /// Parsed layer or group styles (`lfx2`/`lmfx`/`lfxs`/`lrFX`), if present.
    pub fn effects(&self) -> Option<&LayerEffects> {
        self.effects.as_ref()
    }

    /// Whether this layer carries CS6+ vector shape stroke/content blocks (`vstk` / `vscg`).
    pub fn has_vector_shape_content(&self) -> bool {
        self.has_vector_shape_content
    }

    /// Optional layer reference point (`fxrp`) in document coordinates `(x, y)`.
    pub fn reference_point(&self) -> Option<(f64, f64)> {
        self.reference_point
    }
}

/// PsdGroup represents a group of layers
#[derive(Debug, Clone)]
pub struct PsdGroup {
    /// Group unique identifier
    pub(crate) id: u32,
    /// Idx range of contained layers
    pub(crate) contained_layers: Range<usize>,
    /// Common layer properties (from the folder header record, not the bounding section)
    pub(crate) layer_properties: LayerProperties,
    /// Channels attached to the group header record (e.g. group layer mask `-2` / `-3`)
    pub(crate) channels: LayerChannels,
}

impl PsdGroup {
    /// Create a new photoshop group layer
    pub fn new(
        name: String,
        id: u32,
        contained_layers: Range<usize>,
        layer_record: &LayerRecord,
        psd_width: u32,
        psd_height: u32,
        group_id: Option<u32>,
        channels: LayerChannels,
    ) -> Self {
        let layer_properties =
            LayerProperties::from_layer_record(name, layer_record, psd_width, psd_height, group_id);

        PsdGroup {
            id,
            contained_layers,
            layer_properties,
            channels,
        }
    }

    /// A unique identifier for the layer within the PSD file
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Get a decompressed channel from this group's header record (such as `-2` or `-3` group mask).
    pub fn channel_bytes(&self, channel: PsdChannelKind) -> Option<Vec<u8>> {
        self.channels.get(&channel).map(ChannelBytes::decompress)
    }

    /// Check whether this group's header record contains a given channel kind.
    pub fn has_channel(&self, channel: PsdChannelKind) -> bool {
        self.channels.contains_key(&channel)
    }
}

impl Deref for PsdGroup {
    type Target = LayerProperties;

    fn deref(&self) -> &Self::Target {
        &self.layer_properties
    }
}

/// Channels represents channels of the layer, stored separately.
pub type LayerChannels = HashMap<PsdChannelKind, ChannelBytes>;

/// PsdLayer represents a pixel layer
#[derive(Debug, Clone)]
pub struct PsdLayer {
    /// The channels of the layer, stored separately.
    pub(crate) channels: LayerChannels,
    /// Common layer properties
    pub(crate) layer_properties: LayerProperties,
}

/// An error when working with a PsdLayer
#[derive(Debug, PartialEq, Error)]
pub enum PsdLayerError {
    /// Missing required channel
    #[error(
        r#"Could not combine Red, Green, Blue and Alpha.
        This layer is missing channel: {channel:#?}"#
    )]
    MissingChannels {
        /// The missing channel kind
        channel: PsdChannelKind,
    },
    /// Invalid channel ID
    #[error("{channel_id} is an invalid channel id.")]
    InvalidChannel {
        /// Raw channel ID
        channel_id: i16,
    },
    /// Unknown blending mode key
    #[error(r#"Unknown blending mode: {mode:#?}"#)]
    UnknownBlendingMode {
        /// Raw 4-byte blend mode key
        mode: [u8; 4],
    },
    /// Invalid compression ID
    #[error("{compression} is an invalid layer channel compression. Must be 0, 1, 2 or 3")]
    InvalidCompression {
        /// Raw compression ID
        compression: u16,
    },
    /// Unexpected end of layer and mask section
    #[error("Unexpected end of file while reading layer and mask information section")]
    UnexpectedEof {},
}

impl PsdLayer {
    /// Create a new photoshop layer
    pub fn new(
        layer_record: &LayerRecord,
        psd_width: u32,
        psd_height: u32,
        group_id: Option<u32>,
        channels: LayerChannels,
    ) -> PsdLayer {
        PsdLayer {
            layer_properties: LayerProperties::from_layer_record(
                layer_record.name.clone(),
                layer_record,
                psd_width,
                psd_height,
                group_id,
            ),
            channels,
        }
    }

    /// Get the compression level for one of this layer's channels
    pub fn compression(
        &self,
        channel: PsdChannelKind,
    ) -> Result<PsdChannelCompression, PsdChannelError> {
        match self.channels.get(&channel) {
            Some(channel) => Ok(channel.compression()),
            None => Err(PsdChannelError::ChannelNotFound { channel }),
        }
    }

    /// Create a vector that interleaves the red, green, blue and alpha channels in this PSD
    ///
    /// vec![R, G, B, A, R, G, B, A, ...]
    pub fn rgba(&self) -> Vec<u8> {
        self.generate_rgba()
    }

    /// Return the PSD 4-byte blend mode key (e.g. `b"norm"`, `b"mul "`).
    pub fn blend_mode_key(&self) -> [u8; 4] {
        self.layer_properties.blend_mode.key_bytes()
    }

    /// Get one of the layer channels as decompressed native-depth bytes.
    ///
    /// Supports Raw (0), PackBits RLE (1), ZIP (2), and ZIP+Prediction (3).
    /// The returned vector is the raw channel plane in layer coordinate space
    /// (top-left is index 0) at the file's bit depth (1, 8, 16, or 32 bits per sample).
    pub fn channel_bytes(&self, channel: PsdChannelKind) -> Option<Vec<u8>> {
        self.get_channel(channel).map(ChannelBytes::decompress)
    }

    /// Check whether this layer contains a given channel kind.
    pub fn has_channel(&self, channel: PsdChannelKind) -> bool {
        self.channels.contains_key(&channel)
    }

    // Get one of the PsdLayerChannels of this PsdLayer
    fn get_channel(&self, channel: PsdChannelKind) -> Option<&ChannelBytes> {
        self.channels.get(&channel)
    }
}

impl Deref for PsdLayer {
    type Target = LayerProperties;

    fn deref(&self) -> &Self::Target {
        &self.layer_properties
    }
}

/// GroupDivider represents tag type of Section divider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GroupDivider {
    /// 0 = any other type of layer
    Other = 0,
    /// 1 = open "folder"
    OpenFolder = 1,
    /// 2 = closed "folder"
    CloseFolder = 2,
    /// 3 = bounding section divider, hidden in the Photoshop UI
    BoundingSection = 3,
}

impl GroupDivider {
    pub(super) fn match_divider(divider: i32) -> Option<GroupDivider> {
        match divider {
            0 => Some(GroupDivider::Other),
            1 => Some(GroupDivider::OpenFolder),
            2 => Some(GroupDivider::CloseFolder),
            3 => Some(GroupDivider::BoundingSection),
            _ => None,
        }
    }
}

/// Describes how to blend a layer with the layer below it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum BlendMode {
    PassThrough = 0,
    Normal = 1,
    Dissolve = 2,
    Darken = 3,
    Multiply = 4,
    ColorBurn = 5,
    LinearBurn = 6,
    DarkerColor = 7,
    Lighten = 8,
    Screen = 9,
    ColorDodge = 10,
    LinearDodge = 11,
    LighterColor = 12,
    Overlay = 13,
    SoftLight = 14,
    HardLight = 15,
    VividLight = 16,
    LinearLight = 17,
    PinLight = 18,
    HardMix = 19,
    Difference = 20,
    Exclusion = 21,
    Subtract = 22,
    Divide = 23,
    Hue = 24,
    Saturation = 25,
    Color = 26,
    Luminosity = 27,
}

impl BlendMode {
    pub(super) fn match_mode(mode: [u8; 4]) -> Option<BlendMode> {
        match &mode {
            b"pass" => Some(BlendMode::PassThrough),
            b"norm" => Some(BlendMode::Normal),
            b"diss" => Some(BlendMode::Dissolve),
            b"dark" => Some(BlendMode::Darken),
            b"mul " => Some(BlendMode::Multiply),
            b"idiv" => Some(BlendMode::ColorBurn),
            b"lbrn" => Some(BlendMode::LinearBurn),
            b"dkCl" => Some(BlendMode::DarkerColor),
            b"lite" => Some(BlendMode::Lighten),
            b"scrn" => Some(BlendMode::Screen),
            b"div " => Some(BlendMode::ColorDodge),
            b"lddg" => Some(BlendMode::LinearDodge),
            b"lgCl" => Some(BlendMode::LighterColor),
            b"over" => Some(BlendMode::Overlay),
            b"sLit" => Some(BlendMode::SoftLight),
            b"hLit" => Some(BlendMode::HardLight),
            b"vLit" => Some(BlendMode::VividLight),
            b"lLit" => Some(BlendMode::LinearLight),
            b"pLit" => Some(BlendMode::PinLight),
            b"hMix" => Some(BlendMode::HardMix),
            b"diff" => Some(BlendMode::Difference),
            b"smud" => Some(BlendMode::Exclusion),
            b"fsub" => Some(BlendMode::Subtract),
            b"fdiv" => Some(BlendMode::Divide),
            b"hue " => Some(BlendMode::Hue),
            b"sat " => Some(BlendMode::Saturation),
            b"colr" => Some(BlendMode::Color),
            b"lum " => Some(BlendMode::Luminosity),
            _ => None,
        }
    }

    pub(crate) fn key_bytes(&self) -> [u8; 4] {
        match self {
            BlendMode::PassThrough => *b"pass",
            BlendMode::Normal => *b"norm",
            BlendMode::Dissolve => *b"diss",
            BlendMode::Darken => *b"dark",
            BlendMode::Multiply => *b"mul ",
            BlendMode::ColorBurn => *b"idiv",
            BlendMode::LinearBurn => *b"lbrn",
            BlendMode::DarkerColor => *b"dkCl",
            BlendMode::Lighten => *b"lite",
            BlendMode::Screen => *b"scrn",
            BlendMode::ColorDodge => *b"div ",
            BlendMode::LinearDodge => *b"lddg",
            BlendMode::LighterColor => *b"lgCl",
            BlendMode::Overlay => *b"over",
            BlendMode::SoftLight => *b"sLit",
            BlendMode::HardLight => *b"hLit",
            BlendMode::VividLight => *b"vLit",
            BlendMode::LinearLight => *b"lLit",
            BlendMode::PinLight => *b"pLit",
            BlendMode::HardMix => *b"hMix",
            BlendMode::Difference => *b"diff",
            BlendMode::Exclusion => *b"smud",
            BlendMode::Subtract => *b"fsub",
            BlendMode::Divide => *b"fdiv",
            BlendMode::Hue => *b"hue ",
            BlendMode::Saturation => *b"sat ",
            BlendMode::Color => *b"colr",
            BlendMode::Luminosity => *b"lum ",
        }
    }
}

/// A layer record within the layer info section
#[derive(Debug, Clone)]
pub struct LayerRecord {
    /// The name of the layer
    pub(super) name: String,
    /// The channels that this record has and the total byte length of each channel
    /// (including the 2-byte compression header).
    pub(super) channel_data_lengths: Vec<(PsdChannelKind, u64)>,
    /// The position of the top of the layer (inclusive)
    pub(super) top: i32,
    /// The position of the left of the layer (inclusive)
    pub(super) left: i32,
    /// The position of the bottom of the layer (exclusive)
    pub(super) bottom: i32,
    /// The position of the right of the layer (exclusive)
    pub(super) right: i32,
    /// Bounding rect (top, left, bottom, right) for channel -2 (`UserSuppliedLayerMask`)
    pub(super) mask_rect: Option<(i32, i32, i32, i32)>,
    /// Bounding rect (top, left, bottom, right) for channel -3 (`RealUserSuppliedLayerMask`)
    pub(super) real_mask_rect: Option<(i32, i32, i32, i32)>,
    /// Parsed full layer mask metadata
    pub(super) mask_data: Option<LayerMaskData>,
    /// If true, the layer is marked as visible
    pub(super) visible: bool,
    /// The opacity of the layer
    pub(super) opacity: u8,
    /// Fill opacity (`iOpa`, default 255)
    pub(super) fill_opacity: u8,
    /// Knockout setting (`knko`, 0=None, 1=Shallow, 2=Deep)
    pub(super) knockout: u8,
    /// Blend clipped layers as group (`clbl`, default true)
    pub(super) blend_clipped_elements: bool,
    /// Blend interior effects as group (`infx`, default false)
    pub(super) blend_interior_effects_as_group: bool,
    /// Layer mask hides effects (`lmgm`, default false)
    pub(super) layer_mask_hides_effects: bool,
    /// Vector mask hides effects (`vmgm`, default false)
    pub(super) vector_mask_hides_effects: bool,
    /// Transparency protected (flags bit 0)
    pub(super) transparency_protected: bool,
    /// If true, the layer is clipping mask
    pub(super) clipping_base: bool,
    /// Blending mode of the layer
    pub(super) blend_mode: BlendMode,
    /// Optional section divider blend mode from `lsct`/`lsdk` (e.g. `pass` PassThrough)
    pub(super) divider_blend_mode: Option<BlendMode>,
    /// Group divider tag
    pub(super) divider_type: Option<GroupDivider>,
    /// Optional solid color fill (`SoCo`) converted to 8-bit RGB
    pub(super) solid_color: Option<[u8; 3]>,
    /// Optional gradient fill (`GdFl`) metadata
    pub(super) gradient_fill: Option<GradientFillData>,
    /// Optional pattern fill (`PtFl`) metadata
    pub(super) pattern_fill: Option<PatternFillData>,
    /// Whether a vector mask (`vmsk`/`vsms`) tagged block is present
    pub(super) has_vector_mask: bool,
    /// Whether the vector mask is disabled
    pub(super) vector_mask_disabled: bool,
    /// Whether the vector mask is inverted
    pub(super) vector_mask_invert: bool,
    /// Parsed vector mask path data (`vmsk`/`vsms`)
    pub(super) vector_mask: Option<VectorMaskData>,
    /// Optional parsed adjustment layer payload
    pub(super) adjustment: Option<AdjustmentLayerData>,
    /// Optional parsed artboard metadata (`artb`/`artd`/`abdd`)
    pub(super) artboard: Option<ArtboardData>,
    /// Optional parsed layer/group styles (`lfx2`/`lmfx`/`lfxs`/`lrFX`)
    pub(super) effects: Option<LayerEffects>,
    /// Whether this layer carries CS6+ vector shape stroke/content blocks (`vstk` / `vscg`).
    pub(super) has_vector_shape_content: bool,
    /// Optional layer reference point (`fxrp`) in document coordinates `(x, y)`
    pub(super) reference_point: Option<(f64, f64)>,
}

impl LayerRecord {
    /// The width of this layer record in pixels (half-open `[left, right)`).
    pub fn width(&self) -> u32 {
        (self.right as i64 - self.left as i64).max(0) as u32
    }

    /// The height of this layer record in pixels (half-open `[top, bottom)`).
    pub fn height(&self) -> u32 {
        (self.bottom as i64 - self.top as i64).max(0) as u32
    }

    /// Dimensions `(width, height)` for a specific channel of this layer.
    pub(super) fn channel_dimensions(&self, kind: PsdChannelKind) -> (u32, u32) {
        match kind {
            PsdChannelKind::UserSuppliedLayerMask => {
                if let Some((t, l, b, r)) = self.mask_rect {
                    (
                        (r as i64 - l as i64).max(0) as u32,
                        (b as i64 - t as i64).max(0) as u32,
                    )
                } else {
                    (self.width(), self.height())
                }
            }
            PsdChannelKind::RealUserSuppliedLayerMask => {
                if let Some((t, l, b, r)) = self.real_mask_rect.or(self.mask_rect) {
                    (
                        (r as i64 - l as i64).max(0) as u32,
                        (b as i64 - t as i64).max(0) as u32,
                    )
                } else {
                    (self.width(), self.height())
                }
            }
            _ => (self.width(), self.height()),
        }
    }
}

impl IntoRgba for PsdLayer {
    fn rgba_idx(&self, idx: usize) -> Option<usize> {
        let w = self.width() as usize;
        if w == 0 {
            return None;
        }
        let left_in_layer = idx % w;
        let left_in_psd = self.layer_properties.layer_left as i64 + left_in_layer as i64;

        let top_in_layer = idx / w;
        let top_in_psd = self.layer_properties.layer_top as i64 + top_in_layer as i64;

        if left_in_psd < 0
            || top_in_psd < 0
            || left_in_psd >= self.layer_properties.psd_width as i64
            || top_in_psd >= self.layer_properties.psd_height as i64
        {
            return None;
        }

        let psd_idx = top_in_psd * (self.layer_properties.psd_width as i64) + left_in_psd;
        Some(psd_idx as usize)
    }

    fn red(&self) -> Option<&ChannelBytes> {
        self.get_channel(PsdChannelKind::Red)
    }

    fn green(&self) -> Option<&ChannelBytes> {
        self.get_channel(PsdChannelKind::Green)
    }

    fn blue(&self) -> Option<&ChannelBytes> {
        self.get_channel(PsdChannelKind::Blue)
    }

    fn alpha(&self) -> Option<&ChannelBytes> {
        self.get_channel(PsdChannelKind::TransparencyMask)
    }

    fn psd_width(&self) -> u32 {
        self.layer_properties.psd_width
    }

    fn psd_height(&self) -> u32 {
        self.layer_properties.psd_height
    }
}
