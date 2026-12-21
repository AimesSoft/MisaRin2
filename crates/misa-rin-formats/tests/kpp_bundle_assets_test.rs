//! 全量 `.bundle` / `.kpp` / `.myb` / `.gbr` / `.gih` / `.pat` 资产格式级验证测试。
//! - 包含始终运行的自包含合成 `.bundle` 与柔边/锐化笔尖往返测试；
//! - 若通过环境变量 `MISARIN_KPP_BUNDLE_TEST_DIR` 指定外部资源目录，则额外执行全量目录扫描验证。

use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use misa_rin_formats::brush_library::{
    BrushPackageCodec, BrushShapeFileType, rasterize_brush_shape,
};
use misa_rin_formats::gbr::{decode_gbr, decode_gih};
use misa_rin_formats::kpp::{PresetExternalResources, convert_kpp_bytes_to_mrb_with_resources};
use misa_rin_formats::kpp_bundle::import_kpp_bundle_bytes;
use misa_rin_formats::myb::convert_myb_bytes_to_mrb;
use misa_rin_formats::pattern_library::{BrushPatternLibrary, decode_pat_to_gray};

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

#[test]
fn verify_synthetic_kpp_bundle_engines_and_roundtrip() {
    let presets_xml = [
        (
            "paintoppresets/Airbrush_Eraser.kpp",
            r#"<Preset name="Airbrush Eraser" paintopid="paintbrush">
  <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.2"><MaskGenerator id="soft" type="circle" diameter="100" ratio="1" hfade="0" vfade="0" antialiasEdges="0"/></Brush>]]></param>
  <param name="CompositeOp">erase</param>
  <param name="PaintOpAction">1</param>
  <param name="OpacityValue">1</param>
  <param name="FlowValue">1</param>
</Preset>"#,
            "pixel",
        ),
        (
            "paintoppresets/Wet_Smudge.kpp",
            r#"<Preset name="Wet Smudge" paintopid="colorsmudge">
  <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.12"><MaskGenerator id="gauss" type="circle" diameter="40" ratio="1" hfade="0.5" vfade="0.5"/></Brush>]]></param>
  <param name="SmudgeRateValue">0.75</param>
  <param name="ColorRateValue">0.35</param>
</Preset>"#,
            "smudge",
        ),
        (
            "paintoppresets/PixelArt_Round.kpp",
            r#"<Preset name="PixelArt Round" paintopid="paintbrush">
  <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.05"><MaskGenerator id="default" type="circle" diameter="16" ratio="1" hfade="0" vfade="0" antialiasEdges="0"/></Brush>]]></param>
  <param name="PressureSharpness">true</param>
</Preset>"#,
            "pixel",
        ),
    ];

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default();
        for (path, xml, _) in &presets_xml {
            zip.start_file(*path, opts).unwrap();
            zip.write_all(&build_kpp(xml)).unwrap();
        }
        zip.finish().unwrap();
    }

    let mut used_ids = HashSet::new();
    let mut used_names = HashSet::new();
    let res = import_kpp_bundle_bytes(
        &cursor.into_inner(),
        Some("Synthetic_Pack.bundle"),
        None,
        &mut used_ids,
        &mut used_names,
    )
    .expect("import synthetic bundle");

    assert_eq!(res.bundle_name, "Synthetic_Pack");
    assert_eq!(res.presets.len(), presets_xml.len());
    for item in &res.presets {
        let p = &item.preset;
        assert!(p.opacity >= 0.05);
        assert!(p.flow >= 0.05);
        assert!(p.source_engine.is_some());
        let decoded = BrushPackageCodec::decode(&item.package_bytes).expect("decode mrb");
        assert!(decoded.preset.is_same_as(p));
    }
}

#[test]
fn verify_external_bundle_directory_if_configured() {
    let Ok(root_str) = std::env::var("MISARIN_KPP_BUNDLE_TEST_DIR") else {
        return;
    };
    let root = Path::new(&root_str);
    if !root.exists() {
        return;
    }

    let mut global_resources = PresetExternalResources::new();
    let mut pat_lib = BrushPatternLibrary::new();

    if let Ok(entries) = fs::read_dir(root.join("brushes")) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let (Some(name), Ok(bytes)) =
                    (p.file_name().and_then(|n| n.to_str()), fs::read(&p))
                {
                    global_resources.insert_brush(name, bytes);
                }
            }
        }
    }
    if let Ok(entries) = fs::read_dir(root.join("patterns")) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let (Some(name), Ok(bytes)) =
                    (p.file_name().and_then(|n| n.to_str()), fs::read(&p))
                {
                    let lower = name.to_ascii_lowercase();
                    if lower.ends_with(".pat") {
                        let (_, w, h, gray) = decode_pat_to_gray(&bytes)
                            .unwrap_or_else(|e| panic!("pat {name}: {e}"));
                        assert!(w > 0 && h > 0 && gray.len() == (w * h) as usize);
                    }
                    if lower.ends_with(".pat") || lower.ends_with(".png") {
                        let _ = pat_lib.import_pattern_bytes(name, &bytes);
                        global_resources.insert_pattern(name, bytes);
                    }
                }
            }
        }
    }

    let bundles_dir = root.join("bundles");
    let mut bundle_paths = Vec::new();
    if let Ok(entries) = fs::read_dir(&bundles_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("bundle"))
            {
                bundle_paths.push(p);
            }
        }
    }
    bundle_paths.sort();

    for bpath in &bundle_paths {
        let bname = bpath.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let bytes = fs::read(bpath).expect("read bundle");
        let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).expect("open zip");
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).expect("zip entry");
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_string();
            let lower = name.to_ascii_lowercase();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).expect("read entry");

            if lower.starts_with("brushes/") {
                global_resources.insert_brush(&name, data.clone());
                if lower.ends_with(".gbr") {
                    let frame =
                        decode_gbr(&data).unwrap_or_else(|e| panic!("gbr {bname}:{name}: {e}"));
                    assert!(frame.width > 0 && frame.height > 0);
                    let raster = rasterize_brush_shape(&name, &data, BrushShapeFileType::Gbr, None)
                        .unwrap_or_else(|e| panic!("rasterize gbr {name}: {e}"));
                    assert_eq!(raster.alpha.len(), (raster.width * raster.height) as usize);
                } else if lower.ends_with(".gih") {
                    let gih =
                        decode_gih(&data).unwrap_or_else(|e| panic!("gih {bname}:{name}: {e}"));
                    assert!(!gih.frames.is_empty());
                    let _ = rasterize_brush_shape(&name, &data, BrushShapeFileType::Gih, None)
                        .unwrap_or_else(|e| panic!("rasterize gih {name}: {e}"));
                } else if lower.ends_with(".png") {
                    let _ = rasterize_brush_shape(&name, &data, BrushShapeFileType::Png, None)
                        .unwrap_or_else(|e| panic!("rasterize png {bname}:{name}: {e}"));
                } else if lower.ends_with(".svg") {
                    let raster =
                        rasterize_brush_shape(&name, &data, BrushShapeFileType::Svg, Some(64))
                            .unwrap_or_else(|e| panic!("rasterize svg {bname}:{name}: {e}"));
                    assert_eq!(raster.width, 64);
                }
            } else if lower.starts_with("patterns/") {
                if lower.ends_with(".pat") {
                    let (_, w, h, gray) = decode_pat_to_gray(&data)
                        .unwrap_or_else(|e| panic!("pat {bname}:{name}: {e}"));
                    assert!(w > 0 && h > 0 && gray.len() == (w * h) as usize);
                }
                if lower.ends_with(".pat") || lower.ends_with(".png") {
                    let _ = pat_lib.import_pattern_bytes(&name, &data);
                    global_resources.insert_pattern(&name, data);
                }
            }
        }
    }

    let mut used_ids = HashSet::new();
    let mut used_names = HashSet::new();
    for bpath in &bundle_paths {
        let bname = bpath.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let bytes = fs::read(bpath).expect("read bundle");
        let res = import_kpp_bundle_bytes(
            &bytes,
            Some(bname),
            Some(&global_resources),
            &mut used_ids,
            &mut used_names,
        )
        .unwrap_or_else(|e| panic!("import bundle {bname}: {e}"));
        assert!(
            res.warnings.is_empty(),
            "warnings in {bname}: {:?}",
            res.warnings
        );
        for item in &res.presets {
            let p = &item.preset;
            assert!(p.opacity >= 0.05);
            assert!(p.flow >= 0.05);
            assert!((0.02..=2.5).contains(&p.spacing));
            assert!(p.source_engine.is_some());
            let decoded = BrushPackageCodec::decode(&item.package_bytes)
                .unwrap_or_else(|e| panic!("mrb roundtrip decode for {}: {e}", p.name));
            assert!(decoded.preset.is_same_as(p));
        }
    }

    let loose_dir = root.join("paintoppresets");
    if let Ok(entries) = fs::read_dir(&loose_dir) {
        let mut loose_files: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        loose_files.sort();
        for path in loose_files {
            let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let lower = fname.to_ascii_lowercase();
            let bytes = fs::read(&path).expect("read preset");
            if lower.ends_with(".kpp") {
                let item = convert_kpp_bytes_to_mrb_with_resources(
                    &bytes,
                    Some(fname),
                    Some(&global_resources),
                    &mut used_ids,
                    &mut used_names,
                )
                .unwrap_or_else(|e| panic!("loose kpp {fname}: {e}"));
                let decoded =
                    BrushPackageCodec::decode(&item.package_bytes).expect("decode loose mrb");
                assert!(decoded.preset.is_same_as(&item.preset));
            } else if lower.ends_with(".myb") {
                let item =
                    convert_myb_bytes_to_mrb(&bytes, Some(fname), &mut used_ids, &mut used_names)
                        .unwrap_or_else(|e| panic!("loose myb {fname}: {e}"));
                assert_eq!(item.preset.source_engine.as_deref(), Some("mypaint"));
                let decoded =
                    BrushPackageCodec::decode(&item.package_bytes).expect("decode myb mrb");
                assert!(decoded.preset.is_same_as(&item.preset));
            }
        }
    }
}
