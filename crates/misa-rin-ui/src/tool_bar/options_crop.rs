//! Crop controls shared by the horizontal toolbar and docked workspaces.
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CropRatio};

#[component]
pub fn crop_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 8, align: center) {
            crop_ratio(app: app)
            if app.crop.ratio == CropRatio::Custom {
                crop_custom_ratio(app: app)
                Divider
            }
            crop_width(app: app)
            crop_swap(app: app)
            crop_height(app: app)
            Divider
            crop_straighten(app: app)
            crop_guide(app: app)
            crop_delete(app: app)
            crop_reset(app: app)
        }
    }
}

#[component]
pub fn crop_options_docked(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 8) {
            Text(content: app.crop.size_label, style: caption, lines: 1)
            Row(gap: 6, align: center) {
                crop_ratio(app: app)
                crop_swap(app: app)
            }
            if app.crop.ratio == CropRatio::Custom {
                crop_custom_ratio(app: app)
            }
            crop_width(app: app)
            crop_height(app: app)
            crop_guide(app: app)
            crop_straighten(app: app)
            crop_delete(app: app)
            crop_reset(app: app)
            crop_actions(app: app)
        }
    }
}

#[component]
fn crop_ratio(app: misarin::Client) -> impl View {
    ui! {
        Picker(
            id: crop_ratio,
            label: tr! { "zh-Hans" => "比例", "zh-Hant" => "比例", "en" => "Ratio", "ja" => "縦横比", "ko" => "비율" },
            selected: app.crop.ratio, style: menu, label_hidden: true,
        ) => app.set_crop_ratio(app.crop.ratio)
    }
}

#[component]
fn crop_custom_ratio(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 4, align: center) {
            NumberInput(id: crop_rw, label: tr! { "zh-Hans" => "比例宽", "zh-Hant" => "比例寬", "en" => "Ratio width", "ja" => "比率の幅", "ko" => "비율 너비" },
                label_hidden: true, current: app.crop.ratio_width, min: 1, max: 16000, step: 1, precision: 0,
            ) => app.set_custom_crop_ratio(app.crop.ratio_width, app.crop.ratio_height)
            Text(content: tr! { "zh-Hans" => "∶", "zh-Hant" => "∶", "en" => "∶", "ja" => "∶", "ko" => "∶" }, bold: true)
            NumberInput(id: crop_rh, label: tr! { "zh-Hans" => "比例高", "zh-Hant" => "比例高", "en" => "Ratio height", "ja" => "比率の高さ", "ko" => "비율 높이" },
                label_hidden: true, current: app.crop.ratio_height, min: 1, max: 16000, step: 1, precision: 0,
            ) => app.set_custom_crop_ratio(app.crop.ratio_width, app.crop.ratio_height)
        }
    }
}

#[component]
fn crop_width(app: misarin::Client) -> impl View {
    ui! {
        NumberInput(
            id: crop_width,
            label: tr! { "zh-Hans" => "宽 (px)", "zh-Hant" => "寬 (px)", "en" => "W (px)", "ja" => "幅 (px)", "ko" => "너비 (px)" },
            current: app.crop.width, min: 1, max: 16000, step: 1, precision: 0,
        ) => app.set_crop_width(app.crop.width)
    }
}

#[component]
fn crop_height(app: misarin::Client) -> impl View {
    ui! {
        NumberInput(
            id: crop_height,
            label: tr! { "zh-Hans" => "高 (px)", "zh-Hant" => "高 (px)", "en" => "H (px)", "ja" => "高さ (px)", "ko" => "높이 (px)" },
            current: app.crop.height, min: 1, max: 16000, step: 1, precision: 0,
        ) => app.set_crop_height(app.crop.height)
    }
}

#[component]
fn crop_swap(app: misarin::Client) -> impl View {
    ui! {
        IconButton(id: crop_swap, icon: "assets/icons/swap.svg", font_size: 16, height: 26, variant: sharp_tool,
            label: tr! { "zh-Hans" => "交换宽高", "zh-Hant" => "交換寬高", "en" => "Swap Dimensions", "ja" => "縦横を入れ替え", "ko" => "너비와 높이 바꾸기" },
        ) => app.swap_crop_dimensions()
    }
}

#[component]
fn crop_straighten(app: misarin::Client) -> impl View {
    ui! {
        Tooltip(
            content: tr! { "zh-Hans" => "拉直", "zh-Hant" => "拉直", "en" => "Straighten", "ja" => "角度補正", "ko" => "똑바르게 하기" },
            detail: tr! { "zh-Hans" => "沿画面中应当水平或垂直的边缘拖出一条线。", "zh-Hant" => "沿著應為水平或垂直的邊緣拖曳一條線。", "en" => "Drag along an edge that should be horizontal or vertical.", "ja" => "水平または垂直にしたい辺に沿ってドラッグします。", "ko" => "수평 또는 수직이 되어야 할 가장자리를 따라 드래그하세요." },
        ) {
            Switch(id: crop_straighten, label: tr! { "zh-Hans" => "拉直", "zh-Hant" => "拉直", "en" => "Straighten", "ja" => "角度補正", "ko" => "똑바르게 하기" },
                checked: app.crop.straighten, style: checkbox,
            ) => app.set_crop_straighten(app.crop.straighten)
        }
    }
}

#[component]
fn crop_guide(app: misarin::Client) -> impl View {
    ui! {
        Picker(id: crop_guide, label: tr! { "zh-Hans" => "辅助线", "zh-Hant" => "輔助線", "en" => "Overlay", "ja" => "ガイド", "ko" => "안내선" },
            selected: app.crop.guide, style: menu, label_hidden: true,
        ) => app.set_crop_guide(app.crop.guide)
    }
}

#[component]
fn crop_delete(app: misarin::Client) -> impl View {
    ui! {
        Switch(id: crop_delete,
            label: tr! { "zh-Hans" => "删除裁剪的像素", "zh-Hant" => "刪除裁切的像素", "en" => "Delete Cropped Pixels", "ja" => "切り抜いたピクセルを削除", "ko" => "잘린 픽셀 삭제" },
            checked: app.crop.delete_pixels, style: checkbox,
        ) => app.set_crop_delete_pixels(app.crop.delete_pixels)
    }
}

#[component]
fn crop_reset(app: misarin::Client) -> impl View {
    ui! {
        Button(id: crop_reset, label: tr! { "zh-Hans" => "重置", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" }, height: 26, variant: sharp_btn) => app.reset_crop()
    }
}

#[component]
pub fn crop_actions(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            Button(id: crop_cancel, label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" }, height: 26, variant: sharp_btn) => app.cancel_crop()
            Button(id: crop_apply, label: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "Apply", "ja" => "確定", "ko" => "적용" }, height: 26, prominence: prominent, variant: sharp_primary) => app.apply_crop()
        }
    }
}
