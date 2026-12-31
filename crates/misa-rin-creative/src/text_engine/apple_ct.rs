//! Apple 原生 CoreText + CoreGraphics 字形光栅化后端（macOS / iOS）。
//!
//! 从 iOS 18 / iPadOS 18 / macOS 15 起，系统自带的 `PingFangUI.ttc` 等核心字体改为
//! Apple 私有 `hvgl` 矢量轮廓表（不含标准 `glyf` / `CFF ` / `CFF2`），纯 Rust 的 `swash`
//! 无法直接解析其轮廓。本模块在 `swash` 缺少标准轮廓时无缝接管单个字形的光栅化，
//! 输出与 `swash` 完全同坐标系的 `RasterizedGlyph`（8-bit Alpha，顶行在前，`top` 为基线向上偏移），
//! 保证画布文本图层与作画过程录像 HUD 在 iPad / iPhone / macOS 上完整清晰渲染。

#![cfg(any(target_os = "macos", target_os = "ios"))]

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};

use super::SYNTH_ITALIC_SHEAR;
use super::raster::{RasterizedGlyph, apply_synthetic_bold_alpha, synth_bold_radius};

#[cfg(target_pointer_width = "64")]
type CGFloat = f64;
#[cfg(target_pointer_width = "32")]
type CGFloat = f32;

type CFTypeRef = *const c_void;
type CFAllocatorRef = *const c_void;
type CFStringRef = *const c_void;
type CFArrayRef = *const c_void;
type CFDataRef = *const c_void;
type CFURLRef = *const c_void;
type CTFontRef = *const c_void;
type CTFontDescriptorRef = *const c_void;
type CGContextRef = *const c_void;
type CGColorSpaceRef = *const c_void;
type CFIndex = isize;
type CFStringEncoding = u32;
type CTFontOrientation = u32;
type CTFontSymbolicTraits = u32;

const K_CF_STRING_ENCODING_UTF8: CFStringEncoding = 0x0800_0100;
const K_CT_FONT_ORIENTATION_HORIZONTAL: CTFontOrientation = 1;
const K_CT_FONT_TRAIT_BOLD: CTFontSymbolicTraits = 1 << 1;
const K_CG_IMAGE_ALPHA_ONLY: u32 = 7;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
struct CGPoint {
    x: CGFloat,
    y: CGFloat,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
struct CGSize {
    width: CGFloat,
    height: CGFloat,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
struct CGAffineTransform {
    a: CGFloat,
    b: CGFloat,
    c: CGFloat,
    d: CGFloat,
    tx: CGFloat,
    ty: CGFloat,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFStringCreateWithBytes(
        alloc: CFAllocatorRef,
        bytes: *const u8,
        num_bytes: CFIndex,
        encoding: CFStringEncoding,
        is_external_representation: u8,
    ) -> CFStringRef;
    fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
    fn CFStringGetMaximumSizeForEncoding(length: CFIndex, encoding: CFStringEncoding) -> CFIndex;
    fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut u8,
        buffer_size: CFIndex,
        encoding: CFStringEncoding,
    ) -> u8;
    fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
    fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;
    fn CFDataCreate(alloc: CFAllocatorRef, bytes: *const u8, length: CFIndex) -> CFDataRef;
    fn CFURLCreateFromFileSystemRepresentation(
        allocator: CFAllocatorRef,
        buffer: *const u8,
        buf_len: CFIndex,
        is_directory: u8,
    ) -> CFURLRef;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontNameAttribute: CFStringRef;
    static kCTFontFamilyNameAttribute: CFStringRef;

    fn CTFontCreateWithName(
        name: CFStringRef,
        size: CGFloat,
        matrix: *const CGAffineTransform,
    ) -> CTFontRef;
    fn CTFontCreateWithFontDescriptor(
        descriptor: CTFontDescriptorRef,
        size: CGFloat,
        matrix: *const CGAffineTransform,
    ) -> CTFontRef;
    fn CTFontCreateCopyWithSymbolicTraits(
        font: CTFontRef,
        size: CGFloat,
        matrix: *const CGAffineTransform,
        sym_trait_value: CTFontSymbolicTraits,
        sym_trait_mask: CTFontSymbolicTraits,
    ) -> CTFontRef;
    fn CTFontCopyPostScriptName(font: CTFontRef) -> CFStringRef;
    fn CTFontCopyFamilyName(font: CTFontRef) -> CFStringRef;
    fn CTFontDescriptorCopyAttribute(
        descriptor: CTFontDescriptorRef,
        attribute: CFStringRef,
    ) -> CFTypeRef;
    fn CTFontManagerCreateFontDescriptorsFromURL(file_url: CFURLRef) -> CFArrayRef;
    fn CTFontManagerCreateFontDescriptorsFromData(data: CFDataRef) -> CFArrayRef;
    fn CTFontGetGlyphsForCharacters(
        font: CTFontRef,
        characters: *const u16,
        glyphs: *mut u16,
        count: CFIndex,
    ) -> bool;
    fn CTFontGetBoundingRectsForGlyphs(
        font: CTFontRef,
        orientation: CTFontOrientation,
        glyphs: *const u16,
        bounding_rects: *mut CGRect,
        count: CFIndex,
    ) -> CGRect;
    fn CTFontGetAdvancesForGlyphs(
        font: CTFontRef,
        orientation: CTFontOrientation,
        glyphs: *const u16,
        advances: *mut CGSize,
        count: CFIndex,
    ) -> f64;
    fn CTFontDrawGlyphs(
        font: CTFontRef,
        glyphs: *const u16,
        positions: *const CGPoint,
        count: usize,
        context: CGContextRef,
    );
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: CGColorSpaceRef,
        bitmap_info: u32,
    ) -> CGContextRef;
    fn CGContextRelease(c: CGContextRef);
    fn CGContextSetAllowsAntialiasing(c: CGContextRef, allows_antialiasing: bool);
    fn CGContextSetShouldAntialias(c: CGContextRef, should_antialias: bool);
    fn CGContextSetAllowsFontSmoothing(c: CGContextRef, allows_font_smoothing: bool);
    fn CGContextSetShouldSmoothFonts(c: CGContextRef, should_smooth_fonts: bool);
    fn CGContextSetAlpha(c: CGContextRef, alpha: CGFloat);
}

struct OwnedCf(CFTypeRef);

impl OwnedCf {
    fn new(ptr: CFTypeRef) -> Option<Self> {
        if ptr.is_null() { None } else { Some(Self(ptr)) }
    }

    fn retain(ptr: CFTypeRef) -> Option<Self> {
        if ptr.is_null() {
            None
        } else {
            // SAFETY: `ptr` is a valid non-null CoreFoundation object reference.
            unsafe { Some(Self(CFRetain(ptr))) }
        }
    }

    fn as_ptr(&self) -> CFTypeRef {
        self.0
    }
}

impl Drop for OwnedCf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `OwnedCf` exclusively owns one retain count on `self.0`.
            unsafe { CFRelease(self.0) };
        }
    }
}

// CoreFoundation 不可变字体描述符与 CTFontRef 本身是线程安全的不可变对象。
unsafe impl Send for OwnedCf {}
unsafe impl Sync for OwnedCf {}

fn cf_string_from_str(s: &str) -> Option<OwnedCf> {
    if s.is_empty() {
        return None;
    }
    // SAFETY: `s.as_ptr()` is valid UTF-8 for `s.len()` bytes.
    let raw = unsafe {
        CFStringCreateWithBytes(
            std::ptr::null(),
            s.as_ptr(),
            s.len() as CFIndex,
            K_CF_STRING_ENCODING_UTF8,
            0,
        )
    };
    OwnedCf::new(raw)
}

fn cf_string_to_rust(cf_str: CFStringRef) -> Option<String> {
    if cf_str.is_null() {
        return None;
    }
    // SAFETY: `cf_str` is a valid `CFStringRef`.
    unsafe {
        let len = CFStringGetLength(cf_str);
        let max_size = CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8) + 1;
        if max_size <= 0 {
            return None;
        }
        let mut buf = vec![0u8; max_size as usize];
        if CFStringGetCString(
            cf_str,
            buf.as_mut_ptr(),
            max_size,
            K_CF_STRING_ENCODING_UTF8,
        ) == 0
        {
            return None;
        }
        let nul_pos = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        buf.truncate(nul_pos);
        String::from_utf8(buf).ok()
    }
}

fn ct_font_postscript_name(font: CTFontRef) -> Option<String> {
    // SAFETY: `font` is a valid `CTFontRef`; returned CFString is owned (+1).
    let cf = OwnedCf::new(unsafe { CTFontCopyPostScriptName(font) })?;
    cf_string_to_rust(cf.as_ptr())
}

fn ct_font_family_name(font: CTFontRef) -> Option<String> {
    // SAFETY: `font` is a valid `CTFontRef`; returned CFString is owned (+1).
    let cf = OwnedCf::new(unsafe { CTFontCopyFamilyName(font) })?;
    cf_string_to_rust(cf.as_ptr())
}

fn descriptor_string_attr(desc: CTFontDescriptorRef, attr: CFStringRef) -> Option<String> {
    // SAFETY: `desc` and `attr` are valid CoreFoundation references.
    let val = OwnedCf::new(unsafe { CTFontDescriptorCopyAttribute(desc, attr) })?;
    cf_string_to_rust(val.as_ptr())
}

fn names_match(actual: Option<&str>, expected: &str) -> bool {
    let Some(actual) = actual else {
        return false;
    };
    let a = actual.trim();
    let e = expected.trim();
    !e.is_empty() && a.eq_ignore_ascii_case(e)
}

fn try_system_ct_font_by_name(
    name: &str,
    expected_ps: &str,
    expected_families: &[String],
    size: CGFloat,
    matrix: *const CGAffineTransform,
) -> Option<OwnedCf> {
    let cf_name = cf_string_from_str(name)?;
    // SAFETY: `cf_name` is a valid `CFStringRef`.
    let font = OwnedCf::new(unsafe { CTFontCreateWithName(cf_name.as_ptr(), size, matrix) })?;
    let actual_ps = ct_font_postscript_name(font.as_ptr());
    let actual_fam = ct_font_family_name(font.as_ptr());

    // 严格校验：CoreText 找不到名字时会静默回退到 Helvetica，绝不能接受错误回退。
    if names_match(actual_ps.as_deref(), expected_ps)
        || names_match(actual_ps.as_deref(), name)
        || expected_families
            .iter()
            .any(|f| names_match(actual_fam.as_deref(), f))
        || names_match(actual_fam.as_deref(), name)
    {
        return Some(font);
    }
    None
}

fn load_file_descriptors(path: &Path) -> Vec<OwnedCf> {
    let bytes = path.as_os_str().as_encoded_bytes();
    if bytes.is_empty() {
        return Vec::new();
    }
    // SAFETY: `bytes` points to valid path bytes of length `bytes.len()`.
    let Some(url) = OwnedCf::new(unsafe {
        CFURLCreateFromFileSystemRepresentation(
            std::ptr::null(),
            bytes.as_ptr(),
            bytes.len() as CFIndex,
            0,
        )
    }) else {
        return Vec::new();
    };
    // SAFETY: `url` is a valid `CFURLRef`.
    let Some(array) =
        OwnedCf::new(unsafe { CTFontManagerCreateFontDescriptorsFromURL(url.as_ptr()) })
    else {
        return Vec::new();
    };
    extract_descriptors_from_array(array.as_ptr())
}

fn load_data_descriptors(bytes: &[u8]) -> Vec<OwnedCf> {
    if bytes.is_empty() {
        return Vec::new();
    }
    // SAFETY: `bytes` is a valid slice.
    let Some(data) = OwnedCf::new(unsafe {
        CFDataCreate(std::ptr::null(), bytes.as_ptr(), bytes.len() as CFIndex)
    }) else {
        return Vec::new();
    };
    // SAFETY: `data` is a valid `CFDataRef`.
    let Some(array) =
        OwnedCf::new(unsafe { CTFontManagerCreateFontDescriptorsFromData(data.as_ptr()) })
    else {
        return Vec::new();
    };
    extract_descriptors_from_array(array.as_ptr())
}

fn extract_descriptors_from_array(array: CFArrayRef) -> Vec<OwnedCf> {
    // SAFETY: `array` is a valid `CFArrayRef` of `CTFontDescriptorRef`.
    let count = unsafe { CFArrayGetCount(array) };
    if count <= 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        let item = unsafe { CFArrayGetValueAtIndex(array, i) };
        if let Some(retained) = OwnedCf::retain(item) {
            out.push(retained);
        }
    }
    out
}

fn pick_best_descriptor(
    descs: &[OwnedCf],
    post_script_name: &str,
    families: &[String],
    prefer_bold: bool,
) -> Option<OwnedCf> {
    let mut best: Option<(i32, usize)> = None;
    // SAFETY: `kCTFontNameAttribute` and `kCTFontFamilyNameAttribute` are CoreText extern globals.
    let (attr_name, attr_family) = unsafe { (kCTFontNameAttribute, kCTFontFamilyNameAttribute) };

    for (idx, desc) in descs.iter().enumerate() {
        let ps = descriptor_string_attr(desc.as_ptr(), attr_name).unwrap_or_default();
        let fam = descriptor_string_attr(desc.as_ptr(), attr_family).unwrap_or_default();
        let fam_matches = families.iter().any(|f| names_match(Some(&fam), f));
        let ps_exact = names_match(Some(&ps), post_script_name);
        if !ps_exact && !fam_matches {
            continue;
        }

        let ps_low = ps.to_ascii_lowercase();
        let is_bold_variant = ps_low.contains("semibold")
            || ps_low.contains("-bold")
            || ps_low.ends_with("bold")
            || ps_low.contains("-w6");
        let is_regular_variant = ps_low.contains("regular")
            || ps_low.contains("-w3")
            || ps_low.contains("-w4")
            || ps_low.contains("medium");

        let mut score = 0i32;
        if fam_matches {
            score += 200;
        }
        if prefer_bold {
            if is_bold_variant {
                score += 500;
            } else if ps_exact {
                score += 100;
            }
        } else {
            if ps_low.contains("regular") {
                score += 500;
            } else if ps_exact {
                score += 420;
            } else if is_regular_variant {
                score += 300;
            }
        }
        // 避免误选中 Watch 或 Ultralight/Thin 等非正文变体
        if ps_low.contains("watch") {
            score -= 300;
        }
        if ps_low.contains("ultralight") || ps_low.contains("thin") || ps_low.contains("light") {
            score -= 120;
        }

        if best.map(|(s, _)| score > s).unwrap_or(true) {
            best = Some((score, idx));
        }
    }

    best.and_then(|(_, idx)| OwnedCf::retain(descs[idx].as_ptr()))
}

struct CachedCtFont {
    font: OwnedCf,
    used_native_bold: bool,
}

#[derive(Hash, Eq, PartialEq, Clone, Copy)]
struct FontCacheKey {
    face_id: fontdb::ID,
    size_tenths: u32,
    synth_bold: bool,
    synth_italic: bool,
}

/// 每个 `TextEngine` 实例独占的 CoreText 缓存，随 `TextEngine` 释放自动清理全部 CF 引用。
#[derive(Default)]
pub(super) struct AppleCtCache {
    /// 按磁盘路径缓存 `CTFontManagerCreateFontDescriptorsFromURL` 结果（避免反复解析 25MB `.ttc`）。
    file_descriptors: HashMap<PathBuf, Vec<OwnedCf>>,
    /// 按 `(face_id, prefer_bold)` 缓存探测是否可用的基础 `CTFontDescriptorRef` 或系统字体标记。
    face_available: HashMap<fontdb::ID, bool>,
    /// 按 `(face_id, size_tenths, synth_bold, synth_italic)` 缓存已创建的 `CTFontRef`。
    fonts: HashMap<FontCacheKey, Option<CachedCtFont>>,
}

impl AppleCtCache {
    pub(super) fn can_rasterize_face(
        &mut self,
        db: &fontdb::Database,
        face_id: fontdb::ID,
        fallback_bytes: &[u8],
    ) -> bool {
        if let Some(&avail) = self.face_available.get(&face_id) {
            return avail;
        }
        let ok = self
            .get_or_create_font(db, face_id, fallback_bytes, 16.0, false, false)
            .is_some();
        self.face_available.insert(face_id, ok);
        ok
    }

    pub(super) fn has_char(
        &mut self,
        db: &fontdb::Database,
        face_id: fontdb::ID,
        fallback_bytes: &[u8],
        ch: char,
    ) -> Option<u16> {
        let entry = self.get_or_create_font(db, face_id, fallback_bytes, 16.0, false, false)?;
        let mut utf16 = [0u16; 2];
        let encoded = ch.encode_utf16(&mut utf16);
        let mut glyphs = [0u16; 2];
        // SAFETY: `entry.font` is a valid `CTFontRef`; buffers have length `encoded.len()`.
        let ok = unsafe {
            CTFontGetGlyphsForCharacters(
                entry.font.as_ptr(),
                encoded.as_ptr(),
                glyphs.as_mut_ptr(),
                encoded.len() as CFIndex,
            )
        };
        if ok && glyphs[0] != 0 {
            Some(glyphs[0])
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rasterize_glyph(
        &mut self,
        db: &fontdb::Database,
        face_id: fontdb::ID,
        fallback_bytes: &[u8],
        ch: Option<char>,
        fallback_gid: u16,
        font_size: f32,
        antialias: bool,
        synth_bold: bool,
        synth_italic: bool,
        render_bitmap: bool,
    ) -> Option<RasterizedGlyph> {
        let entry = self.get_or_create_font(
            db,
            face_id,
            fallback_bytes,
            font_size,
            synth_bold,
            synth_italic,
        )?;
        let font = entry.font.as_ptr();
        let need_synth_bold = synth_bold && !entry.used_native_bold;

        let gid = if let Some(c) = ch {
            let mut utf16 = [0u16; 2];
            let encoded = c.encode_utf16(&mut utf16);
            let mut glyphs = [0u16; 2];
            // SAFETY: `font` is a valid `CTFontRef`.
            let ok = unsafe {
                CTFontGetGlyphsForCharacters(
                    font,
                    encoded.as_ptr(),
                    glyphs.as_mut_ptr(),
                    encoded.len() as CFIndex,
                )
            };
            if ok && glyphs[0] != 0 {
                glyphs[0]
            } else if fallback_gid != 0 {
                fallback_gid
            } else {
                return None;
            }
        } else if fallback_gid != 0 {
            fallback_gid
        } else {
            return None;
        };

        let mut adv_size = CGSize::default();
        // SAFETY: `font` is a valid `CTFontRef`; `gid` and `adv_size` point to 1 element.
        unsafe {
            CTFontGetAdvancesForGlyphs(
                font,
                K_CT_FONT_ORIENTATION_HORIZONTAL,
                &gid,
                &mut adv_size,
                1,
            );
        }
        let mut advance = adv_size.width as f32;
        let bold_radius = synth_bold_radius(font_size);
        if need_synth_bold {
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

        let mut bbox = CGRect::default();
        // SAFETY: `font` is a valid `CTFontRef`.
        unsafe {
            CTFontGetBoundingRectsForGlyphs(
                font,
                K_CT_FONT_ORIENTATION_HORIZONTAL,
                &gid,
                &mut bbox,
                1,
            );
        }

        if !bbox.size.width.is_finite()
            || !bbox.size.height.is_finite()
            || bbox.size.width <= 0.0
            || bbox.size.height <= 0.0
        {
            return Some(RasterizedGlyph {
                advance,
                left: 0,
                top: 0,
                width: 0,
                height: 0,
                alpha: Vec::new(),
            });
        }

        let x0 = bbox.origin.x.floor() as i32 - 1;
        let y0 = bbox.origin.y.floor() as i32 - 1;
        let x1 = (bbox.origin.x + bbox.size.width).ceil() as i32 + 1;
        let y1 = (bbox.origin.y + bbox.size.height).ceil() as i32 + 1;
        let width = (x1 - x0).clamp(1, 4096) as u32;
        let height = (y1 - y0).clamp(1, 4096) as u32;

        let mut alpha = vec![0u8; (width as usize) * (height as usize)];
        // SAFETY: `alpha` buffer lives longer than `ctx`, `kCGImageAlphaOnly` requires NULL color space.
        let ctx = unsafe {
            CGBitmapContextCreate(
                alpha.as_mut_ptr() as *mut c_void,
                width as usize,
                height as usize,
                8,
                width as usize,
                std::ptr::null(),
                K_CG_IMAGE_ALPHA_ONLY,
            )
        };
        if ctx.is_null() {
            return None;
        }
        unsafe {
            CGContextSetAllowsAntialiasing(ctx, antialias);
            CGContextSetShouldAntialias(ctx, antialias);
            CGContextSetAllowsFontSmoothing(ctx, false);
            CGContextSetShouldSmoothFonts(ctx, false);
            CGContextSetAlpha(ctx, 1.0);
            let pos = CGPoint {
                x: (-x0) as CGFloat,
                y: (-y0) as CGFloat,
            };
            CTFontDrawGlyphs(font, &gid, &pos, 1, ctx);
            CGContextRelease(ctx);
        }

        let (final_w, final_h, final_alpha) = if need_synth_bold && width > 0 && height > 0 {
            apply_synthetic_bold_alpha(&alpha, width, height, bold_radius, antialias)
        } else {
            (width, height, alpha)
        };

        Some(RasterizedGlyph {
            advance,
            left: x0,
            top: y1,
            width: final_w,
            height: final_h,
            alpha: final_alpha,
        })
    }

    fn get_or_create_font(
        &mut self,
        db: &fontdb::Database,
        face_id: fontdb::ID,
        fallback_bytes: &[u8],
        font_size: f32,
        synth_bold: bool,
        synth_italic: bool,
    ) -> Option<&CachedCtFont> {
        let size_clamped = font_size.clamp(1.0, 2048.0);
        let key = FontCacheKey {
            face_id,
            size_tenths: (size_clamped * 10.0).round() as u32,
            synth_bold,
            synth_italic,
        };
        if !self.fonts.contains_key(&key) {
            if self.fonts.len() > 256 {
                self.fonts.clear();
            }
            let created = self.create_font_uncached(
                db,
                face_id,
                fallback_bytes,
                size_clamped as CGFloat,
                synth_bold,
                synth_italic,
            );
            self.fonts.insert(key, created);
        }
        self.fonts.get(&key).and_then(|opt| opt.as_ref())
    }

    fn create_font_uncached(
        &mut self,
        db: &fontdb::Database,
        face_id: fontdb::ID,
        fallback_bytes: &[u8],
        size: CGFloat,
        synth_bold: bool,
        synth_italic: bool,
    ) -> Option<CachedCtFont> {
        let face = db.face(face_id)?;
        let ps_name = face.post_script_name.clone();
        let families: Vec<String> = face.families.iter().map(|(n, _)| n.clone()).collect();
        let file_path: Option<PathBuf> = match &face.source {
            fontdb::Source::File(p) | fontdb::Source::SharedFile(p, _) => Some(p.clone()),
            fontdb::Source::Binary(_) => None,
        };

        // CoreGraphics 与 swash 轮廓空间均为 Y 轴向上：正向 c 剪切使字形顶部向右倾斜。
        let shear_matrix = CGAffineTransform {
            a: 1.0,
            b: 0.0,
            c: SYNTH_ITALIC_SHEAR as CGFloat,
            d: 1.0,
            tx: 0.0,
            ty: 0.0,
        };
        let matrix_ptr = if synth_italic {
            &shear_matrix as *const CGAffineTransform
        } else {
            std::ptr::null()
        };

        // 1. 优先从磁盘文件 URL 解析精确描述符（完整支持多字重 variable TTC / hvgl，且不会误命中其他安装版本）
        if let Some(ref path) = file_path {
            if !self.file_descriptors.contains_key(path) {
                let descs = load_file_descriptors(path);
                self.file_descriptors.insert(path.clone(), descs);
            }
            if let Some(descs) = self.file_descriptors.get(path)
                && let Some(desc) = pick_best_descriptor(descs, &ps_name, &families, synth_bold)
                && let Some(font) = OwnedCf::new(unsafe {
                    CTFontCreateWithFontDescriptor(desc.as_ptr(), size, matrix_ptr)
                })
            {
                let used_native_bold = synth_bold
                    && ct_font_postscript_name(font.as_ptr())
                        .map(|n| {
                            let low = n.to_ascii_lowercase();
                            low.contains("semibold")
                                || low.contains("-bold")
                                || low.ends_with("bold")
                        })
                        .unwrap_or(false);
                return Some(CachedCtFont {
                    font,
                    used_native_bold,
                });
            }
        }

        // 2. 尝试通过系统注册字体名创建（即使 face 是 Source::Binary 也能直接命中 iOS/macOS 系统 PingFang）
        let mut sys_font = None;
        if !ps_name.is_empty() {
            sys_font = try_system_ct_font_by_name(&ps_name, &ps_name, &families, size, matrix_ptr);
        }
        if sys_font.is_none() {
            for fam in &families {
                if let Some(f) =
                    try_system_ct_font_by_name(fam, &ps_name, &families, size, matrix_ptr)
                {
                    sys_font = Some(f);
                    break;
                }
            }
        }
        if let Some(base_font) = sys_font {
            if synth_bold {
                // 尝试升级到系统真粗体/Semibold 变体
                // SAFETY: `base_font` is a valid `CTFontRef`.
                if let Some(bold_font) = OwnedCf::new(unsafe {
                    CTFontCreateCopyWithSymbolicTraits(
                        base_font.as_ptr(),
                        0.0,
                        matrix_ptr,
                        K_CT_FONT_TRAIT_BOLD,
                        K_CT_FONT_TRAIT_BOLD,
                    )
                }) {
                    return Some(CachedCtFont {
                        font: bold_font,
                        used_native_bold: true,
                    });
                }
            }
            return Some(CachedCtFont {
                font: base_font,
                used_native_bold: false,
            });
        }

        // 3. 兜底尝试从内存字节解析描述符（适用于标准内存 `.ttf`/`.otf`）
        let mem_descs = load_data_descriptors(fallback_bytes);
        if let Some(desc) = pick_best_descriptor(&mem_descs, &ps_name, &families, synth_bold)
            && let Some(font) = OwnedCf::new(unsafe {
                CTFontCreateWithFontDescriptor(desc.as_ptr(), size, matrix_ptr)
            })
        {
            return Some(CachedCtFont {
                font,
                used_native_bold: false,
            });
        }

        None
    }
}
