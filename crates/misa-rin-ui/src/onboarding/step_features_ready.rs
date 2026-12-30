//! Onboarding Step 2 (Optional Features), Step 4 (Ready summary), and 3-segment Erika footer.

use super::{
    onboarding_feature_count_text, onboarding_feature_count_text_props,
    onboarding_feature_modules_short, onboarding_feature_modules_short_props,
    onboarding_layout_name, onboarding_layout_name_props, onboarding_mini_workspace,
    onboarding_mini_workspace_props, onboarding_shortcut_name, onboarding_shortcut_name_props,
};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

// =============================================================================
// Step 2: Optional Features (Left 495px Controls / Right 464px Live Preview)
// =============================================================================

#[component]
pub fn onboarding_step_optional_features(app: misarin::Client) -> impl View {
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

                // 4. Plugins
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

            // Right 464px Live Miniature Preview + 4-Segment Module Meter
            Stack(variant: pref_sidebar_bg, width: 464, height: 559) {
                Column(gap: 14, padding_x: 22, padding_y: 22, width: 464, height: 559, align: center) {
                    Spacer
                    onboarding_mini_workspace(app: app)

                    // 4-cell module status scale bar
                    Stack(variant: pref_table_frame, width: 420, height: 42) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 418, height: 40, align: center) {
                            onboarding_feature_count_text(app: app, compact: false)
                            Spacer
                            Row(gap: 6, align: center) {
                                if app.features.streamline {
                                    Stack(variant: active_accent_line, width: 26, height: 5) {}
                                } else {
                                    Stack(variant: text_guard_track, width: 26, height: 5) {}
                                }
                                if app.features.virtual_pressure {
                                    Stack(variant: active_accent_line, width: 26, height: 5) {}
                                } else {
                                    Stack(variant: text_guard_track, width: 26, height: 5) {}
                                }
                                if app.features.palette_area {
                                    Stack(variant: active_accent_line, width: 26, height: 5) {}
                                } else {
                                    Stack(variant: text_guard_track, width: 26, height: 5) {}
                                }
                                if app.features.plugins {
                                    Stack(variant: active_accent_line, width: 26, height: 5) {}
                                } else {
                                    Stack(variant: text_guard_track, width: 26, height: 5) {}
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
pub fn onboarding_step_ready(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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
                    height: 42,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 42, align: center) {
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
                    height: 42,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 42, align: center) {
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
                    height: 58,
                    variant: pref_search_hit_btn,
                ) {
                    Column(gap: 4, padding_x: 8, padding_y: 7, width: 439, height: 58, align: leading) {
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

                // 4. Left Toolbar -> Jump to Step 3
                Button(
                    id: onb_spec_toolbar,
                    label: tr! { "zh-Hans" => "左侧工具栏", "zh-Hant" => "左側工具列", "en" => "Left Toolbar", "ja" => "左ツールバー", "ko" => "왼쪽 도구 모음" },
                    width: fill,
                    height: 42,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 42, align: center) {
                        Text(content: tr! { "zh-Hans" => "左侧工具栏", "zh-Hant" => "左側工具列", "en" => "Left Toolbar", "ja" => "左ツールバー", "ko" => "왼쪽 도구 모음" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{v} / {t} 显示",
                                "zh-Hant" => "{v} / {t} 顯示",
                                "en" => "{v} / {t} shown",
                                "ja" => "{v} / {t} 表示",
                                "ko" => "{v} / {t} 표시";
                                v: app.toolbar.visible_count,
                                t: app.toolbar.total_count
                            },
                            style: code,
                            bold: true,
                            lines: 1,
                        )
                    }
                } => draft.onboarding_step.set(3)
                Divider

                // 5. Streamline Default -> Jump to Step 4
                Button(
                    id: onb_spec_streamline,
                    label: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Default Streamline", "ja" => "既定の流線補正", "ko" => "기본 스트림라인" },
                    width: fill,
                    height: 42,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 42, align: center) {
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
                } => draft.onboarding_step.set(4)
                Divider

                // 6. Virtual Pressure Default -> Jump to Step 4
                Button(
                    id: onb_spec_pressure,
                    label: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Default Virtual Pressure", "ja" => "既定の仮想筆圧", "ko" => "기본 가상 필압" },
                    width: fill,
                    height: 42,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 42, align: center) {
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
                } => draft.onboarding_step.set(4)
                Divider

                // 7. Stabilizer -> Jump to Step 4
                Button(
                    id: onb_spec_stabilizer,
                    label: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stabilizer", "ja" => "手ブレ補正", "ko" => "손떨림 보정" },
                    width: fill,
                    height: 42,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 42, align: center) {
                        Text(content: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stabilizer", "ja" => "手ブレ補正", "ko" => "손떨림 보정" }, style: body, emphasis: secondary, lines: 1)
                        Spacer
                        Text(
                            content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.stabilizer_pct },
                            style: code,
                            bold: true,
                            lines: 1,
                        )
                    }
                } => draft.onboarding_step.set(4)
                Divider

                // 8. Brush Size -> Jump to Step 4
                Button(
                    id: onb_spec_size,
                    label: tr! { "zh-Hans" => "画笔尺寸", "zh-Hant" => "畫筆尺寸", "en" => "Brush Size", "ja" => "ブラシサイズ", "ko" => "브러시 크기" },
                    width: fill,
                    height: 42,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 439, height: 42, align: center) {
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
                } => draft.onboarding_step.set(4)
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
// Fixed 60px Erika 3-Segment Footer Navigation
// =============================================================================

#[component]
pub fn onboarding_footer(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: pref_footer_bar, width: 960, height: 60) {
            Row(gap: 0, padding_x: 24, padding_y: 0, width: 960, height: 60, align: center) {
                // Left segment (fixed 240px slot so center indicators never shift)
                Row(gap: 0, width: 240, height: 60, align: center) {
                    if draft.onboarding_step < 5 {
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

                // Center segment: 6 clickable sharp rectangular step indicators (24×4 active, 8×4 idle)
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
                        label: tr! { "zh-Hans" => "步骤 4：左侧工具栏", "zh-Hant" => "步驟 4：左側工具列", "en" => "Step 4: Left Toolbar", "ja" => "ステップ 4：左ツールバー", "ko" => "4단계: 왼쪽 도구 모음" },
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
                        label: tr! { "zh-Hans" => "步骤 5：默认笔触", "zh-Hant" => "步驟 5：預設筆觸", "en" => "Step 5: Default Brush", "ja" => "ステップ 5：既定のブラシ", "ko" => "5단계: 기본 브러시" },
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

                    Button(
                        id: onb_dot_5,
                        label: tr! { "zh-Hans" => "步骤 6：就绪", "zh-Hant" => "步驟 6：就緒", "en" => "Step 6: Ready", "ja" => "ステップ 6：完了", "ko" => "6단계: 완료" },
                        height: 26,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(padding_x: 4, padding_y: 11, align: center) {
                            if draft.onboarding_step == 5 {
                                Stack(variant: active_accent_line, width: 24, height: 4) {}
                            } else {
                                Stack(variant: pref_rule_line, width: 8, height: 4) {}
                            }
                        }
                    } => draft.onboarding_step.set(5)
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
                    } else if draft.onboarding_step == 4 {
                        Button(
                            id: onb_footer_next_4,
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
                        ) => draft.onboarding_step.set(5)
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
