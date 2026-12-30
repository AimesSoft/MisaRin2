//! Photoshop Layer Effects (`lfx2`/`lmfx`/`lfxs`/`lrFX`) and Pattern (`PtFl`/`Patt`) rendering engine.

mod composite;
mod field;
mod fill;
mod interior;
#[cfg(test)]
mod tests;

use crate::psd_icc::PsdIccConverter;

pub(crate) use composite::{composite_layer_with_effects, effects_max_outward_margin};
#[cfg(test)]
pub(crate) use field::{edt_2d, expand_alpha_field, shrink_alpha_field};
pub(crate) use fill::render_pattern_rgba;
pub(crate) use interior::apply_interior_effects_onto_dst;

/// Context shared across layer/group effect rendering for a single PSD document.
pub(crate) struct EffectContext<'a> {
    pub psd: &'a psd::Psd,
    pub icc: Option<&'a PsdIccConverter>,
    pub width: usize,
    pub height: usize,
    /// Padding added around canvas edges (when off-canvas pixels participate in effects).
    pub pad: usize,
    /// Optional layer reference point (`fxrp`) in document coordinates `(x, y)`.
    pub reference_point: Option<(f64, f64)>,
}

impl<'a> EffectContext<'a> {
    pub fn global_angle(&self) -> f64 {
        self.psd.global_angle() as f64
    }

    pub fn global_altitude(&self) -> f64 {
        self.psd.global_altitude() as f64
    }

    pub(super) fn convert_rgb(&self, rgb: [u8; 3]) -> [u8; 3] {
        if let Some(conv) = self.icc {
            let mut px = [rgb[0], rgb[1], rgb[2], 255];
            conv.convert_rgba_in_place(&mut px);
            [px[0], px[1], px[2]]
        } else {
            rgb
        }
    }
}
