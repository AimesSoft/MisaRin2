use serde_json::{Map, Value, json};

use crate::actions::{ActionStep, ActionStepKind, LayerTargetRef};

use super::descriptor::{
    AtnDescriptor, AtnRefItem, AtnValue, RawAtnItem, format_number, unit_suffix,
};
use super::select_set::{map_select_event, map_set_event};

pub(super) fn extract_layer_target_from_refs(refs: &[AtnRefItem]) -> Option<LayerTargetRef> {
    for r in refs {
        match r {
            AtnRefItem::Enumerated { type_id, value, .. } if type_id == "Ordn" => {
                match value.as_str() {
                    "Frwr" => return Some(LayerTargetRef::Forward),
                    "Bckw" => return Some(LayerTargetRef::Backward),
                    "Frnt" => return Some(LayerTargetRef::Front),
                    "Back" => return Some(LayerTargetRef::Back),
                    "Trgt" => return Some(LayerTargetRef::Active),
                    _ => {}
                }
            }
            AtnRefItem::Name { value, .. } => {
                if !value.is_empty() {
                    return Some(LayerTargetRef::ByName(value.clone()));
                }
            }
            AtnRefItem::Identifier { id, .. } => {
                return Some(LayerTargetRef::ById(id.to_string()));
            }
            _ => {}
        }
    }
    None
}

pub(super) fn extract_layer_target(desc: Option<&AtnDescriptor>) -> Option<LayerTargetRef> {
    let d = desc?;
    let refs = d.get_reference("null")?;
    extract_layer_target_from_refs(refs)
}

pub(super) fn map_ps_blend_mode(ps_mode: &str) -> &'static str {
    match ps_mode {
        "Nrml" | "normal" => "Normal",
        "Dslv" | "dissolve" => "Dissolve",
        "Drkn" | "darken" => "Darken",
        "Mltp" | "multiply" => "Multiply",
        "CBrn" | "colorBurn" => "ColorBurn",
        "linearBurn" | "LBrn" => "LinearBurn",
        "darkerColor" | "DkCl" => "DarkerColor",
        "Lghn" | "lighten" => "Lighten",
        "Scrn" | "screen" => "Screen",
        "CDdg" | "colorDodge" => "ColorDodge",
        "linearDodge" | "LDdg" => "LinearDodge",
        "lighterColor" | "LgCl" => "LighterColor",
        "Ovrl" | "overlay" => "Overlay",
        "SftL" | "softLight" => "SoftLight",
        "HrdL" | "hardLight" => "HardLight",
        "vividLight" | "VvdL" => "VividLight",
        "linearLight" | "LnrL" => "LinearLight",
        "pinLight" | "PnLt" => "PinLight",
        "hardMix" | "HrdM" => "HardMix",
        "Dfrn" | "difference" => "Difference",
        "Xclu" | "exclusion" => "Exclusion",
        "blendSubtraction" | "Sbtr" => "Subtract",
        "blendDivide" | "Dvde" => "Divide",
        "H   " | "hue" => "Hue",
        "Strt" | "saturation" => "Saturation",
        "Clr " | "color" => "Color",
        "Lmns" | "luminosity" => "Luminosity",
        _ => "Normal",
    }
}

fn map_ps_resample(ps_intr: Option<&str>) -> &'static str {
    match ps_intr {
        Some("Nrst") | Some("nearestNeighbor") => "Nearest",
        Some("Blnr") | Some("bilinear") => "Bilinear",
        Some("Bcbc")
        | Some("bicubic")
        | Some("bicubicSmoother")
        | Some("bicubicSharper")
        | Some("bicubicAutomatic") => "Lanczos",
        _ => "Bilinear",
    }
}

fn map_ps_anchor(hrzn: Option<&str>, vrtc: Option<&str>) -> &'static str {
    match (vrtc.unwrap_or("Cntr"), hrzn.unwrap_or("Cntr")) {
        ("Top ", "Left") => "TopLeft",
        ("Top ", "Cntr") => "TopCenter",
        ("Top ", "Rght") => "TopRight",
        ("Cntr", "Left") => "MiddleLeft",
        ("Cntr", "Cntr") => "Center",
        ("Cntr", "Rght") => "MiddleRight",
        ("Btom", "Left") => "BottomLeft",
        ("Btom", "Cntr") => "BottomCenter",
        ("Btom", "Rght") => "BottomRight",
        _ => "Center",
    }
}

pub(super) fn extract_rgb_argb(desc: &AtnDescriptor) -> Option<(u32, u8, u8, u8)> {
    let r = desc.get_f64("Rd  ")?.round().clamp(0.0, 255.0) as u8;
    let g = desc.get_f64("Grn ")?.round().clamp(0.0, 255.0) as u8;
    let b = desc.get_f64("Bl  ")?.round().clamp(0.0, 255.0) as u8;
    let argb = 0xFF00_0000u32 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
    Some((argb, r, g, b))
}

pub(super) fn build_unsupported_step(step_id: String, item: &RawAtnItem) -> ActionStep {
    let ps_name = if item.display_name.trim().is_empty() {
        item.event_id.trim().to_string()
    } else {
        item.display_name.trim().to_string()
    };

    let (raw_params, mut detail_lines) = match &item.descriptor {
        Some(desc) => {
            let mut lines = Vec::new();
            lines.push(format!("PS 事件: {} ({ps_name})", item.event_id.trim()));
            desc.to_detail_lines("", &mut lines, 24);
            (desc.to_json(), lines)
        }
        None => (
            Value::Object(Map::new()),
            vec![format!("PS 事件: {} ({ps_name})", item.event_id.trim())],
        ),
    };
    if detail_lines.len() == 1 && item.descriptor.is_some() {
        detail_lines.push("（无额外描述符参数）".to_string());
    }

    ActionStep {
        id: step_id,
        name: ps_name.clone(),
        summary: format!("未映射的 Photoshop 步骤 ({})", item.event_id.trim()),
        detail_lines,
        enabled: false,
        modal_control: item.with_dialog,
        has_dialog: item.with_dialog,
        expanded: item.expanded,
        kind: ActionStepKind::UnsupportedImported {
            ps_event: item.event_id.clone(),
            ps_name,
            raw_params,
        },
    }
}

pub(super) fn map_atn_item_to_step(step_id: String, item: RawAtnItem) -> ActionStep {
    let desc = item.descriptor.as_ref();
    let event = item.event_id.as_str();
    let display = item.display_name.trim();

    match event {
        // --- Filters ---
        "GsnB" | "gaussianBlur" => {
            let radius = desc.and_then(|d| d.get_f64("Rds ")).unwrap_or(5.0);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "高斯模糊".to_string()
                } else {
                    display.to_string()
                },
                summary: format!("高斯模糊 · 半径 {} px", format_number(radius)),
                detail_lines: vec![
                    "滤镜: GaussianBlur".to_string(),
                    format!("半径 (p1): {} px", format_number(radius)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "GaussianBlur",
                        "p1": radius,
                        "p2": 0.0,
                        "p3": 0.0,
                        "int_param": 0
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "Blr " | "blurEvent" | "BlrM" | "blurMore" => {
            let is_more = matches!(event, "BlrM" | "blurMore");
            let radius = if is_more { 3.5 } else { 1.5 };
            let default_name = if is_more { "进一步模糊" } else { "模糊" };
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    default_name.to_string()
                } else {
                    display.to_string()
                },
                summary: format!("高斯模糊 · 半径 {} px", format_number(radius)),
                detail_lines: vec![
                    "滤镜: GaussianBlur".to_string(),
                    format!("半径 (p1): {} px", format_number(radius)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "GaussianBlur",
                        "p1": radius,
                        "p2": 0.0,
                        "p3": 0.0,
                        "int_param": 0
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "HStr" | "hueSaturation" => {
            let (hue, sat, light) = extract_hue_saturation(desc);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "色相 / 饱和度".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "色相 {}, 饱和度 {}, 明度 {}",
                    format_number(hue),
                    format_number(sat),
                    format_number(light)
                ),
                detail_lines: vec![
                    "滤镜: HueSaturation".to_string(),
                    format!("色相 (p1): {}", format_number(hue)),
                    format!("饱和度 (p2): {}", format_number(sat)),
                    format!("明度 (p3): {}", format_number(light)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "HueSaturation",
                        "p1": hue,
                        "p2": sat,
                        "p3": light,
                        "int_param": 0,
                        "hue": hue,
                        "saturation": sat,
                        "lightness": light
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "BrgC" | "brightnessEvent" | "brightnessContrast" => {
            let brightness = desc.and_then(|d| d.get_f64("Brgh")).unwrap_or(0.0);
            let contrast = desc.and_then(|d| d.get_f64("Cntr")).unwrap_or(0.0);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "亮度 / 对比度".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "亮度 {}, 对比度 {}",
                    format_number(brightness),
                    format_number(contrast)
                ),
                detail_lines: vec![
                    "滤镜: BrightnessContrast".to_string(),
                    format!("亮度 (p1): {}", format_number(brightness)),
                    format!("对比度 (p2): {}", format_number(contrast)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "BrightnessContrast",
                        "p1": brightness,
                        "p2": contrast,
                        "p3": 0.0,
                        "int_param": 0,
                        "brightness": brightness / 100.0,
                        "contrast": contrast / 100.0
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "Invr" | "invert" => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "反相".to_string()
            } else {
                display.to_string()
            },
            summary: "颜色反相".to_string(),
            detail_lines: vec!["滤镜: Invert".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.apply_filter_direct".to_string(),
                params: json!({ "kind": "Invert" }),
                layer_target: Some(LayerTargetRef::Active),
            },
        },
        "USM " | "unsharpMask" | "Shrp" | "sharpen" => {
            let amount = desc.and_then(|d| d.get_f64("Amnt")).unwrap_or(50.0);
            let radius = desc.and_then(|d| d.get_f64("Rds ")).unwrap_or(1.0);
            let threshold = desc.and_then(|d| d.get_f64("Thsh")).unwrap_or(0.0);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "锐化".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "锐化 · 数量 {}%, 半径 {} px",
                    format_number(amount),
                    format_number(radius)
                ),
                detail_lines: vec![
                    "滤镜: Sharpen".to_string(),
                    format!("数量 (p1): {}%", format_number(amount)),
                    format!("半径 (p2): {} px", format_number(radius)),
                    format!("阈值 (p3): {}", format_number(threshold)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "Sharpen",
                        "p1": amount,
                        "p2": radius,
                        "p3": threshold,
                        "int_param": threshold.round() as i64
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "AdNs" | "addNoise" => {
            let amount = desc.and_then(|d| d.get_f64("Ns  ")).unwrap_or(10.0);
            let mono = desc.and_then(|d| d.get_bool("Mnch")).unwrap_or(false);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "添加杂色".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "杂色 · 数量 {}%{}",
                    format_number(amount),
                    if mono { " (单色)" } else { "" }
                ),
                detail_lines: vec![
                    "滤镜: Noise".to_string(),
                    format!("数量 (p1): {}%", format_number(amount)),
                    format!("单色: {}", if mono { "是" } else { "否" }),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "Noise",
                        "p1": amount,
                        "p2": 0.0,
                        "p3": 0.0,
                        "int_param": if mono { 1 } else { 0 },
                        "monochromatic": mono
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "Dstt" | "desaturate" | "BlWh" | "blackAndWhite" => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "去色 / 黑白".to_string()
            } else {
                display.to_string()
            },
            summary: "黑白去色".to_string(),
            detail_lines: vec!["滤镜: BlackAndWhite".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: matches!(event, "BlWh" | "blackAndWhite") || item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.apply_filter_direct".to_string(),
                params: json!({
                    "kind": "BlackAndWhite",
                    "p1": 0.0,
                    "p2": 100.0,
                    "p3": 0.0,
                    "int_param": 0
                }),
                layer_target: Some(LayerTargetRef::Active),
            },
        },

        // --- Geometry & Canvas ---
        "ImgS" | "imageSize" => {
            let width_uf = desc.and_then(|d| d.get_unit_float("Wdth"));
            let height_uf = desc.and_then(|d| d.get_unit_float("Hght"));
            let intr = desc.and_then(|d| d.get_enum("Intr")).map(|(_, v)| v);
            let resample = map_ps_resample(intr);

            let mut params = Map::new();
            let mut detail_lines = Vec::new();
            let mut summary_parts = Vec::new();

            if let Some((unit, val)) = width_uf {
                if unit == "#Prc" {
                    params.insert("width_percent".to_string(), json!(val));
                } else {
                    params.insert("width".to_string(), json!(val.round() as i64));
                }
                let text = format!("{}{}", format_number(val), unit_suffix(unit));
                detail_lines.push(format!("宽度: {text}"));
                summary_parts.push(format!("宽 {text}"));
            }
            if let Some((unit, val)) = height_uf {
                if unit == "#Prc" {
                    params.insert("height_percent".to_string(), json!(val));
                } else {
                    params.insert("height".to_string(), json!(val.round() as i64));
                }
                let text = format!("{}{}", format_number(val), unit_suffix(unit));
                detail_lines.push(format!("高度: {text}"));
                summary_parts.push(format!("高 {text}"));
            }
            params.insert("resample".to_string(), json!(resample));
            detail_lines.push(format!("重采样: {resample}"));

            let summary = if summary_parts.is_empty() {
                format!("图像大小 · {resample}")
            } else {
                format!("{} · {resample}", summary_parts.join(" × "))
            };

            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "图像大小".to_string()
                } else {
                    display.to_string()
                },
                summary,
                detail_lines,
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.resize_image".to_string(),
                    params: Value::Object(params),
                    layer_target: None,
                },
            }
        }
        "CnvS" | "canvasSize" => {
            let width = desc
                .and_then(|d| d.get_f64("Wdth"))
                .map(|v| v.round() as i64);
            let height = desc
                .and_then(|d| d.get_f64("Hght"))
                .map(|v| v.round() as i64);
            let hrzn = desc.and_then(|d| d.get_enum("Hrzn")).map(|(_, v)| v);
            let vrtc = desc.and_then(|d| d.get_enum("Vrtc")).map(|(_, v)| v);
            let relative = desc.and_then(|d| d.get_bool("Rltv")).unwrap_or(false);
            let anchor = map_ps_anchor(hrzn, vrtc);

            let mut params = Map::new();
            let mut detail_lines = Vec::new();
            if let Some(w) = width {
                params.insert("width".to_string(), json!(w));
                detail_lines.push(format!("宽度: {w} px"));
            }
            if let Some(h) = height {
                params.insert("height".to_string(), json!(h));
                detail_lines.push(format!("高度: {h} px"));
            }
            params.insert("anchor".to_string(), json!(anchor));
            params.insert("relative".to_string(), json!(relative));
            detail_lines.push(format!("锚点: {anchor}"));
            if relative {
                detail_lines.push("相对增量: 是".to_string());
            }

            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "画布大小".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "画布 {} × {} ({anchor})",
                    width
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "自动".to_string()),
                    height
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "自动".to_string())
                ),
                detail_lines,
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.resize_canvas".to_string(),
                    params: Value::Object(params),
                    layer_target: None,
                },
            }
        }
        "Rtte" | "rotateEventEnum" => {
            let angle = desc.and_then(|d| d.get_f64("Angl")).unwrap_or(90.0);
            let norm = ((angle % 360.0) + 360.0) % 360.0;
            let (target, summary, params) = if (norm - 90.0).abs() < 1e-3 {
                (
                    "misarin.rotate_canvas_90_cw",
                    "顺时针旋转 90°".to_string(),
                    json!({}),
                )
            } else if (norm - 270.0).abs() < 1e-3 {
                (
                    "misarin.rotate_canvas_90_ccw",
                    "逆时针旋转 90°".to_string(),
                    json!({}),
                )
            } else if (norm - 180.0).abs() < 1e-3 {
                (
                    "misarin.rotate_canvas_180",
                    "旋转 180°".to_string(),
                    json!({}),
                )
            } else {
                (
                    "misarin.apply_free_transform_direct",
                    format!("自由旋转 {}°", format_number(angle)),
                    json!({
                        "translate_x": 0.0,
                        "translate_y": 0.0,
                        "scale_x": 1.0,
                        "scale_y": 1.0,
                        "rotation_deg": angle
                    }),
                )
            };
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "旋转画布".to_string()
                } else {
                    display.to_string()
                },
                summary,
                detail_lines: vec![format!("角度: {}°", format_number(angle))],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: target.to_string(),
                    params,
                    layer_target: None,
                },
            }
        }
        "Flip" | "flip" => {
            let axis = desc.and_then(|d| d.get_enum("Axis")).map(|(_, v)| v);
            let is_vertical = matches!(axis, Some("Vrtc") | Some("vertical"));
            let (target, label) = if is_vertical {
                ("misarin.flip_canvas_vertical", "垂直翻转画布")
            } else {
                ("misarin.flip_canvas_horizontal", "水平翻转画布")
            };
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    label.to_string()
                } else {
                    display.to_string()
                },
                summary: label.to_string(),
                detail_lines: vec![format!(
                    "方向: {}",
                    if is_vertical { "垂直" } else { "水平" }
                )],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: target.to_string(),
                    params: json!({}),
                    layer_target: None,
                },
            }
        }

        // --- Layer Operations ---
        "Mk  " | "make" => {
            let target_class = desc
                .and_then(|d| d.get_reference("null"))
                .and_then(|refs| refs.first())
                .map(|r| match r {
                    AtnRefItem::Class { class_id, .. }
                    | AtnRefItem::Property { class_id, .. }
                    | AtnRefItem::Enumerated { class_id, .. }
                    | AtnRefItem::Offset { class_id, .. }
                    | AtnRefItem::Identifier { class_id, .. }
                    | AtnRefItem::Index { class_id, .. }
                    | AtnRefItem::Name { class_id, .. } => class_id.as_str(),
                });

            let is_layer = matches!(
                target_class,
                None | Some("Lyr ") | Some("layer") | Some("layerSection")
            );
            if !is_layer {
                return build_unsupported_step(step_id, &item);
            }

            let layer_name = desc
                .and_then(|d| d.get_descriptor("Usng"))
                .and_then(|u| u.get_text("Nm  "))
                .map(str::to_string);
            let mut params = Map::new();
            let mut detail_lines = Vec::new();
            if let Some(ref name) = layer_name {
                params.insert("name".to_string(), json!(name));
                detail_lines.push(format!("图层名: {name}"));
            }
            let summary = match &layer_name {
                Some(name) => format!("新建图层 \"{name}\""),
                None => "新建透明图层".to_string(),
            };
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "新建图层".to_string()
                } else {
                    display.to_string()
                },
                summary,
                detail_lines,
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.add_layer".to_string(),
                    params: Value::Object(params),
                    layer_target: None,
                },
            }
        }
        "Dplc" | "duplicate" => {
            let layer_target = extract_layer_target(desc).unwrap_or(LayerTargetRef::Active);
            let new_name = desc.and_then(|d| d.get_text("Nm  ")).map(str::to_string);
            let mut params = Map::new();
            let mut detail_lines =
                vec![format!("目标图层: {}", format_layer_target(&layer_target))];
            if let Some(ref name) = new_name {
                params.insert("name".to_string(), json!(name));
                detail_lines.push(format!("副本名称: {name}"));
            }
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "复制图层".to_string()
                } else {
                    display.to_string()
                },
                summary: match &new_name {
                    Some(name) => format!("复制图层为 \"{name}\""),
                    None => format!("复制 {}", format_layer_target(&layer_target)),
                },
                detail_lines,
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.duplicate_layer".to_string(),
                    params: Value::Object(params),
                    layer_target: Some(layer_target),
                },
            }
        }
        "Dlt " | "delete" => {
            let layer_target = extract_layer_target(desc).unwrap_or(LayerTargetRef::Active);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "删除图层".to_string()
                } else {
                    display.to_string()
                },
                summary: format!("删除 {}", format_layer_target(&layer_target)),
                detail_lines: vec![format!("目标图层: {}", format_layer_target(&layer_target))],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.delete_layer".to_string(),
                    params: json!({}),
                    layer_target: Some(layer_target),
                },
            }
        }
        "Mrg2" | "mergeLayersNew" | "mergeLayers" => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "向下合并图层".to_string()
            } else {
                display.to_string()
            },
            summary: "向下合并当前图层".to_string(),
            detail_lines: vec!["目标图层: 当前图层".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.merge_layer_down".to_string(),
                params: json!({}),
                layer_target: Some(LayerTargetRef::Active),
            },
        },
        "MrgV" | "mergeVisible" | "FltI" | "flattenImage" => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "拼合图层".to_string()
            } else {
                display.to_string()
            },
            summary: if matches!(event, "MrgV" | "mergeVisible") {
                "合并可见图层".to_string()
            } else {
                "拼合图像".to_string()
            },
            detail_lines: vec![format!("原事件: {}", event.trim())],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.flatten_layers".to_string(),
                params: json!({}),
                layer_target: None,
            },
        },
        "Slct" | "select" => map_select_event(step_id, item),
        "setd" | "set" => map_set_event(step_id, item),

        // --- Selection / Stop / Transform ---
        "Invs" | "inverse" => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "反选".to_string()
            } else {
                display.to_string()
            },
            summary: "反转当前选区".to_string(),
            detail_lines: vec!["操作: 反选".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.invert_selection".to_string(),
                params: json!({}),
                layer_target: None,
            },
        },
        "Stop" | "stop" => {
            let message = desc
                .and_then(|d| d.get_text("Msge"))
                .unwrap_or_default()
                .to_string();
            let allow_continue = desc.and_then(|d| d.get_bool("Cntn")).unwrap_or(false);
            let summary = if message.is_empty() {
                if allow_continue {
                    "停止（允许继续）".to_string()
                } else {
                    "停止回放".to_string()
                }
            } else {
                message.clone()
            };
            let mut detail_lines = Vec::new();
            if !message.is_empty() {
                detail_lines.push(format!("提示消息: {message}"));
            }
            detail_lines.push(format!(
                "允许继续: {}",
                if allow_continue { "是" } else { "否" }
            ));
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "停止".to_string()
                } else {
                    display.to_string()
                },
                summary,
                detail_lines,
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Stop {
                    message,
                    allow_continue,
                },
            }
        }
        "Trnf" | "transform" => {
            let (tx, ty) = desc
                .and_then(|d| d.get_descriptor("Ofst"))
                .map(|o| {
                    (
                        o.get_f64("Hrzn").unwrap_or(0.0),
                        o.get_f64("Vrtc").unwrap_or(0.0),
                    )
                })
                .unwrap_or((0.0, 0.0));
            let sx = desc
                .and_then(|d| d.get_unit_float("Wdth"))
                .map(|(u, v)| if u == "#Prc" { v / 100.0 } else { v })
                .unwrap_or(1.0);
            let sy = desc
                .and_then(|d| d.get_unit_float("Hght"))
                .map(|(u, v)| if u == "#Prc" { v / 100.0 } else { v })
                .unwrap_or(1.0);
            let rotation_deg = desc.and_then(|d| d.get_f64("Angl")).unwrap_or(0.0);

            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "自由变换".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "缩放 {}%×{}%, 旋转 {}°",
                    format_number(sx * 100.0),
                    format_number(sy * 100.0),
                    format_number(rotation_deg)
                ),
                detail_lines: vec![
                    format!("平移: ({}, {})", format_number(tx), format_number(ty)),
                    format!("缩放: ({}, {})", format_number(sx), format_number(sy)),
                    format!("旋转: {}°", format_number(rotation_deg)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_free_transform_direct".to_string(),
                    params: json!({
                        "translate_x": tx,
                        "translate_y": ty,
                        "scale_x": sx,
                        "scale_y": sy,
                        "rotation_deg": rotation_deg
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }

        // --- Fallback: preserve unmapped Photoshop step losslessly ---
        _ => build_unsupported_step(step_id, &item),
    }
}

fn extract_hue_saturation(desc: Option<&AtnDescriptor>) -> (f64, f64, f64) {
    let Some(d) = desc else {
        return (0.0, 0.0, 0.0);
    };
    if d.get("H   ").is_some() || d.get("Strt").is_some() || d.get("Lght").is_some() {
        return (
            d.get_f64("H   ").unwrap_or(0.0),
            d.get_f64("Strt").unwrap_or(0.0),
            d.get_f64("Lght").unwrap_or(0.0),
        );
    }
    if let Some(adjs) = d.get_list("Adjs") {
        for entry in adjs {
            if let AtnValue::Descriptor(adj) = entry {
                return (
                    adj.get_f64("H   ").unwrap_or(0.0),
                    adj.get_f64("Strt").unwrap_or(0.0),
                    adj.get_f64("Lght").unwrap_or(0.0),
                );
            }
        }
    }
    (0.0, 0.0, 0.0)
}


pub(super) fn format_layer_target(target: &LayerTargetRef) -> String {
    match target {
        LayerTargetRef::Active => "当前图层".to_string(),
        LayerTargetRef::ByName(name) => format!("图层 \"{name}\""),
        LayerTargetRef::Forward => "上一图层".to_string(),
        LayerTargetRef::Backward => "下一图层".to_string(),
        LayerTargetRef::Front => "最顶图层".to_string(),
        LayerTargetRef::Back => "最底图层".to_string(),
        LayerTargetRef::ById(id) => format!("图层 #{id}"),
    }
}

