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

/// Exact `X / 5` enabled optional features counter covering all 32 boolean states.
#[component]
pub fn onboarding_feature_count_text(app: misarin::Client, compact: bool) -> impl View {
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
pub fn onboarding_feature_modules_short(app: misarin::Client) -> impl View {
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
