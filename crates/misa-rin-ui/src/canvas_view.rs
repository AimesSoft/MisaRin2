//! Central native painting canvas surface (`NativeView` contract) and
//! conditional canvas overlays (free transform bar, real-time filter bar,
//! manga text overlay bar, performance telemetry HUD, quick brush wheel).

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CanvasTool, DialogKind};

/// Central drawing canvas stage combining the co-located platform-native GPU
/// `canvas_surface` view with contextual HUD strips that appear only when active.
#[component]
pub fn canvas_stage(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(align: top) {
            NativeView(
                id: canvas_surface,
                label: tr! {
                    "zh-Hans" => "绘画画布",
                    "zh-Hant" => "繪畫畫布",
                    "en" => "Drawing Canvas",
                    "ja" => "描画キャンバス",
                    "ko" => "드로잉 캔버스"
                },
                swiftui: "native/canvas.swiftui.swift",
                winui3: "native/canvas.winui3.cpp",
                compose: "native/canvas.compose.kt",
                gtk: "native/canvas.gtk.rs",
            ) {
                NativeValue(name: canvas_width, value: app.canvas_width)
                NativeValue(name: canvas_height, value: app.canvas_height)
                NativeValue(name: zoom, value: app.view.zoom)
                NativeValue(name: rotation_deg, value: app.view.rotation_deg)
                NativeValue(name: revision, value: app.perf.canvas_revision)
                NativeValue(name: show_pixel_grid, value: app.view.pixel_grid_visible)
                NativeValue(name: monochrome_preview, value: app.view.black_white_preview)
                NativeValue(name: mirror_preview, value: app.view.mirror_preview)
                NativeValue(name: touch_drawing_enabled, value: app.tools.touch_drawing_enabled)
                NativeValue(name: stylus_pressure_enabled, value: app.tools.stylus_pressure_enabled)
                NativeValue(name: dark_brightness, value: app.preferences.dark_brightness)

                NativeAction(
                    id: undo,
                    label: tr! {
                        "zh-Hans" => "撤销",
                        "zh-Hant" => "還原",
                        "en" => "Undo",
                        "ja" => "取り消す",
                        "ko" => "실행 취소"
                    },
                    enabled: app.can_undo,
                ) => app.undo()
                NativeAction(
                    id: redo,
                    label: tr! {
                        "zh-Hans" => "重做",
                        "zh-Hant" => "重做",
                        "en" => "Redo",
                        "ja" => "やり直す",
                        "ko" => "다시 실행"
                    },
                    enabled: app.can_redo,
                ) => app.redo()
                NativeAction(
                    id: reset_view,
                    label: tr! {
                        "zh-Hans" => "复位视图",
                        "zh-Hant" => "重設檢視",
                        "en" => "Reset View",
                        "ja" => "表示をリセット",
                        "ko" => "보기 초기화"
                    },
                ) => app.reset_view()

                Fallback {
                    Column(gap: 12, padding: 20, align: center) {
                        Image(
                            source: app.view.navigator_thumbnail_url,
                            width: 320,
                            height: 240,
                            fit: contain,
                            label: tr! {
                                "zh-Hans" => "画布预览",
                                "zh-Hant" => "畫布預覽",
                                "en" => "Canvas Preview",
                                "ja" => "キャンバスプレビュー",
                                "ko" => "캔버스 미리보기"
                            },
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "{w} × {h} px · {z}×",
                                "zh-Hant" => "{w} × {h} px · {z}×",
                                "en" => "{w} × {h} px · {z}×",
                                "ja" => "{w} × {h} px · {z}×",
                                "ko" => "{w} × {h} px · {z}×";
                                w: app.canvas_width,
                                h: app.canvas_height,
                                z: app.view.zoom
                            },
                            style: code,
                            emphasis: secondary,
                        )
                        Row(gap: 8, align: center) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "撤销",
                                    "zh-Hant" => "還原",
                                    "en" => "Undo",
                                    "ja" => "取り消す",
                                    "ko" => "실행 취소"
                                },
                                keys: "cmd+z",
                                detail: tr! {
                                    "zh-Hans" => "回退上一步画布绘制、变换或图层修改操作，支持多步连续撤销。",
                                    "zh-Hant" => "回退上一步畫布繪製、變形或圖層修改操作，支援多步連續還原。",
                                    "en" => "Revert the most recent stroke, transform, or layer edit in history.",
                                    "ja" => "直前の描画・変形・レイヤー変更を履歴に沿って一段階戻します。",
                                    "ko" => "방금 실행한 그리기, 변형 또는 레이어 수정 작업을 이전 단계로 되돌립니다."
                                },
                            ) {
                                Button(
                                    id: fallback_undo,
                                    label: tr! {
                                        "zh-Hans" => "撤销",
                                        "zh-Hant" => "還原",
                                        "en" => "Undo",
                                        "ja" => "取り消す",
                                        "ko" => "실행 취소"
                                    },
                                    enabled: app.can_undo,
                                ) => app.undo()
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "重做",
                                    "zh-Hant" => "重做",
                                    "en" => "Redo",
                                    "ja" => "やり直す",
                                    "ko" => "다시 실행"
                                },
                                keys: "cmd+shift+z",
                                detail: tr! {
                                    "zh-Hans" => "恢复刚刚撤销的绘制或编辑步骤，重新应用历史记录中的改动。",
                                    "zh-Hant" => "恢復剛剛還原的繪製或編輯步驟，重新套用歷史記錄中的改動。",
                                    "en" => "Reapply the most recently undone drawing or editing action.",
                                    "ja" => "直前に取り消した描画や編集操作を履歴から再び適用します。",
                                    "ko" => "방금 취소한 그리기 또는 편집 단계를 기록에서 다시 적용합니다."
                                },
                            ) {
                                Button(
                                    id: fallback_redo,
                                    label: tr! {
                                        "zh-Hans" => "重做",
                                        "zh-Hant" => "重做",
                                        "en" => "Redo",
                                        "ja" => "やり直す",
                                        "ko" => "다시 실행"
                                    },
                                    enabled: app.can_redo,
                                ) => app.redo()
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "复位视图",
                                    "zh-Hant" => "重設檢視",
                                    "en" => "Reset View",
                                    "ja" => "表示をリセット",
                                    "ko" => "보기 초기화"
                                },
                                keys: "cmd+0",
                                detail: tr! {
                                    "zh-Hans" => "将画布缩放、旋转与偏移恢复为适应窗口的默认视角。",
                                    "zh-Hant" => "將畫布縮放、旋轉與偏移恢復為符合視窗的預設視角。",
                                    "en" => "Restore canvas zoom, rotation, and pan to the default fit-to-window view.",
                                    "ja" => "拡大率・回転・位置をウィンドウに収まる初期状態へ戻します。",
                                    "ko" => "캔버스 확대, 회전 및 위치를 창에 맞는 기본 시점으로 되돌립니다."
                                },
                            ) {
                                Button(
                                    id: fallback_reset_view,
                                    label: tr! {
                                        "zh-Hans" => "复位视图",
                                        "zh-Hant" => "重設檢視",
                                        "en" => "Reset View",
                                        "ja" => "表示をリセット",
                                        "ko" => "보기 초기화"
                                    },
                                ) => app.reset_view()
                            }
                        }
                    }
                }
            }

            // Contextual floating overlays inside the canvas stage
            Column(gap: 6, padding: 8) {
                // 1. Performance & stroke latency telemetry HUD
                if app.perf.enabled {
                    Stack(variant: hud_panel) {
                        Row(gap: 12, padding_x: 10, padding_y: 4, align: center) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "FPS {fps} · CPU {cpu}% · 延迟 {lat} ms · Rev {rev}",
                                    "zh-Hant" => "FPS {fps} · CPU {cpu}% · 延遲 {lat} ms · Rev {rev}",
                                    "en" => "FPS {fps} · CPU {cpu}% · Latency {lat} ms · Rev {rev}",
                                    "ja" => "FPS {fps} · CPU {cpu}% · 遅延 {lat} ms · Rev {rev}",
                                    "ko" => "FPS {fps} · CPU {cpu}% · 지연 {lat} ms · Rev {rev}";
                                    fps: app.perf.fps,
                                    cpu: app.perf.cpu_percent,
                                    lat: app.perf.stroke_latency_ms,
                                    rev: app.perf.canvas_revision
                                },
                                style: code,
                            )
                            Spacer
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "关闭性能监控浮层",
                                    "zh-Hant" => "關閉效能監控浮層",
                                    "en" => "Close Performance HUD",
                                    "ja" => "パフォーマンス表示を閉じる",
                                    "ko" => "성능 오버레이 닫기"
                                },
                                detail: tr! {
                                    "zh-Hans" => "隐藏画布顶部的帧率、CPU 占用与笔触延迟实时统计条。",
                                    "zh-Hant" => "隱藏畫布頂部的幀率、CPU 佔用與筆觸延遲即時統計列。",
                                    "en" => "Hide the live FPS, CPU usage, and stroke latency overlay strip on the canvas.",
                                    "ja" => "キャンバス上部の FPS・CPU 使用率・ストローク遅延の計測バーを非表示にします。",
                                    "ko" => "캔버스 상단의 실시간 FPS, CPU 사용률 및 브러시 지연 표시줄을 숨깁니다."
                                },
                            ) {
                                IconButton(
                                    id: hud_close_perf,
                                    icon: "xmark",
                                    font_size: 11,
                                    prominence: plain,
                                    label: tr! {
                                        "zh-Hans" => "关闭性能浮层",
                                        "zh-Hant" => "關閉效能浮層",
                                        "en" => "Close Performance HUD",
                                        "ja" => "パフォーマンス表示を閉じる",
                                        "ko" => "성능 오버레이 닫기"
                                    },
                                ) => app.set_perf_overlay(false)
                            }
                        }
                    }
                }

                // 2. 10-handle Free Transform bar (Cmd/Ctrl+T)
                if app.free_transform.active {
                    free_transform_bar(app: app)
                }

                // 3. Real-time Filter Preview strip
                if app.filter_session.active {
                    Stack(variant: hud_panel) {
                        Row(gap: 10, padding_x: 10, padding_y: 6, align: center) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "滤镜预览：{kind}",
                                    "zh-Hant" => "濾鏡預覽：{kind}",
                                    "en" => "Filter Preview: {kind}",
                                    "ja" => "フィルタープレビュー：{kind}",
                                    "ko" => "필터 미리보기: {kind}";
                                    kind: app.filter_session.kind
                                },
                                style: caption,
                                bold: true,
                            )
                            Spacer
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "调节滤镜参数",
                                    "zh-Hant" => "調節濾鏡參數",
                                    "en" => "Adjust Filter Parameters",
                                    "ja" => "フィルターパラメータを調整",
                                    "ko" => "필터 매개변수 조정"
                                },
                                detail: tr! {
                                    "zh-Hans" => "重新打开当前滤镜的参数对话框，微调强度、半径或色彩数值。",
                                    "zh-Hant" => "重新開啟目前濾鏡的參數對話方塊，微調強度、半徑或色彩數值。",
                                    "en" => "Reopen the active filter dialog to fine-tune strength, radius, or color values.",
                                    "ja" => "現在のフィルター設定ダイアログを再度開き、強度・半径・色調を微調整します。",
                                    "ko" => "현재 필터 설정 창을 다시 열어 강도, 반경 또는 색상 값을 미세 조정합니다."
                                },
                            ) {
                                Button(
                                    id: filter_hud_open,
                                    label: tr! {
                                        "zh-Hans" => "参数",
                                        "zh-Hant" => "參數",
                                        "en" => "Parameters",
                                        "ja" => "パラメータ",
                                        "ko" => "매개변수"
                                    },
                                    variant: sharp_btn,
                                ) => app.open_dialog(DialogKind::Filter)
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "取消滤镜",
                                    "zh-Hant" => "取消濾鏡",
                                    "en" => "Cancel Filter",
                                    "ja" => "フィルターをキャンセル",
                                    "ko" => "필터 취소"
                                },
                                keys: "escape",
                                detail: tr! {
                                    "zh-Hans" => "放弃本次滤镜预览效果，将当前图层恢复为滤镜应用前的像素状态。",
                                    "zh-Hant" => "放棄本次濾鏡預覽效果，將目前圖層恢復為濾鏡套用前的像素狀態。",
                                    "en" => "Discard the live filter preview and restore the active layer to its original pixels.",
                                    "ja" => "プレビューを破棄し、適用前の元のレイヤー状態へ戻します。",
                                    "ko" => "현재 필터 미리보기를 취소하고 적용 전 원래 픽셀 상태로 되돌립니다."
                                },
                            ) {
                                Button(
                                    id: filter_hud_cancel,
                                    label: tr! {
                                        "zh-Hans" => "取消",
                                        "zh-Hant" => "取消",
                                        "en" => "Cancel",
                                        "ja" => "キャンセル",
                                        "ko" => "취소"
                                    },
                                    role: cancel,
                                    variant: sharp_btn,
                                ) => app.cancel_filter()
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "应用滤镜",
                                    "zh-Hant" => "套用濾鏡",
                                    "en" => "Apply Filter",
                                    "ja" => "フィルターを適用",
                                    "ko" => "필터 적용"
                                },
                                detail: tr! {
                                    "zh-Hans" => "将当前实时预览的滤镜效果正式写入当前图层像素并记入历史记录。",
                                    "zh-Hant" => "將目前即時預覽的濾鏡效果正式寫入目前圖層像素並記入歷史記錄。",
                                    "en" => "Commit the live filter preview directly to the active layer and record an undo step.",
                                    "ja" => "現在のプレビュー結果をアクティブレイヤーへ確定書き込みし、履歴へ記録します。",
                                    "ko" => "실시간 미리보기 결과를 현재 레이어 픽셀에 확정 적용하고 작업 기록에 저장합니다."
                                },
                            ) {
                                Button(
                                    id: filter_hud_apply,
                                    label: tr! {
                                        "zh-Hans" => "应用",
                                        "zh-Hant" => "套用",
                                        "en" => "Apply",
                                        "ja" => "適用",
                                        "ko" => "적용"
                                    },
                                    prominence: prominent,
                                    variant: sharp_primary,
                                ) => app.commit_filter()
                            }
                        }
                    }
                }

                // 4. Manga Horizontal / Vertical Text Tool lightweight WYSIWYG session strip
                if app.tools.active_tool == CanvasTool::Text && app.text_tool.session_active {
                    text_tool_overlay_bar(app: app)
                }

                // 5. Quick Brush Wheel (Cmd/Ctrl long-press)
                if app.panels.brush_wheel_open {
                    quick_brush_wheel(app: app)
                }
            }
        }
    }
}

#[component]
pub fn free_transform_bar(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 8, padding_x: 10, padding_y: 6, align: center) {
            Text(
                content: tr! {
                    "zh-Hans" => "自由变换",
                    "zh-Hant" => "自由變形",
                    "en" => "Free Transform",
                    "ja" => "自由変形",
                    "ko" => "자유 변형"
                },
                style: caption,
                bold: true,
            )
            Tooltip(
                content: tr! {
                    "zh-Hans" => "水平偏移 (X)",
                    "zh-Hant" => "水平偏移 (X)",
                    "en" => "Horizontal Offset (X)",
                    "ja" => "水平オフセット (X)",
                    "ko" => "가로 이동 (X)"
                },
                detail: tr! {
                    "zh-Hans" => "输入精确像素值沿水平方向平移变换内容，正值向右、负值向左。",
                    "zh-Hant" => "輸入精確像素值沿水平方向平移變形內容，正值向右、負值向左。",
                    "en" => "Shift the transform horizontally in exact pixels (positive moves right, negative moves left).",
                    "ja" => "変形対象を水平方向へピクセル単位で移動します（正で右、負で左）。",
                    "ko" => "변형 대상을 가로 방향으로 픽셀 단위 이동합니다(양수는 오른쪽, 음수는 왼쪽)."
                },
            ) {
                NumberInput(
                    id: ft_tx,
                    label: tr! { "zh-Hans" => "X", "zh-Hant" => "X", "en" => "X", "ja" => "X", "ko" => "X" },
                    current: app.free_transform.translate_x,
                    min: -16000,
                    max: 16000,
                    step: 1,
                    precision: 1,
                ) => app.update_free_transform(
                    app.free_transform.translate_x,
                    app.free_transform.translate_y,
                    app.free_transform.scale_x,
                    app.free_transform.scale_y,
                    app.free_transform.rotation_deg,
                )
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "垂直偏移 (Y)",
                    "zh-Hant" => "垂直偏移 (Y)",
                    "en" => "Vertical Offset (Y)",
                    "ja" => "垂直オフセット (Y)",
                    "ko" => "세로 이동 (Y)"
                },
                detail: tr! {
                    "zh-Hans" => "输入精确像素值沿垂直方向平移变换内容，正值向下、负值向上。",
                    "zh-Hant" => "輸入精確像素值沿垂直方向平移變形內容，正值向下、負值向上。",
                    "en" => "Shift the transform vertically in exact pixels (positive moves down, negative moves up).",
                    "ja" => "変形対象を垂直方向へピクセル単位で移動します（正で下、負で上）。",
                    "ko" => "변형 대상을 세로 방향으로 픽셀 단위 이동합니다(양수는 아래, 음수는 위)."
                },
            ) {
                NumberInput(
                    id: ft_ty,
                    label: tr! { "zh-Hans" => "Y", "zh-Hant" => "Y", "en" => "Y", "ja" => "Y", "ko" => "Y" },
                    current: app.free_transform.translate_y,
                    min: -16000,
                    max: 16000,
                    step: 1,
                    precision: 1,
                ) => app.update_free_transform(
                    app.free_transform.translate_x,
                    app.free_transform.translate_y,
                    app.free_transform.scale_x,
                    app.free_transform.scale_y,
                    app.free_transform.rotation_deg,
                )
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "宽度缩放倍率",
                    "zh-Hant" => "寬度縮放倍率",
                    "en" => "Width Scale Factor",
                    "ja" => "幅の拡大倍率",
                    "ko" => "가로 배율"
                },
                detail: tr! {
                    "zh-Hans" => "设置水平方向的缩放倍数，1.00 为原始宽度，可拉宽或压缩画面。",
                    "zh-Hant" => "設定水平方向的縮放倍數，1.00 為原始寬度，可拉寬或壓縮畫面。",
                    "en" => "Set horizontal scaling multiplier where 1.00 preserves original width.",
                    "ja" => "水平方向の拡大・縮小倍率を指定します（1.00 が元の幅です）。",
                    "ko" => "가로 방향 확대/축소 배율을 설정합니다(1.00이 원본 너비)."
                },
            ) {
                NumberInput(
                    id: ft_sx,
                    label: tr! { "zh-Hans" => "宽倍率", "zh-Hant" => "寬倍率", "en" => "Scale X", "ja" => "幅倍率", "ko" => "가로 배율" },
                    current: app.free_transform.scale_x,
                    min: 0.02,
                    max: 64,
                    step: 0.05,
                    precision: 2,
                ) => app.update_free_transform(
                    app.free_transform.translate_x,
                    app.free_transform.translate_y,
                    app.free_transform.scale_x,
                    app.free_transform.scale_y,
                    app.free_transform.rotation_deg,
                )
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "高度缩放倍率",
                    "zh-Hant" => "高度縮放倍率",
                    "en" => "Height Scale Factor",
                    "ja" => "高さの拡大倍率",
                    "ko" => "세로 배율"
                },
                detail: tr! {
                    "zh-Hans" => "设置垂直方向的缩放倍数，1.00 为原始高度，可拉高或压扁画面。",
                    "zh-Hant" => "設定垂直方向的縮放倍數，1.00 為原始高度，可拉高或壓扁畫面。",
                    "en" => "Set vertical scaling multiplier where 1.00 preserves original height.",
                    "ja" => "垂直方向の拡大・縮小倍率を指定します（1.00 が元の高さです）。",
                    "ko" => "세로 방향 확대/축소 배율을 설정합니다(1.00이 원본 높이)."
                },
            ) {
                NumberInput(
                    id: ft_sy,
                    label: tr! { "zh-Hans" => "高倍率", "zh-Hant" => "高倍率", "en" => "Scale Y", "ja" => "高倍率", "ko" => "세로 배율" },
                    current: app.free_transform.scale_y,
                    min: 0.02,
                    max: 64,
                    step: 0.05,
                    precision: 2,
                ) => app.update_free_transform(
                    app.free_transform.translate_x,
                    app.free_transform.translate_y,
                    app.free_transform.scale_x,
                    app.free_transform.scale_y,
                    app.free_transform.rotation_deg,
                )
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "旋转角度 (°)",
                    "zh-Hant" => "旋轉角度 (°)",
                    "en" => "Rotation Angle (°)",
                    "ja" => "回転角度 (°)",
                    "ko" => "회전 각도 (°)"
                },
                detail: tr! {
                    "zh-Hans" => "在 -180° 至 180° 间输入旋转度数，精确倾斜或旋转当前变换内容。",
                    "zh-Hant" => "在 -180° 至 180° 間輸入旋轉度數，精確傾斜或旋轉目前變形內容。",
                    "en" => "Enter a rotation angle from -180° to 180° to precisely rotate the selection or layer.",
                    "ja" => "-180°〜180° の範囲で角度を入力し、変形対象を正確に回転させます。",
                    "ko" => "-180°에서 180° 사이 각도를 입력해 변형 대상을 정밀하게 회전합니다."
                },
            ) {
                NumberInput(
                    id: ft_rot,
                    label: tr! { "zh-Hans" => "旋转°", "zh-Hant" => "旋轉°", "en" => "Rot°", "ja" => "回転°", "ko" => "회전°" },
                    current: app.free_transform.rotation_deg,
                    min: -180,
                    max: 180,
                    step: 1,
                    precision: 1,
                ) => app.update_free_transform(
                    app.free_transform.translate_x,
                    app.free_transform.translate_y,
                    app.free_transform.scale_x,
                    app.free_transform.scale_y,
                    app.free_transform.rotation_deg,
                )
            }
            Spacer
            Tooltip(
                content: tr! {
                    "zh-Hans" => "复位变换参数",
                    "zh-Hant" => "重設變形參數",
                    "en" => "Reset Transform",
                    "ja" => "変形をリセット",
                    "ko" => "변형 초기화"
                },
                detail: tr! {
                    "zh-Hans" => "将位移、宽高倍率与旋转角度全部重置为初始未变形状态。",
                    "zh-Hant" => "將位移、寬高倍率與旋轉角度全部重設為初始未變形狀態。",
                    "en" => "Reset offset, width/height scale, and rotation back to the original untransformed state.",
                    "ja" => "移動量・拡大倍率・回転角度をすべて初期の未変形状態へ戻します。",
                    "ko" => "이동, 가로/세로 배율 및 회전 각도를 처음 변형 전 상태로 되돌립니다."
                },
            ) {
                Button(
                    id: ft_reset,
                    label: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" },
                    variant: sharp_btn,
                ) => app.reset_free_transform()
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "取消自由变换",
                    "zh-Hant" => "取消自由變形",
                    "en" => "Cancel Free Transform",
                    "ja" => "自由変形をキャンセル",
                    "ko" => "자유 변형 취소"
                },
                keys: "escape",
                detail: tr! {
                    "zh-Hans" => "放弃本次自由变换预览，保持图层或选区原有位置与形态不变。",
                    "zh-Hant" => "放棄本次自由變形預覽，保持圖層或選區原有位置與形態不變。",
                    "en" => "Exit transform mode and discard preview changes without modifying the layer.",
                    "ja" => "変形プレビューを破棄し、レイヤーや選択範囲を元の状態のまま維持します。",
                    "ko" => "변형 미리보기를 취소하고 레이어나 선택 영역을 원래 위치와 형태 그대로 유지합니다."
                },
            ) {
                Button(
                    id: ft_cancel,
                    label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                    role: cancel,
                    variant: sharp_btn,
                ) => app.cancel_free_transform()
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "确定应用变换",
                    "zh-Hant" => "確定套用變形",
                    "en" => "Apply Free Transform",
                    "ja" => "自由変形を確定",
                    "ko" => "자유 변형 적용"
                },
                keys: "return",
                detail: tr! {
                    "zh-Hans" => "按当前位移、缩放与旋转结果重新采样并写入图层，完成自由变换。",
                    "zh-Hant" => "依目前位移、縮放與旋轉結果重新取樣並寫入圖層，完成自由變形。",
                    "en" => "Resample and commit the current offset, scale, and rotation onto the layer.",
                    "ja" => "現在の移動・拡大・回転結果を再サンプリングしてレイヤーへ確定適用します。",
                    "ko" => "현재 이동, 확대/축소 및 회전 결과를 리샘플링해 레이어에 확정 반영합니다."
                },
            ) {
                Button(
                    id: ft_apply,
                    label: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "Apply", "ja" => "確定", "ko" => "적용" },
                    prominence: prominent,
                    variant: sharp_primary,
                ) => app.apply_free_transform()
            }
            }
        }
    }
}

#[component]
pub fn text_tool_overlay_bar(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Row(gap: 6, padding_x: 8, padding_y: 5, align: center) {
                if app.text_tool.is_box_mode {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "区域文本框",
                            "zh-Hant" => "區域文字框",
                            "en" => "Area Text Box",
                            "ja" => "エリアテキスト",
                            "ko" => "영역 텍스트 상자"
                        },
                        detail: tr! {
                            "zh-Hans" => "当前为自动换行的区域文本框模式，点击切换为点文字。",
                            "zh-Hant" => "目前為自動換行的區域文字框模式，點擊切換為點文字。",
                            "en" => "Auto-wrapping area text box active; click to switch to point text.",
                            "ja" => "自動折り返しのエリアテキスト状態です。クリックでポイントテキストへ切り替えます。",
                            "ko" => "자동 줄바꿈 영역 텍스트 모드입니다. 클릭하여 포인트 텍스트로 전환합니다."
                        },
                    ) {
                        Button(
                            id: text_mode_box_btn,
                            label: tr! {
                                "zh-Hans" => "区域框",
                                "zh-Hant" => "區域框",
                                "en" => "Area",
                                "ja" => "エリア",
                                "ko" => "영역"
                            },
                            height: 24,
                            variant: view_toggle_active,
                        ) => app.toggle_text_box_mode()
                    }
                } else {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "点文字",
                            "zh-Hant" => "點文字",
                            "en" => "Point Text",
                            "ja" => "ポイントテキスト",
                            "ko" => "포인트 텍스트"
                        },
                        detail: tr! {
                            "zh-Hans" => "当前为点文字模式，点击切换为可拖拽缩放的自动换行区域文本框。",
                            "zh-Hant" => "目前為點文字模式，點擊切換為可拖曳縮放的自動換行區域文字框。",
                            "en" => "Point text mode active; click to convert into a resizable auto-wrapping area text box.",
                            "ja" => "ポイントテキスト状態です。クリックで自動折り返し可能なエリアテキストへ変換します。",
                            "ko" => "포인트 텍스트 모드입니다. 클릭하여 크기 조절 가능한 자동 줄바꿈 영역 상자로 전환합니다."
                        },
                    ) {
                        Button(
                            id: text_mode_point_btn,
                            label: tr! {
                                "zh-Hans" => "点文字",
                                "zh-Hant" => "點文字",
                                "en" => "Point",
                                "ja" => "ポイント",
                                "ko" => "포인트"
                            },
                            height: 24,
                            variant: sharp_btn,
                        ) => app.toggle_text_box_mode()
                    }
                }
                if let Some(tid) = app.text_tool.editing_layer_id {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "栅格化文本图层",
                            "zh-Hant" => "柵格化文字圖層",
                            "en" => "Rasterize Text Layer",
                            "ja" => "テキスト層をラスタライズ",
                            "ko" => "텍스트 레이어 래스터화"
                        },
                        detail: tr! {
                            "zh-Hans" => "将当前文本层转为普通像素图层，以便继续进行笔刷绘制、液化或滤镜处理。",
                            "zh-Hant" => "將目前文字層轉為一般像素圖層，以便繼續進行筆刷繪製、液化或濾鏡處理。",
                            "en" => "Convert this text layer into standard pixels for painting, liquifying, or filter effects.",
                            "ja" => "このテキスト層を通常のピクセルレイヤーへ変換し、描画やフィルター加工を可能にします。",
                            "ko" => "현재 텍스트 레이어를 일반 픽셀 레이어로 변환해 브러시·유동화·필터 작업을 진행합니다."
                        },
                    ) {
                        Button(
                            id: text_rasterize_btn,
                            label: tr! {
                                "zh-Hans" => "栅格化",
                                "zh-Hant" => "柵格化",
                                "en" => "Rasterize",
                                "ja" => "ラスタライズ",
                                "ko" => "래스터화"
                            },
                            height: 24,
                            variant: sharp_btn,
                        ) => app.rasterize_text_layer(tid)
                    }
                }
                Divider
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "取消文本编辑",
                        "zh-Hant" => "取消文字編輯",
                        "en" => "Cancel Text",
                        "ja" => "テキスト編集をキャンセル",
                        "ko" => "텍스트 편집 취소"
                    },
                    keys: "escape",
                    detail: tr! {
                        "zh-Hans" => "放弃本次文本输入与实时预览，将当前图层恢复为编辑前的像素状态。",
                        "zh-Hant" => "放棄本次文字輸入與即時預覽，將目前圖層恢復為編輯前的像素狀態。",
                        "en" => "Discard the live text preview and restore the layer to its previous pixel state.",
                        "ja" => "現在のテキスト入力とプレビューを破棄し、編集前のレイヤー状態へ戻します。",
                        "ko" => "현재 텍스트 입력과 실시간 미리보기를 취소하고 편집 전 픽셀 상태로 되돌립니다."
                    },
                ) {
                    Button(
                        id: text_cancel_btn,
                        label: tr! {
                            "zh-Hans" => "取消",
                            "zh-Hant" => "取消",
                            "en" => "Cancel",
                            "ja" => "キャンセル",
                            "ko" => "취소"
                        },
                        height: 24,
                        role: cancel,
                        variant: sharp_btn,
                    ) => app.cancel_text_session()
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "确定应用文本",
                        "zh-Hant" => "確定套用文字",
                        "en" => "Commit Text",
                        "ja" => "テキストを確定",
                        "ko" => "텍스트 확정"
                    },
                    keys: "cmd+return",
                    detail: tr! {
                        "zh-Hans" => "将当前实时预览的文字正式提交到文本图层并记入历史记录。",
                        "zh-Hant" => "將目前即時預覽的文字正式提交至文字圖層並記入歷史記錄。",
                        "en" => "Commit the live text preview onto the text layer and record an undo step.",
                        "ja" => "現在のテキストプレビューをテキストレイヤーへ確定書き込みし、履歴へ記録します。",
                        "ko" => "실시간 미리보기 중인 텍스트를 텍스트 레이어에 확정 적용하고 작업 기록에 저장합니다."
                    },
                ) {
                    Button(
                        id: text_commit_btn,
                        label: tr! {
                            "zh-Hans" => "确定",
                            "zh-Hant" => "確定",
                            "en" => "Done",
                            "ja" => "確定",
                            "ko" => "확인"
                        },
                        height: 24,
                        prominence: prominent,
                        variant: sharp_primary,
                    ) => app.commit_text_session()
                }
            }
        }
    }
}

#[component]
pub fn quick_brush_wheel(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: hud_panel) {
            Column(gap: 6, padding: 8) {
            Row(gap: 8, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "快捷笔刷轮盘",
                        "zh-Hant" => "快捷筆刷輪盤",
                        "en" => "Quick Brush Wheel",
                        "ja" => "クイックブラシホイール",
                        "ko" => "빠른 브러시 휠"
                    },
                    style: caption,
                    bold: true,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "关闭快捷轮盘",
                        "zh-Hant" => "關閉快捷輪盤",
                        "en" => "Close Quick Brush Wheel",
                        "ja" => "クイックホイールを閉じる",
                        "ko" => "빠른 브러시 휠 닫기"
                    },
                    detail: tr! {
                        "zh-Hans" => "收起画布上的快捷笔刷轮盘，可随时在底部状态栏再次打开。",
                        "zh-Hant" => "收合畫布上的快捷筆刷輪盤，可隨時在底部狀態列再次開啟。",
                        "en" => "Dismiss the floating brush wheel overlay; reopen it anytime from the status bar.",
                        "ja" => "キャンバス上のブラシホイールを閉じます。下部ステータスバーからいつでも再開できます。",
                        "ko" => "캔버스 위 브러시 휠을 닫습니다. 하단 상태 표시줄에서 언제든 다시 열 수 있습니다."
                    },
                ) {
                    IconButton(
                        id: wheel_close,
                        icon: "xmark",
                        font_size: 11,
                        prominence: plain,
                        label: tr! {
                            "zh-Hans" => "关闭轮盘",
                            "zh-Hant" => "關閉輪盤",
                            "en" => "Close Wheel",
                            "ja" => "ホイールを閉じる",
                            "ko" => "휠 닫기"
                        },
                    ) => app.set_brush_wheel_open(false)
                }
            }
            Flow(gap: 4) {
                ForEach(items: app.brushes, key: id) |brush| {
                    if brush.id == app.selected_brush_id {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "{name}（当前笔刷）",
                                "zh-Hant" => "{name}（目前筆刷）",
                                "en" => "{name} (Active Brush)",
                                "ja" => "{name}（使用中）",
                                "ko" => "{name} (현재 브러시)";
                                name: brush.name
                            },
                            detail: tr! {
                                "zh-Hans" => "当前正在使用的画笔预设，点击其他轮盘项即可快速更换笔刷。",
                                "zh-Hant" => "目前正在使用的畫筆預設，點擊其他輪盤項即可快速更換筆刷。",
                                "en" => "Currently active brush preset; click any other item on the wheel to switch.",
                                "ja" => "現在使用中のブラシプリセットです。他の項目をクリックして素早く持ち替えられます。",
                                "ko" => "현재 사용 중인 브러시 프리셋입니다. 휠의 다른 항목을 눌러 바로 전환할 수 있습니다."
                            },
                        ) {
                            Button(
                                id: wheel_brush_active,
                                label: brush.name,
                                prominence: prominent,
                                variant: sharp_primary,
                            ) => app.select_brush(brush.id)
                        }
                    } else {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "{name}",
                                "zh-Hant" => "{name}",
                                "en" => "{name}",
                                "ja" => "{name}",
                                "ko" => "{name}";
                                name: brush.name
                            },
                            detail: tr! {
                                "zh-Hans" => "点击快速切换为此笔刷预设，立即应用其笔尖形状与压感配置。",
                                "zh-Hant" => "點擊快速切換為此筆刷預設，立即套用其筆尖形狀與壓感設定。",
                                "en" => "Click to switch immediately to this brush preset with its tip shape and dynamics.",
                                "ja" => "クリックしてこのブラシプリセットへ即座に切り替え、先端形状と筆圧設定を適用します。",
                                "ko" => "클릭하여 이 브러시 프리셋으로 즉시 전환하고 팁 모양과 필압 설정을 적용합니다."
                            },
                        ) {
                            Button(
                                id: wheel_brush_item,
                                label: brush.name,
                                variant: sharp_btn,
                            ) => app.select_brush(brush.id)
                        }
                    }
                }
            }
            }
        }
    }
}
