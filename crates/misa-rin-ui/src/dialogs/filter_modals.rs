//! Shared real-time filter parameter controls and fallback filter modal.

use bern::prelude::*;
use misa_rin_protocol::misarin::{self, FilterKind};

/// Shared real-time filter parameter controls.
/// Reused by the non-modal floating HUD panel in `canvas_view::filter_floating_panel`
/// and the fallback `filter_modal`.
#[component]
pub fn filter_params_controls(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 8) {
            match app.filter_session.kind {
                FilterKind::EdgeSoftening => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "边缘柔化等级",
                            "zh-Hant" => "邊緣柔化等級",
                            "en" => "Edge Softening Level",
                            "ja" => "エッジ滑らか化強度",
                            "ko" => "가장자리 부드럽게 강도"
                        },
                        detail: tr! {
                            "zh-Hans" => "平滑线稿与色块锯齿同时保持线条密度（0–9），0 级关闭，越高越柔和。",
                            "zh-Hant" => "平滑線稿與色塊鋸齒同時保持線條密度（0–9），0 級關閉，越高越柔和。",
                            "en" => "Smooth aliased edges while keeping Retas-like line density (0–9); 0 disables softening.",
                            "ja" => "線密度を保ちつつジャギーを滑らかにします（0〜9）。0 は無効、高いほど柔らかくなります。",
                            "ko" => "선 밀도를 유지하면서 계단 현상을 완화합니다(0~9). 0은 끄기, 높을수록 부드러워집니다."
                        },
                    ) {
                        Slider(
                            id: flt_es,
                            label: tr! { "zh-Hans" => "柔化等级", "zh-Hant" => "柔化等級", "en" => "Level", "ja" => "強度", "ko" => "강도" },
                            current: app.filter_session.edge_softening_level,
                            continuous: true,
                            min: 0,
                            max: 9,
                            step: 1,
                        ) => app.set_filter_params(0.0, 0.0, 0.0, app.filter_session.edge_softening_level)
                    }
                }
                FilterKind::LineNarrow => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "线条收窄像素",
                            "zh-Hant" => "線條收窄像素",
                            "en" => "Line Narrow Radius",
                            "ja" => "線の細らせ幅",
                            "ko" => "선 가늘게 반경"
                        },
                        detail: tr! {
                            "zh-Hans" => "向内收窄线条边缘（0–20 px）。用数值框按 0.01 px 微调。",
                            "zh-Hant" => "向內收窄線條邊緣（0–20 px）。用數值欄以 0.01 px 微調。",
                            "en" => "Thin strokes inward by 0–20 px. Use the number field to fine-tune in 0.01 px steps.",
                            "ja" => "線の縁を内側に縮めます（0〜20 px）。数値欄で 0.01 px ずつ微調整できます。",
                            "ko" => "선 가장자리를 안쪽으로 줄입니다(0~20 px). 숫자 필드에서 0.01 px 단위로 조절할 수 있습니다."
                        },
                    ) {
                        Column(gap: 4) {
                            NumberInput(
                                id: flt_ln_value,
                                label: tr! { "zh-Hans" => "收窄 (px)", "zh-Hant" => "收窄 (px)", "en" => "Narrow (px)", "ja" => "細くする (px)", "ko" => "가늘게 (px)" },
                                current: app.filter_session.line_narrow_px,
                                min: 0,
                                max: 20,
                                step: 0.01,
                                precision: 2,
                            ) => app.set_filter_params(app.filter_session.line_narrow_px, 0.0, 0.0, 0)
                            Slider(
                                id: flt_ln,
                                label: tr! { "zh-Hans" => "收窄 (px)", "zh-Hant" => "收窄 (px)", "en" => "Narrow (px)", "ja" => "細くする (px)", "ko" => "가늘게 (px)" },
                                label_hidden: true,
                                current: app.filter_session.line_narrow_px,
                                continuous: true,
                                min: 0,
                                max: 20,
                                step: 0.01,
                            ) => app.set_filter_params(app.filter_session.line_narrow_px, 0.0, 0.0, 0)
                        }
                    }
                }
                FilterKind::FillExpand => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "填色扩展像素",
                            "zh-Hant" => "填色擴展像素",
                            "en" => "Fill Expand Radius",
                            "ja" => "塗り拡張幅",
                            "ko" => "채색 확장 반경"
                        },
                        detail: tr! {
                            "zh-Hans" => "向外扩展色块边缘，填补线稿旁的白缝（0–20 px）。用数值框按 0.01 px 微调。",
                            "zh-Hant" => "向外擴展色塊邊緣，填補線稿旁的白縫（0–20 px）。用數值欄以 0.01 px 微調。",
                            "en" => "Expand fill edges by 0–20 px to close gaps along line art. Fine-tune in 0.01 px steps in the number field.",
                            "ja" => "塗りを外側に広げて線画との隙間を埋めます（0〜20 px）。数値欄で 0.01 px ずつ微調整できます。",
                            "ko" => "채색 영역을 바깥쪽으로 넓혀 선화와의 틈을 메웁니다(0~20 px). 숫자 필드에서 0.01 px 단위로 조절할 수 있습니다."
                        },
                    ) {
                        Column(gap: 4) {
                            NumberInput(
                                id: flt_fe_value,
                                label: tr! { "zh-Hans" => "扩展 (px)", "zh-Hant" => "擴展 (px)", "en" => "Expand (px)", "ja" => "拡張 (px)", "ko" => "확장 (px)" },
                                current: app.filter_session.fill_expand_px,
                                min: 0,
                                max: 20,
                                step: 0.01,
                                precision: 2,
                            ) => app.set_filter_params(app.filter_session.fill_expand_px, 0.0, 0.0, 0)
                            Slider(
                                id: flt_fe,
                                label: tr! { "zh-Hans" => "扩展 (px)", "zh-Hant" => "擴展 (px)", "en" => "Expand (px)", "ja" => "拡張 (px)", "ko" => "확장 (px)" },
                                label_hidden: true,
                                current: app.filter_session.fill_expand_px,
                                continuous: true,
                                min: 0,
                                max: 20,
                                step: 0.01,
                            ) => app.set_filter_params(app.filter_session.fill_expand_px, 0.0, 0.0, 0)
                        }
                    }
                }
                FilterKind::GaussianBlur => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "高斯模糊半径",
                            "zh-Hant" => "高斯模糊半徑",
                            "en" => "Gaussian Blur Radius",
                            "ja" => "ガウスぼかし半径",
                            "ko" => "가우시안 블러 반경"
                        },
                        detail: tr! {
                            "zh-Hans" => "控制高斯卷积模糊范围（0–1000 px），数值越大虚化与景深感越强。",
                            "zh-Hant" => "控制高斯捲積模糊範圍（0–1000 px），數值越大虛化與景深感越強。",
                            "en" => "Control Gaussian blur spread (0–1000 px); higher values create stronger soft focus and depth.",
                            "ja" => "ぼかし範囲（0〜1000 px）を調整します。大きいほど強いボケ味や被写界深度が出ます。",
                            "ko" => "블러 확산 범위(0~1000 px)를 조절합니다. 값이 클수록 흐림과 심도 효과가 강해집니다."
                        },
                    ) {
                        Slider(
                            id: flt_gb,
                            label: tr! { "zh-Hans" => "半径 (px)", "zh-Hant" => "半徑 (px)", "en" => "Radius (px)", "ja" => "半径 (px)", "ko" => "반경 (px)" },
                            current: app.filter_session.gaussian_blur_radius,
                            continuous: true,
                            min: 0,
                            max: 1000,
                            step: 0.5,
                        ) => app.set_filter_params(app.filter_session.gaussian_blur_radius, 0.0, 0.0, 0)
                    }
                }
                FilterKind::LeakRemoval => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "去除漏色半径",
                            "zh-Hant" => "去除漏色半徑",
                            "en" => "Leak Removal Radius",
                            "ja" => "塗り残し除去幅",
                            "ko" => "색 번짐/빈틈 제거 반경"
                        },
                        detail: tr! {
                            "zh-Hans" => "自动填补色块边缘针眼与漏色（0–20 px），数值越大修复范围越广。",
                            "zh-Hant" => "自動填補色塊邊緣針眼與漏色（0–20 px），數值越大修復範圍越廣。",
                            "en" => "Detect and fill tiny unpainted pinholes and cel gaps (0–20 px); higher values bridge wider gaps.",
                            "ja" => "線際の細かな塗り残し・ピンホールを自動修復します（0〜20 px）。高いほど広い隙間に対応します。",
                            "ko" => "채색 경계의 미세한 빈틈과 핀홀을 자동 메웁니다(0~20 px). 클수록 넓은 틈을 복구합니다."
                        },
                    ) {
                        Slider(
                            id: flt_lr,
                            label: tr! { "zh-Hans" => "针眼填补 (px)", "zh-Hant" => "針眼填補 (px)", "en" => "Radius (px)", "ja" => "除去幅 (px)", "ko" => "제거 반경 (px)" },
                            current: app.filter_session.leak_removal_px,
                            continuous: true,
                            min: 0,
                            max: 20,
                            step: 1,
                        ) => app.set_filter_params(0.0, 0.0, 0.0, app.filter_session.leak_removal_px)
                    }
                }
                FilterKind::HueSaturation => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "色相偏移",
                            "zh-Hant" => "色相偏移",
                            "en" => "Hue Shift",
                            "ja" => "色相シフト",
                            "ko" => "색조 이동"
                        },
                        detail: tr! {
                            "zh-Hans" => "沿色相环旋转图层整体色调（-180° 至 180°），快速改变配色倾向。",
                            "zh-Hant" => "沿色相環旋轉圖層整體色調（-180° 至 180°），快速改變配色傾向。",
                            "en" => "Rotate all layer hues around the color wheel (-180° to 180°) to recolor palettes quickly.",
                            "ja" => "色相環に沿ってレイヤー全体の色味を回転（-180°〜180°）し、配色を素早く変更します。",
                            "ko" => "색상환을 따라 레이어 전체 색조를 회전(-180°~180°)해 배색을 빠르게 변경합니다."
                        },
                    ) {
                        Slider(
                            id: flt_h,
                            label: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" },
                            current: app.filter_session.hue,
                            continuous: true,
                            min: -180,
                            max: 180,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.hue, app.filter_session.saturation, app.filter_session.lightness, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "饱和度调整",
                            "zh-Hant" => "飽和度調整",
                            "en" => "Saturation",
                            "ja" => "彩度調整",
                            "ko" => "채도 조절"
                        },
                        detail: tr! {
                            "zh-Hans" => "增减色彩鲜艳程度（-100 至 100），正值更艳丽，负值趋向低饱和灰调。",
                            "zh-Hant" => "增減色彩鮮豔程度（-100 至 100），正值更豔麗，負值趨向低飽和灰調。",
                            "en" => "Boost or mute color vividness (-100 to 100); negative values desaturate toward grayscale.",
                            "ja" => "色の鮮やかさを増減（-100〜100）します。プラスで鮮やか、マイナスで無彩色に近づきます。",
                            "ko" => "색상의 선명도를 증감(-100~100)합니다. 양수는 선명하게, 음수는 무채색에 가깝게 만듭니다."
                        },
                    ) {
                        Slider(
                            id: flt_s,
                            label: tr! { "zh-Hans" => "饱和度", "zh-Hant" => "飽和度", "en" => "Saturation", "ja" => "彩度", "ko" => "채도" },
                            current: app.filter_session.saturation,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.hue, app.filter_session.saturation, app.filter_session.lightness, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "明度调整",
                            "zh-Hant" => "明度調整",
                            "en" => "Lightness",
                            "ja" => "明度調整",
                            "ko" => "명도 조절"
                        },
                        detail: tr! {
                            "zh-Hans" => "整体提亮或压暗当前图层亮度（-100 至 100），正值偏白，负值偏暗。",
                            "zh-Hant" => "整體提亮或壓暗目前圖層亮度（-100 至 100），正值偏白，負值偏暗。",
                            "en" => "Shift overall layer lightness (-100 to 100); positive lightens toward white, negative darkens.",
                            "ja" => "レイヤー全体の明度を上下（-100〜100）します。プラスで白く、マイナスで暗くなります。",
                            "ko" => "현재 레이어의 전체 밝기를 조절(-100~100)합니다. 양수는 밝게, 음수는 어둡게 만듭니다."
                        },
                    ) {
                        Slider(
                            id: flt_l,
                            label: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Lightness", "ja" => "明度", "ko" => "명도" },
                            current: app.filter_session.lightness,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.hue, app.filter_session.saturation, app.filter_session.lightness, 0)
                    }
                }
                FilterKind::BrightnessContrast => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "亮度调整",
                            "zh-Hant" => "亮度調整",
                            "en" => "Brightness",
                            "ja" => "明るさ調整",
                            "ko" => "밝기 조절"
                        },
                        detail: tr! {
                            "zh-Hans" => "线性提升或降低画面整体曝光明暗（-100 至 100）。",
                            "zh-Hant" => "線性提升或降低畫面整體曝光明暗（-100 至 100）。",
                            "en" => "Linearly raise or lower overall layer exposure (-100 to 100).",
                            "ja" => "レイヤー全体の露出を線形に明るくまたは暗く調整（-100〜100）します。",
                            "ko" => "레이어 전체의 노출 밝기를 선형으로 높이거나 낮춥니다(-100~100)."
                        },
                    ) {
                        Slider(
                            id: flt_br,
                            label: tr! { "zh-Hans" => "亮度", "zh-Hant" => "亮度", "en" => "Brightness", "ja" => "明るさ", "ko" => "밝기" },
                            current: app.filter_session.brightness,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.brightness, app.filter_session.contrast, 0.0, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "对比度调整",
                            "zh-Hant" => "對比度調整",
                            "en" => "Contrast",
                            "ja" => "コントラスト調整",
                            "ko" => "대비 조절"
                        },
                        detail: tr! {
                            "zh-Hans" => "拉伸或压缩明暗反差（-100 至 100），正值层次更锐利，负值更柔和偏灰。",
                            "zh-Hant" => "拉伸或壓縮明暗反差（-100 至 100），正值層次更銳利，負值更柔和偏灰。",
                            "en" => "Expand or compress tonal separation (-100 to 100); positive adds punch, negative softens.",
                            "ja" => "明暗のメリハリを調整（-100〜100）します。プラスでくっきり、マイナスで柔らかく平坦になります。",
                            "ko" => "명암 격차를 늘리거나 줄입니다(-100~100). 양수는 선명하게, 음수는 부드럽게 만듭니다."
                        },
                    ) {
                        Slider(
                            id: flt_ct,
                            label: tr! { "zh-Hans" => "对比度", "zh-Hant" => "對比度", "en" => "Contrast", "ja" => "コントラスト", "ko" => "대비" },
                            current: app.filter_session.contrast,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.brightness, app.filter_session.contrast, 0.0, 0)
                    }
                }
                FilterKind::ColorRange => {
                    Row(gap: 6, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "色数", "zh-Hant" => "色數", "en" => "Colors", "ja" => "色数", "ko" => "색상 수" },
                            style: caption2,
                            emphasis: secondary,
                        )
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{cur} → {tgt}",
                                "zh-Hant" => "{cur} → {tgt}",
                                "en" => "{cur} → {tgt}",
                                "ja" => "{cur} → {tgt}",
                                "ko" => "{cur} → {tgt}";
                                cur: app.filter_session.color_range_current_colors,
                                tgt: app.filter_session.color_range_target_colors
                            },
                            style: code,
                        )
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "色彩范围目标色数",
                            "zh-Hant" => "色彩範圍目標色數",
                            "en" => "Target Color Count",
                            "ja" => "目標色数",
                            "ko" => "목표 색상 수"
                        },
                        detail: tr! {
                            "zh-Hans" => "将当前图层颜色量化合并为指定色数（1–256），适合赛璐璐减色与像素化。",
                            "zh-Hant" => "將目前圖層顏色量化合併為指定色數（1–256），適合賽璐璐減色與像素化。",
                            "en" => "Quantize layer colors down to 1–256 distinct shades for cel simplification or pixel palettes.",
                            "ja" => "レイヤーの色を指定色数（1〜256）へ減色量子化します。アニメ塗り整理やドット化に最適です。",
                            "ko" => "레이어의 색상을 지정한 수(1~256)로 양자화해 셀 채색 정리나 픽셀 팔레트화에 활용합니다."
                        },
                    ) {
                        Slider(
                            id: flt_cr,
                            label: tr! { "zh-Hans" => "目标色数", "zh-Hant" => "目標色數", "en" => "Target", "ja" => "目標色数", "ko" => "목표 색상" },
                            current: app.filter_session.color_range_target_colors,
                            continuous: true,
                            min: 1,
                            max: 256,
                            step: 1,
                        ) => app.set_filter_params(0.0, 0.0, 0.0, app.filter_session.color_range_target_colors)
                    }
                }
                FilterKind::BlackWhite => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "黑场阈值",
                            "zh-Hant" => "黑場門檻",
                            "en" => "Black Point",
                            "ja" => "黒レベル",
                            "ko" => "블랙 레벨"
                        },
                        detail: tr! {
                            "zh-Hans" => "设定转为纯黑的暗部起点（0–100），数值越高画面暗部黑影面积越大。",
                            "zh-Hant" => "設定轉為純黑的暗部起點（0–100），數值越高畫面暗部黑影面積越大。",
                            "en" => "Set the shadow cutoff clipped to pure black (0–100); higher values expand deep black areas.",
                            "ja" => "純黒へ落とす暗部のしきい値（0〜100）です。高いほど黒ベタ領域が広がります。",
                            "ko" => "순수 검정으로 클리핑할 암부 기준(0~100)입니다. 값이 높을수록 어두운 검정 영역이 넓어집니다."
                        },
                    ) {
                        Slider(
                            id: flt_bwb,
                            label: tr! { "zh-Hans" => "黑场", "zh-Hant" => "黑場", "en" => "Black", "ja" => "黒レベル", "ko" => "블랙" },
                            current: app.filter_session.bw_black,
                            continuous: true,
                            min: 0,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.bw_black, app.filter_session.bw_white, app.filter_session.bw_midtone, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "白场阈值",
                            "zh-Hant" => "白場門檻",
                            "en" => "White Point",
                            "ja" => "白レベル",
                            "ko" => "화이트 레벨"
                        },
                        detail: tr! {
                            "zh-Hans" => "设定转为纯白的亮部终点（0–100），数值越低高光提纯为纯白的范围越大。",
                            "zh-Hant" => "設定轉為純白的亮部終點（0–100），數值越低高光提純為純白的範圍越大。",
                            "en" => "Set the highlight cutoff clipped to pure white (0–100); lower values brighten more highlights to white.",
                            "ja" => "純白へ飛ばす明部のしきい値（0〜100）です。低いほどハイライトが白く抜けます。",
                            "ko" => "순수 흰색으로 클리핑할 명부 기준(0~100)입니다. 값이 낮을수록 밝은 영역이 흰색으로 넓어집니다."
                        },
                    ) {
                        Slider(
                            id: flt_bww,
                            label: tr! { "zh-Hans" => "白场", "zh-Hant" => "白場", "en" => "White", "ja" => "白レベル", "ko" => "화이트" },
                            current: app.filter_session.bw_white,
                            continuous: true,
                            min: 0,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.bw_black, app.filter_session.bw_white, app.filter_session.bw_midtone, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "黑白中间调",
                            "zh-Hant" => "黑白中間調",
                            "en" => "Midtone Balance",
                            "ja" => "中間調バランス",
                            "ko" => "중간톤 균형"
                        },
                        detail: tr! {
                            "zh-Hans" => "调节灰阶过渡重心（-100 至 100），平衡线稿提取时的灰部明暗分布。",
                            "zh-Hant" => "調節灰階過渡重心（-100 至 100），平衡線稿擷取時的灰部明暗分佈。",
                            "en" => "Shift grayscale midtone gamma (-100 to 100) to balance gray tones when converting to monochrome.",
                            "ja" => "グレースケールの中間階調（-100〜100）を調整し、線画や陰影の濃淡を整えます。",
                            "ko" => "회색조 중간 명암 비중(-100~100)을 조절해 흑백 변환 시 톤 분포를 맞춥니다."
                        },
                    ) {
                        Slider(
                            id: flt_bwm,
                            label: tr! { "zh-Hans" => "中间调", "zh-Hant" => "中間調", "en" => "Midtone", "ja" => "中間調", "ko" => "중간톤" },
                            current: app.filter_session.bw_midtone,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.bw_black, app.filter_session.bw_white, app.filter_session.bw_midtone, 0)
                    }
                }
                FilterKind::Binarize => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "Alpha 二值化阈值",
                            "zh-Hant" => "Alpha 二值化門檻",
                            "en" => "Alpha Binarize Threshold",
                            "ja" => "アルファ二値化閾値",
                            "ko" => "알파 이진화 임계값"
                        },
                        detail: tr! {
                            "zh-Hans" => "按透明度阈值（0–255）硬切半透明像素，消除抗锯齿灰边还原硬朗像素线。",
                            "zh-Hant" => "按透明度門檻（0–255）硬切半透明像素，消除抗鋸齒灰邊還原硬朗像素線。",
                            "en" => "Hard-cut semi-transparent pixels at alpha 0–255 to strip anti-aliased fringes into crisp cel lines.",
                            "ja" => "不透明度の閾値（0〜255）で半透明ピクセルを切り分け、ジャギーの無い硬い二値線へ変換します。",
                            "ko" => "투명도 기준(0~255)으로 반투명 픽셀을 단절해 안티앨리어싱 잔상을 없애고 선명한 선을 만듭니다."
                        },
                    ) {
                        Slider(
                            id: flt_bin,
                            label: tr! { "zh-Hans" => "Alpha 阈值", "zh-Hant" => "Alpha 門檻", "en" => "Alpha Threshold", "ja" => "閾値", "ko" => "임계값" },
                            current: app.filter_session.binarize_threshold,
                            continuous: true,
                            min: 0,
                            max: 255,
                            step: 1,
                        ) => app.set_filter_params(0.0, 0.0, 0.0, app.filter_session.binarize_threshold)
                    }
                }
                FilterKind::ScanPaperDrawing => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "黑场阈值",
                            "zh-Hant" => "黑場門檻",
                            "en" => "Black Point",
                            "ja" => "黒レベル",
                            "ko" => "블랙 레벨"
                        },
                        detail: tr! {
                            "zh-Hans" => "设定转为纯黑的暗部起点（0–100），收紧较浅铅笔灰线。",
                            "zh-Hant" => "設定轉為純黑的暗部起點（0–100），收緊較淺鉛筆灰線。",
                            "en" => "Set the shadow cutoff clipped to opaque line art (0–100).",
                            "ja" => "線画として不透明に固定する暗部レベル（0〜100）を設定します。",
                            "ko" => "선화로 불투명하게 고정할 암부 기준(0~100)을 설정합니다."
                        },
                    ) {
                        Slider(
                            id: flt_scan_bwb,
                            label: tr! { "zh-Hans" => "黑场", "zh-Hant" => "黑場", "en" => "Black", "ja" => "黒レベル", "ko" => "블랙" },
                            current: app.filter_session.bw_black,
                            continuous: true,
                            min: 0,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.bw_black, app.filter_session.bw_white, app.filter_session.bw_midtone, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "白场阈值",
                            "zh-Hant" => "白場門檻",
                            "en" => "White Point",
                            "ja" => "白レベル",
                            "ko" => "화이트 레벨"
                        },
                        detail: tr! {
                            "zh-Hans" => "设定透为全透明白纸的亮部终点（0–100），清除纸张底噪同时保留彩色线稿。",
                            "zh-Hant" => "設定透為全透明白紙的亮部終點（0–100），清除紙張底噪同時保留彩色線稿。",
                            "en" => "Set the paper highlight cutoff keyed to transparent (0–100) while preserving colored ink.",
                            "ja" => "白紙背景として透過させる明部しきい値（0〜100）です。色線画は保持されます。",
                            "ko" => "종이 배경을 투명하게 제거할 명부 기준(0~100)이며 컬러 선화는 유지됩니다."
                        },
                    ) {
                        Slider(
                            id: flt_scan_bww,
                            label: tr! { "zh-Hans" => "白场", "zh-Hant" => "白場", "en" => "White", "ja" => "白レベル", "ko" => "화이트" },
                            current: app.filter_session.bw_white,
                            continuous: true,
                            min: 0,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.bw_black, app.filter_session.bw_white, app.filter_session.bw_midtone, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "中间调",
                            "zh-Hant" => "中間調",
                            "en" => "Midtone",
                            "ja" => "中間調",
                            "ko" => "중간톤"
                        },
                        detail: tr! {
                            "zh-Hans" => "调节灰阶过渡重心（-100 至 100），控制细线抗锯齿浓淡。",
                            "zh-Hant" => "調節灰階過渡重心（-100 至 100），控制細線抗鋸齒濃淡。",
                            "en" => "Shift grayscale midtone gamma (-100 to 100) to tune fine line density.",
                            "ja" => "中間階調（-100〜100）を調整し、細線の濃淡を整えます。",
                            "ko" => "중간 명암 비중(-100~100)을 조절해 가는 선의 농도를 맞춥니다."
                        },
                    ) {
                        Slider(
                            id: flt_scan_bwm,
                            label: tr! { "zh-Hans" => "中间调", "zh-Hant" => "中間調", "en" => "Midtone", "ja" => "中間調", "ko" => "중간톤" },
                            current: app.filter_session.bw_midtone,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.bw_black, app.filter_session.bw_white, app.filter_session.bw_midtone, 0)
                    }
                }
                FilterKind::Invert => {
                    Text(
                        content: tr! {
                            "zh-Hans" => "颜色反相",
                            "zh-Hant" => "顏色反相",
                            "en" => "Invert layer colors",
                            "ja" => "階調を反転",
                            "ko" => "레이어 색상 반전"
                        },
                        style: caption,
                        emphasis: secondary,
                    )
                }
            }
        }
    }
}

/// 11. Fallback Real-time Filter & Color Range Quantization modal (reuses `filter_params_controls`).
#[component]
pub fn filter_modal(app: misarin::Client) -> impl View {
    ui! {
        Modal(width: 440) {
            Stack(variant: modal_surface) {
            Column(gap: 12, padding: 18) {
                Row(gap: 8, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "{kind}",
                            "zh-Hant" => "{kind}",
                            "en" => "{kind}",
                            "ja" => "{kind}",
                            "ko" => "{kind}";
                            kind: app.filter_session.kind
                        },
                        style: headline,
                    )
                    Spacer
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "切换滤镜类型",
                            "zh-Hant" => "切換濾鏡類型",
                            "en" => "Switch Filter",
                            "ja" => "フィルター切替",
                            "ko" => "필터 전환"
                        },
                        detail: tr! {
                            "zh-Hans" => "在 12 种实时图层滤镜与赛璐璐处理算法之间快速切换预览。",
                            "zh-Hant" => "在 12 種即時圖層濾鏡與賽璐璐處理演算法之間快速切換預覽。",
                            "en" => "Quickly switch between all 12 real-time layer filters and cel-shading algorithms.",
                            "ja" => "12 種類のリアルタイムフィルターおよびアニメ塗り処理を素早く切り替えます。",
                            "ko" => "12종의 실시간 레이어 필터와 셀 채색 처리 알고리즘 간에 빠르게 전환합니다."
                        },
                    ) {
                        Picker(
                            id: flt_switch_kind,
                            label: tr! { "zh-Hans" => "切换滤镜", "zh-Hant" => "切換濾鏡", "en" => "Filter", "ja" => "フィルター", "ko" => "필터" },
                            selected: app.filter_session.kind,
                            style: menu,
                            label_hidden: true,
                        ) => app.begin_filter(app.filter_session.kind)
                    }
                }
                Divider
                filter_params_controls(app: app)
                Divider
                Row(gap: 8, align: center) {
                    Spacer
                    Button(id: flt_cancel, label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" }, role: cancel, variant: sharp_btn) => app.cancel_filter()
                    Button(id: flt_apply, label: tr! { "zh-Hans" => "应用", "zh-Hant" => "套用", "en" => "Apply", "ja" => "適用", "ko" => "적용" }, prominence: prominent, variant: sharp_primary) => app.commit_filter()
                }
            }
            }
        } => app.cancel_filter()
    }
}
