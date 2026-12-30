use base64::Engine as _;

use super::png_xml::PNG_SIGNATURE;
use super::*;
use crate::brush_library::BrushShape;
use flate2::Compression;
use flate2::write::ZlibEncoder;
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

fn append_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

fn build_kpp_png_with_text(xml: &str, compressed: bool) -> Vec<u8> {
    let mut png = Vec::new();
    png.extend_from_slice(&PNG_SIGNATURE);
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    append_png_chunk(&mut png, b"IHDR", &ihdr);

    if compressed {
        let mut zdata = Vec::new();
        zdata.extend_from_slice(b"preset\0");
        zdata.push(0);
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(xml.as_bytes()).unwrap();
        let comp = enc.finish().unwrap();
        zdata.extend_from_slice(&comp);
        append_png_chunk(&mut png, b"zTXt", &zdata);
    } else {
        let mut tdata = Vec::new();
        tdata.extend_from_slice(b"preset\0");
        tdata.extend_from_slice(xml.as_bytes());
        append_png_chunk(&mut png, b"tEXt", &tdata);
    }

    append_png_chunk(&mut png, b"IEND", &[]);
    png
}

fn build_sample_gbr(name: &str) -> Vec<u8> {
    let mut nb = name.as_bytes().to_vec();
    nb.push(0);
    let hsize = 28 + nb.len() as u32;
    let mut out = Vec::new();
    out.extend_from_slice(&hsize.to_be_bytes());
    out.extend_from_slice(&2u32.to_be_bytes());
    out.extend_from_slice(&4u32.to_be_bytes());
    out.extend_from_slice(&4u32.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(b"GIMP");
    out.extend_from_slice(&15u32.to_be_bytes());
    out.extend_from_slice(&nb);
    out.extend_from_slice(&[200u8; 16]);
    out
}

#[test]
fn kpp_text_chunk_parses_full_pixel_masked_pattern_curves_and_hsv() {
    let tiny_pattern_png = build_kpp_png_with_text("<ignored/>", false);
    let tiny_pattern_b64 = base64::engine::general_purpose::STANDARD.encode(&tiny_pattern_png);

    let xml = format!(
        r#"<!DOCTYPE params>
<Preset name="KPP Watercolor Mask" paintopid="paintbrush">
  <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.18" useAutoSpacing="true" autoSpacingCoeff="0.75" isotropicSpacing="true" density="0.85" randomness="0.22"><MaskGenerator diameter="40" ratio="0.6" hfade="0.5" vfade="0.7" spikes="5" type="circle"/></Brush>]]></param>
  <param name="CompositeOp">multiply</param>
  <param name="PaintOpAction">1</param>
  <param name="OpacityValue">0.85</param>
  <param name="FlowValue">0.65</param>
  <param name="ScatterValue">0.32</param>
  <param name="PressureSize">true</param>
  <param name="CurveSize">0,0;0.35,0.1;1,1;</param>
  <param name="SizeSensor">&lt;params id="pressure"&gt;&lt;curve&gt;0,0;0.35,0.1;1,1;&lt;/curve&gt;&lt;/params&gt;</param>
  <param name="PressureOpacity">true</param>
  <param name="OpacitySensor">&lt;params id="sensorslist"&gt;&lt;params id="pressure"/&gt;&lt;params id="speed"/&gt;&lt;/params&gt;</param>
  <param name="CurveOpacity">0,0.2;1,1;</param>
  <param name="PressureRotation">true</param>
  <param name="RotationSensor">&lt;params id="drawingangle"/&gt;</param>
  <param name="PressureSpacing">true</param>
  <param name="SpacingSensor">&lt;params id="distance"/&gt;</param>
  <param name="CurveSpacing">0,0.3;1,0.9;</param>
  <param name="PressureScatter">true</param>
  <param name="ScatterSensor">&lt;params id="xtilt"/&gt;</param>
  <param name="HueValue">0.25</param>
  <param name="SaturationValue">0.15</param>
  <param name="ValueValue">0.10</param>
  <param name="PressureHue">true</param>
  <param name="HueSensor">&lt;params id="fuzzy"/&gt;</param>
  <param name="CurveHue">0,0.1;1,0.9;</param>
  <param name="MaskingBrush/Enabled">true</param>
  <param name="MaskingBrush/CompositeOp">subtract</param>
  <param name="MaskingBrush/Preset/OpacityValue">0.72</param>
  <param name="MaskingBrush/Preset/ScatterValue">0.45</param>
  <param name="MaskingBrush/Preset/RotationValue">0.35</param>
  <param name="MaskingBrush/Preset/brush_definition"><![CDATA[<Brush type="auto_brush" angle="0.78539816"><MaskGenerator diameter="20" ratio="0.5" hfade="0.4" vfade="0.6" type="rect"/></Brush>]]></param>
  <param name="Texture/Pattern/Enabled">true</param>
  <param name="Texture/Pattern/Scale">1.5</param>
  <param name="Texture/Pattern/Strength">0.68</param>
  <param name="Texture/Pattern/CutoffPolicy">1</param>
  <param name="Texture/Pattern/Invert">true</param>
  <param name="Texture/Pattern/PatternName">Custom Cold Paper</param>
  <param name="Texture/Pattern/Pattern">{tiny_pattern_b64}</param>
</Preset>"#
    );

    let kpp = build_kpp_png_with_text(&xml, false);
    let mut used_ids = HashSet::new();
    let mut used_names = HashSet::new();
    let res = convert_kpp_bytes_to_mrb(&kpp, Some("test.kpp"), &mut used_ids, &mut used_names)
        .expect("convert tEXt kpp");

    let p = &res.preset;
    assert_eq!(p.name, "KPP Watercolor Mask");
    assert_eq!(p.source_engine.as_deref(), Some("pixel"));
    assert!((p.spacing - 0.18).abs() < 1e-6);
    assert!(p.use_auto_spacing);
    assert!((p.auto_spacing_coeff - 0.75).abs() < 1e-6);
    assert!(p.isotropic_spacing);
    assert!((p.density - 0.85).abs() < 1e-6);
    assert!((p.randomness - 0.22).abs() < 1e-6);
    assert!((p.ratio - 0.6).abs() < 1e-6);
    assert!((p.hfade - 0.5).abs() < 1e-6);
    assert!((p.vfade - 0.7).abs() < 1e-6);
    assert!((p.hardness - 0.6).abs() < 1e-6);
    assert_eq!(p.spikes, 5);
    assert_eq!(p.blend_mode, CanvasLayerBlendMode::Multiply);
    assert_eq!(p.paint_mode, 1);
    assert!((p.opacity - 0.85).abs() < 1e-6);
    assert!((p.flow - 0.65).abs() < 1e-6);
    assert!((p.scatter - 0.32).abs() < 1e-6);

    assert!(p.size_dynamics_enabled);
    assert_eq!(p.size_curve, "0,0;0.35,0.1;1,1;");
    assert_eq!(p.size_sensor, "pressure");
    assert!(p.opacity_dynamics_enabled);
    assert_eq!(p.opacity_sensor, "pressure,speed");
    assert!(p.rotation_dynamics_enabled);
    assert_eq!(p.rotation_sensor, "drawingAngle");
    assert!(p.spacing_dynamics_enabled);
    assert_eq!(p.spacing_sensor, "distance");
    assert_eq!(p.spacing_curve, "0,0.3;1,0.9;");
    assert!(p.scatter_dynamics_enabled);
    assert_eq!(p.scatter_sensor, "tiltElevation");

    assert!(p.color_dynamics_enabled);
    assert!((p.hue_jitter - 0.25).abs() < 1e-6);
    assert!((p.saturation_jitter - 0.15).abs() < 1e-6);
    assert!((p.value_jitter - 0.10).abs() < 1e-6);
    assert!(p.hue_dynamics_enabled);
    assert_eq!(p.hue_sensor, "fuzzyDab");
    assert_eq!(p.hue_curve, "0,0.1;1,0.9;");

    assert!(p.masked_brush_enabled);
    assert_eq!(p.masked_brush_blend_mode, 1);
    assert_eq!(p.masked_brush_shape, BrushShape::Square);
    assert!((p.masked_brush_size_scale - 0.5).abs() < 1e-6);
    assert!((p.masked_brush_ratio - 0.5).abs() < 1e-6);
    assert!((p.masked_brush_hardness - 0.5).abs() < 1e-6);
    assert!((p.masked_brush_rotation - 45.0).abs() < 1e-3);
    assert!((p.masked_brush_rotation_jitter - 0.35).abs() < 1e-6);
    assert!((p.masked_brush_scatter - 0.45).abs() < 1e-6);
    assert!((p.masked_brush_opacity - 0.72).abs() < 1e-6);

    assert!(p.pattern_enabled);
    assert!((p.pattern_scale - 1.5).abs() < 1e-6);
    assert!((p.pattern_strength - 0.68).abs() < 1e-6);
    assert_eq!(p.pattern_mode, 2);
    assert!(p.pattern_invert);
    let (pat_name, pat_bytes) = res
        .embedded_pattern_png
        .expect("embedded pattern extracted");
    assert_eq!(pat_name, "Custom Cold Paper");
    assert_eq!(pat_bytes, tiny_pattern_png);

    let pkg = BrushPackageCodec::decode(&res.package_bytes).expect("decode generated mrb");
    assert!(pkg.preset.is_same_as(&res.preset));
}

#[test]
fn kpp_ztxt_chunk_and_predefined_gbr_fallback() {
    let xml = r#"<Preset name="Chalk GBR" paintopid="paintbrush">
  <param name="brush_definition">&lt;Brush type="gbr_brush" filename="chalk.gbr" spacing="0.25" ratio="0.8"/&gt;</param>
  <param name="CompositeOp">soft_light_svg</param>
  <param name="PaintOpAction">2</param>
  <param name="Texture/Pattern/Enabled">true</param>
  <param name="Texture/Pattern/PatternName">Canvas Weave 01</param>
  <param name="Texture/Pattern/Strength">0.4</param>
</Preset>"#;

    let kpp = build_kpp_png_with_text(xml, true);
    let mut used_ids = HashSet::new();
    let mut used_names = HashSet::new();
    let res = convert_kpp_bytes_to_mrb(&kpp, Some("chalk.kpp"), &mut used_ids, &mut used_names)
        .expect("convert zTXt kpp");

    assert_eq!(res.preset.name, "Chalk GBR");
    assert_eq!(res.preset.blend_mode, CanvasLayerBlendMode::SoftLight);
    assert_eq!(res.preset.paint_mode, 0);
    assert!((res.preset.spacing - 0.25).abs() < 1e-6);
    assert!((res.preset.ratio - 0.8).abs() < 1e-6);
    assert_eq!(res.preset.shape, BrushShape::Circle);
    assert_eq!(res.preset.pattern_id.as_deref(), Some("canvas_weave"));
    assert!(!res.warnings.is_empty());
}

#[test]
fn kpp_with_external_resources_colorsmudge_childsensor_and_eraser() {
    let gbr_main = build_sample_gbr("MainTip");
    let gbr_mask = build_sample_gbr("MaskTip");
    let pat_png = build_kpp_png_with_text("<p/>", false);
    let pat_double_b64 = base64::engine::general_purpose::STANDARD
        .encode(base64::engine::general_purpose::STANDARD.encode(&pat_png));

    let mut resources = PresetExternalResources::new();
    resources.insert_brush("brushes/MainTip.gbr", gbr_main.clone());
    resources.insert_brush("brushes/MaskTip.gbr", gbr_mask.clone());

    let xml = format!(
        r#"<Preset name="Wet Smudge" paintopid="colorsmudge">
  <param name="brush_definition"><![CDATA[<Brush type="gbr_brush" filename="MainTip.gbr" spacing="0.12" scale="1.5"/>]]></param>
  <param name="CompositeOp">erase</param>
  <param name="SmudgeRateValue">0.78</param>
  <param name="ColorRateValue">0.42</param>
  <param name="SmudgeRateMode">1</param>
  <param name="MergedPaint">true</param>
  <param name="PressureSize">false</param>
  <param name="SizeUseCurve">true</param>
  <param name="Pressureh">false</param>
  <param name="hValue">1</param>
  <param name="FlowUseCurve">true</param>
  <param name="FlowSensor"><![CDATA[<!DOCTYPE params><params id="sensorslist"><ChildSensor id="fuzzy"><curve>0,0.4;1,1;</curve></ChildSensor><ChildSensor id="pressure"><curve>0,0;1,1;</curve></ChildSensor></params>]]></param>
  <param name="MaskingBrush/Enabled">true</param>
  <param name="MaskingBrush/MaskingCompositeOp">darken</param>
  <param name="MaskingBrush/UseMasterSize">true</param>
  <param name="MaskingBrush/MasterSizeCoeff">0.65</param>
  <param name="MaskingBrush/Preset/brush_definition"><![CDATA[<Brush type="gbr_brush" filename="MaskTip.gbr"/>]]></param>
  <param name="Texture/Pattern/Enabled">true</param>
  <param name="Texture/Pattern/PatternFileName">bundle://Pack_4.bundle:patterns/Sand.png</param>
  <param name="Texture/Pattern/Pattern">{pat_double_b64}</param>
</Preset>"#
    );

    let kpp = build_kpp_png_with_text(&xml, false);
    let mut used_ids = HashSet::new();
    let mut used_names = HashSet::new();
    let res = convert_kpp_bytes_to_mrb_with_resources(
        &kpp,
        Some("wet.kpp"),
        Some(&resources),
        &mut used_ids,
        &mut used_names,
    )
    .expect("convert colorsmudge with resources");

    let p = &res.preset;
    assert!(p.is_eraser);
    assert_eq!(p.blend_mode, CanvasLayerBlendMode::Normal);
    assert!(p.smudge_enabled);
    assert!((p.smudge_rate - 0.78).abs() < 1e-6);
    assert!((p.color_rate - 0.42).abs() < 1e-6);
    assert!(p.smudge_dulling);
    assert!(p.smudge_overlay);
    assert_eq!(p.source_engine.as_deref(), Some("smudge"));
    // PressureSize=false 必须优先于 SizeUseCurve=true
    assert!(!p.size_dynamics_enabled);
    // Pressureh=false 时不能被 hValue=1 误激活色彩抖动
    assert!(!p.color_dynamics_enabled);
    assert!((p.hue_jitter - 0.0).abs() < 1e-6);
    // FlowUseCurve=true + ChildSensor 解析
    assert!(p.flow_dynamics_enabled);
    assert_eq!(p.flow_sensor, "fuzzyDab,pressure");
    assert_eq!(p.flow_curve, "0,0.4;1,1;");
    // Masked Brush + MasterSizeCoeff + 外部次笔尖
    assert!(p.masked_brush_enabled);
    assert_eq!(p.masked_brush_blend_mode, 2);
    assert!((p.masked_brush_size_scale - 0.65).abs() < 1e-6);
    assert_eq!(p.shape_id.as_deref(), Some("MainTip"));
    assert_eq!(p.masked_brush_shape_id.as_deref(), Some("MaskTip"));
    // 双层 base64 pattern 正确解出 PNG
    let (pat_name, pat_bytes) = res.embedded_pattern_png.expect("double b64 pattern");
    assert_eq!(pat_name, "Sand.png");
    assert_eq!(pat_bytes, pat_png);
    // .mrb 包完整包含主/次 .gbr 笔尖
    let decoded = BrushPackageCodec::decode(&res.package_bytes).expect("decode mrb zip");
    assert_eq!(decoded.shape_bytes.as_deref(), Some(gbr_main.as_slice()));
    assert_eq!(decoded.shape_type, Some(BrushShapeFileType::Gbr));
    assert_eq!(
        decoded.masked_shape_bytes.as_deref(),
        Some(gbr_mask.as_slice())
    );
    assert_eq!(decoded.masked_shape_type, Some(BrushShapeFileType::Gbr));
}

#[test]
fn kpp_zero_fade_soft_gauss_and_pixelart_sharpness_parsing() {
    // 1. Airbrush_eraser (id="soft", hfade=0, vfade=0, BuildUp, erase)
    let eraser_xml = r#"<Preset name="Airbrush_eraser" paintopid="paintbrush">
  <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.2"><MaskGenerator id="soft" type="circle" diameter="100" ratio="1" hfade="0" vfade="0" antialiasEdges="0"/></Brush>]]></param>
  <param name="CompositeOp">erase</param>
  <param name="PaintOpAction">1</param>
  <param name="OpacityValue">1</param>
  <param name="FlowValue">1</param>
  <param name="PressureOpacity">true</param>
  <param name="OpacityUseCurve">true</param>
</Preset>"#;
    let mut used_ids = HashSet::new();
    let mut used_names = HashSet::new();
    let res_e = convert_kpp_bytes_to_mrb(
        &build_kpp_png_with_text(eraser_xml, false),
        Some("Airbrush_eraser.kpp"),
        &mut used_ids,
        &mut used_names,
    )
    .expect("parse airbrush eraser");
    assert!(res_e.preset.is_eraser);
    assert_eq!(res_e.preset.paint_mode, 1);
    assert_eq!(res_e.preset.hfade, 0.0);
    assert_eq!(res_e.preset.vfade, 0.0);
    assert!(res_e.preset.opacity_dynamics_enabled);

    // 2. Ink_circle_05 (id="gauss", hfade=0, vfade=0, OpacityUseCurve=false must NOT enable opacity dynamics)
    let ink_xml = r#"<Preset name="Ink_circle_05" paintopid="paintbrush">
  <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.1"><MaskGenerator id="gauss" type="circle" diameter="5" ratio="1" hfade="0" vfade="0" antialiasEdges="0"/></Brush>]]></param>
  <param name="OpacityValue">1</param>
  <param name="PressureOpacity">true</param>
  <param name="OpacityUseCurve">false</param>
</Preset>"#;
    let res_i = convert_kpp_bytes_to_mrb(
        &build_kpp_png_with_text(ink_xml, false),
        Some("Ink_circle_05.kpp"),
        &mut used_ids,
        &mut used_names,
    )
    .expect("parse ink circle");
    assert!(!res_i.preset.opacity_dynamics_enabled);
    assert_eq!(res_i.preset.hfade, 0.0);
    assert_eq!(res_i.preset.vfade, 0.0);

    // 3. PixelArt_Round (id="default", hfade=0, vfade=0, PressureSharpness=true -> hard pixel tip)
    let px_xml = r#"<Preset name="PixelArt_Round" paintopid="paintbrush">
  <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.05"><MaskGenerator id="default" type="circle" diameter="12" ratio="1" hfade="0" vfade="0" antialiasEdges="0"/></Brush>]]></param>
  <param name="PressureSharpness">true</param>
  <param name="Sharpness/threshold">1</param>
</Preset>"#;
    let res_p = convert_kpp_bytes_to_mrb(
        &build_kpp_png_with_text(px_xml, false),
        Some("PixelArt_Round.kpp"),
        &mut used_ids,
        &mut used_names,
    )
    .expect("parse pixelart round");
    assert!(res_p.preset.snap_to_pixel);
    assert_eq!(res_p.preset.antialias_level, 0);
    assert_eq!(res_p.preset.hfade, 1.0);
    assert_eq!(res_p.preset.vfade, 1.0);
}

#[test]
fn kpp_import_preserves_sanitized_id_and_cleans_display_name() {
    let xml = r#"<Preset name="j)_WaterC_Basic_Lines-Dry" paintopid="paintbrush">
  <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.1"><MaskGenerator id="default" type="circle" diameter="20" ratio="1" hfade="0.8" vfade="0.8"/></Brush>]]></param>
</Preset>"#;
    let mut used_ids = HashSet::new();
    let mut used_names = HashSet::new();
    let res = convert_kpp_bytes_to_mrb(
        &build_kpp_png_with_text(xml, false),
        Some("j)_WaterC_Basic_Lines-Dry.kpp"),
        &mut used_ids,
        &mut used_names,
    )
    .expect("parse waterc kpp");
    assert_eq!(res.preset.id, "j__WaterC_Basic_Lines-Dry");
    assert_eq!(res.preset.name, "Watercolor Basic Lines-Dry");
}
