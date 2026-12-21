//! `.bundle` 笔刷资源包（ZIP）批量导入解析器。
//!
//! 自动扫描 `.bundle` 中的：
//! - `brushes/*`（`.gbr` / `.gih` / `.png` / `.svg`）笔尖资源；
//! - `patterns/*`（`.pat` / `.png` / `.jpg` / `.jpeg` / `.bmp` / `.webp`）纸张纹理资源；
//! - `paintoppresets/*.kpp` 与 `paintoppresets/*.myb` 笔刷预设，
//!
//! 建立包内外部资源索引（并合并调用方传入的 `extra_resources`），一次性完成全部笔刷预设
//! 到原生 `.mrb` 笔刷包的转换。

use std::collections::HashSet;
use std::io::{Cursor, Read};
use std::path::Path;

use crate::kpp::{
    KppImportResult, PresetExternalResources, convert_kpp_bytes_to_mrb_with_resources,
    extract_resource_basename,
};
use crate::myb::convert_myb_bytes_to_mrb;

/// `.bundle` 笔刷资源包批量导入结果。
#[derive(Debug, Clone)]
pub struct KppBundleImportResult {
    pub bundle_name: String,
    pub presets: Vec<KppImportResult>,
    pub patterns: Vec<(String, Vec<u8>)>,
    pub warnings: Vec<String>,
}

fn is_brush_tip_file(lower_path: &str) -> bool {
    lower_path.ends_with(".gbr")
        || lower_path.ends_with(".gih")
        || lower_path.ends_with(".png")
        || lower_path.ends_with(".svg")
}

fn is_pattern_file(lower_path: &str) -> bool {
    lower_path.ends_with(".pat")
        || lower_path.ends_with(".png")
        || lower_path.ends_with(".jpg")
        || lower_path.ends_with(".jpeg")
        || lower_path.ends_with(".bmp")
        || lower_path.ends_with(".webp")
}

/// 批量导入 `.bundle` ZIP 字节流。
pub fn import_kpp_bundle_bytes(
    bundle_bytes: &[u8],
    bundle_name: Option<&str>,
    extra_resources: Option<&PresetExternalResources>,
    used_ids: &mut HashSet<String>,
    used_names: &mut HashSet<String>,
) -> Result<KppBundleImportResult, String> {
    if bundle_bytes.is_empty() {
        return Err(".bundle 数据为空".to_string());
    }

    let cursor = Cursor::new(bundle_bytes);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|e| format!("无法解压 .bundle ZIP 包: {e}"))?;

    let mut resources = PresetExternalResources::new();
    let mut patterns: Vec<(String, Vec<u8>)> = Vec::new();
    let mut kpp_entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut myb_entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("读取 .bundle ZIP 条目 #{i} 失败: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let lower = name.to_ascii_lowercase();

        let is_brush = lower.starts_with("brushes/") && is_brush_tip_file(&lower);
        let is_pattern = lower.starts_with("patterns/") && is_pattern_file(&lower);
        let is_kpp = lower.starts_with("paintoppresets/") && lower.ends_with(".kpp");
        let is_myb = lower.starts_with("paintoppresets/") && lower.ends_with(".myb");

        if !is_brush && !is_pattern && !is_kpp && !is_myb {
            continue;
        }

        let mut data = Vec::new();
        entry
            .read_to_end(&mut data)
            .map_err(|e| format!("读取 .bundle 条目 '{name}' 失败: {e}"))?;

        if is_brush {
            resources.insert_brush(&name, data);
        } else if is_pattern {
            let base = extract_resource_basename(&name).to_string();
            resources.insert_pattern(&name, data.clone());
            patterns.push((base, data));
        } else if is_kpp {
            kpp_entries.push((name, data));
        } else if is_myb {
            myb_entries.push((name, data));
        }
    }

    if let Some(extra) = extra_resources {
        resources.merge_from(extra);
    }

    patterns.sort_by(|a, b| a.0.cmp(&b.0));
    kpp_entries.sort_by(|a, b| a.0.cmp(&b.0));
    myb_entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut presets = Vec::with_capacity(kpp_entries.len() + myb_entries.len());

    for (entry_path, data) in kpp_entries {
        let fname = extract_resource_basename(&entry_path);
        match convert_kpp_bytes_to_mrb_with_resources(
            &data,
            Some(fname),
            Some(&resources),
            used_ids,
            used_names,
        ) {
            Ok(res) => presets.push(res),
            Err(e) => warnings.push(format!("跳过无法解析的 KPP '{entry_path}': {e}")),
        }
    }

    for (entry_path, data) in myb_entries {
        let fname = extract_resource_basename(&entry_path);
        match convert_myb_bytes_to_mrb(&data, Some(fname), used_ids, used_names) {
            Ok(res) => presets.push(res),
            Err(e) => warnings.push(format!("跳过无法解析的 MYB '{entry_path}': {e}")),
        }
    }

    let resolved_name = bundle_name
        .and_then(|n| Path::new(n).file_stem())
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("kpp_bundle")
        .to_string();

    Ok(KppBundleImportResult {
        bundle_name: resolved_name,
        presets,
        patterns,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush_library::{BrushPackageCodec, BrushShapeFileType};
    use std::io::Write;

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= b as u32;
            for _ in 0..8 {
                if (crc & 1) != 0 {
                    crc = (crc >> 1) ^ 0xEDB8_8320;
                } else {
                    crc >>= 1;
                }
            }
        }
        !crc
    }

    fn build_kpp(xml: &str) -> Vec<u8> {
        let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
        let mut push_chunk = |ctype: &[u8; 4], data: &[u8]| {
            png.extend_from_slice(&(data.len() as u32).to_be_bytes());
            png.extend_from_slice(ctype);
            png.extend_from_slice(data);
            let mut crc_in = Vec::with_capacity(4 + data.len());
            crc_in.extend_from_slice(ctype);
            crc_in.extend_from_slice(data);
            png.extend_from_slice(&crc32(&crc_in).to_be_bytes());
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&1u32.to_be_bytes());
        ihdr.extend_from_slice(&1u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        push_chunk(b"IHDR", &ihdr);
        let mut tdata = b"preset\0".to_vec();
        tdata.extend_from_slice(xml.as_bytes());
        push_chunk(b"tEXt", &tdata);
        push_chunk(b"IEND", &[]);
        png
    }

    fn build_gbr(name: &str) -> Vec<u8> {
        let mut nb = name.as_bytes().to_vec();
        nb.push(0);
        let hsize = 28 + nb.len() as u32;
        let mut out = Vec::new();
        out.extend_from_slice(&hsize.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(b"GIMP");
        out.extend_from_slice(&10u32.to_be_bytes());
        out.extend_from_slice(&nb);
        out.extend_from_slice(&[0, 128, 255, 255]);
        out
    }

    fn build_gpat(name: &str) -> Vec<u8> {
        let mut nb = name.as_bytes().to_vec();
        nb.push(0);
        let hsize = 24 + nb.len() as u32;
        let mut out = Vec::new();
        out.extend_from_slice(&hsize.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(b"GPAT");
        out.extend_from_slice(&nb);
        out.extend_from_slice(&[30, 90, 150, 210]);
        out
    }

    #[test]
    fn import_synthetic_kpp_bundle_resolves_brushes_patterns_kpp_and_myb() {
        let gbr = build_gbr("BundleTip");
        let pat = build_gpat("BundlePaper");
        let kpp = build_kpp(
            r#"<Preset name="Bundle Chalk" paintopid="paintbrush">
  <param name="brush_definition"><![CDATA[<Brush type="gbr_brush" filename="BundleTip.gbr" spacing="0.15"/>]]></param>
  <param name="Texture/Pattern/Enabled">true</param>
  <param name="Texture/Pattern/PatternFileName">patterns/BundlePaper.pat</param>
</Preset>"#,
        );
        let myb = br#"{"version":3,"settings":{"hardness":{"base_value":0.8,"inputs":{}}}}"#;

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("brushes/BundleTip.gbr", opts).unwrap();
            zip.write_all(&gbr).unwrap();
            zip.start_file("patterns/BundlePaper.pat", opts).unwrap();
            zip.write_all(&pat).unwrap();
            zip.start_file("paintoppresets/Bundle_Chalk.kpp", opts)
                .unwrap();
            zip.write_all(&kpp).unwrap();
            zip.start_file("paintoppresets/Simple.myb", opts).unwrap();
            zip.write_all(myb).unwrap();
            zip.finish().unwrap();
        }
        let bundle_bytes = cursor.into_inner();

        let mut used_ids = HashSet::new();
        let mut used_names = HashSet::new();
        let res = import_kpp_bundle_bytes(
            &bundle_bytes,
            Some("My_Pack.bundle"),
            None,
            &mut used_ids,
            &mut used_names,
        )
        .expect("import bundle");

        assert_eq!(res.bundle_name, "My_Pack");
        assert!(res.warnings.is_empty());
        assert_eq!(res.patterns.len(), 1);
        assert_eq!(res.patterns[0].0, "BundlePaper.pat");
        assert_eq!(res.presets.len(), 2);

        let kpp_res = &res.presets[0];
        assert_eq!(kpp_res.preset.name, "Bundle Chalk");
        assert_eq!(kpp_res.preset.shape_id.as_deref(), Some("BundleTip"));
        assert!(kpp_res.embedded_shape.is_some());
        assert!(kpp_res.embedded_pattern_png.is_some());
        let decoded = BrushPackageCodec::decode(&kpp_res.package_bytes).expect("decode mrb");
        assert_eq!(decoded.shape_type, Some(BrushShapeFileType::Gbr));
        assert_eq!(decoded.shape_bytes.as_deref(), Some(gbr.as_slice()));

        let myb_res = &res.presets[1];
        assert_eq!(myb_res.preset.source_engine.as_deref(), Some("mypaint"));
    }
}
