use crate::plugin_store::StoreListing;

use super::loader::sanitize_archive_rel_path;
use super::{PendingBrushPackageImport, PendingPalettePackageImport};

pub fn sanitize_brush_pack_id(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = false;
    for ch in raw.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
            out.push(lower);
            prev_sep = false;
        } else if (lower == '-' || lower == '_') && !prev_sep && !out.is_empty() {
            out.push(lower);
            prev_sep = true;
        } else if (lower.is_whitespace() || lower == '.') && !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    let trimmed = out.trim_matches(|c| c == '_' || c == '-').to_string();
    if trimmed.is_empty() {
        "brush_pack".to_string()
    } else if trimmed.len() > 64 {
        trimmed[..64]
            .trim_matches(|c| c == '_' || c == '-')
            .to_string()
    } else {
        trimmed
    }
}

pub fn count_brushes_in_bundle_zip(bytes: &[u8]) -> u32 {
    let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
        return 0;
    };
    let mut count = 0u32;
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            if entry.is_dir() {
                continue;
            }
            let lower = entry.name().replace('\\', "/").to_ascii_lowercase();
            if lower.ends_with(".kpp") || lower.ends_with(".myb") {
                count = count.saturating_add(1);
            }
        }
    }
    count
}

pub fn extract_first_kpp_from_bundle_zip(bytes: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut kpp_names: Vec<(String, usize)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            if !entry.is_dir() {
                let name = entry.name().replace('\\', "/");
                if name.to_ascii_lowercase().ends_with(".kpp") {
                    kpp_names.push((name, i));
                }
            }
        }
    }
    kpp_names.sort_by(|a, b| a.0.cmp(&b.0));
    let idx = kpp_names.first()?.1;
    let mut entry = archive.by_index(idx).ok()?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).ok()?;
    buf.starts_with(b"\x89PNG").then_some(buf)
}

pub(super) fn zip_has_plugin_manifest(bytes: &[u8]) -> bool {
    let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
        return false;
    };
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            if entry.is_dir() {
                continue;
            }
            let Ok(rel) = sanitize_archive_rel_path(entry.name()) else {
                continue;
            };
            let comps: Vec<_> = rel.components().collect();
            if comps.len() <= 2 {
                let fname = rel.file_name().and_then(|s| s.to_str());
                if fname == Some("pack.json") || fname == Some("plugin.json") {
                    return true;
                }
            }
        }
    }
    false
}

pub(super) fn detect_single_brush_payload(
    bytes: &[u8],
    source_file_name: Option<&str>,
    expected_store: Option<&StoreListing>,
) -> Option<&'static str> {
    if bytes.is_empty() {
        return None;
    }
    let ext_hint = source_file_name
        .and_then(|s| s.rsplit('.').next())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let kind_hint = expected_store
        .map(|s| s.kind.trim().to_ascii_lowercase())
        .unwrap_or_default();

    let trimmed_bom = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };

    if trimmed_bom.starts_with(b"MRB-TEXT") {
        return Some("mrb");
    }
    if bytes.len() >= 8 && &bytes[..4] == b"\x89PNG" {
        if ext_hint == "kpp"
            || kind_hint == "brush_kpp"
            || expected_store.is_some_and(StoreListing::is_brush_package)
        {
            return Some("kpp");
        }
        return Some("kpp");
    }
    if bytes.len() >= 4 && &bytes[..2] == b"PK" {
        if zip_has_plugin_manifest(bytes) {
            return None;
        }
        if ext_hint == "bundle"
            || kind_hint == "brush_bundle"
            || count_brushes_in_bundle_zip(bytes) > 0
        {
            return Some("bundle");
        }
        if ext_hint == "mrb" || kind_hint == "brush_mrb" {
            return Some("mrb");
        }
        if misa_rin_formats::brush_library::BrushPackageCodec::decode(bytes).is_ok() {
            return Some("mrb");
        }
        return None;
    }
    let first_non_ws = trimmed_bom
        .iter()
        .copied()
        .find(|b| !b.is_ascii_whitespace());
    if first_non_ws == Some(b'{') && (ext_hint == "myb" || kind_hint == "brush_myb") {
        return Some("myb");
    }
    None
}

pub(super) fn detect_single_palette_payload(
    bytes: &[u8],
    source_file_name: Option<&str>,
    expected_store: Option<&StoreListing>,
) -> Option<&'static str> {
    if bytes.is_empty() {
        return None;
    }
    let ext_hint = source_file_name
        .and_then(|s| s.rsplit('.').next())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let kind_hint = expected_store
        .map(|s| s.kind.trim().to_ascii_lowercase())
        .unwrap_or_default();

    let trimmed_bom = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };

    // Never hijack ZIP archives here; `.msr` / `.zip` archives go through standard manifest extraction.
    if bytes.len() >= 4 && &bytes[..2] == b"PK" {
        return None;
    }

    let head = String::from_utf8_lossy(&trimmed_bom[..trimmed_bom.len().min(64)]);
    if ext_hint == "gpl"
        || kind_hint == "palette_gpl"
        || head
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("gimp palette")
    {
        if misa_rin_formats::palette::import_palette(bytes, "gpl", None).is_ok() {
            return Some("gpl");
        }
    }

    if ext_hint == "ase"
        || ext_hint == "aseprite"
        || kind_hint == "palette_ase"
        || (bytes.len() >= 128 && u16::from_le_bytes([bytes[4], bytes[5]]) == 0xA5E0)
    {
        if misa_rin_formats::palette::import_palette(bytes, "ase", None).is_ok() {
            return Some("ase");
        }
    }

    let first_non_ws = trimmed_bom
        .iter()
        .copied()
        .find(|b| !b.is_ascii_whitespace());
    if first_non_ws == Some(b'{')
        && (ext_hint == "json"
            || kind_hint == "palette_json"
            || expected_store.is_some_and(StoreListing::is_palette_package))
        && misa_rin_formats::palette::import_palette(bytes, "json", None).is_ok()
    {
        return Some("json");
    }

    None
}

pub(crate) fn is_reserved_non_palette_json_name(lower_path: &str) -> bool {
    let fname = lower_path.rsplit(['/', '\\']).next().unwrap_or(lower_path);
    matches!(
        fname,
        "pack.json"
            | "plugin.json"
            | "plugins.json"
            | "plugins_entry.json"
            | "brush_lang.json"
            | "palette_lang.json"
            | "bucket_textures.json"
    ) || fname.ends_with("_meta.json")
        || fname.ends_with("_lang.json")
}

pub(crate) fn extract_palette_import_from_files(
    plugin_id: &str,
    title: &str,
    files: &[(String, Vec<u8>)],
) -> (PendingPalettePackageImport, String, u32) {
    let mut palette_files = Vec::new();
    let mut has_json = false;
    let mut has_gpl = false;
    let mut has_ase = false;
    let mut total_colors = 0u32;

    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));

    for (path, data) in sorted {
        let norm = path.replace('\\', "/");
        let lower = norm.to_ascii_lowercase();
        if lower.starts_with("media/") || lower.starts_with("screenshots/") {
            continue;
        }
        if lower.ends_with(".gpl") {
            if let Ok(pal) = misa_rin_formats::palette::import_palette(data, "gpl", None) {
                has_gpl = true;
                total_colors = total_colors.saturating_add(pal.colors.len() as u32);
                palette_files.push((norm, data.clone()));
            }
        } else if lower.ends_with(".ase") || lower.ends_with(".aseprite") {
            if let Ok(pal) = misa_rin_formats::palette::import_palette(data, "ase", None) {
                has_ase = true;
                total_colors = total_colors.saturating_add(pal.colors.len() as u32);
                palette_files.push((norm, data.clone()));
            }
        } else if lower.ends_with(".json") && !is_reserved_non_palette_json_name(&lower) {
            if let Ok(pal) = misa_rin_formats::palette::import_palette(data, "json", None) {
                has_json = true;
                total_colors = total_colors.saturating_add(pal.colors.len() as u32);
                palette_files.push((norm, data.clone()));
            }
        }
    }

    let kind_cnt = (has_json as u8) + (has_gpl as u8) + (has_ase as u8);
    let palette_format = if kind_cnt > 1 {
        "mixed"
    } else if has_gpl {
        "gpl"
    } else if has_ase {
        "ase"
    } else {
        "json"
    }
    .to_string();

    (
        PendingPalettePackageImport {
            plugin_id: plugin_id.to_string(),
            title: title.to_string(),
            palette_files,
        },
        palette_format,
        total_colors,
    )
}

/// Render an anti-aliased `width × height` RGBA8888 procedural bento/grid swatch icon for a palette.
pub fn render_procedural_palette_icon_rgba(
    colors: &[misa_rin_formats::palette::PaletteColor],
    width: u32,
    height: u32,
) -> Vec<u8> {
    let w = width.max(32) as usize;
    let h = height.max(32) as usize;
    let mut out = vec![0u8; w * h * 4];

    let fallback = [
        misa_rin_formats::palette::PaletteColor::from_rgb(0x5E, 0x57, 0x58),
        misa_rin_formats::palette::PaletteColor::from_rgb(0xFD, 0xF2, 0xEB),
        misa_rin_formats::palette::PaletteColor::from_rgb(0xF7, 0xB2, 0xB0),
        misa_rin_formats::palette::PaletteColor::from_rgb(0xC7, 0xE4, 0xFA),
    ];
    let list: &[misa_rin_formats::palette::PaletteColor] =
        if colors.is_empty() { &fallback } else { colors };

    let sdf_round_rect = |px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32| -> f32 {
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let hx = ((x1 - x0) * 0.5 - r).max(0.0);
        let hy = ((y1 - y0) * 0.5 - r).max(0.0);
        let dx = (px - cx).abs() - hx;
        let dy = (py - cy).abs() - hy;
        let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
        let inside = dx.max(dy).min(0.0);
        outside + inside - r
    };

    let blend_over = |dst: &mut [u8], sr: u8, sg: u8, sb: u8, sa_f: f32| {
        let sa = sa_f.clamp(0.0, 1.0);
        if sa <= 0.001 {
            return;
        }
        let da = dst[3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 0.001 {
            return;
        }
        let sr_f = sr as f32 / 255.0;
        let sg_f = sg as f32 / 255.0;
        let sb_f = sb as f32 / 255.0;
        let dr_f = dst[0] as f32 / 255.0;
        let dg_f = dst[1] as f32 / 255.0;
        let db_f = dst[2] as f32 / 255.0;
        let r = (sr_f * sa + dr_f * da * (1.0 - sa)) / out_a;
        let g = (sg_f * sa + dg_f * da * (1.0 - sa)) / out_a;
        let b = (sb_f * sa + db_f * da * (1.0 - sa)) / out_a;
        dst[0] = (r * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[1] = (g * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[2] = (b * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    };

    let wf = w as f32;
    let hf = h as f32;
    let pad_outer = wf * 0.045;
    let card_r = wf * 0.19;

    // Outer dark studio container with soft radial glow + crisp hairline border.
    for y in 0..h {
        let py = y as f32 + 0.5;
        for x in 0..w {
            let px = x as f32 + 0.5;
            let d = sdf_round_rect(
                px,
                py,
                pad_outer,
                pad_outer,
                wf - pad_outer,
                hf - pad_outer,
                card_r,
            );
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                let u = px / wf;
                let v = py / hf;
                let glow =
                    (1.0 - ((u - 0.28).powi(2) + (v - 0.22).powi(2)).sqrt() * 1.15).clamp(0.0, 1.0);
                let bg_r = (26.0 + glow * 14.0).round() as u8;
                let bg_g = (28.0 + glow * 15.0).round() as u8;
                let bg_b = (35.0 + glow * 18.0).round() as u8;
                let idx = (y * w + x) * 4;
                blend_over(&mut out[idx..idx + 4], bg_r, bg_g, bg_b, cov);

                let border_cov = (1.1 - (d + 0.8).abs()).clamp(0.0, 1.0) * cov;
                if border_cov > 0.0 {
                    blend_over(&mut out[idx..idx + 4], 96, 104, 124, border_cov * 0.45);
                }
            }
        }
    }

    // Determine clean grid dimensions for up to 25 swatches inside the studio container.
    let shown = list.len().min(25);
    let cols = (shown as f32).sqrt().ceil().max(2.0) as usize;
    let rows = shown.div_ceil(cols).max(1);
    let inner_pad = wf * 0.145;
    let avail_w = wf - inner_pad * 2.0;
    let avail_h = hf - inner_pad * 2.0;
    let gap = (wf * 0.028).max(2.0);
    let cell_w = ((avail_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(4.0);
    let cell_h = ((avail_h - gap * (rows.saturating_sub(1) as f32)) / rows as f32).max(4.0);
    let tile_r = (cell_w.min(cell_h) * 0.26).clamp(2.0, wf * 0.06);

    for i in 0..shown {
        let r_idx = i / cols;
        let c_idx = i % cols;
        let row_items = if r_idx + 1 == rows {
            shown - r_idx * cols
        } else {
            cols
        };
        let row_total_w = row_items as f32 * cell_w + (row_items.saturating_sub(1) as f32) * gap;
        let row_x0 = inner_pad + (avail_w - row_total_w) * 0.5;
        let x0 = row_x0 + c_idx as f32 * (cell_w + gap);
        let y0 = inner_pad + r_idx as f32 * (cell_h + gap);
        let x1 = x0 + cell_w;
        let y1 = y0 + cell_h;
        let col = list[i];

        let min_x = (x0 - 3.0).floor().max(0.0) as usize;
        let max_x = (x1 + 3.0).ceil().min(wf) as usize;
        let min_y = (y0 - 3.0).floor().max(0.0) as usize;
        let max_y = (y1 + 5.0).ceil().min(hf) as usize;

        for y in min_y..max_y {
            let py = y as f32 + 0.5;
            for x in min_x..max_x {
                let px = x as f32 + 0.5;
                let idx = (y * w + x) * 4;
                // Subtle drop shadow
                let sd = sdf_round_rect(px, py - 1.5, x0, y0, x1, y1, tile_r);
                let scov = ((2.2 - sd) / 2.6).clamp(0.0, 1.0);
                if scov > 0.0 {
                    blend_over(&mut out[idx..idx + 4], 8, 9, 12, scov * 0.28);
                }
                // Swatch fill
                let td = sdf_round_rect(px, py, x0, y0, x1, y1, tile_r);
                let tcov = (0.5 - td).clamp(0.0, 1.0);
                if tcov > 0.0 {
                    let alpha = (col.a as f32 / 255.0) * tcov;
                    blend_over(&mut out[idx..idx + 4], col.r, col.g, col.b, alpha);
                    // Crisp inner highlight rim so very dark or very light tiles stay legible
                    let rim = (1.0 - (td + 0.55).abs()).clamp(0.0, 1.0) * tcov;
                    if rim > 0.0 {
                        blend_over(&mut out[idx..idx + 4], 255, 255, 255, rim * 0.16);
                    }
                }
            }
        }
    }

    out
}

pub(super) fn extract_brush_import_from_files(
    plugin_id: &str,
    title: &str,
    files: &[(String, Vec<u8>)],
) -> (PendingBrushPackageImport, String, u32) {
    let mut brush_files = Vec::new();
    let mut external_brushes = Vec::new();
    let mut external_patterns = Vec::new();
    let mut has_mrb = false;
    let mut has_kpp = false;
    let mut brush_count = 0u32;

    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));

    for (path, data) in sorted {
        let norm = path.replace('\\', "/");
        let lower = norm.to_ascii_lowercase();
        if lower.starts_with("brushes/") || lower.starts_with("tips/") {
            if lower.ends_with(".gbr")
                || lower.ends_with(".gih")
                || lower.ends_with(".png")
                || lower.ends_with(".svg")
            {
                external_brushes.push((norm, data.clone()));
                continue;
            }
        }
        if lower.starts_with("patterns/") {
            if lower.ends_with(".pat")
                || lower.ends_with(".png")
                || lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".bmp")
                || lower.ends_with(".webp")
            {
                external_patterns.push((norm, data.clone()));
                continue;
            }
        }
        if lower.ends_with(".mrb") {
            has_mrb = true;
            brush_count = brush_count.saturating_add(1);
            brush_files.push((norm, data.clone()));
        } else if lower.ends_with(".kpp") || lower.ends_with(".myb") {
            has_kpp = true;
            brush_count = brush_count.saturating_add(1);
            brush_files.push((norm, data.clone()));
        } else if lower.ends_with(".bundle") {
            has_kpp = true;
            brush_count = brush_count.saturating_add(count_brushes_in_bundle_zip(data).max(1));
            brush_files.push((norm, data.clone()));
        }
    }

    let brush_format = match (has_mrb, has_kpp) {
        (true, true) => "mixed",
        (false, true) => "kpp",
        _ => "mrb",
    }
    .to_string();

    (
        PendingBrushPackageImport {
            plugin_id: plugin_id.to_string(),
            title: title.to_string(),
            brush_files,
            external_brushes,
            external_patterns,
        },
        brush_format,
        brush_count,
    )
}
