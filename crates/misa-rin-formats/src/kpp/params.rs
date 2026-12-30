use std::collections::HashMap;

use base64::Engine as _;

use crate::brush_library::{BrushPreset, BrushShape, BrushShapeFileType, sanitize_file_id};

use super::dynamics::{kpp_angle_to_deg, normalize_deg_180, normalize_unit_or_pct};
use super::png_xml::{PNG_SIGNATURE, XmlElement, param_bool, param_f64, param_str, parse_xml};
use super::{PresetExternalResources, extract_resource_basename, strip_resource_ext};

// ============================================================================
// Engine-specific mapping (colorsmudge, roundmarker, spraybrush, ...)
// ============================================================================

pub(super) fn map_paintop_engine(paintopid: &str) -> &'static str {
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

pub(super) fn apply_paintop_specific_params(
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
            warnings.push("KPP 引擎类型为 'sketchbrush'，已按细线条素描笔刷近似导入".to_string());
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
                "KPP 引擎类型为 'hairybrush'，已提取刷毛密度与随机度按像素笔刷近似导入".to_string(),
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
            warnings.push("KPP 引擎类型为 'chalkbrush'，已按粉笔颗粒笔刷近似导入".to_string());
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
            warnings.push("KPP 引擎类型为 'gridbrush'，已按方形网格笔刷近似导入".to_string());
            preset.shape = BrushShape::Square;
            preset.shape_id = Some("square".to_string());
            preset.hardness = 1.0;
            preset.hfade = 1.0;
            preset.vfade = 1.0;
            preset.spacing = 0.25;
        }
        "particlebrush" => {
            warnings.push("KPP 引擎类型为 'particlebrush'，已按粒子散射笔刷近似导入".to_string());
            preset.spacing = 0.15;
            preset.scatter = preset.scatter.max(0.55);
            preset.density = 0.6;
            preset.hardness = 0.6;
            preset.hfade = 0.6;
            preset.vfade = 0.6;
        }
        "deformbrush" => {
            warnings.push("KPP 引擎类型为 'deformbrush'，已按纯涂抹混色模式近似导入".to_string());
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
        BrushShapeFileType::Png => {
            image_dimensions_from_bytes_helper(bytes).map(|(w, h)| w.max(h) as f64)
        }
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

pub(super) fn apply_main_brush_definition(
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

pub(super) fn apply_masked_brush_params(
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

pub(super) fn apply_pattern_params(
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
                    let pat_id = sanitize_file_id(strip_resource_ext(&pname), "kpp_pattern")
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
                let pat_id = sanitize_file_id(strip_resource_ext(&matched_name), "kpp_pattern")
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
