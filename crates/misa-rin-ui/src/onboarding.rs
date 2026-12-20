//! First-run onboarding modal (Direction 1: Darkroom Step-by-Step Studio · Erika Modal Evolution):
//! - Fixed 960×620 sharp-geometry monochrome darkroom modal, zero top-right close X button
//! - Fixed 60px 3-segment Erika footer: Skip (hidden on Step 4) | 5 clickable sharp step bars | Prev + Primary CTA
//! - 5 live steps bound directly to real `misarin::Client` state & commands:
//!   - Step 0 (Welcome): 432px architectural darkroom coordinate stage with `brand_mark_onboarding.svg` + 527px summary jump list
//!   - Step 1 (Workspace & Shortcuts): 3 real refactored workspace layouts + 4 shortcut presets + live `app.keymap.*` diff matrix + living miniature workspace preview
//!   - Step 2 (Optional Features): 3-segment preset bar + 5 native switches + live miniature workspace reacting to every toggle + 5-bar status meter
//!   - Step 3 (Default Brush & Feel): Streamline & Virtual Pressure default switches (with module-off guard & quick-enable), precision tick-track scrubbers for Stabilizer (0–100%) and Brush Size (1–60 px) with 1:1 pixel crosshair reticle, and live darkroom dot-matrix brush stroke preview cabin
//!   - Step 4 (Ready): Click-to-edit 7-row final specification table + final living miniature workspace.

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, ShortcutPreset, WorkspaceLayout};

// =============================================================================
// Top-Level Onboarding Modal (960×620, No Close X, Erika 3-Segment Footer)
// =============================================================================

/// First-run configuration wizard modal.
#[component]
pub fn onboarding_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 960, height: 620, cover: compact) {
            Stack(variant: pref_modal_shell, width: 960, height: 620) {
                // Reset to Step 0 whenever the onboarding modal mounts/reopens.
                Watch(value: app.active_dialog) => draft.onboarding_step.set(0)

                // Keep scrub track drafts synchronized with live engine state while idle.
                if !draft.onboarding_stab_active {
                    Watch(value: app.brush_options.stabilizer_strength) => draft.scrub_stabilizer.set(app.brush_options.stabilizer_strength)
                }
                if !draft.onboarding_size_active {
                    Watch(value: app.tools.pen_size) => draft.onboarding_size_draft.set(app.tools.pen_size)
                }

                Column(gap: 0, width: 960, height: 620) {
                    // Main 559px stage (559 + 1px Divider + 60px Footer = 620px)
                    Stack(variant: pref_content_bg, width: 960, height: 559) {
                        if draft.onboarding_step == 0 {
                            onboarding_step_welcome(app: app)
                        } else if draft.onboarding_step == 1 {
                            onboarding_step_workspace_shortcuts(app: app)
                        } else if draft.onboarding_step == 2 {
                            onboarding_step_optional_features(app: app)
                        } else if draft.onboarding_step == 3 {
                            onboarding_step_brush_feel(app: app)
                        } else {
                            onboarding_step_ready(app: app)
                        }
                    }

                    Divider

                    // Fixed 60px Erika 3-segment navigation footer
                    onboarding_footer(app: app)
                }
            }
        }
    }
}

// =============================================================================
// Shared Live Display Helpers (Zero Fake Data, All 5 Locales)
// =============================================================================

#[component]
fn onboarding_layout_name(app: misarin::Client, secondary_emphasis: bool) -> impl View {
    ui! {
        match app.panels.layout {
            WorkspaceLayout::Floating => {
                if secondary_emphasis {
                    Text(
                        content: tr! {
                            "zh-Hans" => "MisaRin2 工作区",
                            "zh-Hant" => "MisaRin2 工作區",
                            "en" => "MisaRin2 Workspace",
                            "ja" => "MisaRin2 ワークスペース",
                            "ko" => "MisaRin2 작업 영역"
                        },
                        style: callout,
                        emphasis: secondary,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "MisaRin2 工作区",
                            "zh-Hant" => "MisaRin2 工作區",
                            "en" => "MisaRin2 Workspace",
                            "ja" => "MisaRin2 ワークスペース",
                            "ko" => "MisaRin2 작업 영역"
                        },
                        style: callout,
                        bold: true,
                        lines: 1,
                    )
                }
            }
            WorkspaceLayout::Sai2 => {
                if secondary_emphasis {
                    Text(
                        content: tr! {
                            "zh-Hans" => "SAI2 工作区",
                            "zh-Hant" => "SAI2 工作區",
                            "en" => "SAI2 Workspace",
                            "ja" => "SAI2 ワークスペース",
                            "ko" => "SAI2 작업 영역"
                        },
                        style: callout,
                        emphasis: secondary,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "SAI2 工作区",
                            "zh-Hant" => "SAI2 工作區",
                            "en" => "SAI2 Workspace",
                            "ja" => "SAI2 ワークスペース",
                            "ko" => "SAI2 작업 영역"
                        },
                        style: callout,
                        bold: true,
                        lines: 1,
                    )
                }
            }
            WorkspaceLayout::Csp => {
                if secondary_emphasis {
                    Text(
                        content: tr! {
                            "zh-Hans" => "CSP 工作区",
                            "zh-Hant" => "CSP 工作區",
                            "en" => "CSP Workspace",
                            "ja" => "CSP ワークスペース",
                            "ko" => "CSP 작업 영역"
                        },
                        style: callout,
                        emphasis: secondary,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "CSP 工作区",
                            "zh-Hant" => "CSP 工作區",
                            "en" => "CSP Workspace",
                            "ja" => "CSP ワークスペース",
                            "ko" => "CSP 작업 영역"
                        },
                        style: callout,
                        bold: true,
                        lines: 1,
                    )
                }
            }
        }
    }
}

#[component]
fn onboarding_shortcut_name(app: misarin::Client, secondary_emphasis: bool) -> impl View {
    ui! {
        match app.shortcut_preset {
            ShortcutPreset::Photoshop => {
                if secondary_emphasis {
                    Text(
                        content: tr! {
                            "zh-Hans" => "Photoshop",
                            "zh-Hant" => "Photoshop",
                            "en" => "Photoshop",
                            "ja" => "Photoshop",
                            "ko" => "Photoshop"
                        },
                        style: callout,
                        emphasis: secondary,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "Photoshop",
                            "zh-Hant" => "Photoshop",
                            "en" => "Photoshop",
                            "ja" => "Photoshop",
                            "ko" => "Photoshop"
                        },
                        style: callout,
                        bold: true,
                        lines: 1,
                    )
                }
            }
            ShortcutPreset::ClipStudioPaint => {
                if secondary_emphasis {
                    Text(
                        content: tr! {
                            "zh-Hans" => "Clip Studio Paint",
                            "zh-Hant" => "Clip Studio Paint",
                            "en" => "Clip Studio Paint",
                            "ja" => "Clip Studio Paint",
                            "ko" => "Clip Studio Paint"
                        },
                        style: callout,
                        emphasis: secondary,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "Clip Studio Paint",
                            "zh-Hant" => "Clip Studio Paint",
                            "en" => "Clip Studio Paint",
                            "ja" => "Clip Studio Paint",
                            "ko" => "Clip Studio Paint"
                        },
                        style: callout,
                        bold: true,
                        lines: 1,
                    )
                }
            }
            ShortcutPreset::Sai2 => {
                if secondary_emphasis {
                    Text(
                        content: tr! {
                            "zh-Hans" => "PaintTool SAI 2",
                            "zh-Hant" => "PaintTool SAI 2",
                            "en" => "PaintTool SAI 2",
                            "ja" => "PaintTool SAI 2",
                            "ko" => "PaintTool SAI 2"
                        },
                        style: callout,
                        emphasis: secondary,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "PaintTool SAI 2",
                            "zh-Hant" => "PaintTool SAI 2",
                            "en" => "PaintTool SAI 2",
                            "ja" => "PaintTool SAI 2",
                            "ko" => "PaintTool SAI 2"
                        },
                        style: callout,
                        bold: true,
                        lines: 1,
                    )
                }
            }
            ShortcutPreset::Krita => {
                if secondary_emphasis {
                    Text(
                        content: tr! {
                            "zh-Hans" => "Krita",
                            "zh-Hant" => "Krita",
                            "en" => "Krita",
                            "ja" => "Krita",
                            "ko" => "Krita"
                        },
                        style: callout,
                        emphasis: secondary,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "Krita",
                            "zh-Hant" => "Krita",
                            "en" => "Krita",
                            "ja" => "Krita",
                            "ko" => "Krita"
                        },
                        style: callout,
                        bold: true,
                        lines: 1,
                    )
                }
            }
        }
    }
}

/// Exact `X / 5` enabled optional features counter covering all 32 boolean states.
#[component]
fn onboarding_feature_count_text(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if app.features.streamline
            && app.features.virtual_pressure
            && app.features.palette_area
            && app.features.favorite_brushes_area
            && app.features.plugins
        {
            if compact {
                Text(
                    content: tr! {
                        "zh-Hans" => "5 / 5 启用",
                        "zh-Hant" => "5 / 5 啟用",
                        "en" => "5 / 5 enabled",
                        "ja" => "5 / 5 有効",
                        "ko" => "5 / 5 사용"
                    },
                    style: callout,
                    emphasis: secondary,
                    lines: 1,
                )
            } else {
                Text(
                    content: tr! {
                        "zh-Hans" => "已启用 5 / 5 模块",
                        "zh-Hant" => "已啟用 5 / 5 模組",
                        "en" => "5 / 5 modules enabled",
                        "ja" => "5 / 5 モジュール有効",
                        "ko" => "5 / 5 모듈 사용 중"
                    },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
            }
        } else if !app.features.streamline
            && !app.features.virtual_pressure
            && !app.features.palette_area
            && !app.features.favorite_brushes_area
            && !app.features.plugins
        {
            if compact {
                Text(
                    content: tr! {
                        "zh-Hans" => "0 / 5 启用",
                        "zh-Hant" => "0 / 5 啟用",
                        "en" => "0 / 5 enabled",
                        "ja" => "0 / 5 有効",
                        "ko" => "0 / 5 사용"
                    },
                    style: callout,
                    emphasis: secondary,
                    lines: 1,
                )
            } else {
                Text(
                    content: tr! {
                        "zh-Hans" => "已启用 0 / 5 模块",
                        "zh-Hant" => "已啟用 0 / 5 模組",
                        "en" => "0 / 5 modules enabled",
                        "ja" => "0 / 5 モジュール有効",
                        "ko" => "0 / 5 모듈 사용 중"
                    },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
            }
        } else if (!app.features.streamline
            && app.features.virtual_pressure
            && app.features.palette_area
            && app.features.favorite_brushes_area
            && app.features.plugins)
            || (app.features.streamline
                && !app.features.virtual_pressure
                && app.features.palette_area
                && app.features.favorite_brushes_area
                && app.features.plugins)
            || (app.features.streamline
                && app.features.virtual_pressure
                && !app.features.palette_area
                && app.features.favorite_brushes_area
                && app.features.plugins)
            || (app.features.streamline
                && app.features.virtual_pressure
                && app.features.palette_area
                && !app.features.favorite_brushes_area
                && app.features.plugins)
            || (app.features.streamline
                && app.features.virtual_pressure
                && app.features.palette_area
                && app.features.favorite_brushes_area
                && !app.features.plugins)
        {
            if compact {
                Text(
                    content: tr! {
                        "zh-Hans" => "4 / 5 启用",
                        "zh-Hant" => "4 / 5 啟用",
                        "en" => "4 / 5 enabled",
                        "ja" => "4 / 5 有効",
                        "ko" => "4 / 5 사용"
                    },
                    style: callout,
                    emphasis: secondary,
                    lines: 1,
                )
            } else {
                Text(
                    content: tr! {
                        "zh-Hans" => "已启用 4 / 5 模块",
                        "zh-Hant" => "已啟用 4 / 5 模組",
                        "en" => "4 / 5 modules enabled",
                        "ja" => "4 / 5 モジュール有効",
                        "ko" => "4 / 5 모듈 사용 중"
                    },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
            }
        } else if (app.features.streamline
            && !app.features.virtual_pressure
            && !app.features.palette_area
            && !app.features.favorite_brushes_area
            && !app.features.plugins)
            || (!app.features.streamline
                && app.features.virtual_pressure
                && !app.features.palette_area
                && !app.features.favorite_brushes_area
                && !app.features.plugins)
            || (!app.features.streamline
                && !app.features.virtual_pressure
                && app.features.palette_area
                && !app.features.favorite_brushes_area
                && !app.features.plugins)
            || (!app.features.streamline
                && !app.features.virtual_pressure
                && !app.features.palette_area
                && app.features.favorite_brushes_area
                && !app.features.plugins)
            || (!app.features.streamline
                && !app.features.virtual_pressure
                && !app.features.palette_area
                && !app.features.favorite_brushes_area
                && app.features.plugins)
        {
            if compact {
                Text(
                    content: tr! {
                        "zh-Hans" => "1 / 5 启用",
                        "zh-Hant" => "1 / 5 啟用",
                        "en" => "1 / 5 enabled",
                        "ja" => "1 / 5 有効",
                        "ko" => "1 / 5 사용"
                    },
                    style: callout,
                    emphasis: secondary,
                    lines: 1,
                )
            } else {
                Text(
                    content: tr! {
                        "zh-Hans" => "已启用 1 / 5 模块",
                        "zh-Hant" => "已啟用 1 / 5 模組",
                        "en" => "1 / 5 modules enabled",
                        "ja" => "1 / 5 モジュール有効",
                        "ko" => "1 / 5 모듈 사용 중"
                    },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
            }
        } else if (app.features.streamline
            && app.features.virtual_pressure
            && app.features.palette_area)
            || (app.features.streamline
                && app.features.virtual_pressure
                && app.features.favorite_brushes_area)
            || (app.features.streamline && app.features.virtual_pressure && app.features.plugins)
            || (app.features.streamline
                && app.features.palette_area
                && app.features.favorite_brushes_area)
            || (app.features.streamline && app.features.palette_area && app.features.plugins)
            || (app.features.streamline
                && app.features.favorite_brushes_area
                && app.features.plugins)
            || (app.features.virtual_pressure
                && app.features.palette_area
                && app.features.favorite_brushes_area)
            || (app.features.virtual_pressure && app.features.palette_area && app.features.plugins)
            || (app.features.virtual_pressure
                && app.features.favorite_brushes_area
                && app.features.plugins)
            || (app.features.palette_area
                && app.features.favorite_brushes_area
                && app.features.plugins)
        {
            if compact {
                Text(
                    content: tr! {
                        "zh-Hans" => "3 / 5 启用",
                        "zh-Hant" => "3 / 5 啟用",
                        "en" => "3 / 5 enabled",
                        "ja" => "3 / 5 有効",
                        "ko" => "3 / 5 사용"
                    },
                    style: callout,
                    emphasis: secondary,
                    lines: 1,
                )
            } else {
                Text(
                    content: tr! {
                        "zh-Hans" => "已启用 3 / 5 模块",
                        "zh-Hant" => "已啟用 3 / 5 模組",
                        "en" => "3 / 5 modules enabled",
                        "ja" => "3 / 5 モジュール有効",
                        "ko" => "3 / 5 모듈 사용 중"
                    },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
            }
        } else {
            if compact {
                Text(
                    content: tr! {
                        "zh-Hans" => "2 / 5 启用",
                        "zh-Hant" => "2 / 5 啟用",
                        "en" => "2 / 5 enabled",
                        "ja" => "2 / 5 有効",
                        "ko" => "2 / 5 사용"
                    },
                    style: callout,
                    emphasis: secondary,
                    lines: 1,
                )
            } else {
                Text(
                    content: tr! {
                        "zh-Hans" => "已启用 2 / 5 模块",
                        "zh-Hant" => "已啟用 2 / 5 模組",
                        "en" => "2 / 5 modules enabled",
                        "ja" => "2 / 5 モジュール有効",
                        "ko" => "2 / 5 모듈 사용 중"
                    },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
            }
        }
    }
}

/// Compact `X / 5 模块` badge covering all 32 optional-feature combinations (for Step 4 summary strip).
#[component]
fn onboarding_feature_modules_short(app: misarin::Client) -> impl View {
    ui! {
        if app.features.streamline
            && app.features.virtual_pressure
            && app.features.palette_area
            && app.features.favorite_brushes_area
            && app.features.plugins
        {
            Text(
                content: tr! {
                    "zh-Hans" => "5 / 5 模块",
                    "zh-Hant" => "5 / 5 模組",
                    "en" => "5 / 5 modules",
                    "ja" => "5 / 5 モジュール",
                    "ko" => "5 / 5 모듈"
                },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
        } else if !app.features.streamline
            && !app.features.virtual_pressure
            && !app.features.palette_area
            && !app.features.favorite_brushes_area
            && !app.features.plugins
        {
            Text(
                content: tr! {
                    "zh-Hans" => "0 / 5 模块",
                    "zh-Hant" => "0 / 5 模組",
                    "en" => "0 / 5 modules",
                    "ja" => "0 / 5 モジュール",
                    "ko" => "0 / 5 모듈"
                },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
        } else if (!app.features.streamline
            && app.features.virtual_pressure
            && app.features.palette_area
            && app.features.favorite_brushes_area
            && app.features.plugins)
            || (app.features.streamline
                && !app.features.virtual_pressure
                && app.features.palette_area
                && app.features.favorite_brushes_area
                && app.features.plugins)
            || (app.features.streamline
                && app.features.virtual_pressure
                && !app.features.palette_area
                && app.features.favorite_brushes_area
                && app.features.plugins)
            || (app.features.streamline
                && app.features.virtual_pressure
                && app.features.palette_area
                && !app.features.favorite_brushes_area
                && app.features.plugins)
            || (app.features.streamline
                && app.features.virtual_pressure
                && app.features.palette_area
                && app.features.favorite_brushes_area
                && !app.features.plugins)
        {
            Text(
                content: tr! {
                    "zh-Hans" => "4 / 5 模块",
                    "zh-Hant" => "4 / 5 模組",
                    "en" => "4 / 5 modules",
                    "ja" => "4 / 5 モジュール",
                    "ko" => "4 / 5 모듈"
                },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
        } else if (app.features.streamline
            && !app.features.virtual_pressure
            && !app.features.palette_area
            && !app.features.favorite_brushes_area
            && !app.features.plugins)
            || (!app.features.streamline
                && app.features.virtual_pressure
                && !app.features.palette_area
                && !app.features.favorite_brushes_area
                && !app.features.plugins)
            || (!app.features.streamline
                && !app.features.virtual_pressure
                && app.features.palette_area
                && !app.features.favorite_brushes_area
                && !app.features.plugins)
            || (!app.features.streamline
                && !app.features.virtual_pressure
                && !app.features.palette_area
                && app.features.favorite_brushes_area
                && !app.features.plugins)
            || (!app.features.streamline
                && !app.features.virtual_pressure
                && !app.features.palette_area
                && !app.features.favorite_brushes_area
                && app.features.plugins)
        {
            Text(
                content: tr! {
                    "zh-Hans" => "1 / 5 模块",
                    "zh-Hant" => "1 / 5 模組",
                    "en" => "1 / 5 modules",
                    "ja" => "1 / 5 モジュール",
                    "ko" => "1 / 5 모듈"
                },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
        } else if (app.features.streamline
            && app.features.virtual_pressure
            && app.features.palette_area)
            || (app.features.streamline
                && app.features.virtual_pressure
                && app.features.favorite_brushes_area)
            || (app.features.streamline && app.features.virtual_pressure && app.features.plugins)
            || (app.features.streamline
                && app.features.palette_area
                && app.features.favorite_brushes_area)
            || (app.features.streamline && app.features.palette_area && app.features.plugins)
            || (app.features.streamline
                && app.features.favorite_brushes_area
                && app.features.plugins)
            || (app.features.virtual_pressure
                && app.features.palette_area
                && app.features.favorite_brushes_area)
            || (app.features.virtual_pressure && app.features.palette_area && app.features.plugins)
            || (app.features.virtual_pressure
                && app.features.favorite_brushes_area
                && app.features.plugins)
            || (app.features.palette_area
                && app.features.favorite_brushes_area
                && app.features.plugins)
        {
            Text(
                content: tr! {
                    "zh-Hans" => "3 / 5 模块",
                    "zh-Hant" => "3 / 5 模組",
                    "en" => "3 / 5 modules",
                    "ja" => "3 / 5 モジュール",
                    "ko" => "3 / 5 모듈"
                },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
        } else {
            Text(
                content: tr! {
                    "zh-Hans" => "2 / 5 模块",
                    "zh-Hant" => "2 / 5 模組",
                    "en" => "2 / 5 modules",
                    "ja" => "2 / 5 モジュール",
                    "ko" => "2 / 5 모듈"
                },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
        }
    }
}

// =============================================================================
// Step 0: Welcome (Left 432px Darkroom Coordinate Stage + Right 527px Overview)
// =============================================================================

#[component]
fn onboarding_step_welcome(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 0, width: 960, height: 559, align: top) {
            // Left 432×559 architectural darkroom coordinate grid stage
            Stack(variant: pref_sidebar_bg, width: 432, height: 559, align: center) {
                Canvas(width: 432, height: 559) {
                    Shape(kind: rect, fill: surface.canvas)

                    // Subtle coordinate grid verticals (36px pitch)
                    Shape(kind: rect, x: 36, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 72, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 108, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.22)
                    Shape(kind: rect, x: 144, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 180, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 216, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.24)
                    Shape(kind: rect, x: 252, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 288, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 324, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.22)
                    Shape(kind: rect, x: 360, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 396, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)

                    // Subtle coordinate grid horizontals (36px pitch)
                    Shape(kind: rect, x: 14, y: 50, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 86, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 122, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 158, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 194, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 230, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 279, width: 418, height: 1, fill: control.border, opacity: 0.24)
                    Shape(kind: rect, x: 14, y: 315, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 351, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 387, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 423, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 459, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 495, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 531, width: 418, height: 1, fill: control.border, opacity: 0.16)

                    // Top edge precision ruler (14px)
                    Shape(kind: rect, x: 0, y: 0, width: 432, height: 14, fill: surface.panel, opacity: 0.65)
                    Shape(kind: rect, x: 0, y: 13, width: 432, height: 1, fill: control.border, opacity: 0.55)
                    Shape(kind: rect, x: 36, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 72, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 108, y: 4, width: 1, height: 9, fill: text.secondary, opacity: 0.80)
                    Shape(kind: rect, x: 144, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 180, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 216, y: 3, width: 1, height: 10, fill: accent, opacity: 0.85)
                    Shape(kind: rect, x: 252, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 288, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 324, y: 4, width: 1, height: 9, fill: text.secondary, opacity: 0.80)
                    Shape(kind: rect, x: 360, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 396, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    // Top minor ticks
                    Shape(kind: rect, x: 54, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 90, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 126, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 162, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 198, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 234, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 270, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 306, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 342, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 378, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)

                    // Left edge precision ruler (14px)
                    Shape(kind: rect, x: 0, y: 14, width: 14, height: 545, fill: surface.panel, opacity: 0.65)
                    Shape(kind: rect, x: 13, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.55)
                    Shape(kind: rect, x: 6, y: 50, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 86, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 122, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 4, y: 158, width: 9, height: 1, fill: text.secondary, opacity: 0.80)
                    Shape(kind: rect, x: 6, y: 194, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 230, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 3, y: 279, width: 10, height: 1, fill: accent, opacity: 0.85)
                    Shape(kind: rect, x: 6, y: 315, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 351, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 4, y: 387, width: 9, height: 1, fill: text.secondary, opacity: 0.80)
                    Shape(kind: rect, x: 6, y: 423, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 459, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 495, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 531, width: 7, height: 1, fill: control.border, opacity: 0.75)

                    // Center 216×216 registration frame (x=108, y=171)
                    Shape(kind: rect, x: 108, y: 171, width: 216, height: 216, fill: surface.canvas, stroke: control.border, stroke_width: 1, opacity: 0.88)

                    // 4 outer corner L-bracket registration marks (7px outside frame)
                    // Top-left
                    Shape(kind: rect, x: 101, y: 164, width: 10, height: 1, fill: text.secondary, opacity: 0.85)
                    Shape(kind: rect, x: 101, y: 164, width: 1, height: 10, fill: text.secondary, opacity: 0.85)
                    // Top-right
                    Shape(kind: rect, x: 321, y: 164, width: 10, height: 1, fill: text.secondary, opacity: 0.85)
                    Shape(kind: rect, x: 330, y: 164, width: 1, height: 10, fill: text.secondary, opacity: 0.85)
                    // Bottom-left
                    Shape(kind: rect, x: 101, y: 393, width: 10, height: 1, fill: text.secondary, opacity: 0.85)
                    Shape(kind: rect, x: 101, y: 384, width: 1, height: 10, fill: text.secondary, opacity: 0.85)
                    // Bottom-right
                    Shape(kind: rect, x: 321, y: 393, width: 10, height: 1, fill: text.secondary, opacity: 0.85)
                    Shape(kind: rect, x: 330, y: 384, width: 1, height: 10, fill: text.secondary, opacity: 0.85)
                }

                // Official three-diagonal-stripe brand mark centered inside registration frame
                Svg(
                    source: "assets/icons/brand_mark_onboarding.svg",
                    width: 132,
                    height: 132,
                    label: tr! {
                        "zh-Hans" => "MisaRin2",
                        "zh-Hant" => "MisaRin2",
                        "en" => "MisaRin2",
                        "ja" => "MisaRin2",
                        "ko" => "MisaRin2"
                    },
                )
            }

            Stack(variant: pref_rule_line, width: 1, height: 559) {}

            // Right 527×559 welcome summary & direct step jumpers
            Column(gap: 0, padding_x: 48, padding_y: 44, width: 527, height: 559, align: leading) {
                Spacer

                Text(
                    content: tr! {
                        "zh-Hans" => "MisaRin2",
                        "zh-Hant" => "MisaRin2",
                        "en" => "MisaRin2",
                        "ja" => "MisaRin2",
                        "ko" => "MisaRin2"
                    },
                    style: large_title,
                    bold: true,
                    lines: 1,
                )

                Stack(height: 10) {}

                Text(
                    content: tr! {
                        "zh-Hans" => "按你的绘图习惯完成工作区、快捷键与默认笔触装配。",
                        "zh-Hant" => "依你的繪圖習慣完成工作區、快捷鍵與預設筆觸裝配。",
                        "en" => "Configure your workspace, shortcut scheme, and default brush feel.",
                        "ja" => "作画スタイルに合わせてワークスペース・ショートカット・既定のブラシを設定します。",
                        "ko" => "작업 습관에 맞춰 작업 영역, 단축키, 기본 브러시 감각을 구성합니다."
                    },
                    style: body,
                    emphasis: secondary,
                    lines: 2,
                )

                Stack(height: 30) {}
                Divider

                // Row 1: Workspace Layout -> Jump to Step 1
                Button(
                    id: onb_ov_layout,
                    label: tr! {
                        "zh-Hans" => "工作区布局",
                        "zh-Hant" => "工作區版面",
                        "en" => "Workspace Layout",
                        "ja" => "ワークスペース",
                        "ko" => "작업 영역"
                    },
                    width: fill,
                    height: 50,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 431, height: 50, align: center) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "工作区布局",
                                "zh-Hant" => "工作區版面",
                                "en" => "Workspace Layout",
                                "ja" => "ワークスペース",
                                "ko" => "작업 영역"
                            },
                            icon: "assets/icons/sidebar_right.svg",
                            font_size: 15,
                            color: text.secondary,
                            display: icon,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "工作区布局",
                                "zh-Hant" => "工作區版面",
                                "en" => "Workspace Layout",
                                "ja" => "ワークスペース",
                                "ko" => "작업 영역"
                            },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        onboarding_layout_name(app: app, secondary_emphasis: true)
                    }
                } => draft.onboarding_step.set(1)
                Divider

                // Row 2: Shortcut Scheme -> Jump to Step 1
                Button(
                    id: onb_ov_shortcut,
                    label: tr! {
                        "zh-Hans" => "快捷键方案",
                        "zh-Hant" => "快捷鍵方案",
                        "en" => "Shortcut Scheme",
                        "ja" => "ショートカット",
                        "ko" => "단축키 구성"
                    },
                    width: fill,
                    height: 50,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 431, height: 50, align: center) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "快捷键方案",
                                "zh-Hant" => "快捷鍵方案",
                                "en" => "Shortcut Scheme",
                                "ja" => "ショートカット",
                                "ko" => "단축키 구성"
                            },
                            icon: "assets/icons/keyboard.svg",
                            font_size: 15,
                            color: text.secondary,
                            display: icon,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "快捷键方案",
                                "zh-Hant" => "快捷鍵方案",
                                "en" => "Shortcut Scheme",
                                "ja" => "ショートカット",
                                "ko" => "단축키 구성"
                            },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        onboarding_shortcut_name(app: app, secondary_emphasis: true)
                    }
                } => draft.onboarding_step.set(1)
                Divider

                // Row 3: Optional Features -> Jump to Step 2
                Button(
                    id: onb_ov_features,
                    label: tr! {
                        "zh-Hans" => "可选功能",
                        "zh-Hant" => "可選功能",
                        "en" => "Optional Features",
                        "ja" => "オプション機能",
                        "ko" => "선택 기능"
                    },
                    width: fill,
                    height: 50,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 431, height: 50, align: center) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "可选功能",
                                "zh-Hant" => "可選功能",
                                "en" => "Optional Features",
                                "ja" => "オプション機能",
                                "ko" => "선택 기능"
                            },
                            icon: "assets/icons/plugin.svg",
                            font_size: 15,
                            color: text.secondary,
                            display: icon,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "可选功能",
                                "zh-Hant" => "可選功能",
                                "en" => "Optional Features",
                                "ja" => "オプション機能",
                                "ko" => "선택 기능"
                            },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        onboarding_feature_count_text(app: app, compact: true)
                    }
                } => draft.onboarding_step.set(2)
                Divider

                // Row 4: Default Brush -> Jump to Step 3
                Button(
                    id: onb_ov_brush,
                    label: tr! {
                        "zh-Hans" => "默认笔触",
                        "zh-Hant" => "預設筆觸",
                        "en" => "Default Brush",
                        "ja" => "既定のブラシ",
                        "ko" => "기본 브러시"
                    },
                    width: fill,
                    height: 50,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 431, height: 50, align: center) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "默认笔触",
                                "zh-Hant" => "預設筆觸",
                                "en" => "Default Brush",
                                "ja" => "既定のブラシ",
                                "ko" => "기본 브러시"
                            },
                            icon: "assets/icons/tool_pen.svg",
                            font_size: 15,
                            color: text.secondary,
                            display: icon,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "默认笔触",
                                "zh-Hant" => "預設筆觸",
                                "en" => "Default Brush",
                                "ja" => "既定のブラシ",
                                "ko" => "기본 브러시"
                            },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{sz} px · 防抖 {st}%",
                                "zh-Hant" => "{sz} px · 防手震 {st}%",
                                "en" => "{sz} px · Stab {st}%",
                                "ja" => "{sz} px · 手ブレ {st}%",
                                "ko" => "{sz} px · 보정 {st}%";
                                sz: app.tools.pen_size_label,
                                st: app.brush_options.stabilizer_pct
                            },
                            style: code,
                            emphasis: secondary,
                            lines: 1,
                        )
                    }
                } => draft.onboarding_step.set(3)
                Divider

                Spacer
            }
        }
    }
}

// =============================================================================
// Step 1: Workspace Layout & Shortcut Scheme (Left 495px / Right 464px Cabin)
// =============================================================================

#[component]
fn onboarding_layout_glyph_floating() -> impl View {
    ui! {
        Canvas(width: 28, height: 18) {
            Shape(kind: rect, x: 0, y: 0, width: 28, height: 18, stroke: control.border, stroke_width: 1)
            Shape(kind: rect, x: 1, y: 1, width: 3, height: 16, fill: text.secondary, opacity: 0.75)
            Shape(kind: rect, x: 17, y: 2, width: 4, height: 14, fill: accent, opacity: 0.85)
            Shape(kind: rect, x: 22, y: 2, width: 5, height: 14, fill: accent, opacity: 0.65)
        }
    }
}

#[component]
fn onboarding_layout_glyph_sai2() -> impl View {
    ui! {
        Canvas(width: 28, height: 18) {
            Shape(kind: rect, x: 0, y: 0, width: 28, height: 18, stroke: control.border, stroke_width: 1)
            Shape(kind: rect, x: 1, y: 1, width: 5, height: 16, fill: accent, opacity: 0.70)
            Shape(kind: rect, x: 7, y: 1, width: 6, height: 16, fill: accent, opacity: 0.90)
            Shape(kind: rect, x: 14, y: 1, width: 13, height: 16, fill: surface.canvas, opacity: 0.40)
        }
    }
}

#[component]
fn onboarding_layout_glyph_csp() -> impl View {
    ui! {
        Canvas(width: 28, height: 18) {
            Shape(kind: rect, x: 0, y: 0, width: 28, height: 18, stroke: control.border, stroke_width: 1)
            Shape(kind: rect, x: 1, y: 1, width: 3, height: 16, fill: text.secondary, opacity: 0.75)
            Shape(kind: rect, x: 5, y: 1, width: 5, height: 16, fill: accent, opacity: 0.85)
            Shape(kind: rect, x: 22, y: 1, width: 5, height: 16, fill: accent, opacity: 0.75)
        }
    }
}

#[component]
fn onboarding_step_workspace_shortcuts(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 0, width: 960, height: 559, align: top) {
            // Left 495px Controls Column
            Column(gap: 0, padding_x: 28, padding_y: 20, width: 495, height: 559, align: leading) {
                // Section 1: Workspace Layout
                Text(
                    content: tr! {
                        "zh-Hans" => "工作区",
                        "zh-Hant" => "工作區",
                        "en" => "Workspace",
                        "ja" => "ワークスペース",
                        "ko" => "작업 영역"
                    },
                    style: headline,
                    bold: true,
                    lines: 1,
                )
                Stack(height: 10) {}

                Column(gap: 6, width: 439) {
                    // Option 1: MisaRin2 Workspace (Floating)
                    if app.panels.layout == WorkspaceLayout::Floating {
                        Stack(variant: topbar_ctrl_box_active, width: 439, height: 42) {
                            Row(gap: 0, width: 437, height: 40, align: center) {
                                Stack(variant: active_accent_line, width: 2, height: 40) {}
                                Button(
                                    id: onb_layout_floating_on,
                                    label: tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" },
                                    width: fill,
                                    height: 40,
                                    variant: pref_nav_btn_active,
                                ) {
                                    Row(gap: 10, padding_x: 12, padding_y: 0, width: 435, height: 40, align: center) {
                                        onboarding_layout_glyph_floating()
                                        Text(
                                            content: tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" },
                                            style: body,
                                            bold: true,
                                            lines: 1,
                                        )
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "左工具 · 右双栏", "zh-Hant" => "左工具 · 右雙欄", "en" => "Left tools · Dual right", "ja" => "左ツール・右2列", "ko" => "좌측 도구 · 우측 2열" },
                                            style: caption,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                    }
                                } => app.set_workspace_layout(WorkspaceLayout::Floating)
                            }
                        }
                    } else {
                        Stack(variant: hud_panel, width: 439, height: 42) {
                            Button(
                                id: onb_layout_floating_off,
                                label: tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" },
                                width: fill,
                                height: 40,
                                variant: pref_nav_btn_idle,
                            ) {
                                Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 40, align: center) {
                                    onboarding_layout_glyph_floating()
                                    Text(
                                        content: tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" },
                                        style: body,
                                        lines: 1,
                                    )
                                    Spacer
                                    Text(
                                        content: tr! { "zh-Hans" => "左工具 · 右双栏", "zh-Hant" => "左工具 · 右雙欄", "en" => "Left tools · Dual right", "ja" => "左ツール・右2列", "ko" => "좌측 도구 · 우측 2열" },
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            } => app.set_workspace_layout(WorkspaceLayout::Floating)
                        }
                    }

                    // Option 2: SAI2 Workspace
                    if app.panels.layout == WorkspaceLayout::Sai2 {
                        Stack(variant: topbar_ctrl_box_active, width: 439, height: 42) {
                            Row(gap: 0, width: 437, height: 40, align: center) {
                                Stack(variant: active_accent_line, width: 2, height: 40) {}
                                Button(
                                    id: onb_layout_sai2_on,
                                    label: tr! { "zh-Hans" => "SAI2 工作区", "zh-Hant" => "SAI2 工作區", "en" => "SAI2 Workspace", "ja" => "SAI2 ワークスペース", "ko" => "SAI2 작업 영역" },
                                    width: fill,
                                    height: 40,
                                    variant: pref_nav_btn_active,
                                ) {
                                    Row(gap: 10, padding_x: 12, padding_y: 0, width: 435, height: 40, align: center) {
                                        onboarding_layout_glyph_sai2()
                                        Text(
                                            content: tr! { "zh-Hans" => "SAI2 工作区", "zh-Hant" => "SAI2 工作區", "en" => "SAI2 Workspace", "ja" => "SAI2 ワークスペース", "ko" => "SAI2 작업 영역" },
                                            style: body,
                                            bold: true,
                                            lines: 1,
                                        )
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "左双栏 · 右全幅画布", "zh-Hant" => "左雙欄 · 右全幅畫布", "en" => "Dual left · Open right", "ja" => "左2列・右フルキャンバス", "ko" => "좌측 2열 · 우측 전체 캔버스" },
                                            style: caption,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                    }
                                } => app.set_workspace_layout(WorkspaceLayout::Sai2)
                            }
                        }
                    } else {
                        Stack(variant: hud_panel, width: 439, height: 42) {
                            Button(
                                id: onb_layout_sai2_off,
                                label: tr! { "zh-Hans" => "SAI2 工作区", "zh-Hant" => "SAI2 工作區", "en" => "SAI2 Workspace", "ja" => "SAI2 ワークスペース", "ko" => "SAI2 작업 영역" },
                                width: fill,
                                height: 40,
                                variant: pref_nav_btn_idle,
                            ) {
                                Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 40, align: center) {
                                    onboarding_layout_glyph_sai2()
                                    Text(
                                        content: tr! { "zh-Hans" => "SAI2 工作区", "zh-Hant" => "SAI2 工作區", "en" => "SAI2 Workspace", "ja" => "SAI2 ワークスペース", "ko" => "SAI2 작업 영역" },
                                        style: body,
                                        lines: 1,
                                    )
                                    Spacer
                                    Text(
                                        content: tr! { "zh-Hans" => "左双栏 · 右全幅画布", "zh-Hant" => "左雙欄 · 右全幅畫布", "en" => "Dual left · Open right", "ja" => "左2列・右フルキャンバス", "ko" => "좌측 2열 · 우측 전체 캔버스" },
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            } => app.set_workspace_layout(WorkspaceLayout::Sai2)
                        }
                    }

                    // Option 3: CSP Workspace
                    if app.panels.layout == WorkspaceLayout::Csp {
                        Stack(variant: topbar_ctrl_box_active, width: 439, height: 42) {
                            Row(gap: 0, width: 437, height: 40, align: center) {
                                Stack(variant: active_accent_line, width: 2, height: 40) {}
                                Button(
                                    id: onb_layout_csp_on,
                                    label: tr! { "zh-Hans" => "CSP 工作区", "zh-Hant" => "CSP 工作區", "en" => "CSP Workspace", "ja" => "CSP ワークスペース", "ko" => "CSP 작업 영역" },
                                    width: fill,
                                    height: 40,
                                    variant: pref_nav_btn_active,
                                ) {
                                    Row(gap: 10, padding_x: 12, padding_y: 0, width: 435, height: 40, align: center) {
                                        onboarding_layout_glyph_csp()
                                        Text(
                                            content: tr! { "zh-Hans" => "CSP 工作区", "zh-Hant" => "CSP 工作區", "en" => "CSP Workspace", "ja" => "CSP ワークスペース", "ko" => "CSP 작업 영역" },
                                            style: body,
                                            bold: true,
                                            lines: 1,
                                        )
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "左子工具属性色轮 · 右图层", "zh-Hant" => "左子工具屬性色輪 · 右圖層", "en" => "Left subtool·prop · Right layers", "ja" => "左サブツール属性・右レイヤー", "ko" => "좌측 도구속성·색상 · 우측 레이어" },
                                            style: caption,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                    }
                                } => app.set_workspace_layout(WorkspaceLayout::Csp)
                            }
                        }
                    } else {
                        Stack(variant: hud_panel, width: 439, height: 42) {
                            Button(
                                id: onb_layout_csp_off,
                                label: tr! { "zh-Hans" => "CSP 工作区", "zh-Hant" => "CSP 工作區", "en" => "CSP Workspace", "ja" => "CSP ワークスペース", "ko" => "CSP 작업 영역" },
                                width: fill,
                                height: 40,
                                variant: pref_nav_btn_idle,
                            ) {
                                Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 40, align: center) {
                                    onboarding_layout_glyph_csp()
                                    Text(
                                        content: tr! { "zh-Hans" => "CSP 工作区", "zh-Hant" => "CSP 工作區", "en" => "CSP Workspace", "ja" => "CSP ワークスペース", "ko" => "CSP 작업 영역" },
                                        style: body,
                                        lines: 1,
                                    )
                                    Spacer
                                    Text(
                                        content: tr! { "zh-Hans" => "左子工具属性色轮 · 右图层", "zh-Hant" => "左子工具屬性色輪 · 右圖層", "en" => "Left subtool·prop · Right layers", "ja" => "左サブツール属性・右レイヤー", "ko" => "좌측 도구속성·색상 · 우측 레이어" },
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            } => app.set_workspace_layout(WorkspaceLayout::Csp)
                        }
                    }
                }

                Stack(height: 14) {}
                Divider
                Stack(height: 14) {}

                // Section 2: Shortcut Preset 2×2 Grid
                Text(
                    content: tr! {
                        "zh-Hans" => "快捷键方案",
                        "zh-Hant" => "快捷鍵方案",
                        "en" => "Shortcut Scheme",
                        "ja" => "ショートカット",
                        "ko" => "단축키 구성"
                    },
                    style: headline,
                    bold: true,
                    lines: 1,
                )
                Stack(height: 10) {}

                Column(gap: 6, width: 439) {
                    // Row A: Photoshop | Clip Studio Paint
                    Row(gap: 7, width: 439, height: 36, align: center) {
                        if app.shortcut_preset == ShortcutPreset::Photoshop {
                            Stack(variant: topbar_ctrl_box_active, width: 216, height: 36) {
                                Row(gap: 0, width: 214, height: 34, align: center) {
                                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                                    Button(
                                        id: onb_key_ps_on,
                                        label: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" },
                                        width: fill,
                                        height: 34,
                                        variant: pref_nav_btn_active,
                                    ) {
                                        Row(padding_x: 12, padding_y: 0, width: 212, height: 34, align: center) {
                                            Text(content: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" }, style: callout, bold: true, lines: 1)
                                            Spacer
                                        }
                                    } => app.set_shortcut_preset(ShortcutPreset::Photoshop)
                                }
                            }
                        } else {
                            Stack(variant: hud_panel, width: 216, height: 36) {
                                Button(
                                    id: onb_key_ps_off,
                                    label: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" },
                                    width: fill,
                                    height: 34,
                                    variant: pref_nav_btn_idle,
                                ) {
                                    Row(padding_x: 14, padding_y: 0, width: 214, height: 34, align: center) {
                                        Text(content: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" }, style: callout, lines: 1)
                                        Spacer
                                    }
                                } => app.set_shortcut_preset(ShortcutPreset::Photoshop)
                            }
                        }

                        if app.shortcut_preset == ShortcutPreset::ClipStudioPaint {
                            Stack(variant: topbar_ctrl_box_active, width: 216, height: 36) {
                                Row(gap: 0, width: 214, height: 34, align: center) {
                                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                                    Button(
                                        id: onb_key_csp_on,
                                        label: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" },
                                        width: fill,
                                        height: 34,
                                        variant: pref_nav_btn_active,
                                    ) {
                                        Row(padding_x: 12, padding_y: 0, width: 212, height: 34, align: center) {
                                            Text(content: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" }, style: callout, bold: true, lines: 1)
                                            Spacer
                                        }
                                    } => app.set_shortcut_preset(ShortcutPreset::ClipStudioPaint)
                                }
                            }
                        } else {
                            Stack(variant: hud_panel, width: 216, height: 36) {
                                Button(
                                    id: onb_key_csp_off,
                                    label: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" },
                                    width: fill,
                                    height: 34,
                                    variant: pref_nav_btn_idle,
                                ) {
                                    Row(padding_x: 14, padding_y: 0, width: 214, height: 34, align: center) {
                                        Text(content: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" }, style: callout, lines: 1)
                                        Spacer
                                    }
                                } => app.set_shortcut_preset(ShortcutPreset::ClipStudioPaint)
                            }
                        }
                    }

                    // Row B: PaintTool SAI 2 | Krita
                    Row(gap: 7, width: 439, height: 36, align: center) {
                        if app.shortcut_preset == ShortcutPreset::Sai2 {
                            Stack(variant: topbar_ctrl_box_active, width: 216, height: 36) {
                                Row(gap: 0, width: 214, height: 34, align: center) {
                                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                                    Button(
                                        id: onb_key_sai2_on,
                                        label: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" },
                                        width: fill,
                                        height: 34,
                                        variant: pref_nav_btn_active,
                                    ) {
                                        Row(padding_x: 12, padding_y: 0, width: 212, height: 34, align: center) {
                                            Text(content: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" }, style: callout, bold: true, lines: 1)
                                            Spacer
                                        }
                                    } => app.set_shortcut_preset(ShortcutPreset::Sai2)
                                }
                            }
                        } else {
                            Stack(variant: hud_panel, width: 216, height: 36) {
                                Button(
                                    id: onb_key_sai2_off,
                                    label: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" },
                                    width: fill,
                                    height: 34,
                                    variant: pref_nav_btn_idle,
                                ) {
                                    Row(padding_x: 14, padding_y: 0, width: 214, height: 34, align: center) {
                                        Text(content: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" }, style: callout, lines: 1)
                                        Spacer
                                    }
                                } => app.set_shortcut_preset(ShortcutPreset::Sai2)
                            }
                        }

                        if app.shortcut_preset == ShortcutPreset::Krita {
                            Stack(variant: topbar_ctrl_box_active, width: 216, height: 36) {
                                Row(gap: 0, width: 214, height: 34, align: center) {
                                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                                    Button(
                                        id: onb_key_krita_on,
                                        label: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" },
                                        width: fill,
                                        height: 34,
                                        variant: pref_nav_btn_active,
                                    ) {
                                        Row(padding_x: 12, padding_y: 0, width: 212, height: 34, align: center) {
                                            Text(content: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" }, style: callout, bold: true, lines: 1)
                                            Spacer
                                        }
                                    } => app.set_shortcut_preset(ShortcutPreset::Krita)
                                }
                            }
                        } else {
                            Stack(variant: hud_panel, width: 216, height: 36) {
                                Button(
                                    id: onb_key_krita_off,
                                    label: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" },
                                    width: fill,
                                    height: 34,
                                    variant: pref_nav_btn_idle,
                                ) {
                                    Row(padding_x: 14, padding_y: 0, width: 214, height: 34, align: center) {
                                        Text(content: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" }, style: callout, lines: 1)
                                        Spacer
                                    }
                                } => app.set_shortcut_preset(ShortcutPreset::Krita)
                            }
                        }
                    }
                }

                Stack(height: 12) {}

                // Live 10-key comparison matrix reading directly from `app.keymap.*`
                Stack(variant: pref_table_frame, width: 439) {
                    Column(gap: 6, padding_x: 12, padding_y: 10, width: 437) {
                        Row(gap: 8, width: 413, align: center) {
                            if app.shortcut_preset == ShortcutPreset::Photoshop {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "核心键位",
                                        "zh-Hant" => "核心鍵位",
                                        "en" => "Core Bindings",
                                        "ja" => "主要ショートカット",
                                        "ko" => "핵심 단축키"
                                    },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "核心键位 · 差异高亮",
                                        "zh-Hant" => "核心鍵位 · 差異高亮",
                                        "en" => "Core Bindings · Diffs Highlighted",
                                        "ja" => "主要キー・差分ハイライト",
                                        "ko" => "핵심 단축키 · 차이 강조"
                                    },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            Spacer
                            onboarding_shortcut_name(app: app, secondary_emphasis: true)
                        }
                        Divider
                        // Row 1: Pen | Eraser
                        Row(gap: 20, width: 413, align: center) {
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_pen != "b" {
                                    Text(content: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_pen, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_pen, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_eraser != "e" {
                                    Text(content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_eraser, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_eraser, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                        }
                        // Row 2: Eyedropper | Bucket
                        Row(gap: 20, width: 413, align: center) {
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_eyedropper != "i" {
                                    Text(content: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_eyedropper, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_eyedropper, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_bucket != "g" {
                                    Text(content: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_bucket, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_bucket, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                        }
                        // Row 3: Move | Shape
                        Row(gap: 20, width: 413, align: center) {
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_layer_adjust != "v" {
                                    Text(content: tr! { "zh-Hans" => "移动", "zh-Hant" => "移動", "en" => "Move", "ja" => "移動", "ko" => "이동" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_layer_adjust, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "移动", "zh-Hant" => "移動", "en" => "Move", "ja" => "移動", "ko" => "이동" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_layer_adjust, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_shape != "u" {
                                    Text(content: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_shape, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_shape, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                        }
                        // Row 4: Rotate View | Horizontal Mirror
                        Row(gap: 20, width: 413, align: center) {
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_rotate != "r" {
                                    Text(content: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_rotate, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_rotate, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.mirror != "f" {
                                    Text(content: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Flip View", "ja" => "左右反転", "ko" => "좌우 반전" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mirror, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Flip View", "ja" => "左右反転", "ko" => "좌우 반전" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mirror, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                        }
                        // Row 5: Merge Down | Deselect
                        Row(gap: 20, width: 413, align: center) {
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.mb_merge_down != "cmd+e" {
                                    Text(content: tr! { "zh-Hans" => "向下合并", "zh-Hant" => "向下合併", "en" => "Merge Down", "ja" => "下のレイヤーと結合", "ko" => "아래로 병합" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mb_merge_down, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "向下合并", "zh-Hant" => "向下合併", "en" => "Merge Down", "ja" => "下のレイヤーと結合", "ko" => "아래로 병합" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mb_merge_down, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.mb_desel != "cmd+d" {
                                    Text(content: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "選択解除", "ko" => "선택 해제" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mb_desel, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "選択解除", "ko" => "선택 해제" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mb_desel, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Stack(variant: pref_rule_line, width: 1, height: 559) {}

            // Right 464px Live Preview Cabin
            Stack(variant: pref_sidebar_bg, width: 464, height: 559) {
                Column(gap: 14, padding_x: 22, padding_y: 22, width: 464, height: 559, align: center) {
                    Spacer
                    onboarding_mini_workspace(app: app)

                    // Compact live status strip
                    Stack(variant: pref_table_frame, width: 420, height: 42) {
                        Row(gap: 8, padding_x: 12, padding_y: 0, width: 418, height: 40, align: center) {
                            onboarding_layout_name(app: app, secondary_emphasis: false)
                            Spacer
                            Stack(variant: sharp_tag, height: 22) {
                                Row(padding_x: 8, padding_y: 0, height: 22, align: center) {
                                    onboarding_shortcut_name(app: app, secondary_emphasis: true)
                                }
                            }
                        }
                    }
                    Spacer
                }
            }
        }
    }
}

// =============================================================================
// Step 2: Optional Features (Left 495px Controls / Right 464px Live Preview)
// =============================================================================

#[component]
fn onboarding_step_optional_features(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 0, width: 960, height: 559, align: top) {
            // Left 495px Optional Feature Toggles
            Column(gap: 0, padding_x: 28, padding_y: 22, width: 495, height: 559, align: leading) {
                Text(
                    content: tr! {
                        "zh-Hans" => "可选功能",
                        "zh-Hant" => "可選功能",
                        "en" => "Optional Features",
                        "ja" => "オプション機能",
                        "ko" => "선택 기능"
                    },
                    style: title3,
                    bold: true,
                    lines: 1,
                )

                Stack(height: 16) {}

                // 3-segment preset bar (Minimal | Standard | All)
                Stack(variant: pref_seg_frame, width: 439, height: 34) {
                    Row(gap: 0, width: 437, height: 32, align: center) {
                        // Minimal preset
                        if !app.features.streamline
                            && !app.features.virtual_pressure
                            && !app.features.palette_area
                            && !app.features.favorite_brushes_area
                            && !app.features.plugins
                        {
                            Button(
                                id: onb_preset_minimal_on,
                                label: tr! { "zh-Hans" => "极简纯净", "zh-Hant" => "極簡純淨", "en" => "Minimal", "ja" => "ミニマル", "ko" => "미니멀" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_active,
                            ) => app.apply_optional_features_preset("minimal")
                        } else {
                            Button(
                                id: onb_preset_minimal_off,
                                label: tr! { "zh-Hans" => "极简纯净", "zh-Hant" => "極簡純淨", "en" => "Minimal", "ja" => "ミニマル", "ko" => "미니멀" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_idle,
                            ) => app.apply_optional_features_preset("minimal")
                        }

                        Stack(variant: pref_rule_line, width: 1, height: 32) {}

                        // Standard preset
                        if app.features.streamline
                            && !app.features.virtual_pressure
                            && app.features.palette_area
                            && app.features.favorite_brushes_area
                            && !app.features.plugins
                        {
                            Button(
                                id: onb_preset_standard_on,
                                label: tr! { "zh-Hans" => "常规插画", "zh-Hant" => "常規插畫", "en" => "Standard", "ja" => "標準イラスト", "ko" => "표준 일러스트" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_active,
                            ) => app.apply_optional_features_preset("standard")
                        } else {
                            Button(
                                id: onb_preset_standard_off,
                                label: tr! { "zh-Hans" => "常规插画", "zh-Hant" => "常規插畫", "en" => "Standard", "ja" => "標準イラスト", "ko" => "표준 일러스트" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_idle,
                            ) => app.apply_optional_features_preset("standard")
                        }

                        Stack(variant: pref_rule_line, width: 1, height: 32) {}

                        // All preset
                        if app.features.streamline
                            && app.features.virtual_pressure
                            && app.features.palette_area
                            && app.features.favorite_brushes_area
                            && app.features.plugins
                        {
                            Button(
                                id: onb_preset_all_on,
                                label: tr! { "zh-Hans" => "全部启用", "zh-Hant" => "全部啟用", "en" => "All Enabled", "ja" => "すべて有効", "ko" => "모두 사용" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_active,
                            ) => app.apply_optional_features_preset("all")
                        } else {
                            Button(
                                id: onb_preset_all_off,
                                label: tr! { "zh-Hans" => "全部启用", "zh-Hant" => "全部啟用", "en" => "All Enabled", "ja" => "すべて有効", "ko" => "모두 사용" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_idle,
                            ) => app.apply_optional_features_preset("all")
                        }
                    }
                }

                Stack(height: 18) {}
                Divider

                // 1. Streamline
                Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 56, align: center) {
                    Label(
                        title: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Streamline", "ja" => "流線補正", "ko" => "스트림라인" },
                        icon: "assets/icons/tool_curve_pen.svg",
                        font_size: 15,
                        color: text.secondary,
                        display: icon,
                    )
                    Text(
                        content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Streamline", "ja" => "流線補正", "ko" => "스트림라인" },
                        style: body,
                        lines: 1,
                    )
                    Spacer
                    Switch(
                        id: onb_feat_streamline,
                        label: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Streamline", "ja" => "流線補正", "ko" => "스트림라인" },
                        label_hidden: true,
                        checked: app.features.streamline,
                    ) => app.set_optional_feature("streamline", app.features.streamline)
                }
                Divider

                // 2. Virtual Pressure
                Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 56, align: center) {
                    Label(
                        title: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                        icon: "assets/icons/tool_pen.svg",
                        font_size: 15,
                        color: text.secondary,
                        display: icon,
                    )
                    Text(
                        content: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                        style: body,
                        lines: 1,
                    )
                    Spacer
                    Switch(
                        id: onb_feat_virtual_pressure,
                        label: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                        label_hidden: true,
                        checked: app.features.virtual_pressure,
                    ) => app.set_optional_feature("virtual_pressure", app.features.virtual_pressure)
                }
                Divider

                // 3. Palette Area
                Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 56, align: center) {
                    Label(
                        title: tr! { "zh-Hans" => "调色板区域", "zh-Hant" => "調色盤區域", "en" => "Palette Area", "ja" => "パレット領域", "ko" => "팔레트 영역" },
                        icon: "assets/icons/palette.svg",
                        font_size: 15,
                        color: text.secondary,
                        display: icon,
                    )
                    Text(
                        content: tr! { "zh-Hans" => "调色板区域", "zh-Hant" => "調色盤區域", "en" => "Palette Area", "ja" => "パレット領域", "ko" => "팔레트 영역" },
                        style: body,
                        lines: 1,
                    )
                    Spacer
                    Switch(
                        id: onb_feat_palette,
                        label: tr! { "zh-Hans" => "调色板区域", "zh-Hant" => "調色盤區域", "en" => "Palette Area", "ja" => "パレット領域", "ko" => "팔레트 영역" },
                        label_hidden: true,
                        checked: app.features.palette_area,
                    ) => app.set_optional_feature("palette_area", app.features.palette_area)
                }
                Divider

                // 4. Favorite Brushes Area
                Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 56, align: center) {
                    Label(
                        title: tr! { "zh-Hans" => "常用笔刷区域", "zh-Hant" => "常用筆刷區域", "en" => "Favorite Brushes", "ja" => "よく使うブラシ", "ko" => "자주 쓰는 브러시" },
                        icon: "assets/icons/sliders.svg",
                        font_size: 15,
                        color: text.secondary,
                        display: icon,
                    )
                    Text(
                        content: tr! { "zh-Hans" => "常用笔刷区域", "zh-Hant" => "常用筆刷區域", "en" => "Favorite Brushes", "ja" => "よく使うブラシ", "ko" => "자주 쓰는 브러시" },
                        style: body,
                        lines: 1,
                    )
                    Spacer
                    Switch(
                        id: onb_feat_fav_brushes,
                        label: tr! { "zh-Hans" => "常用笔刷区域", "zh-Hant" => "常用筆刷區域", "en" => "Favorite Brushes", "ja" => "よく使うブラシ", "ko" => "자주 쓰는 브러시" },
                        label_hidden: true,
                        checked: app.features.favorite_brushes_area,
                    ) => app.set_optional_feature("favorite_brushes_area", app.features.favorite_brushes_area)
                }
                Divider

                // 5. Plugins
                Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 56, align: center) {
                    Label(
                        title: tr! { "zh-Hans" => "插件功能", "zh-Hant" => "外掛功能", "en" => "Plugins", "ja" => "プラグイン機能", "ko" => "플러그인 기능" },
                        icon: "assets/icons/plugin.svg",
                        font_size: 15,
                        color: text.secondary,
                        display: icon,
                    )
                    Text(
                        content: tr! { "zh-Hans" => "插件功能", "zh-Hant" => "外掛功能", "en" => "Plugins", "ja" => "プラグイン機能", "ko" => "플러그인 기능" },
                        style: body,
                        lines: 1,
                    )
                    Spacer
                    Switch(
                        id: onb_feat_plugins,
                        label: tr! { "zh-Hans" => "插件功能", "zh-Hant" => "外掛功能", "en" => "Plugins", "ja" => "プラグイン機能", "ko" => "플러그인 기능" },
                        label_hidden: true,
                        checked: app.features.plugins,
                    ) => app.set_optional_feature("plugins", app.features.plugins)
                }
                Divider
            }

            Stack(variant: pref_rule_line, width: 1, height: 559) {}

            // Right 464px Live Miniature Preview + 5-Segment Module Meter
            Stack(variant: pref_sidebar_bg, width: 464, height: 559) {
                Column(gap: 14, padding_x: 22, padding_y: 22, width: 464, height: 559, align: center) {
                    Spacer
                    onboarding_mini_workspace(app: app)

                    // 5-cell module status scale bar
                    Stack(variant: pref_table_frame, width: 420, height: 42) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 418, height: 40, align: center) {
                            onboarding_feature_count_text(app: app, compact: false)
                            Spacer
                            Row(gap: 5, align: center) {
                                if app.features.streamline {
                                    Stack(variant: active_accent_line, width: 22, height: 5) {}
                                } else {
                                    Stack(variant: text_guard_track, width: 22, height: 5) {}
                                }
                                if app.features.virtual_pressure {
                                    Stack(variant: active_accent_line, width: 22, height: 5) {}
                                } else {
                                    Stack(variant: text_guard_track, width: 22, height: 5) {}
                                }
                                if app.features.palette_area {
                                    Stack(variant: active_accent_line, width: 22, height: 5) {}
                                } else {
                                    Stack(variant: text_guard_track, width: 22, height: 5) {}
                                }
                                if app.features.favorite_brushes_area {
                                    Stack(variant: active_accent_line, width: 22, height: 5) {}
                                } else {
                                    Stack(variant: text_guard_track, width: 22, height: 5) {}
                                }
                                if app.features.plugins {
                                    Stack(variant: active_accent_line, width: 22, height: 5) {}
                                } else {
                                    Stack(variant: text_guard_track, width: 22, height: 5) {}
                                }
                            }
                        }
                    }
                    Spacer
                }
            }
        }
    }
}

// =============================================================================
// Step 3: Default Brush & Feel (Left 495px Controls / Right 464px Live Trial)
// =============================================================================

/// Pure-Bern darkroom tick ruler (`435×6`) beneath full-width Stabilizer scrub track.
#[component]
fn onboarding_tick_ruler_wide() -> impl View {
    ui! {
        Canvas(width: 435, height: 6) {
            Shape(kind: rect, fill: surface.canvas)
            Shape(kind: rect, x: 0, y: 0, width: 435, height: 1, fill: control.border, opacity: 0.45)
            Shape(kind: rect, x: 22, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 44, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 65, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 87, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 109, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
            Shape(kind: rect, x: 131, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 152, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 174, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 196, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 218, y: 1, width: 1, height: 5, fill: text.secondary, opacity: 0.90)
            Shape(kind: rect, x: 239, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 261, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 283, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 305, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 326, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
            Shape(kind: rect, x: 348, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 370, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 392, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 413, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
        }
    }
}

/// Pure-Bern darkroom tick ruler (`355×6`) beneath Brush Size scrub track.
#[component]
fn onboarding_tick_ruler_medium() -> impl View {
    ui! {
        Canvas(width: 355, height: 6) {
            Shape(kind: rect, fill: surface.canvas)
            Shape(kind: rect, x: 0, y: 0, width: 355, height: 1, fill: control.border, opacity: 0.45)
            Shape(kind: rect, x: 22, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 44, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 66, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 89, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
            Shape(kind: rect, x: 111, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 133, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 155, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 178, y: 1, width: 1, height: 5, fill: text.secondary, opacity: 0.90)
            Shape(kind: rect, x: 200, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 222, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 244, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 266, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
            Shape(kind: rect, x: 289, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 311, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 333, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
        }
    }
}

/// 1:1 pixel diameter reticle box (`68×68`) showing exact brush size circle centered on crosshair.
#[component]
fn onboarding_brush_reticle(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: scrub_box, width: 68, height: 68, align: center) {
            Canvas(width: 66, height: 66) {
                Shape(kind: rect, fill: surface.canvas)
                Shape(kind: rect, x: 0, y: 33, width: 66, height: 1, fill: control.border, opacity: 0.35)
                Shape(kind: rect, x: 33, y: 0, width: 1, height: 66, fill: control.border, opacity: 0.35)
            }
            Canvas(
                width: if app.tools.pen_size > 60.0 {
                    60.0
                } else {
                    if app.tools.pen_size < 1.0 { 1.0 } else { app.tools.pen_size }
                },
                height: if app.tools.pen_size > 60.0 {
                    60.0
                } else {
                    if app.tools.pen_size < 1.0 { 1.0 } else { app.tools.pen_size }
                },
            ) {
                Shape(kind: ellipse, fill: accent)
            }
        }
    }
}

/// Darkroom dot-matrix backdrop (`418×356`) with corner brackets, edge micro ticks, and upper 1:1 reticle crosshair.
#[component]
fn onboarding_darkroom_dot_backdrop() -> impl View {
    ui! {
        Canvas(width: 418, height: 356) {
            Shape(kind: rect, fill: surface.canvas)
            // 11x9 darkroom dot-matrix grid (36px pitch, centered at 209, 178)
            Shape(kind: rect, x: 29, y: 34, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 65, y: 34, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 101, y: 34, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 137, y: 34, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 173, y: 34, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 209, y: 34, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 245, y: 34, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 281, y: 34, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 317, y: 34, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 353, y: 34, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 389, y: 34, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 29, y: 70, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 65, y: 70, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 101, y: 70, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 137, y: 70, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 173, y: 70, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 209, y: 70, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 245, y: 70, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 281, y: 70, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 317, y: 70, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 353, y: 70, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 389, y: 70, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 29, y: 106, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 65, y: 106, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 101, y: 106, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 137, y: 106, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 173, y: 106, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 209, y: 106, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 245, y: 106, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 281, y: 106, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 317, y: 106, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 353, y: 106, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 389, y: 106, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 29, y: 142, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 65, y: 142, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 101, y: 142, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 137, y: 142, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 173, y: 142, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 209, y: 142, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 245, y: 142, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 281, y: 142, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 317, y: 142, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 353, y: 142, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 389, y: 142, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 29, y: 178, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 65, y: 178, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 101, y: 178, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 137, y: 178, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 173, y: 178, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 209, y: 178, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 245, y: 178, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 281, y: 178, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 317, y: 178, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 353, y: 178, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 389, y: 178, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 29, y: 214, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 65, y: 214, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 101, y: 214, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 137, y: 214, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 173, y: 214, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 209, y: 214, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 245, y: 214, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 281, y: 214, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 317, y: 214, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 353, y: 214, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 389, y: 214, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 29, y: 250, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 65, y: 250, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 101, y: 250, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 137, y: 250, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 173, y: 250, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 209, y: 250, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 245, y: 250, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 281, y: 250, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 317, y: 250, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 353, y: 250, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 389, y: 250, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 29, y: 286, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 65, y: 286, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 101, y: 286, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 137, y: 286, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 173, y: 286, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 209, y: 286, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 245, y: 286, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 281, y: 286, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 317, y: 286, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 353, y: 286, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 389, y: 286, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 29, y: 322, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 65, y: 322, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 101, y: 322, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 137, y: 322, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 173, y: 322, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 209, y: 322, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 245, y: 322, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 281, y: 322, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 317, y: 322, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 353, y: 322, width: 2, height: 2, fill: control.border, opacity: 0.42)
            Shape(kind: rect, x: 389, y: 322, width: 2, height: 2, fill: control.border, opacity: 0.42)
            // Outer 4 corner L-bracket registration marks (12px inset)
            Shape(kind: rect, x: 12, y: 12, width: 10, height: 1, fill: text.secondary, opacity: 0.65)
            Shape(kind: rect, x: 12, y: 12, width: 1, height: 10, fill: text.secondary, opacity: 0.65)
            Shape(kind: rect, x: 396, y: 12, width: 10, height: 1, fill: text.secondary, opacity: 0.65)
            Shape(kind: rect, x: 405, y: 12, width: 1, height: 10, fill: text.secondary, opacity: 0.65)
            Shape(kind: rect, x: 12, y: 343, width: 10, height: 1, fill: text.secondary, opacity: 0.65)
            Shape(kind: rect, x: 12, y: 334, width: 1, height: 10, fill: text.secondary, opacity: 0.65)
            Shape(kind: rect, x: 396, y: 343, width: 10, height: 1, fill: text.secondary, opacity: 0.65)
            Shape(kind: rect, x: 405, y: 334, width: 1, height: 10, fill: text.secondary, opacity: 0.65)
            // Top & left edge micro-ruler ticks
            Shape(kind: rect, x: 29, y: 0, width: 1, height: 4, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 65, y: 0, width: 1, height: 4, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 101, y: 0, width: 1, height: 4, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 137, y: 0, width: 1, height: 4, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 173, y: 0, width: 1, height: 4, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 209, y: 0, width: 1, height: 7, fill: accent, opacity: 0.70)
            Shape(kind: rect, x: 245, y: 0, width: 1, height: 4, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 281, y: 0, width: 1, height: 4, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 317, y: 0, width: 1, height: 4, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 353, y: 0, width: 1, height: 4, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 389, y: 0, width: 1, height: 4, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 0, y: 34, width: 4, height: 1, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 0, y: 70, width: 4, height: 1, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 0, y: 106, width: 4, height: 1, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 0, y: 142, width: 4, height: 1, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 0, y: 178, width: 7, height: 1, fill: accent, opacity: 0.70)
            Shape(kind: rect, x: 0, y: 214, width: 4, height: 1, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 0, y: 250, width: 4, height: 1, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 0, y: 286, width: 4, height: 1, fill: control.border, opacity: 0.55)
            Shape(kind: rect, x: 0, y: 322, width: 4, height: 1, fill: control.border, opacity: 0.55)
            // Upper 1:1 reticle optical crosshair centered at (209, 76)
            Shape(kind: rect, x: 149, y: 76, width: 120, height: 1, fill: control.border, opacity: 0.45)
            Shape(kind: rect, x: 209, y: 30, width: 1, height: 92, fill: control.border, opacity: 0.45)
            // Subtle 84x84 optical viewfinder brackets around 1:1 reticle
            Shape(kind: rect, x: 167, y: 34, width: 7, height: 1, fill: control.border, opacity: 0.70)
            Shape(kind: rect, x: 167, y: 34, width: 1, height: 7, fill: control.border, opacity: 0.70)
            Shape(kind: rect, x: 244, y: 34, width: 7, height: 1, fill: control.border, opacity: 0.70)
            Shape(kind: rect, x: 250, y: 34, width: 1, height: 7, fill: control.border, opacity: 0.70)
            Shape(kind: rect, x: 167, y: 117, width: 7, height: 1, fill: control.border, opacity: 0.70)
            Shape(kind: rect, x: 167, y: 111, width: 1, height: 7, fill: control.border, opacity: 0.70)
            Shape(kind: rect, x: 244, y: 117, width: 7, height: 1, fill: control.border, opacity: 0.70)
            Shape(kind: rect, x: 250, y: 111, width: 1, height: 7, fill: control.border, opacity: 0.70)
            // Subtle horizontal guide line dividing reticle and stroke trajectory zones
            Shape(kind: rect, x: 28, y: 152, width: 362, height: 1, fill: control.border, opacity: 0.28)
        }
    }
}

/// Faint raw-input jitter reference trace (`418×204`), shown behind the smoothed stroke when Streamline or Stabilizer is active.
#[component]
fn onboarding_stroke_raw_guide() -> impl View {
    ui! {
        Canvas(width: 418, height: 204) {
            Shape(kind: ellipse, x: 54.5, y: 100.5, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 59.7, y: 99.9, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 64.9, y: 95.8, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 70.1, y: 90.8, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 75.2, y: 87.2, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 80.4, y: 84.1, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 85.6, y: 80.5, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 90.8, y: 78.3, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 96, y: 80.2, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 101.2, y: 83.7, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 106.4, y: 82.5, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 111.6, y: 74.9, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 116.7, y: 67.2, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 121.9, y: 65.9, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 127.1, y: 70.2, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 132.3, y: 74.2, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 137.5, y: 75.3, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 142.7, y: 76.6, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 147.9, y: 79, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 153, y: 78.8, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 158.2, y: 73.6, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 163.4, y: 69, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 168.6, y: 72.8, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 173.8, y: 84.1, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 179, y: 93.7, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 184.2, y: 95.1, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 189.3, y: 91.7, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 194.5, y: 90.6, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 199.7, y: 93, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 204.9, y: 95, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 210.1, y: 96.6, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 215.3, y: 102.3, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 220.5, y: 112.8, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 225.7, y: 120.9, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 230.8, y: 119.8, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 236, y: 112.6, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 241.2, y: 109.3, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 246.4, y: 114.3, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 251.6, y: 122.3, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 256.8, y: 126.9, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 262, y: 128.6, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 267.1, y: 130.9, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 272.3, y: 132.6, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 277.5, y: 129.6, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 282.7, y: 123, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 287.9, y: 119.8, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 293.1, y: 124.4, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 298.3, y: 131.7, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 303.4, y: 133.7, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 308.6, y: 129.1, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 313.8, y: 123.2, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 319, y: 119.9, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 324.2, y: 117.7, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 329.4, y: 114.7, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 334.6, y: 112.2, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 339.8, y: 112.4, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 344.9, y: 113, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 350.1, y: 110.2, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 355.3, y: 104.3, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
            Shape(kind: ellipse, x: 360.5, y: 100.5, width: 3, height: 3, fill: text.secondary, opacity: 0.42)
        }
    }
}

/// Extra-fine stroke tier (<= 2.5 px).
#[component]
fn onboarding_stroke_xs(tapered: bool, smoothed: bool) -> impl View {
    ui! {
        if smoothed {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 99.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 98.3, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 61.5, y: 96.9, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 64, y: 95.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 66.4, y: 94, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 68.9, y: 92.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 71.3, y: 91.3, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 73.8, y: 90, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 76.2, y: 88.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 78.7, y: 87.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 81.1, y: 86.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 83.6, y: 85, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 86, y: 83.9, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 88.5, y: 82.7, width: 3.6, height: 1.7, fill: accent)
                    Shape(kind: ellipse, x: 90.9, y: 81.7, width: 3.6, height: 1.7, fill: accent)
                    Shape(kind: ellipse, x: 93.4, y: 80.6, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 95.8, y: 79.6, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 98.3, y: 78.7, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 100.7, y: 77.9, width: 3.6, height: 2, fill: accent)
                    Shape(kind: ellipse, x: 103.2, y: 77, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 105.6, y: 76.3, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 108.1, y: 75.6, width: 3.6, height: 2.2, fill: accent)
                    Shape(kind: ellipse, x: 110.5, y: 75, width: 3.6, height: 2.2, fill: accent)
                    Shape(kind: ellipse, x: 113, y: 74.5, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 115.4, y: 74, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 117.8, y: 73.6, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 120.3, y: 73.2, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 122.7, y: 72.9, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 125.2, y: 72.7, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 127.6, y: 72.6, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 130.1, y: 72.5, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 132.5, y: 72.6, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 135, y: 72.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 137.4, y: 72.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 139.9, y: 73, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 142.3, y: 73.3, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 144.8, y: 73.7, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 147.2, y: 74.1, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 149.7, y: 74.6, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 152.1, y: 75.1, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 154.6, y: 75.8, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 157, y: 76.4, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 159.5, y: 77.2, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 161.9, y: 78, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 164.4, y: 78.9, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 166.8, y: 79.8, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 169.3, y: 80.7, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 171.7, y: 81.8, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 174.2, y: 82.8, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 176.6, y: 83.9, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 179, y: 85.1, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 181.5, y: 86.3, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 183.9, y: 87.5, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 186.4, y: 88.8, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 188.8, y: 90, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 191.3, y: 91.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 193.7, y: 92.7, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 196.2, y: 94, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 198.6, y: 95.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 201.1, y: 96.8, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 203.5, y: 98.2, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 206, y: 99.6, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 208.4, y: 101, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 210.9, y: 102.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 213.3, y: 103.8, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 215.8, y: 105.2, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 218.2, y: 106.6, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 220.7, y: 107.9, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 223.1, y: 109.3, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 225.6, y: 110.6, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 228, y: 111.9, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 230.5, y: 113.2, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 232.9, y: 114.4, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 235.4, y: 115.6, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 237.8, y: 116.8, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 240.2, y: 117.9, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 242.7, y: 119, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 245.1, y: 120, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 247.6, y: 121, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 250, y: 122, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 252.5, y: 122.9, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 254.9, y: 123.7, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 257.4, y: 124.5, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 259.8, y: 125.2, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 262.3, y: 125.8, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 264.7, y: 126.4, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 267.2, y: 127, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 269.6, y: 127.4, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 272.1, y: 127.8, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 274.5, y: 128.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 277, y: 128.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 279.4, y: 128.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 281.9, y: 128.7, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 284.3, y: 128.8, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 286.8, y: 128.8, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 289.2, y: 128.7, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 291.7, y: 128.5, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 294.1, y: 128.3, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 296.6, y: 128, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 299, y: 127.7, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 301.4, y: 127.2, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 303.9, y: 126.7, width: 3.6, height: 2.2, fill: accent)
                    Shape(kind: ellipse, x: 306.3, y: 126.2, width: 3.6, height: 2.2, fill: accent)
                    Shape(kind: ellipse, x: 308.8, y: 125.6, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 311.2, y: 124.9, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 313.7, y: 124.1, width: 3.6, height: 2, fill: accent)
                    Shape(kind: ellipse, x: 316.1, y: 123.3, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 318.6, y: 122.5, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 321, y: 121.6, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 323.5, y: 120.6, width: 3.6, height: 1.7, fill: accent)
                    Shape(kind: ellipse, x: 325.9, y: 119.6, width: 3.6, height: 1.7, fill: accent)
                    Shape(kind: ellipse, x: 328.4, y: 118.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 330.8, y: 117.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 333.3, y: 116.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 335.7, y: 115, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 338.2, y: 113.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 340.6, y: 112.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 343.1, y: 111.1, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 345.5, y: 109.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 348, y: 108.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 350.4, y: 107, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 352.9, y: 105.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 355.3, y: 104.1, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 357.8, y: 102.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 99.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 97.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 61.5, y: 96.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 64, y: 94.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 66.4, y: 93.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 68.9, y: 92.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 71.3, y: 90.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 73.8, y: 89.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 76.2, y: 88.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 78.7, y: 86.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 81.1, y: 85.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 83.6, y: 84.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 86, y: 83.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 88.5, y: 82.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 90.9, y: 81.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 93.4, y: 80.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 95.8, y: 79.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 98.3, y: 78.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 100.7, y: 77.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 103.2, y: 76.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 105.6, y: 76, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 108.1, y: 75.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 110.5, y: 74.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 113, y: 74.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 115.4, y: 73.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 117.8, y: 73.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 120.3, y: 73.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 122.7, y: 72.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 125.2, y: 72.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 127.6, y: 72.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 130.1, y: 72.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 132.5, y: 72.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 135, y: 72.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 137.4, y: 72.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 139.9, y: 73, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 142.3, y: 73.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 144.8, y: 73.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 147.2, y: 74.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 149.7, y: 74.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 152.1, y: 75.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 154.6, y: 75.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 157, y: 76.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 159.5, y: 77.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 161.9, y: 78.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 164.4, y: 79, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 166.8, y: 80, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 169.3, y: 81, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 171.7, y: 82, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 174.2, y: 83.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 176.6, y: 84.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 179, y: 85.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 181.5, y: 86.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 183.9, y: 87.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 186.4, y: 89, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 188.8, y: 90.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 191.3, y: 91.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 193.7, y: 93, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 196.2, y: 94.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 198.6, y: 95.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 201.1, y: 97.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 203.5, y: 98.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 206, y: 99.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 208.4, y: 101.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 210.9, y: 102.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 213.3, y: 104.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 215.8, y: 105.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 218.2, y: 106.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 220.7, y: 108.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 223.1, y: 109.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 225.6, y: 110.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 228, y: 112.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 230.5, y: 113.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 232.9, y: 114.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 235.4, y: 115.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 237.8, y: 117, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 240.2, y: 118.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 242.7, y: 119.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 245.1, y: 120.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 247.6, y: 121.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 250, y: 122.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 252.5, y: 123, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 254.9, y: 123.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 257.4, y: 124.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 259.8, y: 125.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 262.3, y: 125.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 264.7, y: 126.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 267.2, y: 127, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 269.6, y: 127.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 272.1, y: 127.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 274.5, y: 128.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 277, y: 128.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 279.4, y: 128.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 281.9, y: 128.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 284.3, y: 128.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 286.8, y: 128.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 289.2, y: 128.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 291.7, y: 128.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 294.1, y: 128.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 296.6, y: 127.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 299, y: 127.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 301.4, y: 127, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 303.9, y: 126.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 306.3, y: 125.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 308.8, y: 125.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 311.2, y: 124.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 313.7, y: 123.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 316.1, y: 122.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 318.6, y: 122, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 321, y: 121.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 323.5, y: 120.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 325.9, y: 119, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 328.4, y: 117.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 330.8, y: 116.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 333.3, y: 115.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 335.7, y: 114.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 338.2, y: 113.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 340.6, y: 111.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 343.1, y: 110.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 345.5, y: 109.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 348, y: 107.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 350.4, y: 106.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 352.9, y: 104.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 355.3, y: 103.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 357.8, y: 102.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                }
            }
        } else {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 100.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 99.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 61.5, y: 98.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 64, y: 96.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 65.8, y: 95.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 67.7, y: 94.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 69.5, y: 92.8, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 71.3, y: 91.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 73.2, y: 90.1, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 75, y: 88.8, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 77.5, y: 87.3, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 79.9, y: 85.9, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 82.4, y: 84.6, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 84.8, y: 83.3, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 87.2, y: 82, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 89.7, y: 80.7, width: 3.6, height: 1.7, fill: accent)
                    Shape(kind: ellipse, x: 92.1, y: 79.4, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 94.6, y: 78.3, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 97, y: 77.5, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 99.5, y: 77.1, width: 3.6, height: 2, fill: accent)
                    Shape(kind: ellipse, x: 101.9, y: 77.2, width: 3.6, height: 2, fill: accent)
                    Shape(kind: ellipse, x: 104.4, y: 77.6, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 106.8, y: 78.2, width: 3.6, height: 2.2, fill: accent)
                    Shape(kind: ellipse, x: 109.3, y: 78.8, width: 3.6, height: 2.2, fill: accent)
                    Shape(kind: ellipse, x: 111.7, y: 79, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 114.2, y: 78.6, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 116.6, y: 77.6, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 119.1, y: 76, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 120.9, y: 74.5, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 122.7, y: 72.8, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 124.6, y: 71.1, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 126.4, y: 69.7, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 128.9, y: 68.2, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 131.3, y: 67.5, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 133.8, y: 67.7, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 136.2, y: 68.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 138.7, y: 70.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 140.5, y: 71.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 142.3, y: 73.1, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 144.2, y: 74.4, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 146.6, y: 75.9, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 149.1, y: 77, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 151.5, y: 77.7, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 154, y: 78.2, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 156.4, y: 78.6, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 158.9, y: 79.1, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 161.3, y: 79.8, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 163.7, y: 80.6, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 166.2, y: 81.4, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 168.6, y: 82, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 171.1, y: 82.4, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 173.5, y: 82.5, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 176, y: 82.2, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 178.4, y: 81.8, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 180.9, y: 81.7, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 183.3, y: 81.9, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 185.8, y: 83, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 187.6, y: 84.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 189.5, y: 86.3, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 191.3, y: 88.6, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 193.1, y: 91.3, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 194.3, y: 93.2, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 195.6, y: 95.2, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 196.8, y: 97, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 198.6, y: 99.7, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 200.5, y: 101.9, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 202.3, y: 103.7, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 204.8, y: 105.2, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 207.2, y: 105.7, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 209.6, y: 105.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 212.1, y: 104.7, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 214.5, y: 104, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 217, y: 103.6, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 219.4, y: 103.8, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 221.9, y: 104.7, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 224.3, y: 106.1, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 226.2, y: 107.5, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 228, y: 109, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 229.8, y: 110.5, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 231.7, y: 111.9, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 233.5, y: 113.3, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 235.4, y: 114.5, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 237.8, y: 116, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 240.2, y: 117.4, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 242.7, y: 118.9, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 244.5, y: 120.2, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 246.4, y: 121.6, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 248.2, y: 123.1, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 250, y: 124.6, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 251.9, y: 126, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 253.7, y: 127.3, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 256.2, y: 128.6, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 258.6, y: 129.1, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 261.1, y: 128.9, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 263.5, y: 127.9, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 266, y: 126.5, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 267.8, y: 125.3, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 270.2, y: 123.8, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 272.7, y: 122.9, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 275.1, y: 122.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 277.6, y: 123.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 280, y: 124.6, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 281.9, y: 125.9, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 283.7, y: 127.4, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 285.5, y: 128.9, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 287.4, y: 130.2, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 289.8, y: 131.5, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 292.3, y: 132.1, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 294.7, y: 132, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 297.2, y: 131.2, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 299.6, y: 130.1, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 302.1, y: 128.8, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 304.5, y: 127.5, width: 3.6, height: 2.2, fill: accent)
                    Shape(kind: ellipse, x: 307, y: 126.3, width: 3.6, height: 2.2, fill: accent)
                    Shape(kind: ellipse, x: 309.4, y: 125.2, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 311.9, y: 124.3, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 314.3, y: 123.3, width: 3.6, height: 2, fill: accent)
                    Shape(kind: ellipse, x: 316.7, y: 122.3, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 319.2, y: 121.1, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 321.6, y: 119.8, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 324.1, y: 118.5, width: 3.6, height: 1.7, fill: accent)
                    Shape(kind: ellipse, x: 326.5, y: 117.2, width: 3.6, height: 1.7, fill: accent)
                    Shape(kind: ellipse, x: 329, y: 116.1, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 331.4, y: 115.3, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 333.9, y: 114.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 336.3, y: 114.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 338.8, y: 114, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 341.2, y: 113.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 343.7, y: 112.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 346.1, y: 111.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 348.6, y: 110, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 350.4, y: 108.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 352.2, y: 107, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 354.1, y: 105.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 355.9, y: 103.9, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 357.8, y: 102.6, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 99.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 98.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 61.5, y: 97.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 64, y: 96.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 65.8, y: 94.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 67.7, y: 93.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 69.5, y: 92.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 71.3, y: 90.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 73.2, y: 89.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 75, y: 88.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 77.5, y: 86.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 79.9, y: 85.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 82.4, y: 84, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 84.8, y: 82.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 87.2, y: 81.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 89.7, y: 80.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 92.1, y: 78.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 94.6, y: 77.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 97, y: 77.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 99.5, y: 76.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 101.9, y: 76.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 104.4, y: 77.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 106.8, y: 77.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 109.3, y: 78.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 111.7, y: 78.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 114.2, y: 78.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 116.6, y: 77.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 119.1, y: 75.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 120.9, y: 74.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 122.7, y: 72.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 124.6, y: 71, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 126.4, y: 69.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 128.9, y: 68.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 131.3, y: 67.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 133.8, y: 67.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 136.2, y: 68.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 138.7, y: 70.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 140.5, y: 71.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 142.3, y: 73.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 144.2, y: 74.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 146.6, y: 76, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 149.1, y: 77.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 151.5, y: 77.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 154, y: 78.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 156.4, y: 78.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 158.9, y: 79.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 161.3, y: 79.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 163.7, y: 80.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 166.2, y: 81.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 168.6, y: 82.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 171.1, y: 82.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 173.5, y: 82.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 176, y: 82.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 178.4, y: 82.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 180.9, y: 81.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 183.3, y: 82.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 185.8, y: 83.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 187.6, y: 84.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 189.5, y: 86.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 191.3, y: 88.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 193.1, y: 91.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 194.3, y: 93.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 195.6, y: 95.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 196.8, y: 97.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 198.6, y: 100, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 200.5, y: 102.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 202.3, y: 104, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 204.8, y: 105.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 207.2, y: 106, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 209.6, y: 105.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 212.1, y: 105, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 214.5, y: 104.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 217, y: 103.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 219.4, y: 104.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 221.9, y: 105, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 224.3, y: 106.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 226.2, y: 107.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 228, y: 109.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 229.8, y: 110.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 231.7, y: 112.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 233.5, y: 113.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 235.4, y: 114.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 237.8, y: 116.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 240.2, y: 117.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 242.7, y: 119.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 244.5, y: 120.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 246.4, y: 121.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 248.2, y: 123.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 250, y: 124.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 251.9, y: 126.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 253.7, y: 127.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 256.2, y: 128.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 258.6, y: 129.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 261.1, y: 129, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 263.5, y: 128, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 266, y: 126.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 267.8, y: 125.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 270.2, y: 123.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 272.7, y: 122.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 275.1, y: 122.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 277.6, y: 123.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 280, y: 124.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 281.9, y: 125.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 283.7, y: 127.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 285.5, y: 128.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 287.4, y: 130.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 289.8, y: 131.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 292.3, y: 131.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 294.7, y: 131.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 297.2, y: 131, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 299.6, y: 129.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 302.1, y: 128.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 304.5, y: 127.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 307, y: 126, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 309.4, y: 124.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 311.9, y: 123.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 314.3, y: 122.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 316.7, y: 121.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 319.2, y: 120.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 321.6, y: 119.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 324.1, y: 118, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 326.5, y: 116.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 329, y: 115.5, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 331.4, y: 114.7, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 333.9, y: 114.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 336.3, y: 113.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 338.8, y: 113.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 341.2, y: 112.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 343.7, y: 112.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 346.1, y: 110.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 348.6, y: 109.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 350.4, y: 107.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 352.2, y: 106.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 354.1, y: 104.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 355.9, y: 103.3, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 357.8, y: 102, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                }
            }
        }
    }
}

/// Fine stroke tier (2.5 - 5.5 px).
#[component]
fn onboarding_stroke_sm(tapered: bool, smoothed: bool) -> impl View {
    ui! {
        if smoothed {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 99.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 98.3, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 61.5, y: 96.9, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 64, y: 95.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 66.4, y: 94, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 68.9, y: 92.6, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 71.3, y: 91.1, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 73.8, y: 89.7, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 76.2, y: 88.4, width: 3.6, height: 2.2, fill: accent)
                    Shape(kind: ellipse, x: 78.7, y: 87, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 81.1, y: 85.8, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 83.6, y: 84.5, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 86, y: 83.3, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 88.5, y: 82.1, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 90.9, y: 81, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 93.4, y: 80, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 95.8, y: 79, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 98.3, y: 78, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 100.7, y: 77.1, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 103.2, y: 76.3, width: 3.6, height: 3.5, fill: accent)
                    Shape(kind: ellipse, x: 105.6, y: 75.6, width: 3.6, height: 3.6, fill: accent)
                    Shape(kind: ellipse, x: 108, y: 74.8, width: 3.7, height: 3.7, fill: accent)
                    Shape(kind: ellipse, x: 110.4, y: 74.2, width: 3.8, height: 3.8, fill: accent)
                    Shape(kind: ellipse, x: 112.8, y: 73.6, width: 3.9, height: 3.9, fill: accent)
                    Shape(kind: ellipse, x: 115.2, y: 73.1, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 117.6, y: 72.7, width: 4.1, height: 4.1, fill: accent)
                    Shape(kind: ellipse, x: 120, y: 72.3, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 122.4, y: 72.1, width: 4.3, height: 4.3, fill: accent)
                    Shape(kind: ellipse, x: 124.8, y: 71.8, width: 4.4, height: 4.4, fill: accent)
                    Shape(kind: ellipse, x: 127.2, y: 71.7, width: 4.5, height: 4.5, fill: accent)
                    Shape(kind: ellipse, x: 129.6, y: 71.6, width: 4.5, height: 4.5, fill: accent)
                    Shape(kind: ellipse, x: 132, y: 71.6, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 134.4, y: 71.7, width: 4.7, height: 4.7, fill: accent)
                    Shape(kind: ellipse, x: 137.5, y: 71.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 140.5, y: 72.1, width: 4.9, height: 4.9, fill: accent)
                    Shape(kind: ellipse, x: 143.5, y: 72.5, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 146.5, y: 73, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 149.5, y: 73.7, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 152.6, y: 74.4, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 155.6, y: 75.2, width: 5.3, height: 5.3, fill: accent)
                    Shape(kind: ellipse, x: 158.6, y: 76.1, width: 5.3, height: 5.3, fill: accent)
                    Shape(kind: ellipse, x: 161.6, y: 77.1, width: 5.4, height: 5.4, fill: accent)
                    Shape(kind: ellipse, x: 164.7, y: 78.2, width: 5.4, height: 5.4, fill: accent)
                    Shape(kind: ellipse, x: 167.7, y: 79.4, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 170.7, y: 80.6, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 173.8, y: 81.9, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 176.8, y: 83.3, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 179.9, y: 84.8, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 182.9, y: 86.3, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 185.9, y: 87.9, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 189, y: 89.5, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 192, y: 91.2, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 195.1, y: 92.9, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 198.2, y: 94.6, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 201.2, y: 96.3, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 204.3, y: 98, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 207.3, y: 99.8, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 210.4, y: 101.6, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 213.4, y: 103.3, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 216.5, y: 105, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 219.6, y: 106.7, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 222.7, y: 108.4, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 225.7, y: 110.1, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 228.8, y: 111.7, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 231.9, y: 113.2, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 235, y: 114.7, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 238, y: 116.2, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 241.1, y: 117.6, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 244.2, y: 118.9, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 247.3, y: 120.1, width: 5.4, height: 5.4, fill: accent)
                    Shape(kind: ellipse, x: 250.4, y: 121.3, width: 5.4, height: 5.4, fill: accent)
                    Shape(kind: ellipse, x: 253.5, y: 122.4, width: 5.3, height: 5.3, fill: accent)
                    Shape(kind: ellipse, x: 256.6, y: 123.4, width: 5.3, height: 5.3, fill: accent)
                    Shape(kind: ellipse, x: 259.6, y: 124.3, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 262.7, y: 125.1, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 265.8, y: 125.8, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 268.9, y: 126.4, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 272, y: 126.9, width: 4.9, height: 4.9, fill: accent)
                    Shape(kind: ellipse, x: 275.1, y: 127.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 278.2, y: 127.6, width: 4.7, height: 4.7, fill: accent)
                    Shape(kind: ellipse, x: 280.7, y: 127.8, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 283.2, y: 127.8, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 285.7, y: 127.9, width: 4.5, height: 4.5, fill: accent)
                    Shape(kind: ellipse, x: 288.2, y: 127.8, width: 4.4, height: 4.4, fill: accent)
                    Shape(kind: ellipse, x: 290.7, y: 127.7, width: 4.3, height: 4.3, fill: accent)
                    Shape(kind: ellipse, x: 293.2, y: 127.5, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 295.7, y: 127.2, width: 4.1, height: 4.1, fill: accent)
                    Shape(kind: ellipse, x: 298.2, y: 126.9, width: 4.1, height: 4.1, fill: accent)
                    Shape(kind: ellipse, x: 300.7, y: 126.5, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 303.2, y: 126.1, width: 3.9, height: 3.9, fill: accent)
                    Shape(kind: ellipse, x: 305.7, y: 125.6, width: 3.8, height: 3.8, fill: accent)
                    Shape(kind: ellipse, x: 308.1, y: 125, width: 3.7, height: 3.7, fill: accent)
                    Shape(kind: ellipse, x: 310.6, y: 124.3, width: 3.6, height: 3.6, fill: accent)
                    Shape(kind: ellipse, x: 313.1, y: 123.6, width: 3.6, height: 3.5, fill: accent)
                    Shape(kind: ellipse, x: 315.5, y: 122.9, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 318, y: 122, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 320.4, y: 121.2, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 322.9, y: 120.2, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 325.3, y: 119.3, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 327.8, y: 118.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 330.2, y: 117.2, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 332.7, y: 116, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 335.1, y: 114.9, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 337.6, y: 113.7, width: 3.6, height: 2.2, fill: accent)
                    Shape(kind: ellipse, x: 340, y: 112.5, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 342.5, y: 111.2, width: 3.6, height: 2, fill: accent)
                    Shape(kind: ellipse, x: 344.9, y: 110, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 347.3, y: 108.7, width: 3.6, height: 1.7, fill: accent)
                    Shape(kind: ellipse, x: 349.8, y: 107.3, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 352.2, y: 105.9, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 354.7, y: 104.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 357.1, y: 103, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 359.6, y: 101.6, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 53.6, y: 99.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 56, y: 98.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 58.5, y: 96.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 60.9, y: 95.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 63.4, y: 93.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 65.8, y: 92.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 68.3, y: 91.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 70.7, y: 89.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 73.2, y: 88.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 75.6, y: 87.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 78.1, y: 85.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 80.5, y: 84.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 83, y: 83.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 85.4, y: 82.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 87.9, y: 81.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 90.3, y: 80.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 92.8, y: 79.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 95.2, y: 78.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 97.7, y: 77.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 100.1, y: 76.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 102.6, y: 75.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 105, y: 75, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 107.5, y: 74.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 109.9, y: 73.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 112.4, y: 73.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 115.4, y: 72.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 118.5, y: 72.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 121.5, y: 71.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 124.6, y: 71.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 127.7, y: 71.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 130.7, y: 71.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 133.8, y: 71.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 136.8, y: 71.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 139.9, y: 72.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 143, y: 72.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 146, y: 73, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 148.5, y: 73.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 150.9, y: 74.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 153.4, y: 74.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 155.8, y: 75.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 158.3, y: 76.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 160.7, y: 77, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 163.1, y: 77.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 165.6, y: 78.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 168, y: 79.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 170.5, y: 80.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 172.9, y: 81.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 175.4, y: 82.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 177.8, y: 84, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 180.3, y: 85.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 182.7, y: 86.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 185.2, y: 87.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 187.6, y: 89, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 190.1, y: 90.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 192.5, y: 91.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 195, y: 93, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 197.4, y: 94.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 199.9, y: 95.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 202.3, y: 97.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 204.8, y: 98.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 207.2, y: 100, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 209.7, y: 101.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 212.1, y: 102.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 214.6, y: 104.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 217, y: 105.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 219.5, y: 106.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 221.9, y: 108.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 224.3, y: 109.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 226.8, y: 110.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 229.2, y: 112.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 231.7, y: 113.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 234.1, y: 114.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 236.6, y: 115.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 239, y: 116.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 241.5, y: 118, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 243.9, y: 119, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 246.4, y: 120, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 248.8, y: 120.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 251.3, y: 121.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 253.7, y: 122.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 256.2, y: 123.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 258.6, y: 124.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 261.1, y: 124.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 263.5, y: 125.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 266, y: 125.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 269, y: 126.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 272.1, y: 126.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 275.1, y: 127.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 278.2, y: 127.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 281.3, y: 127.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 284.3, y: 127.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 287.4, y: 127.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 290.4, y: 127.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 293.5, y: 127.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 296.6, y: 126.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 299.6, y: 126.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 302.1, y: 125.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 304.5, y: 125.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 307, y: 124.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 309.4, y: 123.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 311.9, y: 123.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 314.3, y: 122.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 316.8, y: 121.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 319.2, y: 120.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 321.7, y: 119.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 324.1, y: 118.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 326.6, y: 117.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 329, y: 116.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 331.4, y: 115.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 333.9, y: 114, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 336.3, y: 112.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 338.8, y: 111.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 341.2, y: 110.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 343.7, y: 108.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 346.1, y: 107.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 348.6, y: 106.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 351, y: 104.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 353.5, y: 103.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 355.9, y: 101.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 358.4, y: 100.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 359.6, y: 99.6, width: 4.8, height: 4.8, fill: accent)
                }
            }
        } else {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 100.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 99.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 61.5, y: 98.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 64, y: 96.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 65.8, y: 95.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 67.7, y: 94.1, width: 3.6, height: 1.7, fill: accent)
                    Shape(kind: ellipse, x: 69.5, y: 92.7, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 71.3, y: 91.2, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 73.2, y: 89.8, width: 3.6, height: 2, fill: accent)
                    Shape(kind: ellipse, x: 75, y: 88.5, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 77.5, y: 86.9, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 79.9, y: 85.5, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 82.4, y: 84.1, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 84.8, y: 82.8, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 87.2, y: 81.4, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 89.7, y: 80.1, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 92.1, y: 78.8, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 94.6, y: 77.7, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 97, y: 76.8, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 99.5, y: 76.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 101.9, y: 76.5, width: 3.6, height: 3.5, fill: accent)
                    Shape(kind: ellipse, x: 104.4, y: 76.9, width: 3.6, height: 3.6, fill: accent)
                    Shape(kind: ellipse, x: 106.8, y: 77.5, width: 3.7, height: 3.7, fill: accent)
                    Shape(kind: ellipse, x: 109.2, y: 78, width: 3.8, height: 3.8, fill: accent)
                    Shape(kind: ellipse, x: 111.6, y: 78.2, width: 3.9, height: 3.9, fill: accent)
                    Shape(kind: ellipse, x: 114, y: 77.8, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 116.4, y: 76.8, width: 4.1, height: 4.1, fill: accent)
                    Shape(kind: ellipse, x: 118.8, y: 75.1, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 120.6, y: 73.6, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 122.4, y: 71.9, width: 4.3, height: 4.3, fill: accent)
                    Shape(kind: ellipse, x: 124.2, y: 70.2, width: 4.4, height: 4.4, fill: accent)
                    Shape(kind: ellipse, x: 126, y: 68.8, width: 4.4, height: 4.4, fill: accent)
                    Shape(kind: ellipse, x: 128.4, y: 67.3, width: 4.5, height: 4.5, fill: accent)
                    Shape(kind: ellipse, x: 130.8, y: 66.6, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 133.2, y: 66.8, width: 4.7, height: 4.7, fill: accent)
                    Shape(kind: ellipse, x: 135.6, y: 67.7, width: 4.7, height: 4.7, fill: accent)
                    Shape(kind: ellipse, x: 138.1, y: 69.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 140.5, y: 71.1, width: 4.9, height: 4.9, fill: accent)
                    Shape(kind: ellipse, x: 142.9, y: 73, width: 4.9, height: 4.9, fill: accent)
                    Shape(kind: ellipse, x: 145.3, y: 74.5, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 147.7, y: 75.7, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 150.7, y: 76.6, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 153.8, y: 77.2, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 156.8, y: 77.8, width: 5.3, height: 5.3, fill: accent)
                    Shape(kind: ellipse, x: 159.8, y: 78.5, width: 5.3, height: 5.3, fill: accent)
                    Shape(kind: ellipse, x: 162.8, y: 79.4, width: 5.4, height: 5.4, fill: accent)
                    Shape(kind: ellipse, x: 165.9, y: 80.4, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 168.9, y: 81.1, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 172, y: 81.3, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 175, y: 81.1, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 178, y: 80.6, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 181.1, y: 80.5, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 184.1, y: 81.5, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 186.6, y: 83.2, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 189, y: 85.8, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 190.8, y: 88.3, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 192.7, y: 91.1, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 194.5, y: 94, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 196.3, y: 96.8, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 198.2, y: 99.3, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 200.6, y: 102, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 203.7, y: 104, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 206.7, y: 104.5, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 209.8, y: 103.9, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 212.8, y: 103, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 215.9, y: 102.4, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 219, y: 102.8, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 222, y: 104.2, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 225.1, y: 106.3, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 227.6, y: 108.3, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 230, y: 110.3, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 232.5, y: 112.1, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 235, y: 113.7, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 238, y: 115.5, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 241.1, y: 117.4, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 243.6, y: 119.1, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 246, y: 120.9, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 248.5, y: 123, width: 5.4, height: 5.4, fill: accent)
                    Shape(kind: ellipse, x: 251, y: 124.9, width: 5.4, height: 5.4, fill: accent)
                    Shape(kind: ellipse, x: 253.5, y: 126.6, width: 5.3, height: 5.3, fill: accent)
                    Shape(kind: ellipse, x: 256.6, y: 127.8, width: 5.3, height: 5.3, fill: accent)
                    Shape(kind: ellipse, x: 259.6, y: 127.9, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 262.7, y: 126.9, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 265.2, y: 125.4, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 267.7, y: 123.9, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 270.2, y: 122.5, width: 4.9, height: 4.9, fill: accent)
                    Shape(kind: ellipse, x: 272.7, y: 121.7, width: 4.9, height: 4.9, fill: accent)
                    Shape(kind: ellipse, x: 275.8, y: 121.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 278.2, y: 122.8, width: 4.7, height: 4.7, fill: accent)
                    Shape(kind: ellipse, x: 280.7, y: 124.5, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 283.2, y: 126.5, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 285.7, y: 128.4, width: 4.5, height: 4.5, fill: accent)
                    Shape(kind: ellipse, x: 288.2, y: 130, width: 4.4, height: 4.4, fill: accent)
                    Shape(kind: ellipse, x: 290.7, y: 131, width: 4.3, height: 4.3, fill: accent)
                    Shape(kind: ellipse, x: 293.2, y: 131.2, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 295.7, y: 130.8, width: 4.1, height: 4.1, fill: accent)
                    Shape(kind: ellipse, x: 298.2, y: 129.9, width: 4.1, height: 4.1, fill: accent)
                    Shape(kind: ellipse, x: 300.7, y: 128.6, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 303.2, y: 127.3, width: 3.9, height: 3.9, fill: accent)
                    Shape(kind: ellipse, x: 305.7, y: 126.1, width: 3.8, height: 3.8, fill: accent)
                    Shape(kind: ellipse, x: 308.1, y: 125, width: 3.7, height: 3.7, fill: accent)
                    Shape(kind: ellipse, x: 310.6, y: 124, width: 3.6, height: 3.6, fill: accent)
                    Shape(kind: ellipse, x: 313.1, y: 123.1, width: 3.6, height: 3.5, fill: accent)
                    Shape(kind: ellipse, x: 315.5, y: 122.1, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 318, y: 121.1, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 320.4, y: 119.8, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 322.9, y: 118.5, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 325.3, y: 117.2, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 327.8, y: 116.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 330.2, y: 115.2, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 332.7, y: 114.5, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 335.1, y: 114.1, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 337.6, y: 113.9, width: 3.6, height: 2.2, fill: accent)
                    Shape(kind: ellipse, x: 340, y: 113.5, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 342.5, y: 113, width: 3.6, height: 2, fill: accent)
                    Shape(kind: ellipse, x: 344.9, y: 112.1, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 347.3, y: 110.8, width: 3.6, height: 1.7, fill: accent)
                    Shape(kind: ellipse, x: 349.2, y: 109.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 351, y: 108, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 352.9, y: 106.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 354.7, y: 104.9, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 356.5, y: 103.5, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 358.4, y: 102.1, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 53.6, y: 99.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 56, y: 98.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 58.5, y: 97.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 60.9, y: 96.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 63.4, y: 95.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 65.8, y: 93.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 68.3, y: 91.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 70.7, y: 89.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 73.2, y: 88, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 75.6, y: 86.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 78.1, y: 84.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 80.5, y: 83.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 83, y: 82.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 85.4, y: 81.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 87.9, y: 79.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 90.3, y: 78.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 92.8, y: 77.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 95.2, y: 76.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 97.7, y: 75.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 100.7, y: 75.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 103.8, y: 76.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 106.2, y: 76.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 108.7, y: 77.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 111.7, y: 77.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 114.8, y: 77, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 117.2, y: 75.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 119.7, y: 73.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 122.1, y: 71.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 124.6, y: 69.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 127, y: 67.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 129.5, y: 66.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 132.5, y: 66.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 135, y: 67.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 137.4, y: 68.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 139.9, y: 70.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 142.3, y: 72.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 144.8, y: 74.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 147.2, y: 75.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 149.7, y: 76.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 152.1, y: 77.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 155.2, y: 77.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 158.3, y: 78.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 160.7, y: 78.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 163.1, y: 79.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 165.6, y: 80.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 168, y: 81.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 171.1, y: 81.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 174.2, y: 81.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 177.2, y: 81.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 180.3, y: 80.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 183.3, y: 81.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 185.8, y: 82.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 188.2, y: 84.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 190.1, y: 87.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 191.9, y: 89.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 193.7, y: 92.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 195.6, y: 95.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 197.4, y: 98.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 199.3, y: 100.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 201.1, y: 102.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 203.5, y: 104.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 206, y: 104.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 209, y: 104.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 211.5, y: 104, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 213.9, y: 103.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 217, y: 102.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 220.1, y: 103.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 222.5, y: 104.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 225, y: 106.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 227.4, y: 108.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 229.9, y: 110.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 232.3, y: 112.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 234.8, y: 113.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 237.2, y: 115.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 239.6, y: 116.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 242.1, y: 118.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 244.5, y: 119.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 247, y: 121.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 249.4, y: 123.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 251.9, y: 125.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 254.3, y: 127.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 256.8, y: 128.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 259.8, y: 128.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 262.3, y: 127.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 264.7, y: 126, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 267.2, y: 124.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 269.6, y: 122.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 272.1, y: 121.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 275.1, y: 121.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 277.6, y: 122.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 280, y: 124, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 282.5, y: 125.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 284.9, y: 127.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 287.4, y: 129.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 289.8, y: 130.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 292.9, y: 130.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 296, y: 130.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 298.4, y: 129.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 300.8, y: 127.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 303.3, y: 126.5, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 305.7, y: 125.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 308.2, y: 124.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 310.6, y: 123.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 313.1, y: 122.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 315.5, y: 121.1, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 318, y: 120, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 320.4, y: 118.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 322.9, y: 117.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 325.3, y: 116, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 327.8, y: 114.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 330.2, y: 113.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 332.7, y: 113.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 335.7, y: 112.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 338.8, y: 112.3, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 341.2, y: 111.8, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 343.7, y: 110.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 346.1, y: 109.6, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 348.6, y: 107.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 351, y: 105.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 353.5, y: 103.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 355.9, y: 101.9, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 358.4, y: 100.2, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 359.6, y: 99.6, width: 4.8, height: 4.8, fill: accent)
                }
            }
        }
    }
}

/// Medium stroke tier (5.5 - 12 px).
#[component]
fn onboarding_stroke_md(tapered: bool, smoothed: bool) -> impl View {
    ui! {
        if smoothed {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 99.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 98.1, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 61.5, y: 96.5, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 64, y: 94.9, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 66.4, y: 93.4, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 68.9, y: 91.9, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 71.3, y: 90.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 73.7, y: 88.9, width: 3.7, height: 3.7, fill: accent)
                    Shape(kind: ellipse, x: 76.1, y: 87.5, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 78.4, y: 86.1, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 80.7, y: 84.8, width: 4.4, height: 4.4, fill: accent)
                    Shape(kind: ellipse, x: 83, y: 83.5, width: 4.7, height: 4.7, fill: accent)
                    Shape(kind: ellipse, x: 85.4, y: 82.2, width: 4.9, height: 4.9, fill: accent)
                    Shape(kind: ellipse, x: 87.7, y: 81, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 90.6, y: 79.6, width: 5.4, height: 5.4, fill: accent)
                    Shape(kind: ellipse, x: 93.6, y: 78.2, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 96.5, y: 77, width: 5.9, height: 5.9, fill: accent)
                    Shape(kind: ellipse, x: 99.4, y: 75.8, width: 6.1, height: 6.1, fill: accent)
                    Shape(kind: ellipse, x: 103, y: 74.5, width: 6.4, height: 6.4, fill: accent)
                    Shape(kind: ellipse, x: 106.5, y: 73.4, width: 6.7, height: 6.7, fill: accent)
                    Shape(kind: ellipse, x: 110, y: 72.4, width: 7, height: 7, fill: accent)
                    Shape(kind: ellipse, x: 114.2, y: 71.4, width: 7.3, height: 7.3, fill: accent)
                    Shape(kind: ellipse, x: 118.3, y: 70.7, width: 7.5, height: 7.5, fill: accent)
                    Shape(kind: ellipse, x: 122.5, y: 70.2, width: 7.8, height: 7.8, fill: accent)
                    Shape(kind: ellipse, x: 126.6, y: 69.8, width: 8.1, height: 8.1, fill: accent)
                    Shape(kind: ellipse, x: 131.4, y: 69.8, width: 8.4, height: 8.4, fill: accent)
                    Shape(kind: ellipse, x: 136.1, y: 70, width: 8.6, height: 8.6, fill: accent)
                    Shape(kind: ellipse, x: 140.9, y: 70.5, width: 8.9, height: 8.9, fill: accent)
                    Shape(kind: ellipse, x: 145.7, y: 71.3, width: 9.1, height: 9.1, fill: accent)
                    Shape(kind: ellipse, x: 150.5, y: 72.3, width: 9.3, height: 9.3, fill: accent)
                    Shape(kind: ellipse, x: 155.3, y: 73.6, width: 9.5, height: 9.5, fill: accent)
                    Shape(kind: ellipse, x: 160.1, y: 75.2, width: 9.7, height: 9.7, fill: accent)
                    Shape(kind: ellipse, x: 164.9, y: 77, width: 9.8, height: 9.8, fill: accent)
                    Shape(kind: ellipse, x: 169.8, y: 78.9, width: 9.9, height: 9.9, fill: accent)
                    Shape(kind: ellipse, x: 174.6, y: 81.1, width: 10.1, height: 10.1, fill: accent)
                    Shape(kind: ellipse, x: 179.4, y: 83.5, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 184.3, y: 85.9, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 189.2, y: 88.5, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 194, y: 91.2, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 198.9, y: 94, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 203.8, y: 96.8, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 208.7, y: 99.6, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 213.6, y: 102.4, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 218.5, y: 105.1, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 223.5, y: 107.8, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 228.4, y: 110.4, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 233.3, y: 112.8, width: 10.1, height: 10.1, fill: accent)
                    Shape(kind: ellipse, x: 238.3, y: 115.1, width: 9.9, height: 9.9, fill: accent)
                    Shape(kind: ellipse, x: 243.3, y: 117.2, width: 9.8, height: 9.8, fill: accent)
                    Shape(kind: ellipse, x: 248.2, y: 119.2, width: 9.7, height: 9.7, fill: accent)
                    Shape(kind: ellipse, x: 253.2, y: 120.9, width: 9.5, height: 9.5, fill: accent)
                    Shape(kind: ellipse, x: 258.2, y: 122.4, width: 9.3, height: 9.3, fill: accent)
                    Shape(kind: ellipse, x: 263.2, y: 123.6, width: 9.1, height: 9.1, fill: accent)
                    Shape(kind: ellipse, x: 268.2, y: 124.7, width: 8.9, height: 8.9, fill: accent)
                    Shape(kind: ellipse, x: 273.2, y: 125.4, width: 8.6, height: 8.6, fill: accent)
                    Shape(kind: ellipse, x: 278.3, y: 125.9, width: 8.4, height: 8.4, fill: accent)
                    Shape(kind: ellipse, x: 282.7, y: 126.1, width: 8.1, height: 8.1, fill: accent)
                    Shape(kind: ellipse, x: 287.1, y: 126, width: 7.9, height: 7.9, fill: accent)
                    Shape(kind: ellipse, x: 291.5, y: 125.8, width: 7.6, height: 7.6, fill: accent)
                    Shape(kind: ellipse, x: 295.9, y: 125.4, width: 7.3, height: 7.3, fill: accent)
                    Shape(kind: ellipse, x: 299.7, y: 124.9, width: 7.1, height: 7.1, fill: accent)
                    Shape(kind: ellipse, x: 303.5, y: 124.2, width: 6.8, height: 6.8, fill: accent)
                    Shape(kind: ellipse, x: 307.3, y: 123.4, width: 6.5, height: 6.5, fill: accent)
                    Shape(kind: ellipse, x: 311.1, y: 122.4, width: 6.2, height: 6.2, fill: accent)
                    Shape(kind: ellipse, x: 314.3, y: 121.5, width: 6, height: 6, fill: accent)
                    Shape(kind: ellipse, x: 317.5, y: 120.5, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 320.7, y: 119.5, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 323.9, y: 118.3, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 326.4, y: 117.4, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 329, y: 116.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 331.6, y: 115.3, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 334.1, y: 114.2, width: 4.3, height: 4.3, fill: accent)
                    Shape(kind: ellipse, x: 336.7, y: 113.1, width: 4.1, height: 4.1, fill: accent)
                    Shape(kind: ellipse, x: 339.3, y: 112, width: 3.8, height: 3.8, fill: accent)
                    Shape(kind: ellipse, x: 341.8, y: 110.8, width: 3.6, height: 3.6, fill: accent)
                    Shape(kind: ellipse, x: 344.3, y: 109.6, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 346.7, y: 108.3, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 349.2, y: 107.1, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 351.6, y: 105.8, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 354.1, y: 104.6, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 356.5, y: 103.3, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 359, y: 101.9, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 51.6, y: 97.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 55.9, y: 95.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 60.2, y: 92.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 64.5, y: 90.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 68.7, y: 87.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 73, y: 85.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 77.3, y: 83.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 81.6, y: 81.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 85.9, y: 79.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 90.2, y: 77.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 94.4, y: 75.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 99.3, y: 74.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 104.2, y: 72.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 109.1, y: 71.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 114, y: 70.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 118.9, y: 69.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 123.8, y: 69.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 128.7, y: 69.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 133.6, y: 69.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 138.5, y: 70.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 143.4, y: 70.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 148.3, y: 72, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 153.2, y: 73.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 158.1, y: 74.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 163, y: 76.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 167.3, y: 78.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 171.6, y: 80.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 175.8, y: 82, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 180.1, y: 84.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 184.4, y: 86.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 188.7, y: 88.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 193, y: 91, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 197.3, y: 93.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 201.5, y: 95.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 205.8, y: 98.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 210.1, y: 100.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 214.4, y: 103.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 218.7, y: 105.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 223, y: 107.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 227.2, y: 110.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 231.5, y: 112.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 235.8, y: 114.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 240.1, y: 116.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 244.4, y: 118, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 248.7, y: 119.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 253.6, y: 121.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 258.5, y: 122.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 263.4, y: 123.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 268.2, y: 124.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 273.1, y: 125.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 278, y: 125.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 282.9, y: 125.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 287.8, y: 125.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 292.7, y: 125, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 297.6, y: 124.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 302.5, y: 123.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 307.4, y: 121.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 312.3, y: 120.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 317.2, y: 118.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 321.5, y: 116.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 325.8, y: 114.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 330.1, y: 112.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 334.3, y: 110.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 338.6, y: 108.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 342.9, y: 106.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 347.2, y: 103.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 351.5, y: 101.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 355.8, y: 98.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 357.6, y: 97.6, width: 8.8, height: 8.8, fill: accent)
                }
            }
        } else {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 100.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 99.2, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 61.5, y: 97.8, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 64, y: 96.2, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 65.8, y: 94.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 67.7, y: 93.4, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 69.5, y: 92, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 71.3, y: 90.5, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 73.2, y: 89, width: 3.6, height: 3.6, fill: accent)
                    Shape(kind: ellipse, x: 74.9, y: 87.7, width: 3.8, height: 3.8, fill: accent)
                    Shape(kind: ellipse, x: 77.2, y: 86, width: 4.1, height: 4.1, fill: accent)
                    Shape(kind: ellipse, x: 79.5, y: 84.5, width: 4.3, height: 4.3, fill: accent)
                    Shape(kind: ellipse, x: 81.9, y: 83.1, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 84.2, y: 81.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 86.5, y: 80.3, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 88.9, y: 78.9, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 91.8, y: 77.3, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 94.7, y: 75.9, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 97.7, y: 75.2, width: 6, height: 6, fill: accent)
                    Shape(kind: ellipse, x: 101.2, y: 75.2, width: 6.3, height: 6.3, fill: accent)
                    Shape(kind: ellipse, x: 104.7, y: 75.9, width: 6.6, height: 6.6, fill: accent)
                    Shape(kind: ellipse, x: 108.3, y: 76.6, width: 6.8, height: 6.8, fill: accent)
                    Shape(kind: ellipse, x: 112.4, y: 76.2, width: 7.1, height: 7.1, fill: accent)
                    Shape(kind: ellipse, x: 116, y: 74.4, width: 7.4, height: 7.4, fill: accent)
                    Shape(kind: ellipse, x: 119.5, y: 71.3, width: 7.6, height: 7.6, fill: accent)
                    Shape(kind: ellipse, x: 122.5, y: 68.5, width: 7.8, height: 7.8, fill: accent)
                    Shape(kind: ellipse, x: 126, y: 65.8, width: 8, height: 8, fill: accent)
                    Shape(kind: ellipse, x: 130.2, y: 64.7, width: 8.3, height: 8.3, fill: accent)
                    Shape(kind: ellipse, x: 134.4, y: 66.2, width: 8.5, height: 8.5, fill: accent)
                    Shape(kind: ellipse, x: 138.5, y: 69.2, width: 8.7, height: 8.7, fill: accent)
                    Shape(kind: ellipse, x: 142.7, y: 72.2, width: 8.9, height: 8.9, fill: accent)
                    Shape(kind: ellipse, x: 147.5, y: 74.3, width: 9.2, height: 9.2, fill: accent)
                    Shape(kind: ellipse, x: 152.3, y: 75.2, width: 9.4, height: 9.4, fill: accent)
                    Shape(kind: ellipse, x: 157.1, y: 76.2, width: 9.6, height: 9.6, fill: accent)
                    Shape(kind: ellipse, x: 161.9, y: 77.7, width: 9.7, height: 9.7, fill: accent)
                    Shape(kind: ellipse, x: 167.3, y: 79, width: 9.9, height: 9.9, fill: accent)
                    Shape(kind: ellipse, x: 172.8, y: 78.8, width: 10, height: 10, fill: accent)
                    Shape(kind: ellipse, x: 178.2, y: 78.3, width: 10.1, height: 10.1, fill: accent)
                    Shape(kind: ellipse, x: 183.7, y: 80.4, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 187.3, y: 84.4, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 190.4, y: 88.8, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 193.4, y: 93.6, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 197.1, y: 98.5, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 202, y: 101.9, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 207.5, y: 101.6, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 213, y: 100.2, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 218.5, y: 101.2, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 223.5, y: 104.5, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 227.8, y: 108, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 232.7, y: 111.5, width: 10.1, height: 10.1, fill: accent)
                    Shape(kind: ellipse, x: 237.7, y: 114.4, width: 10, height: 10, fill: accent)
                    Shape(kind: ellipse, x: 242, y: 117.3, width: 9.8, height: 9.8, fill: accent)
                    Shape(kind: ellipse, x: 246.4, y: 120.8, width: 9.7, height: 9.7, fill: accent)
                    Shape(kind: ellipse, x: 250.7, y: 124.1, width: 9.6, height: 9.6, fill: accent)
                    Shape(kind: ellipse, x: 255.7, y: 126, width: 9.4, height: 9.4, fill: accent)
                    Shape(kind: ellipse, x: 260.7, y: 124.8, width: 9.2, height: 9.2, fill: accent)
                    Shape(kind: ellipse, x: 265.1, y: 122.3, width: 9, height: 9, fill: accent)
                    Shape(kind: ellipse, x: 269.5, y: 120.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 274.5, y: 120.1, width: 8.6, height: 8.6, fill: accent)
                    Shape(kind: ellipse, x: 278.9, y: 122.6, width: 8.3, height: 8.3, fill: accent)
                    Shape(kind: ellipse, x: 282.7, y: 125.7, width: 8.1, height: 8.1, fill: accent)
                    Shape(kind: ellipse, x: 286.4, y: 128.2, width: 7.9, height: 7.9, fill: accent)
                    Shape(kind: ellipse, x: 290.9, y: 129.5, width: 7.6, height: 7.6, fill: accent)
                    Shape(kind: ellipse, x: 295.3, y: 128.8, width: 7.3, height: 7.3, fill: accent)
                    Shape(kind: ellipse, x: 299.1, y: 127.1, width: 7.1, height: 7.1, fill: accent)
                    Shape(kind: ellipse, x: 302.9, y: 125.2, width: 6.8, height: 6.8, fill: accent)
                    Shape(kind: ellipse, x: 306.7, y: 123.5, width: 6.6, height: 6.6, fill: accent)
                    Shape(kind: ellipse, x: 309.9, y: 122.4, width: 6.3, height: 6.3, fill: accent)
                    Shape(kind: ellipse, x: 313.1, y: 121.3, width: 6.1, height: 6.1, fill: accent)
                    Shape(kind: ellipse, x: 316.2, y: 120.1, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 319.4, y: 118.6, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 322, y: 117.4, width: 5.4, height: 5.4, fill: accent)
                    Shape(kind: ellipse, x: 324.5, y: 116.1, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 327.1, y: 115, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 329.6, y: 114.1, width: 4.7, height: 4.7, fill: accent)
                    Shape(kind: ellipse, x: 332.2, y: 113.5, width: 4.5, height: 4.5, fill: accent)
                    Shape(kind: ellipse, x: 334.8, y: 113.2, width: 4.3, height: 4.3, fill: accent)
                    Shape(kind: ellipse, x: 337.3, y: 113, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 339.9, y: 112.7, width: 3.8, height: 3.8, fill: accent)
                    Shape(kind: ellipse, x: 342.5, y: 112.2, width: 3.6, height: 3.5, fill: accent)
                    Shape(kind: ellipse, x: 344.9, y: 111.4, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 347.3, y: 110.1, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 349.2, y: 108.9, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 351, y: 107.6, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 352.9, y: 106.2, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 354.7, y: 104.7, width: 3.6, height: 2, fill: accent)
                    Shape(kind: ellipse, x: 356.5, y: 103.4, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 358.4, y: 102.1, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 51.6, y: 97.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 56.5, y: 95.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 60.8, y: 93.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 65.1, y: 90.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 68.7, y: 87.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 73, y: 84.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 77.3, y: 82.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 81.6, y: 80, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 85.9, y: 77.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 90.2, y: 75.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 95.1, y: 74, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 99.9, y: 73.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 104.8, y: 75.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 109.7, y: 75.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 114.6, y: 74.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 118.3, y: 71.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 122, y: 68, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 126.3, y: 65.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 131.2, y: 64.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 135.4, y: 66.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 139.1, y: 69.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 143.4, y: 72.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 147.7, y: 74.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 152.6, y: 75.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 157.5, y: 76.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 162.4, y: 78.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 167.3, y: 79.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 172.2, y: 79.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 177.1, y: 79, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 182, y: 79.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 186.2, y: 82.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 189.3, y: 86.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 192.4, y: 91.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 195.4, y: 96.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 198.5, y: 99.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 202.8, y: 102.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 207.7, y: 102.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 212.6, y: 101.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 217.5, y: 101.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 221.7, y: 103.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 225.4, y: 106.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 229.1, y: 109.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 233.4, y: 112.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 237.6, y: 114.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 241.9, y: 117.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 245.6, y: 120.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 249.3, y: 123.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 253.6, y: 125.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 258.5, y: 126, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 262.7, y: 124, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 267, y: 121.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 271.9, y: 119.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 276.8, y: 121.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 281.1, y: 124.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 284.8, y: 127.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 289.1, y: 128.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 294, y: 128.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 298.2, y: 126.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 302.5, y: 123.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 306.8, y: 121.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 311.1, y: 120.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 315.4, y: 118.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 319.7, y: 116, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 323.9, y: 113.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 328.2, y: 111.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 333.1, y: 110.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 338, y: 110.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 342.9, y: 108.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 347.2, y: 105.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 350.9, y: 102.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 354.5, y: 99.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 357.6, y: 97.6, width: 8.8, height: 8.8, fill: accent)
                }
            }
        }
    }
}

/// Bold stroke tier (12 - 26 px).
#[component]
fn onboarding_stroke_lg(tapered: bool, smoothed: bool) -> impl View {
    ui! {
        if smoothed {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.1, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 99.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 97.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 61.3, y: 95.6, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 63.5, y: 93.9, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 65.7, y: 92.3, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 68.4, y: 90.3, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 71.2, y: 88.3, width: 6.3, height: 6.3, fill: accent)
                    Shape(kind: ellipse, x: 74.5, y: 86, width: 7, height: 7, fill: accent)
                    Shape(kind: ellipse, x: 77.9, y: 83.8, width: 7.6, height: 7.6, fill: accent)
                    Shape(kind: ellipse, x: 81.8, y: 81.3, width: 8.4, height: 8.4, fill: accent)
                    Shape(kind: ellipse, x: 86.3, y: 78.7, width: 9.2, height: 9.2, fill: accent)
                    Shape(kind: ellipse, x: 90.8, y: 76.3, width: 9.9, height: 9.9, fill: accent)
                    Shape(kind: ellipse, x: 95.9, y: 73.9, width: 10.7, height: 10.7, fill: accent)
                    Shape(kind: ellipse, x: 101.6, y: 71.6, width: 11.5, height: 11.5, fill: accent)
                    Shape(kind: ellipse, x: 107.9, y: 69.5, width: 12.4, height: 12.4, fill: accent)
                    Shape(kind: ellipse, x: 114.8, y: 67.9, width: 13.3, height: 13.3, fill: accent)
                    Shape(kind: ellipse, x: 121.8, y: 66.9, width: 14.1, height: 14.1, fill: accent)
                    Shape(kind: ellipse, x: 129.3, y: 66.6, width: 14.9, height: 14.9, fill: accent)
                    Shape(kind: ellipse, x: 137.5, y: 67.1, width: 15.7, height: 15.7, fill: accent)
                    Shape(kind: ellipse, x: 145.7, y: 68.5, width: 16.4, height: 16.4, fill: accent)
                    Shape(kind: ellipse, x: 154, y: 70.7, width: 16.9, height: 16.9, fill: accent)
                    Shape(kind: ellipse, x: 162.3, y: 73.6, width: 17.4, height: 17.4, fill: accent)
                    Shape(kind: ellipse, x: 170.7, y: 77.2, width: 17.8, height: 17.8, fill: accent)
                    Shape(kind: ellipse, x: 179.1, y: 81.4, width: 18.1, height: 18.1, fill: accent)
                    Shape(kind: ellipse, x: 187.6, y: 85.9, width: 18.3, height: 18.3, fill: accent)
                    Shape(kind: ellipse, x: 196.1, y: 90.7, width: 18.4, height: 18.4, fill: accent)
                    Shape(kind: ellipse, x: 204.7, y: 95.6, width: 18.4, height: 18.4, fill: accent)
                    Shape(kind: ellipse, x: 213.3, y: 100.5, width: 18.3, height: 18.3, fill: accent)
                    Shape(kind: ellipse, x: 222, y: 105.2, width: 18.1, height: 18.1, fill: accent)
                    Shape(kind: ellipse, x: 230.7, y: 109.5, width: 17.8, height: 17.8, fill: accent)
                    Shape(kind: ellipse, x: 239.5, y: 113.5, width: 17.4, height: 17.4, fill: accent)
                    Shape(kind: ellipse, x: 248.3, y: 116.8, width: 16.9, height: 16.9, fill: accent)
                    Shape(kind: ellipse, x: 257.2, y: 119.5, width: 16.3, height: 16.3, fill: accent)
                    Shape(kind: ellipse, x: 266.1, y: 121.5, width: 15.6, height: 15.6, fill: accent)
                    Shape(kind: ellipse, x: 274.4, y: 122.6, width: 14.8, height: 14.8, fill: accent)
                    Shape(kind: ellipse, x: 282.1, y: 123, width: 14.1, height: 14.1, fill: accent)
                    Shape(kind: ellipse, x: 289.9, y: 122.8, width: 13.3, height: 13.3, fill: accent)
                    Shape(kind: ellipse, x: 297, y: 122.1, width: 12.5, height: 12.5, fill: accent)
                    Shape(kind: ellipse, x: 303.5, y: 121.1, width: 11.7, height: 11.7, fill: accent)
                    Shape(kind: ellipse, x: 309.4, y: 119.9, width: 11, height: 11, fill: accent)
                    Shape(kind: ellipse, x: 315.3, y: 118.3, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 320.6, y: 116.8, width: 9.4, height: 9.4, fill: accent)
                    Shape(kind: ellipse, x: 325.2, y: 115.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 329.8, y: 113.6, width: 8.1, height: 8.1, fill: accent)
                    Shape(kind: ellipse, x: 333.8, y: 112.1, width: 7.4, height: 7.4, fill: accent)
                    Shape(kind: ellipse, x: 337.8, y: 110.5, width: 6.8, height: 6.8, fill: accent)
                    Shape(kind: ellipse, x: 341.1, y: 109.1, width: 6.2, height: 6.2, fill: accent)
                    Shape(kind: ellipse, x: 344.5, y: 107.7, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 347.2, y: 106.6, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 349.9, y: 105.5, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 352.6, y: 104.3, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 355.3, y: 103.2, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 357.8, y: 102.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.1, width: 3.6, height: 1.8, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 48, y: 94, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 55.3, y: 89.7, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 62.7, y: 85.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 70, y: 81.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 78, y: 77.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 85.9, y: 74, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 93.9, y: 71.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 102.5, y: 68.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 111, y: 66.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 119.6, y: 66, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 128.2, y: 66, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 136.7, y: 66.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 145.3, y: 68.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 153.9, y: 71, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 161.8, y: 73.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 169.8, y: 77.3, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 177.7, y: 81.2, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 185.7, y: 85.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 193, y: 89.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 200.4, y: 93.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 207.7, y: 97.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 215.1, y: 102, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 222.4, y: 105.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 230.4, y: 109.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 238.3, y: 113.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 246.3, y: 116.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 254.2, y: 118.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 262.8, y: 120.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 271.4, y: 121.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 279.9, y: 122.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 288.5, y: 121.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 297.1, y: 120, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 305.7, y: 117.7, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 313.6, y: 115, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 321.6, y: 111.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 329.5, y: 107.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 337.5, y: 103.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 344.8, y: 99.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 352.2, y: 95.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 354, y: 94, width: 16, height: 16, fill: accent)
                }
            }
        } else {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.1, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 99.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 98.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 61.3, y: 96.9, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 63.5, y: 95.2, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 65.7, y: 93.3, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 67.9, y: 91.2, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 70.6, y: 88.6, width: 6.2, height: 6.2, fill: accent)
                    Shape(kind: ellipse, x: 73.4, y: 86.2, width: 6.8, height: 6.8, fill: accent)
                    Shape(kind: ellipse, x: 76.8, y: 83.6, width: 7.4, height: 7.4, fill: accent)
                    Shape(kind: ellipse, x: 80.7, y: 81, width: 8.2, height: 8.2, fill: accent)
                    Shape(kind: ellipse, x: 84.6, y: 78.4, width: 8.9, height: 8.9, fill: accent)
                    Shape(kind: ellipse, x: 89.1, y: 75.5, width: 9.6, height: 9.6, fill: accent)
                    Shape(kind: ellipse, x: 94.2, y: 73.1, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 99.9, y: 72.9, width: 11.3, height: 11.3, fill: accent)
                    Shape(kind: ellipse, x: 106.2, y: 74, width: 12.2, height: 12.2, fill: accent)
                    Shape(kind: ellipse, x: 112.5, y: 72, width: 13, height: 13, fill: accent)
                    Shape(kind: ellipse, x: 118.3, y: 66.7, width: 13.7, height: 13.7, fill: accent)
                    Shape(kind: ellipse, x: 124.7, y: 61.9, width: 14.4, height: 14.4, fill: accent)
                    Shape(kind: ellipse, x: 132.3, y: 63.7, width: 15.2, height: 15.2, fill: accent)
                    Shape(kind: ellipse, x: 138.7, y: 68.4, width: 15.8, height: 15.8, fill: accent)
                    Shape(kind: ellipse, x: 146.3, y: 71.3, width: 16.4, height: 16.4, fill: accent)
                    Shape(kind: ellipse, x: 155.2, y: 73, width: 17, height: 17, fill: accent)
                    Shape(kind: ellipse, x: 164.1, y: 75.3, width: 17.5, height: 17.5, fill: accent)
                    Shape(kind: ellipse, x: 173.7, y: 74.3, width: 17.9, height: 17.9, fill: accent)
                    Shape(kind: ellipse, x: 182.2, y: 78.9, width: 18.2, height: 18.2, fill: accent)
                    Shape(kind: ellipse, x: 187.6, y: 86.7, width: 18.3, height: 18.3, fill: accent)
                    Shape(kind: ellipse, x: 193.7, y: 95.1, width: 18.4, height: 18.4, fill: accent)
                    Shape(kind: ellipse, x: 203.5, y: 97.6, width: 18.4, height: 18.4, fill: accent)
                    Shape(kind: ellipse, x: 213.3, y: 96.7, width: 18.3, height: 18.3, fill: accent)
                    Shape(kind: ellipse, x: 221.4, y: 102.1, width: 18.1, height: 18.1, fill: accent)
                    Shape(kind: ellipse, x: 229.5, y: 108, width: 17.8, height: 17.8, fill: accent)
                    Shape(kind: ellipse, x: 237.6, y: 113.1, width: 17.5, height: 17.5, fill: accent)
                    Shape(kind: ellipse, x: 245.2, y: 119.1, width: 17, height: 17, fill: accent)
                    Shape(kind: ellipse, x: 254, y: 122.3, width: 16.5, height: 16.5, fill: accent)
                    Shape(kind: ellipse, x: 262.3, y: 118.4, width: 15.9, height: 15.9, fill: accent)
                    Shape(kind: ellipse, x: 270.6, y: 116.6, width: 15.2, height: 15.2, fill: accent)
                    Shape(kind: ellipse, x: 277.6, y: 121, width: 14.5, height: 14.5, fill: accent)
                    Shape(kind: ellipse, x: 284.1, y: 125.5, width: 13.9, height: 13.9, fill: accent)
                    Shape(kind: ellipse, x: 291.8, y: 126.1, width: 13.1, height: 13.1, fill: accent)
                    Shape(kind: ellipse, x: 298.3, y: 123.4, width: 12.3, height: 12.3, fill: accent)
                    Shape(kind: ellipse, x: 304.2, y: 121, width: 11.6, height: 11.6, fill: accent)
                    Shape(kind: ellipse, x: 310.1, y: 119.1, width: 10.9, height: 10.9, fill: accent)
                    Shape(kind: ellipse, x: 315.3, y: 117.3, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 320.6, y: 115, width: 9.4, height: 9.4, fill: accent)
                    Shape(kind: ellipse, x: 325.2, y: 113.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 329.8, y: 111.9, width: 8.1, height: 8.1, fill: accent)
                    Shape(kind: ellipse, x: 334.5, y: 111.5, width: 7.3, height: 7.3, fill: accent)
                    Shape(kind: ellipse, x: 338.5, y: 111.3, width: 6.7, height: 6.7, fill: accent)
                    Shape(kind: ellipse, x: 341.8, y: 110.7, width: 6.1, height: 6.1, fill: accent)
                    Shape(kind: ellipse, x: 345.2, y: 109.6, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 347.9, y: 108.3, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 350.6, y: 106.6, width: 4.5, height: 4.5, fill: accent)
                    Shape(kind: ellipse, x: 352.6, y: 105.3, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 354.7, y: 103.9, width: 3.6, height: 3.6, fill: accent)
                    Shape(kind: ellipse, x: 356.5, y: 102.7, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 358.4, y: 101.6, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.1, width: 3.6, height: 1.8, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 48, y: 94, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 56, y: 90.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 63.3, y: 85.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 70.6, y: 80.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 78, y: 76.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 85.9, y: 72.3, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 94.5, y: 70.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 103.1, y: 71.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 111.6, y: 70.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 118.4, y: 64.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 126.3, y: 60.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 134.3, y: 65.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 141.6, y: 70, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 150.2, y: 72.2, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 158.8, y: 74.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 167.3, y: 76.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 175.9, y: 75.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 183.3, y: 80, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 188.1, y: 86.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 193, y: 94.2, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 199.8, y: 99.3, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 208.3, y: 97.7, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 216.9, y: 99, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 223.6, y: 104.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 231, y: 109.3, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 238.3, y: 113.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 245.1, y: 119.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 253, y: 122.7, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 261, y: 119.2, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 268.9, y: 116, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 276.9, y: 120.2, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 284.2, y: 125, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 292.8, y: 123.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 300.1, y: 119.7, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 308.1, y: 116.3, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 316.1, y: 112.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 324, y: 108.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 332.6, y: 106.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 340.5, y: 104, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 347.3, y: 98.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 354, y: 94, width: 16, height: 16, fill: accent)
                }
            }
        }
    }
}

/// Heavy stroke tier (> 26 px).
#[component]
fn onboarding_stroke_xl(tapered: bool, smoothed: bool) -> impl View {
    ui! {
        if smoothed {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 56.3, y: 98.4, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 58.3, y: 96.5, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 60.8, y: 94.1, width: 6.4, height: 6.4, fill: accent)
                    Shape(kind: ellipse, x: 63.8, y: 91.4, width: 7.6, height: 7.6, fill: accent)
                    Shape(kind: ellipse, x: 67.5, y: 88.3, width: 8.9, height: 8.9, fill: accent)
                    Shape(kind: ellipse, x: 71.7, y: 85, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 76.4, y: 81.4, width: 11.8, height: 11.8, fill: accent)
                    Shape(kind: ellipse, x: 82.3, y: 77.4, width: 13.5, height: 13.5, fill: accent)
                    Shape(kind: ellipse, x: 88.8, y: 73.4, width: 15.2, height: 15.2, fill: accent)
                    Shape(kind: ellipse, x: 96.4, y: 69.6, width: 17.1, height: 17.1, fill: accent)
                    Shape(kind: ellipse, x: 105.3, y: 66.1, width: 19, height: 19, fill: accent)
                    Shape(kind: ellipse, x: 115.3, y: 63.6, width: 21, height: 21, fill: accent)
                    Shape(kind: ellipse, x: 126.6, y: 62.7, width: 22.8, height: 22.8, fill: accent)
                    Shape(kind: ellipse, x: 138.6, y: 63.7, width: 24.5, height: 24.5, fill: accent)
                    Shape(kind: ellipse, x: 151.4, y: 66.8, width: 25.9, height: 25.9, fill: accent)
                    Shape(kind: ellipse, x: 164.3, y: 71.8, width: 27, height: 27, fill: accent)
                    Shape(kind: ellipse, x: 177.4, y: 78.2, width: 27.7, height: 27.7, fill: accent)
                    Shape(kind: ellipse, x: 190.1, y: 85.2, width: 28, height: 28, fill: accent)
                    Shape(kind: ellipse, x: 203, y: 92.6, width: 27.9, height: 27.9, fill: accent)
                    Shape(kind: ellipse, x: 216, y: 99.8, width: 27.6, height: 27.6, fill: accent)
                    Shape(kind: ellipse, x: 229.2, y: 106.4, width: 26.8, height: 26.8, fill: accent)
                    Shape(kind: ellipse, x: 242.6, y: 112, width: 25.8, height: 25.8, fill: accent)
                    Shape(kind: ellipse, x: 256.2, y: 116.1, width: 24.4, height: 24.4, fill: accent)
                    Shape(kind: ellipse, x: 269.2, y: 118.6, width: 22.8, height: 22.8, fill: accent)
                    Shape(kind: ellipse, x: 281.1, y: 119.4, width: 21.1, height: 21.1, fill: accent)
                    Shape(kind: ellipse, x: 292.4, y: 119, width: 19.2, height: 19.2, fill: accent)
                    Shape(kind: ellipse, x: 302.5, y: 117.7, width: 17.4, height: 17.4, fill: accent)
                    Shape(kind: ellipse, x: 311.3, y: 116, width: 15.7, height: 15.7, fill: accent)
                    Shape(kind: ellipse, x: 319.5, y: 113.9, width: 14.1, height: 14.1, fill: accent)
                    Shape(kind: ellipse, x: 326.3, y: 111.9, width: 12.6, height: 12.6, fill: accent)
                    Shape(kind: ellipse, x: 332.6, y: 109.9, width: 11.1, height: 11.1, fill: accent)
                    Shape(kind: ellipse, x: 338.1, y: 108, width: 9.8, height: 9.8, fill: accent)
                    Shape(kind: ellipse, x: 343, y: 106.3, width: 8.5, height: 8.5, fill: accent)
                    Shape(kind: ellipse, x: 347.3, y: 104.8, width: 7.4, height: 7.4, fill: accent)
                    Shape(kind: ellipse, x: 350.9, y: 103.5, width: 6.4, height: 6.4, fill: accent)
                    Shape(kind: ellipse, x: 354.5, y: 102.3, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 357.4, y: 101.3, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 43.5, y: 89.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 55.1, y: 82.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 66.8, y: 76.3, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 79, y: 70.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 91.2, y: 66, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 104.1, y: 62.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 117.6, y: 61.4, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 131, y: 62.2, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 143.9, y: 64.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 156.7, y: 69.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 169, y: 74.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 180.6, y: 80.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 192.2, y: 87, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 203.8, y: 93.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 215.5, y: 100.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 227.1, y: 105.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 239.3, y: 111.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 252.2, y: 115, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 265, y: 117.2, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 278.5, y: 117.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 292, y: 115.6, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 304.8, y: 112, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 317.1, y: 107.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 329.3, y: 101, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 340.9, y: 94.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 349.5, y: 89.5, width: 25, height: 25, fill: accent)
                }
            }
        } else {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 56.3, y: 99, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 58.8, y: 97.1, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 61.3, y: 95, width: 6.6, height: 6.6, fill: accent)
                    Shape(kind: ellipse, x: 64.3, y: 92, width: 7.8, height: 7.8, fill: accent)
                    Shape(kind: ellipse, x: 68, y: 88.1, width: 9.1, height: 9.1, fill: accent)
                    Shape(kind: ellipse, x: 72.2, y: 83.9, width: 10.5, height: 10.5, fill: accent)
                    Shape(kind: ellipse, x: 77, y: 80, width: 12, height: 12, fill: accent)
                    Shape(kind: ellipse, x: 82.8, y: 75.7, width: 13.6, height: 13.6, fill: accent)
                    Shape(kind: ellipse, x: 89.3, y: 71.3, width: 15.3, height: 15.3, fill: accent)
                    Shape(kind: ellipse, x: 97.5, y: 70, width: 17.3, height: 17.3, fill: accent)
                    Shape(kind: ellipse, x: 106.9, y: 70, width: 19.3, height: 19.3, fill: accent)
                    Shape(kind: ellipse, x: 115.3, y: 62.5, width: 21, height: 21, fill: accent)
                    Shape(kind: ellipse, x: 126, y: 58.4, width: 22.8, height: 22.8, fill: accent)
                    Shape(kind: ellipse, x: 135.7, y: 65, width: 24.2, height: 24.2, fill: accent)
                    Shape(kind: ellipse, x: 147.9, y: 67.9, width: 25.6, height: 25.6, fill: accent)
                    Shape(kind: ellipse, x: 161.3, y: 70.7, width: 26.8, height: 26.8, fill: accent)
                    Shape(kind: ellipse, x: 175.6, y: 72.3, width: 27.6, height: 27.6, fill: accent)
                    Shape(kind: ellipse, x: 184, y: 83.9, width: 27.9, height: 27.9, fill: accent)
                    Shape(kind: ellipse, x: 195, y: 93.4, width: 28, height: 28, fill: accent)
                    Shape(kind: ellipse, x: 209.8, y: 92.5, width: 27.8, height: 27.8, fill: accent)
                    Shape(kind: ellipse, x: 221.7, y: 101.3, width: 27.3, height: 27.3, fill: accent)
                    Shape(kind: ellipse, x: 234.3, y: 109.5, width: 26.5, height: 26.5, fill: accent)
                    Shape(kind: ellipse, x: 245.8, y: 117.6, width: 25.5, height: 25.5, fill: accent)
                    Shape(kind: ellipse, x: 258.8, y: 113.9, width: 24.1, height: 24.1, fill: accent)
                    Shape(kind: ellipse, x: 271.9, y: 115.6, width: 22.4, height: 22.4, fill: accent)
                    Shape(kind: ellipse, x: 281.8, y: 122.5, width: 21, height: 21, fill: accent)
                    Shape(kind: ellipse, x: 293.1, y: 121.1, width: 19.1, height: 19.1, fill: accent)
                    Shape(kind: ellipse, x: 302.5, y: 117.6, width: 17.4, height: 17.4, fill: accent)
                    Shape(kind: ellipse, x: 311.3, y: 115.1, width: 15.7, height: 15.7, fill: accent)
                    Shape(kind: ellipse, x: 318.8, y: 112.3, width: 14.2, height: 14.2, fill: accent)
                    Shape(kind: ellipse, x: 325.6, y: 110.1, width: 12.7, height: 12.7, fill: accent)
                    Shape(kind: ellipse, x: 332.6, y: 109.6, width: 11.1, height: 11.1, fill: accent)
                    Shape(kind: ellipse, x: 338.8, y: 109.3, width: 9.6, height: 9.6, fill: accent)
                    Shape(kind: ellipse, x: 343.7, y: 108.2, width: 8.4, height: 8.4, fill: accent)
                    Shape(kind: ellipse, x: 348, y: 106.2, width: 7.2, height: 7.2, fill: accent)
                    Shape(kind: ellipse, x: 351.6, y: 104.2, width: 6.2, height: 6.2, fill: accent)
                    Shape(kind: ellipse, x: 354.5, y: 102.6, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 357.4, y: 101.2, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 43.5, y: 89.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 55.7, y: 83.4, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 66.8, y: 75.6, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 78.4, y: 69.4, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 91.2, y: 65.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 104.7, y: 66.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 115.1, y: 58.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 128.6, y: 59.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 140.2, y: 66.6, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 153, y: 69.6, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 166.5, y: 71.2, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 179.4, y: 76.2, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 186.7, y: 87.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 197.7, y: 94.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 211.2, y: 93.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 222.2, y: 102, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 233.2, y: 108.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 243.6, y: 116.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 256.5, y: 114.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 269.9, y: 113.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 281.6, y: 120.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 293.8, y: 116.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 306, y: 110.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 317.7, y: 104.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 330.5, y: 101.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 342.2, y: 94.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 349.5, y: 89.5, width: 25, height: 25, fill: accent)
                }
            }
        }
    }
}

/// Live stroke curve reacting to Brush Size, Virtual Pressure, Streamline, and Stabilizer.
#[component]
fn onboarding_stroke_preview(app: misarin::Client) -> impl View {
    ui! {
        if app.tools.pen_size <= 2.5 {
            onboarding_stroke_xs(
                tapered: app.features.virtual_pressure && app.brush_options.simulate_pressure,
                smoothed: (app.features.streamline && app.brush_options.streamline_enabled) || app.brush_options.stabilizer_pct > 0,
            )
        } else if app.tools.pen_size <= 5.5 {
            onboarding_stroke_sm(
                tapered: app.features.virtual_pressure && app.brush_options.simulate_pressure,
                smoothed: (app.features.streamline && app.brush_options.streamline_enabled) || app.brush_options.stabilizer_pct > 0,
            )
        } else if app.tools.pen_size <= 12.0 {
            onboarding_stroke_md(
                tapered: app.features.virtual_pressure && app.brush_options.simulate_pressure,
                smoothed: (app.features.streamline && app.brush_options.streamline_enabled) || app.brush_options.stabilizer_pct > 0,
            )
        } else if app.tools.pen_size <= 26.0 {
            onboarding_stroke_lg(
                tapered: app.features.virtual_pressure && app.brush_options.simulate_pressure,
                smoothed: (app.features.streamline && app.brush_options.streamline_enabled) || app.brush_options.stabilizer_pct > 0,
            )
        } else {
            onboarding_stroke_xl(
                tapered: app.features.virtual_pressure && app.brush_options.simulate_pressure,
                smoothed: (app.features.streamline && app.brush_options.streamline_enabled) || app.brush_options.stabilizer_pct > 0,
            )
        }
    }
}


#[component]
fn onboarding_step_brush_feel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 0, width: 960, height: 559, align: top) {
            // Left 495px Default Brush Controls
            Column(gap: 16, padding_x: 28, padding_y: 22, width: 495, height: 559, align: leading) {
                Text(
                    content: tr! {
                        "zh-Hans" => "默认笔触",
                        "zh-Hant" => "預設筆觸",
                        "en" => "Default Brush",
                        "ja" => "既定のブラシ",
                        "ko" => "기본 브러시"
                    },
                    style: title3,
                    bold: true,
                    lines: 1,
                )

                // 1. Streamline Default Toggle (guarded by `app.features.streamline`)
                if app.features.streamline {
                    Stack(variant: hud_panel, width: 439, height: 44) {
                        Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 42, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Streamline by Default", "ja" => "流線補正（既定）", "ko" => "스트림라인 기본" },
                                icon: "assets/icons/tool_curve_pen.svg",
                                font_size: 15,
                                color: text.secondary,
                                display: icon,
                            )
                            Text(
                                content: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Streamline by Default", "ja" => "流線補正（既定）", "ko" => "스트림라인 기본" },
                                style: body,
                                lines: 1,
                            )
                            Spacer
                            Switch(
                                id: onb_brush_streamline_default,
                                label: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Streamline by Default", "ja" => "流線補正（既定）", "ko" => "스트림라인 기본" },
                                label_hidden: true,
                                checked: app.brush_options.streamline_enabled,
                            ) => app.set_streamline_enabled(app.brush_options.streamline_enabled)
                        }
                    }
                } else {
                    Stack(variant: pref_table_frame, width: 439, height: 44) {
                        Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 42, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Streamline by Default", "ja" => "流線補正（既定）", "ko" => "스트림라인 기본" },
                                icon: "assets/icons/tool_curve_pen.svg",
                                font_size: 15,
                                color: disabled.foreground,
                                display: icon,
                            )
                            Text(
                                content: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Streamline by Default", "ja" => "流線補正（既定）", "ko" => "스트림라인 기본" },
                                style: body,
                                emphasis: secondary,
                                lines: 1,
                            )
                            Spacer
                            Stack(variant: sharp_tag, height: 22) {
                                Row(padding_x: 6, padding_y: 0, height: 22, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "模块已关闭", "zh-Hant" => "模組已關閉", "en" => "Module Off", "ja" => "機能オフ", "ko" => "모듈 꺼짐" },
                                        style: caption2,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            }
                            Button(
                                id: onb_quick_enable_streamline,
                                label: tr! { "zh-Hans" => "开启", "zh-Hant" => "開啟", "en" => "Enable", "ja" => "有効化", "ko" => "켜기" },
                                height: 24,
                                variant: sharp_micro,
                            ) => app.set_optional_feature("streamline", true)
                        }
                    }
                }

                // 2. Virtual Pressure Default Toggle (guarded by `app.features.virtual_pressure`)
                if app.features.virtual_pressure {
                    Stack(variant: hud_panel, width: 439, height: 44) {
                        Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 42, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Virtual Pressure by Default", "ja" => "仮想筆圧（既定）", "ko" => "가상 필압 기본" },
                                icon: "assets/icons/tool_pen.svg",
                                font_size: 15,
                                color: text.secondary,
                                display: icon,
                            )
                            Text(
                                content: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Virtual Pressure by Default", "ja" => "仮想筆圧（既定）", "ko" => "가상 필압 기본" },
                                style: body,
                                lines: 1,
                            )
                            Spacer
                            Switch(
                                id: onb_brush_pressure_default,
                                label: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Virtual Pressure by Default", "ja" => "仮想筆圧（既定）", "ko" => "가상 필압 기본" },
                                label_hidden: true,
                                checked: app.brush_options.simulate_pressure,
                            ) => app.set_simulate_pressure(app.brush_options.simulate_pressure)
                        }
                    }
                } else {
                    Stack(variant: pref_table_frame, width: 439, height: 44) {
                        Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 42, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Virtual Pressure by Default", "ja" => "仮想筆圧（既定）", "ko" => "가상 필압 기본" },
                                icon: "assets/icons/tool_pen.svg",
                                font_size: 15,
                                color: disabled.foreground,
                                display: icon,
                            )
                            Text(
                                content: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Virtual Pressure by Default", "ja" => "仮想筆圧（既定）", "ko" => "가상 필압 기본" },
                                style: body,
                                emphasis: secondary,
                                lines: 1,
                            )
                            Spacer
                            Stack(variant: sharp_tag, height: 22) {
                                Row(padding_x: 6, padding_y: 0, height: 22, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "模块已关闭", "zh-Hant" => "模組已關閉", "en" => "Module Off", "ja" => "機能オフ", "ko" => "모듈 꺼짐" },
                                        style: caption2,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            }
                            Button(
                                id: onb_quick_enable_pressure,
                                label: tr! { "zh-Hans" => "开启", "zh-Hant" => "開啟", "en" => "Enable", "ja" => "有効化", "ko" => "켜기" },
                                height: 24,
                                variant: sharp_micro,
                            ) => app.set_optional_feature("virtual_pressure", true)
                        }
                    }
                }

                // 3. Stabilizer Precision Scrub Track (0% - 100%)
                Column(gap: 8, width: 439) {
                    Row(gap: 8, width: 439, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stabilizer", "ja" => "手ブレ補正", "ko" => "손떨림 보정" },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{v}%",
                                "zh-Hant" => "{v}%",
                                "en" => "{v}%",
                                "ja" => "{v}%",
                                "ko" => "{v}%";
                                v: app.brush_options.stabilizer_pct
                            },
                            style: code,
                            bold: true,
                            lines: 1,
                        )
                    }

                    Stack(width: 439, height: 32) {
                        if draft.onboarding_stab_active {
                            Stack(variant: scrub_box_active, width: 439, height: 32) {}
                        } else {
                            Stack(variant: scrub_box, width: 439, height: 32) {}
                        }
                        Swipe(
                            id: onb_scrub_stabilizer,
                            label: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stabilizer", "ja" => "手ブレ補正", "ko" => "손떨림 보정" },
                            value: draft.scrub_stabilizer,
                            min: 0.0,
                            max: 1.0,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.onboarding_stab_active,
                        ) {
                            Stack(width: 439, height: 32) {
                                WheelUp => app.step_stabilizer(5.0)
                                WheelDown => app.step_stabilizer(-5.0)
                                Column(gap: 0, width: 437, height: 30, align: center) {
                                    Row(gap: 8, padding_x: 10, padding_y: 0, width: 437, height: 22, align: center) {
                                        Stack(width: 417, height: 4) {
                                            Progress(
                                                value: app.brush_options.stabilizer_strength,
                                                total: 1.0,
                                                style: bar,
                                            )
                                        }
                                    }
                                    onboarding_tick_ruler_wide()
                                }
                            }
                        } => app.set_stabilizer_strength(draft.scrub_stabilizer)
                    }

                    // Quick Stabilizer Detents: 0% / 15% / 30% / 50%
                    Row(gap: 6, width: 439, align: center) {
                        if app.brush_options.stabilizer_pct == 0 {
                            Button(id: onb_stab_0_on, label: tr! { "zh-Hans" => "0%", "zh-Hant" => "0%", "en" => "0%", "ja" => "0%", "ko" => "0%" }, height: 24, variant: sharp_primary) => app.set_stabilizer_pct(0.0)
                        } else {
                            Button(id: onb_stab_0_off, label: tr! { "zh-Hans" => "0%", "zh-Hant" => "0%", "en" => "0%", "ja" => "0%", "ko" => "0%" }, height: 24, variant: sharp_micro) => app.set_stabilizer_pct(0.0)
                        }
                        if app.brush_options.stabilizer_pct == 15 {
                            Button(id: onb_stab_15_on, label: tr! { "zh-Hans" => "15%", "zh-Hant" => "15%", "en" => "15%", "ja" => "15%", "ko" => "15%" }, height: 24, variant: sharp_primary) => app.set_stabilizer_pct(15.0)
                        } else {
                            Button(id: onb_stab_15_off, label: tr! { "zh-Hans" => "15%", "zh-Hant" => "15%", "en" => "15%", "ja" => "15%", "ko" => "15%" }, height: 24, variant: sharp_micro) => app.set_stabilizer_pct(15.0)
                        }
                        if app.brush_options.stabilizer_pct == 30 {
                            Button(id: onb_stab_30_on, label: tr! { "zh-Hans" => "30%", "zh-Hant" => "30%", "en" => "30%", "ja" => "30%", "ko" => "30%" }, height: 24, variant: sharp_primary) => app.set_stabilizer_pct(30.0)
                        } else {
                            Button(id: onb_stab_30_off, label: tr! { "zh-Hans" => "30%", "zh-Hant" => "30%", "en" => "30%", "ja" => "30%", "ko" => "30%" }, height: 24, variant: sharp_micro) => app.set_stabilizer_pct(30.0)
                        }
                        if app.brush_options.stabilizer_pct == 50 {
                            Button(id: onb_stab_50_on, label: tr! { "zh-Hans" => "50%", "zh-Hant" => "50%", "en" => "50%", "ja" => "50%", "ko" => "50%" }, height: 24, variant: sharp_primary) => app.set_stabilizer_pct(50.0)
                        } else {
                            Button(id: onb_stab_50_off, label: tr! { "zh-Hans" => "50%", "zh-Hant" => "50%", "en" => "50%", "ja" => "50%", "ko" => "50%" }, height: 24, variant: sharp_micro) => app.set_stabilizer_pct(50.0)
                        }
                        Spacer
                    }
                }

                // 4. Brush Size Precision Scrub Track (1 - 60 px) + 1:1 Reticle
                Column(gap: 8, width: 439) {
                    Row(gap: 8, width: 439, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "画笔尺寸", "zh-Hant" => "畫筆尺寸", "en" => "Brush Size", "ja" => "ブラシサイズ", "ko" => "브러시 크기" },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{sz} px",
                                "zh-Hant" => "{sz} px",
                                "en" => "{sz} px",
                                "ja" => "{sz} px",
                                "ko" => "{sz} px";
                                sz: app.tools.pen_size_label
                            },
                            style: code,
                            bold: true,
                            lines: 1,
                        )
                    }

                    Row(gap: 12, width: 439, height: 68, align: center) {
                        Column(gap: 10, width: 359, height: 68, align: leading) {
                            Stack(width: 359, height: 32) {
                                if draft.onboarding_size_active {
                                    Stack(variant: scrub_box_active, width: 359, height: 32) {}
                                } else {
                                    Stack(variant: scrub_box, width: 359, height: 32) {}
                                }
                                Swipe(
                                    id: onb_scrub_size,
                                    label: tr! { "zh-Hans" => "画笔尺寸", "zh-Hant" => "畫筆尺寸", "en" => "Brush Size", "ja" => "ブラシサイズ", "ko" => "브러시 크기" },
                                    value: draft.onboarding_size_draft,
                                    min: 1.0,
                                    max: 60.0,
                                    axis: horizontal,
                                    track: true,
                                    continuous: true,
                                    active: draft.onboarding_size_active,
                                ) {
                                    Stack(width: 359, height: 32) {
                                        WheelUp => app.step_pen_size(1.0)
                                        WheelDown => app.step_pen_size(-1.0)
                                        Column(gap: 0, width: 357, height: 30, align: center) {
                                            Row(gap: 8, padding_x: 10, padding_y: 0, width: 357, height: 22, align: center) {
                                                Stack(width: 337, height: 4) {
                                                    Progress(
                                                        value: if app.tools.pen_size > 60.0 { 60.0 } else { app.tools.pen_size },
                                                        total: 60.0,
                                                        style: bar,
                                                    )
                                                }
                                            }
                                            onboarding_tick_ruler_medium()
                                        }
                                    }
                                } => app.set_pen_size(draft.onboarding_size_draft)
                            }

                            // Quick Brush Size Detents: 2 px / 3 px / 8 px / 18 px / 36 px
                            Row(gap: 6, width: 359, align: center) {
                                if app.tools.pen_size == 2.0 {
                                    Button(id: onb_size_2_on, label: tr! { "zh-Hans" => "2 px", "zh-Hant" => "2 px", "en" => "2 px", "ja" => "2 px", "ko" => "2 px" }, height: 24, variant: sharp_primary) => app.set_pen_size(2.0)
                                } else {
                                    Button(id: onb_size_2_off, label: tr! { "zh-Hans" => "2 px", "zh-Hant" => "2 px", "en" => "2 px", "ja" => "2 px", "ko" => "2 px" }, height: 24, variant: sharp_micro) => app.set_pen_size(2.0)
                                }
                                if app.tools.pen_size == 3.0 {
                                    Button(id: onb_size_3_on, label: tr! { "zh-Hans" => "3 px", "zh-Hant" => "3 px", "en" => "3 px", "ja" => "3 px", "ko" => "3 px" }, height: 24, variant: sharp_primary) => app.set_pen_size(3.0)
                                } else {
                                    Button(id: onb_size_3_off, label: tr! { "zh-Hans" => "3 px", "zh-Hant" => "3 px", "en" => "3 px", "ja" => "3 px", "ko" => "3 px" }, height: 24, variant: sharp_micro) => app.set_pen_size(3.0)
                                }
                                if app.tools.pen_size == 8.0 {
                                    Button(id: onb_size_8_on, label: tr! { "zh-Hans" => "8 px", "zh-Hant" => "8 px", "en" => "8 px", "ja" => "8 px", "ko" => "8 px" }, height: 24, variant: sharp_primary) => app.set_pen_size(8.0)
                                } else {
                                    Button(id: onb_size_8_off, label: tr! { "zh-Hans" => "8 px", "zh-Hant" => "8 px", "en" => "8 px", "ja" => "8 px", "ko" => "8 px" }, height: 24, variant: sharp_micro) => app.set_pen_size(8.0)
                                }
                                if app.tools.pen_size == 18.0 {
                                    Button(id: onb_size_18_on, label: tr! { "zh-Hans" => "18 px", "zh-Hant" => "18 px", "en" => "18 px", "ja" => "18 px", "ko" => "18 px" }, height: 24, variant: sharp_primary) => app.set_pen_size(18.0)
                                } else {
                                    Button(id: onb_size_18_off, label: tr! { "zh-Hans" => "18 px", "zh-Hant" => "18 px", "en" => "18 px", "ja" => "18 px", "ko" => "18 px" }, height: 24, variant: sharp_micro) => app.set_pen_size(18.0)
                                }
                                if app.tools.pen_size == 36.0 {
                                    Button(id: onb_size_36_on, label: tr! { "zh-Hans" => "36 px", "zh-Hant" => "36 px", "en" => "36 px", "ja" => "36 px", "ko" => "36 px" }, height: 24, variant: sharp_primary) => app.set_pen_size(36.0)
                                } else {
                                    Button(id: onb_size_36_off, label: tr! { "zh-Hans" => "36 px", "zh-Hant" => "36 px", "en" => "36 px", "ja" => "36 px", "ko" => "36 px" }, height: 24, variant: sharp_micro) => app.set_pen_size(36.0)
                                }
                                Spacer
                            }
                        }

                        // 1:1 true pixel diameter crosshair reticle
                        onboarding_brush_reticle(app: app)
                    }
                }
            }

            Stack(variant: pref_rule_line, width: 1, height: 559) {}

            // Right 464px Darkroom Dot-Matrix Brush Preview Cabin (420×452, zero truncation)
            Stack(variant: pref_sidebar_bg, width: 464, height: 559) {
                Column(gap: 0, padding_x: 22, padding_y: 22, width: 464, height: 559, align: center) {
                    Spacer

                    Stack(variant: pref_table_frame, width: 420, height: 452) {
                        Column(gap: 0, width: 418, height: 450) {
                            // 1. Top Telemetry Bar (height: 36)
                            Stack(variant: dock_panel, width: 418, height: 36) {
                                Row(gap: 6, padding_x: 12, padding_y: 0, width: 418, height: 36, align: center) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "尺寸 {sz} px · 防抖 {st}%",
                                            "zh-Hant" => "尺寸 {sz} px · 防手震 {st}%",
                                            "en" => "Size {sz} px · Stab {st}%",
                                            "ja" => "サイズ {sz} px · 手ブレ {st}%",
                                            "ko" => "크기 {sz} px · 보정 {st}%";
                                            sz: app.tools.pen_size_label,
                                            st: app.brush_options.stabilizer_pct
                                        },
                                        style: code,
                                        bold: true,
                                        lines: 1,
                                    )
                                    Spacer
                                    Row(gap: 5, align: center) {
                                        if app.features.streamline && app.brush_options.streamline_enabled {
                                            Stack(variant: topbar_ctrl_box_active, height: 20) {
                                                Row(padding_x: 6, padding_y: 0, height: 20, align: center) {
                                                    Text(
                                                        content: tr! { "zh-Hans" => "流线 开", "zh-Hant" => "流線 開", "en" => "Stream On", "ja" => "流線 オン", "ko" => "유선 켬" },
                                                        style: caption2,
                                                        bold: true,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        } else {
                                            Stack(variant: sharp_tag, height: 20) {
                                                Row(padding_x: 6, padding_y: 0, height: 20, align: center) {
                                                    Text(
                                                        content: tr! { "zh-Hans" => "流线 关", "zh-Hant" => "流線 關", "en" => "Stream Off", "ja" => "流線 オフ", "ko" => "유선 끔" },
                                                        style: caption2,
                                                        emphasis: secondary,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        }

                                        if app.features.virtual_pressure && app.brush_options.simulate_pressure {
                                            Stack(variant: topbar_ctrl_box_active, height: 20) {
                                                Row(padding_x: 6, padding_y: 0, height: 20, align: center) {
                                                    Text(
                                                        content: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Press On", "ja" => "筆圧 オン", "ko" => "필압 켬" },
                                                        style: caption2,
                                                        bold: true,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        } else {
                                            Stack(variant: sharp_tag, height: 20) {
                                                Row(padding_x: 6, padding_y: 0, height: 20, align: center) {
                                                    Text(
                                                        content: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Press Off", "ja" => "筆圧 オフ", "ko" => "필압 끔" },
                                                        style: caption2,
                                                        emphasis: secondary,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            Divider

                            // 2. Central Darkroom Dot-Matrix Stage (418×356):
                            //    Upper 152px = 1:1 Real-Pixel Diameter Reticle (2..=64 px)
                            //    Lower 204px = Live 4-Param Reactive Calligraphic Stroke Curve
                            Stack(width: 418, height: 356, align: center) {
                                onboarding_darkroom_dot_backdrop()

                                Column(gap: 0, width: 418, height: 356, align: center) {
                                    // Upper zone: 1:1 true-pixel diameter circle centered at (209, 76)
                                    Stack(width: 418, height: 152, align: center) {
                                        Canvas(
                                            width: if app.tools.pen_size > 64.0 {
                                                64.0
                                            } else {
                                                if app.tools.pen_size < 2.0 { 2.0 } else { app.tools.pen_size }
                                            },
                                            height: if app.tools.pen_size > 64.0 {
                                                64.0
                                            } else {
                                                if app.tools.pen_size < 2.0 { 2.0 } else { app.tools.pen_size }
                                            },
                                        ) {
                                            Shape(kind: ellipse, fill: accent)
                                        }
                                    }

                                    // Lower zone: live stroke demonstration curve + raw jitter comparison guide
                                    Stack(width: 418, height: 204, align: center) {
                                        if (app.features.streamline && app.brush_options.streamline_enabled)
                                            || app.brush_options.stabilizer_pct > 0
                                        {
                                            onboarding_stroke_raw_guide()
                                        }
                                        onboarding_stroke_preview(app: app)
                                    }
                                }
                            }

                            Divider

                            // 3. Bottom 4-Cell Precision Parameter Readout Strip (height: 56)
                            Stack(variant: dock_panel, width: 418, height: 56) {
                                Row(gap: 0, width: 418, height: 56, align: center) {
                                    // Cell 1: Brush Size
                                    Column(gap: 3, padding_x: 6, padding_y: 0, width: 104, height: 56, align: center) {
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "画笔尺寸", "zh-Hant" => "畫筆尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                            style: caption2,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "{sz} px",
                                                "zh-Hant" => "{sz} px",
                                                "en" => "{sz} px",
                                                "ja" => "{sz} px",
                                                "ko" => "{sz} px";
                                                sz: app.tools.pen_size_label
                                            },
                                            style: code,
                                            bold: true,
                                            lines: 1,
                                        )
                                        Spacer
                                    }

                                    Stack(variant: pref_rule_line, width: 1, height: 56) {}

                                    // Cell 2: Stabilizer
                                    Column(gap: 3, padding_x: 6, padding_y: 0, width: 104, height: 56, align: center) {
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stabilizer", "ja" => "手ブレ", "ko" => "보정" },
                                            style: caption2,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "{st}%",
                                                "zh-Hant" => "{st}%",
                                                "en" => "{st}%",
                                                "ja" => "{st}%",
                                                "ko" => "{st}%";
                                                st: app.brush_options.stabilizer_pct
                                            },
                                            style: code,
                                            bold: true,
                                            lines: 1,
                                        )
                                        Spacer
                                    }

                                    Stack(variant: pref_rule_line, width: 1, height: 56) {}

                                    // Cell 3: Streamline
                                    Column(gap: 3, padding_x: 6, padding_y: 0, width: 103, height: 56, align: center) {
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Streamline", "ja" => "流線", "ko" => "스트림라인" },
                                            style: caption2,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        if !app.features.streamline {
                                            Text(
                                                content: tr! { "zh-Hans" => "模块关闭", "zh-Hant" => "模組關閉", "en" => "Mod Off", "ja" => "機能オフ", "ko" => "모듈 꺼짐" },
                                                style: caption,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                        } else if app.brush_options.streamline_enabled {
                                            Text(
                                                content: tr! { "zh-Hans" => "开启", "zh-Hant" => "開啟", "en" => "On", "ja" => "オン", "ko" => "켬" },
                                                style: callout,
                                                bold: true,
                                                lines: 1,
                                            )
                                        } else {
                                            Text(
                                                content: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끔" },
                                                style: callout,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                        }
                                        Spacer
                                    }

                                    Stack(variant: pref_rule_line, width: 1, height: 56) {}

                                    // Cell 4: Virtual Pressure
                                    Column(gap: 3, padding_x: 6, padding_y: 0, width: 104, height: 56, align: center) {
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                                            style: caption2,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        if !app.features.virtual_pressure {
                                            Text(
                                                content: tr! { "zh-Hans" => "模块关闭", "zh-Hant" => "模組關閉", "en" => "Mod Off", "ja" => "機能オフ", "ko" => "모듈 꺼짐" },
                                                style: caption,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                        } else if app.brush_options.simulate_pressure {
                                            Text(
                                                content: tr! { "zh-Hans" => "开启", "zh-Hant" => "開啟", "en" => "On", "ja" => "オン", "ko" => "켬" },
                                                style: callout,
                                                bold: true,
                                                lines: 1,
                                            )
                                        } else {
                                            Text(
                                                content: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끔" },
                                                style: callout,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                        }
                                        Spacer
                                    }
                                }
                            }
                        }
                    }

                    Spacer
                }
            }
        }
    }
}

// =============================================================================
// Step 4: Ready Specification Confirmation Table + Final Living Preview
// =============================================================================

#[component]
fn onboarding_step_ready(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 0, width: 960, height: 559, align: top) {
            // Left 495px Click-to-Jump Final Spec Table
            Column(gap: 0, padding_x: 28, padding_y: 22, width: 495, height: 559, align: leading) {
                Text(
                    content: tr! {
                        "zh-Hans" => "配置就绪",
                        "zh-Hant" => "設定就緒",
                        "en" => "Ready to Create",
                        "ja" => "準備完了",
                        "ko" => "준비 완료"
                    },
                    style: title3,
                    bold: true,
                    lines: 1,
                )

                Stack(height: 16) {}
                Divider

                // 1. Workspace
                Button(
                    id: onb_spec_layout,
                    label: tr! { "zh-Hans" => "工作区", "zh-Hant" => "工作區", "en" => "Workspace", "ja" => "ワークスペース", "ko" => "작업 영역" },
                    width: fill,
                    height: 46,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 46, align: center) {
                        Text(content: tr! { "zh-Hans" => "工作区", "zh-Hant" => "工作區", "en" => "Workspace", "ja" => "ワークスペース", "ko" => "작업 영역" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                        onboarding_layout_name(app: app, secondary_emphasis: false)
                    }
                } => draft.onboarding_step.set(1)
                Divider

                // 2. Shortcut Preset
                Button(
                    id: onb_spec_shortcut,
                    label: tr! { "zh-Hans" => "快捷键方案", "zh-Hant" => "快捷鍵方案", "en" => "Shortcut Scheme", "ja" => "ショートカット", "ko" => "단축키 구성" },
                    width: fill,
                    height: 46,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 46, align: center) {
                        Text(content: tr! { "zh-Hans" => "快捷键方案", "zh-Hant" => "快捷鍵方案", "en" => "Shortcut Scheme", "ja" => "ショートカット", "ko" => "단축키 구성" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                        onboarding_shortcut_name(app: app, secondary_emphasis: false)
                    }
                } => draft.onboarding_step.set(1)
                Divider

                // 3. Optional Features (Count + Active Chips)
                Button(
                    id: onb_spec_features,
                    label: tr! { "zh-Hans" => "可选功能", "zh-Hant" => "可選功能", "en" => "Optional Features", "ja" => "オプション機能", "ko" => "선택 기능" },
                    width: fill,
                    height: 62,
                    variant: pref_search_hit_btn,
                ) {
                    Column(gap: 4, padding_x: 8, padding_y: 8, width: 439, height: 62, align: leading) {
                        Row(gap: 12, width: 423, align: center) {
                            Text(content: tr! { "zh-Hans" => "可选功能", "zh-Hant" => "可選功能", "en" => "Optional Features", "ja" => "オプション機能", "ko" => "선택 기능" }, style: body, emphasis: secondary, lines: 1)
                            Spacer
                            onboarding_feature_count_text(app: app, compact: true)
                        }
                        Row(gap: 4, width: 423, align: center) {
                            Spacer
                            if app.features.streamline {
                                Stack(variant: sharp_tag, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Streamline", "ja" => "流線", "ko" => "스트림라인" }, style: caption2, emphasis: secondary, lines: 1)
                                    }
                                }
                            }
                            if app.features.virtual_pressure {
                                Stack(variant: sharp_tag, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "压感", "zh-Hant" => "筆壓", "en" => "Pressure", "ja" => "筆圧", "ko" => "필압" }, style: caption2, emphasis: secondary, lines: 1)
                                    }
                                }
                            }
                            if app.features.palette_area {
                                Stack(variant: sharp_tag, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "调色板", "zh-Hant" => "調色盤", "en" => "Palette", "ja" => "パレット", "ko" => "팔레트" }, style: caption2, emphasis: secondary, lines: 1)
                                    }
                                }
                            }
                            if app.features.favorite_brushes_area {
                                Stack(variant: sharp_tag, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "笔刷", "zh-Hant" => "筆刷", "en" => "Brushes", "ja" => "ブラシ", "ko" => "브러시" }, style: caption2, emphasis: secondary, lines: 1)
                                    }
                                }
                            }
                            if app.features.plugins {
                                Stack(variant: sharp_tag, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" }, style: caption2, emphasis: secondary, lines: 1)
                                    }
                                }
                            }
                        }
                    }
                } => draft.onboarding_step.set(2)
                Divider

                // 4. Streamline Default
                Button(
                    id: onb_spec_streamline,
                    label: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Default Streamline", "ja" => "既定の流線補正", "ko" => "기본 스트림라인" },
                    width: fill,
                    height: 46,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 46, align: center) {
                        Text(content: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Default Streamline", "ja" => "既定の流線補正", "ko" => "기본 스트림라인" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                        if !app.features.streamline {
                            Text(content: tr! { "zh-Hans" => "模块已关闭", "zh-Hant" => "模組已關閉", "en" => "Module Off", "ja" => "機能オフ", "ko" => "모듈 꺼짐" }, style: callout, emphasis: secondary, lines: 1)
                        } else if app.brush_options.streamline_enabled {
                            Text(content: tr! { "zh-Hans" => "开启", "zh-Hant" => "開啟", "en" => "On", "ja" => "オン", "ko" => "켬" }, style: callout, bold: true, lines: 1)
                        } else {
                            Text(content: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끔" }, style: callout, emphasis: secondary, lines: 1)
                        }
                    }
                } => draft.onboarding_step.set(3)
                Divider

                // 5. Virtual Pressure Default
                Button(
                    id: onb_spec_pressure,
                    label: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Default Virtual Pressure", "ja" => "既定の仮想筆圧", "ko" => "기본 가상 필압" },
                    width: fill,
                    height: 46,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 46, align: center) {
                        Text(content: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Default Virtual Pressure", "ja" => "既定の仮想筆圧", "ko" => "기본 가상 필압" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                        if !app.features.virtual_pressure {
                            Text(content: tr! { "zh-Hans" => "模块已关闭", "zh-Hant" => "模組已關閉", "en" => "Module Off", "ja" => "機能オフ", "ko" => "모듈 꺼짐" }, style: callout, emphasis: secondary, lines: 1)
                        } else if app.brush_options.simulate_pressure {
                            Text(content: tr! { "zh-Hans" => "开启", "zh-Hant" => "開啟", "en" => "On", "ja" => "オン", "ko" => "켬" }, style: callout, bold: true, lines: 1)
                        } else {
                            Text(content: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끔" }, style: callout, emphasis: secondary, lines: 1)
                        }
                    }
                } => draft.onboarding_step.set(3)
                Divider

                // 6. Stabilizer
                Button(
                    id: onb_spec_stabilizer,
                    label: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stabilizer", "ja" => "手ブレ補正", "ko" => "손떨림 보정" },
                    width: fill,
                    height: 46,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 46, align: center) {
                        Text(content: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stabilizer", "ja" => "手ブレ補正", "ko" => "손떨림 보정" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                        Text(
                            content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.stabilizer_pct },
                            style: code,
                            bold: true,
                            lines: 1,
                        )
                    }
                } => draft.onboarding_step.set(3)
                Divider

                // 7. Brush Size
                Button(
                    id: onb_spec_size,
                    label: tr! { "zh-Hans" => "画笔尺寸", "zh-Hant" => "畫筆尺寸", "en" => "Brush Size", "ja" => "ブラシサイズ", "ko" => "브러시 크기" },
                    width: fill,
                    height: 46,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 46, align: center) {
                        Text(content: tr! { "zh-Hans" => "画笔尺寸", "zh-Hant" => "畫筆尺寸", "en" => "Brush Size", "ja" => "ブラシサイズ", "ko" => "브러시 크기" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{sz} px",
                                "zh-Hant" => "{sz} px",
                                "en" => "{sz} px",
                                "ja" => "{sz} px",
                                "ko" => "{sz} px";
                                sz: app.tools.pen_size_label
                            },
                            style: code,
                            bold: true,
                            lines: 1,
                        )
                    }
                } => draft.onboarding_step.set(3)
                Divider
            }

            Stack(variant: pref_rule_line, width: 1, height: 559) {}

            // Right 464px Final Living Miniature Workspace
            Stack(variant: pref_sidebar_bg, width: 464, height: 559) {
                Column(gap: 14, padding_x: 22, padding_y: 22, width: 464, height: 559, align: center) {
                    Spacer
                    onboarding_mini_workspace(app: app)

                    Stack(variant: pref_table_frame, width: 420, height: 42) {
                        Row(gap: 6, padding_x: 12, padding_y: 0, width: 418, height: 40, align: center) {
                            onboarding_layout_name(app: app, secondary_emphasis: false)
                            Text(
                                content: tr! {
                                    "zh-Hans" => "·",
                                    "zh-Hant" => "·",
                                    "en" => "·",
                                    "ja" => "·",
                                    "ko" => "·"
                                },
                                style: caption,
                                emphasis: secondary,
                                lines: 1,
                            )
                            onboarding_shortcut_name(app: app, secondary_emphasis: true)
                            Spacer
                            onboarding_feature_modules_short(app: app)
                        }
                    }
                    Spacer
                }
            }
        }
    }
}

// =============================================================================
// Living Miniature Workspace Preview (420×344, True 3-Layout + 5-Feature Live)
// =============================================================================

#[component]
fn mini_tool_rail() -> impl View {
    ui! {
        Stack(variant: dock_panel, width: 24, height: 315) {
            Canvas(width: 24, height: 315) {
                Shape(kind: rect, fill: surface.panel)
                // Active Pen tool slot with 2px left white accent bar
                Shape(kind: rect, x: 3, y: 10, width: 18, height: 18, fill: selection.background)
                Shape(kind: rect, x: 3, y: 10, width: 2, height: 18, fill: accent)
                Shape(kind: rect, x: 9, y: 16, width: 7, height: 6, fill: accent, opacity: 0.90)
                // Secondary tool slots
                Shape(kind: rect, x: 7, y: 36, width: 10, height: 10, fill: text.secondary, opacity: 0.45)
                Shape(kind: rect, x: 7, y: 54, width: 10, height: 10, fill: text.secondary, opacity: 0.45)
                Shape(kind: rect, x: 7, y: 72, width: 10, height: 10, fill: text.secondary, opacity: 0.45)
                Shape(kind: rect, x: 5, y: 90, width: 14, height: 1, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 7, y: 99, width: 10, height: 10, fill: text.secondary, opacity: 0.40)
                Shape(kind: rect, x: 7, y: 117, width: 10, height: 10, fill: text.secondary, opacity: 0.40)
                Shape(kind: rect, x: 7, y: 135, width: 10, height: 10, fill: text.secondary, opacity: 0.40)
                // Bottom foreground/background monochrome color chips
                Shape(kind: rect, x: 9, y: 289, width: 10, height: 10, fill: surface.canvas, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 5, y: 285, width: 10, height: 10, fill: accent, stroke: control.border, stroke_width: 1)
            }
        }
    }
}

#[component]
fn mini_canvas_well(w: f64) -> impl View {
    ui! {
        Stack(variant: darkroom_root, width: w, height: 315, align: center) {
            Canvas(width: 164, height: 124) {
                // Monochrome paper sheet with subtle frame
                Shape(kind: rect, x: 0, y: 0, width: 164, height: 124, fill: accent, stroke: control.border, stroke_width: 1, opacity: 0.92)
                // Subtle architectural sketch lines on paper
                Shape(kind: ellipse, x: 52, y: 26, width: 58, height: 58, stroke: on_accent, stroke_width: 1.5, opacity: 0.45)
                Shape(kind: rect, x: 24, y: 92, width: 116, height: 1, fill: on_accent, opacity: 0.30)
                Shape(kind: rect, x: 34, y: 74, width: 42, height: 18, stroke: on_accent, stroke_width: 1, opacity: 0.35)
                Shape(kind: ellipse, x: 84, y: 40, width: 16, height: 16, fill: on_accent, opacity: 0.20)
            }
        }
    }
}

#[component]
fn mini_color_wheel_widget() -> impl View {
    ui! {
        Canvas(width: 68, height: 64) {
            Shape(kind: ellipse, x: 10, y: 8, width: 48, height: 48, stroke: control.border, stroke_width: 7, opacity: 0.90)
            Shape(kind: rect, x: 22, y: 20, width: 24, height: 24, fill: fill.strong, stroke: control.border, stroke_width: 1)
            Shape(kind: rect, x: 23, y: 21, width: 12, height: 12, fill: accent, opacity: 0.70)
            Shape(kind: ellipse, x: 31, y: 25, width: 5, height: 5, stroke: accent, stroke_width: 1)
        }
    }
}

#[component]
fn mini_palette_block(w: f64) -> impl View {
    ui! {
        Column(gap: 4, padding_x: 6, padding_y: 5, width: w, align: leading) {
            Text(
                content: tr! { "zh-Hans" => "调色板", "zh-Hant" => "調色盤", "en" => "Palette", "ja" => "パレット", "ko" => "팔레트" },
                style: caption2,
                emphasis: secondary,
                lines: 1,
            )
            Canvas(width: 72, height: 22) {
                Shape(kind: rect, x: 0, y: 0, width: 16, height: 9, fill: surface.canvas, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 18, y: 0, width: 16, height: 9, fill: fill.subtle, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 36, y: 0, width: 16, height: 9, fill: fill.strong, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 54, y: 0, width: 16, height: 9, fill: accent, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 0, y: 12, width: 16, height: 9, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 18, y: 12, width: 16, height: 9, fill: control.border, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 36, y: 12, width: 16, height: 9, fill: text.secondary, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 54, y: 12, width: 16, height: 9, fill: text.primary, stroke: control.border, stroke_width: 1)
            }
        }
    }
}

#[component]
fn mini_fav_brushes_block(w: f64) -> impl View {
    ui! {
        Column(gap: 4, padding_x: 6, padding_y: 5, width: w, align: leading) {
            Text(
                content: tr! { "zh-Hans" => "常用笔刷", "zh-Hant" => "常用筆刷", "en" => "Brushes", "ja" => "ブラシ", "ko" => "브러시" },
                style: caption2,
                emphasis: secondary,
                lines: 1,
            )
            Canvas(width: 72, height: 42) {
                // Active brush row with 2px left accent line
                Shape(kind: rect, x: 0, y: 0, width: 72, height: 12, fill: selection.background)
                Shape(kind: rect, x: 0, y: 0, width: 2, height: 12, fill: accent)
                Shape(kind: rect, x: 7, y: 5, width: 42, height: 2, fill: accent)
                // Idle brush rows
                Shape(kind: rect, x: 0, y: 15, width: 72, height: 12, fill: surface.raised)
                Shape(kind: rect, x: 7, y: 20, width: 34, height: 2, fill: text.secondary, opacity: 0.70)
                Shape(kind: rect, x: 0, y: 30, width: 72, height: 12, fill: surface.raised)
                Shape(kind: rect, x: 7, y: 35, width: 46, height: 2, fill: text.secondary, opacity: 0.60)
            }
        }
    }
}

#[component]
fn mini_sai2_compact_tools_block(w: f64) -> impl View {
    ui! {
        Column(gap: 4, padding_x: 6, padding_y: 5, width: w, align: leading) {
            Text(
                content: tr! { "zh-Hans" => "工具格", "zh-Hant" => "工具格", "en" => "Tools", "ja" => "ツール", "ko" => "도구" },
                style: caption2,
                emphasis: secondary,
                lines: 1,
            )
            Canvas(width: 84, height: 34) {
                Shape(kind: rect, x: 0, y: 0, width: 19, height: 15, fill: selection.background, stroke: accent, stroke_width: 1)
                Shape(kind: rect, x: 21, y: 0, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 42, y: 0, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 63, y: 0, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 0, y: 18, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 21, y: 18, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 42, y: 18, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 63, y: 18, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
            }
        }
    }
}

#[component]
fn mini_studio_col(app: misarin::Client, show_compact_tools: bool, w: f64) -> impl View {
    ui! {
        Stack(variant: dock_panel, width: w, height: 315) {
            Column(gap: 0, width: w, height: 315, align: leading) {
                Row(padding_x: 6, padding_y: 0, width: w, height: 20, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "画室", "zh-Hant" => "畫室", "en" => "Studio", "ja" => "アトリエ", "ko" => "스튜디오" },
                        style: caption2,
                        bold: true,
                        lines: 1,
                    )
                }
                Divider
                Row(width: w, height: 68, align: center) {
                    Spacer
                    mini_color_wheel_widget()
                    Spacer
                }
                Divider
                if app.features.palette_area {
                    mini_palette_block(w: w)
                    Divider
                }
                if show_compact_tools {
                    mini_sai2_compact_tools_block(w: w)
                    Divider
                }
                if app.features.favorite_brushes_area {
                    mini_fav_brushes_block(w: w)
                }
                Spacer
            }
        }
    }
}

#[component]
fn mini_csp_left_col(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: dock_panel, width: 90, height: 315) {
            Column(gap: 0, width: 90, height: 315, align: leading) {
                Row(padding_x: 6, padding_y: 0, width: 90, height: 20, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "子工具 · 属性", "zh-Hant" => "子工具 · 屬性", "en" => "SubTool · Prop", "ja" => "サブツール・属性", "ko" => "보조도구·속성" },
                        style: caption2,
                        bold: true,
                        lines: 1,
                    )
                }
                Divider
                if app.features.favorite_brushes_area {
                    mini_fav_brushes_block(w: 90.0)
                    Divider
                }
                Row(width: 90, height: 68, align: center) {
                    Spacer
                    mini_color_wheel_widget()
                    Spacer
                }
                if app.features.palette_area {
                    Divider
                    mini_palette_block(w: 90.0)
                }
                Spacer
            }
        }
    }
}

#[component]
fn mini_layers_col(show_navigator: bool, w: f64) -> impl View {
    ui! {
        Stack(variant: dock_panel, width: w, height: 315) {
            Column(gap: 0, width: w, height: 315, align: leading) {
                if show_navigator {
                    Row(padding_x: 6, padding_y: 0, width: w, height: 20, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "导航器", "zh-Hant" => "導覽器", "en" => "Navigator", "ja" => "ナビゲーター", "ko" => "내비게이터" },
                            style: caption2,
                            bold: true,
                            lines: 1,
                        )
                    }
                    Divider
                    Row(padding_x: 6, padding_y: 6, width: w, height: 64, align: center) {
                        Spacer
                        Canvas(width: 68, height: 50) {
                            Shape(kind: rect, x: 0, y: 0, width: 68, height: 50, fill: surface.canvas, stroke: control.border, stroke_width: 1)
                            Shape(kind: rect, x: 14, y: 8, width: 40, height: 34, fill: accent, opacity: 0.85)
                            Shape(kind: rect, x: 20, y: 13, width: 28, height: 22, stroke: accent, stroke_width: 1)
                        }
                        Spacer
                    }
                    Divider
                }

                Row(padding_x: 6, padding_y: 0, width: w, height: 20, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                        style: caption2,
                        bold: true,
                        lines: 1,
                    )
                }
                Divider

                Column(gap: 4, padding_x: 5, padding_y: 6, width: w) {
                    Canvas(width: 74, height: 112) {
                        // Active top layer card with 2px left bright white accent bar
                        Shape(kind: rect, x: 0, y: 0, width: 74, height: 24, fill: selection.background, stroke: control.border, stroke_width: 1)
                        Shape(kind: rect, x: 0, y: 0, width: 2, height: 24, fill: accent)
                        Shape(kind: rect, x: 7, y: 5, width: 16, height: 14, fill: accent, opacity: 0.88)
                        Shape(kind: rect, x: 28, y: 10, width: 38, height: 3, fill: accent)

                        // Layer 2
                        Shape(kind: rect, x: 0, y: 28, width: 74, height: 24, fill: surface.raised, stroke: control.border, stroke_width: 1)
                        Shape(kind: rect, x: 7, y: 33, width: 16, height: 14, fill: accent, opacity: 0.65)
                        Shape(kind: rect, x: 28, y: 38, width: 32, height: 3, fill: text.secondary, opacity: 0.70)

                        // Layer 3
                        Shape(kind: rect, x: 0, y: 56, width: 74, height: 24, fill: surface.raised, stroke: control.border, stroke_width: 1)
                        Shape(kind: rect, x: 7, y: 61, width: 16, height: 14, fill: accent, opacity: 0.50)
                        Shape(kind: rect, x: 28, y: 66, width: 36, height: 3, fill: text.secondary, opacity: 0.60)

                        // Paper background layer
                        Shape(kind: rect, x: 0, y: 84, width: 74, height: 24, fill: surface.raised, stroke: control.border, stroke_width: 1)
                        Shape(kind: rect, x: 7, y: 89, width: 16, height: 14, fill: accent, opacity: 0.90)
                        Shape(kind: rect, x: 28, y: 94, width: 28, height: 3, fill: text.secondary, opacity: 0.55)
                    }
                }
                Spacer
            }
        }
    }
}

#[component]
fn onboarding_mini_workspace(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_table_frame, width: 420, height: 344) {
            Column(gap: 0, width: 418, height: 342) {
                // Miniature top options bar reacting live to features & brush params
                Stack(variant: dock_panel, width: 418, height: 26) {
                    Row(gap: 5, padding_x: 8, padding_y: 0, width: 418, height: 26, align: center) {
                        Label(
                            title: tr! { "zh-Hans" => "MisaRin2", "zh-Hant" => "MisaRin2", "en" => "MisaRin2", "ja" => "MisaRin2", "ko" => "MisaRin2" },
                            icon: "assets/icons/brand_mark.svg",
                            font_size: 11,
                            color: accent,
                            display: icon,
                        )
                        if app.features.plugins {
                            Stack(variant: sharp_tag, height: 18) {
                                Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                    Text(content: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            }
                        }
                        Spacer
                        Stack(variant: sharp_tag, height: 18) {
                            Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "{sz} px",
                                        "zh-Hant" => "{sz} px",
                                        "en" => "{sz} px",
                                        "ja" => "{sz} px",
                                        "ko" => "{sz} px";
                                        sz: app.tools.pen_size_label
                                    },
                                    style: caption2,
                                    lines: 1,
                                )
                            }
                        }
                        Stack(variant: sharp_tag, height: 18) {
                            Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.stabilizer_pct },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                        if app.features.streamline {
                            if app.brush_options.streamline_enabled {
                                Stack(variant: topbar_ctrl_box_active, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Stream", "ja" => "流線", "ko" => "유선" }, style: caption2, bold: true, lines: 1)
                                    }
                                }
                            } else {
                                Stack(variant: sharp_tag, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Stream", "ja" => "流線", "ko" => "유선" }, style: caption2, emphasis: secondary, lines: 1)
                                    }
                                }
                            }
                        }
                        if app.features.virtual_pressure {
                            if app.brush_options.simulate_pressure {
                                Stack(variant: topbar_ctrl_box_active, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "压感", "zh-Hant" => "筆壓", "en" => "Press", "ja" => "筆圧", "ko" => "필압" }, style: caption2, bold: true, lines: 1)
                                    }
                                }
                            } else {
                                Stack(variant: sharp_tag, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "压感", "zh-Hant" => "筆壓", "en" => "Press", "ja" => "筆圧", "ko" => "필압" }, style: caption2, emphasis: secondary, lines: 1)
                                    }
                                }
                            }
                        }
                    }
                }

                Divider

                // Miniature workspace body accurately reflecting all 3 refactored layouts
                match app.panels.layout {
                    WorkspaceLayout::Floating => {
                        // MisaRin2: Far-left tool rail + Center canvas + Right dual columns (Studio + Layers)
                        Row(gap: 0, width: 418, height: 315, align: top) {
                            mini_tool_rail()
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_canvas_well(w: 221.0)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_studio_col(app: app, show_compact_tools: false, w: 85.0)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_layers_col(show_navigator: false, w: 85.0)
                        }
                    }
                    WorkspaceLayout::Sai2 => {
                        // SAI2: Far-left Col 1 (Navigator + Layers) + Inner-left Col 2 (Color/Palette + Compact Tools + Fav Brushes) + Right full-width canvas (ZERO right panels)
                        Row(gap: 0, width: 418, height: 315, align: top) {
                            mini_layers_col(show_navigator: true, w: 84.0)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_studio_col(app: app, show_compact_tools: true, w: 98.0)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_canvas_well(w: 234.0)
                        }
                    }
                    WorkspaceLayout::Csp => {
                        // CSP: Far-left tool rail + Inner-left Col (Fav Brushes + Color/Palette) + Center canvas + Far-right single Col (Navigator + Large Layers)
                        Row(gap: 0, width: 418, height: 315, align: top) {
                            mini_tool_rail()
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_csp_left_col(app: app)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_canvas_well(w: 210.0)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_layers_col(show_navigator: true, w: 91.0)
                        }
                    }
                }
            }
        }
    }
}

// =============================================================================
// Fixed 60px Erika 3-Segment Footer Navigation
// =============================================================================

#[component]
fn onboarding_footer(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: pref_footer_bar, width: 960, height: 60) {
            Row(gap: 0, padding_x: 24, padding_y: 0, width: 960, height: 60, align: center) {
                // Left segment (fixed 240px slot so center indicators never shift)
                Row(gap: 0, width: 240, height: 60, align: center) {
                    if draft.onboarding_step < 4 {
                        Button(
                            id: onb_footer_skip,
                            label: tr! {
                                "zh-Hans" => "跳过",
                                "zh-Hant" => "略過",
                                "en" => "Skip",
                                "ja" => "スキップ",
                                "ko" => "건너뛰기"
                            },
                            height: 34,
                            prominence: plain,
                            variant: topbar_doc_action,
                        ) => app.skip_onboarding()
                    }
                    Spacer
                }

                Spacer

                // Center segment: 5 clickable sharp rectangular step indicators (24×4 active, 8×4 idle)
                Row(gap: 2, height: 60, align: center) {
                    Button(
                        id: onb_dot_0,
                        label: tr! { "zh-Hans" => "步骤 1：欢迎", "zh-Hant" => "步驟 1：歡迎", "en" => "Step 1: Welcome", "ja" => "ステップ 1：ようこそ", "ko" => "1단계: 환영" },
                        height: 26,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(padding_x: 4, padding_y: 11, align: center) {
                            if draft.onboarding_step == 0 {
                                Stack(variant: active_accent_line, width: 24, height: 4) {}
                            } else {
                                Stack(variant: pref_rule_line, width: 8, height: 4) {}
                            }
                        }
                    } => draft.onboarding_step.set(0)

                    Button(
                        id: onb_dot_1,
                        label: tr! { "zh-Hans" => "步骤 2：工作区与快捷键", "zh-Hant" => "步驟 2：工作區與快捷鍵", "en" => "Step 2: Workspace & Shortcuts", "ja" => "ステップ 2：ワークスペースとショートカット", "ko" => "2단계: 작업 영역 및 단축키" },
                        height: 26,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(padding_x: 4, padding_y: 11, align: center) {
                            if draft.onboarding_step == 1 {
                                Stack(variant: active_accent_line, width: 24, height: 4) {}
                            } else {
                                Stack(variant: pref_rule_line, width: 8, height: 4) {}
                            }
                        }
                    } => draft.onboarding_step.set(1)

                    Button(
                        id: onb_dot_2,
                        label: tr! { "zh-Hans" => "步骤 3：可选功能", "zh-Hant" => "步驟 3：可選功能", "en" => "Step 3: Optional Features", "ja" => "ステップ 3：オプション機能", "ko" => "3단계: 선택 기능" },
                        height: 26,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(padding_x: 4, padding_y: 11, align: center) {
                            if draft.onboarding_step == 2 {
                                Stack(variant: active_accent_line, width: 24, height: 4) {}
                            } else {
                                Stack(variant: pref_rule_line, width: 8, height: 4) {}
                            }
                        }
                    } => draft.onboarding_step.set(2)

                    Button(
                        id: onb_dot_3,
                        label: tr! { "zh-Hans" => "步骤 4：默认笔触", "zh-Hant" => "步驟 4：預設筆觸", "en" => "Step 4: Default Brush", "ja" => "ステップ 4：既定のブラシ", "ko" => "4단계: 기본 브러시" },
                        height: 26,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(padding_x: 4, padding_y: 11, align: center) {
                            if draft.onboarding_step == 3 {
                                Stack(variant: active_accent_line, width: 24, height: 4) {}
                            } else {
                                Stack(variant: pref_rule_line, width: 8, height: 4) {}
                            }
                        }
                    } => draft.onboarding_step.set(3)

                    Button(
                        id: onb_dot_4,
                        label: tr! { "zh-Hans" => "步骤 5：就绪", "zh-Hant" => "步驟 5：就緒", "en" => "Step 5: Ready", "ja" => "ステップ 5：完了", "ko" => "5단계: 완료" },
                        height: 26,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(padding_x: 4, padding_y: 11, align: center) {
                            if draft.onboarding_step == 4 {
                                Stack(variant: active_accent_line, width: 24, height: 4) {}
                            } else {
                                Stack(variant: pref_rule_line, width: 8, height: 4) {}
                            }
                        }
                    } => draft.onboarding_step.set(4)
                }

                Spacer

                // Right segment (fixed 240px slot): Prev (hidden on Step 0) + Primary CTA (no arrow)
                Row(gap: 10, width: 240, height: 60, align: center) {
                    Spacer

                    if draft.onboarding_step > 0 {
                        Button(
                            id: onb_footer_prev,
                            label: tr! {
                                "zh-Hans" => "上一步",
                                "zh-Hant" => "上一步",
                                "en" => "Back",
                                "ja" => "戻る",
                                "ko" => "이전"
                            },
                            height: 34,
                            variant: sharp_btn,
                        ) => draft.onboarding_step.add(-1)
                    }

                    if draft.onboarding_step == 0 {
                        Button(
                            id: onb_footer_start_cfg,
                            label: tr! {
                                "zh-Hans" => "开始配置",
                                "zh-Hant" => "開始設定",
                                "en" => "Start Setup",
                                "ja" => "設定を開始",
                                "ko" => "설정 시작"
                            },
                            height: 34,
                            prominence: prominent,
                            default_focus: true,
                            variant: sharp_primary,
                        ) => draft.onboarding_step.set(1)
                    } else if draft.onboarding_step == 1 {
                        Button(
                            id: onb_footer_next_1,
                            label: tr! {
                                "zh-Hans" => "继续",
                                "zh-Hant" => "繼續",
                                "en" => "Continue",
                                "ja" => "次へ",
                                "ko" => "계속"
                            },
                            height: 34,
                            prominence: prominent,
                            default_focus: true,
                            variant: sharp_primary,
                        ) => draft.onboarding_step.set(2)
                    } else if draft.onboarding_step == 2 {
                        Button(
                            id: onb_footer_next_2,
                            label: tr! {
                                "zh-Hans" => "继续",
                                "zh-Hant" => "繼續",
                                "en" => "Continue",
                                "ja" => "次へ",
                                "ko" => "계속"
                            },
                            height: 34,
                            prominence: prominent,
                            default_focus: true,
                            variant: sharp_primary,
                        ) => draft.onboarding_step.set(3)
                    } else if draft.onboarding_step == 3 {
                        Button(
                            id: onb_footer_next_3,
                            label: tr! {
                                "zh-Hans" => "继续",
                                "zh-Hant" => "繼續",
                                "en" => "Continue",
                                "ja" => "次へ",
                                "ko" => "계속"
                            },
                            height: 34,
                            prominence: prominent,
                            default_focus: true,
                            variant: sharp_primary,
                        ) => draft.onboarding_step.set(4)
                    } else {
                        Button(
                            id: onb_footer_finish,
                            label: tr! {
                                "zh-Hans" => "开始创作",
                                "zh-Hant" => "開始創作",
                                "en" => "Start Creating",
                                "ja" => "制作を始める",
                                "ko" => "그리기 시작"
                            },
                            height: 34,
                            prominence: prominent,
                            default_focus: true,
                            variant: sharp_primary,
                        ) => app.complete_onboarding()
                    }
                }
            }
        }
    }
}
