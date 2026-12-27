pub use crate::cpu_filters::EdgeSofteningPreview;
use crate::cpu_filters::{antialias, cpu_filters_apply_filter_rgba, Antialias};

pub struct CpuFiltersResult {
    pub ok: bool,
    pub pixels: Vec<u32>,
}

pub struct CpuFiltersBytesResult {
    pub ok: bool,
    pub pixels: Vec<u8>,
}

pub fn cpu_filters_apply_antialias_rgba(
    pixels: Vec<u32>,
    width: u32,
    height: u32,
    level: u32,
    preview_only: bool,
) -> CpuFiltersResult {
    let result = antialias(&pixels, width, height, level, preview_only);
    CpuFiltersResult {
        ok: !matches!(result, Antialias::Unchanged),
        pixels: match result {
            Antialias::Rendered(image) => image,
            _ => pixels,
        },
    }
}

/// Apply edge softening to an immutable layer without staging a mutable copy.
pub fn antialias_argb(pixels: &[u32], width: u32, height: u32, level: u32) -> Vec<u32> {
    match antialias(pixels, width, height, level, false) {
        Antialias::Rendered(image) => image,
        _ => pixels.to_vec(),
    }
}

pub fn cpu_filters_apply_filter_rgba_bytes(
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    filter_type: u32,
    param0: f32,
    param1: f32,
    param2: f32,
    param3: f32,
) -> CpuFiltersBytesResult {
    let mut pixels = pixels;
    let ok = cpu_filters_apply_filter_rgba(
        pixels.as_mut_ptr(),
        pixels.len() as u64,
        width,
        height,
        filter_type,
        param0,
        param1,
        param2,
        param3,
    );
    CpuFiltersBytesResult {
        ok: ok != 0,
        pixels,
    }
}
