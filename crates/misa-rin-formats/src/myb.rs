//! MyPaint `.myb` JSON 笔刷预设解析器与 `.mrb` 转换器。
//!
//! 解析 MyPaint v2/v3 `.myb` JSON 中的 `settings`（`radius_logarithmic`、`hardness`、
//! `opaque`、`opaque_multiply`、`dabs_per_basic_radius`/`dabs_per_actual_radius`、
//! `offset_by_random`、`elliptical_dab_ratio`/`elliptical_dab_angle`、`eraser`、
//! `smudge`/`smudge_length`、`change_color_h/s/v`、`color_h/s/v` 与 `inputs.pressure` 曲线），
//! 映射并打包为标准 MisaRin2 `.mrb` 笔刷包。

use std::collections::HashSet;
use std::path::Path;

use serde_json::Value;

use crate::brush_library::{
    clean_imported_brush_name, sanitize_file_id, unique_id, unique_name, BrushPackageCodec,
    BrushPreset, BrushShape,
};
use crate::kpp::KppImportResult;

#[derive(Debug, Clone)]
struct MybSetting {
    base_value: f64,
    pressure: Vec<(f64, f64)>,
    direction: Vec<(f64, f64)>,
    random: Vec<(f64, f64)>,
}

fn read_setting(settings: &serde_json::Map<String, Value>, key: &str) -> Option<MybSetting> {
    let obj = settings.get(key)?.as_object()?;
    let base_value = obj
        .get("base_value")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .unwrap_or(0.0);
    let inputs = obj.get("inputs").and_then(Value::as_object);
    let pressure = inputs
        .and_then(|m| m.get("pressure"))
        .map(parse_curve_points)
        .unwrap_or_default();
    let direction = inputs
        .and_then(|m| m.get("direction"))
        .map(parse_curve_points)
        .unwrap_or_default();
    let random = inputs
        .and_then(|m| m.get("random"))
        .map(parse_curve_points)
        .unwrap_or_default();
    Some(MybSetting {
        base_value,
        pressure,
        direction,
        random,
    })
}

fn parse_curve_points(val: &Value) -> Vec<(f64, f64)> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    let mut pts = Vec::with_capacity(arr.len());
    for item in arr {
        if let Some(pair) = item.as_array() {
            if pair.len() >= 2 {
                if let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64()) {
                    if x.is_finite() && y.is_finite() {
                        pts.push((x, y));
                    }
                }
            }
        }
    }
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    pts
}

fn eval_piecewise(pts: &[(f64, f64)], x: f64) -> f64 {
    if pts.is_empty() {
        return 0.0;
    }
    if x <= pts[0].0 {
        return pts[0].1;
    }
    for w in pts.windows(2) {
        let (x0, y0) = w[0];
        let (x1, y1) = w[1];
        if x <= x1 {
            let dx = x1 - x0;
            if dx.abs() < 1e-9 {
                return y1;
            }
            let t = ((x - x0) / dx).clamp(0.0, 1.0);
            return y0 + (y1 - y0) * t;
        }
    }
    pts[pts.len() - 1].1
}

fn format_spline_curve(pts: &[(f64, f64)]) -> String {
    if pts.len() < 2 {
        return "0,0;1,1;".to_string();
    }
    let mut out = String::new();
    let mut prev_x = -1.0_f64;
    for &(x, y) in pts {
        let cx = x.clamp(0.0, 1.0);
        let cy = y.clamp(0.0, 1.0);
        if (cx - prev_x).abs() < 1e-5 && !out.is_empty() {
            continue;
        }
        prev_x = cx;
        out.push_str(&format!("{cx:.4},{cy:.4};"));
    }
    if out.is_empty() {
        "0,0;1,1;".to_string()
    } else {
        out
    }
}

fn peak_abs_points(pts: &[(f64, f64)]) -> f64 {
    pts.iter().map(|(_, y)| y.abs()).fold(0.0_f64, f64::max)
}

/// 将 MyPaint `.myb` JSON 字节流解析并转换为原生 `.mrb` 笔刷包。
pub fn convert_myb_bytes_to_mrb(
    myb_bytes: &[u8],
    file_name: Option<&str>,
    used_ids: &mut HashSet<String>,
    used_names: &mut HashSet<String>,
) -> Result<KppImportResult, String> {
    let text = std::str::from_utf8(myb_bytes)
        .map_err(|e| format!("无效的 .myb 文件（非 UTF-8 文本）: {e}"))?;
    let root: Value =
        serde_json::from_str(text).map_err(|e| format!("解析 .myb JSON 失败: {e}"))?;
    let root_obj = root
        .as_object()
        .ok_or_else(|| "无效的 .myb JSON：根节点必须为对象".to_string())?;
    let settings = root_obj
        .get("settings")
        .and_then(Value::as_object)
        .ok_or_else(|| "无效的 .myb JSON：缺少 settings 对象".to_string())?;

    let file_stem = file_name
        .and_then(|f| Path::new(f).file_stem())
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("mypaint_brush");
    let raw_name = root_obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(file_stem);

    let base_id = sanitize_file_id(raw_name, "mypaint_brush");
    let preset_id = unique_id(&base_id, used_ids);
    used_ids.insert(preset_id.clone());
    let cleaned_name = clean_imported_brush_name(raw_name);
    let preset_name = unique_name(&cleaned_name, used_names);
    used_names.insert(preset_name.clone());

    let mut preset = BrushPreset {
        id: preset_id,
        name: preset_name,
        shape: BrushShape::Circle,
        shape_id: Some("circle".to_string()),
        author: Some("MyPaint Import".to_string()),
        version: Some("MYB".to_string()),
        source_engine: Some("mypaint".to_string()),
        size_dynamics_enabled: false,
        ..BrushPreset::default()
    };
    let warnings = Vec::new();

    // 1. radius_logarithmic -> size_dynamics & size_curve
    if let Some(rad) = read_setting(settings, "radius_logarithmic") {
        if !rad.pressure.is_empty() {
            let sample_xs = [0.0, 0.25, 0.5, 0.75, 1.0];
            let radii: Vec<f64> = sample_xs
                .iter()
                .map(|&x| (rad.base_value + eval_piecewise(&rad.pressure, x)).exp())
                .collect();
            let max_r = radii.iter().copied().fold(1e-6_f64, f64::max);
            let min_r = radii.iter().copied().fold(f64::INFINITY, f64::min);
            if (max_r - min_r) / max_r > 0.02 {
                let curve_pts: Vec<(f64, f64)> = sample_xs
                    .iter()
                    .zip(radii.iter())
                    .map(|(&x, &r)| (x, (r / max_r).clamp(0.05, 1.0)))
                    .collect();
                preset.size_dynamics_enabled = true;
                preset.size_sensor = "pressure".to_string();
                preset.size_curve = format_spline_curve(&curve_pts);
            }
        }
    }

    // 2. hardness -> hardness / hfade / vfade (+ softness pressure curve)
    if let Some(hard) = read_setting(settings, "hardness") {
        let h = hard.base_value.clamp(0.05, 1.0);
        preset.hardness = h;
        preset.hfade = h;
        preset.vfade = h;
        if !hard.pressure.is_empty() {
            let sample_xs = [0.0, 0.5, 1.0];
            let vals: Vec<(f64, f64)> = sample_xs
                .iter()
                .map(|&x| {
                    let v = (hard.base_value + eval_piecewise(&hard.pressure, x)).clamp(0.1, 1.0);
                    (x, v)
                })
                .collect();
            let span = vals
                .iter()
                .map(|(_, y)| *y)
                .fold(0.0_f64, f64::max)
                - vals
                    .iter()
                    .map(|(_, y)| *y)
                    .fold(1.0_f64, f64::min);
            if span > 0.02 {
                preset.softness_dynamics_enabled = true;
                preset.softness_sensor = "pressure".to_string();
                preset.softness_curve = format_spline_curve(&vals);
            }
        }
    }

    // 3. opaque & opaque_multiply -> opacity + opacity_dynamics
    let opaque_opt = read_setting(settings, "opaque");
    let om_opt = read_setting(settings, "opaque_multiply");
    let base_opaque = opaque_opt
        .as_ref()
        .map(|s| s.base_value)
        .unwrap_or(1.0);
    let eval_combined_opacity = |p: f64| -> f64 {
        let op = match &opaque_opt {
            Some(s) if !s.pressure.is_empty() => (s.base_value + eval_piecewise(&s.pressure, p)).clamp(0.0, 2.0),
            _ => base_opaque.clamp(0.0, 2.0),
        };
        let om = match &om_opt {
            Some(s) if !s.pressure.is_empty() => (s.base_value + eval_piecewise(&s.pressure, p)).clamp(0.0, 1.0),
            Some(s) if s.base_value > 0.0 => s.base_value.clamp(0.0, 1.0),
            _ => 1.0,
        };
        (op * om).clamp(0.0, 1.0)
    };

    let has_op_pressure = opaque_opt.as_ref().is_some_and(|s| !s.pressure.is_empty())
        || om_opt.as_ref().is_some_and(|s| !s.pressure.is_empty());
    if has_op_pressure {
        let sample_xs = [0.0, 0.25, 0.5, 0.75, 1.0];
        let vals: Vec<f64> = sample_xs.iter().map(|&x| eval_combined_opacity(x)).collect();
        let max_v = vals.iter().copied().fold(0.0_f64, f64::max);
        let min_v = vals.iter().copied().fold(1.0_f64, f64::min);
        preset.opacity = max_v.clamp(0.08, 1.0);
        if max_v > 1e-4 && (max_v - min_v) > 0.02 {
            let norm_pts: Vec<(f64, f64)> = sample_xs
                .iter()
                .zip(vals.iter())
                .map(|(&x, &v)| (x, (v / max_v).clamp(0.0, 1.0)))
                .collect();
            preset.opacity_dynamics_enabled = true;
            preset.opacity_sensor = "pressure".to_string();
            preset.opacity_curve = format_spline_curve(&norm_pts);
        }
    } else {
        preset.opacity = eval_combined_opacity(1.0).clamp(0.08, 1.0);
    }

    // 4. dabs_per_basic_radius / dabs_per_actual_radius -> spacing
    let dabs_basic = read_setting(settings, "dabs_per_basic_radius")
        .map(|s| s.base_value.max(0.0))
        .unwrap_or(0.0);
    let dabs_actual = read_setting(settings, "dabs_per_actual_radius")
        .map(|s| s.base_value.max(0.0))
        .unwrap_or(0.0);
    let total_dabs_per_radius = dabs_basic + dabs_actual;
    if total_dabs_per_radius > 0.05 {
        // spacing 是直径比例（2 * radius），因此 spacing = 1 / (2 * dabs_per_radius)
        preset.spacing = (0.5 / total_dabs_per_radius).clamp(0.02, 1.5);
    } else {
        preset.spacing = 0.12;
    }

    // 5. offset_by_random -> scatter
    if let Some(off) = read_setting(settings, "offset_by_random") {
        let scatter_base = (off.base_value.max(0.0) * 0.25).clamp(0.0, 1.0);
        preset.scatter = scatter_base;
        if !off.pressure.is_empty() && scatter_base > 0.001 {
            let sample_xs = [0.0, 0.5, 1.0];
            let vals: Vec<f64> = sample_xs
                .iter()
                .map(|&x| (off.base_value + eval_piecewise(&off.pressure, x)).max(0.0))
                .collect();
            let max_s = vals.iter().copied().fold(0.0_f64, f64::max);
            if max_s > 1e-4 {
                let norm_pts: Vec<(f64, f64)> = sample_xs
                    .iter()
                    .zip(vals.iter())
                    .map(|(&x, &v)| (x, (v / max_s).clamp(0.0, 1.0)))
                    .collect();
                preset.scatter = (max_s * 0.25).clamp(0.0, 1.0);
                preset.scatter_dynamics_enabled = true;
                preset.scatter_sensor = "pressure".to_string();
                preset.scatter_curve = format_spline_curve(&norm_pts);
            }
        }
    }

    // 6. elliptical_dab_ratio & elliptical_dab_angle -> ratio & rotation
    if let Some(ratio) = read_setting(settings, "elliptical_dab_ratio") {
        let r = ratio.base_value.max(1.0);
        preset.ratio = (1.0 / r).clamp(0.05, 1.0);
    }
    if let Some(angle) = read_setting(settings, "elliptical_dab_angle") {
        if !angle.direction.is_empty() {
            preset.rotation_dynamics_enabled = true;
            preset.rotation_sensor = "drawingAngle".to_string();
            preset.rotation_curve = "0,0;1,1;".to_string();
            preset.smooth_rotation = true;
        } else if !angle.random.is_empty() {
            preset.random_rotation = true;
            preset.rotation_jitter = (peak_abs_points(&angle.random) / 180.0).clamp(0.05, 1.0);
        }
    }

    // 7. eraser -> is_eraser
    if let Some(eraser) = read_setting(settings, "eraser") {
        if eraser.base_value > 0.5 {
            preset.is_eraser = true;
        }
    }

    // 8. smudge / smudge_length -> smudge_enabled / smudge_rate / color_rate
    let smudge_opt = read_setting(settings, "smudge");
    let smudge_len_opt = read_setting(settings, "smudge_length");
    if let Some(sm) = smudge_opt {
        let peak_smudge = if !sm.pressure.is_empty() {
            [0.0, 0.5, 1.0]
                .iter()
                .map(|&x| (sm.base_value + eval_piecewise(&sm.pressure, x)).clamp(0.0, 1.0))
                .fold(0.0_f64, f64::max)
        } else {
            sm.base_value.clamp(0.0, 1.0)
        };
        if peak_smudge > 0.05 {
            preset.smudge_enabled = true;
            preset.smudge_rate = peak_smudge.clamp(0.05, 1.0);
            preset.color_rate = (1.0 - peak_smudge * 0.65).clamp(0.0, 1.0);
            if let Some(sl) = smudge_len_opt {
                preset.smudge_dulling = sl.base_value > 0.0 && sl.base_value < 0.4;
            }
        }
    }

    // 9. change_color_h/s/v & color_h/s/v (inputs) -> HSV 色彩抖动
    let eval_color_jitter = |change_keys: &[&str], color_key: &str| -> f64 {
        let mut jitter = 0.0_f64;
        for &ck in change_keys {
            if let Some(s) = read_setting(settings, ck) {
                jitter = jitter
                    .max(s.base_value.abs())
                    .max(peak_abs_points(&s.pressure))
                    .max(peak_abs_points(&s.random));
            }
        }
        if let Some(s) = read_setting(settings, color_key) {
            // color_h/s/v 的 base_value 是保存时的预览色，仅其动态输入曲线代表抖动
            jitter = jitter
                .max(peak_abs_points(&s.pressure))
                .max(peak_abs_points(&s.random));
        }
        jitter.clamp(0.0, 1.0)
    };

    preset.hue_jitter = eval_color_jitter(&["change_color_h"], "color_h");
    preset.saturation_jitter =
        eval_color_jitter(&["change_color_s", "change_color_hsv_s", "change_color_hsl_s"], "color_s");
    preset.value_jitter = eval_color_jitter(&["change_color_v", "change_color_l"], "color_v");
    if preset.hue_jitter > 0.001 || preset.saturation_jitter > 0.001 || preset.value_jitter > 0.001
    {
        preset.color_dynamics_enabled = true;
    }

    let preset = preset.sanitized();
    let package_bytes = BrushPackageCodec::encode(&preset, None, None, None, None, None, true)
        .map_err(|e| format!("编码 .myb -> .mrb 笔刷包失败: {e}"))?;

    Ok(KppImportResult {
        preset,
        warnings,
        package_bytes,
        embedded_pattern_png: None,
        embedded_shape: None,
        embedded_masked_shape: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_myb_parses_pressure_smudge_eraser_and_hsv() {
        let myb_json = r#"{
            "version": 3,
            "settings": {
                "radius_logarithmic": {
                    "base_value": 1.2,
                    "inputs": { "pressure": [[0.0, -0.8], [1.0, 0.4]] }
                },
                "hardness": { "base_value": 0.65, "inputs": {} },
                "opaque": { "base_value": 0.9, "inputs": {} },
                "opaque_multiply": {
                    "base_value": 0.0,
                    "inputs": { "pressure": [[0.0, 0.0], [1.0, 1.0]] }
                },
                "dabs_per_actual_radius": { "base_value": 4.0, "inputs": {} },
                "offset_by_random": { "base_value": 0.8, "inputs": {} },
                "elliptical_dab_ratio": { "base_value": 4.0, "inputs": {} },
                "elliptical_dab_angle": {
                    "base_value": 90.0,
                    "inputs": { "direction": [[0.0, 0.0], [180.0, 180.0]] }
                },
                "eraser": { "base_value": 0.0, "inputs": {} },
                "smudge": { "base_value": 0.7, "inputs": {} },
                "smudge_length": { "base_value": 0.3, "inputs": {} },
                "change_color_h": { "base_value": 0.2, "inputs": {} }
            }
        }"#;

        let mut used_ids = HashSet::new();
        let mut used_names = HashSet::new();
        let res = convert_myb_bytes_to_mrb(
            myb_json.as_bytes(),
            Some("Wet_Chisel_(mypaint).myb"),
            &mut used_ids,
            &mut used_names,
        )
        .expect("convert myb");

        let p = &res.preset;
        assert_eq!(p.id, "Wet_Chisel__mypaint_");
        assert_eq!(p.name, "Wet Chisel");
        assert_eq!(p.source_engine.as_deref(), Some("mypaint"));
        assert!(p.size_dynamics_enabled);
        assert!(p.opacity_dynamics_enabled);
        assert!((p.opacity - 0.9).abs() < 1e-6);
        assert!((p.hardness - 0.65).abs() < 1e-6);
        assert!((p.spacing - 0.125).abs() < 1e-6);
        assert!((p.scatter - 0.2).abs() < 1e-6);
        assert!((p.ratio - 0.25).abs() < 1e-6);
        assert!(p.rotation_dynamics_enabled);
        assert_eq!(p.rotation_sensor, "drawingAngle");
        assert!(!p.is_eraser);
        assert!(p.smudge_enabled);
        assert!((p.smudge_rate - 0.7).abs() < 1e-6);
        assert!(p.smudge_dulling);
        assert!(p.color_dynamics_enabled);
        assert!((p.hue_jitter - 0.2).abs() < 1e-6);

        let decoded = BrushPackageCodec::decode(&res.package_bytes).expect("decode myb mrb");
        assert!(decoded.preset.is_same_as(p));

        // 测试橡皮擦
        let eraser_myb = r#"{"version":3,"settings":{"eraser":{"base_value":1.0,"inputs":{}}}}"#;
        let res_e = convert_myb_bytes_to_mrb(
            eraser_myb.as_bytes(),
            Some("MyPaint_Eraser.myb"),
            &mut used_ids,
            &mut used_names,
        )
        .expect("convert eraser myb");
        assert!(res_e.preset.is_eraser);
    }
}
