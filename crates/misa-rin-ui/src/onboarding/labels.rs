//! Shared localized display labels for workspace layouts, shortcut presets, and feature summaries.

use bern::prelude::*;
use misa_rin_protocol::misarin::{self, ShortcutPreset, WorkspaceLayout};

// =============================================================================
// Shared Live Display Helpers (Zero Fake Data, All 5 Locales)
// =============================================================================

#[component]
pub fn onboarding_layout_name(app: misarin::Client, secondary_emphasis: bool) -> impl View {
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
pub fn onboarding_shortcut_name(app: misarin::Client, secondary_emphasis: bool) -> impl View {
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

/// Exact `X / 4` enabled optional features counter.
#[component]
pub fn onboarding_feature_count_text(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Text(
                content: tr! {
                    "zh-Hans" => "{c} / 4 启用",
                    "zh-Hant" => "{c} / 4 啟用",
                    "en" => "{c} / 4 enabled",
                    "ja" => "{c} / 4 有効",
                    "ko" => "{c} / 4 사용";
                    c: app.features.enabled_count
                },
                style: callout,
                emphasis: secondary,
                lines: 1,
            )
        } else {
            Text(
                content: tr! {
                    "zh-Hans" => "已启用 {c} / 4 模块",
                    "zh-Hant" => "已啟用 {c} / 4 模組",
                    "en" => "{c} / 4 modules enabled",
                    "ja" => "{c} / 4 モジュール有効",
                    "ko" => "{c} / 4 모듈 사용 중";
                    c: app.features.enabled_count
                },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
        }
    }
}

#[component]
pub fn onboarding_feature_modules_short(app: misarin::Client) -> impl View {
    ui! {
        Text(
            content: tr! {
                "zh-Hans" => "{c}/4 模块",
                "zh-Hant" => "{c}/4 模組",
                "en" => "{c}/4 mod",
                "ja" => "{c}/4 機能",
                "ko" => "{c}/4 모듈";
                c: app.features.enabled_count
            },
            style: caption,
            emphasis: secondary,
            lines: 1,
        )
    }
}
