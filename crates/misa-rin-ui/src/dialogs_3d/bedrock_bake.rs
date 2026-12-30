//! Minecraft Bedrock 3D Photography Bake Studio modal (`DialogKind::BedrockBake`).

use crate::plugin_ui::{viewport_3d_host, viewport_3d_host_props};
use crate::state::{BedrockBakeTab, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, BakeAtmosphere, BakePreset, BakeResolution, BedrockViewMode, DialogKind,
};

/// Minecraft Bedrock 3D Photography Bake Studio modal (`DialogKind::BedrockBake`).
/// Left: 500px live progressive ray-traced stage + one-click atmosphere preset strip;
/// Right: 3-tab studio console (Sky & Lighting / Material & Camera / Model & Export).
#[component]
pub fn bedrock_bake_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 1080, height: 700) {
            Stack(variant: modal_surface) {
                // Live 24h daylight cycle timer while dialog is open & animate_time is active
                Timer(
                    interval: 0.1,
                    enabled: app.active_dialog == DialogKind::BedrockBake && app.bedrock.bake.animate_time,
                ) => app.host3d_bedrock_bake_step_time(0.1)

                Column(gap: 10, padding: 14) {
                    // 1. Compact single-row top bar: title + live sample badge | view mode + reset + rerender
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "Bedrock 3D 光影烘焙",
                                "zh-Hant" => "Bedrock 3D 光影烘焙",
                                "en" => "Bedrock 3D Lighting Bake",
                                "ja" => "Bedrock 3D ライティングベイク",
                                "ko" => "Bedrock 3D 라이팅 베이크"
                            },
                            style: headline,
                            lines: 1,
                        )
                        if app.bedrock.bake.preset == BakePreset::Cycles {
                            if app.bedrock.bake.progressive_done {
                                Stack(variant: sharp_tag_success) {
                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "路径追踪 {cur} spp",
                                                "zh-Hant" => "路徑追蹤 {cur} spp",
                                                "en" => "Path Tracing {cur} spp",
                                                "ja" => "パストレ {cur} spp",
                                                "ko" => "패스 트레이싱 {cur} spp";
                                                cur: app.bedrock.bake.current_samples
                                            },
                                            style: caption2,
                                            color: status.success,
                                            lines: 1,
                                        )
                                    }
                                }
                            } else {
                                Stack(variant: sharp_tag_accent) {
                                    Row(padding_x: 6, padding_y: 2, align: center) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "收敛中 {cur}/{tgt} spp",
                                                "zh-Hant" => "收斂中 {cur}/{tgt} spp",
                                                "en" => "Converging {cur}/{tgt} spp",
                                                "ja" => "収束中 {cur}/{tgt} spp",
                                                "ko" => "수렴 중 {cur}/{tgt} spp";
                                                cur: app.bedrock.bake.current_samples,
                                                tgt: app.bedrock.bake.target_samples
                                            },
                                            style: caption2,
                                            lines: 1,
                                        )
                                    }
                                }
                            }
                        } else {
                            Stack(variant: sharp_tag) {
                                Row(padding_x: 6, padding_y: 2, align: center) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "{p}",
                                            "zh-Hant" => "{p}",
                                            "en" => "{p}",
                                            "ja" => "{p}",
                                            "ko" => "{p}";
                                            p: app.bedrock.bake.preset
                                        },
                                        style: caption2,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            }
                        }
                        Spacer
                        Row(gap: 2, align: center) {
                            if app.bedrock.bake.view_mode == BedrockViewMode::Single {
                                Button(
                                    id: bk_vm_single_on,
                                    label: tr! { "zh-Hans" => "单视图", "zh-Hant" => "單檢視", "en" => "Single", "ja" => "単一", "ko" => "단일" },
                                    variant: view_toggle_active,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::Single)
                            } else {
                                Button(
                                    id: bk_vm_single_off,
                                    label: tr! { "zh-Hans" => "单视图", "zh-Hant" => "單檢視", "en" => "Single", "ja" => "単一", "ko" => "단일" },
                                    variant: sharp_btn,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::Single)
                            }

                            if app.bedrock.bake.view_mode == BedrockViewMode::Quad {
                                Button(
                                    id: bk_vm_quad_on,
                                    label: tr! { "zh-Hans" => "四视图", "zh-Hant" => "四檢視", "en" => "Quad", "ja" => "4面", "ko" => "4분할" },
                                    variant: view_toggle_active,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::Quad)
                            } else {
                                Button(
                                    id: bk_vm_quad_off,
                                    label: tr! { "zh-Hans" => "四视图", "zh-Hant" => "四檢視", "en" => "Quad", "ja" => "4面", "ko" => "4분할" },
                                    variant: sharp_btn,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::Quad)
                            }

                            if app.bedrock.bake.view_mode == BedrockViewMode::SixView {
                                Button(
                                    id: bk_vm_six_on,
                                    label: tr! { "zh-Hans" => "六视图", "zh-Hant" => "六檢視", "en" => "Six View", "ja" => "6面", "ko" => "6분할" },
                                    variant: view_toggle_active,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::SixView)
                            } else {
                                Button(
                                    id: bk_vm_six_off,
                                    label: tr! { "zh-Hans" => "六视图", "zh-Hant" => "六檢視", "en" => "Six View", "ja" => "6面", "ko" => "6분할" },
                                    variant: sharp_btn,
                                ) => app.set_bedrock_view_mode(BedrockViewMode::SixView)
                            }
                        }
                        Button(
                            id: bk_reset_cam,
                            label: tr! { "zh-Hans" => "复位视角", "zh-Hant" => "重設視角", "en" => "Reset View", "ja" => "視点リセット", "ko" => "시점 초기화" },
                            variant: sharp_btn,
                        ) => app.host3d_viewport_reset(app.bedrock.bake.viewport_id)
                        Button(
                            id: bk_preview_btn,
                            label: tr! { "zh-Hans" => "重新渲染", "zh-Hant" => "重新算圖", "en" => "Re-render", "ja" => "再レンダリング", "ko" => "다시 렌더링" },
                            variant: sharp_btn,
                        ) => app.render_bedrock_bake_preview()
                    }
                    Divider

                    // 2. Main two-column stage + photography console
                    Row(gap: 14, align: top) {
                        // Left: immersive real-time ray-traced stage + one-click atmosphere preset strip
                        Column(gap: 8) {
                            Stack(variant: hud_panel, height: 500) {
                                viewport_3d_host(
                                    app: app,
                                    vp_id: app.bedrock.bake.viewport_id,
                                    vp_revision: app.bedrock.bake.viewport_revision,
                                    is_six_view: app.bedrock.bake.view_mode == BedrockViewMode::SixView,
                                    fallback: app.bedrock.bake.last_baked_url,
                                )
                            }

                            Row(gap: 6, align: center) {
                                if app.bedrock.bake.atmosphere == BakeAtmosphere::DawnWater {
                                    Button(
                                        id: bk_atm_dawn_on,
                                        label: tr! { "zh-Hans" => "晨曦水镜", "zh-Hant" => "晨曦水鏡", "en" => "Dawn Water", "ja" => "朝焼けの水鏡", "ko" => "새벽 물거울" },
                                        width: fill,
                                        variant: sharp_toggle_on,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::DawnWater)
                                } else {
                                    Button(
                                        id: bk_atm_dawn_off,
                                        label: tr! { "zh-Hans" => "晨曦水镜", "zh-Hant" => "晨曦水鏡", "en" => "Dawn Water", "ja" => "朝焼けの水鏡", "ko" => "새벽 물거울" },
                                        width: fill,
                                        variant: sharp_toggle_off,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::DawnWater)
                                }

                                if app.bedrock.bake.atmosphere == BakeAtmosphere::SunsetClouds {
                                    Button(
                                        id: bk_atm_sunset_on,
                                        label: tr! { "zh-Hans" => "日落火烧云", "zh-Hant" => "日落火燒雲", "en" => "Sunset Clouds", "ja" => "夕焼け雲", "ko" => "노을 구름" },
                                        width: fill,
                                        variant: sharp_toggle_on,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::SunsetClouds)
                                } else {
                                    Button(
                                        id: bk_atm_sunset_off,
                                        label: tr! { "zh-Hans" => "日落火烧云", "zh-Hant" => "日落火燒雲", "en" => "Sunset Clouds", "ja" => "夕焼け雲", "ko" => "노을 구름" },
                                        width: fill,
                                        variant: sharp_toggle_off,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::SunsetClouds)
                                }

                                if app.bedrock.bake.atmosphere == BakeAtmosphere::MoonlitNight {
                                    Button(
                                        id: bk_atm_moon_on,
                                        label: tr! { "zh-Hans" => "月夜微光", "zh-Hant" => "月夜微光", "en" => "Moonlit Night", "ja" => "月夜の微光", "ko" => "달밤의 미광" },
                                        width: fill,
                                        variant: sharp_toggle_on,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::MoonlitNight)
                                } else {
                                    Button(
                                        id: bk_atm_moon_off,
                                        label: tr! { "zh-Hans" => "月夜微光", "zh-Hant" => "月夜微光", "en" => "Moonlit Night", "ja" => "月夜の微光", "ko" => "달밤의 미광" },
                                        width: fill,
                                        variant: sharp_toggle_off,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::MoonlitNight)
                                }

                                if app.bedrock.bake.atmosphere == BakeAtmosphere::StudioFigure {
                                    Button(
                                        id: bk_atm_studio_on,
                                        label: tr! { "zh-Hans" => "手办棚拍", "zh-Hant" => "公仔棚拍", "en" => "Studio Figure", "ja" => "フィギュア撮影", "ko" => "피규어 스튜디오" },
                                        width: fill,
                                        variant: sharp_toggle_on,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::StudioFigure)
                                } else {
                                    Button(
                                        id: bk_atm_studio_off,
                                        label: tr! { "zh-Hans" => "手办棚拍", "zh-Hant" => "公仔棚拍", "en" => "Studio Figure", "ja" => "フィギュア撮影", "ko" => "피규어 스튜디오" },
                                        width: fill,
                                        variant: sharp_toggle_off,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::StudioFigure)
                                }

                                if app.bedrock.bake.atmosphere == BakeAtmosphere::TransparentCutout {
                                    Button(
                                        id: bk_atm_cutout_on,
                                        label: tr! { "zh-Hans" => "透明精修", "zh-Hant" => "透明精修", "en" => "Transparent Cutout", "ja" => "透過仕上げ", "ko" => "투명 누끼" },
                                        width: fill,
                                        variant: sharp_toggle_on,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::TransparentCutout)
                                } else {
                                    Button(
                                        id: bk_atm_cutout_off,
                                        label: tr! { "zh-Hans" => "透明精修", "zh-Hant" => "透明精修", "en" => "Transparent Cutout", "ja" => "透過仕上げ", "ko" => "투명 누끼" },
                                        width: fill,
                                        variant: sharp_toggle_off,
                                    ) => app.apply_bedrock_bake_atmosphere(BakeAtmosphere::TransparentCutout)
                                }
                            }
                        }

                        Divider

                        // Right: 3-tab photography studio console
                        Stack(width: 344) {
                            Column(gap: 8) {
                                Row(gap: 4, align: center) {
                                    if draft.bedrock_bake_tab == BedrockBakeTab::SkyLighting {
                                        Button(
                                            id: bk_tab_sky_on,
                                            label: tr! { "zh-Hans" => "光影与天空", "zh-Hant" => "光影與天空", "en" => "Sky & Light", "ja" => "光影・空", "ko" => "조명/하늘" },
                                            width: fill,
                                            variant: view_toggle_active,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::SkyLighting)
                                    } else {
                                        Button(
                                            id: bk_tab_sky_off,
                                            label: tr! { "zh-Hans" => "光影与天空", "zh-Hant" => "光影與天空", "en" => "Sky & Light", "ja" => "光影・空", "ko" => "조명/하늘" },
                                            width: fill,
                                            variant: sharp_btn,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::SkyLighting)
                                    }

                                    if draft.bedrock_bake_tab == BedrockBakeTab::MaterialCamera {
                                        Button(
                                            id: bk_tab_mat_on,
                                            label: tr! { "zh-Hans" => "材质与镜头", "zh-Hant" => "材質與鏡頭", "en" => "Material & Lens", "ja" => "材質・カメラ", "ko" => "재질/카메라" },
                                            width: fill,
                                            variant: view_toggle_active,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::MaterialCamera)
                                    } else {
                                        Button(
                                            id: bk_tab_mat_off,
                                            label: tr! { "zh-Hans" => "材质与镜头", "zh-Hant" => "材質與鏡頭", "en" => "Material & Lens", "ja" => "材質・カメラ", "ko" => "재질/카메라" },
                                            width: fill,
                                            variant: sharp_btn,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::MaterialCamera)
                                    }

                                    if draft.bedrock_bake_tab == BedrockBakeTab::ModelExport {
                                        Button(
                                            id: bk_tab_export_on,
                                            label: tr! { "zh-Hans" => "模型与导出", "zh-Hant" => "模型與匯出", "en" => "Model & Export", "ja" => "モデル・出力", "ko" => "모델/내보내기" },
                                            width: fill,
                                            variant: view_toggle_active,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::ModelExport)
                                    } else {
                                        Button(
                                            id: bk_tab_export_off,
                                            label: tr! { "zh-Hans" => "模型与导出", "zh-Hant" => "模型與匯出", "en" => "Model & Export", "ja" => "モデル・出力", "ko" => "모델/내보내기" },
                                            width: fill,
                                            variant: sharp_btn,
                                        ) => draft.bedrock_bake_tab.set(BedrockBakeTab::ModelExport)
                                    }
                                }

                                Stack(height: 492) {
                                    ScrollView {
                                        Column(gap: 8) {
                                            match draft.bedrock_bake_tab {
                                                BedrockBakeTab::SkyLighting => {
                                                    Picker(
                                                        id: bk_ground_mat,
                                                        label: tr! { "zh-Hans" => "地面材质", "zh-Hant" => "地面材質", "en" => "Ground", "ja" => "地面材質", "ko" => "지면 재질" },
                                                        selected: app.bedrock.bake.ground_material,
                                                        style: menu,
                                                    ) => app.set_bedrock_bake_studio_params(
                                                        app.bedrock.bake.ground_material,
                                                        app.bedrock.bake.quality,
                                                        app.bedrock.bake.sun_azimuth_deg,
                                                        app.bedrock.bake.cloud_coverage,
                                                        app.bedrock.bake.atmosphere_density,
                                                        app.bedrock.bake.surface_roughness,
                                                        app.bedrock.bake.surface_clearcoat,
                                                        app.bedrock.bake.surface_metallic,
                                                        app.bedrock.bake.edge_bevel,
                                                        app.bedrock.bake.bloom_strength,
                                                        app.bedrock.bake.fov_deg,
                                                        app.bedrock.bake.dof_aperture,
                                                    )

                                                    Row(gap: 10, align: center) {
                                                        Switch(
                                                            id: bk_trans,
                                                            label: tr! { "zh-Hans" => "透明背景", "zh-Hant" => "透明背景", "en" => "Transparent", "ja" => "背景透過", "ko" => "투명 배경" },
                                                            checked: app.bedrock.bake.transparent_bg,
                                                            style: checkbox,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                        Switch(
                                                            id: bk_sky,
                                                            label: tr! { "zh-Hans" => "物理天空", "zh-Hant" => "物理天空", "en" => "Physical Sky", "ja" => "物理空", "ko" => "물리 하늘" },
                                                            checked: app.bedrock.bake.show_sky,
                                                            style: checkbox,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                        Switch(
                                                            id: bk_clouds,
                                                            label: tr! { "zh-Hans" => "体积云层", "zh-Hant" => "體積雲層", "en" => "Clouds", "ja" => "立体雲", "ko" => "볼륨 구름" },
                                                            checked: app.bedrock.bake.show_clouds,
                                                            style: checkbox,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                    }

                                                    Row(gap: 10, align: center) {
                                                        Switch(
                                                            id: bk_ground,
                                                            label: tr! { "zh-Hans" => "地面反射", "zh-Hant" => "地面反射", "en" => "Ground", "ja" => "地面反射", "ko" => "지면 반사" },
                                                            checked: app.bedrock.bake.show_ground,
                                                            style: checkbox,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                        Switch(
                                                            id: bk_animate_time,
                                                            label: tr! { "zh-Hans" => "昼夜循环", "zh-Hant" => "晝夜循環", "en" => "Day-Night Cycle", "ja" => "昼夜サイクル", "ko" => "주야 순환" },
                                                            checked: app.bedrock.bake.animate_time,
                                                            style: checkbox,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                    }

                                                    Divider

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "时间 (0–24h)", "zh-Hant" => "時間 (0–24h)", "en" => "Time (0–24h)", "ja" => "時刻 (0–24h)", "ko" => "시간 (0–24h)" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}h",
                                                                    "zh-Hant" => "{v}h",
                                                                    "en" => "{v}h",
                                                                    "ja" => "{v}h",
                                                                    "ko" => "{v}h";
                                                                    v: app.bedrock.bake.time_hours
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_time,
                                                            label: tr! { "zh-Hans" => "时间 (0–24h)", "zh-Hant" => "時間 (0–24h)", "en" => "Time (0–24h)", "ja" => "時刻 (0–24h)", "ko" => "시간 (0–24h)" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.time_hours,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 24.0,
                                                            step: 0.25,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "太阳方位", "zh-Hant" => "太陽方位", "en" => "Sun Azimuth", "ja" => "太陽方位", "ko" => "태양 방위각" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}°",
                                                                    "zh-Hant" => "{v}°",
                                                                    "en" => "{v}°",
                                                                    "ja" => "{v}°",
                                                                    "ko" => "{v}°";
                                                                    v: app.bedrock.bake.sun_azimuth_deg
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_sun_azimuth,
                                                            label: tr! { "zh-Hans" => "太阳方位", "zh-Hant" => "太陽方位", "en" => "Sun Azimuth", "ja" => "太陽方位", "ko" => "태양 방위각" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.sun_azimuth_deg,
                                                            continuous: true,
                                                            min: -180.0,
                                                            max: 180.0,
                                                            step: 5.0,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "云层覆盖", "zh-Hant" => "雲層覆蓋", "en" => "Cloud Coverage", "ja" => "雲量", "ko" => "구름량" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.cloud_coverage
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_cloud_cov,
                                                            label: tr! { "zh-Hans" => "云层覆盖", "zh-Hant" => "雲層覆蓋", "en" => "Cloud Coverage", "ja" => "雲量", "ko" => "구름량" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.cloud_coverage,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "空气雾感", "zh-Hant" => "空氣霧感", "en" => "Atmosphere Haze", "ja" => "大気ヘイズ", "ko" => "대기 안개" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.atmosphere_density
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_atmo_dens,
                                                            label: tr! { "zh-Hans" => "空气雾感", "zh-Hant" => "空氣霧感", "en" => "Atmosphere Haze", "ja" => "大気ヘイズ", "ko" => "대기 안개" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.atmosphere_density,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }
                                                }

                                                BedrockBakeTab::MaterialCamera => {
                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "表面粗糙度", "zh-Hant" => "表面粗糙度", "en" => "Roughness", "ja" => "表面粗さ", "ko" => "표면 거칠기" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.surface_roughness
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_roughness,
                                                            label: tr! { "zh-Hans" => "表面粗糙度", "zh-Hant" => "表面粗糙度", "en" => "Roughness", "ja" => "表面粗さ", "ko" => "표면 거칠기" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.surface_roughness,
                                                            continuous: true,
                                                            min: 0.05,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "手办清漆光泽", "zh-Hant" => "公仔清漆光澤", "en" => "Clearcoat Gloss", "ja" => "クリアコート光沢", "ko" => "클리어코트 광택" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.surface_clearcoat
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_clearcoat,
                                                            label: tr! { "zh-Hans" => "手办清漆光泽", "zh-Hant" => "公仔清漆光澤", "en" => "Clearcoat Gloss", "ja" => "クリアコート光沢", "ko" => "클리어코트 광택" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.surface_clearcoat,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "金属反射", "zh-Hant" => "金屬反射", "en" => "Metallic", "ja" => "メタリック", "ko" => "금속 반사" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.surface_metallic
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_metallic,
                                                            label: tr! { "zh-Hans" => "金属反射", "zh-Hant" => "金屬反射", "en" => "Metallic", "ja" => "メタリック", "ko" => "금속 반사" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.surface_metallic,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "棱边微倒角", "zh-Hant" => "稜邊微倒角", "en" => "Edge Bevel", "ja" => "エッジベベル", "ko" => "모서리 베벨" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.edge_bevel
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_bevel,
                                                            label: tr! { "zh-Hans" => "棱边微倒角", "zh-Hant" => "稜邊微倒角", "en" => "Edge Bevel", "ja" => "エッジベベル", "ko" => "모서리 베벨" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.edge_bevel,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "高光辉光 Bloom", "zh-Hant" => "高光輝光 Bloom", "en" => "Bloom", "ja" => "ブルーム", "ko" => "블룸" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.bloom_strength
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_bloom,
                                                            label: tr! { "zh-Hans" => "高光辉光 Bloom", "zh-Hant" => "高光輝光 Bloom", "en" => "Bloom", "ja" => "ブルーム", "ko" => "블룸" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.bloom_strength,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Divider

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "镜头焦段 FOV", "zh-Hant" => "鏡頭焦段 FOV", "en" => "Lens FOV", "ja" => "画角 FOV", "ko" => "렌즈 화각 FOV" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}°",
                                                                    "zh-Hant" => "{v}°",
                                                                    "en" => "{v}°",
                                                                    "ja" => "{v}°",
                                                                    "ko" => "{v}°";
                                                                    v: app.bedrock.bake.fov_deg
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_fov,
                                                            label: tr! { "zh-Hans" => "镜头焦段 FOV", "zh-Hant" => "鏡頭焦段 FOV", "en" => "Lens FOV", "ja" => "画角 FOV", "ko" => "렌즈 화각 FOV" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.fov_deg,
                                                            continuous: true,
                                                            min: 18.0,
                                                            max: 75.0,
                                                            step: 1.0,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "景深虚化 DoF", "zh-Hant" => "景深虛化 DoF", "en" => "Depth of Field", "ja" => "被写界深度 DoF", "ko" => "피사계 심도 DoF" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.dof_aperture
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_dof,
                                                            label: tr! { "zh-Hans" => "景深虚化 DoF", "zh-Hant" => "景深虛化 DoF", "en" => "Depth of Field", "ja" => "被写界深度 DoF", "ko" => "피사계 심도 DoF" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.dof_aperture,
                                                            continuous: true,
                                                            min: 0.0,
                                                            max: 1.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_studio_params(
                                                            app.bedrock.bake.ground_material,
                                                            app.bedrock.bake.quality,
                                                            app.bedrock.bake.sun_azimuth_deg,
                                                            app.bedrock.bake.cloud_coverage,
                                                            app.bedrock.bake.atmosphere_density,
                                                            app.bedrock.bake.surface_roughness,
                                                            app.bedrock.bake.surface_clearcoat,
                                                            app.bedrock.bake.surface_metallic,
                                                            app.bedrock.bake.edge_bevel,
                                                            app.bedrock.bake.bloom_strength,
                                                            app.bedrock.bake.fov_deg,
                                                            app.bedrock.bake.dof_aperture,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "曝光亮度", "zh-Hant" => "曝光亮度", "en" => "Exposure", "ja" => "露出", "ko" => "노출 밝기" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.brightness
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_brightness,
                                                            label: tr! { "zh-Hans" => "曝光亮度", "zh-Hant" => "曝光亮度", "en" => "Exposure", "ja" => "露出", "ko" => "노출 밝기" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.brightness,
                                                            continuous: true,
                                                            min: 0.5,
                                                            max: 2.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                    }

                                                    Column(gap: 2) {
                                                        Row(gap: 6, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "画面对比度", "zh-Hant" => "畫面對比度", "en" => "Contrast", "ja" => "コントラスト", "ko" => "대비" },
                                                                style: caption,
                                                                lines: 1,
                                                            )
                                                            Spacer
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "{v}",
                                                                    "zh-Hant" => "{v}",
                                                                    "en" => "{v}",
                                                                    "ja" => "{v}",
                                                                    "ko" => "{v}";
                                                                    v: app.bedrock.bake.contrast
                                                                },
                                                                style: code,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                        }
                                                        Slider(
                                                            id: bk_contrast,
                                                            label: tr! { "zh-Hans" => "画面对比度", "zh-Hant" => "畫面對比度", "en" => "Contrast", "ja" => "コントラスト", "ko" => "대비" },
                                                            label_hidden: true,
                                                            current: app.bedrock.bake.contrast,
                                                            continuous: true,
                                                            min: 0.5,
                                                            max: 2.0,
                                                            step: 0.05,
                                                        ) => app.set_bedrock_bake_params(
                                                            app.bedrock.bake.preset,
                                                            app.bedrock.bake.time_hours,
                                                            app.bedrock.bake.animate_time,
                                                            app.bedrock.bake.show_clouds,
                                                            app.bedrock.bake.show_sky,
                                                            app.bedrock.bake.show_ground,
                                                            app.bedrock.bake.transparent_bg,
                                                            app.bedrock.bake.brightness,
                                                            app.bedrock.bake.contrast,
                                                            app.bedrock.bake.resolution,
                                                            app.bedrock.bake.custom_width,
                                                            app.bedrock.bake.custom_height,
                                                        )
                                                    }
                                                }

                                                BedrockBakeTab::ModelExport => {
                                                    Row(gap: 6, align: center) {
                                                        Picker(
                                                            id: bk_model,
                                                            label: tr! { "zh-Hans" => "模型", "zh-Hant" => "模型", "en" => "Model", "ja" => "モデル", "ko" => "모델" },
                                                            selected: app.bedrock.model_kind,
                                                            style: menu,
                                                        ) => app.select_bedrock_model(app.bedrock.model_kind)
                                                        Button(
                                                            id: bk_json,
                                                            label: tr! { "zh-Hans" => "导入 JSON…", "zh-Hant" => "匯入 JSON…", "en" => "Import JSON…", "ja" => "JSON 読込…", "ko" => "JSON 가져오기…" },
                                                            pick: draft.bedrock_json_file,
                                                            files: ".json",
                                                            variant: sharp_btn,
                                                        ) => draft.bedrock_pick_trigger.add(1)
                                                    }

                                                    Divider

                                                    Row(gap: 4, align: center) {
                                                        if app.bedrock.bake.preset == BakePreset::Cycles {
                                                            Button(
                                                                id: bk_pre_cyc_on,
                                                                label: tr! { "zh-Hans" => "路径追踪 (Cycles)", "zh-Hant" => "路徑追蹤 (Cycles)", "en" => "Cycles", "ja" => "Cycles", "ko" => "Cycles" },
                                                                width: fill,
                                                                variant: view_toggle_active,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Cycles,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        } else {
                                                            Button(
                                                                id: bk_pre_cyc_off,
                                                                label: tr! { "zh-Hans" => "路径追踪 (Cycles)", "zh-Hant" => "路徑追蹤 (Cycles)", "en" => "Cycles", "ja" => "Cycles", "ko" => "Cycles" },
                                                                width: fill,
                                                                variant: sharp_btn,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Cycles,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        }

                                                        if app.bedrock.bake.preset == BakePreset::Cinematic {
                                                            Button(
                                                                id: bk_pre_cin_on,
                                                                label: tr! { "zh-Hans" => "电影光影", "zh-Hant" => "電影光影", "en" => "Cinematic", "ja" => "シネマ", "ko" => "시네마틱" },
                                                                width: fill,
                                                                variant: view_toggle_active,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Cinematic,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        } else {
                                                            Button(
                                                                id: bk_pre_cin_off,
                                                                label: tr! { "zh-Hans" => "电影光影", "zh-Hant" => "電影光影", "en" => "Cinematic", "ja" => "シネマ", "ko" => "시네마틱" },
                                                                width: fill,
                                                                variant: sharp_btn,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Cinematic,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        }

                                                        if app.bedrock.bake.preset == BakePreset::Normal {
                                                            Button(
                                                                id: bk_pre_norm_on,
                                                                label: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Standard", "ja" => "標準", "ko" => "표준" },
                                                                width: fill,
                                                                variant: view_toggle_active,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Normal,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        } else {
                                                            Button(
                                                                id: bk_pre_norm_off,
                                                                label: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Standard", "ja" => "標準", "ko" => "표준" },
                                                                width: fill,
                                                                variant: sharp_btn,
                                                            ) => app.set_bedrock_bake_params(
                                                                BakePreset::Normal,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                        }
                                                    }

                                                    Picker(
                                                        id: bk_quality,
                                                        label: tr! { "zh-Hans" => "采样品质", "zh-Hant" => "取樣品質", "en" => "Quality", "ja" => "サンプル品質", "ko" => "샘플 품질" },
                                                        selected: app.bedrock.bake.quality,
                                                        style: menu,
                                                    ) => app.set_bedrock_bake_studio_params(
                                                        app.bedrock.bake.ground_material,
                                                        app.bedrock.bake.quality,
                                                        app.bedrock.bake.sun_azimuth_deg,
                                                        app.bedrock.bake.cloud_coverage,
                                                        app.bedrock.bake.atmosphere_density,
                                                        app.bedrock.bake.surface_roughness,
                                                        app.bedrock.bake.surface_clearcoat,
                                                        app.bedrock.bake.surface_metallic,
                                                        app.bedrock.bake.edge_bevel,
                                                        app.bedrock.bake.bloom_strength,
                                                        app.bedrock.bake.fov_deg,
                                                        app.bedrock.bake.dof_aperture,
                                                    )

                                                    Picker(
                                                        id: bk_res,
                                                        label: tr! { "zh-Hans" => "输出分辨率", "zh-Hant" => "輸出解析度", "en" => "Resolution", "ja" => "出力解像度", "ko" => "출력 해상도" },
                                                        selected: app.bedrock.bake.resolution,
                                                        style: menu,
                                                    ) => app.set_bedrock_bake_params(
                                                        app.bedrock.bake.preset,
                                                        app.bedrock.bake.time_hours,
                                                        app.bedrock.bake.animate_time,
                                                        app.bedrock.bake.show_clouds,
                                                        app.bedrock.bake.show_sky,
                                                        app.bedrock.bake.show_ground,
                                                        app.bedrock.bake.transparent_bg,
                                                        app.bedrock.bake.brightness,
                                                        app.bedrock.bake.contrast,
                                                        app.bedrock.bake.resolution,
                                                        app.bedrock.bake.custom_width,
                                                        app.bedrock.bake.custom_height,
                                                    )

                                                    if app.bedrock.bake.resolution == BakeResolution::Custom {
                                                        Row(gap: 8, align: center) {
                                                            NumberInput(
                                                                id: bk_cw,
                                                                label: tr! { "zh-Hans" => "宽", "zh-Hant" => "寬", "en" => "Width", "ja" => "幅", "ko" => "너비" },
                                                                current: app.bedrock.bake.custom_width,
                                                                min: 64,
                                                                max: 8192,
                                                                step: 64,
                                                                precision: 0,
                                                            ) => app.set_bedrock_bake_params(
                                                                app.bedrock.bake.preset,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
                                                            )
                                                            NumberInput(
                                                                id: bk_ch,
                                                                label: tr! { "zh-Hans" => "高", "zh-Hant" => "高", "en" => "Height", "ja" => "高さ", "ko" => "높이" },
                                                                current: app.bedrock.bake.custom_height,
                                                                min: 64,
                                                                max: 8192,
                                                                step: 64,
                                                                precision: 0,
                                                            ) => app.set_bedrock_bake_params(
                                                                app.bedrock.bake.preset,
                                                                app.bedrock.bake.time_hours,
                                                                app.bedrock.bake.animate_time,
                                                                app.bedrock.bake.show_clouds,
                                                                app.bedrock.bake.show_sky,
                                                                app.bedrock.bake.show_ground,
                                                                app.bedrock.bake.transparent_bg,
                                                                app.bedrock.bake.brightness,
                                                                app.bedrock.bake.contrast,
                                                                app.bedrock.bake.resolution,
                                                                app.bedrock.bake.custom_width,
                                                                app.bedrock.bake.custom_height,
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

                    Divider
                    // 3. Compact footer: output spec summary | Close / Export PNG / Insert to Canvas Layer
                    Row(gap: 8, align: center) {
                        if app.bedrock.bake.resolution == BakeResolution::Custom {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{w}×{h} · {spp} spp",
                                    "zh-Hant" => "{w}×{h} · {spp} spp",
                                    "en" => "{w}×{h} · {spp} spp",
                                    "ja" => "{w}×{h} · {spp} spp",
                                    "ko" => "{w}×{h} · {spp} spp";
                                    w: app.bedrock.bake.custom_width,
                                    h: app.bedrock.bake.custom_height,
                                    spp: app.bedrock.bake.target_samples
                                },
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{res} · {spp} spp",
                                    "zh-Hant" => "{res} · {spp} spp",
                                    "en" => "{res} · {spp} spp",
                                    "ja" => "{res} · {spp} spp",
                                    "ko" => "{res} · {spp} spp";
                                    res: app.bedrock.bake.resolution,
                                    spp: app.bedrock.bake.target_samples
                                },
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                        Spacer
                        Button(
                            id: bk_close,
                            label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: bk_export_png,
                            label: tr! { "zh-Hans" => "导出 PNG…", "zh-Hant" => "匯出 PNG…", "en" => "Export PNG…", "ja" => "PNG 書出…", "ko" => "PNG 내보내기…" },
                            save: draft.export_bedrock_path,
                            suggested_name: tr! { "zh-Hans" => "bedrock_bake.png", "zh-Hant" => "bedrock_bake.png", "en" => "bedrock_bake.png", "ja" => "bedrock_bake.png", "ko" => "bedrock_bake.png" },
                            variant: sharp_btn,
                        ) => app.export_bedrock_bake_png(draft.export_bedrock_path)
                        Button(
                            id: bk_insert_canvas,
                            label: tr! { "zh-Hans" => "插入到画布图层", "zh-Hant" => "插入到畫布圖層", "en" => "Insert to Canvas Layer", "ja" => "キャンバスレイヤーに挿入", "ko" => "캔버스 레이어에 삽입" },
                            prominence: prominent,
                            variant: sharp_primary,
                        ) => app.host3d_bedrock_bake_insert_to_canvas()
                    }
                }
            }
        } => app.close_dialog()
    }
}
