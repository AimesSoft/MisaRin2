//! Dedicated large Plugin Detail window (`Window(id: plugin_detail_window)`).
//!
//! Displays complete plugin / brush-pack metadata omitted from the compact Plugin Manager cards,
//! GitHub repository links, a screenshot & animated GIF showcase gallery, and structured Markdown
//! documentation (`README.md`) fetched from the plugin's git repository path.

use bern::prelude::*;
use misa_rin_protocol::misarin::{self, PluginDetailBlockKind, PluginSource};

#[component]
pub fn plugin_detail_window_body(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: darkroom_root, align: top_leading) {
            Timer(interval: 0.05, enabled: app.plugins.detail.has_playing_gif) => app.plugin_detail_tick_gif(50)

            Toolbar {
                if app.plugins.detail.homepage_url != ""
                    && app.plugins.detail.homepage_url != app.plugins.detail.repository_url
                {
                    Button(
                        id: pd_tb_homepage,
                        icon: "globe",
                        label: tr! {
                            "zh-Hans" => "项目主页",
                            "zh-Hant" => "專案主頁",
                            "en" => "Homepage",
                            "ja" => "ホームページ",
                            "ko" => "홈페이지"
                        },
                    ) => app.open_external_url(app.plugins.detail.homepage_url)
                }
                Spacer
                IconButton(
                    id: pd_tb_refresh,
                    icon: "arrow.clockwise",
                    enabled: app.plugins.detail.plugin_id != "" && !app.plugins.detail.loading_readme,
                    label: tr! {
                        "zh-Hans" => "刷新详情",
                        "zh-Hant" => "重新整理詳情",
                        "en" => "Refresh Details",
                        "ja" => "詳細を更新",
                        "ko" => "상세 새로고침"
                    },
                ) => app.refresh_plugin_detail()
            }

            if app.plugins.detail.plugin_id == "" {
                Row(align: center) {
                    Spacer
                    Column(gap: 10, padding: 32, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "未选择插件",
                                "zh-Hant" => "未選擇外掛",
                                "en" => "No plugin selected",
                                "ja" => "プラグインが選択されていません",
                                "ko" => "선택된 플러그인이 없습니다"
                            },
                            style: headline,
                            emphasis: secondary,
                        )
                    }
                    Spacer
                }
            } else {
                ScrollView {
                    Column(gap: 16, padding: 20) {
                        // 1. Hero header card: icon, full title, badges, actions, GitHub link, full description
                        Stack(variant: plugin_detail_hero) {
                            Column(gap: 12, padding: 16) {
                                Row(gap: 14, align: top) {
                                    Image(
                                        source: app.plugins.detail.icon_url,
                                        width: 64,
                                        height: 64,
                                        fit: contain,
                                        corner: 10,
                                        label: app.plugins.detail.title,
                                    )
                                    Column(gap: 6) {
                                        Row(gap: 8, align: center) {
                                            Text(
                                                content: app.plugins.detail.title,
                                                style: title2,
                                                bold: true,
                                                selectable: true,
                                            )
                                            if app.plugins.detail.source == PluginSource::Bundled && app.plugins.detail.installed {
                                                Stack(variant: sharp_tag) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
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
                                            if app.plugins.detail.installed {
                                                Stack(variant: sharp_tag_success) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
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
                                            }
                                        }
                                        Row(gap: 8, align: center) {
                                            Text(
                                                content: tr! {
                                                    "zh-Hans" => "v{ver} · {author}",
                                                    "zh-Hant" => "v{ver} · {author}",
                                                    "en" => "v{ver} · {author}",
                                                    "ja" => "v{ver} · {author}",
                                                    "ko" => "v{ver} · {author}";
                                                    ver: app.plugins.detail.version,
                                                    author: app.plugins.detail.author
                                                },
                                                style: subheadline,
                                                emphasis: secondary,
                                                selectable: true,
                                            )
                                            if app.plugins.detail.update_available {
                                                Stack(variant: sharp_tag_warning) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                                        Text(
                                                            content: tr! {
                                                                "zh-Hans" => "当前 v{ver}",
                                                                "zh-Hant" => "目前 v{ver}",
                                                                "en" => "Installed v{ver}",
                                                                "ja" => "現在 v{ver}",
                                                                "ko" => "현재 v{ver}";
                                                                ver: app.plugins.detail.installed_version
                                                            },
                                                            style: caption2,
                                                            color: status.warning,
                                                            lines: 1,
                                                        )
                                                    }
                                                }
                                            }
                                        }
                                        Flow(gap: 6) {
                                            if app.plugins.detail.kind == "palette_pack"
                                                || app.plugins.detail.kind == "palette"
                                                || app.plugins.detail.category == "palette"
                                            {
                                                Stack(variant: sharp_tag_accent) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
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
                                            } else if app.plugins.detail.kind == "plugin" || app.plugins.detail.kind == "" {
                                                Stack(variant: sharp_tag_accent) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                                        Text(
                                                            content: tr! {
                                                                "zh-Hans" => "脚本插件",
                                                                "zh-Hant" => "指令碼外掛",
                                                                "en" => "Script Plugin",
                                                                "ja" => "スクリプトプラグイン",
                                                                "ko" => "스크립트 플러그인"
                                                            },
                                                            style: caption2,
                                                            lines: 1,
                                                        )
                                                    }
                                                }
                                            } else if app.plugins.detail.brush_format == "mrb" {
                                                Stack(variant: sharp_tag_accent) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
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
                                            } else if app.plugins.detail.brush_format == "mixed" {
                                                Stack(variant: sharp_tag_accent) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                                        Text(
                                                            content: tr! {
                                                                "zh-Hans" => "混合笔刷包",
                                                                "zh-Hant" => "混合筆刷包",
                                                                "en" => "Mixed Brushes",
                                                                "ja" => "混合ブラシ",
                                                                "ko" => "혼합 브러시"
                                                            },
                                                            style: caption2,
                                                            lines: 1,
                                                        )
                                                    }
                                                }
                                            } else {
                                                Stack(variant: sharp_tag_accent) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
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
                                            }
                                            if app.plugins.detail.color_count > 0 {
                                                Stack(variant: sharp_tag) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                                        Text(
                                                            content: tr! {
                                                                "zh-Hans" => "{n} 色",
                                                                "zh-Hant" => "{n} 色",
                                                                "en" => "{n} colors",
                                                                "ja" => "{n} 色",
                                                                "ko" => "{n}색";
                                                                n: app.plugins.detail.color_count
                                                            },
                                                            style: caption2,
                                                            emphasis: secondary,
                                                            lines: 1,
                                                        )
                                                    }
                                                }
                                            }
                                            if app.plugins.detail.brush_count > 0 {
                                                Stack(variant: sharp_tag) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                                        Text(
                                                            content: tr! {
                                                                "zh-Hans" => "{n} 支笔刷",
                                                                "zh-Hant" => "{n} 支筆刷",
                                                                "en" => "{n} brushes",
                                                                "ja" => "{n} 本",
                                                                "ko" => "{n}개 브러시";
                                                                n: app.plugins.detail.brush_count
                                                            },
                                                            style: caption2,
                                                            emphasis: secondary,
                                                            lines: 1,
                                                        )
                                                    }
                                                }
                                            }
                                            if app.plugins.detail.license != "" {
                                                Stack(variant: sharp_tag) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                                        Text(
                                                            content: app.plugins.detail.license,
                                                            style: caption2,
                                                            emphasis: secondary,
                                                            lines: 1,
                                                        )
                                                    }
                                                }
                                            }
                                            if app.plugins.detail.size_label != "" {
                                                Stack(variant: sharp_tag) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                                        Text(
                                                            content: app.plugins.detail.size_label,
                                                            style: caption2,
                                                            emphasis: secondary,
                                                            lines: 1,
                                                        )
                                                    }
                                                }
                                            }
                                            if app.plugins.detail.min_host_version != "" {
                                                Stack(variant: sharp_tag) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                                        Text(
                                                            content: tr! {
                                                                "zh-Hans" => "宿主 >= {ver}",
                                                                "zh-Hant" => "宿主 >= {ver}",
                                                                "en" => "Host >= {ver}",
                                                                "ja" => "本体 >= {ver}",
                                                                "ko" => "호스트 >= {ver}";
                                                                ver: app.plugins.detail.min_host_version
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
                                    Spacer
                                    Column(gap: 8, align: trailing) {
                                        Row(gap: 8, align: center) {
                                            if app.plugins.detail.installing {
                                                Button(
                                                    id: pd_installing,
                                                    label: tr! {
                                                        "zh-Hans" => "安装中…",
                                                        "zh-Hant" => "安裝中…",
                                                        "en" => "Installing…",
                                                        "ja" => "インストール中…",
                                                        "ko" => "설치 중…"
                                                    },
                                                    enabled: false,
                                                    variant: sharp_btn,
                                                ) => app.refresh_plugin_detail()
                                            } else if app.plugins.detail.update_available {
                                                Button(
                                                    id: pd_update,
                                                    label: tr! {
                                                        "zh-Hans" => "更新",
                                                        "zh-Hant" => "更新",
                                                        "en" => "Update",
                                                        "ja" => "更新",
                                                        "ko" => "업데이트"
                                                    },
                                                    variant: sharp_primary,
                                                ) => app.install_store_plugin(app.plugins.detail.plugin_id)
                                            } else if !app.plugins.detail.installed && app.plugins.detail.has_store_entry {
                                                Button(
                                                    id: pd_install,
                                                    label: tr! {
                                                        "zh-Hans" => "安装",
                                                        "zh-Hant" => "安裝",
                                                        "en" => "Install",
                                                        "ja" => "インストール",
                                                        "ko" => "설치"
                                                    },
                                                    variant: sharp_primary,
                                                ) => app.install_store_plugin(app.plugins.detail.plugin_id)
                                            }
                                            if app.plugins.detail.installed {
                                                Switch(
                                                    id: pd_enable_toggle,
                                                    label: app.plugins.detail.title,
                                                    label_hidden: true,
                                                    checked: app.plugins.detail.enabled,
                                                ) => app.set_plugin_enabled(app.plugins.detail.plugin_id, app.plugins.detail.enabled)
                                                if app.plugins.detail.source == PluginSource::User {
                                                    Button(
                                                        id: pd_uninstall,
                                                        label: tr! {
                                                            "zh-Hans" => "卸载",
                                                            "zh-Hant" => "解除安裝",
                                                            "en" => "Uninstall",
                                                            "ja" => "削除",
                                                            "ko" => "제거"
                                                        },
                                                        role: destructive,
                                                        variant: sharp_btn,
                                                    ) => app.uninstall_plugin(app.plugins.detail.plugin_id)
                                                }
                                            }
                                        }
                                    }
                                }

                                if app.plugins.detail.description != "" {
                                    Text(
                                        content: app.plugins.detail.description,
                                        style: body,
                                        selectable: true,
                                    )
                                }

                                if app.plugins.detail.error_message != "" {
                                    Stack(variant: plugin_notice_bar) {
                                        Row(gap: 8, padding_x: 10, padding_y: 6, align: center) {
                                            Label(
                                                title: app.plugins.detail.error_message,
                                                icon: "exclamationmark.triangle",
                                                style: caption,
                                                color: status.error,
                                            )
                                        }
                                    }
                                }
                            }
                        }

                        // 2. Media gallery showcase (screenshots & animated GIFs)
                        if app.plugins.detail.has_media {
                            Column(gap: 10) {
                                Stack(variant: plugin_detail_stage) {
                                    Column(gap: 8, padding: 12) {
                                        if app.plugins.detail.selected_media_loading {
                                            Row(height: 320, align: center) {
                                                Spacer
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => "正在加载预览素材…",
                                                        "zh-Hant" => "正在載入預覽素材…",
                                                        "en" => "Loading preview media…",
                                                        "ja" => "プレビューを読み込み中…",
                                                        "ko" => "미리보기 미디어 불러오는 중…"
                                                    },
                                                    style: subheadline,
                                                    emphasis: secondary,
                                                )
                                                Spacer
                                            }
                                        } else if app.plugins.detail.selected_media_failed {
                                            Row(height: 200, align: center) {
                                                Spacer
                                                Column(gap: 8, align: center) {
                                                    Label(
                                                        title: tr! {
                                                            "zh-Hans" => "素材加载失败",
                                                            "zh-Hant" => "素材載入失敗",
                                                            "en" => "Failed to load media",
                                                            "ja" => "メディアの読み込みに失敗しました",
                                                            "ko" => "미디어를 불러오지 못했습니다"
                                                        },
                                                        icon: "exclamationmark.triangle",
                                                        style: subheadline,
                                                        color: status.error,
                                                    )
                                                    Button(
                                                        id: pd_media_retry,
                                                        label: tr! {
                                                            "zh-Hans" => "重试",
                                                            "zh-Hant" => "重試",
                                                            "en" => "Retry",
                                                            "ja" => "再試行",
                                                            "ko" => "다시 시도"
                                                        },
                                                        variant: sharp_btn,
                                                    ) => app.refresh_plugin_detail()
                                                }
                                                Spacer
                                            }
                                        } else {
                                            Row(align: center) {
                                                Spacer
                                                Image(
                                                    source: app.plugins.detail.selected_media_url,
                                                    height: 360,
                                                    fit: contain,
                                                    corner: 4,
                                                    label: app.plugins.detail.selected_media_caption,
                                                )
                                                Spacer
                                            }
                                        }

                                        Row(gap: 8, align: center) {
                                            if app.plugins.detail.selected_media_is_gif {
                                                Stack(variant: sharp_tag_accent) {
                                                    Row(padding_x: 5, padding_y: 1, align: center) {
                                                        Text(
                                                            content: tr! {
                                                                "zh-Hans" => "GIF 动图",
                                                                "zh-Hant" => "GIF 動圖",
                                                                "en" => "GIF",
                                                                "ja" => "GIF",
                                                                "ko" => "GIF"
                                                            },
                                                            style: caption2,
                                                            lines: 1,
                                                        )
                                                    }
                                                }
                                            }
                                            if app.plugins.detail.selected_media_caption != "" {
                                                Text(
                                                    content: app.plugins.detail.selected_media_caption,
                                                    style: caption,
                                                    emphasis: secondary,
                                                    lines: 2,
                                                )
                                            }
                                            Spacer
                                            if app.plugins.detail.selected_media_is_gif
                                                && app.plugins.detail.selected_media_frame_count > 1
                                            {
                                                if app.plugins.detail.gif_playing {
                                                    Button(
                                                        id: pd_gif_pause,
                                                        icon: "pause.fill",
                                                        label: tr! {
                                                            "zh-Hans" => "暂停动图",
                                                            "zh-Hant" => "暫停動圖",
                                                            "en" => "Pause GIF",
                                                            "ja" => "一時停止",
                                                            "ko" => "일시정지"
                                                        },
                                                        variant: sharp_micro,
                                                    ) => app.toggle_plugin_detail_gif_playing()
                                                } else {
                                                    Button(
                                                        id: pd_gif_play,
                                                        icon: "play.fill",
                                                        label: tr! {
                                                            "zh-Hans" => "播放动图",
                                                            "zh-Hant" => "播放動圖",
                                                            "en" => "Play GIF",
                                                            "ja" => "再生",
                                                            "ko" => "재생"
                                                        },
                                                        variant: sharp_primary,
                                                    ) => app.toggle_plugin_detail_gif_playing()
                                                }
                                            }
                                        }
                                    }
                                }

                                if app.plugins.detail.has_multiple_media {
                                    ScrollView(axis: horizontal) {
                                        Row(gap: 8) {
                                            ForEach(items: app.plugins.detail.media, key: id) |m| {
                                                if m.index == app.plugins.detail.selected_media_index {
                                                    Stack(variant: plugin_detail_thumb_active) {
                                                        Button(
                                                            id: pd_media_pick_active,
                                                            label: m.caption,
                                                        ) {
                                                            Column(gap: 4, padding: 6, align: center) {
                                                                Image(
                                                                    source: m.image_url,
                                                                    width: 112,
                                                                    height: 64,
                                                                    fit: cover,
                                                                    corner: 3,
                                                                    label: m.caption,
                                                                )
                                                                Row(gap: 4, align: center) {
                                                                    if m.is_gif {
                                                                        Stack(variant: sharp_tag_accent) {
                                                                            Row(padding_x: 4, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "GIF",
                                                                                        "zh-Hant" => "GIF",
                                                                                        "en" => "GIF",
                                                                                        "ja" => "GIF",
                                                                                        "ko" => "GIF"
                                                                                    },
                                                                                    style: caption2,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    }
                                                                    if m.caption != "" {
                                                                        Text(
                                                                            content: m.caption,
                                                                            style: caption2,
                                                                            lines: 1,
                                                                        )
                                                                    }
                                                                }
                                                            }
                                                        } => app.select_plugin_detail_media(m.index)
                                                    }
                                                } else {
                                                    Stack(variant: plugin_detail_thumb) {
                                                        Button(
                                                            id: pd_media_pick,
                                                            label: m.caption,
                                                        ) {
                                                            Column(gap: 4, padding: 6, align: center) {
                                                                Image(
                                                                    source: m.image_url,
                                                                    width: 112,
                                                                    height: 64,
                                                                    fit: cover,
                                                                    corner: 3,
                                                                    label: m.caption,
                                                                )
                                                                Row(gap: 4, align: center) {
                                                                    if m.is_gif {
                                                                        Stack(variant: sharp_tag) {
                                                                            Row(padding_x: 4, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "GIF",
                                                                                        "zh-Hant" => "GIF",
                                                                                        "en" => "GIF",
                                                                                        "ja" => "GIF",
                                                                                        "ko" => "GIF"
                                                                                    },
                                                                                    style: caption2,
                                                                                    emphasis: secondary,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    }
                                                                    if m.caption != "" {
                                                                        Text(
                                                                            content: m.caption,
                                                                            style: caption2,
                                                                            emphasis: secondary,
                                                                            lines: 1,
                                                                        )
                                                                    }
                                                                }
                                                            }
                                                        } => app.select_plugin_detail_media(m.index)
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        // 3. Structured Markdown documentation (`README.md` from git repo)
                        if app.plugins.detail.loading_readme && !app.plugins.detail.has_readme_blocks {
                            Stack(variant: plugin_detail_meta_card) {
                                Row(gap: 8, padding: 14, align: center) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "正在加载完整说明文档…",
                                            "zh-Hant" => "正在載入完整說明文件…",
                                            "en" => "Loading documentation…",
                                            "ja" => "ドキュメントを読み込み中…",
                                            "ko" => "문서를 불러오는 중…"
                                        },
                                        style: subheadline,
                                        emphasis: secondary,
                                    )
                                }
                            }
                        } else if app.plugins.detail.readme_error != "" {
                            Stack(variant: plugin_notice_bar) {
                                Row(gap: 8, padding_x: 12, padding_y: 8, align: center) {
                                    Label(
                                        title: app.plugins.detail.readme_error,
                                        icon: "exclamationmark.triangle",
                                        style: caption,
                                        color: status.warning,
                                    )
                                    Spacer
                                    Button(
                                        id: pd_readme_retry,
                                        label: tr! {
                                            "zh-Hans" => "重试",
                                            "zh-Hant" => "重試",
                                            "en" => "Retry",
                                            "ja" => "再試行",
                                            "ko" => "다시 시도"
                                        },
                                        variant: sharp_micro,
                                    ) => app.refresh_plugin_detail()
                                }
                            }
                        }

                        if app.plugins.detail.has_readme_blocks {
                            Stack(variant: plugin_detail_meta_card) {
                                Column(gap: 10, padding: 18) {
                                    ForEach(items: app.plugins.detail.blocks, key: id) |blk| {
                                        if blk.kind == PluginDetailBlockKind::Heading1 {
                                            Text(
                                                content: blk.text,
                                                style: title3,
                                                bold: true,
                                                selectable: true,
                                            )
                                        } else if blk.kind == PluginDetailBlockKind::Heading2 {
                                            Text(
                                                content: blk.text,
                                                style: headline,
                                                bold: true,
                                                selectable: true,
                                            )
                                        } else if blk.kind == PluginDetailBlockKind::Heading3 {
                                            Text(
                                                content: blk.text,
                                                style: subheadline,
                                                bold: true,
                                                selectable: true,
                                            )
                                        } else if blk.kind == PluginDetailBlockKind::Paragraph {
                                            Column(gap: 6) {
                                                Text(
                                                    content: blk.text,
                                                    style: body,
                                                    markdown: true,
                                                    selectable: true,
                                                )
                                                if blk.link_url != "" {
                                                    Row(gap: 6, align: center) {
                                                        Button(
                                                            id: pd_blk_para_link,
                                                            icon: "link",
                                                            label: blk.meta,
                                                            variant: sharp_micro,
                                                        ) => app.open_external_url(blk.link_url)
                                                        Spacer
                                                    }
                                                }
                                            }
                                        } else if blk.kind == PluginDetailBlockKind::Bullet {
                                            Row(gap: 8, align: top) {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => "•",
                                                        "zh-Hant" => "•",
                                                        "en" => "•",
                                                        "ja" => "•",
                                                        "ko" => "•"
                                                    },
                                                    style: body,
                                                    emphasis: secondary,
                                                )
                                                Column(gap: 4) {
                                                    Text(
                                                        content: blk.text,
                                                        style: body,
                                                        markdown: true,
                                                        selectable: true,
                                                    )
                                                    if blk.link_url != "" {
                                                        Row(gap: 6, align: center) {
                                                            Button(
                                                                id: pd_blk_bullet_link,
                                                                icon: "link",
                                                                label: blk.meta,
                                                                variant: sharp_micro,
                                                            ) => app.open_external_url(blk.link_url)
                                                            Spacer
                                                        }
                                                    }
                                                }
                                            }
                                        } else if blk.kind == PluginDetailBlockKind::Ordered {
                                            Row(gap: 8, align: top) {
                                                Text(content: blk.meta, style: code, emphasis: secondary)
                                                Text(
                                                    content: blk.text,
                                                    style: body,
                                                    markdown: true,
                                                    selectable: true,
                                                )
                                            }
                                        } else if blk.kind == PluginDetailBlockKind::Quote {
                                            Stack(variant: plugin_detail_quote_box) {
                                                Column(gap: 4, padding_x: 12, padding_y: 8) {
                                                    Text(
                                                        content: blk.text,
                                                        style: callout,
                                                        emphasis: secondary,
                                                        markdown: true,
                                                        selectable: true,
                                                    )
                                                }
                                            }
                                        } else if blk.kind == PluginDetailBlockKind::Code {
                                            Stack(variant: plugin_detail_code_box) {
                                                Column(gap: 4, padding: 10) {
                                                    if blk.meta != "" {
                                                        Text(
                                                            content: blk.meta,
                                                            style: caption2,
                                                            emphasis: tertiary,
                                                        )
                                                    }
                                                    Text(
                                                        content: blk.text,
                                                        style: code,
                                                        selectable: true,
                                                    )
                                                }
                                            }
                                        } else if blk.kind == PluginDetailBlockKind::Image {
                                            Stack(variant: plugin_detail_stage) {
                                                Column(gap: 6, padding: 10, align: center) {
                                                    if blk.image_loading {
                                                        Text(
                                                            content: tr! {
                                                                "zh-Hans" => "正在加载图片…",
                                                                "zh-Hant" => "正在載入圖片…",
                                                                "en" => "Loading image…",
                                                                "ja" => "画像を読み込み中…",
                                                                "ko" => "이미지 불러오는 중…"
                                                            },
                                                            style: caption,
                                                            emphasis: secondary,
                                                        )
                                                    } else {
                                                        Image(
                                                            source: blk.image_url,
                                                            height: 300,
                                                            fit: contain,
                                                            corner: 4,
                                                            label: blk.text,
                                                        )
                                                    }
                                                    if blk.text != "" || blk.is_gif {
                                                        Row(gap: 6, align: center) {
                                                            if blk.is_gif {
                                                                Stack(variant: sharp_tag_accent) {
                                                                    Row(padding_x: 5, padding_y: 1, align: center) {
                                                                        Text(
                                                                            content: tr! {
                                                                                "zh-Hans" => "GIF",
                                                                                "zh-Hant" => "GIF",
                                                                                "en" => "GIF",
                                                                                "ja" => "GIF",
                                                                                "ko" => "GIF"
                                                                            },
                                                                            style: caption2,
                                                                            lines: 1,
                                                                        )
                                                                    }
                                                                }
                                                            }
                                                            if blk.text != "" {
                                                                Text(
                                                                    content: blk.text,
                                                                    style: caption,
                                                                    emphasis: secondary,
                                                                )
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        } else if blk.kind == PluginDetailBlockKind::Link {
                                            Row(gap: 6, align: center) {
                                                Button(
                                                    id: pd_blk_link,
                                                    icon: "link",
                                                    label: blk.text,
                                                    variant: sharp_btn,
                                                ) => app.open_external_url(blk.link_url)
                                                Spacer
                                            }
                                        } else {
                                            Divider
                                        }
                                    }
                                }
                            }
                        }

                        // 4. Complete metadata, menus & permissions card
                        Stack(variant: plugin_detail_meta_card) {
                            Column(gap: 12, padding: 16) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "详细信息",
                                        "zh-Hant" => "詳細資訊",
                                        "en" => "Details",
                                        "ja" => "詳細情報",
                                        "ko" => "상세 정보"
                                    },
                                    style: headline,
                                    bold: true,
                                )

                                if app.plugins.detail.has_menus {
                                    Column(gap: 6) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "功能入口",
                                                "zh-Hant" => "功能入口",
                                                "en" => "Menu Entries",
                                                "ja" => "メニュー項目",
                                                "ko" => "메뉴 항목"
                                            },
                                            style: caption,
                                            emphasis: secondary,
                                        )
                                        Flow(gap: 6) {
                                            ForEach(items: app.plugins.detail.menus, key: id) |m| {
                                                if app.plugins.detail.installed && app.plugins.detail.enabled {
                                                    Button(
                                                        id: pd_menu_launch,
                                                        label: m.label,
                                                        variant: sharp_micro,
                                                    ) => app.invoke_plugin_menu(m.plugin_id, m.action_id, "{}")
                                                } else {
                                                    Stack(variant: sharp_tag) {
                                                        Row(padding_x: 6, padding_y: 2, align: center) {
                                                            Text(
                                                                content: m.label,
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
                                }

                                if app.plugins.detail.has_permissions {
                                    Column(gap: 6) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "所需权限",
                                                "zh-Hant" => "所需權限",
                                                "en" => "Permissions",
                                                "ja" => "必要な権限",
                                                "ko" => "필요한 권한"
                                            },
                                            style: caption,
                                            emphasis: secondary,
                                        )
                                        Flow(gap: 6) {
                                            ForEach(items: app.plugins.detail.permissions, key: name) |perm| {
                                                Stack(variant: sharp_tag) {
                                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                                        Text(
                                                            content: perm.name,
                                                            style: code,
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

                                Column(gap: 6) {
                                    Row(gap: 12, align: center) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "插件 ID",
                                                "zh-Hant" => "外掛 ID",
                                                "en" => "Plugin ID",
                                                "ja" => "プラグイン ID",
                                                "ko" => "플러그인 ID"
                                            },
                                            style: caption,
                                            emphasis: secondary,
                                        )
                                        Spacer
                                        Text(
                                            content: app.plugins.detail.plugin_id,
                                            style: code,
                                            selectable: true,
                                        )
                                    }
                                    if app.plugins.detail.category != "" {
                                        Row(gap: 12, align: center) {
                                            Text(
                                                content: tr! {
                                                    "zh-Hans" => "分类",
                                                    "zh-Hant" => "分類",
                                                    "en" => "Category",
                                                    "ja" => "カテゴリ",
                                                    "ko" => "분류"
                                                },
                                                style: caption,
                                                emphasis: secondary,
                                            )
                                            Spacer
                                            if app.plugins.detail.category == "brush" {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => "笔刷资源",
                                                        "zh-Hant" => "筆刷資源",
                                                        "en" => "Brushes",
                                                        "ja" => "ブラシ素材",
                                                        "ko" => "브러시 리소스"
                                                    },
                                                    style: caption,
                                                    selectable: true,
                                                )
                                            } else if app.plugins.detail.category == "palette" {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => "调色板",
                                                        "zh-Hant" => "調色板",
                                                        "en" => "Color Palette",
                                                        "ja" => "カラーパレット",
                                                        "ko" => "컬러 팔레트"
                                                    },
                                                    style: caption,
                                                    selectable: true,
                                                )
                                            } else if app.plugins.detail.category == "3d" {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => "3D 辅助",
                                                        "zh-Hant" => "3D 輔助",
                                                        "en" => "3D Reference",
                                                        "ja" => "3D リファレンス",
                                                        "ko" => "3D 레퍼런스"
                                                    },
                                                    style: caption,
                                                    selectable: true,
                                                )
                                            } else if app.plugins.detail.category == "filter" {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => "滤镜效果",
                                                        "zh-Hant" => "濾鏡效果",
                                                        "en" => "Filter",
                                                        "ja" => "フィルター",
                                                        "ko" => "필터"
                                                    },
                                                    style: caption,
                                                    selectable: true,
                                                )
                                            } else if app.plugins.detail.category == "tool" {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => "实用工具",
                                                        "zh-Hant" => "實用工具",
                                                        "en" => "Utility",
                                                        "ja" => "ツール",
                                                        "ko" => "도구"
                                                    },
                                                    style: caption,
                                                    selectable: true,
                                                )
                                            } else {
                                                Text(
                                                    content: app.plugins.detail.category,
                                                    style: caption,
                                                    selectable: true,
                                                )
                                            }
                                        }
                                    }
                                    if app.plugins.detail.license != "" {
                                        Row(gap: 12, align: center) {
                                            Text(
                                                content: tr! {
                                                    "zh-Hans" => "开源协议",
                                                    "zh-Hant" => "開源授權",
                                                    "en" => "License",
                                                    "ja" => "ライセンス",
                                                    "ko" => "라이선스"
                                                },
                                                style: caption,
                                                emphasis: secondary,
                                            )
                                            Spacer
                                            Text(
                                                content: app.plugins.detail.license,
                                                style: code,
                                                selectable: true,
                                            )
                                        }
                                    }
                                    if app.plugins.detail.min_host_version != "" {
                                        Row(gap: 12, align: center) {
                                            Text(
                                                content: tr! {
                                                    "zh-Hans" => "最低宿主版本",
                                                    "zh-Hant" => "最低宿主版本",
                                                    "en" => "Min Host Version",
                                                    "ja" => "必要本体バージョン",
                                                    "ko" => "최소 호스트 버전"
                                                },
                                                style: caption,
                                                emphasis: secondary,
                                            )
                                            Spacer
                                            Text(
                                                content: app.plugins.detail.min_host_version,
                                                style: code,
                                                selectable: true,
                                            )
                                        }
                                    }
                                    if app.plugins.detail.size_label != "" {
                                        Row(gap: 12, align: center) {
                                            Text(
                                                content: tr! {
                                                    "zh-Hans" => "包体积",
                                                    "zh-Hant" => "封裝大小",
                                                    "en" => "Package Size",
                                                    "ja" => "パッケージサイズ",
                                                    "ko" => "패키지 크기"
                                                },
                                                style: caption,
                                                emphasis: secondary,
                                            )
                                            Spacer
                                            Text(
                                                content: app.plugins.detail.size_label,
                                                style: code,
                                                selectable: true,
                                            )
                                        }
                                    }
                                    if app.plugins.detail.has_platforms {
                                        Row(gap: 12, align: center) {
                                            Text(
                                                content: tr! {
                                                    "zh-Hans" => "支持平台",
                                                    "zh-Hant" => "支援平台",
                                                    "en" => "Platforms",
                                                    "ja" => "対応プラットフォーム",
                                                    "ko" => "지원 플랫폼"
                                                },
                                                style: caption,
                                                emphasis: secondary,
                                            )
                                            Spacer
                                            Flow(gap: 4) {
                                                ForEach(items: app.plugins.detail.platforms, key: name) |plat| {
                                                    Stack(variant: sharp_tag) {
                                                        Row(padding_x: 6, padding_y: 2, align: center) {
                                                            Text(
                                                                content: plat.name,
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
                                    if app.plugins.detail.repository_url != "" {
                                        Row(gap: 12, align: center) {
                                            Text(
                                                content: tr! {
                                                    "zh-Hans" => "GitHub 路径",
                                                    "zh-Hant" => "GitHub 路徑",
                                                    "en" => "Repository",
                                                    "ja" => "リポジトリ",
                                                    "ko" => "저장소"
                                                },
                                                style: caption,
                                                emphasis: secondary,
                                            )
                                            Spacer
                                            Button(
                                                id: pd_meta_repo_link,
                                                icon: "link",
                                                label: app.plugins.detail.repository_url,
                                                variant: sharp_micro,
                                            ) => app.open_external_url(app.plugins.detail.repository_url)
                                        }
                                    }
                                    if app.plugins.detail.sha256 != "" {
                                        Row(gap: 12, align: center) {
                                            Text(
                                                content: tr! {
                                                    "zh-Hans" => "SHA-256",
                                                    "zh-Hant" => "SHA-256",
                                                    "en" => "SHA-256",
                                                    "ja" => "SHA-256",
                                                    "ko" => "SHA-256"
                                                },
                                                style: caption,
                                                emphasis: secondary,
                                            )
                                            Spacer
                                            Text(
                                                content: app.plugins.detail.sha256,
                                                style: code,
                                                emphasis: secondary,
                                                lines: 1,
                                                selectable: true,
                                            )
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
}
