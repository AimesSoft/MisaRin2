//! Touch-mode contextual quick-action floating bar docked to the top-left of the
//! drawing canvas area (offset clear of the 22px canvas rulers), surfacing
//! high-frequency actions (undo, redo, transparent-eraser mode for brush & fill tools)
//! plus keyboard-dependent desktop operations (deselect, additive multi-select, end curve pen,
//! vector pen commit/anchor/modifier toggles, polygon close/undo, Shift/Alt/Ctrl constraints,
//! selection clipboard & transform) so tablets match desktop parity.

use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, CanvasTool, SelectionPenMode, SelectionShape, ShapeOrigin, TouchActionBarMode,
    TouchModifierKind,
};

/// Top-left contextual floating bar inside `canvas_stage` for touch devices
/// (or always when opted in via Brush & Stylus preferences).
#[component]
pub fn touch_canvas_action_bar(app: misarin::Client) -> impl View {
    ui! {
        Stack(align: top) {
            Timer(
                interval: 1.5,
                enabled: (app.touch_assist.bar_mode == TouchActionBarMode::Auto && window.touch)
                    || app.touch_assist.bar_mode == TouchActionBarMode::Always,
            ) => app.refresh_clipboard_state()

            if (app.touch_assist.bar_mode == TouchActionBarMode::Auto && window.touch)
                || app.touch_assist.bar_mode == TouchActionBarMode::Always
            {
                Column(gap: 0, padding_x: 26, padding_y: 0) {
                    // Vertical offset: clear 22px top ruler normally, or sit neatly below any active full-width top bar.
                    if app.free_transform.active {
                        Adaptive(id: touch_ft_top_offset) {
                            Layout(size: expanded) {
                                Stack(height: 68) {}
                            }
                            Layout(size: compact) {
                                Stack(height: 108) {}
                            }
                        }
                    } else if app.canvas_controls.active_tool == CanvasTool::Text
                        && app.text_tool.session_active
                    {
                        Stack(height: 68) {}
                    } else if app.active_scene3d.active && !app.filter_session.active {
                        Stack(height: 66) {}
                    } else if window.compact && app.canvas_controls.perf_overlay_enabled {
                        Stack(height: 42) {}
                    } else {
                        Stack(height: 26) {}
                    }

                    Row(gap: 0, align: top) {
                        Column(gap: 4, align: leading) {
                            // 0. Always-available quick actions: Undo, Redo, and Eraser mode toggle for brush/fill tools
                            touch_quick_actions_strip(app: app)

                            // 1. Active selection quick strip (visible under any tool while a selection exists)
                            if app.selection.has_selection
                                && !app.free_transform.active
                                && !app.filter_session.active
                                && !(app.canvas_controls.active_tool == CanvasTool::Text
                                    && app.text_tool.session_active)
                            {
                                touch_selection_strip(app: app)
                            }

                            // 2. Curve Pen active anchor disconnect (desktop: Esc / Cmd+Click) & eyedropper
                            if app.canvas_controls.active_tool == CanvasTool::CurvePen
                                && !app.free_transform.active
                                && !app.filter_session.active
                                && (!app.active_scene3d.active
                                    || app.canvas_controls.curve_point_count > 0)
                            {
                                touch_curve_pen_strip(app: app)
                            }

                            // 3. In-progress Polygon Selection commit / undo vertex / cancel
                            if app.canvas_controls.active_tool == CanvasTool::Selection
                                && app.brush_options.selection_shape == SelectionShape::Polygon
                                && app.touch_assist.polygon_selection_point_count > 0
                                && !app.free_transform.active
                                && !app.filter_session.active
                            {
                                touch_polygon_selection_strip(app: app)
                            }

                            // 4. Selection tool modifiers when no selection exists yet
                            if !app.selection.has_selection
                                && !app.free_transform.active
                                && !app.filter_session.active
                                && ((app.canvas_controls.active_tool == CanvasTool::Selection
                                    && (app.brush_options.selection_shape != SelectionShape::Polygon
                                        || app.touch_assist.polygon_selection_point_count == 0))
                                    || app.canvas_controls.active_tool == CanvasTool::Lasso
                                    || app.canvas_controls.active_tool == CanvasTool::MagicWand
                                    || app.canvas_controls.active_tool == CanvasTool::SelectionPen)
                            {
                                touch_selection_tool_modifiers_strip(app: app)
                            }

                            // 5. Vector Pen modifiers (Shift 45° / Alt break handle / Ctrl direct select) & path actions
                            if app.canvas_controls.active_tool == CanvasTool::VectorPen
                                && !app.free_transform.active
                                && !app.filter_session.active
                            {
                                touch_vector_pen_strip(app: app)
                            }

                            // 6. Perspective Pen pending 1st anchor cancel & eyedropper
                            if app.canvas_controls.active_tool == CanvasTool::PerspectivePen
                                && !app.free_transform.active
                                && !app.filter_session.active
                                && (!app.active_scene3d.active
                                    || app.touch_assist.perspective_pen_has_anchor)
                            {
                                touch_perspective_pen_strip(app: app)
                            }

                            // 6.5 Fill tools eyedropper
                            if (app.canvas_controls.active_tool == CanvasTool::Bucket
                                || app.canvas_controls.active_tool == CanvasTool::EncloseFill)
                                && !app.free_transform.active
                                && !app.filter_session.active
                                && !app.active_scene3d.active
                            {
                                touch_bucket_strip(app: app)
                            }

                            // 7. Shape tool proportional / 45° Shift constraint
                            if app.canvas_controls.active_tool == CanvasTool::Shape
                                && !app.free_transform.active
                                && !app.filter_session.active
                            {
                                touch_shape_constraint_strip(app: app)
                            }

                            // 8. Pen / Eraser Shift straight-line connect toggle
                            if (app.canvas_controls.active_tool == CanvasTool::Pen
                                || app.canvas_controls.active_tool == CanvasTool::Eraser)
                                && !app.free_transform.active
                                && !app.filter_session.active
                                && !app.active_scene3d.active
                            {
                                touch_brush_line_strip(app: app)
                            }

                            // 9. Free Transform Shift proportional / 15° snap constraint
                            if app.free_transform.active {
                                touch_transform_constraint_strip(app: app)
                            }

                            // 10. Text tool 15° rotation snap constraint
                            if app.canvas_controls.active_tool == CanvasTool::Text
                                && app.text_tool.session_active
                                && !app.free_transform.active
                                && !app.filter_session.active
                            {
                                touch_text_constraint_strip(app: app)
                            }

                            // 11. 3D Layer orbit mode single-finger Pan (Shift) / Zoom (Alt) toggles
                            if app.active_scene3d.active
                                && app.active_scene3d.orbit_mode
                                && !app.active_scene3d.quad_view_open
                                && !app.free_transform.active
                                && !app.filter_session.active
                            {
                                touch_scene3d_camera_strip(app: app)
                            }
                        }
                        Spacer
                    }
                }
            }
        }
    }
}

/// Always-available top-left quick actions: Undo, Redo, and (when using brush-related
/// tools or Bucket) transparent-eraser mode toggle.
#[component]
fn touch_quick_actions_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "撤销",
                        "zh-Hant" => "還原",
                        "en" => "Undo",
                        "ja" => "取り消す",
                        "ko" => "실행 취소"
                    },
                    keys: "cmd+z",
                ) {
                    IconButton(
                        id: touch_hud_undo,
                        icon: "assets/icons/undo.svg",
                        font_size: 13,
                        height: 28,
                        enabled: app.can_undo,
                        repeat: true,
                        variant: touch_hud_btn,
                        label: tr! {
                            "zh-Hans" => "撤销",
                            "zh-Hant" => "還原",
                            "en" => "Undo",
                            "ja" => "取り消す",
                            "ko" => "실행 취소"
                        },
                    ) => app.undo()
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "恢复",
                        "zh-Hant" => "重做",
                        "en" => "Redo",
                        "ja" => "やり直す",
                        "ko" => "다시 실행"
                    },
                    keys: "cmd+shift+z",
                ) {
                    IconButton(
                        id: touch_hud_redo,
                        icon: "assets/icons/redo.svg",
                        font_size: 13,
                        height: 28,
                        enabled: app.can_redo,
                        repeat: true,
                        variant: touch_hud_btn,
                        label: tr! {
                            "zh-Hans" => "恢复",
                            "zh-Hant" => "重做",
                            "en" => "Redo",
                            "ja" => "やり直す",
                            "ko" => "다시 실행"
                        },
                    ) => app.redo()
                }

                if !app.free_transform.active
                    && !app.filter_session.active
                    && !(app.active_scene3d.active && app.active_scene3d.orbit_mode)
                    && (app.canvas_controls.active_tool == CanvasTool::Pen
                        || app.canvas_controls.active_tool == CanvasTool::PerspectivePen
                        || app.canvas_controls.active_tool == CanvasTool::Spray
                        || app.canvas_controls.active_tool == CanvasTool::CurvePen
                        || app.canvas_controls.active_tool == CanvasTool::VectorPen
                        || app.canvas_controls.active_tool == CanvasTool::Shape
                        || app.canvas_controls.active_tool == CanvasTool::Bucket)
                {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "切换为橡皮（透明绘制）",
                            "zh-Hant" => "切換為橡皮（透明繪製）",
                            "en" => "Erase Mode (Transparent)",
                            "ja" => "消しゴム切替（透明描画）",
                            "ko" => "지우개 전환(투명 그리기)"
                        },
                    ) {
                        if app.brush_options.global_eraser_mode {
                            Button(
                                id: touch_hud_eraser_on,
                                label: tr! {
                                    "zh-Hans" => "橡皮",
                                    "zh-Hant" => "橡皮",
                                    "en" => "Eraser",
                                    "ja" => "消しゴム",
                                    "ko" => "지우개"
                                },
                                height: 28,
                                variant: touch_hud_active,
                            ) {
                                Label(
                                    title: tr! {
                                        "zh-Hans" => "橡皮",
                                        "zh-Hant" => "橡皮",
                                        "en" => "Eraser",
                                        "ja" => "消しゴム",
                                        "ko" => "지우개"
                                    },
                                    icon: "assets/icons/tool_eraser.svg",
                                    font_size: 12,
                                )
                            } => app.set_global_eraser_mode(false)
                        } else {
                            Button(
                                id: touch_hud_eraser_off,
                                label: tr! {
                                    "zh-Hans" => "橡皮",
                                    "zh-Hant" => "橡皮",
                                    "en" => "Eraser",
                                    "ja" => "消しゴム",
                                    "ko" => "지우개"
                                },
                                height: 28,
                                variant: touch_hud_btn,
                            ) {
                                Label(
                                    title: tr! {
                                        "zh-Hans" => "橡皮",
                                        "zh-Hant" => "橡皮",
                                        "en" => "Eraser",
                                        "ja" => "消しゴム",
                                        "ko" => "지우개"
                                    },
                                    icon: "assets/icons/tool_eraser.svg",
                                    font_size: 12,
                                )
                            } => app.set_global_eraser_mode(true)
                        }
                    }
                }

                if app.touch_assist.has_clipboard
                    && !app.free_transform.active
                    && !app.filter_session.active
                    && !(app.canvas_controls.active_tool == CanvasTool::Text
                        && app.text_tool.session_active)
                {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "粘贴为新图层",
                            "zh-Hant" => "貼上為新圖層",
                            "en" => "Paste as New Layer",
                            "ja" => "新規レイヤーに貼り付け",
                            "ko" => "새 레이어로 붙여넣기"
                        },
                        keys: app.keymap.mb_paste,
                    ) {
                        touch_paste_btn(app: app)
                    }
                }
            }
        }
    }
}

/// Active selection contextual bar: Deselect, Multi-select (when using selection tools),
/// Aspect lock (Rect/Ellipse), Erase toggle (SelectionPen), Invert, Clear, Transform, Copy, Cut, Paste.
#[component]
fn touch_selection_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            if window.compact {
                Column(gap: 4, padding_x: 6, padding_y: 4, align: leading) {
                    Row(gap: 4, align: center) {
                        touch_deselect_btn(app: app)
                        if app.canvas_controls.active_tool == CanvasTool::Selection
                            || app.canvas_controls.active_tool == CanvasTool::Lasso
                            || app.canvas_controls.active_tool == CanvasTool::MagicWand
                        {
                            touch_additive_toggle_btn(app: app)
                        }
                        if app.canvas_controls.active_tool == CanvasTool::Selection
                            && (app.brush_options.selection_shape == SelectionShape::Rectangle
                                || app.brush_options.selection_shape == SelectionShape::Ellipse)
                        {
                            touch_square_toggle_btn(app: app)
                        }
                        if app.canvas_controls.active_tool == CanvasTool::SelectionPen {
                            touch_sel_pen_erase_toggle_btn(app: app)
                        }
                        touch_invert_selection_btn(app: app)
                        touch_delete_selection_btn(app: app)
                    }
                    Row(gap: 4, align: center) {
                        touch_transform_btn(app: app)
                        touch_copy_btn(app: app)
                        touch_cut_btn(app: app)
                    }
                }
            } else {
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                        touch_deselect_btn(app: app)
                        if app.canvas_controls.active_tool == CanvasTool::Selection
                            || app.canvas_controls.active_tool == CanvasTool::Lasso
                            || app.canvas_controls.active_tool == CanvasTool::MagicWand
                        {
                            touch_additive_toggle_btn(app: app)
                        }
                        if app.canvas_controls.active_tool == CanvasTool::Selection
                            && (app.brush_options.selection_shape == SelectionShape::Rectangle
                                || app.brush_options.selection_shape == SelectionShape::Ellipse)
                        {
                            touch_square_toggle_btn(app: app)
                        }
                        if app.canvas_controls.active_tool == CanvasTool::SelectionPen {
                            touch_sel_pen_erase_toggle_btn(app: app)
                        }
                        touch_invert_selection_btn(app: app)
                        touch_delete_selection_btn(app: app)
                        touch_transform_btn(app: app)
                        touch_copy_btn(app: app)
                        touch_cut_btn(app: app)
                    }
                }
            }
        }
    }
}

#[component]
fn touch_selection_tool_modifiers_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                if app.canvas_controls.active_tool == CanvasTool::SelectionPen {
                    touch_sel_pen_erase_toggle_btn(app: app)
                } else {
                    touch_additive_toggle_btn(app: app)
                    if app.canvas_controls.active_tool == CanvasTool::Selection
                        && (app.brush_options.selection_shape == SelectionShape::Rectangle
                            || app.brush_options.selection_shape == SelectionShape::Ellipse)
                    {
                        touch_square_toggle_btn(app: app)
                    }
                }
            }
        }
    }
}

#[component]
fn touch_curve_pen_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                if app.canvas_controls.curve_point_count > 0 {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "结束曲线笔",
                            "zh-Hant" => "結束曲線筆",
                            "en" => "End Curve Pen",
                            "ja" => "曲線ペンを終了",
                            "ko" => "곡선 펜 종료"
                        },
                        keys: "escape",
                        detail: tr! {
                            "zh-Hans" => "断开当前曲线笔锚点以结束连线并重新起笔。",
                            "zh-Hant" => "斷開目前曲線筆錨點以結束連線並重新起筆。",
                            "en" => "Disconnect the active curve pen anchor to end the current chain.",
                            "ja" => "現在の曲線ペンアンカーを解除して新しい曲線を開始します。",
                            "ko" => "현재 곡선 펜 앵커를 해제하고 선 연결을 마칩니다."
                        },
                    ) {
                        Button(
                            id: touch_hud_end_curve,
                            label: tr! {
                                "zh-Hans" => "结束曲线笔",
                                "zh-Hant" => "結束曲線筆",
                                "en" => "End Curve",
                                "ja" => "曲線終了",
                                "ko" => "곡선 종료"
                            },
                            height: 28,
                            variant: touch_hud_active,
                        ) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "结束曲线笔",
                                    "zh-Hant" => "結束曲線筆",
                                    "en" => "End Curve",
                                    "ja" => "曲線終了",
                                    "ko" => "곡선 종료"
                                },
                                font_size: 12,
                                lines: 1,
                            )
                        } => app.curve_pen_clear()
                    }
                }
                if !app.active_scene3d.active {
                    touch_eyedropper_btn(app: app)
                }
            }
        }
    }
}

#[component]
fn touch_polygon_selection_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                Button(
                    id: touch_hud_poly_commit,
                    label: tr! {
                        "zh-Hans" => "闭合选区",
                        "zh-Hant" => "閉合選區",
                        "en" => "Close",
                        "ja" => "閉じる",
                        "ko" => "닫기"
                    },
                    height: 28,
                    enabled: app.touch_assist.polygon_selection_point_count >= 3,
                    variant: touch_hud_active,
                ) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "闭合选区",
                            "zh-Hant" => "閉合選區",
                            "en" => "Close",
                            "ja" => "閉じる",
                            "ko" => "닫기"
                        },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.polygon_selection_commit()
                Button(
                    id: touch_hud_poly_undo,
                    label: tr! {
                        "zh-Hans" => "退一点",
                        "zh-Hant" => "退一點",
                        "en" => "Undo Pt",
                        "ja" => "1点戻す",
                        "ko" => "점 취소"
                    },
                    height: 28,
                    variant: touch_hud_btn,
                ) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "退一点",
                            "zh-Hant" => "退一點",
                            "en" => "Undo Pt",
                            "ja" => "1点戻す",
                            "ko" => "점 취소"
                        },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.polygon_selection_undo_point()
                Button(
                    id: touch_hud_poly_cancel,
                    label: tr! {
                        "zh-Hans" => "取消",
                        "zh-Hant" => "取消",
                        "en" => "Cancel",
                        "ja" => "キャンセル",
                        "ko" => "취소"
                    },
                    height: 28,
                    variant: touch_hud_btn,
                ) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "取消",
                            "zh-Hant" => "取消",
                            "en" => "Cancel",
                            "ja" => "キャンセル",
                            "ko" => "취소"
                        },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.polygon_selection_cancel()
            }
        }
    }
}

#[component]
fn touch_vector_pen_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            if window.compact {
                Column(gap: 4, padding_x: 6, padding_y: 4, align: leading) {
                    Row(gap: 4, align: center) {
                        touch_vpen_modifiers(app: app)
                    }
                    if app.touch_assist.vector_pen_anchor_count > 0 {
                        Row(gap: 4, align: center) {
                            touch_vpen_actions(app: app)
                        }
                    }
                }
            } else {
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                        touch_vpen_modifiers(app: app)
                        if app.touch_assist.vector_pen_anchor_count > 0 {
                            touch_vpen_actions(app: app)
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn touch_vpen_modifiers(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 4, align: center) {
            if app.touch_assist.shift_active {
                Button(
                    id: touch_hud_vp_shift_on,
                    label: tr! { "zh-Hans" => "45°", "zh-Hant" => "45°", "en" => "45°", "ja" => "45°", "ko" => "45°" },
                    height: 28,
                    variant: touch_hud_active,
                ) {
                    Text(
                        content: tr! { "zh-Hans" => "45°", "zh-Hant" => "45°", "en" => "45°", "ja" => "45°", "ko" => "45°" },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.set_touch_modifier(TouchModifierKind::Shift, false)
            } else {
                Button(
                    id: touch_hud_vp_shift_off,
                    label: tr! { "zh-Hans" => "45°", "zh-Hant" => "45°", "en" => "45°", "ja" => "45°", "ko" => "45°" },
                    height: 28,
                    variant: touch_hud_btn,
                ) {
                    Text(
                        content: tr! { "zh-Hans" => "45°", "zh-Hant" => "45°", "en" => "45°", "ja" => "45°", "ko" => "45°" },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.set_touch_modifier(TouchModifierKind::Shift, true)
            }

            if app.touch_assist.alt_active {
                Button(
                    id: touch_hud_vp_alt_on,
                    label: tr! { "zh-Hans" => "断柄", "zh-Hant" => "斷柄", "en" => "Corner", "ja" => "切替", "ko" => "꺾기" },
                    height: 28,
                    variant: touch_hud_active,
                ) {
                    Text(
                        content: tr! { "zh-Hans" => "断柄", "zh-Hant" => "斷柄", "en" => "Corner", "ja" => "切替", "ko" => "꺾기" },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.set_touch_modifier(TouchModifierKind::Alt, false)
            } else {
                Button(
                    id: touch_hud_vp_alt_off,
                    label: tr! { "zh-Hans" => "断柄", "zh-Hant" => "斷柄", "en" => "Corner", "ja" => "切替", "ko" => "꺾기" },
                    height: 28,
                    variant: touch_hud_btn,
                ) {
                    Text(
                        content: tr! { "zh-Hans" => "断柄", "zh-Hant" => "斷柄", "en" => "Corner", "ja" => "切替", "ko" => "꺾기" },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.set_touch_modifier(TouchModifierKind::Alt, true)
            }

            if app.touch_assist.ctrl_active {
                Button(
                    id: touch_hud_vp_ctrl_on,
                    label: tr! { "zh-Hans" => "调点", "zh-Hant" => "調點", "en" => "Edit Pt", "ja" => "調整", "ko" => "점 편집" },
                    height: 28,
                    variant: touch_hud_active,
                ) {
                    Text(
                        content: tr! { "zh-Hans" => "调点", "zh-Hant" => "調點", "en" => "Edit Pt", "ja" => "調整", "ko" => "점 편집" },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.set_touch_modifier(TouchModifierKind::Ctrl, false)
            } else {
                Button(
                    id: touch_hud_vp_ctrl_off,
                    label: tr! { "zh-Hans" => "调点", "zh-Hant" => "調點", "en" => "Edit Pt", "ja" => "調整", "ko" => "점 편집" },
                    height: 28,
                    variant: touch_hud_btn,
                ) {
                    Text(
                        content: tr! { "zh-Hans" => "调点", "zh-Hant" => "調點", "en" => "Edit Pt", "ja" => "調整", "ko" => "점 편집" },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.set_touch_modifier(TouchModifierKind::Ctrl, true)
            }
        }
    }
}

#[component]
fn touch_vpen_actions(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 4, align: center) {
            Button(
                id: touch_hud_vp_commit,
                label: tr! { "zh-Hans" => "完成", "zh-Hant" => "完成", "en" => "Done", "ja" => "完了", "ko" => "완료" },
                height: 28,
                variant: touch_hud_active,
            ) {
                Text(
                    content: tr! { "zh-Hans" => "完成", "zh-Hant" => "完成", "en" => "Done", "ja" => "完了", "ko" => "완료" },
                    font_size: 12,
                    lines: 1,
                )
            } => app.vector_pen_commit()
            if app.touch_assist.vector_pen_anchor_count >= 3 {
                Button(
                    id: touch_hud_vp_sel,
                    label: tr! { "zh-Hans" => "转选区", "zh-Hant" => "轉選區", "en" => "Select", "ja" => "選択化", "ko" => "선택화" },
                    height: 28,
                    variant: touch_hud_btn,
                ) {
                    Text(
                        content: tr! { "zh-Hans" => "转选区", "zh-Hant" => "轉選區", "en" => "Select", "ja" => "選択化", "ko" => "선택화" },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.vector_pen_make_selection(false)
                if app.selection.has_selection {
                    Button(
                        id: touch_hud_vp_sel_add,
                        label: tr! { "zh-Hans" => "+选区", "zh-Hant" => "+選區", "en" => "+Select", "ja" => "+選択", "ko" => "+선택" },
                        height: 28,
                        variant: touch_hud_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "+选区", "zh-Hant" => "+選區", "en" => "+Select", "ja" => "+選択", "ko" => "+선택" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.vector_pen_make_selection(true)
                }
            }
            Button(
                id: touch_hud_vp_del,
                label: tr! { "zh-Hans" => "删点", "zh-Hant" => "刪點", "en" => "Del Pt", "ja" => "点削除", "ko" => "점 삭제" },
                height: 28,
                variant: touch_hud_btn,
            ) {
                Text(
                    content: tr! { "zh-Hans" => "删点", "zh-Hant" => "刪點", "en" => "Del Pt", "ja" => "点削除", "ko" => "점 삭제" },
                    font_size: 12,
                    lines: 1,
                )
            } => app.vector_pen_delete_anchor()
            Button(
                id: touch_hud_vp_clear,
                label: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "消去", "ko" => "지우기" },
                height: 28,
                variant: touch_hud_btn,
            ) {
                Text(
                    content: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "消去", "ko" => "지우기" },
                    font_size: 12,
                    lines: 1,
                )
            } => app.vector_pen_clear()
        }
    }
}

#[component]
fn touch_perspective_pen_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                if app.touch_assist.perspective_pen_has_anchor {
                    Button(
                        id: touch_hud_persp_clear,
                        label: tr! {
                            "zh-Hans" => "取消起点",
                            "zh-Hant" => "取消起點",
                            "en" => "Cancel Anchor",
                            "ja" => "始点解除",
                            "ko" => "시작점 취소"
                        },
                        height: 28,
                        variant: touch_hud_btn,
                    ) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "取消起点",
                                "zh-Hant" => "取消起點",
                                "en" => "Cancel Anchor",
                                "ja" => "始点解除",
                                "ko" => "시작점 취소"
                            },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.perspective_pen_clear_anchor()
                }
                if !app.active_scene3d.active {
                    touch_eyedropper_btn(app: app)
                }
            }
        }
    }
}

#[component]
fn touch_bucket_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                // On phones the tool parameters live in a separate bottom sheet.
                if window.compact && app.canvas_controls.active_tool == CanvasTool::EncloseFill {
                    Picker(
                        id: touch_hud_enclose_mode,
                        label: tr! { "zh-Hans" => "涂抹模式", "zh-Hant" => "塗抹模式", "en" => "Fill Mode", "ja" => "塗り方", "ko" => "채우기 모드" },
                        selected: app.tools.enclose_mode,
                        style: menu,
                        label_hidden: true,
                    ) => app.set_enclose_mode(app.tools.enclose_mode)
                }
                touch_eyedropper_btn(app: app)
            }
        }
    }
}

#[component]
fn touch_eyedropper_btn(app: misarin::Client) -> impl View {
    ui! {
        Tooltip(
            content: tr! {
                "zh-Hans" => "取色 (Alt)",
                "zh-Hant" => "取色 (Alt)",
                "en" => "Eyedropper (Alt)",
                "ja" => "スポイト (Alt)",
                "ko" => "스포이드 (Alt)"
            },
            detail: tr! {
                "zh-Hans" => "悬停光标时直接吸取光标处颜色；否则点击画布吸取一次后自动恢复当前工具。",
                "zh-Hant" => "懸停游標時直接吸取游標處顏色；否則點擊畫布吸取一次後自動恢復目前工具。",
                "en" => "Sample immediately under a hovering cursor, or tap the canvas once to pick a color.",
                "ja" => "ホバー中はカーソル位置の色を直接取得し、非ホバー時はキャンバスを1回タップして色を取得します。",
                "ko" => "호버 중에는 커서 위치의 색상을 바로 추출하고, 그렇지 않으면 캔버스를 한 번 탭해 추출합니다."
            },
        ) {
            if app.touch_assist.alt_active {
                Button(
                    id: touch_hud_eyedropper_on,
                    label: tr! { "zh-Hans" => "取色", "zh-Hant" => "取色", "en" => "Pick", "ja" => "スポイト", "ko" => "스포이드" },
                    height: 28,
                    variant: touch_hud_active,
                ) {
                    Text(
                        content: tr! { "zh-Hans" => "取色", "zh-Hant" => "取色", "en" => "Pick", "ja" => "スポイト", "ko" => "스포이드" },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.touch_eyedropper_trigger()
            } else {
                Button(
                    id: touch_hud_eyedropper_off,
                    label: tr! { "zh-Hans" => "取色", "zh-Hant" => "取色", "en" => "Pick", "ja" => "スポイト", "ko" => "스포이드" },
                    height: 28,
                    variant: touch_hud_btn,
                ) {
                    Text(
                        content: tr! { "zh-Hans" => "取色", "zh-Hant" => "取色", "en" => "Pick", "ja" => "スポイト", "ko" => "스포이드" },
                        font_size: 12,
                        lines: 1,
                    )
                } => app.touch_eyedropper_trigger()
            }
        }
    }
}

#[component]
fn touch_shape_constraint_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                if app.touch_assist.shift_active {
                    Button(
                        id: touch_hud_shape_shift_on,
                        label: tr! { "zh-Hans" => "等比 / 45°", "zh-Hant" => "等比 / 45°", "en" => "1:1 / 45°", "ja" => "正形 / 45°", "ko" => "정비율 / 45°" },
                        height: 28,
                        variant: touch_hud_active,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "等比 / 45°", "zh-Hant" => "等比 / 45°", "en" => "1:1 / 45°", "ja" => "正形 / 45°", "ko" => "정비율 / 45°" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_touch_modifier(TouchModifierKind::Shift, false)
                } else {
                    Button(
                        id: touch_hud_shape_shift_off,
                        label: tr! { "zh-Hans" => "等比 / 45°", "zh-Hant" => "等比 / 45°", "en" => "1:1 / 45°", "ja" => "正形 / 45°", "ko" => "정비율 / 45°" },
                        height: 28,
                        variant: touch_hud_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "等比 / 45°", "zh-Hant" => "等比 / 45°", "en" => "1:1 / 45°", "ja" => "正形 / 45°", "ko" => "정비율 / 45°" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_touch_modifier(TouchModifierKind::Shift, true)
                }
                if app.tools.shape_origin == ShapeOrigin::Center {
                    Button(
                        id: touch_hud_shape_center_on,
                        label: tr! { "zh-Hans" => "中心起点", "zh-Hant" => "中心起點", "en" => "From Center", "ja" => "中心基準", "ko" => "중심 기준" },
                        height: 28,
                        variant: touch_hud_active,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "中心起点", "zh-Hant" => "中心起點", "en" => "From Center", "ja" => "中心基準", "ko" => "중심 기준" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_shape_origin(ShapeOrigin::TopLeft)
                } else {
                    Button(
                        id: touch_hud_shape_center_off,
                        label: tr! { "zh-Hans" => "中心起点", "zh-Hant" => "中心起點", "en" => "From Center", "ja" => "中心基準", "ko" => "중심 기준" },
                        height: 28,
                        variant: touch_hud_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "中心起点", "zh-Hant" => "中心起點", "en" => "From Center", "ja" => "中心基準", "ko" => "중심 기준" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_shape_origin(ShapeOrigin::Center)
                }
            }
        }
    }
}

#[component]
fn touch_brush_line_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "直线连笔 (Shift)",
                        "zh-Hant" => "直線連筆 (Shift)",
                        "en" => "Straight Line (Shift)",
                        "ja" => "直線接続 (Shift)",
                        "ko" => "직선 연결 (Shift)"
                    },
                    detail: tr! {
                        "zh-Hans" => "开启后点击画布将从上一笔终点自动连接直线。",
                        "zh-Hant" => "開啟後點擊畫布將從上一筆終點自動連接直線。",
                        "en" => "Tap on the canvas to connect a straight stroke from the last endpoint.",
                        "ja" => "オンにしてタップすると前の終点から直線で結びます。",
                        "ko" => "켠 상태에서 탭하면 이전 끝점에서 직선으로 연결합니다."
                    },
                ) {
                    if app.touch_assist.shift_active {
                        Button(
                            id: touch_hud_brush_line_on,
                            label: tr! { "zh-Hans" => "直线", "zh-Hant" => "直線", "en" => "Line", "ja" => "直線", "ko" => "직선" },
                            height: 28,
                            variant: touch_hud_active,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "直线", "zh-Hant" => "直線", "en" => "Line", "ja" => "直線", "ko" => "직선" },
                                font_size: 12,
                                lines: 1,
                            )
                        } => app.set_touch_modifier(TouchModifierKind::Shift, false)
                    } else {
                        Button(
                            id: touch_hud_brush_line_off,
                            label: tr! { "zh-Hans" => "直线", "zh-Hant" => "直線", "en" => "Line", "ja" => "直線", "ko" => "직선" },
                            height: 28,
                            variant: touch_hud_btn,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "直线", "zh-Hant" => "直線", "en" => "Line", "ja" => "直線", "ko" => "직선" },
                                font_size: 12,
                                lines: 1,
                            )
                        } => app.set_touch_modifier(TouchModifierKind::Shift, true)
                    }
                }
                if app.canvas_controls.active_tool == CanvasTool::Pen {
                    touch_eyedropper_btn(app: app)
                }
            }
        }
    }
}

#[component]
fn touch_transform_constraint_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                if app.touch_assist.shift_active {
                    Button(
                        id: touch_hud_ft_shift_on,
                        label: tr! { "zh-Hans" => "等比 / 15°", "zh-Hant" => "等比 / 15°", "en" => "Lock / 15°", "ja" => "等比 / 15°", "ko" => "비율 / 15°" },
                        height: 28,
                        variant: touch_hud_active,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "等比 / 15°", "zh-Hant" => "等比 / 15°", "en" => "Lock / 15°", "ja" => "等比 / 15°", "ko" => "비율 / 15°" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_touch_modifier(TouchModifierKind::Shift, false)
                } else {
                    Button(
                        id: touch_hud_ft_shift_off,
                        label: tr! { "zh-Hans" => "等比 / 15°", "zh-Hant" => "等比 / 15°", "en" => "Lock / 15°", "ja" => "等比 / 15°", "ko" => "비율 / 15°" },
                        height: 28,
                        variant: touch_hud_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "等比 / 15°", "zh-Hant" => "等比 / 15°", "en" => "Lock / 15°", "ja" => "等比 / 15°", "ko" => "비율 / 15°" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_touch_modifier(TouchModifierKind::Shift, true)
                }
            }
        }
    }
}

#[component]
fn touch_text_constraint_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                if app.touch_assist.shift_active {
                    Button(
                        id: touch_hud_txt_shift_on,
                        label: tr! { "zh-Hans" => "15° 吸附", "zh-Hant" => "15° 吸附", "en" => "Snap 15°", "ja" => "15°吸着", "ko" => "15° 스냅" },
                        height: 28,
                        variant: touch_hud_active,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "15° 吸附", "zh-Hant" => "15° 吸附", "en" => "Snap 15°", "ja" => "15°吸着", "ko" => "15° 스냅" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_touch_modifier(TouchModifierKind::Shift, false)
                } else {
                    Button(
                        id: touch_hud_txt_shift_off,
                        label: tr! { "zh-Hans" => "15° 吸附", "zh-Hant" => "15° 吸附", "en" => "Snap 15°", "ja" => "15°吸着", "ko" => "15° 스냅" },
                        height: 28,
                        variant: touch_hud_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "15° 吸附", "zh-Hant" => "15° 吸附", "en" => "Snap 15°", "ja" => "15°吸着", "ko" => "15° 스냅" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_touch_modifier(TouchModifierKind::Shift, true)
                }
            }
        }
    }
}

#[component]
fn touch_scene3d_camera_strip(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 4, padding_x: 6, padding_y: 4, align: center) {
                if app.touch_assist.shift_active {
                    Button(
                        id: touch_hud_3d_pan_on,
                        label: tr! { "zh-Hans" => "平移", "zh-Hant" => "平移", "en" => "Pan", "ja" => "移動", "ko" => "이동" },
                        height: 28,
                        variant: touch_hud_active,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "平移", "zh-Hant" => "平移", "en" => "Pan", "ja" => "移動", "ko" => "이동" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_touch_modifier(TouchModifierKind::Shift, false)
                } else {
                    Button(
                        id: touch_hud_3d_pan_off,
                        label: tr! { "zh-Hans" => "平移", "zh-Hant" => "平移", "en" => "Pan", "ja" => "移動", "ko" => "이동" },
                        height: 28,
                        variant: touch_hud_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "平移", "zh-Hant" => "平移", "en" => "Pan", "ja" => "移動", "ko" => "이동" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_touch_modifier(TouchModifierKind::Shift, true)
                }

                if app.touch_assist.alt_active {
                    Button(
                        id: touch_hud_3d_zoom_on,
                        label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "ズーム", "ko" => "확대" },
                        height: 28,
                        variant: touch_hud_active,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "ズーム", "ko" => "확대" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_touch_modifier(TouchModifierKind::Alt, false)
                } else {
                    Button(
                        id: touch_hud_3d_zoom_off,
                        label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "ズーム", "ko" => "확대" },
                        height: 28,
                        variant: touch_hud_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "ズーム", "ko" => "확대" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_touch_modifier(TouchModifierKind::Alt, true)
                }
            }
        }
    }
}

// =============================================================================
// Reusable atomic buttons for the selection & clipboard strips
// =============================================================================

#[component]
fn touch_deselect_btn(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: touch_hud_deselect,
            label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "선택 해제" },
            height: 28,
            variant: touch_hud_btn,
        ) {
            Text(
                content: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "선택 해제" },
                font_size: 12,
                lines: 1,
            )
        } => app.deselect()
    }
}

#[component]
fn touch_additive_toggle_btn(app: misarin::Client) -> impl View {
    ui! {
        if app.brush_options.selection_additive {
            Button(
                id: touch_hud_sel_add_on,
                label: tr! { "zh-Hans" => "多选", "zh-Hant" => "多選", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                height: 28,
                variant: touch_hud_active,
            ) {
                Text(
                    content: tr! { "zh-Hans" => "多选", "zh-Hant" => "多選", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                    font_size: 12,
                    lines: 1,
                )
            } => app.set_selection_additive(false)
        } else {
            Button(
                id: touch_hud_sel_add_off,
                label: tr! { "zh-Hans" => "多选", "zh-Hant" => "多選", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                height: 28,
                variant: touch_hud_btn,
            ) {
                Text(
                    content: tr! { "zh-Hans" => "多选", "zh-Hant" => "多選", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                    font_size: 12,
                    lines: 1,
                )
            } => app.set_selection_additive(true)
        }
    }
}

#[component]
fn touch_square_toggle_btn(app: misarin::Client) -> impl View {
    ui! {
        if app.touch_assist.shift_active {
            Button(
                id: touch_hud_sel_sq_on,
                label: tr! { "zh-Hans" => "等比", "zh-Hant" => "等比", "en" => "1:1", "ja" => "正形", "ko" => "1:1" },
                height: 28,
                variant: touch_hud_active,
            ) {
                Text(
                    content: tr! { "zh-Hans" => "等比", "zh-Hant" => "等比", "en" => "1:1", "ja" => "正形", "ko" => "1:1" },
                    font_size: 12,
                    lines: 1,
                )
            } => app.set_touch_modifier(TouchModifierKind::Shift, false)
        } else {
            Button(
                id: touch_hud_sel_sq_off,
                label: tr! { "zh-Hans" => "等比", "zh-Hant" => "等比", "en" => "1:1", "ja" => "正形", "ko" => "1:1" },
                height: 28,
                variant: touch_hud_btn,
            ) {
                Text(
                    content: tr! { "zh-Hans" => "等比", "zh-Hant" => "等比", "en" => "1:1", "ja" => "正形", "ko" => "1:1" },
                    font_size: 12,
                    lines: 1,
                )
            } => app.set_touch_modifier(TouchModifierKind::Shift, true)
        }
    }
}

#[component]
fn touch_sel_pen_erase_toggle_btn(app: misarin::Client) -> impl View {
    ui! {
        if app.brush_options.selection_pen_mode == SelectionPenMode::Erase {
            Button(
                id: touch_hud_sel_pen_erase_on,
                label: tr! { "zh-Hans" => "减选", "zh-Hant" => "減選", "en" => "Erase", "ja" => "削除", "ko" => "빼기" },
                height: 28,
                variant: touch_hud_active,
            ) {
                Text(
                    content: tr! { "zh-Hans" => "减选", "zh-Hant" => "減選", "en" => "Erase", "ja" => "削除", "ko" => "빼기" },
                    font_size: 12,
                    lines: 1,
                )
            } => app.set_selection_pen_mode(SelectionPenMode::Add)
        } else {
            Button(
                id: touch_hud_sel_pen_erase_off,
                label: tr! { "zh-Hans" => "减选", "zh-Hant" => "減選", "en" => "Erase", "ja" => "削除", "ko" => "빼기" },
                height: 28,
                variant: touch_hud_btn,
            ) {
                Text(
                    content: tr! { "zh-Hans" => "减选", "zh-Hant" => "減選", "en" => "Erase", "ja" => "削除", "ko" => "빼기" },
                    font_size: 12,
                    lines: 1,
                )
            } => app.set_selection_pen_mode(SelectionPenMode::Erase)
        }
    }
}

#[component]
fn touch_invert_selection_btn(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: touch_hud_invert_sel,
            label: tr! { "zh-Hans" => "反选", "zh-Hant" => "反選", "en" => "Invert", "ja" => "反転", "ko" => "반전" },
            height: 28,
            variant: touch_hud_btn,
        ) {
            Text(
                content: tr! { "zh-Hans" => "反选", "zh-Hant" => "反選", "en" => "Invert", "ja" => "反転", "ko" => "반전" },
                font_size: 12,
                lines: 1,
            )
        } => app.invert_selection()
    }
}

#[component]
fn touch_delete_selection_btn(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: touch_hud_del_sel,
            label: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "消去", "ko" => "지우기" },
            height: 28,
            variant: touch_hud_btn,
        ) {
            Text(
                content: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "消去", "ko" => "지우기" },
                font_size: 12,
                lines: 1,
            )
        } => app.delete_selection_pixels()
    }
}

#[component]
fn touch_transform_btn(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: touch_hud_transform,
            label: tr! { "zh-Hans" => "变换", "zh-Hant" => "變形", "en" => "Transform", "ja" => "変形", "ko" => "변형" },
            height: 28,
            variant: touch_hud_btn,
        ) {
            Text(
                content: tr! { "zh-Hans" => "变换", "zh-Hant" => "變形", "en" => "Transform", "ja" => "変形", "ko" => "변형" },
                font_size: 12,
                lines: 1,
            )
        } => app.begin_free_transform()
    }
}

#[component]
fn touch_copy_btn(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: touch_hud_copy,
            label: tr! { "zh-Hans" => "复制", "zh-Hant" => "複製", "en" => "Copy", "ja" => "コピー", "ko" => "복사" },
            height: 28,
            variant: touch_hud_btn,
        ) {
            Text(
                content: tr! { "zh-Hans" => "复制", "zh-Hant" => "複製", "en" => "Copy", "ja" => "コピー", "ko" => "복사" },
                font_size: 12,
                lines: 1,
            )
        } => app.copy_selection()
    }
}

#[component]
fn touch_cut_btn(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: touch_hud_cut,
            label: tr! { "zh-Hans" => "剪切", "zh-Hant" => "剪下", "en" => "Cut", "ja" => "切取", "ko" => "자르기" },
            height: 28,
            variant: touch_hud_btn,
        ) {
            Text(
                content: tr! { "zh-Hans" => "剪切", "zh-Hant" => "剪下", "en" => "Cut", "ja" => "切取", "ko" => "자르기" },
                font_size: 12,
                lines: 1,
            )
        } => app.cut_selection()
    }
}

#[component]
fn touch_paste_btn(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: touch_hud_paste,
            label: tr! { "zh-Hans" => "粘贴", "zh-Hant" => "貼上", "en" => "Paste", "ja" => "貼付", "ko" => "붙여넣기" },
            height: 28,
            variant: touch_hud_btn,
        ) {
            Label(
                title: tr! { "zh-Hans" => "粘贴", "zh-Hant" => "貼上", "en" => "Paste", "ja" => "貼付", "ko" => "붙여넣기" },
                icon: "assets/icons/paste.svg",
                font_size: 12,
            )
        } => app.paste_as_new_layer()
    }
}
