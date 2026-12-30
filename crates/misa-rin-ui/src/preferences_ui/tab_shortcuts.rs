//! Preferences Tab 4: Shortcuts (workspace layout, preset, import/export, conflict banner, keymap tables).

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, BrushDragBinding, LassoModifier, PreferenceItemId, ShortcutEntry, ShortcutPreset,
    WorkspaceLayout,
};

// =============================================================================
// Reusable Concrete Setting Rows — Tab 4: Shortcuts
// =============================================================================

#[component]
fn pref_seg_lasso_add(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 26) {
            Row(gap: 0, height: 24, align: center) {
                if app.preferences.lasso_add_modifier == LassoModifier::Shift {
                    Button(
                        id: pref_lasso_add_shift_on,
                        label: app.preferences.lasso_shift_label,
                        height: 24,
                        variant: pref_seg_active,
                    ) => app.set_lasso_add_modifier(LassoModifier::Shift)
                } else {
                    Button(
                        id: pref_lasso_add_shift_off,
                        label: app.preferences.lasso_shift_label,
                        height: 24,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_lasso_add_modifier(LassoModifier::Shift)
                }
                Stack(variant: pref_rule_line, width: 1, height: 24) {}
                if app.preferences.lasso_add_modifier == LassoModifier::Alt {
                    Button(
                        id: pref_lasso_add_alt_on,
                        label: app.preferences.lasso_alt_label,
                        height: 24,
                        variant: pref_seg_active,
                    ) => app.set_lasso_add_modifier(LassoModifier::Alt)
                } else {
                    Button(
                        id: pref_lasso_add_alt_off,
                        label: app.preferences.lasso_alt_label,
                        height: 24,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_lasso_add_modifier(LassoModifier::Alt)
                }
                Stack(variant: pref_rule_line, width: 1, height: 24) {}
                if app.preferences.lasso_add_modifier == LassoModifier::Ctrl {
                    Button(
                        id: pref_lasso_add_ctrl_on,
                        label: app.preferences.lasso_ctrl_label,
                        height: 24,
                        variant: pref_seg_active,
                    ) => app.set_lasso_add_modifier(LassoModifier::Ctrl)
                } else {
                    Button(
                        id: pref_lasso_add_ctrl_off,
                        label: app.preferences.lasso_ctrl_label,
                        height: 24,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_lasso_add_modifier(LassoModifier::Ctrl)
                }
            }
        }
    }
}

#[component]
fn pref_seg_lasso_subtract(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 26) {
            Row(gap: 0, height: 24, align: center) {
                if app.preferences.lasso_subtract_modifier == LassoModifier::Shift {
                    Button(
                        id: pref_lasso_sub_shift_on,
                        label: app.preferences.lasso_shift_label,
                        height: 24,
                        variant: pref_seg_active,
                    ) => app.set_lasso_subtract_modifier(LassoModifier::Shift)
                } else {
                    Button(
                        id: pref_lasso_sub_shift_off,
                        label: app.preferences.lasso_shift_label,
                        height: 24,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_lasso_subtract_modifier(LassoModifier::Shift)
                }
                Stack(variant: pref_rule_line, width: 1, height: 24) {}
                if app.preferences.lasso_subtract_modifier == LassoModifier::Alt {
                    Button(
                        id: pref_lasso_sub_alt_on,
                        label: app.preferences.lasso_alt_label,
                        height: 24,
                        variant: pref_seg_active,
                    ) => app.set_lasso_subtract_modifier(LassoModifier::Alt)
                } else {
                    Button(
                        id: pref_lasso_sub_alt_off,
                        label: app.preferences.lasso_alt_label,
                        height: 24,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_lasso_subtract_modifier(LassoModifier::Alt)
                }
                Stack(variant: pref_rule_line, width: 1, height: 24) {}
                if app.preferences.lasso_subtract_modifier == LassoModifier::Ctrl {
                    Button(
                        id: pref_lasso_sub_ctrl_on,
                        label: app.preferences.lasso_ctrl_label,
                        height: 24,
                        variant: pref_seg_active,
                    ) => app.set_lasso_subtract_modifier(LassoModifier::Ctrl)
                } else {
                    Button(
                        id: pref_lasso_sub_ctrl_off,
                        label: app.preferences.lasso_ctrl_label,
                        height: 24,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_lasso_subtract_modifier(LassoModifier::Ctrl)
                }
            }
        }
    }
}

#[component]
fn pref_shortcut_gestures(app: misarin::Client, entry: ShortcutEntry, compact: bool) -> impl View {
    ui! {
        Row(gap: 0) {
            Stack(width: 22) {}
            Column(gap: 6, padding_y: 4) {
                ForEach(items: entry.gestures, key: id) |gesture| {
                    if gesture.id == "lasso_add" {
                        if compact {
                            Column(gap: 4) {
                                Text(content: gesture.label, emphasis: secondary)
                                pref_seg_lasso_add(app: app)
                            }
                        } else {
                            Row(gap: 8, align: center) {
                                Text(content: gesture.label, emphasis: secondary)
                                Spacer
                                pref_seg_lasso_add(app: app)
                            }
                        }
                    } else if gesture.id == "lasso_subtract" {
                        if compact {
                            Column(gap: 4) {
                                Text(content: gesture.label, emphasis: secondary)
                                pref_seg_lasso_subtract(app: app)
                            }
                        } else {
                            Row(gap: 8, align: center) {
                                Text(content: gesture.label, emphasis: secondary)
                                Spacer
                                pref_seg_lasso_subtract(app: app)
                            }
                        }
                    } else {
                        Row(gap: 8, align: center) {
                            Text(content: gesture.label, emphasis: secondary)
                            Spacer
                            Text(content: gesture.keys, style: code, emphasis: secondary)
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn pref_seg_brush_drag(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.brush_drag == BrushDragBinding::PrimaryAlt {
                    Button(
                        id: pref_drag_prim_on,
                        label: app.preferences.brush_drag_primary_label,
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_brush_drag(BrushDragBinding::PrimaryAlt)
                } else {
                    Button(
                        id: pref_drag_prim_off,
                        label: app.preferences.brush_drag_primary_label,
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_brush_drag(BrushDragBinding::PrimaryAlt)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.brush_drag == BrushDragBinding::ShiftAlt {
                    Button(
                        id: pref_drag_shift_on,
                        label: app.preferences.brush_drag_shift_label,
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_brush_drag(BrushDragBinding::ShiftAlt)
                } else {
                    Button(
                        id: pref_drag_shift_off,
                        label: app.preferences.brush_drag_shift_label,
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_brush_drag(BrushDragBinding::ShiftAlt)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.brush_drag == BrushDragBinding::Disabled {
                    Button(
                        id: pref_drag_dis_on,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_brush_drag(BrushDragBinding::Disabled)
                } else {
                    Button(
                        id: pref_drag_dis_off,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_brush_drag(BrushDragBinding::Disabled)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_brush_drag(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::BrushDragResize {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "画布拖动调笔刷", "zh-Hant" => "畫布拖曳調筆刷", "en" => "Canvas Brush Resize", "ja" => "ドラッグでブラシサイズ", "ko" => "캔버스 드래그 브러시 조절" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "画布拖动调笔刷", "zh-Hant" => "畫布拖曳調筆刷", "en" => "Canvas Brush Resize", "ja" => "ドラッグでブラシサイズ", "ko" => "캔버스 드래그 브러시 조절" },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_brush_drag(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::BrushDragResize {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "画布拖动调笔刷", "zh-Hant" => "畫布拖曳調筆刷", "en" => "Canvas Brush Resize", "ja" => "ドラッグでブラシサイズ", "ko" => "캔버스 드래그 브러시 조절" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "画布拖动调笔刷", "zh-Hant" => "畫布拖曳調筆刷", "en" => "Canvas Brush Resize", "ja" => "ドラッグでブラシサイズ", "ko" => "캔버스 드래그 브러시 조절" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_seg_brush_drag(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_ctrl_keys_import_row(#[session] draft: StudioDraft) -> impl View {
    ui! {
        Button(
            id: pref_keys_import_row,
            label: tr! { "zh-Hans" => "导入方案", "zh-Hant" => "匯入配置", "en" => "Import", "ja" => "読込", "ko" => "가져오기" },
            pick: draft.import_shortcut_profile,
            files: ".json",
            variant: sharp_btn,
        ) => draft.shortcut_import_trigger.add(1)
    }
}

#[component]
pub fn pref_ctrl_keys_export_row(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Button(
            id: pref_keys_export_row,
            label: tr! { "zh-Hans" => "导出方案", "zh-Hant" => "匯出配置", "en" => "Export", "ja" => "書出", "ko" => "내보내기" },
            save: draft.shortcut_profile_path,
            suggested_name: tr! {
                "zh-Hans" => "MisaRin2-keymap.json",
                "zh-Hant" => "MisaRin2-keymap.json",
                "en" => "MisaRin2-keymap.json",
                "ja" => "MisaRin2-keymap.json",
                "ko" => "MisaRin2-keymap.json"
            },
            variant: sharp_btn,
        ) => app.export_shortcuts(draft.shortcut_profile_path)
    }
}

#[component]
pub fn pref_ctrl_keys_reset_row(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_keys_reset_row,
            label: tr! { "zh-Hans" => "恢复默认", "zh-Hant" => "恢復預設", "en" => "Reset", "ja" => "初期化", "ko" => "초기화" },
            variant: pref_danger_btn,
        ) => app.reset_shortcuts()
    }
}

#[component]
pub fn pref_row_shortcut_profile_actions(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::ShortcutProfileActions {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "快捷键方案", "zh-Hant" => "快捷鍵配置", "en" => "Shortcut Profile", "ja" => "ショートカット設定", "ko" => "단축키 프로필" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "快捷键方案", "zh-Hant" => "快捷鍵配置", "en" => "Shortcut Profile", "ja" => "ショートカット設定", "ko" => "단축키 프로필" },
                        )
                    }
                }
                Flow(gap: 6) {
                    pref_ctrl_keys_import_row()
                    pref_ctrl_keys_export_row(app: app)
                    pref_ctrl_keys_reset_row(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::ShortcutProfileActions {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "快捷键方案", "zh-Hant" => "快捷鍵配置", "en" => "Shortcut Profile", "ja" => "ショートカット設定", "ko" => "단축키 프로필" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "快捷键方案", "zh-Hant" => "快捷鍵配置", "en" => "Shortcut Profile", "ja" => "ショートカット設定", "ko" => "단축키 프로필" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    Row(gap: 8, align: center) {
                        pref_ctrl_keys_import_row()
                        pref_ctrl_keys_export_row(app: app)
                        pref_ctrl_keys_reset_row(app: app)
                    }
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_ctrl_key_reassign(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_key_reassign,
            label: tr! {
                "zh-Hans" => "改分配给当前命令",
                "zh-Hant" => "改指派給目前命令",
                "en" => "Reassign",
                "ja" => "再割り当て",
                "ko" => "다시 할당"
            },
            variant: sharp_btn,
        ) => app.reassign_shortcut()
    }
}

#[component]
pub fn pref_shortcut_conflict_banner(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Stack(variant: pref_conflict_banner) {
            if compact {
                Column(gap: 6, padding_x: 10, padding_y: 8, align: leading) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "快捷键已占用：{v}",
                            "zh-Hant" => "快捷鍵已佔用：{v}",
                            "en" => "Shortcut in use: {v}",
                            "ja" => "使用中のキー：{v}",
                            "ko" => "이미 사용 중: {v}";
                            v: app.preferences.shortcut_conflict
                        },
                        color: status.error,
                    )
                    if app.preferences.can_reassign_shortcut {
                        pref_ctrl_key_reassign(app: app)
                    }
                }
            } else {
                Row(gap: 8, padding_x: 10, padding_y: 6, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "快捷键已占用：{v}",
                            "zh-Hant" => "快捷鍵已佔用：{v}",
                            "en" => "Shortcut in use: {v}",
                            "ja" => "使用中のキー：{v}",
                            "ko" => "이미 사용 중: {v}";
                            v: app.preferences.shortcut_conflict
                        },
                        color: status.error,
                    )
                    Spacer
                    if app.preferences.can_reassign_shortcut {
                        pref_ctrl_key_reassign(app: app)
                    }
                }
            }
        }
    }
}

#[component]
pub fn pref_seg_workspace_layout(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.panels.layout == WorkspaceLayout::Floating {
                    Button(
                        id: pref_ws_flt_on,
                        label: tr! { "zh-Hans" => "MisaRin2", "zh-Hant" => "MisaRin2", "en" => "MisaRin2", "ja" => "MisaRin2", "ko" => "MisaRin2" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_workspace_layout(WorkspaceLayout::Floating)
                } else {
                    Button(
                        id: pref_ws_flt_off,
                        label: tr! { "zh-Hans" => "MisaRin2", "zh-Hant" => "MisaRin2", "en" => "MisaRin2", "ja" => "MisaRin2", "ko" => "MisaRin2" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_workspace_layout(WorkspaceLayout::Floating)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.panels.layout == WorkspaceLayout::Sai2 {
                    Button(
                        id: pref_ws_sai2_on,
                        label: tr! { "zh-Hans" => "SAI2", "zh-Hant" => "SAI2", "en" => "SAI2", "ja" => "SAI2", "ko" => "SAI2" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_workspace_layout(WorkspaceLayout::Sai2)
                } else {
                    Button(
                        id: pref_ws_sai2_off,
                        label: tr! { "zh-Hans" => "SAI2", "zh-Hant" => "SAI2", "en" => "SAI2", "ja" => "SAI2", "ko" => "SAI2" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_workspace_layout(WorkspaceLayout::Sai2)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.panels.layout == WorkspaceLayout::Csp {
                    Button(
                        id: pref_ws_csp_on,
                        label: tr! { "zh-Hans" => "CSP", "zh-Hant" => "CSP", "en" => "CSP", "ja" => "CSP", "ko" => "CSP" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_workspace_layout(WorkspaceLayout::Csp)
                } else {
                    Button(
                        id: pref_ws_csp_off,
                        label: tr! { "zh-Hans" => "CSP", "zh-Hant" => "CSP", "en" => "CSP", "ja" => "CSP", "ko" => "CSP" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_workspace_layout(WorkspaceLayout::Csp)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_workspace_layout(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Text(
                    content: tr! {
                        "zh-Hans" => "工作区布局",
                        "zh-Hant" => "工作區版面",
                        "en" => "Workspace Layout",
                        "ja" => "ワークスペース",
                        "ko" => "작업 영역 레이아웃"
                    },
                )
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_workspace_layout(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "工作区布局",
                                "zh-Hant" => "工作區版面",
                                "en" => "Workspace Layout",
                                "ja" => "ワークスペース",
                                "ko" => "작업 영역 레이아웃"
                            },
                            lines: 1,
                        )
                    }
                    pref_seg_workspace_layout(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_seg_shortcut_preset(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.shortcut_preset == ShortcutPreset::Photoshop {
                    Button(
                        id: pref_ksp_ps_on,
                        label: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_shortcut_preset(ShortcutPreset::Photoshop)
                } else {
                    Button(
                        id: pref_ksp_ps_off,
                        label: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_shortcut_preset(ShortcutPreset::Photoshop)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.shortcut_preset == ShortcutPreset::ClipStudioPaint {
                    Button(
                        id: pref_ksp_csp_on,
                        label: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_shortcut_preset(ShortcutPreset::ClipStudioPaint)
                } else {
                    Button(
                        id: pref_ksp_csp_off,
                        label: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_shortcut_preset(ShortcutPreset::ClipStudioPaint)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.shortcut_preset == ShortcutPreset::Sai2 {
                    Button(
                        id: pref_ksp_sai2_on,
                        label: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_shortcut_preset(ShortcutPreset::Sai2)
                } else {
                    Button(
                        id: pref_ksp_sai2_off,
                        label: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_shortcut_preset(ShortcutPreset::Sai2)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.shortcut_preset == ShortcutPreset::Krita {
                    Button(
                        id: pref_ksp_krita_on,
                        label: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_shortcut_preset(ShortcutPreset::Krita)
                } else {
                    Button(
                        id: pref_ksp_krita_off,
                        label: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_shortcut_preset(ShortcutPreset::Krita)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_shortcut_preset(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Text(
                    content: tr! {
                        "zh-Hans" => "快捷键方案",
                        "zh-Hant" => "快捷鍵方案",
                        "en" => "Shortcut Scheme",
                        "ja" => "ショートカット方式",
                        "ko" => "단축키 프리셋"
                    },
                )
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_shortcut_preset(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "快捷键方案",
                                "zh-Hant" => "快捷鍵方案",
                                "en" => "Shortcut Scheme",
                                "ja" => "ショートカット方式",
                                "ko" => "단축키 프리셋"
                            },
                            lines: 1,
                        )
                    }
                    pref_seg_shortcut_preset(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_ctrl_key_search(app: misarin::Client) -> impl View {
    ui! {
        TextInput(
            id: pref_key_search,
            label: tr! {
                "zh-Hans" => "搜索命令",
                "zh-Hant" => "搜尋命令",
                "en" => "Search Commands",
                "ja" => "コマンドを検索",
                "ko" => "명령 검색"
            },
            label_hidden: true,
            current: app.preferences.shortcut_query,
            prompt: tr! {
                "zh-Hans" => "过滤命令或按键…",
                "zh-Hant" => "過濾命令或按鍵…",
                "en" => "Filter commands or keys…",
                "ja" => "コマンドやキーを絞り込み…",
                "ko" => "명령 또는 키 필터링…"
            },
        ) => app.set_shortcut_query(app.preferences.shortcut_query)
    }
}

#[component]
pub fn pref_ctrl_keys_import(#[session] draft: StudioDraft) -> impl View {
    ui! {
        Button(
            id: pref_keys_import,
            label: tr! {
                "zh-Hans" => "导入方案",
                "zh-Hant" => "匯入配置",
                "en" => "Import",
                "ja" => "読込",
                "ko" => "가져오기"
            },
            pick: draft.import_shortcut_profile,
            files: ".json",
            variant: sharp_btn,
        ) => draft.shortcut_import_trigger.add(1)
    }
}

#[component]
pub fn pref_ctrl_keys_export(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Button(
            id: pref_keys_export,
            label: tr! {
                "zh-Hans" => "导出方案",
                "zh-Hant" => "匯出配置",
                "en" => "Export",
                "ja" => "書出",
                "ko" => "내보내기"
            },
            save: draft.shortcut_profile_path,
            suggested_name: tr! {
                "zh-Hans" => "MisaRin2-keymap.json",
                "zh-Hant" => "MisaRin2-keymap.json",
                "en" => "MisaRin2-keymap.json",
                "ja" => "MisaRin2-keymap.json",
                "ko" => "MisaRin2-keymap.json"
            },
            variant: sharp_btn,
        ) => app.export_shortcuts(draft.shortcut_profile_path)
    }
}

#[component]
pub fn pref_ctrl_keys_reset(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_keys_reset,
            label: tr! {
                "zh-Hans" => "恢复默认",
                "zh-Hant" => "恢復預設",
                "en" => "Reset",
                "ja" => "初期化",
                "ko" => "초기화"
            },
            variant: pref_danger_btn,
        ) => app.reset_shortcuts()
    }
}

#[component]
pub fn pref_shortcuts_table(
    app: misarin::Client,
    entries: Vec<ShortcutEntry>,
    compact: bool,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: pref_table_frame) {
            Column(gap: 0) {
                ForEach(items: entries, key: id) |entry| {
                    Column(gap: 6, padding_x: 10, padding_y: 7) {
                        if compact {
                            pref_shortcut_heading(app: app, entry: entry)
                            Row(gap: 6, align: center) {
                                Spacer
                                pref_shortcut_keys(app: app, entry: entry)
                            }
                        } else {
                            Row(gap: 8, align: center) {
                                pref_shortcut_heading(app: app, entry: entry)
                                Spacer
                                pref_shortcut_keys(app: app, entry: entry)
                            }
                        }
                        if entry.has_gestures
                            && (entry.gesture_matched
                                || app.preferences.highlighted_shortcut_id == entry.id
                                || draft.expanded_shortcut_id == entry.id)
                        {
                            pref_shortcut_gestures(app: app, entry: entry, compact: compact)
                        }
                    }
                    Divider
                }
            }
        }
    }
}

#[component]
fn pref_shortcut_heading(
    app: misarin::Client,
    entry: ShortcutEntry,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            if entry.id == app.preferences.highlighted_shortcut_id {
                Stack(variant: active_accent_line, width: 3, height: 18) {}
            }
            if entry.has_gestures {
                if entry.gesture_matched || entry.id == app.preferences.highlighted_shortcut_id {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "▾", "zh-Hant" => "▾", "en" => "▾", "ja" => "▾", "ko" => "▾" })
                        if entry.id == app.preferences.highlighted_shortcut_id {
                            Text(content: entry.label, bold: true, color: accent, lines: 1)
                        } else {
                            Text(content: entry.label, lines: 1)
                        }
                    }
                } else if draft.expanded_shortcut_id == entry.id {
                    Button(id: pref_collapse_tool, label: entry.label, variant: pref_search_locate_btn) {
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "▾", "zh-Hant" => "▾", "en" => "▾", "ja" => "▾", "ko" => "▾" })
                            Text(content: entry.label, lines: 1)
                        }
                    } => draft.expanded_shortcut_id.set("")
                } else {
                    Button(id: pref_expand_tool, label: entry.label, variant: pref_search_locate_btn) {
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "▸", "zh-Hant" => "▸", "en" => "▸", "ja" => "▸", "ko" => "▸" })
                            Text(content: entry.label, lines: 1)
                        }
                    } => draft.expanded_shortcut_id.set(entry.id)
                }
            } else if entry.id == app.preferences.highlighted_shortcut_id {
                Text(content: entry.label, bold: true, color: accent, lines: 1)
            } else {
                Text(content: entry.label, lines: 1)
            }
        }
    }
}

#[component]
fn pref_shortcut_keys(app: misarin::Client, entry: ShortcutEntry) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            if entry.editable {
                ShortcutInput(
                    id: pref_key_entry,
                    label: entry.label,
                    label_hidden: true,
                    current: entry.keys,
                    prompt: tr! {
                        "zh-Hans" => "按下组合键…",
                        "zh-Hant" => "按下組合鍵…",
                        "en" => "Press keys…",
                        "ja" => "キーを入力…",
                        "ko" => "단축키 입력…"
                    },
                    empty: tr! {
                        "zh-Hans" => "未分配",
                        "zh-Hant" => "未指派",
                        "en" => "Unassigned",
                        "ja" => "未割り当て",
                        "ko" => "미할당"
                    },
                ) => app.set_shortcut(entry.id, entry.keys)
                if entry.modified {
                    Button(
                        id: pref_restore_key,
                        label: tr! {
                            "zh-Hans" => "还原",
                            "zh-Hant" => "還原",
                            "en" => "Reset",
                            "ja" => "戻す",
                            "ko" => "복원"
                        },
                        height: 24,
                        variant: sharp_micro,
                    ) => app.reset_shortcut(entry.id)
                }
            } else {
                if entry.keys != "" {
                    Text(content: entry.keys, style: code, emphasis: secondary)
                }
            }
        }
    }
}

/// Tab 4: Shortcuts (Brush Drag modifier, Shortcut Scheme 4-preset bar, search + profile actions, conflict banner, compact table).
#[component]
pub fn preferences_shortcuts_tab(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            pref_row_brush_drag(app: app, compact: compact)
            Divider
            pref_row_workspace_layout(app: app, compact: compact)
            Divider
            pref_row_shortcut_preset(app: app, compact: compact)
            Divider

            // Toolbar: Command search + Import / Export / Reset Keymap
            if compact {
                Column(gap: 8, padding_y: 8) {
                    Row(gap: 6, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::ShortcutProfileActions {
                            Stack(variant: active_accent_line, width: 3, height: 22) {}
                        }
                        pref_ctrl_key_search(app: app)
                    }
                    Flow(gap: 6) {
                        pref_ctrl_keys_import()
                        pref_ctrl_keys_export(app: app)
                        pref_ctrl_keys_reset(app: app)
                    }
                }
            } else {
                Row(gap: 8, padding_y: 10, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::ShortcutProfileActions {
                        Stack(variant: active_accent_line, width: 3, height: 22) {}
                    }
                    pref_ctrl_key_search(app: app)
                    pref_ctrl_keys_import()
                    pref_ctrl_keys_export(app: app)
                    pref_ctrl_keys_reset(app: app)
                }
            }

            if app.preferences.shortcut_conflict != "" {
                pref_shortcut_conflict_banner(app: app, compact: compact)
                Stack(height: 8) {}
            }

            pref_shortcuts_table(
                app: app,
                entries: app.preferences.shortcut_entries,
                compact: compact,
            )
        }
    }
}
