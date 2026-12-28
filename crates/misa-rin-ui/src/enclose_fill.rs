//! Freehand fill controls shared by the horizontal bar and the SAI2/CSP docks.
use crate::state::StudioDraft;
use crate::tool_bar::{scrub_tick_track, scrub_tick_track_props};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, EncloseMode};

#[component]
pub fn enclose_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            enclose_mode_picker(app: app)
            enclose_region_options(app: app)
            enclose_gap_control(app: app)
            enclose_tolerance_control(app: app)
            enclose_expand_control(app: app)
            PopoverButton(
                id: enclose_settings,
                icon: "assets/icons/settings.svg",
                label: tr! { "zh-Hans" => "涂抹填色设置", "zh-Hant" => "塗抹填色設定", "en" => "Fill Settings", "ja" => "塗りつぶし設定", "ko" => "채우기 설정" },
                height: 28,
                prominence: plain,
                placement: below,
                presented: draft.enclose_pop_open,
            ) {
                Column(gap: 6, padding: 10, width: 244) {
                    enclose_reference_options(app: app)
                }
            }
        }
    }
}

#[component]
pub fn enclose_options_docked(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            enclose_mode_picker(app: app)
            enclose_region_options(app: app)
            Flow(gap: 6) {
                enclose_gap_control(app: app)
                enclose_tolerance_control(app: app)
                enclose_expand_control(app: app)
            }
            enclose_reference_options(app: app)
        }
    }
}

#[component]
fn enclose_mode_picker(app: misarin::Client) -> impl View {
    ui! {
        Tooltip(
            content: tr! { "zh-Hans" => "涂抹模式", "zh-Hant" => "塗抹模式", "en" => "Fill Mode", "ja" => "塗り方", "ko" => "채우기 모드" },
            detail: tr! {
                "zh-Hans" => "圈住线稿铺底色，或划过多个区域一次分色。落笔时按住 Shift 可临时切换模式。",
                "zh-Hant" => "圈住線稿鋪底色，或劃過多個區域一次分色。落筆時按住 Shift 可暫時切換模式。",
                "en" => "Enclose areas to lay down a base color, or stroke across several areas to recolor them. Hold Shift when starting a stroke to switch modes for that stroke.",
                "ja" => "囲って下塗りするか、複数の領域をなぞって塗り分けます。Shift を押しながら描き始めると、その一筆だけモードが切り替わります。",
                "ko" => "선화를 둘러 밑색을 칠하거나 여러 영역을 가로질러 한 번에 색을 바꿉니다. Shift를 누른 채 그리기 시작하면 해당 획만 모드가 전환됩니다.",
            },
        ) {
            Picker(
                id: enclose_mode,
                label: tr! { "zh-Hans" => "涂抹模式", "zh-Hant" => "塗抹模式", "en" => "Fill Mode", "ja" => "塗り方", "ko" => "채우기 모드" },
                selected: app.tools.enclose_mode,
                style: segmented,
                label_hidden: true,
            ) => app.set_enclose_mode(app.tools.enclose_mode)
        }
    }
}

#[component]
fn enclose_region_options(app: misarin::Client) -> impl View {
    ui! {
        if app.tools.enclose_mode == EncloseMode::Cross {
            Tooltip(
                content: tr! { "zh-Hans" => "忽略外部区域", "zh-Hant" => "忽略外部區域", "en" => "Ignore Exterior", "ja" => "外側を除外", "ko" => "외부 영역 무시" },
                detail: tr! {
                    "zh-Hans" => "笔尖划出轮廓时，跳过与画布外部相通的背景。",
                    "zh-Hant" => "筆尖劃出輪廓時，跳過與畫布外部相通的背景。",
                    "en" => "Skip the background outside the outlines, even when the stroke crosses it.",
                    "ja" => "ペン先が輪郭の外に出ても、背景は塗りません。",
                    "ko" => "펜이 윤곽선 밖으로 나가도 바깥 배경은 칠하지 않습니다.",
                },
            ) {
                Switch(
                    id: enclose_ignore_exterior,
                    label: tr! { "zh-Hans" => "忽略外部区域", "zh-Hant" => "忽略外部區域", "en" => "Ignore Exterior", "ja" => "外側を除外", "ko" => "외부 영역 무시" },
                    checked: app.tools.enclose_ignore_exterior,
                    style: checkbox,
                ) => app.set_enclose_ignore_exterior(app.tools.enclose_ignore_exterior)
            }
        } else {
            enclose_target_picker(app: app)
        }
    }
}

#[component]
fn enclose_target_picker(app: misarin::Client) -> impl View {
    ui! {
        Tooltip(
            content: tr! { "zh-Hans" => "对象颜色", "zh-Hant" => "對象顏色", "en" => "Target Color", "ja" => "対象色", "ko" => "대상색" },
            detail: tr! {
                "zh-Hans" => "选择要填充的区域。参照图层含白底时，请选白色或白色和透明。",
                "zh-Hant" => "選擇要填滿的區域。參照圖層含白底時，請選白色或白色和透明。",
                "en" => "Choose which regions to fill. Include white when the reference has a white background.",
                "ja" => "塗る領域を選択します。参照先に白い背景がある場合は白を含めてください。",
                "ko" => "채울 영역을 선택합니다. 참조에 흰색 배경이 있으면 흰색을 포함하세요.",
            },
        ) {
            Picker(
                id: enclose_target,
                label: tr! { "zh-Hans" => "对象颜色", "zh-Hant" => "對象顏色", "en" => "Target Color", "ja" => "対象色", "ko" => "대상색" },
                selected: app.tools.enclose_target,
                style: menu,
                label_hidden: true,
            ) => app.set_enclose_target(app.tools.enclose_target)
        }
    }
}

#[component]
fn enclose_reference_options(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            if app.tools.enclose_mode == EncloseMode::Cross {
                Tooltip(
                    content: tr! { "zh-Hans" => "跨图层参照", "zh-Hant" => "跨圖層參照", "en" => "Reference Other Layers", "ja" => "他のレイヤーを参照", "ko" => "다른 레이어 참조" },
                    detail: tr! {
                        "zh-Hans" => "优先使用上方可见线稿，找不到时再参照下方图层。关闭后只参照当前图层。",
                        "zh-Hant" => "優先使用上方可見線稿，找不到時再參照下方圖層。關閉後只參照目前圖層。",
                        "en" => "Use visible line art above the paint layer first, then look below if needed. Turn off to use only the current layer.",
                        "ja" => "上の表示レイヤーの線画を優先し、なければ下のレイヤーを参照します。オフにすると現在のレイヤーだけを参照します。",
                        "ko" => "위쪽에 보이는 선화를 먼저 참조하고 없으면 아래쪽 레이어를 참조합니다. 끄면 현재 레이어만 참조합니다.",
                    },
                ) {
                    Switch(
                        id: cross_all_layers,
                        label: tr! { "zh-Hans" => "跨图层参照", "zh-Hant" => "跨圖層參照", "en" => "Reference Other Layers", "ja" => "他のレイヤーを参照", "ko" => "다른 레이어 참조" },
                        checked: app.tools.enclose_all_layers,
                        style: checkbox,
                    ) => app.set_enclose_all_layers(app.tools.enclose_all_layers)
                }
            } else {
                Switch(
                    id: enclose_all_layers,
                    label: tr! { "zh-Hans" => "参照所有可见图层", "zh-Hant" => "參照所有可見圖層", "en" => "Refer to all visible layers", "ja" => "すべての表示レイヤーを参照", "ko" => "표시된 모든 레이어 참조" },
                    checked: app.tools.enclose_all_layers,
                    style: checkbox,
                ) => app.set_enclose_all_layers(app.tools.enclose_all_layers)
            }
            if app.tools.enclose_mode == EncloseMode::Enclose || app.tools.enclose_ignore_exterior {
                Switch(
                    id: enclose_canvas_edge,
                    label: tr! { "zh-Hans" => "沿画布边缘闭合", "zh-Hant" => "沿畫布邊緣閉合", "en" => "Close at canvas edges", "ja" => "キャンバス端で閉じる", "ko" => "캔버스 가장자리에서 닫기" },
                    checked: app.tools.enclose_canvas_edge,
                    style: checkbox,
                ) => app.set_enclose_canvas_edge(app.tools.enclose_canvas_edge)
            }
            Row(gap: 6, align: center) {
                Text(content: tr! { "zh-Hans" => "抗锯齿", "zh-Hant" => "抗鋸齒", "en" => "Antialias", "ja" => "アンチエイリアス", "ko" => "안티앨리어싱" }, style: caption, lines: 1)
                Slider(
                    id: enclose_aa,
                    label: tr! { "zh-Hans" => "抗锯齿级别", "zh-Hant" => "抗鋸齒級別", "en" => "Antialias Level", "ja" => "アンチエイリアス強度", "ko" => "안티앨리어싱 단계" },
                    label_hidden: true,
                    current: app.tools.enclose_antialias,
                    continuous: true,
                    min: 0,
                    max: 9,
                    step: 1,
                ) => app.set_enclose_antialias(app.tools.enclose_antialias)
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.tools.enclose_antialias }, style: code, lines: 1)
            }
        }
    }
}

#[component]
fn enclose_gap_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_enclose_gap_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Watch(value: app.tools.enclose_gap_pos) => draft.scrub_enclose_gap.set(app.tools.enclose_gap_pos)
                Stack(variant: scrub_box, width: 106, height: 28) {}
            }
            Tooltip(
                content: tr! { "zh-Hans" => "间隙", "zh-Hant" => "間隙", "en" => "Gap", "ja" => "隙間", "ko" => "틈새" },
                detail: tr! {
                    "zh-Hans" => "填色时沿线头方向补齐缺口，不改动线稿。数值为最大连接距离（0–64 像素），设为 0 关闭。",
                    "zh-Hant" => "填色時沿線頭方向補齊缺口，不改動線稿。數值為最大連接距離（0–64 像素），設為 0 關閉。",
                    "en" => "Follow the direction of line ends to bridge gaps during filling without changing the line art. Set the maximum distance (0–64 px), or use 0 to turn this off.",
                    "ja" => "塗りつぶすときだけ線の端の向きに沿って隙間を閉じます。元の線画は変わりません。接続する最大距離（0～64 px）を指定し、0 で無効にします。",
                    "ko" => "채울 때 선 끝의 방향을 따라 틈을 메우며 원본 선화는 바꾸지 않습니다. 최대 연결 거리(0~64 px)를 지정하세요. 0으로 설정하면 꺼집니다.",
                },
            ) {
                Swipe(
                    id: scrub_ef_gap,
                    label: tr! { "zh-Hans" => "间隙", "zh-Hant" => "間隙", "en" => "Gap", "ja" => "隙間", "ko" => "틈새" },
                    value: draft.scrub_enclose_gap,
                    min: 0,
                    max: 100,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_enclose_gap_active,
                ) {
                    Column(gap: 0, width: 106, height: 26, align: center) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                            Text(content: tr! { "zh-Hans" => "间隙", "zh-Hant" => "間隙", "en" => "Gap", "ja" => "隙間", "ko" => "틈새" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.tools.enclose_gap }, style: code, lines: 1)
                        }
                        scrub_tick_track(pos: draft.scrub_enclose_gap)
                    }
                } => app.set_enclose_gap_pos(draft.scrub_enclose_gap)
            }
        }
    }
}

#[component]
fn enclose_tolerance_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_enclose_tolerance_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Watch(value: app.tools.enclose_tolerance_pos) => draft.scrub_enclose_tolerance.set(app.tools.enclose_tolerance_pos)
                Stack(variant: scrub_box, width: 106, height: 28) {}
            }
            Tooltip(
                content: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" },
                detail: tr! { "zh-Hans" => "调节填色时允许的色差（0–255）。数值越高，越容易忽略浅色线条。", "zh-Hant" => "調節填色時允許的色差（0–255）。數值越高，越容易忽略淺色線條。", "en" => "Adjust the color tolerance for filling (0–255). Higher values ignore fainter lines.", "ja" => "塗りつぶし時の色差の許容値（0～255）。大きいほど薄い線を無視します。", "ko" => "채울 때 허용할 색상 차이를 조절합니다(0–255). 높을수록 옅은 선을 무시합니다." },
            ) {
                Swipe(
                    id: scrub_ef_tolerance,
                    label: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" },
                    value: draft.scrub_enclose_tolerance,
                    min: 0,
                    max: 100,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_enclose_tolerance_active,
                ) {
                    Column(gap: 0, width: 106, height: 26, align: center) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                            Text(content: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.tools.enclose_tolerance }, style: code, lines: 1)
                        }
                        scrub_tick_track(pos: draft.scrub_enclose_tolerance)
                    }
                } => app.set_enclose_tolerance_pos(draft.scrub_enclose_tolerance)
            }
        }
    }
}

#[component]
fn enclose_expand_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if draft.scrub_enclose_expand_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Watch(value: app.tools.enclose_expand_pos) => draft.scrub_enclose_expand.set(app.tools.enclose_expand_pos)
                Stack(variant: scrub_box, width: 106, height: 28) {}
            }
            Tooltip(
                content: tr! { "zh-Hans" => "扩缩", "zh-Hant" => "擴縮", "en" => "Offset", "ja" => "拡縮", "ko" => "확축" },
                detail: tr! { "zh-Hans" => "向外扩展或向内收缩底色边缘（−16 到 +16 像素）。", "zh-Hant" => "向外擴展或向內收縮底色邊緣（−16 到 +16 像素）。", "en" => "Expand or shrink the filled area (−16 to +16 px).", "ja" => "塗る領域を拡大・縮小します（−16～+16 px）。", "ko" => "채울 영역을 확대하거나 축소합니다(−16~+16 px)." },
            ) {
                Swipe(
                    id: scrub_ef_expand,
                    label: tr! { "zh-Hans" => "扩缩", "zh-Hant" => "擴縮", "en" => "Offset", "ja" => "拡縮", "ko" => "확축" },
                    value: draft.scrub_enclose_expand,
                    min: 0,
                    max: 100,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_enclose_expand_active,
                ) {
                    Column(gap: 0, width: 106, height: 26, align: center) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                            Text(content: tr! { "zh-Hans" => "扩缩", "zh-Hant" => "擴縮", "en" => "Offset", "ja" => "拡縮", "ko" => "확축" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.tools.enclose_expand }, style: code, lines: 1)
                        }
                        scrub_tick_track(pos: draft.scrub_enclose_expand)
                    }
                } => app.set_enclose_expand_pos(draft.scrub_enclose_expand)
            }
        }
    }
}
