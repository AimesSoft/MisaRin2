//! `.kpp` 笔刷预设解析器与 `.mrb` 转换器。
//!
//! `.kpp` 本质为标准 PNG 文件，在其 `tEXt` / `zTXt` / `iTXt` 文本块中内嵌
//! 关键字为 `"preset"` 的 XML 配置字符串。本模块纯 Rust 解析 PNG 块与 KPP XML，
//! 完整映射像素笔刷 / 湿色涂抹等引擎参数、主/次外部笔尖（`.gbr`/`.gih`/`.png`/`.svg`）、
//! 自动间距、11 通道动态传感器曲线（含 `<params id="sensorslist">` / `<ChildSensor>`）、
//! Masked Brush 双笔尖遮罩、Pattern 纸张纹理（含双层 base64 与外部 `.pat`/`.png` 关联）、
//! 橡皮擦与 27 种混合模式及 HSV 色彩抖动，并打包为 MisaRin2 `.mrb` 笔刷包。

use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::io::Read;
use std::path::Path;

use base64::Engine as _;
use flate2::read::ZlibDecoder;

use crate::brush_library::{
    clean_imported_brush_name, sanitize_file_id, unique_id, unique_name, BrushPackageCodec,
    BrushPreset, BrushShape, BrushShapeFileType,
};
use crate::rin::CanvasLayerBlendMode;

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// 外部笔尖与纸张纹理资源池（按文件名或小写文件名查找）。
#[derive(Debug, Clone, Default)]
pub struct PresetExternalResources {
    pub brushes: HashMap<String, Vec<u8>>,
    pub patterns: HashMap<String, Vec<u8>>,
}

impl PresetExternalResources {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_brush(&mut self, name_or_path: &str, bytes: Vec<u8>) {
        let base = extract_resource_basename(name_or_path);
        if !base.is_empty() {
            self.brushes.insert(base.to_string(), bytes);
        }
    }

    pub fn insert_pattern(&mut self, name_or_path: &str, bytes: Vec<u8>) {
        let base = extract_resource_basename(name_or_path);
        if !base.is_empty() {
            self.patterns.insert(base.to_string(), bytes);
        }
    }

    /// 将另一资源池中的缺失项合并到当前资源池（已存在条目优先保留）。
    pub fn merge_from(&mut self, other: &PresetExternalResources) {
        let existing_brushes: HashSet<String> = self
            .brushes
            .keys()
            .map(|k| extract_resource_basename(k).to_ascii_lowercase())
            .collect();
        for (k, v) in &other.brushes {
            let norm = extract_resource_basename(k).to_ascii_lowercase();
            if !norm.is_empty() && !existing_brushes.contains(&norm) {
                self.brushes.insert(k.clone(), v.clone());
            }
        }
        let existing_patterns: HashSet<String> = self
            .patterns
            .keys()
            .map(|k| extract_resource_basename(k).to_ascii_lowercase())
            .collect();
        for (k, v) in &other.patterns {
            let norm = extract_resource_basename(k).to_ascii_lowercase();
            if !norm.is_empty() && !existing_patterns.contains(&norm) {
                self.patterns.insert(k.clone(), v.clone());
            }
        }
    }

    pub fn find_brush(&self, query: &str) -> Option<(String, &[u8])> {
        find_resource_in_map(&self.brushes, query)
    }

    pub fn find_pattern(&self, query: &str) -> Option<(String, &[u8])> {
        find_resource_in_map(&self.patterns, query)
    }
}

fn find_resource_in_map<'a>(
    map: &'a HashMap<String, Vec<u8>>,
    query: &str,
) -> Option<(String, &'a [u8])> {
    let trimmed = query.trim();
    if trimmed.is_empty() || map.is_empty() {
        return None;
    }

    if let Some(v) = map.get(trimmed) {
        return Some((extract_resource_basename(trimmed).to_string(), v.as_slice()));
    }
    let base = extract_resource_basename(trimmed);
    if let Some(v) = map.get(base) {
        return Some((base.to_string(), v.as_slice()));
    }
    let base_low = base.to_ascii_lowercase();
    if let Some(v) = map.get(&base_low) {
        return Some((base.to_string(), v.as_slice()));
    }

    // 大小写不敏感 basename 匹配
    for (k, v) in map {
        let kb = extract_resource_basename(k);
        if kb.eq_ignore_ascii_case(base) {
            return Some((kb.to_string(), v.as_slice()));
        }
    }

    // 去扩展名 stem 匹配
    let q_stem = strip_resource_ext(base);
    if !q_stem.is_empty() {
        for (k, v) in map {
            let kb = extract_resource_basename(k);
            if strip_resource_ext(kb).eq_ignore_ascii_case(q_stem) {
                return Some((kb.to_string(), v.as_slice()));
            }
        }
    }
    None
}

pub(crate) fn extract_resource_basename(raw: &str) -> &str {
    let mut s = raw.trim();
    if let Some((_, after_slash)) = s.rsplit_once('/') {
        s = after_slash;
    }
    if let Some((_, after_backslash)) = s.rsplit_once('\\') {
        s = after_backslash;
    }
    if let Some((_, after_colon)) = s.rsplit_once(':') {
        s = after_colon;
    }
    s.trim()
}

fn strip_resource_ext(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    for ext in [
        ".gbr", ".gih", ".png", ".svg", ".pat", ".jpg", ".jpeg", ".bmp", ".webp", ".gif",
    ] {
        if lower.ends_with(ext) && name.len() > ext.len() {
            return &name[..name.len() - ext.len()];
        }
    }
    name
}

/// `.kpp` / `.myb` 导入与转换结果。
#[derive(Debug, Clone)]
pub struct KppImportResult {
    pub preset: BrushPreset,
    pub warnings: Vec<String>,
    pub package_bytes: Vec<u8>,
    pub embedded_pattern_png: Option<(String, Vec<u8>)>,
    pub embedded_shape: Option<(String, BrushShapeFileType, Vec<u8>)>,
    pub embedded_masked_shape: Option<(String, BrushShapeFileType, Vec<u8>)>,
}

/// 将 `.kpp` PNG 字节流解析并转换为原生 `.mrb` 笔刷包（无外部资源池）。
pub fn convert_kpp_bytes_to_mrb(
    kpp_bytes: &[u8],
    file_name: Option<&str>,
    used_ids: &mut HashSet<String>,
    used_names: &mut HashSet<String>,
) -> Result<KppImportResult, String> {
    convert_kpp_bytes_to_mrb_with_resources(kpp_bytes, file_name, None, used_ids, used_names)
}

/// 将 `.kpp` PNG 字节流结合可选外部资源池解析并转换为原生 `.mrb` 笔刷包。
pub fn convert_kpp_bytes_to_mrb_with_resources(
    kpp_bytes: &[u8],
    file_name: Option<&str>,
    resources: Option<&PresetExternalResources>,
    used_ids: &mut HashSet<String>,
    used_names: &mut HashSet<String>,
) -> Result<KppImportResult, String> {
    let xml = extract_kpp_preset_xml(kpp_bytes)?;
    let root = parse_xml(&xml)?;
    if !root.tag.eq_ignore_ascii_case("Preset") {
        return Err(format!(
            "KPP preset XML 根节点应为 <Preset>，实际为 <{}>",
            root.tag
        ));
    }

    let mut warnings = Vec::new();
    let paintopid_raw = root
        .attr("paintopid")
        .unwrap_or("paintbrush")
        .trim()
        .to_ascii_lowercase();
    let paintopid = if paintopid_raw.is_empty() {
        "paintbrush".to_string()
    } else {
        paintopid_raw
    };

    let file_stem = file_name
        .and_then(|f| Path::new(f).file_stem())
        .and_then(|s| s.to_str())
        .unwrap_or("kpp_brush");
    let raw_name = root
        .attr("name")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(file_stem);

    let base_id = sanitize_file_id(raw_name, "kpp_brush");
    let preset_id = unique_id(&base_id, used_ids);
    used_ids.insert(preset_id.clone());
    let cleaned_name = clean_imported_brush_name(raw_name);
    let preset_name = unique_name(&cleaned_name, used_names);
    used_names.insert(preset_name.clone());

    let params = collect_param_map(&root);

    let mut preset = BrushPreset {
        id: preset_id,
        name: preset_name,
        author: Some("KPP Import".to_string()),
        version: Some("KPP".to_string()),
        size_dynamics_enabled: false,
        source_engine: Some(map_paintop_engine(&paintopid).to_string()),
        ..BrushPreset::default()
    };

    // 1. 主笔尖定义（brush_definition）
    let mut main_diameter: Option<f64> = None;
    let mut main_mask_id: Option<String> = None;
    let mut main_mask_aa: Option<bool> = None;
    let mut embedded_shape: Option<(String, BrushShapeFileType, Vec<u8>)> = None;
    if let Some(brush_xml) = params.get("brush_definition") {
        match parse_xml(brush_xml.trim()) {
            Ok(brush_elem) => {
                embedded_shape = apply_main_brush_definition(
                    &brush_elem,
                    resources,
                    &mut preset,
                    &mut main_diameter,
                    &mut main_mask_id,
                    &mut main_mask_aa,
                    &mut warnings,
                );
            }
            Err(e) => {
                warnings.push(format!("解析 brush_definition 失败，已回退默认圆形笔尖: {e}"));
            }
        }
    }

    // 像素/锐化阈值笔刷处理（如 PixelArt_* 显式硬边笔刷）
    if param_bool(&params, &["PressureSharpness"]) == Some(true) {
        preset.snap_to_pixel = true;
        preset.antialias_level = 0;
        if preset.hfade <= 0.0 && preset.vfade <= 0.0 {
            preset.hfade = 1.0;
            preset.vfade = 1.0;
            preset.hardness = 1.0;
        }
    } else if main_mask_id.as_deref() == Some("default")
        && main_mask_aa == Some(false)
        && preset.hfade <= 0.0
        && preset.vfade <= 0.0
        && main_diameter.is_some_and(|d| d <= 4.0)
    {
        preset.hfade = 1.0;
        preset.vfade = 1.0;
        preset.hardness = 1.0;
    }

    // 顶层 isotropicSpacing / Spacing/Isotropic 兜底
    if let Some(iso) = param_bool(
        &params,
        &["isotropicSpacing", "IsotropicSpacing", "Spacing/Isotropic"],
    ) {
        preset.isotropic_spacing = iso;
    }

    // 2. 笔刷级混合模式与橡皮擦模式
    if let Some(op) = param_str(&params, &["CompositeOp", "compositeOp", "compositeop"])
        .or_else(|| param_str_by_suffix(&params, "/compositeop"))
    {
        let lower = op.trim().to_ascii_lowercase();
        match lower.as_str() {
            "erase" => {
                preset.is_eraser = true;
                preset.blend_mode = CanvasLayerBlendMode::Normal;
            }
            "copy" => {
                preset.blend_mode = CanvasLayerBlendMode::Normal;
            }
            "add" | "addition" => {
                preset.blend_mode = CanvasLayerBlendMode::LinearDodge;
            }
            _ => {
                if let Some(mode) = CanvasLayerBlendMode::from_name(&lower) {
                    preset.blend_mode = mode;
                } else {
                    warnings.push(format!("未识别的 KPP 混合模式 '{op}'，已回退为 Normal"));
                }
            }
        }
    }
    if param_bool(&params, &["EraserMode", "eraserMode"]).unwrap_or(false) {
        preset.is_eraser = true;
    }

    // 3. PaintOpAction / Opacity / Flow / Softness / Scatter / CreamyAlphaDarken
    if let Some(action) = param_str(&params, &["PaintOpAction", "paintOpAction"]) {
        match action.trim() {
            "1" => preset.paint_mode = 1, // BuildUp
            "2" => preset.paint_mode = 0, // Wash
            other => {
                if other.eq_ignore_ascii_case("buildup") {
                    preset.paint_mode = 1;
                } else if other.eq_ignore_ascii_case("wash") {
                    preset.paint_mode = 0;
                }
            }
        }
    }
    if let Some(creamy) = param_bool(&params, &["CreamyAlphaDarken", "creamyAlphaDarken"]) {
        preset.creamy_alpha_darken = creamy;
    }
    if let Some(opacity) = param_f64(&params, &["OpacityValue", "Opacity", "opacity"]) {
        preset.opacity = normalize_unit_or_pct(opacity);
    }
    if let Some(flow) = param_f64(&params, &["FlowValue", "Flow", "flow"]) {
        preset.flow = normalize_unit_or_pct(flow);
    }
    // 仅在 PressureSoftness 未显式关闭时应用 SoftnessValue
    if param_bool(&params, &["PressureSoftness"]) != Some(false) {
        if let Some(softness) = param_f64(&params, &["SoftnessValue", "Softness"]) {
            let s = normalize_unit_or_pct(softness);
            preset.hardness = (preset.hardness * s).clamp(0.0, 1.0);
            preset.hfade = (preset.hfade * s).clamp(0.0, 1.0);
            preset.vfade = (preset.vfade * s).clamp(0.0, 1.0);
        }
    }
    // 仅在 PressureScatter 未显式关闭时应用 ScatterValue
    if param_bool(&params, &["PressureScatter"]) != Some(false) {
        if let Some(scatter) = param_f64(
            &params,
            &[
                "ScatterValue",
                "Scattering/Amount",
                "Scatter/Amount",
                "Scatter",
            ],
        ) {
            preset.scatter = scatter.clamp(0.0, 1.0);
        }
    }

    // 4. 传感器曲线通道（兼容各版本 XML，区分常驻选项 Opacity/Flow 与勾选选项）
    let mut detected_combine_mode: Option<u32> = None;

    if let Some(ch) = parse_kpp_channel(&params, &["Size"], "pressure", false) {
        preset.size_dynamics_enabled = ch.enabled;
        preset.size_curve = ch.curve;
        preset.size_sensor = ch.sensor;
        detected_combine_mode = detected_combine_mode.or(ch.combine_mode);
    }
    if let Some(ch) = parse_kpp_channel(&params, &["Opacity"], "pressure", true) {
        preset.opacity_dynamics_enabled = ch.enabled;
        preset.opacity_curve = ch.curve;
        preset.opacity_sensor = ch.sensor;
        detected_combine_mode = detected_combine_mode.or(ch.combine_mode);
    }
    if let Some(ch) = parse_kpp_channel(&params, &["Flow"], "pressure", true) {
        preset.flow_dynamics_enabled = ch.enabled;
        preset.flow_curve = ch.curve;
        preset.flow_sensor = ch.sensor;
        detected_combine_mode = detected_combine_mode.or(ch.combine_mode);
    }
    if let Some(ch) = parse_kpp_channel(&params, &["Softness"], "pressure", false) {
        preset.softness_dynamics_enabled = ch.enabled;
        preset.softness_curve = ch.curve;
        preset.softness_sensor = ch.sensor;
        detected_combine_mode = detected_combine_mode.or(ch.combine_mode);
    }
    if let Some(ch) = parse_kpp_channel(&params, &["Rotation"], "drawingAngle", false) {
        preset.rotation_dynamics_enabled = ch.enabled;
        preset.rotation_curve = ch.curve;
        preset.rotation_sensor = ch.sensor;
        detected_combine_mode = detected_combine_mode.or(ch.combine_mode);
    }
    if let Some(ch) = parse_kpp_channel(&params, &["Ratio"], "pressure", false) {
        preset.ratio_dynamics_enabled = ch.enabled;
        preset.ratio_curve = ch.curve;
        preset.ratio_sensor = ch.sensor;
        detected_combine_mode = detected_combine_mode.or(ch.combine_mode);
    }
    if let Some(ch) = parse_kpp_channel(&params, &["Spacing"], "pressure", false) {
        preset.spacing_dynamics_enabled = ch.enabled;
        preset.spacing_curve = ch.curve;
        preset.spacing_sensor = ch.sensor;
        detected_combine_mode = detected_combine_mode.or(ch.combine_mode);
    }
    if let Some(ch) = parse_kpp_channel(&params, &["Scatter", "Scattering"], "pressure", false) {
        preset.scatter_dynamics_enabled = ch.enabled;
        preset.scatter_curve = ch.curve;
        preset.scatter_sensor = ch.sensor;
        detected_combine_mode = detected_combine_mode.or(ch.combine_mode);
    }
    if let Some(ch) = parse_kpp_channel(&params, &["Hue", "h"], "fuzzyDab", false) {
        preset.hue_dynamics_enabled = ch.enabled;
        preset.hue_curve = ch.curve;
        preset.hue_sensor = ch.sensor;
        detected_combine_mode = detected_combine_mode.or(ch.combine_mode);
    }
    if let Some(ch) = parse_kpp_channel(&params, &["Saturation", "s"], "fuzzyDab", false) {
        preset.saturation_dynamics_enabled = ch.enabled;
        preset.saturation_curve = ch.curve;
        preset.saturation_sensor = ch.sensor;
        detected_combine_mode = detected_combine_mode.or(ch.combine_mode);
    }
    if let Some(ch) = parse_kpp_channel(&params, &["Value", "v"], "fuzzyDab", false) {
        preset.value_dynamics_enabled = ch.enabled;
        preset.value_curve = ch.curve;
        preset.value_sensor = ch.sensor;
        detected_combine_mode = detected_combine_mode.or(ch.combine_mode);
    }
    if let Some(cm) = detected_combine_mode {
        preset.curve_combine_mode = cm.min(4);
    }

    // 5. HSV 色彩抖动参数（注意：部分 KPP 预设在 Pressureh=false 时仍带 hValue=1，必须受开关门控）
    let pressure_h = param_bool(&params, &["Pressureh", "PressureHue"]);
    let pressure_s = param_bool(&params, &["Pressures", "PressureSaturation"]);
    let pressure_v = param_bool(&params, &["Pressurev", "PressureValue"]);

    if pressure_h != Some(false) {
        if let Some(h) = param_f64(&params, &["HueValue", "hValue", "ColorSource/Hue", "Color/Hue"])
        {
            preset.hue_jitter = normalize_unit_or_pct(h);
        }
    }
    if pressure_s != Some(false) {
        if let Some(s) = param_f64(
            &params,
            &[
                "SaturationValue",
                "sValue",
                "ColorSource/Saturation",
                "Color/Saturation",
            ],
        ) {
            preset.saturation_jitter = normalize_unit_or_pct(s);
        }
    }
    if pressure_v != Some(false) {
        if let Some(v) = param_f64(
            &params,
            &["ValueValue", "vValue", "ColorSource/Value", "Color/Value"],
        ) {
            preset.value_jitter = normalize_unit_or_pct(v);
        }
    }
    // 兼容 Spray/Grid 的 ColorOption/useRandomHSV
    if param_bool(&params, &["ColorOption/useRandomHSV"]).unwrap_or(false) {
        if let Some(h) = param_f64(&params, &["ColorOption/hue"]) {
            preset.hue_jitter = (h.abs() / 180.0).clamp(0.0, 1.0);
        }
        if let Some(s) = param_f64(&params, &["ColorOption/saturation"]) {
            preset.saturation_jitter = normalize_unit_or_pct(s.abs());
        }
        if let Some(v) = param_f64(&params, &["ColorOption/value"]) {
            preset.value_jitter = normalize_unit_or_pct(v.abs());
        }
        preset.color_dynamics_enabled = true;
    }

    let explicit_color_dyn = param_bool(
        &params,
        &[
            "ColorDynamicsEnabled",
            "ColorSource/Enabled",
            "RandomHSV/Enabled",
        ],
    );
    preset.color_dynamics_enabled = explicit_color_dyn.unwrap_or_else(|| {
        preset.color_dynamics_enabled
            || preset.hue_jitter > 0.0
            || preset.saturation_jitter > 0.0
            || preset.value_jitter > 0.0
            || preset.hue_dynamics_enabled
            || preset.saturation_dynamics_enabled
            || preset.value_dynamics_enabled
    });

    // 6. 引擎特化参数映射（colorsmudge / roundmarker / spraybrush / sketchbrush / ...）
    apply_paintop_specific_params(
        &paintopid,
        &params,
        &mut preset,
        &mut main_diameter,
        &mut warnings,
    );

    // 7. Masked Brush（双笔尖动态遮罩，支持外部次笔尖）
    let embedded_masked_shape = apply_masked_brush_params(
        &params,
        main_diameter,
        resources,
        &mut preset,
        &mut warnings,
    );

    // 8. Pattern 纸张纹理（支持单/双层 base64 内嵌与外部 .pat/.png 查找）
    let embedded_pattern_png = apply_pattern_params(&params, resources, &mut preset, &mut warnings);

    // 9. 可绘制参数下界保护（防止 opacity==0 / flow==0 / density==0 导致画不出像素）
    if !preset.opacity.is_finite() || preset.opacity < 0.05 {
        preset.opacity = if preset.opacity <= 0.0 { 0.5 } else { 0.05 };
    }
    if !preset.flow.is_finite() || preset.flow < 0.05 {
        preset.flow = if preset.flow <= 0.0 { 0.5 } else { 0.05 };
    }
    if !preset.density.is_finite() || preset.density < 0.05 {
        preset.density = 0.05;
    }

    let preset = preset.sanitized();

    let use_text_mrb = embedded_shape.is_none() && embedded_masked_shape.is_none();
    let package_bytes = BrushPackageCodec::encode_with_masked_shape(
        &preset,
        embedded_shape.as_ref().map(|(_, _, b)| b.as_slice()),
        embedded_shape.as_ref().map(|(n, _, _)| n.as_str()),
        embedded_shape.as_ref().map(|(_, t, _)| *t),
        embedded_masked_shape.as_ref().map(|(_, _, b)| b.as_slice()),
        embedded_masked_shape.as_ref().map(|(n, _, _)| n.as_str()),
        embedded_masked_shape.as_ref().map(|(_, t, _)| *t),
        None,
        None,
        use_text_mrb,
    )
    .map_err(|e| format!("编码 .mrb 笔刷包失败: {e}"))?;

    Ok(KppImportResult {
        preset,
        warnings,
        package_bytes,
        embedded_pattern_png,
        embedded_shape,
        embedded_masked_shape,
    })
}

/// 从 `.kpp` PNG 字节流中提取 `"preset"` 文本块 XML 字符串（支持 `tEXt`/`zTXt`/`iTXt`）。
pub fn extract_kpp_preset_xml(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() < PNG_SIGNATURE.len() || bytes[..8] != PNG_SIGNATURE {
        return Err("无效的 .kpp 文件：缺少 PNG 文件头".to_string());
    }

    let mut offset = 8usize;
    while offset + 12 <= bytes.len() {
        let len = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let chunk_type = &bytes[offset + 4..offset + 8];
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(len)
            .ok_or_else(|| "PNG 块长度溢出".to_string())?;
        if data_end + 4 > bytes.len() {
            return Err("PNG 数据块截断".to_string());
        }
        let data = &bytes[data_start..data_end];
        offset = data_end + 4; // skip CRC

        match chunk_type {
            b"tEXt" => {
                if let Some((kw, text)) = parse_png_text_chunk(data) {
                    if kw.eq_ignore_ascii_case("preset") {
                        return Ok(text);
                    }
                }
            }
            b"zTXt" => {
                if let Some((kw, text)) = parse_png_ztxt_chunk(data)? {
                    if kw.eq_ignore_ascii_case("preset") {
                        return Ok(text);
                    }
                }
            }
            b"iTXt" => {
                if let Some((kw, text)) = parse_png_itxt_chunk(data)? {
                    if kw.eq_ignore_ascii_case("preset") {
                        return Ok(text);
                    }
                }
            }
            b"IEND" => break,
            _ => {}
        }
    }

    Err("在 .kpp PNG 中未找到 'preset' 元数据块".to_string())
}

fn parse_png_text_chunk(data: &[u8]) -> Option<(String, String)> {
    let nul = data.iter().position(|&b| b == 0)?;
    let kw = String::from_utf8_lossy(&data[..nul]).into_owned();
    let text = decode_text_bytes(&data[nul + 1..]);
    Some((kw, text))
}

fn parse_png_ztxt_chunk(data: &[u8]) -> Result<Option<(String, String)>, String> {
    let Some(nul) = data.iter().position(|&b| b == 0) else {
        return Ok(None);
    };
    if nul + 2 > data.len() {
        return Ok(None);
    }
    let kw = String::from_utf8_lossy(&data[..nul]).into_owned();
    let method = data[nul + 1];
    if method != 0 {
        return Err(format!("不支持的 PNG zTXt 压缩方法: {method}"));
    }
    let mut decoder = ZlibDecoder::new(&data[nul + 2..]);
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|e| format!("解压 PNG zTXt preset 失败: {e}"))?;
    Ok(Some((kw, decode_text_bytes(&out))))
}

fn parse_png_itxt_chunk(data: &[u8]) -> Result<Option<(String, String)>, String> {
    let Some(nul1) = data.iter().position(|&b| b == 0) else {
        return Ok(None);
    };
    if nul1 + 3 > data.len() {
        return Ok(None);
    }
    let kw = String::from_utf8_lossy(&data[..nul1]).into_owned();
    let comp_flag = data[nul1 + 1];
    let comp_method = data[nul1 + 2];
    let rest = &data[nul1 + 3..];
    let Some(nul2) = rest.iter().position(|&b| b == 0) else {
        return Ok(None);
    };
    let rest2 = &rest[nul2 + 1..];
    let Some(nul3) = rest2.iter().position(|&b| b == 0) else {
        return Ok(None);
    };
    let text_bytes = &rest2[nul3 + 1..];
    let text = if comp_flag == 1 {
        if comp_method != 0 {
            return Err(format!("不支持的 PNG iTXt 压缩方法: {comp_method}"));
        }
        let mut decoder = ZlibDecoder::new(text_bytes);
        let mut out = Vec::new();
        decoder
            .read_to_end(&mut out)
            .map_err(|e| format!("解压 PNG iTXt preset 失败: {e}"))?;
        decode_text_bytes(&out)
    } else {
        decode_text_bytes(text_bytes)
    };
    Ok(Some((kw, text)))
}

fn decode_text_bytes(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

// ============================================================================
// Engine-specific mapping (colorsmudge, roundmarker, spraybrush, ...)
// ============================================================================

fn map_paintop_engine(paintopid: &str) -> &'static str {
    match paintopid {
        "paintbrush" | "chalkbrush" => "pixel",
        "colorsmudge" => "smudge",
        "sketchbrush" => "sketch",
        "hatchingbrush" => "hatching",
        "hairybrush" => "bristle",
        "tangentnormal" => "normal",
        "curvebrush" => "curve",
        "spraybrush" => "spray",
        "roundmarker" => "marker",
        "deformbrush" => "deform",
        "experimentbrush" => "experiment",
        "filter" => "filter",
        "gridbrush" => "grid",
        "duplicate" => "clone",
        "particlebrush" => "particle",
        "dynabrush" => "dynamic",
        "mypaintbrush" | "mypaint" => "mypaint",
        _ => "pixel",
    }
}

fn apply_paintop_specific_params(
    paintopid: &str,
    params: &HashMap<String, String>,
    preset: &mut BrushPreset,
    main_diameter: &mut Option<f64>,
    warnings: &mut Vec<String>,
) {
    match paintopid {
        "paintbrush" => {}
        "colorsmudge" => {
            preset.smudge_enabled = true;
            if let Some(sr) = param_f64(&params, &["SmudgeRateValue"]) {
                preset.smudge_rate = normalize_unit_or_pct(sr);
            }
            if param_bool(&params, &["PressureColorRate"]) == Some(false) {
                preset.color_rate = 0.0;
            } else if let Some(cr) = param_f64(&params, &["ColorRateValue"]) {
                preset.color_rate = normalize_unit_or_pct(cr);
            }
            if let Some(mode) = param_str(&params, &["SmudgeMode", "SmudgeRateMode"]) {
                let low = mode.trim().to_ascii_lowercase();
                preset.smudge_dulling = low == "1" || low == "dulling";
            }
            if let Some(ov) = param_bool(
                &params,
                &["OverlayMode", "OverlayModeOption", "MergedPaint"],
            ) {
                preset.smudge_overlay = ov;
            }
        }
        "roundmarker" => {
            if let Some(d) = param_f64(params, &["diameter", "Diameter"]) {
                *main_diameter = Some(d.max(1.0));
            }
            if let Some(sp) = param_f64(params, &["spacing", "Spacing"]) {
                preset.spacing = sp;
            }
            if let Some(use_auto) = param_bool(params, &["useAutoSpacing"]) {
                preset.use_auto_spacing = use_auto;
            }
            if let Some(coeff) = param_f64(params, &["autoSpacingCoeff"]) {
                preset.auto_spacing_coeff = coeff;
            }
            preset.shape = BrushShape::Circle;
            if preset.shape_id.is_none() {
                preset.shape_id = Some("circle".to_string());
            }
            preset.hardness = 0.95;
            preset.hfade = 0.95;
            preset.vfade = 0.95;
        }
        "spraybrush" => {
            warnings.push(
                "KPP 引擎类型为 'spraybrush'，已提取散射/密度参数并按像素散点笔刷近似导入"
                    .to_string(),
            );
            if let Some(d) = param_f64(params, &["Spray/diameter", "SprayShape/width"]) {
                *main_diameter = Some(d.max(1.0));
            }
            if let Some(dens) = param_f64(params, &["Spray/density"]) {
                preset.density = normalize_unit_or_pct(dens).max(0.2);
            } else {
                preset.density = 0.45;
            }
            preset.scatter = preset.scatter.max(0.55);
            preset.spacing = if params.contains_key("brush_definition") {
                preset.spacing
            } else {
                0.25
            };
            preset.random_rotation = true;
            preset.hardness = 0.75;
            preset.hfade = 0.75;
            preset.vfade = 0.75;
        }
        "sketchbrush" => {
            warnings.push(
                "KPP 引擎类型为 'sketchbrush'，已按细线条素描笔刷近似导入".to_string(),
            );
            preset.spacing = 0.08;
            preset.hardness = 0.85;
            preset.hfade = 0.85;
            preset.vfade = 0.85;
            preset.scatter = preset.scatter.max(0.08);
            if let Some(dens) = param_f64(params, &["DensityValue"]) {
                preset.density = normalize_unit_or_pct(dens).max(0.35);
            }
        }
        "hairybrush" => {
            warnings.push(
                "KPP 引擎类型为 'hairybrush'，已提取刷毛密度与随机度按像素笔刷近似导入"
                    .to_string(),
            );
            if let Some(dens) = param_f64(params, &["HairyBristle/density"]) {
                preset.density = normalize_unit_or_pct(dens).max(0.3);
            }
            if let Some(rand) = param_f64(params, &["HairyBristle/random"]) {
                preset.randomness = rand.clamp(0.0, 1.0);
            }
            if !params.contains_key("brush_definition") {
                preset.spacing = 0.08;
                preset.hardness = 0.85;
                preset.hfade = 0.85;
                preset.vfade = 0.85;
            }
        }
        "hatchingbrush" => {
            warnings.push(
                "KPP 引擎类型为 'hatchingbrush'，已提取排线角度与间距按排线笔刷近似导入"
                    .to_string(),
            );
            if !params.contains_key("brush_definition") {
                preset.spacing = 0.12;
            }
            preset.ratio = preset.ratio.min(0.35);
            preset.hardness = 0.95;
            preset.hfade = 0.95;
            preset.vfade = 0.95;
        }
        "chalkbrush" => {
            warnings.push(
                "KPP 引擎类型为 'chalkbrush'，已按粉笔颗粒笔刷近似导入".to_string(),
            );
            preset.hardness = 0.65;
            preset.hfade = 0.65;
            preset.vfade = 0.65;
            preset.randomness = preset.randomness.max(0.45);
            preset.density = preset.density.min(0.75);
            preset.spacing = 0.15;
        }
        "curvebrush" => {
            warnings.push(
                "KPP 引擎类型为 'curvebrush'，已提取线条不透明度按细线笔刷近似导入".to_string(),
            );
            if let Some(op) = param_f64(params, &["Curve/curvesOpacity"]) {
                preset.opacity = normalize_unit_or_pct(op).max(0.15);
            }
            preset.spacing = 0.08;
            preset.hardness = 0.9;
            preset.hfade = 0.9;
            preset.vfade = 0.9;
        }
        "gridbrush" => {
            warnings.push(
                "KPP 引擎类型为 'gridbrush'，已按方形网格笔刷近似导入".to_string(),
            );
            preset.shape = BrushShape::Square;
            preset.shape_id = Some("square".to_string());
            preset.hardness = 1.0;
            preset.hfade = 1.0;
            preset.vfade = 1.0;
            preset.spacing = 0.25;
        }
        "particlebrush" => {
            warnings.push(
                "KPP 引擎类型为 'particlebrush'，已按粒子散射笔刷近似导入".to_string(),
            );
            preset.spacing = 0.15;
            preset.scatter = preset.scatter.max(0.55);
            preset.density = 0.6;
            preset.hardness = 0.6;
            preset.hfade = 0.6;
            preset.vfade = 0.6;
        }
        "deformbrush" => {
            warnings.push(
                "KPP 引擎类型为 'deformbrush'，已按纯涂抹混色模式近似导入".to_string(),
            );
            preset.smudge_enabled = true;
            preset.smudge_rate = 0.75;
            preset.color_rate = 0.0;
            preset.spacing = 0.10;
            preset.hardness = 0.5;
            preset.hfade = 0.5;
            preset.vfade = 0.5;
        }
        other => {
            // duplicate / filter / tangentnormal / experimentbrush / dynabrush 等
            warnings.push(format!(
                "KPP 引擎类型为 '{other}'，已提取基础参数并按像素笔刷近似导入"
            ));
            if let Some(sp) = param_f64(params, &["spacing", "Spacing"]) {
                preset.spacing = sp;
            }
        }
    }
}

// ============================================================================
// Brush Definition / Masked Brush / Pattern / Channel Mapping
// ============================================================================

fn resolve_predefined_tip_type(
    brush_type: &str,
    matched_name: &str,
    raw_filename: &str,
) -> BrushShapeFileType {
    if let Some(ft) = BrushShapeFileType::from_path(matched_name) {
        return ft;
    }
    if let Some(ft) = BrushShapeFileType::from_path(raw_filename) {
        return ft;
    }
    match brush_type {
        "svg_brush" => BrushShapeFileType::Svg,
        "png_brush" => BrushShapeFileType::Png,
        _ => BrushShapeFileType::Gbr,
    }
}

fn build_kpp_tip_id(matched_name: &str, prefix_if_builtin: &str) -> String {
    let stem = strip_resource_ext(extract_resource_basename(matched_name));
    let mut id = sanitize_file_id(stem, "kpp_tip");
    if BrushShape::from_id(&id).is_some() {
        id = format!("{prefix_if_builtin}_{id}");
    }
    id
}

fn estimate_tip_diameter(bytes: &[u8], file_type: BrushShapeFileType, scale: f64) -> Option<f64> {
    let base_dim = match file_type {
        BrushShapeFileType::Gbr => crate::gbr::decode_gbr(bytes)
            .ok()
            .map(|f| f.width.max(f.height) as f64),
        BrushShapeFileType::Gih => crate::gbr::decode_gih(bytes)
            .ok()
            .and_then(|g| g.frames.first().map(|f| f.width.max(f.height) as f64)),
        BrushShapeFileType::Png => image_dimensions_from_bytes_helper(bytes)
            .map(|(w, h)| w.max(h) as f64),
        BrushShapeFileType::Svg => Some(128.0),
    };
    base_dim.map(|d| (d * scale.max(0.01)).max(1.0))
}

fn image_dimensions_from_bytes_helper(bytes: &[u8]) -> Option<(u32, u32)> {
    // 轻量读取 PNG IHDR 宽高，避免整图解码开销
    if bytes.len() >= 24 && bytes[..8] == PNG_SIGNATURE && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }
    None
}

fn apply_main_brush_definition(
    brush: &XmlElement,
    resources: Option<&PresetExternalResources>,
    preset: &mut BrushPreset,
    main_diameter: &mut Option<f64>,
    main_mask_id: &mut Option<String>,
    main_mask_aa: &mut Option<bool>,
    warnings: &mut Vec<String>,
) -> Option<(String, BrushShapeFileType, Vec<u8>)> {
    let brush_type = brush
        .attr("type")
        .unwrap_or("auto_brush")
        .trim()
        .to_ascii_lowercase();

    if let Some(sp) = brush.attr_f64("spacing") {
        preset.spacing = sp;
    }
    if let Some(use_auto) = brush.attr_bool("useAutoSpacing") {
        preset.use_auto_spacing = use_auto;
    }
    if let Some(coeff) = brush.attr_f64("autoSpacingCoeff") {
        preset.auto_spacing_coeff = coeff;
    }
    if let Some(iso) = brush.attr_bool("isotropicSpacing") {
        preset.isotropic_spacing = iso;
    }
    if let Some(density) = brush.attr_f64("density") {
        preset.density = density;
    }
    if let Some(randomness) = brush.attr_f64("randomness") {
        preset.randomness = randomness;
    }

    if brush_type == "gbr_brush"
        || brush_type == "png_brush"
        || brush_type == "svg_brush"
        || brush_type == "predefined_brush"
    {
        let fname = brush.attr("filename").unwrap_or("").trim();
        let scale = brush.attr_f64("scale").unwrap_or(1.0);
        if let Some(ratio) = brush.attr_f64("ratio") {
            preset.ratio = ratio;
        }
        // 读取 ColorAsMask / brushApplication（供未来或调试保留，当前栅格化自动兼容 RGBA 与遮罩）
        let _color_as_mask = brush.attr_bool("ColorAsMask");
        let _brush_application = brush.attr("brushApplication");

        if let Some((matched_name, raw_bytes)) = resources.and_then(|r| r.find_brush(fname)) {
            let file_type = resolve_predefined_tip_type(&brush_type, &matched_name, fname);
            let shape_id = build_kpp_tip_id(&matched_name, "tip");
            let shape_file_name = format!("{shape_id}.{}", file_type.as_str());
            preset.shape = BrushShape::Circle;
            preset.shape_id = Some(shape_id);
            *main_diameter = match file_type {
                BrushShapeFileType::Png => image_dimensions_from_bytes_helper(raw_bytes)
                    .map(|(w, h)| (w.max(h) as f64 * scale.max(0.01)).max(1.0))
                    .or_else(|| Some((scale * 100.0).max(1.0))),
                _ => estimate_tip_diameter(raw_bytes, file_type, scale)
                    .or_else(|| Some((scale * 100.0).max(1.0))),
            };
            return Some((shape_file_name, file_type, raw_bytes.to_vec()));
        }

        let display_name = if fname.is_empty() { "unknown" } else { fname };
        warnings.push(format!(
            "KPP 使用预定义笔尖 ({brush_type}: '{display_name}')，未在外部资源池命中，已保留间距与基础参数并回退圆形软笔尖"
        ));
        preset.shape = BrushShape::Circle;
        preset.shape_id = Some("circle".to_string());
        if brush.attr_f64("scale").is_some() {
            *main_diameter = Some((scale * 100.0).max(1.0));
        }
        return None;
    }

    if let Some(mg) = brush.find_child("MaskGenerator") {
        *main_mask_id = mg.attr("id").map(|s| s.trim().to_ascii_lowercase());
        *main_mask_aa = mg.attr_bool("antialiasEdges");
        if let Some(d) = mg.attr_f64("diameter") {
            *main_diameter = Some(d);
        }
        if let Some(ratio) = mg.attr_f64("ratio") {
            preset.ratio = ratio;
        }
        let fade = mg.attr_f64("fade");
        let softness_attr = mg.attr_f64("softness").map(|s| (1.0 - s).clamp(0.0, 1.0));
        let hfade = mg.attr_f64("hfade").or(fade).or(softness_attr);
        let vfade = mg.attr_f64("vfade").or(fade).or(softness_attr);
        if let Some(h) = hfade {
            preset.hfade = h;
        }
        if let Some(v) = vfade {
            preset.vfade = v;
        }
        if hfade.is_some() || vfade.is_some() {
            preset.hardness = ((preset.hfade + preset.vfade) * 0.5).clamp(0.0, 1.0);
        }
        if let Some(spikes) = mg.attr_u32("spikes") {
            preset.spikes = spikes;
        }
        if let Some(mtype) = mg.attr("type") {
            match mtype.trim().to_ascii_lowercase().as_str() {
                "rect" | "rectangle" | "square" => {
                    preset.shape = BrushShape::Square;
                    preset.shape_id = Some("square".to_string());
                }
                _ => {
                    preset.shape = BrushShape::Circle;
                    preset.shape_id = Some("circle".to_string());
                }
            }
        }
    }
    None
}

fn apply_masked_brush_params(
    params: &HashMap<String, String>,
    main_diameter: Option<f64>,
    resources: Option<&PresetExternalResources>,
    preset: &mut BrushPreset,
    warnings: &mut Vec<String>,
) -> Option<(String, BrushShapeFileType, Vec<u8>)> {
    let enabled = param_bool(params, &["MaskingBrush/Enabled"]).unwrap_or(false);
    preset.masked_brush_enabled = enabled;

    if let Some(op) = param_str(
        params,
        &[
            "MaskingBrush/MaskingCompositeOp",
            "MaskingBrush/CompositeOp",
        ],
    ) {
        preset.masked_brush_blend_mode = match op.trim().to_ascii_lowercase().as_str() {
            "0" | "multiply" | "mul" | "overlay" => 0,
            "1" | "subtract" | "sub" => 1,
            "2" | "darken" | "burn" | "color_burn" => 2,
            "3" | "alphadarken" | "alpha_darken" | "normal" | "linear_dodge" | "add"
            | "addition" => 3,
            other => {
                warnings.push(format!(
                    "未识别的 Masked Brush 混合模式 '{other}'，已回退为 Multiply"
                ));
                0
            }
        };
    }

    let use_master_size = param_bool(params, &["MaskingBrush/UseMasterSize"]).unwrap_or(false);
    let mut size_scale_from_master = false;
    if use_master_size {
        if let Some(coeff) = param_f64(params, &["MaskingBrush/MasterSizeCoeff"]) {
            preset.masked_brush_size_scale = coeff.clamp(0.05, 4.0);
            size_scale_from_master = true;
        }
    }

    if let Some(opacity) = param_f64(
        params,
        &[
            "MaskingBrush/Preset/OpacityValue",
            "MaskingBrush/Preset/Opacity",
        ],
    ) {
        preset.masked_brush_opacity = normalize_unit_or_pct(opacity);
    }
    if param_bool(params, &["MaskingBrush/Preset/PressureScatter"]) != Some(false) {
        if let Some(scatter) = param_f64(
            params,
            &[
                "MaskingBrush/Preset/ScatterValue",
                "MaskingBrush/Preset/Scattering/Amount",
            ],
        ) {
            preset.masked_brush_scatter = scatter.clamp(0.0, 2.0);
        }
    }

    let mut embedded_masked_shape: Option<(String, BrushShapeFileType, Vec<u8>)> = None;
    if let Some(mask_brush_xml) = param_str(params, &["MaskingBrush/Preset/brush_definition"]) {
        match parse_xml(mask_brush_xml.trim()) {
            Ok(brush) => {
                let btype = brush
                    .attr("type")
                    .unwrap_or("auto_brush")
                    .trim()
                    .to_ascii_lowercase();
                if let Some(angle) = brush.attr_f64("angle") {
                    preset.masked_brush_rotation = kpp_angle_to_deg(angle);
                }

                if btype == "gbr_brush"
                    || btype == "png_brush"
                    || btype == "svg_brush"
                    || btype == "predefined_brush"
                {
                    let fname = brush.attr("filename").unwrap_or("").trim();
                    if let Some((matched_name, raw_bytes)) =
                        resources.and_then(|r| r.find_brush(fname))
                    {
                        let file_type = resolve_predefined_tip_type(&btype, &matched_name, fname);
                        let mask_shape_id = build_kpp_tip_id(&matched_name, "tip_mask");
                        let mask_file_name = format!("{mask_shape_id}.{}", file_type.as_str());
                        preset.masked_brush_shape = BrushShape::Circle;
                        preset.masked_brush_shape_id = Some(mask_shape_id);
                        if enabled {
                            embedded_masked_shape =
                                Some((mask_file_name, file_type, raw_bytes.to_vec()));
                        }
                    } else if enabled && !fname.is_empty() {
                        warnings.push(format!(
                            "Masked Brush 次笔尖 ({btype}: '{fname}') 未在外部资源池命中，已回退圆形"
                        ));
                    }
                    if !size_scale_from_master {
                        if let Some(scale) = brush.attr_f64("scale") {
                            preset.masked_brush_size_scale = scale.clamp(0.05, 4.0);
                        }
                    }
                    if let Some(r) = brush.attr_f64("ratio") {
                        preset.masked_brush_ratio = r;
                    }
                } else if let Some(mg) = brush.find_child("MaskGenerator") {
                    if !size_scale_from_master {
                        if let Some(mask_d) = mg.attr_f64("diameter") {
                            if let Some(main_d) = main_diameter.filter(|&d| d > 1e-3) {
                                preset.masked_brush_size_scale = (mask_d / main_d).clamp(0.05, 4.0);
                            }
                        }
                    }
                    if let Some(r) = mg.attr_f64("ratio") {
                        preset.masked_brush_ratio = r;
                    }
                    let fade = mg.attr_f64("fade");
                    let h = mg.attr_f64("hfade").or(fade);
                    let v = mg.attr_f64("vfade").or(fade);
                    if h.is_some() || v.is_some() {
                        let hv = h.unwrap_or(0.8);
                        let vv = v.unwrap_or(hv);
                        preset.masked_brush_hardness = ((hv + vv) * 0.5).clamp(0.0, 1.0);
                    }
                    if let Some(mtype) = mg.attr("type") {
                        match mtype.trim().to_ascii_lowercase().as_str() {
                            "rect" | "rectangle" | "square" => {
                                preset.masked_brush_shape = BrushShape::Square;
                                preset.masked_brush_shape_id = Some("square".to_string());
                            }
                            _ => {
                                preset.masked_brush_shape = BrushShape::Circle;
                                preset.masked_brush_shape_id = Some("circle".to_string());
                            }
                        }
                    }
                }
            }
            Err(e) => {
                warnings.push(format!("解析 Masked Brush brush_definition 失败: {e}"));
            }
        }
    }

    if param_bool(params, &["MaskingBrush/Preset/PressureRotation"]) != Some(false) {
        if let Some(rot_val) = param_f64(params, &["MaskingBrush/Preset/RotationValue"]) {
            if rot_val.abs() > 1.0 {
                preset.masked_brush_rotation = normalize_deg_180(rot_val);
            } else {
                preset.masked_brush_rotation_jitter = rot_val.clamp(0.0, 1.0);
            }
        }
    }

    embedded_masked_shape
}

fn is_recognized_pattern_bytes(bytes: &[u8]) -> bool {
    if bytes.len() >= 8 && bytes[..8] == PNG_SIGNATURE {
        return true;
    }
    if bytes.len() >= 24 && &bytes[20..24] == b"GPAT" {
        return true;
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return true;
    }
    if bytes.len() >= 2 && &bytes[..2] == b"BM" {
        return true;
    }
    if bytes.len() >= 4 && &bytes[..4] == b"GIF8" {
        return true;
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return true;
    }
    false
}

/// 解码 KPP `Texture/Pattern/Pattern` base64 字段（兼容常见的双层 base64 编码）。
fn decode_kpp_embedded_pattern_b64(raw: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    let decoded1 = base64::engine::general_purpose::STANDARD
        .decode(&cleaned)
        .map_err(|e| e.to_string())?;
    if is_recognized_pattern_bytes(&decoded1) {
        return Ok(decoded1);
    }
    // 兼容 QByteArray 双层 base64：若首层解码结果仍是 ASCII base64，再解一层
    if let Ok(as_str) = std::str::from_utf8(&decoded1) {
        let cleaned2: String = as_str.chars().filter(|c| !c.is_whitespace()).collect();
        if !cleaned2.is_empty() {
            if let Ok(decoded2) = base64::engine::general_purpose::STANDARD.decode(&cleaned2) {
                if is_recognized_pattern_bytes(&decoded2) {
                    return Ok(decoded2);
                }
            }
        }
    }
    Ok(decoded1)
}

fn apply_pattern_params(
    params: &HashMap<String, String>,
    resources: Option<&PresetExternalResources>,
    preset: &mut BrushPreset,
    warnings: &mut Vec<String>,
) -> Option<(String, Vec<u8>)> {
    let enabled = param_bool(params, &["Texture/Pattern/Enabled"]).unwrap_or(false);
    preset.pattern_enabled = enabled;

    if let Some(scale) = param_f64(params, &["Texture/Pattern/Scale"]) {
        preset.pattern_scale = scale.clamp(0.1, 10.0);
    }
    if let Some(strength) = param_f64(
        params,
        &["Texture/Pattern/Strength", "Texture/Pattern/StrengthValue"],
    ) {
        preset.pattern_strength = normalize_unit_or_pct(strength);
    }
    if let Some(invert) = param_bool(params, &["Texture/Pattern/Invert"]) {
        preset.pattern_invert = invert;
    }

    if let Some(mode_raw) = param_str(params, &["Texture/Pattern/TexturingMode"]) {
        preset.pattern_mode = match mode_raw.trim().to_ascii_lowercase().as_str() {
            "0" | "multiply" => 0,
            "1" | "subtract" => 1,
            "2" | "cutoff" | "lightnessmap" | "gradientmap" => 2,
            _ => 0,
        };
    } else if let Some(cutoff) = param_str(params, &["Texture/Pattern/CutoffPolicy"]) {
        match cutoff.trim().to_ascii_lowercase().as_str() {
            "0" | "false" | "off" => {}
            "1" | "2" | "true" | "cutoff" => preset.pattern_mode = 2,
            _ => {}
        }
    }

    let pat_filename = param_str(params, &["Texture/Pattern/PatternFileName"])
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let pat_name_attr = param_str(
        params,
        &["Texture/Pattern/PatternName", "Texture/Pattern/Name"],
    )
    .map(str::trim)
    .filter(|s| !s.is_empty());
    let _pat_md5 = param_str(params, &["Texture/Pattern/PatternMD5"]);

    let raw_pattern_name = pat_name_attr.or(pat_filename);
    let clean_pattern_name = raw_pattern_name.map(extract_resource_basename);

    let mut embedded_png: Option<(String, Vec<u8>)> = None;

    // 优先尝试外部资源池匹配（如 .bundle 中的原始高清 .pat/.png）或内嵌 base64
    if let Some(b64_raw) = param_str(
        params,
        &[
            "Texture/Pattern/Pattern",
            "Texture/Pattern/PatternData",
            "Texture/Pattern/Data",
        ],
    ) {
        if !b64_raw.trim().is_empty() {
            match decode_kpp_embedded_pattern_b64(b64_raw) {
                Ok(decoded) if !decoded.is_empty() => {
                    let pname = clean_pattern_name
                        .filter(|s| !s.is_empty())
                        .unwrap_or("kpp_embedded_pattern")
                        .to_string();
                    let pat_id =
                        sanitize_file_id(strip_resource_ext(&pname), "kpp_pattern")
                            .to_ascii_lowercase();
                    preset.pattern_id = Some(pat_id);
                    embedded_png = Some((pname, decoded));
                }
                Ok(_) => {}
                Err(e) => {
                    warnings.push(format!("解码 KPP 内嵌纸张纹理 base64 失败: {e}"));
                }
            }
        }
    }

    if embedded_png.is_none() {
        if let Some(res) = resources {
            let hit = pat_filename
                .and_then(|q| res.find_pattern(q))
                .or_else(|| pat_name_attr.and_then(|q| res.find_pattern(q)));
            if let Some((matched_name, bytes)) = hit {
                let pat_id =
                    sanitize_file_id(strip_resource_ext(&matched_name), "kpp_pattern")
                        .to_ascii_lowercase();
                preset.pattern_id = Some(pat_id);
                embedded_png = Some((matched_name, bytes.to_vec()));
            }
        }
    }

    if embedded_png.is_none() {
        if let Some(name) = clean_pattern_name.filter(|s| !s.is_empty()) {
            preset.pattern_id = Some(map_kpp_pattern_name(name));
        } else if enabled {
            preset.pattern_id = Some("paper_fine".to_string());
        }
    }

    embedded_png
}

fn map_kpp_pattern_name(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "paper_fine"
            | "watercolor_cold"
            | "canvas_weave"
            | "linen_coarse"
            | "chalk_grain"
            | "soft_noise"
    ) {
        return lower;
    }
    if lower.contains("watercolor") || lower.contains("cold") || lower.contains("水彩") {
        "watercolor_cold".to_string()
    } else if lower.contains("canvas") || lower.contains("weave") || lower.contains("画布") {
        "canvas_weave".to_string()
    } else if lower.contains("linen") || lower.contains("burlap") || lower.contains("亚麻") {
        "linen_coarse".to_string()
    } else if lower.contains("chalk") || lower.contains("pastel") || lower.contains("粉笔") {
        "chalk_grain".to_string()
    } else if lower.contains("noise") || lower.contains("grain") || lower.contains("噪") {
        "soft_noise".to_string()
    } else if lower.contains("paper") || lower.contains("sketch") || lower.contains("素描") {
        "paper_fine".to_string()
    } else {
        sanitize_file_id(strip_resource_ext(raw), "paper_fine").to_ascii_lowercase()
    }
}

#[derive(Debug, Clone)]
struct ParsedChannel {
    enabled: bool,
    curve: String,
    sensor: String,
    combine_mode: Option<u32>,
}

fn parse_kpp_channel(
    params: &HashMap<String, String>,
    names: &[&str],
    default_sensor: &str,
    _is_always_active: bool,
) -> Option<ParsedChannel> {
    let mut pressure_flag: Option<bool> = None;
    let mut use_curve_flag: Option<bool> = None;
    let mut custom_flag: Option<bool> = None;
    let mut use_same_curve = false;
    let mut curve_str: Option<String> = None;
    let mut common_curve_str: Option<String> = None;
    let mut sensors: Vec<String> = Vec::new();
    let mut combine_mode: Option<u32> = None;
    let mut saw_any = false;

    for &name in names {
        let master_keys = [
            format!("Pressure{name}"),
            format!("Use{name}"),
            format!("{name}Enabled"),
        ];
        for k in &master_keys {
            if let Some(v) = param_bool(params, &[k.as_str()]) {
                pressure_flag = Some(pressure_flag.unwrap_or(false) || v);
                saw_any = true;
            }
        }

        let uc_key = format!("{name}UseCurve");
        if let Some(v) = param_bool(params, &[uc_key.as_str()]) {
            use_curve_flag = Some(use_curve_flag.unwrap_or(false) || v);
            saw_any = true;
        }

        let custom_key = format!("Custom{name}");
        if let Some(v) = param_bool(params, &[custom_key.as_str()]) {
            custom_flag = Some(custom_flag.unwrap_or(false) || v);
            saw_any = true;
        }

        let same_key = format!("{name}UseSameCurve");
        if param_bool(params, &[same_key.as_str()]) == Some(true) {
            use_same_curve = true;
        }

        let mode_keys = [
            format!("{name}CurveMode"),
            format!("{name}curveMode"),
            format!("{name}CombineMode"),
        ];
        for k in &mode_keys {
            if let Some(v) = param_str(params, &[k.as_str()]) {
                combine_mode = combine_mode.or_else(|| parse_curve_combine_mode(v));
                saw_any = true;
            }
        }

        let curve_keys = [
            format!("Curve{name}"),
            format!("{name}Curve"),
            format!("curve{name}"),
        ];
        for k in &curve_keys {
            if let Some(raw) = param_str(params, &[k.as_str()]) {
                saw_any = true;
                if let Some(extracted) = extract_curve_string(raw) {
                    curve_str = Some(extracted);
                }
            }
        }

        let common_curve_key = format!("{name}commonCurve");
        if let Some(raw) = param_str(params, &[common_curve_key.as_str()]) {
            saw_any = true;
            if let Some(extracted) = extract_curve_string(raw) {
                common_curve_str = Some(extracted);
            }
        }

        let sensor_keys = [
            format!("{name}Sensor"),
            format!("{name}Sensors"),
            format!("Sensor{name}"),
        ];
        for k in &sensor_keys {
            if let Some(raw) = param_str(params, &[k.as_str()]) {
                saw_any = true;
                parse_sensor_param_value(raw, &mut sensors, &mut curve_str);
            }
        }
    }

    if !saw_any {
        return None;
    }

    if use_same_curve && common_curve_str.is_some() {
        curve_str = common_curve_str;
    } else if curve_str.is_none() {
        curve_str = common_curve_str;
    }

    let enabled_final = if let Some(p) = pressure_flag {
        // 即使常驻选项带 PressureOpacity=true，只要 OpacityUseCurve 显式为 false 即关闭动态曲线
        p && use_curve_flag != Some(false)
    } else if let Some(u) = use_curve_flag {
        u
    } else if let Some(c) = custom_flag {
        c
    } else {
        curve_str.is_some() || !sensors.is_empty()
    };

    let sensor_final = if sensors.is_empty() {
        default_sensor.to_string()
    } else {
        let mut dedup = Vec::new();
        for s in sensors {
            if !dedup.contains(&s) {
                dedup.push(s);
            }
        }
        dedup.join(",")
    };

    Some(ParsedChannel {
        enabled: enabled_final,
        curve: curve_str.unwrap_or_else(|| "0,0;1,1;".to_string()),
        sensor: sensor_final,
        combine_mode,
    })
}

fn parse_sensor_param_value(
    raw: &str,
    sensors: &mut Vec<String>,
    curve_out: &mut Option<String>,
) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }
    if trimmed.starts_with('<') {
        if let Ok(elem) = parse_xml(trimmed) {
            extract_sensors_from_xml(&elem, sensors, curve_out);
            return;
        }
    }
    // 逗号分隔的简单传感器列表
    for token in trimmed.split(',') {
        if let Some(mapped) = map_kpp_sensor_id(token) {
            sensors.push(mapped.to_string());
        }
    }
}

fn extract_sensors_from_xml(
    elem: &XmlElement,
    sensors: &mut Vec<String>,
    curve_out: &mut Option<String>,
) {
    if elem.tag.eq_ignore_ascii_case("params") || elem.tag.eq_ignore_ascii_case("childsensor") {
        if let Some(id) = elem.attr("id") {
            let id_lower = id.trim().to_ascii_lowercase();
            if id_lower == "sensorslist" || id_lower == "sensorlist" {
                for child in &elem.children {
                    extract_sensors_from_xml(child, sensors, curve_out);
                }
                return;
            }
            if let Some(mapped) = map_kpp_sensor_id(&id_lower) {
                sensors.push(mapped.to_string());
            }
        }
    }
    if elem.tag.eq_ignore_ascii_case("curve") {
        if let Some(c) = extract_curve_string(&elem.text) {
            if curve_out.is_none() {
                *curve_out = Some(c);
            }
        }
    }
    if elem.tag.eq_ignore_ascii_case("param") {
        if let Some(pname) = elem.attr("name") {
            if pname.eq_ignore_ascii_case("curve") {
                if let Some(c) = extract_curve_string(&elem.text) {
                    if curve_out.is_none() {
                        *curve_out = Some(c);
                    }
                }
            }
        }
    }
    for child in &elem.children {
        extract_sensors_from_xml(child, sensors, curve_out);
    }
}

fn extract_curve_string(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('<') {
        if let Ok(elem) = parse_xml(trimmed) {
            if let Some(c) = find_curve_text_in_xml(&elem) {
                return Some(c);
            }
        }
    }
    if trimmed.contains(',') {
        let mut s = trimmed.to_string();
        if !s.ends_with(';') {
            s.push(';');
        }
        return Some(s);
    }
    None
}

fn find_curve_text_in_xml(elem: &XmlElement) -> Option<String> {
    if elem.tag.eq_ignore_ascii_case("curve") {
        let t = elem.text.trim();
        if t.contains(',') {
            let mut s = t.to_string();
            if !s.ends_with(';') {
                s.push(';');
            }
            return Some(s);
        }
    }
    for child in &elem.children {
        if let Some(found) = find_curve_text_in_xml(child) {
            return Some(found);
        }
    }
    None
}

/// 将 KPP 传感器 ID 统一映射到 MisaRin2 `DynamicsSensorId` 字符串。
pub fn map_kpp_sensor_id(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pressure" | "pressurein" | "tangentialpressure" => Some("pressure"),
        "speed" => Some("speed"),
        "xtilt" | "ytilt" | "declination" | "tiltelevation" | "tilt_elevation" => {
            Some("tiltElevation")
        }
        "ascension" | "tiltdirection" | "tilt_direction" => Some("tiltDirection"),
        "drawingangle" | "drawing_angle" => Some("drawingAngle"),
        "rotation" => Some("rotation"),
        "distance" => Some("distance"),
        "fade" | "time" => Some("fade"),
        "fuzzy" | "fuzzydab" | "fuzzy_dab" | "fuzzyperdab" => Some("fuzzyDab"),
        "fuzzystroke" | "fuzzy_stroke" | "fuzzyperstroke" => Some("fuzzyStroke"),
        _ => None,
    }
}

fn parse_curve_combine_mode(raw: &str) -> Option<u32> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "0" | "multiply" => Some(0),
        "1" | "add" | "addition" => Some(1),
        "2" | "max" | "maximum" => Some(2),
        "3" | "min" | "minimum" => Some(3),
        "4" | "difference" | "diff" => Some(4),
        _ => None,
    }
}

fn normalize_unit_or_pct(v: f64) -> f64 {
    if !v.is_finite() {
        return 1.0;
    }
    if v > 1.0 && v <= 100.0 {
        (v / 100.0).clamp(0.0, 1.0)
    } else {
        v.clamp(0.0, 1.0)
    }
}

fn kpp_angle_to_deg(angle: f64) -> f64 {
    if !angle.is_finite() {
        return 0.0;
    }
    let deg = if angle.abs() <= TAU + 1e-4 {
        angle.to_degrees()
    } else {
        angle
    };
    normalize_deg_180(deg)
}

fn normalize_deg_180(deg: f64) -> f64 {
    let mut a = deg % 360.0;
    if a > 180.0 {
        a -= 360.0;
    } else if a < -180.0 {
        a += 360.0;
    }
    a.clamp(-180.0, 180.0)
}

// ============================================================================
// Param Map Helpers
// ============================================================================

fn collect_param_map(root: &XmlElement) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for child in &root.children {
        if child.tag.eq_ignore_ascii_case("param") {
            if let Some(name) = child.attr("name") {
                map.insert(name.to_string(), child.text.clone());
            }
        }
    }
    map
}

fn param_str<'a>(params: &'a HashMap<String, String>, keys: &[&str]) -> Option<&'a str> {
    for &k in keys {
        if let Some(v) = params.get(k) {
            return Some(v.as_str());
        }
    }
    // 大小写不敏感兜底
    for &k in keys {
        for (pk, pv) in params {
            if pk.eq_ignore_ascii_case(k) {
                return Some(pv.as_str());
            }
        }
    }
    None
}

fn param_str_by_suffix<'a>(params: &'a HashMap<String, String>, suffix_lower: &str) -> Option<&'a str> {
    for (pk, pv) in params {
        if pk.to_ascii_lowercase().ends_with(suffix_lower) {
            return Some(pv.as_str());
        }
    }
    None
}

fn param_bool(params: &HashMap<String, String>, keys: &[&str]) -> Option<bool> {
    let raw = param_str(params, keys)?.trim();
    parse_bool_loose(raw)
}

fn param_f64(params: &HashMap<String, String>, keys: &[&str]) -> Option<f64> {
    let raw = param_str(params, keys)?.trim();
    raw.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn parse_bool_loose(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

// ============================================================================
// Lightweight Pure-Rust XML Parser (CDATA + Entity Unescaping)
// ============================================================================

#[derive(Debug, Clone)]
struct XmlElement {
    tag: String,
    attrs: HashMap<String, String>,
    text: String,
    children: Vec<XmlElement>,
}

impl XmlElement {
    fn attr(&self, name: &str) -> Option<&str> {
        if let Some(v) = self.attrs.get(name) {
            return Some(v.as_str());
        }
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn attr_f64(&self, name: &str) -> Option<f64> {
        self.attr(name)?
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    }

    fn attr_u32(&self, name: &str) -> Option<u32> {
        self.attr(name)?.trim().parse::<u32>().ok()
    }

    fn attr_bool(&self, name: &str) -> Option<bool> {
        parse_bool_loose(self.attr(name)?)
    }

    fn find_child(&self, tag: &str) -> Option<&XmlElement> {
        self.children
            .iter()
            .find(|c| c.tag.eq_ignore_ascii_case(tag))
    }
}

struct XmlCursor<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> XmlCursor<'a> {
    fn new(src: &'a str) -> Self {
        let pos = if src.starts_with('\u{feff}') { 3 } else { 0 };
        Self { src, pos }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.rest().chars().next() {
            if c.is_whitespace() {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
    }

    fn starts_with(&self, s: &str) -> bool {
        self.rest().starts_with(s)
    }

    fn advance(&mut self, n: usize) {
        self.pos = (self.pos + n).min(self.src.len());
    }

    fn skip_prolog_and_comments(&mut self) {
        loop {
            self.skip_ws();
            if self.starts_with("<?") {
                if let Some(end) = self.rest().find("?>") {
                    self.advance(end + 2);
                    continue;
                }
            }
            if self.starts_with("<!--") {
                if let Some(end) = self.rest().find("-->") {
                    self.advance(end + 3);
                    continue;
                }
            }
            if self.starts_with("<!DOCTYPE") || self.starts_with("<!doctype") {
                if let Some(end) = self.rest().find('>') {
                    self.advance(end + 1);
                    continue;
                }
            }
            break;
        }
    }

    fn read_name(&mut self) -> String {
        let start = self.pos;
        while let Some(c) = self.rest().chars().next() {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.' | '/') {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        self.src[start..self.pos].to_string()
    }

    fn parse_element(&mut self) -> Result<XmlElement, String> {
        self.skip_prolog_and_comments();
        if !self.starts_with("<") {
            return Err("XML 解析错误：缺少起始 '<'".to_string());
        }
        self.advance(1);
        let tag = self.read_name();
        if tag.is_empty() {
            return Err("XML 解析错误：标签名为空".to_string());
        }

        let mut attrs = HashMap::new();
        let mut self_closing = false;

        loop {
            self.skip_ws();
            if self.is_eof() {
                return Err(format!("XML 解析错误：标签 <{tag}> 未闭合"));
            }
            if self.starts_with("/>") {
                self.advance(2);
                self_closing = true;
                break;
            }
            if self.starts_with(">") {
                self.advance(1);
                break;
            }
            let attr_name = self.read_name();
            if attr_name.is_empty() {
                if let Some(c) = self.rest().chars().next() {
                    self.advance(c.len_utf8());
                }
                continue;
            }
            self.skip_ws();
            let val = if self.starts_with("=") {
                self.advance(1);
                self.skip_ws();
                self.read_attr_value()?
            } else {
                String::new()
            };
            attrs.insert(attr_name, val);
        }

        let mut text = String::new();
        let mut children = Vec::new();

        if !self_closing {
            loop {
                if self.is_eof() {
                    break;
                }
                if self.starts_with("</") {
                    self.advance(2);
                    let _close_tag = self.read_name();
                    if let Some(gt) = self.rest().find('>') {
                        self.advance(gt + 1);
                    }
                    break;
                }
                if self.starts_with("<![CDATA[") {
                    self.advance(9);
                    if let Some(end) = self.rest().find("]]>") {
                        text.push_str(&self.rest()[..end]);
                        self.advance(end + 3);
                    } else {
                        text.push_str(self.rest());
                        self.pos = self.src.len();
                    }
                    continue;
                }
                if self.starts_with("<!--") {
                    if let Some(end) = self.rest().find("-->") {
                        self.advance(end + 3);
                        continue;
                    }
                }
                if self.starts_with("<?") {
                    if let Some(end) = self.rest().find("?>") {
                        self.advance(end + 2);
                        continue;
                    }
                }
                if self.starts_with("<") {
                    let child = self.parse_element()?;
                    children.push(child);
                    continue;
                }
                let next_lt = self.rest().find('<').unwrap_or(self.rest().len());
                let raw_text = &self.rest()[..next_lt];
                text.push_str(&unescape_xml_entities(raw_text));
                self.advance(next_lt);
            }
        }

        Ok(XmlElement {
            tag,
            attrs,
            text,
            children,
        })
    }

    fn read_attr_value(&mut self) -> Result<String, String> {
        let quote = self
            .rest()
            .chars()
            .next()
            .ok_or_else(|| "XML 属性值意外结束".to_string())?;
        if quote == '"' || quote == '\'' {
            self.advance(1);
            let start = self.pos;
            if let Some(end) = self.rest().find(quote) {
                let raw = &self.src[start..start + end];
                self.advance(end + 1);
                Ok(unescape_xml_entities(raw))
            } else {
                Err("XML 属性值引号未闭合".to_string())
            }
        } else {
            let start = self.pos;
            while let Some(c) = self.rest().chars().next() {
                if c.is_whitespace() || c == '>' || c == '/' {
                    break;
                }
                self.pos += c.len_utf8();
            }
            Ok(unescape_xml_entities(&self.src[start..self.pos]))
        }
    }
}

fn parse_xml(input: &str) -> Result<XmlElement, String> {
    let mut cursor = XmlCursor::new(input);
    cursor.parse_element()
}

fn unescape_xml_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi_rel) = input[i..].find(';') {
                let entity = &input[i + 1..i + semi_rel];
                let decoded = match entity {
                    "lt" => Some("<".to_string()),
                    "gt" => Some(">".to_string()),
                    "amp" => Some("&".to_string()),
                    "quot" => Some("\"".to_string()),
                    "apos" => Some("'".to_string()),
                    s if s.starts_with("#x") || s.starts_with("#X") => {
                        u32::from_str_radix(&s[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string())
                    }
                    s if s.starts_with('#') => s[1..]
                        .parse::<u32>()
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string()),
                    _ => None,
                };
                if let Some(rep) = decoded {
                    out.push_str(&rep);
                    i += semi_rel + 1;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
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
        let (pat_name, pat_bytes) = res.embedded_pattern_png.expect("embedded pattern extracted");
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
}
