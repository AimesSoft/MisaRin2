//! Photoshop-style Action modals routed from `dialogs::dialog_host`:
//! 1. NewActionSet
//! 2. NewAction (primary button "Record" creates and starts recording immediately)
//! 3. ActionOptions
//! 4. ActionPlaybackOptions
//! 5. InsertActionStop
//! 6. InsertActionMenuItem
//! 7. InsertActionScript (`bern.cli`)
//! 8. ActionStopPrompt (runtime pause dialog)
//! 9. BatchProcess (Photoshop-style Automate > Batch)

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, ActionPlaybackMode, BatchDestinationKind, BatchSourceKind,
};

/// 1. New Action Set modal.
#[component]
pub fn new_action_set_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 380, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 12, padding: 16) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "新建动作组",
                            "zh-Hant" => "新增動作組",
                            "en" => "New Set",
                            "ja" => "新規セット",
                            "ko" => "새 세트"
                        },
                        style: headline,
                    )
                    Divider
                    TextInput(
                        id: nas_name,
                        label: tr! { "zh-Hans" => "名称", "zh-Hant" => "名稱", "en" => "Name", "ja" => "名前", "ko" => "이름" },
                        value: draft.action_set_name,
                        prompt: tr! { "zh-Hans" => "动作组名称", "zh-Hant" => "動作組名稱", "en" => "Action set name", "ja" => "セット名", "ko" => "세트 이름" },
                    ) => app.create_action_set(draft.action_set_name)
                    Divider
                    Row(gap: 8, align: center) {
                        Spacer
                        Button(
                            id: nas_cancel,
                            label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: nas_ok,
                            label: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "OK", "ja" => "OK", "ko" => "확인" },
                            prominence: prominent,
                            default_focus: true,
                            variant: sharp_primary,
                        ) => app.create_action_set(draft.action_set_name)
                    }
                }
            }
        } => app.close_dialog()
    }
}

/// 2. New Action modal — primary action is "Record" (creates action & starts recording immediately).
#[component]
pub fn new_action_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 420, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 12, padding: 16) {
                    Watch(value: app.actions.selected_set_id) => draft.action_target_set_id.set(app.actions.selected_set_id)

                    Text(
                        content: tr! {
                            "zh-Hans" => "新建动作",
                            "zh-Hant" => "新增動作",
                            "en" => "New Action",
                            "ja" => "新規アクション",
                            "ko" => "새 액션"
                        },
                        style: headline,
                    )
                    Divider

                    TextInput(
                        id: na_name,
                        label: tr! { "zh-Hans" => "名称", "zh-Hant" => "名稱", "en" => "Name", "ja" => "名前", "ko" => "이름" },
                        value: draft.action_name,
                        prompt: tr! { "zh-Hans" => "动作名称", "zh-Hant" => "動作名稱", "en" => "Action name", "ja" => "アクション名", "ko" => "액션 이름" },
                    )

                    Picker(
                        id: na_set,
                        label: tr! { "zh-Hans" => "组", "zh-Hant" => "組", "en" => "Set", "ja" => "セット", "ko" => "세트" },
                        value: draft.action_target_set_id,
                        items: app.actions.sets,
                        key: id,
                        item_label: name,
                    )

                    Column(gap: 6) {
                        Text(
                            content: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcut", "ja" => "ショートカット", "ko" => "단축키" },
                            style: body,
                        )
                        Stack(variant: scrub_box, height: 32) {
                            Row(gap: 6, padding_x: 6, padding_y: 0, height: 32, align: center) {
                                ShortcutInput(
                                    id: na_shortcut,
                                    label: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcut", "ja" => "ショートカット", "ko" => "단축키" },
                                    label_hidden: true,
                                    current: draft.action_shortcut,
                                    prompt: tr! { "zh-Hans" => "按下组合键…", "zh-Hant" => "按下組合鍵…", "en" => "Press shortcut…", "ja" => "キーを入力…", "ko" => "단축키 입력…" },
                                    empty: tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "None", "ja" => "なし", "ko" => "없음" },
                                ) => draft.action_shortcut.set(draft.action_shortcut)
                                Spacer
                            }
                        }
                    }

                    Picker(
                        id: na_color,
                        label: tr! { "zh-Hans" => "颜色", "zh-Hant" => "顏色", "en" => "Color", "ja" => "カラー", "ko" => "색상" },
                        value: draft.action_color,
                    )

                    Divider
                    Row(gap: 8, align: center) {
                        Spacer
                        Button(
                            id: na_cancel,
                            label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: na_record,
                            label: tr! { "zh-Hans" => "记录", "zh-Hant" => "記錄", "en" => "Record", "ja" => "記録", "ko" => "기록" },
                            prominence: prominent,
                            default_focus: true,
                            variant: sharp_primary,
                        ) => app.create_action(
                            draft.action_target_set_id,
                            draft.action_name,
                            draft.action_shortcut,
                            draft.action_color,
                            true,
                        )
                    }
                }
            }
        } => app.close_dialog()
    }
}

/// 3. Action Options modal (edit selected action name, shortcut, and color tag).
#[component]
pub fn action_options_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 420, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 12, padding: 16) {
                    ForEach(items: app.actions.sets, key: id) |set| {
                        ForEach(items: set.actions, key: id) |act| {
                            if act.id == app.actions.selected_action_id {
                                Watch(value: act.id) => draft.action_name.set(act.name)
                                Watch(value: act.id) => draft.action_shortcut.set(act.shortcut)
                                Watch(value: act.id) => draft.action_color.set(act.color)
                            }
                        }
                    }

                    Text(
                        content: tr! {
                            "zh-Hans" => "动作选项",
                            "zh-Hant" => "動作選項",
                            "en" => "Action Options",
                            "ja" => "アクションオプション",
                            "ko" => "액션 옵션"
                        },
                        style: headline,
                    )
                    Divider

                    TextInput(
                        id: ao_name,
                        label: tr! { "zh-Hans" => "名称", "zh-Hant" => "名稱", "en" => "Name", "ja" => "名前", "ko" => "이름" },
                        value: draft.action_name,
                        prompt: tr! { "zh-Hans" => "动作名称", "zh-Hant" => "動作名稱", "en" => "Action name", "ja" => "アクション名", "ko" => "액션 이름" },
                    )

                    Column(gap: 6) {
                        Text(
                            content: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcut", "ja" => "ショートカット", "ko" => "단축키" },
                            style: body,
                        )
                        Stack(variant: scrub_box, height: 32) {
                            Row(gap: 6, padding_x: 6, padding_y: 0, height: 32, align: center) {
                                ShortcutInput(
                                    id: ao_shortcut,
                                    label: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcut", "ja" => "ショートカット", "ko" => "단축키" },
                                    label_hidden: true,
                                    current: draft.action_shortcut,
                                    prompt: tr! { "zh-Hans" => "按下组合键…", "zh-Hant" => "按下組合鍵…", "en" => "Press shortcut…", "ja" => "キーを入力…", "ko" => "단축키 입력…" },
                                    empty: tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "None", "ja" => "なし", "ko" => "없음" },
                                ) => draft.action_shortcut.set(draft.action_shortcut)
                                Spacer
                            }
                        }
                    }

                    Picker(
                        id: ao_color,
                        label: tr! { "zh-Hans" => "颜色", "zh-Hant" => "顏色", "en" => "Color", "ja" => "カラー", "ko" => "색상" },
                        value: draft.action_color,
                    )

                    Divider
                    Row(gap: 8, align: center) {
                        Spacer
                        Button(
                            id: ao_cancel,
                            label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: ao_ok,
                            label: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "OK", "ja" => "OK", "ko" => "확인" },
                            prominence: prominent,
                            default_focus: true,
                            variant: sharp_primary,
                        ) => app.update_action_options(
                            app.actions.selected_action_id,
                            draft.action_name,
                            draft.action_shortcut,
                            draft.action_color,
                        )
                    }
                }
            }
        } => app.close_dialog()
    }
}

/// 4. Playback Options modal (Accelerated / Step by Step / Pause For N seconds).
#[component]
pub fn action_playback_options_modal(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Modal(width: 380, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 12, padding: 16) {
                    Watch(value: app.actions.playback_mode) => draft.action_playback_mode.set(app.actions.playback_mode)
                    Watch(value: app.actions.pause_seconds) => draft.action_pause_seconds.set(app.actions.pause_seconds)

                    Text(
                        content: tr! {
                            "zh-Hans" => "播放选项",
                            "zh-Hant" => "播放選項",
                            "en" => "Playback Options",
                            "ja" => "再生オプション",
                            "ko" => "재생 옵션"
                        },
                        style: headline,
                    )
                    Divider

                    Picker(
                        id: apo_mode,
                        label: tr! { "zh-Hans" => "性能", "zh-Hant" => "效能", "en" => "Performance", "ja" => "パフォーマンス", "ko" => "성능" },
                        value: draft.action_playback_mode,
                        style: radio,
                    )

                    if draft.action_playback_mode == ActionPlaybackMode::PauseSeconds {
                        NumberInput(
                            id: apo_pause_sec,
                            label: tr! { "zh-Hans" => "暂停秒数", "zh-Hant" => "暫停秒數", "en" => "Pause Seconds", "ja" => "一時停止（秒）", "ko" => "일시 정지(초)" },
                            value: draft.action_pause_seconds,
                            min: 0.1,
                            max: 60,
                            step: 0.5,
                            precision: 1,
                        )
                    }

                    Divider
                    Row(gap: 8, align: center) {
                        Spacer
                        Button(
                            id: apo_cancel,
                            label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: apo_ok,
                            label: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "OK", "ja" => "OK", "ko" => "확인" },
                            prominence: prominent,
                            default_focus: true,
                            variant: sharp_primary,
                        ) => app.set_action_playback_options(draft.action_playback_mode, draft.action_pause_seconds)
                    }
                }
            }
        } => app.close_dialog()
    }
}

/// 5. Insert Stop modal (message + Allow Continue checkbox).
#[component]
pub fn insert_action_stop_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 420, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 12, padding: 16) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "记录停止",
                            "zh-Hant" => "記錄停止",
                            "en" => "Record Stop",
                            "ja" => "中止の記録",
                            "ko" => "정지 기록"
                        },
                        style: headline,
                    )
                    Divider

                    TextInput(
                        id: ias_msg,
                        label: tr! { "zh-Hans" => "信息", "zh-Hant" => "訊息", "en" => "Message", "ja" => "メッセージ", "ko" => "메시지" },
                        value: draft.action_stop_message,
                        kind: multiline,
                        prompt: tr! { "zh-Hans" => "暂停时向用户显示的提示信息", "zh-Hant" => "暫停時向使用者顯示的提示訊息", "en" => "Message shown when playback pauses", "ja" => "一時停止時に表示するメッセージ", "ko" => "일시 정지 시 표시할 메시지" },
                    )

                    Switch(
                        id: ias_allow_cont,
                        label: tr! { "zh-Hans" => "允许继续", "zh-Hant" => "允許繼續", "en" => "Allow Continue", "ja" => "続行を許可", "ko" => "계속 허용" },
                        value: draft.action_stop_allow_continue,
                        style: checkbox,
                    )

                    Divider
                    Row(gap: 8, align: center) {
                        Spacer
                        Button(
                            id: ias_cancel,
                            label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: ias_ok,
                            label: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "OK", "ja" => "OK", "ko" => "확인" },
                            prominence: prominent,
                            default_focus: true,
                            variant: sharp_primary,
                        ) => app.insert_action_stop(draft.action_stop_message, draft.action_stop_allow_continue)
                    }
                }
            }
        } => app.close_dialog()
    }
}

/// 6. Insert Menu Item modal — grouped preset commands + manual `misarin.*` command ID input.
#[component]
pub fn insert_action_menu_item_modal(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Modal(width: 520, height: 520, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 10, padding: 16) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "插入菜单项目",
                            "zh-Hant" => "插入選單項目",
                            "en" => "Insert Menu Item",
                            "ja" => "メニュー項目を挿入",
                            "ko" => "메뉴 항목 삽입"
                        },
                        style: headline,
                    )
                    Divider

                    ScrollView(indicators: hidden) {
                        Column(gap: 10) {
                            Section(title: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layer", "ja" => "レイヤー", "ko" => "레이어" }) {
                                Flow(gap: 6) {
                                    Button(id: mi_add_layer, label: tr! { "zh-Hans" => "新建图层", "zh-Hant" => "新建圖層", "en" => "New Layer", "ja" => "新規レイヤー", "ko" => "새 레이어" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.add_layer")
                                    Button(id: mi_dup_layer, label: tr! { "zh-Hans" => "复制图层", "zh-Hant" => "複製圖層", "en" => "Duplicate Layer", "ja" => "レイヤーを複製", "ko" => "레이어 복제" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.duplicate_layer")
                                    Button(id: mi_merge_down, label: tr! { "zh-Hans" => "向下合并", "zh-Hant" => "向下合併", "en" => "Merge Down", "ja" => "下のレイヤーと結合", "ko" => "아래로 병합" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.merge_layer_down")
                                    Button(id: mi_flatten, label: tr! { "zh-Hans" => "拼合图层", "zh-Hant" => "合併可見圖層", "en" => "Flatten Image", "ja" => "画像を統合", "ko" => "이미지 병합" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.flatten_layers")
                                    Button(id: mi_fill_layer, label: tr! { "zh-Hans" => "前景色填充", "zh-Hant" => "前景色填滿", "en" => "Fill Primary", "ja" => "描画色で塗りつぶし", "ko" => "전경색 채우기" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.fill_layer")
                                    Button(id: mi_clear_layer, label: tr! { "zh-Hans" => "清空图层", "zh-Hant" => "清空圖層", "en" => "Clear Layer", "ja" => "レイヤーを消去", "ko" => "레이어 지우기" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.clear_layer")
                                }
                            }

                            Section(title: tr! { "zh-Hans" => "选择", "zh-Hant" => "選擇", "en" => "Select", "ja" => "選択範囲", "ko" => "선택" }) {
                                Flow(gap: 6) {
                                    Button(id: mi_sel_all, label: tr! { "zh-Hans" => "全选", "zh-Hant" => "全選", "en" => "Select All", "ja" => "すべて選択", "ko" => "모두 선택" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.select_all")
                                    Button(id: mi_desel, label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "選択を解除", "ko" => "선택 해제" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.deselect")
                                    Button(id: mi_inv_sel, label: tr! { "zh-Hans" => "反选", "zh-Hant" => "反選", "en" => "Invert Selection", "ja" => "選択範囲を反転", "ko" => "선택 반전" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.invert_selection")
                                    Button(id: mi_del_sel, label: tr! { "zh-Hans" => "删除选区", "zh-Hant" => "刪除選區", "en" => "Delete Selection", "ja" => "選択範囲を削除", "ko" => "선택 영역 삭제" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.delete_selection_pixels")
                                }
                            }

                            Section(title: tr! { "zh-Hans" => "滤镜与调整", "zh-Hant" => "濾鏡與調整", "en" => "Filter & Adjustments", "ja" => "フィルター・色調補正", "ko" => "필터 및 보정" }) {
                                Flow(gap: 6) {
                                    Button(id: mi_invert, label: tr! { "zh-Hans" => "反向", "zh-Hant" => "負片效果", "en" => "Invert", "ja" => "階調の反転", "ko" => "반전" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.apply_invert_immediately")
                                    Button(id: mi_blur, label: tr! { "zh-Hans" => "高斯模糊", "zh-Hant" => "高斯模糊", "en" => "Gaussian Blur", "ja" => "ガウスぼかし", "ko" => "가우시안 블러" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.begin_filter:GaussianBlur")
                                    Button(id: mi_hsl, label: tr! { "zh-Hans" => "色相/饱和度", "zh-Hant" => "色相/飽和度", "en" => "Hue / Saturation", "ja" => "色相・彩度", "ko" => "색조/채도" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.begin_filter:HueSaturation")
                                    Button(id: mi_bc, label: tr! { "zh-Hans" => "亮度/对比度", "zh-Hant" => "亮度/對比度", "en" => "Brightness / Contrast", "ja" => "明るさ・コントラスト", "ko" => "밝기/대비" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.begin_filter:BrightnessContrast")
                                    Button(id: mi_auto_lv, label: tr! { "zh-Hans" => "自动色阶", "zh-Hant" => "自動色階", "en" => "Auto Levels", "ja" => "自動レベル補正", "ko" => "자동 레벨" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.auto_levels")
                                    Button(id: mi_soften, label: tr! { "zh-Hans" => "边缘柔化", "zh-Hant" => "邊緣柔化", "en" => "Edge Softening", "ja" => "エッジの滑らか化", "ko" => "가장자리 부드럽게" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.begin_filter:EdgeSoftening")
                                    Button(id: mi_narrow, label: tr! { "zh-Hans" => "线条收窄", "zh-Hant" => "線條收窄", "en" => "Line Narrow", "ja" => "線幅修正(細く)", "ko" => "선 가늘게" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.begin_filter:LineNarrow")
                                }
                            }

                            Section(title: tr! { "zh-Hans" => "图像与变换", "zh-Hant" => "圖像與變形", "en" => "Image & Transform", "ja" => "画像・変形", "ko" => "이미지 및 변형" }) {
                                Flow(gap: 6) {
                                    Button(id: mi_img_sz, label: tr! { "zh-Hans" => "图像大小…", "zh-Hant" => "圖像大小…", "en" => "Image Size…", "ja" => "画像解像度…", "ko" => "이미지 크기…" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.open_dialog:ImageSize")
                                    Button(id: mi_cvs_sz, label: tr! { "zh-Hans" => "画布大小…", "zh-Hant" => "畫布大小…", "en" => "Canvas Size…", "ja" => "キャンバスサイズ…", "ko" => "캔버스 크기…" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.open_dialog:CanvasSize")
                                    Button(id: mi_ft, label: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.begin_free_transform")
                                    Button(id: mi_rot90, label: tr! { "zh-Hans" => "顺时针 90°", "zh-Hant" => "順時針 90°", "en" => "Rotate 90° CW", "ja" => "時計回りに 90°", "ko" => "시계 방향 90°" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.rotate_canvas_90_cw")
                                    Button(id: mi_fliph, label: tr! { "zh-Hans" => "水平翻转", "zh-Hant" => "水平翻轉", "en" => "Flip Horizontal", "ja" => "左右反転", "ko" => "가로 뒤집기" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.flip_canvas_horizontal")
                                    Button(id: mi_flipv, label: tr! { "zh-Hans" => "垂直翻转", "zh-Hant" => "垂直翻轉", "en" => "Flip Vertical", "ja" => "上下反転", "ko" => "세로 뒤집기" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.flip_canvas_vertical")
                                }
                            }

                            Section(title: tr! { "zh-Hans" => "文件与导出", "zh-Hant" => "檔案與匯出", "en" => "File & Export", "ja" => "ファイル・書き出し", "ko" => "파일 및 내보내기" }) {
                                Flow(gap: 6) {
                                    Button(id: mi_save, label: tr! { "zh-Hans" => "保存工程", "zh-Hant" => "儲存專案", "en" => "Save Project", "ja" => "プロジェクトを保存", "ko" => "프로젝트 저장" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.save_project")
                                    Button(id: mi_export, label: tr! { "zh-Hans" => "导出图像…", "zh-Hant" => "匯出圖像…", "en" => "Export Image…", "ja" => "画像を書き出し…", "ko" => "이미지 내보내기…" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.open_dialog:Export")
                                    Button(id: mi_export_psd, label: tr! { "zh-Hans" => "导出 PSD", "zh-Hant" => "匯出 PSD", "en" => "Export PSD", "ja" => "PSD 書き出し", "ko" => "PSD 내보내기" }, variant: sharp_btn) => draft.action_menu_cmd_id.set("misarin.export_psd")
                                }
                            }
                        }
                    }

                    Divider

                    Row(gap: 8, align: center) {
                        TextInput(
                            id: iami_cmd_id,
                            label: tr! { "zh-Hans" => "命令 ID", "zh-Hant" => "命令 ID", "en" => "Command ID", "ja" => "コマンド ID", "ko" => "명령 ID" },
                            value: draft.action_menu_cmd_id,
                            prompt: tr! { "zh-Hans" => "misarin.add_layer", "zh-Hant" => "misarin.add_layer", "en" => "misarin.add_layer", "ja" => "misarin.add_layer", "ko" => "misarin.add_layer" },
                        )
                        TextInput(
                            id: iami_label,
                            label: tr! { "zh-Hans" => "显示名称", "zh-Hant" => "顯示名稱", "en" => "Label", "ja" => "表示名", "ko" => "표시 이름" },
                            value: draft.action_menu_label,
                            prompt: tr! { "zh-Hans" => "可选", "zh-Hant" => "可選", "en" => "Optional", "ja" => "任意", "ko" => "선택 사항" },
                        )
                    }

                    Divider
                    Row(gap: 8, align: center) {
                        Spacer
                        Button(
                            id: iami_cancel,
                            label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: iami_ok,
                            label: tr! { "zh-Hans" => "插入", "zh-Hant" => "插入", "en" => "Insert", "ja" => "挿入", "ko" => "삽입" },
                            prominence: prominent,
                            default_focus: true,
                            enabled: draft.action_menu_cmd_id != "",
                            variant: sharp_primary,
                        ) => app.insert_action_menu_item(draft.action_menu_cmd_id, draft.action_menu_label)
                    }
                }
            }
        } => app.close_dialog()
    }
}

/// 7. Insert Script (`bern.cli`) modal.
#[component]
pub fn insert_action_script_modal(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Modal(width: 500, height: 400, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 12, padding: 16) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "插入脚本（bern.cli）",
                            "zh-Hant" => "插入指令碼（bern.cli）",
                            "en" => "Insert Script (bern.cli)",
                            "ja" => "スクリプトを挿入 (bern.cli)",
                            "ko" => "스크립트 삽입 (bern.cli)"
                        },
                        style: headline,
                    )
                    Divider

                    TextInput(
                        id: iasc_title,
                        label: tr! { "zh-Hans" => "标题", "zh-Hant" => "標題", "en" => "Title", "ja" => "タイトル", "ko" => "제목" },
                        value: draft.action_script_title,
                        prompt: tr! { "zh-Hans" => "脚本步骤名称", "zh-Hant" => "指令碼步驟名稱", "en" => "Script step title", "ja" => "スクリプト手順名", "ko" => "스크립트 단계 제목" },
                    )

                    TextInput(
                        id: iasc_code,
                        label: tr! { "zh-Hans" => "代码", "zh-Hant" => "程式碼", "en" => "Code", "ja" => "コード", "ko" => "코드" },
                        value: draft.action_script_code,
                        kind: multiline,
                        prompt: tr! {
                            "zh-Hans" => "await bern.cli(\"misarin.duplicate_layer\", {{}});",
                            "zh-Hant" => "await bern.cli(\"misarin.duplicate_layer\", {{}});",
                            "en" => "await bern.cli(\"misarin.duplicate_layer\", {{}});",
                            "ja" => "await bern.cli(\"misarin.duplicate_layer\", {{}});",
                            "ko" => "await bern.cli(\"misarin.duplicate_layer\", {{}});"
                        },
                    )

                    Divider
                    Row(gap: 8, align: center) {
                        Spacer
                        Button(
                            id: iasc_cancel,
                            label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: iasc_ok,
                            label: tr! { "zh-Hans" => "插入", "zh-Hant" => "插入", "en" => "Insert", "ja" => "挿入", "ko" => "삽입" },
                            prominence: prominent,
                            default_focus: true,
                            enabled: draft.action_script_code != "",
                            variant: sharp_primary,
                        ) => app.insert_action_script(draft.action_script_title, draft.action_script_code)
                    }
                }
            }
        } => app.close_dialog()
    }
}

/// 8. Runtime Action Stop Prompt modal (pauses playback until Stop or Continue).
#[component]
pub fn action_stop_prompt_modal(app: misarin::Client) -> impl View {
    ui! {
        Modal(width: 400, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 12, padding: 16) {
                    Text(
                        content: app.actions.stop_prompt.action_name,
                        style: headline,
                    )
                    Divider
                    Text(
                        content: app.actions.stop_prompt.message,
                        style: body,
                    )
                    Divider
                    Row(gap: 8, align: center) {
                        Spacer
                        Button(
                            id: asp_stop,
                            label: tr! { "zh-Hans" => "停止", "zh-Hant" => "停止", "en" => "Stop", "ja" => "中止", "ko" => "정지" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.abort_action_at_stop()
                        if app.actions.stop_prompt.allow_continue {
                            Button(
                                id: asp_continue,
                                label: tr! { "zh-Hans" => "继续", "zh-Hant" => "繼續", "en" => "Continue", "ja" => "続行", "ko" => "계속" },
                                prominence: prominent,
                                default_focus: true,
                                variant: sharp_primary,
                            ) => app.continue_action_after_stop()
                        }
                    }
                }
            }
        } => app.abort_action_at_stop()
    }
}

/// 9. Photoshop-style Batch modal (`File > Automate > Batch…`).
#[component]
pub fn batch_process_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 760, height: 560, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 10, padding: 16) {
                    Watch(value: app.actions.selected_set_id) => draft.batch_set_id.set(app.actions.selected_set_id)
                    Watch(value: app.actions.selected_action_id) => draft.batch_action_id.set(app.actions.selected_action_id)
                    if let Some(src) = draft.batch_source_folder {
                        Watch(value: src.url) => draft.batch_source_folder_path.set(src.url)
                    }
                    if let Some(dst) = draft.batch_dest_folder {
                        Watch(value: dst.url) => draft.batch_dest_folder_path.set(dst.url)
                    }

                    Text(
                        content: tr! {
                            "zh-Hans" => "批处理",
                            "zh-Hant" => "批次處理",
                            "en" => "Batch",
                            "ja" => "バッチ",
                            "ko" => "일괄 처리"
                        },
                        style: headline,
                    )
                    Divider

                    ScrollView {
                        Column(gap: 10) {
                            Adaptive(id: batch_form_layout) {
                                Layout(size: expanded) {
                                    batch_process_two_column_body(app: app)
                                }
                                Layout(size: medium) {
                                    batch_process_two_column_body(app: app)
                                }
                                Layout(size: compact) {
                                    batch_process_compact_body(app: app)
                                }
                            }

                            Divider

                            // Errors section + live runtime progress / completion report
                            Switch(
                                id: bp_stop_err,
                                label: tr! { "zh-Hans" => "出错时停止", "zh-Hant" => "出錯時停止", "en" => "Stop For Errors", "ja" => "エラー時に中止", "ko" => "오류 시 정지" },
                                value: draft.batch_stop_on_error,
                                style: checkbox,
                            )

                            if app.actions.batch.running {
                                Column(gap: 4) {
                                    Progress(
                                        style: bar,
                                        label: tr! { "zh-Hans" => "批处理进度", "zh-Hant" => "批次處理進度", "en" => "Batch Progress", "ja" => "バッチ進行状況", "ko" => "일괄 처리 진행률" },
                                    )
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "{done}/{total} · {file}",
                                            "zh-Hant" => "{done}/{total} · {file}",
                                            "en" => "{done}/{total} · {file}",
                                            "ja" => "{done}/{total} · {file}",
                                            "ko" => "{done}/{total} · {file}";
                                            done: app.actions.batch.processed_files,
                                            total: app.actions.batch.total_files,
                                            file: app.actions.batch.current_file
                                        },
                                        style: code,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            } else if app.actions.batch.last_error != "" {
                                Text(
                                    content: app.actions.batch.last_error,
                                    style: caption,
                                    color: status.error,
                                )
                            } else if app.actions.batch.last_report != "" {
                                Text(
                                    content: app.actions.batch.last_report,
                                    style: caption,
                                    color: status.success,
                                )
                            }
                        }
                    }

                    Divider
                    Row(gap: 8, align: center) {
                        Spacer
                        if app.actions.batch.running {
                            Button(
                                id: bp_cancel_run,
                                label: tr! { "zh-Hans" => "取消批处理", "zh-Hant" => "取消批次處理", "en" => "Cancel Batch", "ja" => "バッチを中止", "ko" => "일괄 처리 취소" },
                                role: destructive,
                                variant: sharp_btn,
                            ) => app.cancel_batch_action()
                        } else {
                            Button(
                                id: bp_close,
                                label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                                role: cancel,
                                variant: sharp_btn,
                            ) => app.close_dialog()
                            Button(
                                id: bp_run,
                                label: tr! { "zh-Hans" => "运行批处理", "zh-Hant" => "執行批次處理", "en" => "Run Batch", "ja" => "実行", "ko" => "실행" },
                                prominence: prominent,
                                default_focus: true,
                                enabled: draft.batch_action_id != "",
                                variant: sharp_primary,
                            ) => app.run_batch_action(
                                draft.batch_set_id,
                                draft.batch_action_id,
                                draft.batch_source_kind,
                                draft.batch_source_folder_path,
                                draft.batch_include_subfolders,
                                draft.batch_dest_kind,
                                draft.batch_dest_folder_path,
                                draft.batch_export_format,
                                draft.batch_prefix,
                                draft.batch_suffix,
                                draft.batch_stop_on_error,
                            )
                        }
                    }
                }
            }
        } => app.close_dialog()
    }
}

/// Desktop / tablet compact 2-column body for Batch modal:
/// Top row: Set | Action; Bottom row: Source | Destination.
#[component]
pub fn batch_process_two_column_body(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 10) {
            Text(
                content: tr! { "zh-Hans" => "播放", "zh-Hant" => "播放", "en" => "Play", "ja" => "再生", "ko" => "재생" },
                style: caption,
                bold: true,
            )
            Row(gap: 16, align: top) {
                Column(gap: 6, width: 336) {
                    Picker(
                        id: bp_set,
                        label: tr! { "zh-Hans" => "组", "zh-Hant" => "組", "en" => "Set", "ja" => "セット", "ko" => "세트" },
                        value: draft.batch_set_id,
                        items: app.actions.sets,
                        key: id,
                        item_label: name,
                    )
                }
                Column(gap: 6, width: 336) {
                    ForEach(items: app.actions.sets, key: id) |set| {
                        if set.id == draft.batch_set_id {
                            Picker(
                                id: bp_action,
                                label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Action", "ja" => "アクション", "ko" => "액션" },
                                value: draft.batch_action_id,
                                items: set.actions,
                                key: id,
                                item_label: name,
                            )
                        }
                    }
                }
            }

            Divider

            Row(gap: 16, align: top) {
                Column(gap: 8, width: 336) {
                    batch_source_fields()
                }
                Column(gap: 8, width: 336) {
                    batch_destination_fields()
                }
            }
        }
    }
}

/// Compact phone single-column body for Batch modal (scrolls vertically).
#[component]
pub fn batch_process_compact_body(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 12) {
            Column(gap: 8) {
                Text(
                    content: tr! { "zh-Hans" => "播放", "zh-Hant" => "播放", "en" => "Play", "ja" => "再生", "ko" => "재생" },
                    style: caption,
                    bold: true,
                )
                Picker(
                    id: bp_set,
                    label: tr! { "zh-Hans" => "组", "zh-Hant" => "組", "en" => "Set", "ja" => "セット", "ko" => "세트" },
                    value: draft.batch_set_id,
                    items: app.actions.sets,
                    key: id,
                    item_label: name,
                )
                ForEach(items: app.actions.sets, key: id) |set| {
                    if set.id == draft.batch_set_id {
                        Picker(
                            id: bp_action,
                            label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Action", "ja" => "アクション", "ko" => "액션" },
                            value: draft.batch_action_id,
                            items: set.actions,
                            key: id,
                            item_label: name,
                        )
                    }
                }
            }
            Divider
            batch_source_fields()
            Divider
            batch_destination_fields()
        }
    }
}

/// Shared Source fields for Batch modal.
#[component]
pub fn batch_source_fields(#[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8) {
            Text(
                content: tr! { "zh-Hans" => "源", "zh-Hant" => "來源", "en" => "Source", "ja" => "ソース", "ko" => "소스" },
                style: caption,
                bold: true,
            )
            Picker(
                id: bp_src_kind,
                label: tr! { "zh-Hans" => "来源", "zh-Hant" => "來源", "en" => "Source", "ja" => "ソース", "ko" => "소스" },
                value: draft.batch_source_kind,
                style: segmented,
                label_hidden: true,
            )
            if draft.batch_source_kind == BatchSourceKind::Folder {
                Row(gap: 8, align: center) {
                    Button(
                        id: bp_pick_src,
                        label: tr! { "zh-Hans" => "选择文件夹…", "zh-Hant" => "選擇資料夾…", "en" => "Choose Folder…", "ja" => "フォルダーを選択…", "ko" => "폴더 선택…" },
                        pick: draft.batch_source_folder,
                        files: "folder",
                        variant: sharp_btn,
                    ) => draft.pick_trigger.toggle()
                    if draft.batch_source_folder_path != "" {
                        Text(content: draft.batch_source_folder_path, style: code, emphasis: secondary, lines: 1)
                    }
                    Spacer
                }
                Switch(
                    id: bp_subfolders,
                    label: tr! { "zh-Hans" => "包含所有子文件夹", "zh-Hant" => "包含所有子資料夾", "en" => "Include All Subfolders", "ja" => "すべてのサブフォルダーを含む", "ko" => "모든 하위 폴더 포함" },
                    value: draft.batch_include_subfolders,
                    style: checkbox,
                )
            }
        }
    }
}

/// Shared Destination fields for Batch modal.
#[component]
pub fn batch_destination_fields(#[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8) {
            Text(
                content: tr! { "zh-Hans" => "目标", "zh-Hant" => "目標", "en" => "Destination", "ja" => "実行後", "ko" => "대상" },
                style: caption,
                bold: true,
            )
            Picker(
                id: bp_dest_kind,
                label: tr! { "zh-Hans" => "目标", "zh-Hant" => "目標", "en" => "Destination", "ja" => "実行後", "ko" => "대상" },
                value: draft.batch_dest_kind,
                style: segmented,
                label_hidden: true,
            )
            if draft.batch_dest_kind == BatchDestinationKind::Folder {
                Row(gap: 8, align: center) {
                    Button(
                        id: bp_pick_dest,
                        label: tr! { "zh-Hans" => "选择输出文件夹…", "zh-Hant" => "選擇輸出資料夾…", "en" => "Choose Folder…", "ja" => "保存先を選択…", "ko" => "출력 폴더 선택…" },
                        pick: draft.batch_dest_folder,
                        files: "folder",
                        variant: sharp_btn,
                    ) => draft.pick_trigger.toggle()
                    if draft.batch_dest_folder_path != "" {
                        Text(content: draft.batch_dest_folder_path, style: code, emphasis: secondary, lines: 1)
                    }
                    Spacer
                }
                Picker(
                    id: bp_fmt,
                    label: tr! { "zh-Hans" => "格式", "zh-Hant" => "格式", "en" => "Format", "ja" => "形式", "ko" => "형식" },
                    value: draft.batch_export_format,
                )
                Row(gap: 8, align: center) {
                    TextInput(
                        id: bp_prefix,
                        label: tr! { "zh-Hans" => "前缀", "zh-Hant" => "前綴", "en" => "Prefix", "ja" => "接頭辞", "ko" => "접두사" },
                        value: draft.batch_prefix,
                    )
                    TextInput(
                        id: bp_suffix,
                        label: tr! { "zh-Hans" => "后缀", "zh-Hant" => "後綴", "en" => "Suffix", "ja" => "接尾辞", "ko" => "접미사" },
                        value: draft.batch_suffix,
                    )
                }
            }
        }
    }
}
