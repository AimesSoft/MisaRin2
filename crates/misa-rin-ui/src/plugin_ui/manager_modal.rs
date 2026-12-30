//! Plugin Manager & Store modal (`DialogKind::PluginManager`).

use crate::state::{PluginManagerTab, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, PluginSource};

/// Plugin Manager & Store modal (`DialogKind::PluginManager`).
#[component]
pub fn plugin_manager_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 700, height: 480) {
            Stack(variant: modal_surface, align: top_leading) {
                Column(gap: 10, padding: 16) {
                    Flow(gap: 8) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "插件管理",
                                "zh-Hant" => "外掛管理",
                                "en" => "Plugins",
                                "ja" => "プラグイン",
                                "ko" => "플러그인"
                            },
                            style: headline,
                        )
                        Picker(
                            id: pm_tab,
                            label: tr! {
                                "zh-Hans" => "视图",
                                "zh-Hant" => "檢視",
                                "en" => "Tab",
                                "ja" => "タブ",
                                "ko" => "탭"
                            },
                            value: draft.plugin_manager_tab,
                            style: segmented,
                            label_hidden: true,
                        )
                        Spacer
                        Button(
                            id: pm_install_btn,
                            label: tr! {
                                "zh-Hans" => "本地安装…",
                                "zh-Hant" => "本機安裝…",
                                "en" => "Install File…",
                                "ja" => "ファイルから追加…",
                                "ko" => "파일에서 설치…"
                            },
                            pick: draft.plugin_install_file,
                            files: ".msr .zip .mrplugin .json .mrb .kpp .bundle .myb .gpl .ase .aseprite",
                            variant: sharp_btn,
                        ) => draft.plugin_install_pick_trigger.add(1)
                        if draft.plugin_manager_tab == PluginManagerTab::Store {
                            Button(
                                id: pm_store_refresh_btn,
                                label: tr! {
                                    "zh-Hans" => "刷新",
                                    "zh-Hant" => "重新整理",
                                    "en" => "Refresh",
                                    "ja" => "更新",
                                    "ko" => "새로고침"
                                },
                                enabled: !app.plugins.store_loading,
                                variant: sharp_btn,
                            ) => app.refresh_plugin_store()
                        } else if draft.plugin_manager_tab == PluginManagerTab::Installed {
                            Button(
                                id: pm_refresh_btn,
                                label: tr! {
                                    "zh-Hans" => "刷新",
                                    "zh-Hant" => "重新整理",
                                    "en" => "Refresh",
                                    "ja" => "更新",
                                    "ko" => "새로고침"
                                },
                                variant: sharp_btn,
                            ) => app.refresh_plugins()
                        }
                        Button(
                            id: pm_close_btn,
                            label: tr! {
                                "zh-Hans" => "关闭",
                                "zh-Hant" => "關閉",
                                "en" => "Close",
                                "ja" => "閉じる",
                                "ko" => "닫기"
                            },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                    }

                    Divider

                    if draft.plugin_manager_tab == PluginManagerTab::Installed {
                        if !app.plugins.has_installed_plugins {
                            Spacer
                            Row(align: center) {
                                Spacer
                                Column(gap: 10, align: center) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "尚未安装插件",
                                            "zh-Hant" => "尚未安裝外掛",
                                            "en" => "No plugins installed",
                                            "ja" => "プラグインは未インストールです",
                                            "ko" => "설치된 플러그인이 없습니다"
                                        },
                                        style: subheadline,
                                        emphasis: secondary,
                                    )
                                    Button(
                                        id: pm_open_store_empty,
                                        label: tr! {
                                            "zh-Hans" => "前往插件商店",
                                            "zh-Hant" => "前往外掛商店",
                                            "en" => "Browse Store",
                                            "ja" => "ストアを見る",
                                            "ko" => "스토어 보기"
                                        },
                                        variant: sharp_primary,
                                    ) => draft.plugin_manager_tab.set(PluginManagerTab::Store)
                                }
                                Spacer
                            }
                            Spacer
                        } else {
                            ScrollView {
                                Column(gap: 8) {
                                    ForEach(items: app.plugins.items, key: id) |p| {
                                        Stack(variant: plugin_card_row) {
                                            Column(gap: 8, padding: 12) {
                                                Row(gap: 12, align: top) {
                                                    Image(
                                                        source: p.icon_url,
                                                        width: 44,
                                                        height: 44,
                                                        fit: contain,
                                                        label: p.title,
                                                    )
                                                    Column(gap: 4) {
                                                        Flow(gap: 6) {
                                                            Text(
                                                                content: p.title,
                                                                style: subheadline,
                                                                bold: true,
                                                                lines: 1,
                                                            )
                                                            if p.source == PluginSource::Bundled {
                                                                Stack(variant: sharp_tag) {
                                                                    Row(padding_x: 5, padding_y: 1, align: center) {
                                                                        Text(
                                                                            content: tr! {
                                                                                "zh-Hans" => "预装",
                                                                                "zh-Hant" => "預裝",
                                                                                "en" => "Bundled",
                                                                                "ja" => "標準",
                                                                                "ko" => "기본"
                                                                            },
                                                                            style: caption2,
                                                                            emphasis: secondary,
                                                                            lines: 1,
                                                                        )
                                                                    }
                                                                }
                                                            }
                                                            if p.kind == "palette_pack" || p.kind == "palette" {
                                                                Stack(variant: sharp_tag_accent) {
                                                                    Row(padding_x: 5, padding_y: 1, align: center) {
                                                                        Text(
                                                                            content: tr! {
                                                                                "zh-Hans" => "调色板",
                                                                                "zh-Hant" => "調色板",
                                                                                "en" => "Palette",
                                                                                "ja" => "パレット",
                                                                                "ko" => "팔레트"
                                                                            },
                                                                            style: caption2,
                                                                            lines: 1,
                                                                        )
                                                                    }
                                                                }
                                                                if p.color_count > 0 {
                                                                    Stack(variant: sharp_tag) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "{n} 色",
                                                                                    "zh-Hant" => "{n} 色",
                                                                                    "en" => "{n} colors",
                                                                                    "ja" => "{n} 色",
                                                                                    "ko" => "{n}색";
                                                                                    n: p.color_count
                                                                                },
                                                                                style: caption2,
                                                                                emphasis: secondary,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                }
                                                            } else if p.kind != "plugin" {
                                                                if p.brush_format == "mrb" {
                                                                    Stack(variant: sharp_tag_accent) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "MisaRin 笔刷",
                                                                                    "zh-Hant" => "MisaRin 筆刷",
                                                                                    "en" => "MisaRin Brushes",
                                                                                    "ja" => "MisaRin ブラシ",
                                                                                    "ko" => "MisaRin 브러시"
                                                                                },
                                                                                style: caption2,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                } else if p.brush_format == "mixed" {
                                                                    Stack(variant: sharp_tag_accent) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "混合笔刷",
                                                                                    "zh-Hant" => "混合筆刷",
                                                                                    "en" => "Mixed Brushes",
                                                                                    "ja" => "混合ブラシ",
                                                                                    "ko" => "혼합 브러시"
                                                                                },
                                                                                style: caption2,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                } else if p.brush_format != "" {
                                                                    Stack(variant: sharp_tag_accent) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "KPP 笔刷包",
                                                                                    "zh-Hant" => "KPP 筆刷包",
                                                                                    "en" => "KPP Brushes",
                                                                                    "ja" => "KPP ブラシ",
                                                                                    "ko" => "KPP 브러시"
                                                                                },
                                                                                style: caption2,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                } else if p.kind != "" {
                                                                    Stack(variant: sharp_tag_accent) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "笔刷包",
                                                                                    "zh-Hant" => "筆刷包",
                                                                                    "en" => "Brush Pack",
                                                                                    "ja" => "ブラシパック",
                                                                                    "ko" => "브러시 팩"
                                                                                },
                                                                                style: caption2,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                }
                                                                if p.brush_count > 0 {
                                                                    Stack(variant: sharp_tag) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "{n} 支",
                                                                                    "zh-Hant" => "{n} 支",
                                                                                    "en" => "{n} brushes",
                                                                                    "ja" => "{n} 本",
                                                                                    "ko" => "{n}개";
                                                                                    n: p.brush_count
                                                                                },
                                                                                style: caption2,
                                                                                emphasis: secondary,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        Text(
                                                            content: tr! {
                                                                "zh-Hans" => "v{ver} · {author}",
                                                                "zh-Hant" => "v{ver} · {author}",
                                                                "en" => "v{ver} · {author}",
                                                                "ja" => "v{ver} · {author}",
                                                                "ko" => "v{ver} · {author}";
                                                                ver: p.version,
                                                                author: p.author
                                                            },
                                                            style: caption2,
                                                            emphasis: secondary,
                                                            lines: 1,
                                                        )
                                                        if p.description != "" {
                                                            Text(
                                                                content: p.description,
                                                                style: caption,
                                                                emphasis: secondary,
                                                                lines: 2,
                                                            )
                                                        }
                                                        if p.has_error {
                                                            Label(
                                                                title: p.error_message,
                                                                icon: "exclamationmark.triangle",
                                                                style: caption2,
                                                                color: status.error,
                                                            )
                                                        }
                                                    }
                                                    Spacer
                                                    Row(gap: 8, align: center) {
                                                        Tooltip(
                                                            content: tr! {
                                                                "zh-Hans" => "了解详情",
                                                                "zh-Hant" => "了解詳情",
                                                                "en" => "Details",
                                                                "ja" => "詳細",
                                                                "ko" => "자세히"
                                                            },
                                                        ) {
                                                            IconButton(
                                                                id: pm_installed_detail,
                                                                icon: "assets/icons/info.svg",
                                                                font_size: 14,
                                                                height: 26,
                                                                prominence: plain,
                                                                variant: sharp_tool,
                                                                label: tr! {
                                                                    "zh-Hans" => "了解详情",
                                                                    "zh-Hant" => "了解詳情",
                                                                    "en" => "Details",
                                                                    "ja" => "詳細",
                                                                    "ko" => "자세히"
                                                                },
                                                            ) => app.open_plugin_detail(p.id)
                                                        }
                                                        Switch(
                                                            id: pm_toggle,
                                                            label: p.title,
                                                            label_hidden: true,
                                                            checked: p.enabled,
                                                        ) => app.set_plugin_enabled(p.id, p.enabled)
                                                        if p.source == PluginSource::User {
                                                            Button(
                                                                id: pm_uninstall,
                                                                label: tr! {
                                                                    "zh-Hans" => "卸载",
                                                                    "zh-Hant" => "解除安裝",
                                                                    "en" => "Uninstall",
                                                                    "ja" => "削除",
                                                                    "ko" => "제거"
                                                                },
                                                                role: destructive,
                                                                variant: sharp_btn,
                                                            ) => app.uninstall_plugin(p.id)
                                                        }
                                                    }
                                                }

                                                if p.enabled {
                                                    Flow(gap: 6) {
                                                        ForEach(items: p.menus, key: id) |m| {
                                                            if m.plugin_id == "minecraft-bedrock-3d" && m.action_id == "import_model" {
                                                                Button(
                                                                    id: pm_menu_import_bedrock,
                                                                    label: m.label,
                                                                    pick: draft.plugin_bedrock_import_file,
                                                                    files: ".json",
                                                                    variant: sharp_micro,
                                                                ) => draft.plugin_bedrock_import_trigger.add(1)
                                                            } else {
                                                                Button(
                                                                    id: pm_menu_launch,
                                                                    label: m.label,
                                                                    variant: sharp_micro,
                                                                ) => app.invoke_plugin_menu(m.plugin_id, m.action_id, "{}")
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if draft.plugin_manager_tab == PluginManagerTab::Store {
                        Flow(gap: 6) {
                            if draft.plugin_store_filter == "all" {
                                Button(
                                    id: pm_filter_all_on,
                                    label: tr! {
                                        "zh-Hans" => "全部",
                                        "zh-Hant" => "全部",
                                        "en" => "All",
                                        "ja" => "すべて",
                                        "ko" => "전체"
                                    },
                                    height: 24,
                                    variant: sharp_primary,
                                ) => draft.plugin_store_filter.set("all")
                            } else {
                                Button(
                                    id: pm_filter_all_off,
                                    label: tr! {
                                        "zh-Hans" => "全部",
                                        "zh-Hant" => "全部",
                                        "en" => "All",
                                        "ja" => "すべて",
                                        "ko" => "전체"
                                    },
                                    height: 24,
                                    variant: sharp_btn,
                                ) => draft.plugin_store_filter.set("all")
                            }
                            if draft.plugin_store_filter == "plugin" {
                                Button(
                                    id: pm_filter_plugin_on,
                                    label: tr! {
                                        "zh-Hans" => "脚本插件",
                                        "zh-Hant" => "指令碼外掛",
                                        "en" => "Script Plugins",
                                        "ja" => "スクリプトプラグイン",
                                        "ko" => "스크립트 플러그인"
                                    },
                                    height: 24,
                                    variant: sharp_primary,
                                ) => draft.plugin_store_filter.set("plugin")
                            } else {
                                Button(
                                    id: pm_filter_plugin_off,
                                    label: tr! {
                                        "zh-Hans" => "脚本插件",
                                        "zh-Hant" => "指令碼外掛",
                                        "en" => "Script Plugins",
                                        "ja" => "スクリプトプラグイン",
                                        "ko" => "스크립트 플러그인"
                                    },
                                    height: 24,
                                    variant: sharp_btn,
                                ) => draft.plugin_store_filter.set("plugin")
                            }
                            if draft.plugin_store_filter == "brush" {
                                Button(
                                    id: pm_filter_brush_on,
                                    label: tr! {
                                        "zh-Hans" => "笔刷包",
                                        "zh-Hant" => "筆刷包",
                                        "en" => "Brush Packs",
                                        "ja" => "ブラシパック",
                                        "ko" => "브러시 팩"
                                    },
                                    height: 24,
                                    variant: sharp_primary,
                                ) => draft.plugin_store_filter.set("brush")
                            } else {
                                Button(
                                    id: pm_filter_brush_off,
                                    label: tr! {
                                        "zh-Hans" => "笔刷包",
                                        "zh-Hant" => "筆刷包",
                                        "en" => "Brush Packs",
                                        "ja" => "ブラシパック",
                                        "ko" => "브러시 팩"
                                    },
                                    height: 24,
                                    variant: sharp_btn,
                                ) => draft.plugin_store_filter.set("brush")
                            }
                            if draft.plugin_store_filter == "palette" {
                                Button(
                                    id: pm_filter_palette_on,
                                    label: tr! {
                                        "zh-Hans" => "调色板",
                                        "zh-Hant" => "調色板",
                                        "en" => "Palettes",
                                        "ja" => "パレット",
                                        "ko" => "팔레트"
                                    },
                                    height: 24,
                                    variant: sharp_primary,
                                ) => draft.plugin_store_filter.set("palette")
                            } else {
                                Button(
                                    id: pm_filter_palette_off,
                                    label: tr! {
                                        "zh-Hans" => "调色板",
                                        "zh-Hant" => "調色板",
                                        "en" => "Palettes",
                                        "ja" => "パレット",
                                        "ko" => "팔레트"
                                    },
                                    height: 24,
                                    variant: sharp_btn,
                                ) => draft.plugin_store_filter.set("palette")
                            }
                            Spacer
                        }

                        if app.plugins.store_error != "" {
                            Stack(variant: plugin_notice_bar) {
                                Row(gap: 8, padding_x: 10, padding_y: 6, align: center) {
                                    Label(
                                        title: app.plugins.store_error,
                                        icon: "exclamationmark.triangle",
                                        style: caption,
                                        color: status.error,
                                    )
                                    Spacer
                                    Button(
                                        id: pm_store_retry,
                                        label: tr! {
                                            "zh-Hans" => "重试",
                                            "zh-Hant" => "重試",
                                            "en" => "Retry",
                                            "ja" => "再試行",
                                            "ko" => "다시 시도"
                                        },
                                        variant: sharp_micro,
                                    ) => app.refresh_plugin_store()
                                }
                            }
                        }

                        if app.plugins.store_loading && !app.plugins.has_store_items {
                            Spacer
                            Row(align: center) {
                                Spacer
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "正在加载插件目录…",
                                        "zh-Hant" => "正在載入外掛目錄…",
                                        "en" => "Loading plugins…",
                                        "ja" => "読み込み中…",
                                        "ko" => "불러오는 중…"
                                    },
                                    style: subheadline,
                                    emphasis: secondary,
                                )
                                Spacer
                            }
                            Spacer
                        } else if !app.plugins.has_store_items {
                            Spacer
                            Row(align: center) {
                                Spacer
                                Column(gap: 10, align: center) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "暂无可用插件",
                                            "zh-Hant" => "尚無可用外掛",
                                            "en" => "No plugins available",
                                            "ja" => "利用可能なプラグインはありません",
                                            "ko" => "사용 가능한 플러그인이 없습니다"
                                        },
                                        style: subheadline,
                                        emphasis: secondary,
                                    )
                                    Button(
                                        id: pm_store_load_btn,
                                        label: tr! {
                                            "zh-Hans" => "刷新商店",
                                            "zh-Hant" => "重新整理商店",
                                            "en" => "Refresh Store",
                                            "ja" => "ストアを更新",
                                            "ko" => "스토어 새로고침"
                                        },
                                        variant: sharp_primary,
                                    ) => app.refresh_plugin_store()
                                }
                                Spacer
                            }
                            Spacer
                        } else {
                            ScrollView {
                                Column(gap: 8) {
                                    ForEach(items: app.plugins.store_items, key: id) |item| {
                                        if draft.plugin_store_filter == "all"
                                            || (draft.plugin_store_filter == "plugin" && (item.kind == "plugin" || item.kind == ""))
                                            || (draft.plugin_store_filter == "palette" && (item.kind == "palette_pack" || item.kind == "palette" || item.category == "palette"))
                                            || (draft.plugin_store_filter == "brush" && item.kind != "plugin" && item.kind != "" && item.kind != "palette_pack" && item.kind != "palette" && item.category != "palette")
                                        {
                                            Stack(variant: plugin_card_row) {
                                                Column(gap: 6, padding: 12) {
                                                    Row(gap: 12, align: top) {
                                                        Image(
                                                            source: item.icon_url,
                                                            width: 44,
                                                            height: 44,
                                                            fit: contain,
                                                            label: item.title,
                                                        )
                                                        Column(gap: 4) {
                                                            Flow(gap: 6) {
                                                                Text(
                                                                    content: item.title,
                                                                    style: subheadline,
                                                                    bold: true,
                                                                    lines: 1,
                                                                )
                                                                if item.kind == "palette_pack" || item.kind == "palette" || item.category == "palette" {
                                                                    Stack(variant: sharp_tag_accent) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "调色板",
                                                                                    "zh-Hant" => "調色板",
                                                                                    "en" => "Palette",
                                                                                    "ja" => "パレット",
                                                                                    "ko" => "팔레트"
                                                                                },
                                                                                style: caption2,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                    if item.color_count > 0 {
                                                                        Stack(variant: sharp_tag) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "{n} 色",
                                                                                        "zh-Hant" => "{n} 色",
                                                                                        "en" => "{n} colors",
                                                                                        "ja" => "{n} 色",
                                                                                        "ko" => "{n}색";
                                                                                        n: item.color_count
                                                                                    },
                                                                                    style: caption2,
                                                                                    emphasis: secondary,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    }
                                                                } else if item.kind != "plugin" {
                                                                    if item.brush_format == "mrb" {
                                                                        Stack(variant: sharp_tag_accent) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "MisaRin 笔刷",
                                                                                        "zh-Hant" => "MisaRin 筆刷",
                                                                                        "en" => "MisaRin Brushes",
                                                                                        "ja" => "MisaRin ブラシ",
                                                                                        "ko" => "MisaRin 브러시"
                                                                                    },
                                                                                    style: caption2,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    } else if item.brush_format == "mixed" {
                                                                        Stack(variant: sharp_tag_accent) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "混合笔刷",
                                                                                        "zh-Hant" => "混合筆刷",
                                                                                        "en" => "Mixed Brushes",
                                                                                        "ja" => "混合ブラシ",
                                                                                        "ko" => "혼합 브러시"
                                                                                    },
                                                                                    style: caption2,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    } else if item.brush_format != "" {
                                                                        Stack(variant: sharp_tag_accent) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "KPP 笔刷包",
                                                                                        "zh-Hant" => "KPP 筆刷包",
                                                                                        "en" => "KPP Brushes",
                                                                                        "ja" => "KPP ブラシ",
                                                                                        "ko" => "KPP 브러시"
                                                                                    },
                                                                                    style: caption2,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    } else if item.kind != "" {
                                                                        Stack(variant: sharp_tag_accent) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "笔刷包",
                                                                                        "zh-Hant" => "筆刷包",
                                                                                        "en" => "Brush Pack",
                                                                                        "ja" => "ブラシパック",
                                                                                        "ko" => "브러시 팩"
                                                                                    },
                                                                                    style: caption2,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    }
                                                                    if item.brush_count > 0 {
                                                                        Stack(variant: sharp_tag) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "{n} 支",
                                                                                        "zh-Hant" => "{n} 支",
                                                                                        "en" => "{n} brushes",
                                                                                        "ja" => "{n} 本",
                                                                                        "ko" => "{n}개";
                                                                                        n: item.brush_count
                                                                                    },
                                                                                    style: caption2,
                                                                                    emphasis: secondary,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "v{ver} · {author} · {size}",
                                                                    "zh-Hant" => "v{ver} · {author} · {size}",
                                                                    "en" => "v{ver} · {author} · {size}",
                                                                    "ja" => "v{ver} · {author} · {size}",
                                                                    "ko" => "v{ver} · {author} · {size}";
                                                                    ver: item.version,
                                                                    author: item.author,
                                                                    size: item.size_label
                                                                },
                                                                style: caption2,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                            if item.description != "" {
                                                                Text(
                                                                    content: item.description,
                                                                    style: caption,
                                                                    emphasis: secondary,
                                                                    lines: 2,
                                                                )
                                                            }
                                                            if item.error_message != "" {
                                                                Label(
                                                                    title: item.error_message,
                                                                    icon: "exclamationmark.triangle",
                                                                    style: caption2,
                                                                    color: status.error,
                                                                )
                                                            }
                                                        }
                                                        Spacer
                                                        Row(gap: 6, align: center) {
                                                            Tooltip(
                                                                content: tr! {
                                                                    "zh-Hans" => "了解详情",
                                                                    "zh-Hant" => "了解詳情",
                                                                    "en" => "Details",
                                                                    "ja" => "詳細",
                                                                    "ko" => "자세히"
                                                                },
                                                            ) {
                                                                IconButton(
                                                                    id: pm_store_detail,
                                                                    icon: "assets/icons/info.svg",
                                                                    font_size: 14,
                                                                    height: 26,
                                                                    prominence: plain,
                                                                    variant: sharp_tool,
                                                                    label: tr! {
                                                                        "zh-Hans" => "了解详情",
                                                                        "zh-Hant" => "了解詳情",
                                                                        "en" => "Details",
                                                                        "ja" => "詳細",
                                                                        "ko" => "자세히"
                                                                    },
                                                                ) => app.open_plugin_detail(item.id)
                                                            }
                                                            if item.installing {
                                                                Button(
                                                                    id: pm_store_installing,
                                                                    label: tr! {
                                                                        "zh-Hans" => "安装中…",
                                                                        "zh-Hant" => "安裝中…",
                                                                        "en" => "Installing…",
                                                                        "ja" => "インストール中…",
                                                                        "ko" => "설치 중…"
                                                                    },
                                                                    enabled: false,
                                                                    variant: sharp_btn,
                                                                ) => app.refresh_plugin_store()
                                                            } else if item.update_available {
                                                                Button(
                                                                    id: pm_store_update,
                                                                    label: tr! {
                                                                        "zh-Hans" => "更新",
                                                                        "zh-Hant" => "更新",
                                                                        "en" => "Update",
                                                                        "ja" => "更新",
                                                                        "ko" => "업데이트"
                                                                    },
                                                                    variant: sharp_primary,
                                                                ) => app.install_store_plugin(item.id)
                                                            } else if item.installed {
                                                                Stack(variant: sharp_tag_success) {
                                                                    Row(padding_x: 7, padding_y: 3, align: center) {
                                                                        Text(
                                                                            content: tr! {
                                                                                "zh-Hans" => "已安装",
                                                                                "zh-Hant" => "已安裝",
                                                                                "en" => "Installed",
                                                                                "ja" => "導入済み",
                                                                                "ko" => "설치됨"
                                                                            },
                                                                            style: caption2,
                                                                            color: status.success,
                                                                            lines: 1,
                                                                        )
                                                                    }
                                                                }
                                                            } else {
                                                                Button(
                                                                    id: pm_store_install,
                                                                    label: tr! {
                                                                        "zh-Hans" => "安装",
                                                                        "zh-Hant" => "安裝",
                                                                        "en" => "Install",
                                                                        "ja" => "インストール",
                                                                        "ko" => "설치"
                                                                    },
                                                                    variant: sharp_primary,
                                                                ) => app.install_store_plugin(item.id)
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        ScrollView {
                            Column(gap: 10) {
                                Row(gap: 6, align: center) {
                                    if draft.plugin_upload_kind == "palette" {
                                        Button(
                                            id: pm_up_kind_brush_off,
                                            label: tr! {
                                                "zh-Hans" => "笔刷包",
                                                "zh-Hant" => "筆刷包",
                                                "en" => "Brush Pack",
                                                "ja" => "ブラシパック",
                                                "ko" => "브러시 팩"
                                            },
                                            height: 26,
                                            variant: sharp_btn,
                                        ) => draft.plugin_upload_kind.set("brush")
                                        Button(
                                            id: pm_up_kind_palette_on,
                                            label: tr! {
                                                "zh-Hans" => "调色板",
                                                "zh-Hant" => "調色板",
                                                "en" => "Palette",
                                                "ja" => "パレット",
                                                "ko" => "팔레트"
                                            },
                                            height: 26,
                                            variant: sharp_primary,
                                        ) => draft.plugin_upload_kind.set("palette")
                                    } else {
                                        Button(
                                            id: pm_up_kind_brush_on,
                                            label: tr! {
                                                "zh-Hans" => "笔刷包",
                                                "zh-Hant" => "筆刷包",
                                                "en" => "Brush Pack",
                                                "ja" => "ブラシパック",
                                                "ko" => "브러시 팩"
                                            },
                                            height: 26,
                                            variant: sharp_primary,
                                        ) => draft.plugin_upload_kind.set("brush")
                                        Button(
                                            id: pm_up_kind_palette_off,
                                            label: tr! {
                                                "zh-Hans" => "调色板",
                                                "zh-Hant" => "調色板",
                                                "en" => "Palette",
                                                "ja" => "パレット",
                                                "ko" => "팔레트"
                                            },
                                            height: 26,
                                            variant: sharp_btn,
                                        ) => draft.plugin_upload_kind.set("palette")
                                    }
                                    Spacer
                                }

                                if draft.plugin_upload_kind == "palette" {
                                    Row(gap: 6, align: center) {
                                        if draft.palette_upload_use_active {
                                            Button(
                                                id: pm_up_pal_act_on,
                                                label: tr! {
                                                    "zh-Hans" => "使用当前激活调色板",
                                                    "zh-Hant" => "使用目前啟用調色板",
                                                    "en" => "Active Palette",
                                                    "ja" => "現在のパレット",
                                                    "ko" => "현재 활성 팔레트"
                                                },
                                                height: 26,
                                                variant: sharp_primary,
                                            ) => draft.palette_upload_use_active.set(true)
                                            Button(
                                                id: pm_up_pal_file_off,
                                                label: tr! {
                                                    "zh-Hans" => "选择本地色板文件",
                                                    "zh-Hant" => "選擇本機色板檔案",
                                                    "en" => "Local Palette File",
                                                    "ja" => "ローカルパレット",
                                                    "ko" => "로컬 팔레트 파일"
                                                },
                                                height: 26,
                                                variant: sharp_btn,
                                            ) => draft.palette_upload_use_active.set(false)
                                        } else {
                                            Button(
                                                id: pm_up_pal_act_off,
                                                label: tr! {
                                                    "zh-Hans" => "使用当前激活调色板",
                                                    "zh-Hant" => "使用目前啟用調色板",
                                                    "en" => "Active Palette",
                                                    "ja" => "現在のパレット",
                                                    "ko" => "현재 활성 팔레트"
                                                },
                                                height: 26,
                                                variant: sharp_btn,
                                            ) => draft.palette_upload_use_active.set(true)
                                            Button(
                                                id: pm_up_pal_file_on,
                                                label: tr! {
                                                    "zh-Hans" => "选择本地色板文件",
                                                    "zh-Hant" => "選擇本機色板檔案",
                                                    "en" => "Local Palette File",
                                                    "ja" => "ローカルパレット",
                                                    "ko" => "로컬 팔레트 파일"
                                                },
                                                height: 26,
                                                variant: sharp_primary,
                                            ) => draft.palette_upload_use_active.set(false)
                                        }
                                        Spacer
                                        if draft.palette_upload_use_active && app.color.active_palette_name != "" {
                                            Stack(variant: sharp_tag) {
                                                Row(padding_x: 6, padding_y: 2, align: center) {
                                                    Text(
                                                        content: app.color.active_palette_name,
                                                        style: caption2,
                                                        emphasis: secondary,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        }
                                    }

                                    if !draft.palette_upload_use_active {
                                        Row(gap: 8, align: center) {
                                            Button(
                                                id: pm_up_pick_pal_file,
                                                label: tr! {
                                                    "zh-Hans" => "选择色板文件…",
                                                    "zh-Hant" => "選擇色板檔案…",
                                                    "en" => "Choose File…",
                                                    "ja" => "ファイルを選択…",
                                                    "ko" => "파일 선택…"
                                                },
                                                pick: draft.palette_upload_source_file,
                                                files: ".json .gpl .ase .aseprite",
                                                variant: sharp_btn,
                                            ) => draft.palette_upload_source_pick_trigger.add(1)
                                            if draft.palette_upload_source_path != "" {
                                                Text(
                                                    content: draft.palette_upload_source_path,
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                            } else {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => ".json / .gpl / .ase",
                                                        "zh-Hant" => ".json / .gpl / .ase",
                                                        "en" => ".json / .gpl / .ase",
                                                        "ja" => ".json / .gpl / .ase",
                                                        "ko" => ".json / .gpl / .ase"
                                                    },
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                            }
                                            Spacer
                                        }
                                    }
                                } else {
                                    Row(gap: 6, align: center) {
                                        if draft.brush_upload_use_selected {
                                            Button(
                                                id: pm_up_src_sel_on,
                                                label: tr! {
                                                    "zh-Hans" => "使用当前选中笔刷 (.mrb)",
                                                    "zh-Hant" => "使用目前選取筆刷 (.mrb)",
                                                    "en" => "Selected Brush (.mrb)",
                                                    "ja" => "選択中のブラシ (.mrb)",
                                                    "ko" => "선택한 브러시 (.mrb)"
                                                },
                                                height: 26,
                                                variant: sharp_primary,
                                            ) => draft.brush_upload_use_selected.set(true)
                                            Button(
                                                id: pm_up_src_file_off,
                                                label: tr! {
                                                    "zh-Hans" => "选择本地笔刷文件",
                                                    "zh-Hant" => "選擇本機筆刷檔案",
                                                    "en" => "Local Brush File",
                                                    "ja" => "ローカルブラシファイル",
                                                    "ko" => "로컬 브러시 파일"
                                                },
                                                height: 26,
                                                variant: sharp_btn,
                                            ) => draft.brush_upload_use_selected.set(false)
                                        } else {
                                            Button(
                                                id: pm_up_src_sel_off,
                                                label: tr! {
                                                    "zh-Hans" => "使用当前选中笔刷 (.mrb)",
                                                    "zh-Hant" => "使用目前選取筆刷 (.mrb)",
                                                    "en" => "Selected Brush (.mrb)",
                                                    "ja" => "選択中のブラシ (.mrb)",
                                                    "ko" => "선택한 브러시 (.mrb)"
                                                },
                                                height: 26,
                                                variant: sharp_btn,
                                            ) => draft.brush_upload_use_selected.set(true)
                                            Button(
                                                id: pm_up_src_file_on,
                                                label: tr! {
                                                    "zh-Hans" => "选择本地笔刷文件",
                                                    "zh-Hant" => "選擇本機筆刷檔案",
                                                    "en" => "Local Brush File",
                                                    "ja" => "ローカルブラシファイル",
                                                    "ko" => "로컬 브러시 파일"
                                                },
                                                height: 26,
                                                variant: sharp_primary,
                                            ) => draft.brush_upload_use_selected.set(false)
                                        }
                                        Spacer
                                        if draft.brush_upload_use_selected && app.selected_brush_name != "" {
                                            Stack(variant: sharp_tag) {
                                                Row(padding_x: 6, padding_y: 2, align: center) {
                                                    Text(
                                                        content: app.selected_brush_name,
                                                        style: caption2,
                                                        emphasis: secondary,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        }
                                    }

                                    if !draft.brush_upload_use_selected {
                                        Row(gap: 8, align: center) {
                                            Button(
                                                id: pm_up_pick_file,
                                                label: tr! {
                                                    "zh-Hans" => "选择笔刷文件…",
                                                    "zh-Hant" => "選擇筆刷檔案…",
                                                    "en" => "Choose File…",
                                                    "ja" => "ファイルを選択…",
                                                    "ko" => "파일 선택…"
                                                },
                                                pick: draft.brush_upload_source_file,
                                                files: ".mrb .kpp .bundle .myb",
                                                variant: sharp_btn,
                                            ) => draft.brush_upload_source_pick_trigger.add(1)
                                            if draft.brush_upload_source_path != "" {
                                                Text(
                                                    content: draft.brush_upload_source_path,
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                            } else {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => ".mrb / .kpp / .bundle / .myb",
                                                        "zh-Hant" => ".mrb / .kpp / .bundle / .myb",
                                                        "en" => ".mrb / .kpp / .bundle / .myb",
                                                        "ja" => ".mrb / .kpp / .bundle / .myb",
                                                        "ko" => ".mrb / .kpp / .bundle / .myb"
                                                    },
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                            }
                                            Spacer
                                        }
                                    }
                                }

                                Row(gap: 8, align: center) {
                                    TextInput(
                                        id: pm_up_id,
                                        label: tr! {
                                            "zh-Hans" => "ID",
                                            "zh-Hant" => "ID",
                                            "en" => "ID",
                                            "ja" => "ID",
                                            "ko" => "ID"
                                        },
                                        value: draft.brush_upload_id,
                                        prompt: tr! {
                                            "zh-Hans" => "my-brush-pack",
                                            "zh-Hant" => "my-brush-pack",
                                            "en" => "my-brush-pack",
                                            "ja" => "my-brush-pack",
                                            "ko" => "my-brush-pack"
                                        },
                                    )
                                    TextInput(
                                        id: pm_up_name,
                                        label: tr! {
                                            "zh-Hans" => "名称",
                                            "zh-Hant" => "名稱",
                                            "en" => "Name",
                                            "ja" => "名前",
                                            "ko" => "이름"
                                        },
                                        value: draft.brush_upload_name,
                                        prompt: tr! {
                                            "zh-Hans" => "笔刷包名称",
                                            "zh-Hant" => "筆刷包名稱",
                                            "en" => "Brush pack name",
                                            "ja" => "ブラシパック名",
                                            "ko" => "브러시 팩 이름"
                                        },
                                    )
                                }

                                Row(gap: 8, align: center) {
                                    TextInput(
                                        id: pm_up_author,
                                        label: tr! {
                                            "zh-Hans" => "作者",
                                            "zh-Hant" => "作者",
                                            "en" => "Author",
                                            "ja" => "作者",
                                            "ko" => "작성자"
                                        },
                                        value: draft.brush_upload_author,
                                    )
                                    TextInput(
                                        id: pm_up_version,
                                        label: tr! {
                                            "zh-Hans" => "版本",
                                            "zh-Hant" => "版本",
                                            "en" => "Version",
                                            "ja" => "バージョン",
                                            "ko" => "버전"
                                        },
                                        value: draft.brush_upload_version,
                                        prompt: tr! {
                                            "zh-Hans" => "1.0.0",
                                            "zh-Hant" => "1.0.0",
                                            "en" => "1.0.0",
                                            "ja" => "1.0.0",
                                            "ko" => "1.0.0"
                                        },
                                    )
                                }

                                TextInput(
                                    id: pm_up_desc,
                                    label: tr! {
                                        "zh-Hans" => "简介",
                                        "zh-Hant" => "簡介",
                                        "en" => "Description",
                                        "ja" => "説明",
                                        "ko" => "설명"
                                    },
                                    value: draft.brush_upload_description,
                                )

                                TextInput(
                                    id: pm_up_target,
                                    label: tr! {
                                        "zh-Hans" => "目标仓库或上传地址",
                                        "zh-Hant" => "目標倉庫或上傳位址",
                                        "en" => "Repository Path or Upload URL",
                                        "ja" => "リポジトリパスまたは送信先 URL",
                                        "ko" => "저장소 경로 또는 업로드 URL"
                                    },
                                    value: draft.brush_upload_target_dir,
                                    prompt: tr! {
                                        "zh-Hans" => "本地 misarin2_plugin 路径 / 上传 URL（留空导出 .msr）",
                                        "zh-Hant" => "本機 misarin2_plugin 路徑 / 上傳 URL（留空匯出 .msr）",
                                        "en" => "Local misarin2_plugin path or upload URL (empty exports .msr)",
                                        "ja" => "misarin2_plugin パスまたは URL（空欄で .msr 書出）",
                                        "ko" => "로컬 misarin2_plugin 경로 또는 URL (비우면 .msr 내보내기)"
                                    },
                                )

                                Row(gap: 8, align: center) {
                                    Spacer
                                    if app.plugins.brush_upload_busy {
                                        Button(
                                            id: pm_up_submit_busy,
                                            label: tr! {
                                                "zh-Hans" => "处理中…",
                                                "zh-Hant" => "處理中…",
                                                "en" => "Uploading…",
                                                "ja" => "処理中…",
                                                "ko" => "처리 중…"
                                            },
                                            enabled: false,
                                            variant: sharp_primary,
                                        ) => app.refresh_plugins()
                                    } else if draft.plugin_upload_kind == "palette" {
                                        Button(
                                            id: pm_up_submit_pal,
                                            label: tr! {
                                                "zh-Hans" => "打包并上传",
                                                "zh-Hant" => "打包並上傳",
                                                "en" => "Package & Upload",
                                                "ja" => "パッケージして投稿",
                                                "ko" => "패키지 및 업로드"
                                            },
                                            variant: sharp_primary,
                                        ) => app.upload_palette_to_plugin_repo(
                                            draft.brush_upload_id,
                                            draft.brush_upload_name,
                                            draft.brush_upload_author,
                                            draft.brush_upload_version,
                                            draft.brush_upload_description,
                                            draft.palette_upload_source_path,
                                            draft.palette_upload_use_active,
                                            draft.brush_upload_target_dir,
                                        )
                                    } else {
                                        Button(
                                            id: pm_up_submit,
                                            label: tr! {
                                                "zh-Hans" => "打包并上传",
                                                "zh-Hant" => "打包並上傳",
                                                "en" => "Package & Upload",
                                                "ja" => "パッケージして投稿",
                                                "ko" => "패키지 및 업로드"
                                            },
                                            variant: sharp_primary,
                                        ) => app.upload_brush_to_plugin_repo(
                                            draft.brush_upload_id,
                                            draft.brush_upload_name,
                                            draft.brush_upload_author,
                                            draft.brush_upload_version,
                                            draft.brush_upload_description,
                                            draft.brush_upload_source_path,
                                            draft.brush_upload_use_selected,
                                            draft.brush_upload_target_dir,
                                        )
                                    }
                                }

                                if app.plugins.brush_upload_error != "" {
                                    Stack(variant: plugin_notice_bar) {
                                        Row(gap: 8, padding_x: 10, padding_y: 6, align: center) {
                                            Label(
                                                title: app.plugins.brush_upload_error,
                                                icon: "exclamationmark.triangle",
                                                style: caption,
                                                color: status.error,
                                            )
                                            Spacer
                                        }
                                    }
                                }

                                if app.plugins.brush_upload_status != "" {
                                    Stack(variant: plugin_notice_bar) {
                                        Column(gap: 4, padding_x: 10, padding_y: 6) {
                                            Text(
                                                content: app.plugins.brush_upload_status,
                                                style: caption,
                                                emphasis: secondary,
                                                lines: 2,
                                            )
                                            if app.plugins.brush_upload_output_path != "" {
                                                Text(
                                                    content: app.plugins.brush_upload_output_path,
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 2,
                                                )
                                            }
                                        }
                                    }
                                } else if app.plugins.brush_upload_output_path != "" {
                                    Stack(variant: plugin_notice_bar) {
                                        Row(gap: 6, padding_x: 10, padding_y: 6, align: center) {
                                            Text(
                                                content: app.plugins.brush_upload_output_path,
                                                style: code,
                                                emphasis: secondary,
                                                lines: 2,
                                            )
                                            Spacer
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if app.plugins.last_notice != "" {
                        Stack(variant: plugin_notice_bar) {
                            Row(gap: 6, padding_x: 10, padding_y: 6, align: center) {
                                Text(
                                    content: app.plugins.last_notice,
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 2,
                                )
                                Spacer
                            }
                        }
                    }
                }
            }
        } => app.close_dialog()
    }
}
