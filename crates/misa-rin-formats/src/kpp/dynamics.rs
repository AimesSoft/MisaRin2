use std::collections::HashMap;
use std::f64::consts::TAU;

use super::png_xml::{XmlElement, param_bool, param_str, parse_xml};

#[derive(Debug, Clone)]
pub(super) struct ParsedChannel {
    pub(super) enabled: bool,
    pub(super) curve: String,
    pub(super) sensor: String,
    pub(super) combine_mode: Option<u32>,
}

pub(super) fn parse_kpp_channel(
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

fn parse_sensor_param_value(raw: &str, sensors: &mut Vec<String>, curve_out: &mut Option<String>) {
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

pub(super) fn normalize_unit_or_pct(v: f64) -> f64 {
    if !v.is_finite() {
        return 1.0;
    }
    if v > 1.0 && v <= 100.0 {
        (v / 100.0).clamp(0.0, 1.0)
    } else {
        v.clamp(0.0, 1.0)
    }
}

pub(super) fn kpp_angle_to_deg(angle: f64) -> f64 {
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

pub(super) fn normalize_deg_180(deg: f64) -> f64 {
    let mut a = deg % 360.0;
    if a > 180.0 {
        a -= 360.0;
    } else if a < -180.0 {
        a += 360.0;
    }
    a.clamp(-180.0, 180.0)
}
