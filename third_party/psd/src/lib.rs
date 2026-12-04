//! Data structures and methods for working with PSD and PSB files.
//!
//! psd spec: https://www.adobe.com/devnet-apps/photoshop/fileformatashtml/

#![deny(missing_docs)]

use std::collections::HashMap;
use std::ops::Deref;

use thiserror::Error;

use sections::file_header_section::FileHeaderSectionError;
use sections::image_data_section::ImageDataSectionError;
use sections::image_resources_section::ImageResourcesSectionError;
use sections::layer_and_mask_information_section::layer::PsdLayerError;

use crate::psd_channel::IntoRgba;
pub use crate::psd_channel::{PsdChannelCompression, PsdChannelKind};
pub use crate::sections::file_header_section::{ColorMode, PsdDepth, PsdVersion};
use crate::sections::image_data_section::ChannelBytes;
use crate::sections::image_data_section::ImageDataSection;
pub use crate::sections::image_resources_section::ImageResource;
use crate::sections::image_resources_section::ImageResourcesSection;
pub use crate::sections::image_resources_section::{DescriptorField, UnitFloatStructure};
pub use crate::sections::layer_and_mask_information_section::adjustment::{
    AdjustmentLayerData, ArtboardData, CurveChannel, CurveChannelData, HueSatRange,
    LevelsChannelRecord,
};
pub use crate::sections::layer_and_mask_information_section::effects::{
    BevelDirection, BevelEmbossEffect, BevelStyle, ColorOverlayEffect, DropShadowEffect,
    GradientOverlayEffect, InnerGlowEffect, InnerShadowEffect, LayerEffects, OuterGlowEffect,
    PatternData, PatternFillData, PatternOverlayEffect, SatinEffect, StrokeEffect, StrokePaint,
    StrokePosition,
};
pub use crate::sections::layer_and_mask_information_section::layer::{
    BlendMode, GradientColorStop, GradientFillData, GradientOpacityStop, GradientStopColor,
    LayerMaskData, PsdGroup, PsdLayer, PsdNode, VectorBezierKnot, VectorMaskData, VectorSubpath,
};
use crate::sections::layer_and_mask_information_section::LayerAndMaskInformationSection;
use crate::sections::MajorSections;

use self::sections::file_header_section::FileHeaderSection;

mod blend;
mod psd_channel;
mod render;
mod sections;

/// A list of errors returned when processing a PSD/PSB file.
#[derive(PartialEq, Debug, Error)]
#[non_exhaustive]
pub enum PsdError {
    /// Failed to parse PSD header
    #[error("Failed to parse PSD header: '{0}'.")]
    HeaderError(FileHeaderSectionError),
    /// Failed to parse PSD layer
    #[error("Failed to parse PSD layer: '{0}'.")]
    LayerError(PsdLayerError),
    /// Failed to parse PSD data section
    #[error("Failed to parse PSD data section: '{0}'.")]
    ImageError(ImageDataSectionError),
    /// Failed to parse PSD resource section
    #[error("Failed to parse PSD resource section: '{0}'.")]
    ResourceError(ImageResourcesSectionError),
}

/// Represents the contents of a PSD or PSB file.
#[derive(Debug)]
pub struct Psd {
    file_header_section: FileHeaderSection,
    color_mode_data: Vec<u8>,
    image_resources_section: ImageResourcesSection,
    layer_and_mask_information_section: LayerAndMaskInformationSection,
    image_data_section: ImageDataSection,
}

impl Psd {
    /// Create a Psd from a byte slice (supports both PSD v1 and PSB v2).
    pub fn from_bytes(bytes: &[u8]) -> Result<Psd, PsdError> {
        let major_sections = MajorSections::from_bytes(bytes).map_err(PsdError::HeaderError)?;

        let file_header_section = FileHeaderSection::from_bytes(major_sections.file_header)
            .map_err(PsdError::HeaderError)?;

        let is_psb = major_sections.is_psb || file_header_section.is_psb();
        let psd_width = file_header_section.width.0;
        let psd_height = file_header_section.height.0;
        let channel_count = file_header_section.channel_count.count();
        let depth = file_header_section.depth;

        let color_mode_data = major_sections.color_mode_data.to_vec();

        let layer_and_mask_information_section = LayerAndMaskInformationSection::from_bytes(
            major_sections.layer_and_mask,
            psd_width,
            psd_height,
            is_psb,
            depth,
        )
        .map_err(PsdError::LayerError)?;

        let image_data_section = ImageDataSection::from_bytes(
            major_sections.image_data,
            depth,
            psd_width,
            psd_height,
            channel_count,
            is_psb,
        )
        .map_err(PsdError::ImageError)?;

        let image_resources_section =
            ImageResourcesSection::from_bytes(major_sections.image_resources)
                .map_err(PsdError::ResourceError)?;

        Ok(Psd {
            file_header_section,
            color_mode_data,
            image_resources_section,
            layer_and_mask_information_section,
            image_data_section,
        })
    }
}

// Methods for working with the file section header
impl Psd {
    /// The width of the PSD file
    pub fn width(&self) -> u32 {
        self.file_header_section.width.0
    }

    /// The height of the PSD file
    pub fn height(&self) -> u32 {
        self.file_header_section.height.0
    }

    /// The number of bits per channel
    pub fn depth(&self) -> PsdDepth {
        self.file_header_section.depth
    }

    /// The color mode of the file
    pub fn color_mode(&self) -> ColorMode {
        self.file_header_section.color_mode
    }

    /// The PSD/PSB version (`One` for PSD, `Two` for PSB)
    pub fn version(&self) -> PsdVersion {
        self.file_header_section.version
    }

    /// Whether this file is a PSB (Large Document Format, version 2)
    pub fn is_psb(&self) -> bool {
        self.file_header_section.is_psb()
    }

    /// The number of channels declared in the file header (1..=56)
    pub fn channel_count(&self) -> u8 {
        self.file_header_section.channel_count.count()
    }

    /// Raw bytes from the Color Mode Data section (e.g., 768-byte LUT for Indexed color)
    pub fn color_mode_data(&self) -> &[u8] {
        &self.color_mode_data
    }

    /// Whether the merged image data's first alpha channel represents transparency
    /// (true when `layer_count < 0` or `Mtrn`/`Mt16`/`Mt32` is present).
    pub fn has_merged_alpha(&self) -> bool {
        self.layer_and_mask_information_section.has_merged_alpha
    }
}

// Methods for working with layers
impl Psd {
    /// Get all of the layers in the PSD
    pub fn layers(&self) -> &Vec<PsdLayer> {
        &self.layer_and_mask_information_section.layers
    }

    /// Get a layer by name
    pub fn layer_by_name(&self, name: &str) -> Option<&PsdLayer> {
        self.layer_and_mask_information_section
            .layers
            .item_by_name(name)
    }

    /// Get a layer by index.
    ///
    /// index 0 is the top layer, index 1 is the layer below that, etc.
    pub fn layer_by_idx(&self, idx: usize) -> &PsdLayer {
        self.layer_and_mask_information_section
            .layers
            .get(idx)
            .unwrap()
    }

    /// Get all of the groups in the PSD, in the order that they appear in the PSD file.
    pub fn groups(&self) -> &HashMap<u32, PsdGroup> {
        &self.layer_and_mask_information_section.groups
    }

    /// Get the ordered hierarchical layer tree (top-to-bottom, matching Photoshop's Layers panel).
    pub fn layer_tree(&self) -> &[PsdNode] {
        &self.layer_and_mask_information_section.layer_tree
    }

    /// Get the group ID's in the order that they appear in Photoshop.
    pub fn group_ids_in_order(&self) -> &Vec<u32> {
        self.layer_and_mask_information_section
            .groups
            .group_ids_in_order()
    }

    /// Returns sub layers of group by group id
    pub fn get_group_sub_layers(&self, id: &u32) -> Option<&[PsdLayer]> {
        match self.groups().get(id) {
            Some(group) => Some(
                &self.layer_and_mask_information_section.layers.deref()
                    [group.contained_layers.clone()],
            ),
            None => None,
        }
    }

    /// Given a filter, combine all layers in the PSD that pass the filter into a vector
    /// of RGBA pixels.
    pub fn flatten_layers_rgba(
        &self,
        filter: &dyn Fn((usize, &PsdLayer)) -> bool,
    ) -> Result<Vec<u8>, PsdError> {
        if self.layers().is_empty() {
            return Ok(self.rgba());
        }

        let layers_to_flatten_top_down: Vec<&PsdLayer> = self
            .layers()
            .iter()
            .enumerate()
            .filter(|(_, layer)| (layer.opacity > 0 && layer.visible) || layer.clipping_mask)
            .filter(|(idx, layer)| filter((*idx, layer)))
            .map(|(_, layer)| layer)
            .collect();

        let pixel_count = self.width() * self.height();

        if layers_to_flatten_top_down.is_empty() {
            return Ok(vec![0; pixel_count as usize * 4]);
        }

        let renderer = render::Renderer::new(&layers_to_flatten_top_down, self.width() as usize);

        let mut flattened_pixels = Vec::with_capacity((pixel_count * 4) as usize);

        for pixel_idx in 0..pixel_count as usize {
            let left = pixel_idx % self.width() as usize;
            let top = pixel_idx / self.width() as usize;
            let pixel_coord = (left, top);

            let blended_pixel = renderer.flattened_pixel(pixel_coord);

            flattened_pixels.push(blended_pixel[0]);
            flattened_pixels.push(blended_pixel[1]);
            flattened_pixels.push(blended_pixel[2]);
            flattened_pixels.push(blended_pixel[3]);
        }

        Ok(flattened_pixels)
    }
}

// Methods for working with the final flattened image data section
impl Psd {
    /// Get the RGBA pixels for the PSD (legacy 8-bit helper)
    pub fn rgba(&self) -> Vec<u8> {
        self.generate_rgba()
    }

    /// Get the compression level for the flattened image data section
    pub fn compression(&self) -> &PsdChannelCompression {
        &self.image_data_section.compression
    }

    /// Number of planar channels present in the Image Data Section
    pub fn image_data_channel_count(&self) -> usize {
        self.image_data_section.channel_count()
    }

    /// Get decompressed native-depth bytes for planar channel `index` in the Image Data Section
    /// (used for 0-layer flat PSD/PSB files).
    pub fn image_data_channel_bytes(&self, index: usize) -> Option<Vec<u8>> {
        self.image_data_section.channel_bytes(index)
    }
}

// Methods for working with the image resources section
impl Psd {
    /// Resources from the image resources section of the PSD file
    pub fn resources(&self) -> &Vec<ImageResource> {
        &self.image_resources_section.resources
    }

    /// Embedded ICC color profile bytes from Image Resource ID `1039`, if present.
    pub fn icc_profile(&self) -> Option<&[u8]> {
        self.image_resources_section.icc_profile.as_deref()
    }

    /// Document Global Light Angle in degrees from Image Resource ID `1037` (defaults to `120`).
    pub fn global_angle(&self) -> i32 {
        self.image_resources_section.global_angle.unwrap_or(120)
    }

    /// Document Global Light Altitude in degrees from Image Resource ID `1049` (defaults to `30`).
    pub fn global_altitude(&self) -> i32 {
        self.image_resources_section.global_altitude.unwrap_or(30)
    }

    /// Document-level patterns parsed from section-level `Patt` / `Pat2` / `Pat3` blocks.
    pub fn patterns(&self) -> &[PatternData] {
        &self.layer_and_mask_information_section.patterns
    }

    /// Look up a document-level pattern by its UUID (`Idnt`), falling back to name match.
    pub fn pattern_by_id(&self, id: &str, name_fallback: &str) -> Option<&PatternData> {
        if !id.is_empty() {
            if let Some(p) = self
                .layer_and_mask_information_section
                .patterns
                .iter()
                .find(|p| p.id == id)
            {
                return Some(p);
            }
        }
        if !name_fallback.is_empty() {
            if let Some(p) = self
                .layer_and_mask_information_section
                .patterns
                .iter()
                .find(|p| p.name == name_fallback)
            {
                return Some(p);
            }
        }
        None
    }
}

impl IntoRgba for Psd {
    fn rgba_idx(&self, idx: usize) -> Option<usize> {
        Some(idx)
    }

    fn red(&self) -> Option<&ChannelBytes> {
        self.image_data_section.channels.get(0)
    }

    fn green(&self) -> Option<&ChannelBytes> {
        match self.color_mode() {
            ColorMode::Grayscale | ColorMode::Duotone | ColorMode::Bitmap | ColorMode::Indexed => {
                None
            }
            _ => self.image_data_section.channels.get(1),
        }
    }

    fn blue(&self) -> Option<&ChannelBytes> {
        match self.color_mode() {
            ColorMode::Grayscale | ColorMode::Duotone | ColorMode::Bitmap | ColorMode::Indexed => {
                None
            }
            _ => self.image_data_section.channels.get(2),
        }
    }

    fn alpha(&self) -> Option<&ChannelBytes> {
        if self.has_merged_alpha() {
            match self.color_mode() {
                ColorMode::Grayscale | ColorMode::Duotone => {
                    self.image_data_section.channels.get(1)
                }
                ColorMode::Cmyk => self.image_data_section.channels.get(4),
                _ => self.image_data_section.channels.get(3),
            }
        } else {
            self.image_data_section.channels.get(3)
        }
    }

    fn psd_width(&self) -> u32 {
        self.width()
    }

    fn psd_height(&self) -> u32 {
        self.height()
    }
}

#[cfg(test)]
mod tests {
    use crate::sections::file_header_section::FileHeaderSectionError;

    use super::*;

    #[test]
    fn psd_signature_fail() {
        let png_header = b"\x89PNG\r\n\x1a\n000000000000000000000000";

        let err =
            Psd::from_bytes(png_header).expect_err("Psd::from_bytes() didn't catch the PNG file");

        assert_eq!(
            err,
            PsdError::HeaderError(FileHeaderSectionError::InvalidSignature {})
        );
    }
}
