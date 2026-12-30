//! External Plugin UI layer & shared 3D interactive host components:
//! - `viewport_3d_host`: cross-platform interactive 3D viewport (`NativeView(id: viewport_3d)`)
//! - `pixel_image_view`: nearest-neighbor physical-pixel thumbnail view (`NativeView(id: pixel_image)`)
//! - `floating_3d_window_body`: unified multi-instance borderless utility floating window body
//! - `plugin_manager_modal`: install / enable / disable / uninstall / quick-launch plugins
//! - `plugin_generic_modal`: declarative modal UI driven by third-party external JS plugins
//! - `bedrock_actions_modal`: 1:1 MisaRin1 split pose & animation browser with live 3D preview

pub mod floating_host;
pub mod manager_modal;
pub mod plugin_modals;

pub use floating_host::*;
pub use manager_modal::*;
pub use plugin_modals::*;

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

/// Shared interactive 3D viewport wrapper backed by all 5 platform-native `viewport_3d` views.
#[component]
pub fn viewport_3d_host(
    app: misarin::Client,
    vp_id: String,
    vp_revision: i64,
    is_six_view: bool,
    fallback: MediaSource,
) -> impl View {
    ui! {
        NativeView(
            id: viewport_3d,
            label: tr! {
                "zh-Hans" => "3D 交互视口",
                "zh-Hant" => "3D 互動檢視埠",
                "en" => "3D Viewport",
                "ja" => "3D ビューポート",
                "ko" => "3D 뷰포트"
            },
            swiftui: "native/viewport_3d.swiftui.swift",
            winui3: "native/viewport_3d.winui3.cpp",
            compose: "native/viewport_3d.compose.kt",
            gtk: "native/viewport_3d.gtk.rs",
            gpui: "native/viewport_3d.gpui.rs",
            qt: "native/viewport_3d.qt.cpp",
            web: "native/viewport_3d.web.js",
        ) {
            NativeValue(name: viewport_id, value: vp_id)
            NativeValue(name: revision, value: vp_revision)
            NativeValue(name: six_view, value: is_six_view)

            NativeAction(
                id: reset_camera,
                label: tr! {
                    "zh-Hans" => "复位视角",
                    "zh-Hant" => "重設視角",
                    "en" => "Reset Camera",
                    "ja" => "カメラリセット",
                    "ko" => "카메라 초기화"
                },
            ) => app.host3d_viewport_reset(vp_id)

            Fallback {
                Image(
                    source: fallback,
                    width: 280,
                    height: 240,
                    fit: contain,
                    label: tr! {
                        "zh-Hans" => "3D 预览",
                        "zh-Hant" => "3D 預覽",
                        "en" => "3D Preview",
                        "ja" => "3D プレビュー",
                        "ko" => "3D 미리보기"
                    },
                )
            }
        }
    }
}

/// Zero-bilinear physical-pixel nearest-neighbor thumbnail view backed by all 5 platform-native `pixel_image` views.
#[component]
pub fn pixel_image_view(
    source: MediaSource,
    checker: bool,
    checker_cell: i64,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        NativeView(
            id: pixel_image,
            label: tr! {
                "zh-Hans" => "像素缩略图",
                "zh-Hant" => "像素縮圖",
                "en" => "Pixel Thumbnail",
                "ja" => "ピクセルサムネイル",
                "ko" => "픽셀 썸네일"
            },
            swiftui: "native/pixel_image.swiftui.swift",
            winui3: "native/pixel_image.winui3.cpp",
            compose: "native/pixel_image.compose.kt",
            gtk: "native/pixel_image.gtk.rs",
            gpui: "native/pixel_image.gpui.rs",
            qt: "native/pixel_image.qt.cpp",
            web: "native/pixel_image.web.js",
        ) {
            NativeValue(name: src, value: source.url)
            NativeValue(name: checker, value: checker)
            NativeValue(name: checker_cell, value: checker_cell)

            NativeAction(
                id: refresh,
                label: tr! {
                    "zh-Hans" => "刷新缩略图",
                    "zh-Hant" => "重新整理縮圖",
                    "en" => "Refresh Thumbnail",
                    "ja" => "サムネイルを更新",
                    "ko" => "썸네일 새로고침"
                },
            ) => draft.pixel_image_refresh_tick.add(1)

            Fallback {
                Image(
                    source: source,
                    height: 64,
                    fit: contain,
                    label: tr! {
                        "zh-Hans" => "像素缩略图",
                        "zh-Hant" => "像素縮圖",
                        "en" => "Pixel Thumbnail",
                        "ja" => "ピクセルサムネイル",
                        "ko" => "픽셀 썸네일"
                    },
                )
            }
        }
    }
}
