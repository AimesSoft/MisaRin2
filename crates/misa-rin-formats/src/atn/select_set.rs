use serde_json::json;

use crate::actions::{ActionStep, ActionStepKind, LayerTargetRef};

use super::descriptor::{AtnRefItem, RawAtnItem, format_number};
use super::mapping::{
    build_unsupported_step, extract_layer_target, extract_layer_target_from_refs,
    extract_rgb_argb, format_layer_target, map_ps_blend_mode,
};

pub(super) fn map_select_event(step_id: String, item: RawAtnItem) -> ActionStep {
    let display = item.display_name.trim();
    let target = extract_layer_target(item.descriptor.as_ref());

    match target {
        Some(LayerTargetRef::Forward) => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "选择上一图层".to_string()
            } else {
                display.to_string()
            },
            summary: "选择上一图层 (Forward)".to_string(),
            detail_lines: vec!["目标图层: 上一层 (Forward)".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.select_relative_layer".to_string(),
                params: json!({ "direction": "forward" }),
                layer_target: Some(LayerTargetRef::Forward),
            },
        },
        Some(LayerTargetRef::Backward) => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "选择下一图层".to_string()
            } else {
                display.to_string()
            },
            summary: "选择下一图层 (Backward)".to_string(),
            detail_lines: vec!["目标图层: 下一层 (Backward)".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.select_relative_layer".to_string(),
                params: json!({ "direction": "backward" }),
                layer_target: Some(LayerTargetRef::Backward),
            },
        },
        Some(LayerTargetRef::Front) => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "选择最顶图层".to_string()
            } else {
                display.to_string()
            },
            summary: "选择最顶图层 (Front)".to_string(),
            detail_lines: vec!["目标图层: 最顶层 (Front)".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.select_relative_layer".to_string(),
                params: json!({ "direction": "front" }),
                layer_target: Some(LayerTargetRef::Front),
            },
        },
        Some(LayerTargetRef::Back) => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "选择最底图层".to_string()
            } else {
                display.to_string()
            },
            summary: "选择最底图层 (Back)".to_string(),
            detail_lines: vec!["目标图层: 最底层 (Back)".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.select_relative_layer".to_string(),
                params: json!({ "direction": "back" }),
                layer_target: Some(LayerTargetRef::Back),
            },
        },
        Some(LayerTargetRef::ByName(name)) => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                format!("选择图层 \"{name}\"")
            } else {
                display.to_string()
            },
            summary: format!("按名称选择图层 \"{name}\""),
            detail_lines: vec![format!("目标图层名: {name}")],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.select_layer_by_name".to_string(),
                params: json!({ "name": name }),
                layer_target: Some(LayerTargetRef::ByName(name)),
            },
        },
        _ => build_unsupported_step(step_id, &item),
    }
}

pub(super) fn map_set_event(step_id: String, item: RawAtnItem) -> ActionStep {
    let Some(desc) = item.descriptor.as_ref() else {
        return build_unsupported_step(step_id, &item);
    };
    let display = item.display_name.trim();
    let null_refs = desc.get_reference("null").unwrap_or(&[]);

    // 1. 选区全选 / 取消选区 (null = prop Chnl.fsel)
    let is_selection = null_refs.iter().any(|r| {
        matches!(
            r,
            AtnRefItem::Property { key_id, .. } if key_id == "fsel"
        )
    });
    if is_selection {
        if let Some((_, enum_val)) = desc.get_enum("T   ") {
            match enum_val {
                "Al  " | "allEnum" => {
                    return ActionStep {
                        id: step_id,
                        name: if display.is_empty() {
                            "全选".to_string()
                        } else {
                            display.to_string()
                        },
                        summary: "全选画布".to_string(),
                        detail_lines: vec!["选区: 全部".to_string()],
                        enabled: item.enabled,
                        modal_control: item.with_dialog,
                        has_dialog: item.with_dialog,
                        expanded: item.expanded,
                        kind: ActionStepKind::Command {
                            target: "misarin.select_all".to_string(),
                            params: json!({}),
                            layer_target: None,
                        },
                    };
                }
                "None" | "none" => {
                    return ActionStep {
                        id: step_id,
                        name: if display.is_empty() {
                            "取消选择".to_string()
                        } else {
                            display.to_string()
                        },
                        summary: "取消当前选区".to_string(),
                        detail_lines: vec!["选区: 无".to_string()],
                        enabled: item.enabled,
                        modal_control: item.with_dialog,
                        has_dialog: item.with_dialog,
                        expanded: item.expanded,
                        kind: ActionStepKind::Command {
                            target: "misarin.deselect".to_string(),
                            params: json!({}),
                            layer_target: None,
                        },
                    };
                }
                _ => {}
            }
        }
    }

    // 2. 前景色 / 背景色 (null = prop Clr .FrgC / BckC)
    let is_fg = null_refs
        .iter()
        .any(|r| matches!(r, AtnRefItem::Property { key_id, .. } if key_id == "FrgC"));
    let is_bg = null_refs
        .iter()
        .any(|r| matches!(r, AtnRefItem::Property { key_id, .. } if key_id == "BckC"));
    if is_fg || is_bg {
        if let Some(color_desc) = desc.get_descriptor("T   ") {
            if let Some((argb, r, g, b)) = extract_rgb_argb(color_desc) {
                let hex = format!("#{r:02X}{g:02X}{b:02X}");
                let (target, label) = if is_fg {
                    ("misarin.set_primary_color_argb", "设置前景色")
                } else {
                    ("misarin.set_secondary_color_argb", "设置背景色")
                };
                return ActionStep {
                    id: step_id,
                    name: if display.is_empty() {
                        label.to_string()
                    } else {
                        display.to_string()
                    },
                    summary: format!("{label} {hex}"),
                    detail_lines: vec![format!("颜色: {hex} (RGB {r}, {g}, {b})")],
                    enabled: item.enabled,
                    modal_control: item.with_dialog,
                    has_dialog: item.with_dialog,
                    expanded: item.expanded,
                    kind: ActionStepKind::Command {
                        target: target.to_string(),
                        params: json!({
                            "argb": argb as i64,
                            "hex": hex,
                            "r": r,
                            "g": g,
                            "b": b
                        }),
                        layer_target: None,
                    },
                };
            }
        }
    }

    // 3. 图层属性设置（不透明度、混合模式、名称、可见性）
    if let Some(to_desc) = desc.get_descriptor("T   ") {
        let layer_target =
            extract_layer_target_from_refs(null_refs).unwrap_or(LayerTargetRef::Active);

        if let Some((unit, raw_opct)) = to_desc.get_unit_float("Opct") {
            let opacity = if unit == "#Prc" || raw_opct > 1.0 {
                (raw_opct / 100.0).clamp(0.0, 1.0)
            } else {
                raw_opct.clamp(0.0, 1.0)
            };
            return ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "设置图层不透明度".to_string()
                } else {
                    display.to_string()
                },
                summary: format!("不透明度 {}%", format_number(opacity * 100.0)),
                detail_lines: vec![
                    format!("目标图层: {}", format_layer_target(&layer_target)),
                    format!(
                        "不透明度: {} ({}%)",
                        format_number(opacity),
                        format_number(opacity * 100.0)
                    ),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.set_layer_opacity".to_string(),
                    params: json!({ "opacity": opacity }),
                    layer_target: Some(layer_target),
                },
            };
        }

        if let Some((_, ps_mode)) = to_desc.get_enum("Md  ") {
            let mode = map_ps_blend_mode(ps_mode);
            return ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "设置混合模式".to_string()
                } else {
                    display.to_string()
                },
                summary: format!("混合模式: {mode}"),
                detail_lines: vec![
                    format!("目标图层: {}", format_layer_target(&layer_target)),
                    format!("混合模式: {mode} (PS: {})", ps_mode.trim()),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.set_layer_blend_mode".to_string(),
                    params: json!({ "mode": mode }),
                    layer_target: Some(layer_target),
                },
            };
        }

        if let Some(new_name) = to_desc.get_text("Nm  ") {
            return ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "重命名图层".to_string()
                } else {
                    display.to_string()
                },
                summary: format!("重命名为 \"{new_name}\""),
                detail_lines: vec![
                    format!("目标图层: {}", format_layer_target(&layer_target)),
                    format!("新名称: {new_name}"),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.rename_layer".to_string(),
                    params: json!({ "name": new_name }),
                    layer_target: Some(layer_target),
                },
            };
        }

        if let Some(visible) = to_desc.get_bool("Vsbl") {
            return ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "设置图层可见性".to_string()
                } else {
                    display.to_string()
                },
                summary: if visible {
                    "显示图层"
                } else {
                    "隐藏图层"
                }
                .to_string(),
                detail_lines: vec![
                    format!("目标图层: {}", format_layer_target(&layer_target)),
                    format!("可见: {}", if visible { "是" } else { "否" }),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.set_layer_visibility".to_string(),
                    params: json!({ "visible": visible }),
                    layer_target: Some(layer_target),
                },
            };
        }
    }

    build_unsupported_step(step_id, &item)
}

