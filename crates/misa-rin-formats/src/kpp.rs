//! `.kpp` 笔刷预设解析器与 `.mrb` 转换器。
//!
//! `.kpp` 本质为标准 PNG 文件，在其 `tEXt` / `zTXt` / `iTXt` 文本块中内嵌
//! 关键字为 `"preset"` 的 XML 配置字符串。本模块纯 Rust 解析 PNG 块与 KPP XML，
//! 完整映射像素笔刷 / 湿色涂抹等引擎参数、主/次外部笔尖（`.gbr`/`.gih`/`.png`/`.svg`）、
//! 自动间距、11 通道动态传感器曲线（含 `<params id="sensorslist">` / `<ChildSensor>`）、
//! Masked Brush 双笔尖遮罩、Pattern 纸张纹理（含双层 base64 与外部 `.pat`/`.png` 关联）、
//! 橡皮擦与 27 种混合模式及 HSV 色彩抖动，并打包为 MisaRin2 `.mrb` 笔刷包。

mod dynamics;
mod params;
mod png_xml;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::brush_library::{
    BrushPackageCodec, BrushPreset, BrushShapeFileType, clean_imported_brush_name,
    sanitize_file_id, unique_id, unique_name,
};
use crate::rin::CanvasLayerBlendMode;

use dynamics::{normalize_unit_or_pct, parse_kpp_channel};
use params::{
    apply_main_brush_definition, apply_masked_brush_params, apply_paintop_specific_params,
    apply_pattern_params, map_paintop_engine,
};
use png_xml::{
    collect_param_map, param_bool, param_f64, param_str, param_str_by_suffix, parse_xml,
};

pub use dynamics::map_kpp_sensor_id;
pub use png_xml::extract_kpp_preset_xml;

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

pub(super) fn strip_resource_ext(name: &str) -> &str {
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
                warnings.push(format!(
                    "解析 brush_definition 失败，已回退默认圆形笔尖: {e}"
                ));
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
        if let Some(h) = param_f64(
            &params,
            &["HueValue", "hValue", "ColorSource/Hue", "Color/Hue"],
        ) {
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
