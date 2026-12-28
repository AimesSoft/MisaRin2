//! Independent controls shared by the horizontal bar and the SAI2 dock.
use crate::state::StudioDraft;
use crate::tool_bar::{scrub_tick_track, scrub_tick_track_props};
use bern::prelude::*;
use misa_rin_protocol::misarin;

#[component]
pub fn enclose_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            enclose_target_picker(app: app)
            enclose_gap_control(app: app)
            enclose_tolerance_control(app: app)
            enclose_expand_control(app: app)
            PopoverButton(
                id: enclose_settings,
                icon: "assets/icons/settings.svg",
                label: tr! { "zh-Hans" => "围住涂抹设置", "zh-Hant" => "圍住塗抹設定", "en" => "Enclose and Fill Settings", "ja" => "囲って塗る設定", "ko" => "에워싸고 칠하기 설정" },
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
            enclose_target_picker(app: app)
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
            Switch(
                id: enclose_all_layers,
                label: tr! { "zh-Hans" => "参照所有可见图层", "zh-Hant" => "參照所有可見圖層", "en" => "Refer to all visible layers", "ja" => "すべての表示レイヤーを参照", "ko" => "표시된 모든 레이어 참조" },
                checked: app.tools.enclose_all_layers,
                style: checkbox,
            ) => app.set_enclose_all_layers(app.tools.enclose_all_layers)
            Switch(
                id: enclose_canvas_edge,
                label: tr! { "zh-Hans" => "沿画布边缘闭合", "zh-Hant" => "沿畫布邊緣閉合", "en" => "Close at canvas edges", "ja" => "キャンバス端で閉じる", "ko" => "캔버스 가장자리에서 닫기" },
                checked: app.tools.enclose_canvas_edge,
                style: checkbox,
            ) => app.set_enclose_canvas_edge(app.tools.enclose_canvas_edge)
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
                detail: tr! { "zh-Hans" => "闭合线稿中的小间隙（0–64 像素）。设为 0 只填完全封闭的区域。", "zh-Hant" => "閉合線稿中的小間隙（0–64 像素）。設為 0 只填完全封閉的區域。", "en" => "Close small gaps in the line art (0–64 px). Set to 0 for fully closed areas only.", "ja" => "線画の小さな隙間を閉じます（0～64 px）。0 では完全に閉じた部分だけを塗ります。", "ko" => "선화의 작은 틈새를 닫습니다(0–64 px). 0은 완전히 닫힌 영역만 채웁니다." },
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
                detail: tr! { "zh-Hans" => "放宽与对象颜色的差异（0–255）。数值越高，越容易忽略浅色线条。", "zh-Hant" => "放寬與對象顏色的差異（0–255）。數值越高，越容易忽略淺色線條。", "en" => "Allow a greater difference from the target color (0–255). Higher values ignore fainter lines.", "ja" => "対象色との色差の許容値（0～255）。大きいほど薄い線を無視します。", "ko" => "대상색과의 차이를 허용합니다(0–255). 높을수록 옅은 선을 무시합니다." },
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
