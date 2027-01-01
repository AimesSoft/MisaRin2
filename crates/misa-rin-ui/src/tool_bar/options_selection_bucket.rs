//! Inline tool options and popovers for Wand, Selection, Lasso, SelectionPen, VectorPen, and Bucket tools.

use super::{
    brush_size_background, brush_size_background_props, brush_size_readout,
    brush_size_readout_props, bucket_plaid_angle_control, bucket_plaid_angle_control_props,
    bucket_plaid_mode_controls, bucket_plaid_mode_controls_props, bucket_plaid_preset_control,
    bucket_plaid_preset_control_props, bucket_plaid_tile_size_control,
    bucket_plaid_tile_size_control_props, lasso_mask_switch, lasso_mask_switch_props,
    scrub_tick_track, scrub_tick_track_props, selection_pen_pressure_switch,
    selection_pen_pressure_switch_props,
};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, BucketTexture, CanvasTool};

/// Magic Wand inline precision scale track (Tolerance 0..255).
#[component]
pub fn wand_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_wand_tol_active {
                Watch(value: app.tools.wand_tolerance_pos) => draft.scrub_wand_tol.set(app.tools.wand_tolerance_pos)
            }

            Row(gap: 8, align: center) {
                Stack(width: 106, height: 28) {
                    if draft.scrub_wand_tol_active {
                        Stack(variant: scrub_box_active, width: 106, height: 28) {}
                    } else {
                        Stack(variant: scrub_box, width: 106, height: 28) {}
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "魔棒容差",
                            "zh-Hant" => "魔棒容差",
                            "en" => "Magic Wand Tolerance",
                            "ja" => "自動選択の許容値",
                            "ko" => "자동 선택 허용치",
                        },
                        detail: tr! {
                            "zh-Hans" => "控制魔棒判定颜色相似的阈值（0–255），左右拖拽刻度条精细调节。",
                            "zh-Hant" => "控制魔棒判定顏色相似的閾值（0–255），左右拖曳刻度條精細調節。",
                            "en" => "Set the color-similarity threshold (0–255) for selection. Drag horizontally to adjust.",
                            "ja" => "近似色の判定範囲（0–255）を設定します。左右ドラッグで調整できます。",
                            "ko" => "유사 색상 판별 임계값(0–255)을 설정합니다. 좌우 드래그로 조절하세요.",
                        },
                    ) {
                        Swipe(
                            id: scrub_wand_t,
                            label: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" },
                            value: draft.scrub_wand_tol,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_wand_tol_active,
                        ) {
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(content: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.tools.magic_wand_tolerance }, style: code, lines: 1)
                                }
                                scrub_tick_track(pos: draft.scrub_wand_tol)
                            }
                        } => app.set_wand_tolerance_pos(draft.scrub_wand_tol)
                    }
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选取同色（含毛边）",
                        "zh-Hant" => "選取同色（含毛邊）",
                        "en" => "Select Same Color (with Fringe)",
                        "ja" => "同色を一括選択（フリンジ含む）",
                        "ko" => "같은 색상 모두 선택(가장자리 포함)",
                    },
                    detail: tr! {
                        "zh-Hans" => "选中画布中所有与当前选区相同的颜色区域，并自动包含抗锯齿毛边。",
                        "zh-Hant" => "選中畫布中所有與目前選區相同的顏色區域，並自動包含抗鋸齒毛邊。",
                        "en" => "Select all canvas areas matching the current selection's color and automatically include anti-aliased fringes.",
                        "ja" => "現在の選択範囲と同じ色をキャンバス全体から選択し、アンチエイリアスのフリンジも自動で含めます。",
                        "ko" => "현재 선택 영역과 같은 색상을 캔버스 전체에서 선택하고 안티앨리어싱 가장자리를 자동으로 포함합니다.",
                    },
                ) {
                    Button(
                        id: wand_select_same_color,
                        label: tr! {
                            "zh-Hans" => "选取同色",
                            "zh-Hant" => "選取同色",
                            "en" => "Same Color",
                            "ja" => "同色選択",
                            "ko" => "동일 색상",
                        },
                        height: 26,
                        variant: sharp_btn,
                        enabled: app.selection.has_selection,
                    ) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "选取同色",
                                "zh-Hant" => "選取同色",
                                "en" => "Same Color",
                                "ja" => "同色選択",
                                "ko" => "동일 색상",
                            },
                            icon: "assets/icons/sparkles.svg",
                            font_size: 12,
                        )
                    } => app.select_similar_color_with_fringe()
                }
            }
        }
    }
}

/// Selection inline controls.
#[component]
pub fn selection_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Stack {
            Row(gap: 8, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选区形状",
                        "zh-Hant" => "選區形狀",
                        "en" => "Selection Shape",
                        "ja" => "選択範囲の形状",
                        "ko" => "선택 영역 모양",
                    },
                    detail: tr! {
                        "zh-Hans" => "切换矩形、椭圆或多边形套索选区，快速框选规则或复杂区域。",
                        "zh-Hant" => "切換矩形、橢圓或多邊形套索選區，快速框選規則或複雜區域。",
                        "en" => "Switch between rectangle, ellipse, and polygon lasso selection modes.",
                        "ja" => "矩形・楕円・多角形投げ縄の選択モードを切り替えます。",
                        "ko" => "사각형, 타원, 다각형 올가미 선택 모드를 전환합니다.",
                    },
                ) {
                    Picker(
                        id: sel_shape,
                        label: tr! { "zh-Hans" => "选区形状", "zh-Hant" => "選區形狀", "en" => "Selection Shape", "ja" => "選択形状", "ko" => "선택 모양" },
                        selected: app.brush_options.selection_shape,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_selection_params(app.brush_options.selection_shape, app.brush_options.selection_additive, app.tools.selection_pen_size)
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "叠加选区",
                        "zh-Hant" => "疊加選區",
                        "en" => "Additive Selection",
                        "ja" => "選択範囲を追加",
                        "ko" => "선택 영역 추가",
                    },
                    detail: tr! {
                        "zh-Hans" => "开启后无需按住 Shift 也可多次框选，并自动合并到现有选区。",
                        "zh-Hant" => "開啟後無需按住 Shift 也可多次框選，並自動合併到現有選區。",
                        "en" => "Add new selections to the existing selection automatically without holding Shift.",
                        "ja" => "Shift キーを押さずに複数回の選択を既存範囲へ追加・結合します。",
                        "ko" => "Shift 키를 누르지 않고도 새 선택 영역을 기존 선택에 계속 합칩니다.",
                    },
                ) {
                    Switch(
                        id: sel_add,
                        label: tr! { "zh-Hans" => "叠加", "zh-Hant" => "疊加", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                        checked: app.brush_options.selection_additive,
                        style: checkbox,
                    ) => app.set_selection_params(app.brush_options.selection_shape, app.brush_options.selection_additive, app.tools.selection_pen_size)
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "取消选区",
                        "zh-Hant" => "取消選區",
                        "en" => "Deselect",
                        "ja" => "選択を解除",
                        "ko" => "선택 해제",
                    },
                    keys: app.keymap.mb_desel,
                    detail: tr! {
                        "zh-Hans" => "清除当前画布上的全部选区范围，恢复全图自由编辑。",
                        "zh-Hant" => "清除目前畫布上的全部選區範圍，恢復全圖自由編輯。",
                        "en" => "Clear the active selection on the canvas to resume editing the full layer.",
                        "ja" => "現在の選択範囲をすべて解除し、キャンバス全体を描画可能に戻します。",
                        "ko" => "현재 캔버스의 선택 영역을 모두 해제하고 전체 편집 상태로 돌아갑니다.",
                    },
                ) {
                    Button(
                        id: sel_desel_btn,
                        label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                        height: 26,
                        enabled: app.selection.has_selection && !app.free_transform.active,
                        variant: sharp_btn,
                    ) => app.deselect()
                }
            }
        }
    }
}

/// Freehand Lasso inline controls (Mask toggle + Additive toggle + Deselect).
#[component]
pub fn lasso_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Stack {
            Row(gap: 8, align: center) {
                lasso_mask_switch(app: app)

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "叠加选区",
                        "zh-Hant" => "疊加選區",
                        "en" => "Additive Selection",
                        "ja" => "選択範囲を追加",
                        "ko" => "선택 영역 추가",
                    },
                    detail: tr! {
                        "zh-Hans" => "无需按住加选快捷键，自动把新圈选的范围合并到现有选区。",
                        "zh-Hant" => "無需按住加選快速鍵，自動把新圈選的範圍合併到現有選區。",
                        "en" => "Add new freehand selections without holding the add modifier.",
                        "ja" => "修飾キーを押さずに投げ縄選択を既存範囲へ追加します。",
                        "ko" => "보조 키를 누르지 않고 기존 선택에 새 영역을 추가합니다.",
                    },
                ) {
                    Switch(
                        id: lasso_add,
                        label: tr! { "zh-Hans" => "叠加", "zh-Hant" => "疊加", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                        checked: app.brush_options.selection_additive,
                        style: checkbox,
                    ) => app.set_selection_params(app.brush_options.selection_shape, app.brush_options.selection_additive, app.tools.selection_pen_size)
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "取消选区",
                        "zh-Hant" => "取消選區",
                        "en" => "Deselect",
                        "ja" => "選択を解除",
                        "ko" => "선택 해제",
                    },
                    keys: app.keymap.mb_desel,
                    detail: tr! {
                        "zh-Hans" => "清除当前画布上的全部选区范围，恢复全图自由编辑。",
                        "zh-Hant" => "清除目前畫布上的全部選區範圍，恢復全圖自由編輯。",
                        "en" => "Clear the active selection on the canvas to resume editing the full layer.",
                        "ja" => "現在の選択範囲をすべて解除し、キャンバス全体を描画可能に戻します。",
                        "ko" => "현재 캔버스의 선택 영역을 모두 해제하고 전체 편집 상태로 돌아갑니다.",
                    },
                ) {
                    Button(
                        id: lasso_desel_btn,
                        label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                        height: 26,
                        enabled: app.selection.has_selection && !app.free_transform.active,
                        variant: sharp_btn,
                    ) => app.deselect()
                }
                lasso_shortcut_button(app: app)
            }
        }
    }
}

#[component]
pub fn lasso_shortcut_button(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: lasso_shortcuts,
            label: tr! { "zh-Hans" => "套索快捷键", "zh-Hant" => "套索快速鍵", "en" => "Lasso Shortcuts", "ja" => "投げ縄ショートカット", "ko" => "올가미 단축키" },
            height: 26,
            variant: sharp_btn,
        ) => app.reveal_preference_item("shortcut:tool_lasso")
    }
}

/// SelectionPen dedicated inline controls (Add/Erase mode, scrubbable size track, Deselect).
#[component]
pub fn selection_pen_options_inline(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack {
            Row(gap: 8, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选区笔模式",
                        "zh-Hant" => "選區筆模式",
                        "en" => "Selection Pen Mode",
                        "ja" => "選択ペンモード",
                        "ko" => "선택 펜 모드",
                    },
                    detail: tr! {
                        "zh-Hans" => "切换涂抹增加选区或擦除选区；绘制时按住 Alt/Option 可临时反切增加/擦除。",
                        "zh-Hant" => "切換塗抹增加選區或擦除選區；繪製時按住 Alt/Option 可臨時反切增加/擦除。",
                        "en" => "Switch between painting to add or erasing from the selection; hold Alt/Option while painting to temporarily toggle.",
                        "ja" => "選択範囲の追加と消去を切り替えます。描画中に Alt/Option キーを押すと一時的に反転します。",
                        "ko" => "선택 영역 추가와 지우기를 전환합니다. 그리는 중 Alt/Option 키를 누르면 임시로 반전됩니다.",
                    },
                ) {
                    Picker(
                        id: sel_pen_mode,
                        label: tr! { "zh-Hans" => "选区笔模式", "zh-Hant" => "選區筆模式", "en" => "Selection Pen Mode", "ja" => "選択ペンモード", "ko" => "선택 펜 모드" },
                        selected: app.brush_options.selection_pen_mode,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_selection_pen_mode(app.brush_options.selection_pen_mode)
                }

                Stack(width: 106, height: 28) {
                    brush_size_background(app: app, tool: CanvasTool::SelectionPen)
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "选区笔尺寸",
                            "zh-Hant" => "選區筆尺寸",
                            "en" => "Selection Pen Size",
                            "ja" => "選択ペンサイズ",
                            "ko" => "선택 펜 크기",
                        },
                        detail: tr! {
                            "zh-Hans" => "设置涂抹增加或擦除选区的笔刷像素直径，左右拖拽刻度条精细调节。",
                            "zh-Hant" => "設定塗抹增加或擦除選區的筆刷像素直徑，左右拖曳刻度條精細調節。",
                            "en" => "Set the brush diameter for painting or erasing selections. Drag horizontally to adjust.",
                            "ja" => "選択範囲の追加・消去に使うペンのピクセル径を左右ドラッグで調整します。",
                            "ko" => "선택 영역을 칠하거나 지우는 펜의 픽셀 지름을 좌우 드래그로 조절합니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_sel_sz,
                            label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                            value: draft.scrub_sel_pen_size,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_sel_pen_size_active,
                        ) {
                            OnCommit => app.set_selection_pen_size_pos(draft.scrub_sel_pen_size)
                            brush_size_readout(app: app)
                        } => app.preview_brush_size_pos(CanvasTool::SelectionPen, draft.scrub_sel_pen_size)
                    }
                }

                selection_pen_pressure_switch(app: app)

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "取消选区",
                        "zh-Hant" => "取消選區",
                        "en" => "Deselect",
                        "ja" => "選択を解除",
                        "ko" => "선택 해제",
                    },
                    keys: app.keymap.mb_desel,
                    detail: tr! {
                        "zh-Hans" => "清除当前画布上的全部选区范围，恢复全图自由编辑。",
                        "zh-Hant" => "清除目前畫布上的全部選區範圍，恢復全圖自由編輯。",
                        "en" => "Clear the active selection on the canvas to resume editing the full layer.",
                        "ja" => "現在の選択範囲をすべて解除し、キャンバス全体を描画可能に戻します。",
                        "ko" => "현재 캔버스의 선택 영역을 모두 해제하고 전체 편집 상태로 돌아갑니다.",
                    },
                ) {
                    Button(
                        id: sel_pen_desel_btn,
                        label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                        height: 26,
                        enabled: app.selection.has_selection && !app.free_transform.active,
                        variant: sharp_btn,
                    ) => app.deselect()
                }
            }
        }
    }
}

/// Photoshop-style Bézier VectorPen inline controls.
#[component]
pub fn vector_pen_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Stack {
            Row(gap: 8, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "钢笔模式",
                        "zh-Hant" => "鋼筆模式",
                        "en" => "Pen Mode",
                        "ja" => "ペンモード",
                        "ko" => "펜 모드",
                    },
                    detail: tr! {
                        "zh-Hans" => "切换「路径」（辅助编辑，可转选区/描边/填充）或「形状」（按 Enter 或闭合后直接栅格化填充）。",
                        "zh-Hant" => "切換「路徑」（輔助編輯，可轉選區/描邊/填滿）或「形狀」（按 Enter 或閉合後直接點陣化填滿）。",
                        "en" => "Switch between Path (editable guide for selection, stroke, or fill) and Shape (direct rasterized fill on close or Enter).",
                        "ja" => "「パス」（選択範囲化・境界線・塗りつぶし用）と「シェイプ」（閉じた時や Enter で直接塗りつぶし）を切り替えます。",
                        "ko" => "「패스」(선택 영역·획·채우기용 편집 경로)와 「모양」(닫거나 Enter 시 바로 채우기)을 전환합니다.",
                    },
                ) {
                    Picker(
                        id: vpen_mode,
                        label: tr! { "zh-Hans" => "钢笔模式", "zh-Hant" => "鋼筆模式", "en" => "Pen Mode", "ja" => "ペンモード", "ko" => "펜 모드" },
                        selected: app.brush_options.vector_pen_mode,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_vector_pen_params(
                        app.brush_options.vector_pen_mode,
                        app.brush_options.vector_pen_rubber_band,
                        app.brush_options.vector_pen_auto_add_delete,
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "橡皮筋预览",
                        "zh-Hant" => "橡皮筋預覽",
                        "en" => "Rubber Band Preview",
                        "ja" => "ラバーバンド表示",
                        "ko" => "고무 밴드 미리보기",
                    },
                    detail: tr! {
                        "zh-Hans" => "移动光标时实时预览从最后一个锚点延伸至鼠标位置的贝塞尔曲线段。",
                        "zh-Hant" => "移動游標時即時預覽從最後一個錨點延伸至滑鼠位置的貝茲曲線段。",
                        "en" => "Preview the next Bézier curve segment live from the last anchor to the cursor.",
                        "ja" => "最後のアンカーからカーソル位置までのベジェ曲線セグメントをリアルタイム表示します。",
                        "ko" => "마지막 앵커에서 커서 위치까지의 베지어 곡선 구간을 실시간으로 미리 봅니다.",
                    },
                ) {
                    Switch(
                        id: vpen_rubber,
                        label: tr! { "zh-Hans" => "橡皮筋", "zh-Hant" => "橡皮筋", "en" => "Rubber Band", "ja" => "ラバーバンド", "ko" => "고무 밴드" },
                        checked: app.brush_options.vector_pen_rubber_band,
                        style: checkbox,
                    ) => app.set_vector_pen_params(
                        app.brush_options.vector_pen_mode,
                        app.brush_options.vector_pen_rubber_band,
                        app.brush_options.vector_pen_auto_add_delete,
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "自动添加/删除锚点",
                        "zh-Hant" => "自動新增/刪除錨點",
                        "en" => "Auto Add/Delete",
                        "ja" => "自動的に追加・削除",
                        "ko" => "자동 추가/삭제",
                    },
                    detail: tr! {
                        "zh-Hans" => "点击已有路径线段自动插入锚点，点击已有锚点自动删除锚点。",
                        "zh-Hant" => "點擊已有路徑線段自動插入錨點，點擊已有錨點自動刪除錨點。",
                        "en" => "Click on an existing path segment to insert an anchor, or click an existing anchor to delete it.",
                        "ja" => "既存パス上をクリックしてアンカーを追加し、既存アンカーをクリックして削除します。",
                        "ko" => "기존 패스 선분을 클릭해 앵커를 추가하고, 기존 앵커를 클릭해 삭제합니다.",
                    },
                ) {
                    Switch(
                        id: vpen_auto_ad,
                        label: tr! { "zh-Hans" => "自动增删", "zh-Hant" => "自動增刪", "en" => "Auto Add/Delete", "ja" => "自動追加/削除", "ko" => "자동 추가/삭제" },
                        checked: app.brush_options.vector_pen_auto_add_delete,
                        style: checkbox,
                    ) => app.set_vector_pen_params(
                        app.brush_options.vector_pen_mode,
                        app.brush_options.vector_pen_rubber_band,
                        app.brush_options.vector_pen_auto_add_delete,
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "建立选区",
                        "zh-Hant" => "建立選區",
                        "en" => "Make Selection",
                        "ja" => "選択範囲を作成",
                        "ko" => "선택 영역 만들기",
                    },
                    keys: "cmd+return",
                    detail: tr! {
                        "zh-Hans" => "将当前钢笔路径转换为画布选区（Cmd/Ctrl + Enter；按住 Shift 可叠加到现有选区）。",
                        "zh-Hant" => "將目前鋼筆路徑轉換為畫布選區（Cmd/Ctrl + Enter；按住 Shift 可疊加到現有選區）。",
                        "en" => "Convert the active pen path into a canvas selection (Cmd/Ctrl + Enter; hold Shift to add to the current selection).",
                        "ja" => "現在のペンパスを選択範囲に変換します（Cmd/Ctrl + Enter、Shift 併用で既存選択に追加）。",
                        "ko" => "현재 펜 패스를 캔버스 선택 영역으로 변환합니다(Cmd/Ctrl + Enter, Shift 함께 누르면 기존 선택에 추가).",
                    },
                ) {
                    Button(
                        id: vpen_sel_btn,
                        label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" },
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 3,
                        variant: sharp_btn,
                    ) => app.vector_pen_make_selection(false)
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "描边路径",
                        "zh-Hant" => "描邊路徑",
                        "en" => "Stroke Path",
                        "ja" => "パスの境界線を描く",
                        "ko" => "패스 획",
                    },
                    detail: tr! {
                        "zh-Hans" => "使用当前画笔预设与前景色沿钢笔路径进行描边。",
                        "zh-Hant" => "使用目前畫筆預設與前景色沿鋼筆路徑進行描邊。",
                        "en" => "Stroke along the pen path using the active brush preset and foreground color.",
                        "ja" => "現在のブラシプリセットと描画色を使ってペンパスに境界線を描画します。",
                        "ko" => "현재 브러시 프리셋과 전경색으로 펜 패스를 따라 획을 그립니다.",
                    },
                ) {
                    Button(
                        id: vpen_stroke_btn,
                        label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "描線", "ko" => "획" },
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 2,
                        variant: sharp_btn,
                    ) => app.vector_pen_stroke_path()
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "填充路径",
                        "zh-Hant" => "填滿路徑",
                        "en" => "Fill Path",
                        "ja" => "パスを塗りつぶす",
                        "ko" => "패스 채우기",
                    },
                    detail: tr! {
                        "zh-Hans" => "使用当前前景色实心填充当前钢笔路径围成的区域。",
                        "zh-Hant" => "使用目前前景色實心填滿目前鋼筆路徑圍成的區域。",
                        "en" => "Fill the interior of the active pen path with the foreground color.",
                        "ja" => "現在のペンパスで囲まれた領域を描画色で塗りつぶします。",
                        "ko" => "현재 펜 패스로 둘러싸인 영역을 전경색으로 채웁니다.",
                    },
                ) {
                    Button(
                        id: vpen_fill_btn,
                        label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Fill", "ja" => "塗り", "ko" => "채우기" },
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 3,
                        variant: sharp_btn,
                    ) => app.vector_pen_fill_path()
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "清除路径",
                        "zh-Hant" => "清除路徑",
                        "en" => "Clear Path",
                        "ja" => "パスをクリア",
                        "ko" => "패스 지우기",
                    },
                    keys: "escape",
                    detail: tr! {
                        "zh-Hans" => "放弃并清除当前未落笔的钢笔路径与全部锚点（也可按 Esc）。",
                        "zh-Hant" => "放棄並清除目前未落筆的鋼筆路徑與全部錨點（也可按 Esc）。",
                        "en" => "Discard the active pen path and clear all anchor points (or press Esc).",
                        "ja" => "現在のペンパスとすべてのアンカーを破棄してクリアします（Esc でも可）。",
                        "ko" => "현재 펜 패스와 모든 앵커를 취소하고 지웁니다(Esc로도 가능).",
                    },
                ) {
                    Button(
                        id: vpen_clear_btn,
                        label: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "クリア", "ko" => "지우기" },
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count > 0,
                        variant: sharp_btn,
                    ) => app.vector_pen_clear()
                }
            }
        }
    }
}

/// Bucket texture dropdown trigger matching the brush preset dropdown in the top bar & docked panels.
#[component]
pub fn bucket_texture_picker_trigger(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Tooltip(
            content: tr! {
                "zh-Hans" => "填充纹理",
                "zh-Hant" => "填充紋理",
                "en" => "Fill Texture",
                "ja" => "塗りつぶしテクスチャ",
                "ko" => "채우기 텍스처",
            },
            detail: tr! {
                "zh-Hans" => "切换油漆桶纹理：纯色、网点纸或漫画网格。",
                "zh-Hant" => "切換油漆桶紋理：純色、網點紙或漫畫網格。",
                "en" => "Switch bucket fill texture between Solid, Screentone, and Manga Grid.",
                "ja" => "塗りつぶしのテクスチャを単色・スクリーントーン・漫画グリッドから切り替えます。",
                "ko" => "채우기 텍스처를 단색, 스크린톤, 만화 그리드 중에서 전환합니다.",
            },
        ) {
            Stack(variant: topbar_ctrl_box, height: 28) {
                Row(gap: 0, padding_x: 2, padding_y: 0, height: 26, align: center) {
                    Button(
                        id: top_bucket_tex_preview_btn,
                        label: tr! {
                            "zh-Hans" => "{t}",
                            "zh-Hant" => "{t}",
                            "en" => "{t}",
                            "ja" => "{t}",
                            "ko" => "{t}";
                            t: app.tools.bucket_texture
                        },
                        height: 24,
                        variant: swatch_btn,
                    ) {
                        Row(gap: 0, padding_x: 4, padding_y: 0, height: 24, align: center) {
                            if app.tools.bucket_texture == BucketTexture::Plaid
                                && app.tools.bucket_plaid_available
                            {
                                Image(
                                    source: app.tools.bucket_plaid_preview,
                                    width: 68,
                                    height: 18,
                                    fit: cover,
                                    label: tr! {
                                        "zh-Hans" => "{t}",
                                        "zh-Hant" => "{t}",
                                        "en" => "{t}",
                                        "ja" => "{t}",
                                        "ko" => "{t}";
                                        t: app.tools.bucket_texture
                                    },
                                )
                            } else {
                                Image(
                                    source: app.tools.bucket_texture_preview_url,
                                    width: 68,
                                    height: 18,
                                    fit: contain,
                                    rendering: template,
                                    label: tr! {
                                        "zh-Hans" => "{t}",
                                        "zh-Hant" => "{t}",
                                        "en" => "{t}",
                                        "ja" => "{t}",
                                        "ko" => "{t}";
                                        t: app.tools.bucket_texture
                                    },
                                )
                            }
                        }
                    } => draft.bucket_texture_pop_open.toggle()
                    PopoverButton(
                        id: top_bucket_tex_picker,
                        label: tr! {
                            "zh-Hans" => "{t}",
                            "zh-Hant" => "{t}",
                            "en" => "{t}",
                            "ja" => "{t}",
                            "ko" => "{t}";
                            t: app.tools.bucket_texture
                        },
                        height: 26,
                        prominence: plain,
                        placement: below,
                        presented: draft.bucket_texture_pop_open,
                    ) {
                        bucket_texture_popover(app: app)
                    }
                }
            }
        }
    }
}

/// Bucket texture selector popover modeled after `brush_quick_panel` rows (accent bar + template preview).
#[component]
pub fn bucket_texture_popover(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 2, padding: 6, width: 224) {
            // 1. Solid
            if app.tools.bucket_texture == BucketTexture::Solid {
                Stack(variant: layer_row_active, height: 36) {
                    Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                        Stack(variant: active_accent_line, width: 2, height: 32) {}
                        Button(
                            id: bkt_tex_solid_on,
                            label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                            width: fill,
                            height: 34,
                            variant: layer_name_active,
                        ) {
                            Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                Text(content: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" }, style: caption, bold: true, lines: 1)
                                Spacer
                                Image(
                                    source: app.tools.bucket_solid_preview_url,
                                    width: 80,
                                    height: 22,
                                    fit: contain,
                                    rendering: template,
                                    label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                                )
                            }
                        } => app.set_bucket_texture(BucketTexture::Solid)
                    }
                }
            } else {
                Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                    Button(
                        id: bkt_tex_solid_off,
                        label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                        width: fill,
                        height: 34,
                        variant: layer_name_idle,
                    ) {
                        Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                            Text(content: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Image(
                                source: app.tools.bucket_solid_preview_url,
                                width: 80,
                                height: 22,
                                fit: contain,
                                rendering: template,
                                label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                            )
                        }
                    } => app.set_bucket_texture(BucketTexture::Solid)
                }
            }

            // 2. Screentone
            if app.tools.bucket_texture == BucketTexture::Screentone {
                Stack(variant: layer_row_active, height: 36) {
                    Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                        Stack(variant: active_accent_line, width: 2, height: 32) {}
                        Button(
                            id: bkt_tex_tone_on,
                            label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                            width: fill,
                            height: 34,
                            variant: layer_name_active,
                        ) {
                            Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                Text(content: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" }, style: caption, bold: true, lines: 1)
                                Spacer
                                Image(
                                    source: app.tools.bucket_screentone_preview_url,
                                    width: 80,
                                    height: 22,
                                    fit: contain,
                                    rendering: template,
                                    label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                                )
                            }
                        } => app.set_bucket_texture(BucketTexture::Screentone)
                    }
                }
            } else {
                Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                    Button(
                        id: bkt_tex_tone_off,
                        label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                        width: fill,
                        height: 34,
                        variant: layer_name_idle,
                    ) {
                        Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                            Text(content: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Image(
                                source: app.tools.bucket_screentone_preview_url,
                                width: 80,
                                height: 22,
                                fit: contain,
                                rendering: template,
                                label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                            )
                        }
                    } => app.set_bucket_texture(BucketTexture::Screentone)
                }
            }

            // 3. Manga Grid
            if app.tools.bucket_texture == BucketTexture::MangaGrid {
                Stack(variant: layer_row_active, height: 36) {
                    Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                        Stack(variant: active_accent_line, width: 2, height: 32) {}
                        Button(
                            id: bkt_tex_grid_on,
                            label: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" },
                            width: fill,
                            height: 34,
                            variant: layer_name_active,
                        ) {
                            Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                Text(content: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" }, style: caption, bold: true, lines: 1)
                                Spacer
                                Image(
                                    source: app.tools.bucket_manga_grid_preview_url,
                                    width: 80,
                                    height: 22,
                                    fit: contain,
                                    rendering: template,
                                    label: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" },
                                )
                            }
                        } => app.set_bucket_texture(BucketTexture::MangaGrid)
                    }
                }
            } else {
                Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                    Button(
                        id: bkt_tex_grid_off,
                        label: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" },
                        width: fill,
                        height: 34,
                        variant: layer_name_idle,
                    ) {
                        Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                            Text(content: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Image(
                                source: app.tools.bucket_manga_grid_preview_url,
                                width: 80,
                                height: 22,
                                fit: contain,
                                rendering: template,
                                label: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" },
                            )
                        }
                    } => app.set_bucket_texture(BucketTexture::MangaGrid)
                }
            }

            // 4. Plaid (only visible when a bucket plaid texture plugin is enabled)
            if app.tools.bucket_plaid_available {
                if app.tools.bucket_texture == BucketTexture::Plaid {
                    Stack(variant: layer_row_active, height: 36) {
                        Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                            Stack(variant: active_accent_line, width: 2, height: 32) {}
                            Button(
                                id: bkt_tex_plaid_on,
                                label: tr! { "zh-Hans" => "格子裙格纹", "zh-Hant" => "格子裙格紋", "en" => "Plaid", "ja" => "チェック柄", "ko" => "체크 무늬" },
                                width: fill,
                                height: 34,
                                variant: layer_name_active,
                            ) {
                                Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                    Text(content: tr! { "zh-Hans" => "格子裙格纹", "zh-Hant" => "格子裙格紋", "en" => "Plaid", "ja" => "チェック柄", "ko" => "체크 무늬" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Image(
                                        source: app.tools.bucket_plaid_preview,
                                        width: 80,
                                        height: 22,
                                        fit: cover,
                                        label: tr! { "zh-Hans" => "格子裙格纹", "zh-Hant" => "格子裙格紋", "en" => "Plaid", "ja" => "チェック柄", "ko" => "체크 무늬" },
                                    )
                                }
                            } => app.set_bucket_texture(BucketTexture::Plaid)
                        }
                    }
                } else {
                    Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                        Button(
                            id: bkt_tex_plaid_off,
                            label: tr! { "zh-Hans" => "格子裙格纹", "zh-Hant" => "格子裙格紋", "en" => "Plaid", "ja" => "チェック柄", "ko" => "체크 무늬" },
                            width: fill,
                            height: 34,
                            variant: layer_name_idle,
                        ) {
                            Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                                Text(content: tr! { "zh-Hans" => "格子裙格纹", "zh-Hant" => "格子裙格紋", "en" => "Plaid", "ja" => "チェック柄", "ko" => "체크 무늬" }, style: caption, emphasis: secondary, lines: 1)
                                Spacer
                                Image(
                                    source: app.tools.bucket_plaid_preview,
                                    width: 80,
                                    height: 22,
                                    fit: cover,
                                    label: tr! { "zh-Hans" => "格子裙格纹", "zh-Hant" => "格子裙格紋", "en" => "Plaid", "ja" => "チェック柄", "ko" => "체크 무늬" },
                                )
                            }
                        } => app.set_bucket_texture(BucketTexture::Plaid)
                    }
                }
            }
        }
    }
}

/// Bucket pattern element-size precision scrub track + exact numeric & preset popover (brush-size style).
#[component]
pub fn bucket_pattern_size_control(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 126, height: 28) {
            if draft.scrub_bucket_pat_size_active {
                Stack(variant: scrub_box_active, width: 126, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 126, height: 28) {}
                Watch(value: app.tools.bucket_pattern_size_pos) => draft.scrub_bucket_pat_size.set(app.tools.bucket_pattern_size_pos)
            }
            if !draft.bucket_pat_size_pop_open {
                Watch(value: app.tools.bucket_pattern_size) => draft.bucket_pat_size_input.set(app.tools.bucket_pattern_size)
            }
            Row(gap: 0, width: 126, height: 28, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "单元素大小",
                        "zh-Hant" => "單元素大小",
                        "en" => "Element Size",
                        "ja" => "要素サイズ",
                        "ko" => "요소 크기",
                    },
                    detail: tr! {
                        "zh-Hans" => "调节单个网点直径或网格线宽（1–128 px），左右拖拽或滚动滚轮微调。",
                        "zh-Hant" => "調節單個網點直徑或網格線寬（1–128 px），左右拖曳或滾動滾輪微調。",
                        "en" => "Set the dot diameter or grid line width (1–128 px). Drag horizontally or scroll to adjust.",
                        "ja" => "ドットの直径またはグリッド線の太さ（1–128 px）を調整します。左右ドラッグまたはホイールで微調整できます。",
                        "ko" => "점 지름 또는 그리드 선 두께(1–128 px)를 조절합니다. 좌우 드래그 또는 휠로 미세 조절하세요.",
                    },
                ) {
                    Swipe(
                        id: scrub_bkt_pat_sz,
                        label: tr! { "zh-Hans" => "元素", "zh-Hant" => "元素", "en" => "Size", "ja" => "要素", "ko" => "크기" },
                        value: draft.scrub_bucket_pat_size,
                        min: 0,
                        max: 100,
                        axis: horizontal,
                        track: true,
                        continuous: true,
                        active: draft.scrub_bucket_pat_size_active,
                    ) {
                        Stack(width: 106, height: 28) {
                            WheelUp => app.step_bucket_pattern_size(1.0)
                            WheelDown => app.step_bucket_pattern_size(-1.0)
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "元素", "zh-Hant" => "元素", "en" => "Elem", "ja" => "要素", "ko" => "요소" },
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                    Spacer
                                    Text(
                                        content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.tools.bucket_pattern_size_label },
                                        style: code,
                                        lines: 1,
                                    )
                                }
                                scrub_tick_track(pos: draft.scrub_bucket_pat_size)
                            }
                        }
                    } => app.set_bucket_pattern_size_pos(draft.scrub_bucket_pat_size)
                }
                Divider
                Stack(width: 19, height: 26, align: center) {
                    PopoverButton(
                        id: bkt_pat_sz_pop_btn,
                        icon: "chevron.down",
                        font_size: 9,
                        label: tr! { "zh-Hans" => "单元素大小预设", "zh-Hant" => "單元素大小預設", "en" => "Element Size Presets", "ja" => "要素サイズプリセット", "ko" => "요소 크기 프리셋" },
                        height: 19,
                        prominence: plain,
                        placement: below,
                        presented: draft.bucket_pat_size_pop_open,
                    ) {
                        bucket_pattern_size_popover(app: app)
                    }
                }
            }
        }
    }
}

/// Bucket pattern element-size exact numeric input and quick presets.
#[component]
pub fn bucket_pattern_size_popover(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 224) {
            NumberInput(
                id: bkt_pat_sz_exact,
                label: tr! { "zh-Hans" => "单元素大小 (px)", "zh-Hant" => "單元素大小 (px)", "en" => "Element Size (px)", "ja" => "要素サイズ (px)", "ko" => "요소 크기 (px)" },
                value: draft.bucket_pat_size_input,
                min: 1,
                max: 128,
                step: 1,
                precision: 1,
            ) => app.set_bucket_pattern_size(draft.bucket_pat_size_input)

            Row(gap: 4, align: center) {
                Button(id: bkt_pat_sz_2, label: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_size(2.0)
                Button(id: bkt_pat_sz_4, label: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_size(4.0)
                Button(id: bkt_pat_sz_8, label: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_size(8.0)
                Button(id: bkt_pat_sz_16, label: tr! { "zh-Hans" => "16", "zh-Hant" => "16", "en" => "16", "ja" => "16", "ko" => "16" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "16", "zh-Hant" => "16", "en" => "16", "ja" => "16", "ko" => "16" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_size(16.0)
                Button(id: bkt_pat_sz_32, label: tr! { "zh-Hans" => "32", "zh-Hant" => "32", "en" => "32", "ja" => "32", "ko" => "32" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "32", "zh-Hant" => "32", "en" => "32", "ja" => "32", "ko" => "32" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_size(32.0)
            }
        }
    }
}

/// Bucket pattern density precision scrub track + exact numeric & preset popover (brush-size style).
#[component]
pub fn bucket_pattern_density_control(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(width: 126, height: 28) {
            if draft.scrub_bucket_pat_density_active {
                Stack(variant: scrub_box_active, width: 126, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 126, height: 28) {}
                Watch(value: app.tools.bucket_pattern_density_pos) => draft.scrub_bucket_pat_density.set(app.tools.bucket_pattern_density_pos)
            }
            if !draft.bucket_pat_density_pop_open {
                Watch(value: app.tools.bucket_pattern_density_value) => draft.bucket_pat_density_input.set(app.tools.bucket_pattern_density_value)
            }
            Row(gap: 0, width: 126, height: 28, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "疏密程度",
                        "zh-Hant" => "疏密程度",
                        "en" => "Density",
                        "ja" => "密度",
                        "ko" => "밀도",
                    },
                    detail: tr! {
                        "zh-Hans" => "调节网点或网格的疏密占比（5%–95%），左右拖拽或滚动滚轮微调。",
                        "zh-Hant" => "調節網點或網格的疏密佔比（5%–95%），左右拖曳或滾動滾輪微調。",
                        "en" => "Adjust pattern density coverage (5%–95%). Drag horizontally or scroll to adjust.",
                        "ja" => "ドットやグリッドの密度（5%–95%）を調整します。左右ドラッグまたはホイールで微調整できます。",
                        "ko" => "점 또는 그리드의 밀도(5%–95%)를 조절합니다. 좌우 드래그 또는 휠로 미세 조절하세요.",
                    },
                ) {
                    Swipe(
                        id: scrub_bkt_pat_dens,
                        label: tr! { "zh-Hans" => "疏密", "zh-Hant" => "疏密", "en" => "Dens", "ja" => "密度", "ko" => "밀도" },
                        value: draft.scrub_bucket_pat_density,
                        min: 0,
                        max: 100,
                        axis: horizontal,
                        track: true,
                        continuous: true,
                        active: draft.scrub_bucket_pat_density_active,
                    ) {
                        Stack(width: 106, height: 28) {
                            WheelUp => app.step_bucket_pattern_density(5.0)
                            WheelDown => app.step_bucket_pattern_density(-5.0)
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "疏密", "zh-Hant" => "疏密", "en" => "Dens", "ja" => "密度", "ko" => "밀도" },
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                    Spacer
                                    Text(
                                        content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.bucket_pattern_density },
                                        style: code,
                                        lines: 1,
                                    )
                                }
                                scrub_tick_track(pos: draft.scrub_bucket_pat_density)
                            }
                        }
                    } => app.set_bucket_pattern_density_pos(draft.scrub_bucket_pat_density)
                }
                Divider
                Stack(width: 19, height: 26, align: center) {
                    PopoverButton(
                        id: bkt_pat_dens_pop_btn,
                        icon: "chevron.down",
                        font_size: 9,
                        label: tr! { "zh-Hans" => "疏密程度预设", "zh-Hant" => "疏密程度預設", "en" => "Density Presets", "ja" => "密度プリセット", "ko" => "밀도 프리셋" },
                        height: 19,
                        prominence: plain,
                        placement: below,
                        presented: draft.bucket_pat_density_pop_open,
                    ) {
                        bucket_pattern_density_popover(app: app)
                    }
                }
            }
        }
    }
}

/// Bucket pattern density exact numeric input and quick presets.
#[component]
pub fn bucket_pattern_density_popover(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 224) {
            NumberInput(
                id: bkt_pat_dens_exact,
                label: tr! { "zh-Hans" => "疏密程度 (%)", "zh-Hant" => "疏密程度 (%)", "en" => "Density (%)", "ja" => "密度 (%)", "ko" => "밀도 (%)" },
                value: draft.bucket_pat_density_input,
                min: 5,
                max: 95,
                step: 5,
                precision: 0,
            ) => app.set_bucket_pattern_density(draft.bucket_pat_density_input)

            Row(gap: 4, align: center) {
                Button(id: bkt_pat_dn_15, label: tr! { "zh-Hans" => "15%", "zh-Hant" => "15%", "en" => "15%", "ja" => "15%", "ko" => "15%" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "15", "zh-Hant" => "15", "en" => "15", "ja" => "15", "ko" => "15" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_density(15.0)
                Button(id: bkt_pat_dn_30, label: tr! { "zh-Hans" => "30%", "zh-Hant" => "30%", "en" => "30%", "ja" => "30%", "ko" => "30%" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "30", "zh-Hant" => "30", "en" => "30", "ja" => "30", "ko" => "30" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_density(30.0)
                Button(id: bkt_pat_dn_50, label: tr! { "zh-Hans" => "50%", "zh-Hant" => "50%", "en" => "50%", "ja" => "50%", "ko" => "50%" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "50", "zh-Hant" => "50", "en" => "50", "ja" => "50", "ko" => "50" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_density(50.0)
                Button(id: bkt_pat_dn_70, label: tr! { "zh-Hans" => "70%", "zh-Hant" => "70%", "en" => "70%", "ja" => "70%", "ko" => "70%" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "70", "zh-Hant" => "70", "en" => "70", "ja" => "70", "ko" => "70" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_density(70.0)
                Button(id: bkt_pat_dn_85, label: tr! { "zh-Hans" => "85%", "zh-Hant" => "85%", "en" => "85%", "ja" => "85%", "ko" => "85%" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "85", "zh-Hant" => "85", "en" => "85", "ja" => "85", "ko" => "85" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_density(85.0)
            }
        }
    }
}

/// Bucket fill inline precision controls (Pattern Element Size & Density when textured, Tolerance, Gap, AA popover, All Layers, Contiguous, Swallow Color Line).
#[component]
pub fn bucket_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_bucket_tol_active {
                Watch(value: app.tools.bucket_tolerance_pos) => draft.scrub_bucket_tol.set(app.tools.bucket_tolerance_pos)
            }
            if !draft.scrub_bucket_gap_active {
                Watch(value: app.tools.bucket_gap_pos) => draft.scrub_bucket_gap.set(app.tools.bucket_gap_pos)
            }

            Row(gap: 6, align: center) {
                if app.tools.bucket_texture == BucketTexture::Plaid
                    && app.tools.bucket_plaid_available
                {
                    bucket_plaid_preset_control(app: app)
                    bucket_plaid_tile_size_control(app: app)
                    bucket_plaid_angle_control(app: app)
                    bucket_plaid_mode_controls(app: app)
                    Divider
                } else if app.tools.bucket_texture == BucketTexture::Screentone
                    || app.tools.bucket_texture == BucketTexture::MangaGrid
                {
                    bucket_pattern_size_control(app: app)
                    bucket_pattern_density_control(app: app)
                    Divider
                }

                Stack(width: 106, height: 28) {
                    if draft.scrub_bucket_tol_active {
                        Stack(variant: scrub_box_active, width: 106, height: 28) {}
                    } else {
                        Stack(variant: scrub_box, width: 106, height: 28) {}
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "油漆桶容差",
                            "zh-Hant" => "油漆桶容差",
                            "en" => "Fill Tolerance",
                            "ja" => "塗りつぶし許容値",
                            "ko" => "채우기 허용치",
                        },
                        detail: tr! {
                            "zh-Hans" => "控制油漆桶判定颜色相似的阈值（0–255），左右拖拽刻度条精细调节。",
                            "zh-Hant" => "控制油漆桶判定顏色相似的閾值（0–255），左右拖曳刻度條精細調節。",
                            "en" => "Set the color-similarity threshold (0–255) for bucket fill. Drag horizontally to adjust.",
                            "ja" => "近似色とみなして塗りつぶす閾値（0–255）を左右ドラッグで調整します。",
                            "ko" => "비슷한 색상으로 판별해 채울 임계값(0–255)을 좌우 드래그로 조절합니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_bkt_tol,
                            label: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" },
                            value: draft.scrub_bucket_tol,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_bucket_tol_active,
                        ) {
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(content: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.tools.bucket_tolerance }, style: code, lines: 1)
                                }
                                scrub_tick_track(pos: draft.scrub_bucket_tol)
                            }
                        } => app.set_bucket_tolerance_pos(draft.scrub_bucket_tol)
                    }
                }

                Stack(width: 106, height: 28) {
                    if draft.scrub_bucket_gap_active {
                        Stack(variant: scrub_box_active, width: 106, height: 28) {}
                    } else {
                        Stack(variant: scrub_box, width: 106, height: 28) {}
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "闭合间隙",
                            "zh-Hant" => "閉合間隙",
                            "en" => "Close Gap",
                            "ja" => "隙間閉じ",
                            "ko" => "틈새 닫기",
                        },
                        detail: tr! {
                            "zh-Hans" => "填色时沿线头方向补齐缺口，不改动线稿。数值为最大连接距离（0–64 像素），设为 0 关闭。",
                            "zh-Hant" => "填色時沿線頭方向補齊缺口，不改動線稿。數值為最大連接距離（0–64 像素），設為 0 關閉。",
                            "en" => "Follow the direction of line ends to bridge gaps during filling without changing the line art. Set the maximum distance (0–64 px), or use 0 to turn this off.",
                            "ja" => "塗りつぶすときだけ線の端の向きに沿って隙間を閉じます。元の線画は変わりません。接続する最大距離（0～64 px）を指定し、0 で無効にします。",
                            "ko" => "채울 때 선 끝의 방향을 따라 틈을 메우며 원본 선화는 바꾸지 않습니다. 최대 연결 거리(0~64 px)를 지정하세요. 0으로 설정하면 꺼집니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_bkt_gap,
                            label: tr! { "zh-Hans" => "间隙", "zh-Hant" => "間隙", "en" => "Gap", "ja" => "隙間", "ko" => "틈새" },
                            value: draft.scrub_bucket_gap,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_bucket_gap_active,
                        ) {
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(content: tr! { "zh-Hans" => "间隙", "zh-Hant" => "間隙", "en" => "Gap", "ja" => "隙間", "ko" => "틈새" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Text(content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.tools.bucket_fill_gap }, style: code, lines: 1)
                                }
                                scrub_tick_track(pos: draft.scrub_bucket_gap)
                            }
                        } => app.set_bucket_gap_pos(draft.scrub_bucket_gap)
                    }
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "填充抗锯齿",
                        "zh-Hant" => "填充抗鋸齒",
                        "en" => "Fill Antialiasing",
                        "ja" => "塗りつぶしアンチエイリアス",
                        "ko" => "채우기 안티앨리어싱",
                    },
                    detail: tr! {
                        "zh-Hans" => "设置填充色块边缘的柔化等级（0–9），0 级保留锐利像素边缘。",
                        "zh-Hant" => "設定填充色塊邊緣的柔化等級（0–9），0 級保留銳利像素邊緣。",
                        "en" => "Adjust edge smoothing (0–9) for filled regions; 0 keeps hard pixel boundaries.",
                        "ja" => "塗りつぶし境界の滑らかさ（0–9）を設定します。0 は硬いピクセル境界を保ちます。",
                        "ko" => "채워진 영역 가장자리의 부드러움(0–9)을 설정합니다. 0은 픽셀 경계를 유지합니다.",
                    },
                ) {
                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 0, padding_x: 5, padding_y: 0, height: 26, align: center) {
                            PopoverButton(
                                id: bkt_aa_pop,
                                icon: "assets/icons/antialias.svg",
                                label: tr! { "zh-Hans" => "抗锯齿", "zh-Hant" => "抗鋸齒", "en" => "Antialias", "ja" => "アンチエイリアス", "ko" => "안티앨리어싱" },
                                height: 24,
                                prominence: plain,
                                placement: below,
                                presented: draft.bkt_aa_pop_open,
                            ) {
                                bucket_aa_popover(app: app)
                            }
                            if app.tools.bucket_antialias_level == 0 {
                                Button(
                                    id: bkt_aa_0,
                                    label: tr! { "zh-Hans" => "抗锯齿: 关闭", "zh-Hant" => "抗鋸齒: 關閉", "en" => "AA: Off", "ja" => "AA: 切", "ko" => "AA: 끔" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 关闭", "zh-Hant" => "抗鋸齒: 關閉", "en" => "AA: Off", "ja" => "AA: 切", "ko" => "AA: 끔" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else if app.tools.bucket_antialias_level <= 3 {
                                Button(
                                    id: bkt_aa_std,
                                    label: tr! { "zh-Hans" => "抗锯齿: 标准", "zh-Hant" => "抗鋸齒: 標準", "en" => "AA: Std", "ja" => "AA: 標準", "ko" => "AA: 표준" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 标准", "zh-Hant" => "抗鋸齒: 標準", "en" => "AA: Std", "ja" => "AA: 標準", "ko" => "AA: 표준" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else if app.tools.bucket_antialias_level <= 6 {
                                Button(
                                    id: bkt_aa_sm,
                                    label: tr! { "zh-Hans" => "抗锯齿: 平滑", "zh-Hant" => "抗鋸齒: 平滑", "en" => "AA: Smooth", "ja" => "AA: 滑らか", "ko" => "AA: 부드럽게" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 平滑", "zh-Hant" => "抗鋸齒: 平滑", "en" => "AA: Smooth", "ja" => "AA: 滑らか", "ko" => "AA: 부드럽게" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else {
                                Button(
                                    id: bkt_aa_sf,
                                    label: tr! { "zh-Hans" => "抗锯齿: 柔和", "zh-Hant" => "抗鋸齒: 柔和", "en" => "AA: Soft", "ja" => "AA: ソフト", "ko" => "AA: 소프트" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 柔和", "zh-Hant" => "抗鋸齒: 柔和", "en" => "AA: Soft", "ja" => "AA: ソフト", "ko" => "AA: 소프트" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            }
                        }
                    }
                }

                Divider

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "跨层采样",
                        "zh-Hant" => "跨層採樣",
                        "en" => "Sample All Layers",
                        "ja" => "他レイヤーを参照",
                        "ko" => "모든 레이어 참조",
                    },
                    detail: tr! {
                        "zh-Hans" => "参考所有可见图层的线条边界进行填色，关闭则仅检测当前图层。",
                        "zh-Hant" => "參考所有可見圖層的線條邊界進行填色，關閉則僅偵測目前圖層。",
                        "en" => "Refer to all visible layers for fill boundaries; disable to sample only the active layer.",
                        "ja" => "すべての表示レイヤーを境界として塗りつぶします。オフでは現在のレイヤーのみ参照します。",
                        "ko" => "표시된 모든 레이어의 선 경계를 참조해 채웁니다. 끄면 현재 레이어만 감지합니다.",
                    },
                ) {
                    Switch(
                        id: bkt_all_layers,
                        label: tr! { "zh-Hans" => "跨层", "zh-Hant" => "跨層", "en" => "All", "ja" => "全層", "ko" => "전체" },
                        checked: app.tools.bucket_sample_all_layers,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "连续填充",
                        "zh-Hant" => "連續填充",
                        "en" => "Contiguous Fill",
                        "ja" => "隣接ピクセルのみ",
                        "ko" => "인접 영역만 채우기",
                    },
                    detail: tr! {
                        "zh-Hans" => "仅在相邻像素间扩散填充，关闭后会一次性匹配并替换整幅画布相近色。",
                        "zh-Hant" => "僅在相鄰像素間擴散填充，關閉後會一次匹配並取代整幅畫布相近色。",
                        "en" => "Limit fill to adjacent connected pixels; disable to replace matching colors across the canvas.",
                        "ja" => "連続した隣接領域だけを塗りつぶします。オフではキャンバス全体の近似色を置換します。",
                        "ko" => "연결된 인접 픽셀만 채웁니다. 끄면 캔버스 전체의 유사 색상을 한 번에 바꿉니다.",
                    },
                ) {
                    Switch(
                        id: bkt_contig,
                        label: tr! { "zh-Hans" => "连续", "zh-Hant" => "連續", "en" => "Contig", "ja" => "隣接", "ko" => "인접" },
                        checked: app.tools.bucket_contiguous,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "吞并色线",
                        "zh-Hant" => "吞併色線",
                        "en" => "Swallow Color Line",
                        "ja" => "色線を塗りつぶす",
                        "ko" => "색선 포함 채우기",
                    },
                    detail: tr! {
                        "zh-Hans" => "填色时自动吞并指定色线并消除描线白边，专为赛璐璐色线流程打造。",
                        "zh-Hant" => "填色時自動吞併指定色線並消除描線白邊，專為賽璐璐色線流程打造。",
                        "en" => "Absorb designated color guide lines while filling to eliminate white fringes in cel shading.",
                        "ja" => "指定の色トレース線を自動で取り込んで塗り、セル画の塗り残しや白縁を防ぎます。",
                        "ko" => "채우기 시 지정된 색선을 함께 덮어 셀 채색 경계의 흰 틈을 없앱니다.",
                    },
                ) {
                    Switch(
                        id: bkt_swallow,
                        label: tr! { "zh-Hans" => "吞色线", "zh-Hant" => "吞色線", "en" => "Swallow", "ja" => "色線", "ko" => "색선" },
                        checked: app.tools.bucket_swallow_color_line,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                }

                if app.tools.bucket_swallow_color_line {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "色线模式",
                            "zh-Hant" => "色線模式",
                            "en" => "Color Line Mode",
                            "ja" => "色線モード",
                            "ko" => "색선 모드",
                        },
                        detail: tr! {
                            "zh-Hans" => "指定填色时自动吞并的色线类型，可选择蓝色、绿色、红色或全部色线。",
                            "zh-Hant" => "指定填色時自動吞併的色線類型，可選擇藍色、綠色、紅色或全部色線。",
                            "en" => "Choose which color trace lines to absorb during fill: blue, green, red, or all.",
                            "ja" => "塗りつぶし時に取り込む色線の色（青・緑・赤・すべて）を選択します。",
                            "ko" => "채우기 시 함께 덮을 색선 색상(파랑·초록·빨강·전체)을 선택합니다.",
                        },
                    ) {
                        Picker(
                            id: bkt_swallow_mode,
                            label: tr! { "zh-Hans" => "色线模式", "zh-Hant" => "色線模式", "en" => "Line Mode", "ja" => "色線モード", "ko" => "색선 모드" },
                            selected: app.tools.bucket_swallow_mode,
                            style: menu,
                            label_hidden: true,
                        ) => app.set_bucket_params(
                            app.tools.bucket_tolerance,
                            app.tools.bucket_fill_gap,
                            app.tools.bucket_antialias_level,
                            app.tools.bucket_sample_all_layers,
                            app.tools.bucket_contiguous,
                            app.tools.bucket_swallow_color_line,
                            app.tools.bucket_swallow_mode,
                        )
                    }
                }
            }
        }
    }
}

/// Bucket antialias popover: 4 quick tiers + full 0..=9 fine slider.
#[component]
pub fn bucket_aa_popover(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 4, padding: 10, width: 224) {
            if app.tools.bucket_antialias_level == 0 {
                Button(id: bkt_aa_opt_0_on, label: tr! { "zh-Hans" => "无抗锯齿 (二值 · 0)", "zh-Hant" => "無抗鋸齒 (二值 · 0)", "en" => "Off (Binary · 0)", "ja" => "なし (二値 · 0)", "ko" => "끄기 (이진 · 0)" }, width: fill, height: 26, variant: popover_item_active) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 0, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            } else {
                Button(id: bkt_aa_opt_0_off, label: tr! { "zh-Hans" => "无抗锯齿 (二值 · 0)", "zh-Hant" => "無抗鋸齒 (二值 · 0)", "en" => "Off (Binary · 0)", "ja" => "なし (二値 · 0)", "ko" => "끄기 (이진 · 0)" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 0, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            }
            if app.tools.bucket_antialias_level >= 1 && app.tools.bucket_antialias_level <= 3 {
                Button(id: bkt_aa_opt_2_on, label: tr! { "zh-Hans" => "标准 (2)", "zh-Hant" => "標準 (2)", "en" => "Standard (2)", "ja" => "標準 (2)", "ko" => "표준 (2)" }, width: fill, height: 26, variant: popover_item_active) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 2, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            } else {
                Button(id: bkt_aa_opt_2_off, label: tr! { "zh-Hans" => "标准 (2)", "zh-Hant" => "標準 (2)", "en" => "Standard (2)", "ja" => "標準 (2)", "ko" => "표준 (2)" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 2, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            }
            if app.tools.bucket_antialias_level >= 4 && app.tools.bucket_antialias_level <= 6 {
                Button(id: bkt_aa_opt_5_on, label: tr! { "zh-Hans" => "平滑 (5)", "zh-Hant" => "平滑 (5)", "en" => "Smooth (5)", "ja" => "滑らか (5)", "ko" => "부드럽게 (5)" }, width: fill, height: 26, variant: popover_item_active) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 5, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            } else {
                Button(id: bkt_aa_opt_5_off, label: tr! { "zh-Hans" => "平滑 (5)", "zh-Hant" => "平滑 (5)", "en" => "Smooth (5)", "ja" => "滑らか (5)", "ko" => "부드럽게 (5)" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 5, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            }
            if app.tools.bucket_antialias_level >= 7 {
                Button(id: bkt_aa_opt_9_on, label: tr! { "zh-Hans" => "柔和 (9)", "zh-Hant" => "柔和 (9)", "en" => "Soft (9)", "ja" => "ソフト (9)", "ko" => "소프트 (9)" }, width: fill, height: 26, variant: popover_item_active) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 9, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            } else {
                Button(id: bkt_aa_opt_9_off, label: tr! { "zh-Hans" => "柔和 (9)", "zh-Hant" => "柔和 (9)", "en" => "Soft (9)", "ja" => "ソフト (9)", "ko" => "소프트 (9)" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 9, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            }

            Divider

            Row(gap: 6, align: center) {
                Text(content: tr! { "zh-Hans" => "级别", "zh-Hant" => "級別", "en" => "Level", "ja" => "レベル", "ko" => "단계" }, style: caption, emphasis: secondary, lines: 1)
                Slider(
                    id: bkt_aa_fine,
                    label: tr! { "zh-Hans" => "抗锯齿级别", "zh-Hant" => "抗鋸齒級別", "en" => "Antialias Level", "ja" => "アンチエイリアス強度", "ko" => "안티앨리어싱 단계" },
                    label_hidden: true,
                    current: app.tools.bucket_antialias_level,
                    continuous: true,
                    min: 0,
                    max: 9,
                    step: 1,
                ) => app.set_bucket_params(
                    app.tools.bucket_tolerance,
                    app.tools.bucket_fill_gap,
                    app.tools.bucket_antialias_level,
                    app.tools.bucket_sample_all_layers,
                    app.tools.bucket_contiguous,
                    app.tools.bucket_swallow_color_line,
                    app.tools.bucket_swallow_mode,
                )
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.tools.bucket_antialias_level }, style: code, lines: 1)
            }
        }
    }
}
