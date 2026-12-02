//! 3D Studio modals:
//! 9. Cube 3D Art Text Generator (multi-object, 7 material faces, 18 presets,
//!    fonts + TTF conversion, camera controls, live preview, insert to layer,
//!    PNG/GLB/glTF/OBJ/STL & workspace/material JSON I/O).
//! 10. Minecraft Bedrock 3D Model & Offline Bake Studio (Steve/Alex/Cube/JSON,
//!     42 poses/animations, Single/Quad/Six-View, Normal/Cinematic/Cycles,
//!     24h day-night cycle + volumetric clouds/sky/ground/transparent,
//!     brightness/contrast, HD/FHD/QHD/4K/Custom up to 8192px, live bake preview & PNG export).

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, BakeResolution, CubeMaterialMode};

/// 9. Cube 3D Art Text Generator modal.
#[component]
pub fn cube3d_text_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 820, height: 700, cover: compact) {
            Stack(variant: modal_surface) {
            Column(gap: 8, padding: 14) {
                Text(
                    content: tr! { "zh-Hans" => "3D 艺术字生成器", "zh-Hant" => "3D 藝術字產生器", "en" => "Cube 3D Art Text Studio", "ja" => "3D テキストスタジオ", "ko" => "3D 아트 텍스트 스튜디오" },
                    style: headline,
                )
                Divider

                ScrollView {
                    Column(gap: 8) {
                        // Live 3D Preview & Camera controls
                        Row(gap: 12, align: top) {
                            Column(gap: 6) {
                                Image(
                                    source: app.cube3d.preview_url,
                                    width: 360,
                                    height: 196,
                                    fit: contain,
                                    label: tr! { "zh-Hans" => "3D 艺术字预览", "zh-Hant" => "3D 藝術字預覽", "en" => "3D Text Preview", "ja" => "3D テキストプレビュー", "ko" => "3D 텍스트 미리보기" },
                                )
                                Row(gap: 8, align: center) {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "相机偏航角",
                                            "zh-Hant" => "相機偏航角",
                                            "en" => "Camera Yaw",
                                            "ja" => "カメラヨー角",
                                            "ko" => "카메라 요 각도"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "水平环绕旋转 3D 预览视角（-180° 至 180°），调整字体的左右朝向。",
                                            "zh-Hant" => "水平環繞旋轉 3D 預覽視角（-180° 至 180°），調整字體的左右朝向。",
                                            "en" => "Orbit the 3D camera horizontally (-180° to 180°) to adjust the left-right facing angle.",
                                            "ja" => "3D プレビュー視点を水平回転（-180°〜180°）し、文字の左右の向きを調整します。",
                                            "ko" => "3D 미리보기 시점을 수평으로 회전(-180°~180°)해 글자의 좌우 방향을 조절합니다."
                                        },
                                    ) {
                                        Row(gap: 4, align: center) {
                                            Text(content: tr! { "zh-Hans" => "偏航", "zh-Hant" => "偏航", "en" => "Yaw", "ja" => "Yaw", "ko" => "Yaw" }, style: caption2, emphasis: secondary, lines: 1)
                                            Stack(width: 82) {
                                                Slider(id: c3d_yaw, label: tr! { "zh-Hans" => "偏航", "zh-Hant" => "偏航", "en" => "Yaw", "ja" => "Yaw", "ko" => "Yaw" }, label_hidden: true, current: app.cube3d.camera_yaw_deg, continuous: true, min: -180, max: 180, step: 1) => app.cube3d_set_camera(app.cube3d.camera_yaw_deg, app.cube3d.camera_pitch_deg, app.cube3d.camera_zoom)
                                            }
                                        }
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "相机俯仰角",
                                            "zh-Hant" => "相機俯仰角",
                                            "en" => "Camera Pitch",
                                            "ja" => "カメラピッチ角",
                                            "ko" => "카메라 피치 각도"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "上下俯仰旋转 3D 预览视角（-89° 至 89°），观察顶面或底面厚度。",
                                            "zh-Hant" => "上下俯仰旋轉 3D 預覽視角（-89° 至 89°），觀察頂面或底面厚度。",
                                            "en" => "Tilt the 3D camera vertically (-89° to 89°) to view the top or bottom bevels.",
                                            "ja" => "3D プレビュー視点を上下に傾け（-89°〜89°）、上面や底面の厚みを確認します。",
                                            "ko" => "3D 미리보기 시점을 상하로 기울여(-89°~89°) 윗면과 아랫면 두께를 확인합니다."
                                        },
                                    ) {
                                        Row(gap: 4, align: center) {
                                            Text(content: tr! { "zh-Hans" => "俯仰", "zh-Hant" => "俯仰", "en" => "Pitch", "ja" => "Pitch", "ko" => "Pitch" }, style: caption2, emphasis: secondary, lines: 1)
                                            Stack(width: 82) {
                                                Slider(id: c3d_pitch, label: tr! { "zh-Hans" => "俯仰", "zh-Hant" => "俯仰", "en" => "Pitch", "ja" => "Pitch", "ko" => "Pitch" }, label_hidden: true, current: app.cube3d.camera_pitch_deg, continuous: true, min: -89, max: 89, step: 1) => app.cube3d_set_camera(app.cube3d.camera_yaw_deg, app.cube3d.camera_pitch_deg, app.cube3d.camera_zoom)
                                            }
                                        }
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "相机缩放",
                                            "zh-Hant" => "相機縮放",
                                            "en" => "Camera Zoom",
                                            "ja" => "カメラズーム",
                                            "ko" => "카메라 확대/축소"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "拉近或拉远预览相机倍率，调整 3D 艺术字在画幅中的占比。",
                                            "zh-Hant" => "拉近或拉遠預覽相機倍率，調整 3D 藝術字在畫幅中的佔比。",
                                            "en" => "Move the camera closer or farther to control how much of the frame the 3D text fills.",
                                            "ja" => "プレビューカメラの拡大率を調整し、画面内の文字サイズ感を整えます。",
                                            "ko" => "미리보기 카메라 배율을 조절해 화면 속 3D 텍스트의 비중을 맞춥니다."
                                        },
                                    ) {
                                        Row(gap: 4, align: center) {
                                            Text(content: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "Zoom", "ko" => "Zoom" }, style: caption2, emphasis: secondary, lines: 1)
                                            Stack(width: 82) {
                                                Slider(id: c3d_zoom, label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "Zoom", "ko" => "Zoom" }, label_hidden: true, current: app.cube3d.camera_zoom, continuous: true, min: 0.3, max: 5, step: 0.05) => app.cube3d_set_camera(app.cube3d.camera_yaw_deg, app.cube3d.camera_pitch_deg, app.cube3d.camera_zoom)
                                            }
                                        }
                                    }
                                }
                            }

                            // Multi-object manager
                            Column(gap: 6) {
                                Row(gap: 6, align: center) {
                                    TextInput(
                                        id: c3d_new_txt,
                                        label: tr! { "zh-Hans" => "新增文本", "zh-Hant" => "新增文字", "en" => "New Text", "ja" => "新規テキスト", "ko" => "새 텍스트" },
                                        label_hidden: true,
                                        value: draft.cube3d_new_text,
                                        prompt: tr! { "zh-Hans" => "输入 3D 艺术字内容…", "zh-Hant" => "輸入 3D 藝術字內容…", "en" => "Enter 3D text…", "ja" => "3D テキストを入力…", "ko" => "3D 텍스트 입력…" },
                                    ) => app.cube3d_add_object(draft.cube3d_new_text)
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "添加 3D 文本对象",
                                            "zh-Hant" => "新增 3D 文字物件",
                                            "en" => "Add 3D Text Object",
                                            "ja" => "3D テキストを追加",
                                            "ko" => "3D 텍스트 객체 추가"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "向当前场景追加一段可独立调整位置、字体与材质的 3D 文字。",
                                            "zh-Hant" => "向目前場景追加一段可獨立調整位置、字體與材質的 3D 文字。",
                                            "en" => "Append a new 3D text object with its own font, transform, and material settings.",
                                            "ja" => "位置・フォント・材質を個別に調整できる 3D テキストをシーンへ追加します。",
                                            "ko" => "위치, 글꼴, 재질을 개별 설정할 수 있는 새 3D 텍스트를 장면에 추가합니다."
                                        },
                                    ) {
                                        Button(
                                            id: c3d_add_obj,
                                            label: tr! { "zh-Hans" => "添加对象", "zh-Hant" => "新增物件", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                                            variant: sharp_btn,
                                        ) => app.cube3d_add_object(draft.cube3d_new_text)
                                    }
                                }
                                ForEach(items: app.cube3d.objects, key: id) |obj| {
                                    Stack(variant: layer_row) {
                                    Row(gap: 6, padding_x: 6, padding_y: 4, align: center) {
                                        Button(
                                            id: c3d_sel_obj,
                                            label: obj.content,
                                            prominence: plain,
                                            variant: sharp_btn,
                                        ) => app.cube3d_select_object(obj.id)
                                        Spacer
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "删除文本对象",
                                                "zh-Hant" => "刪除文字物件",
                                                "en" => "Remove Text Object",
                                                "ja" => "テキストオブジェクトを削除",
                                                "ko" => "텍스트 객체 삭제"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "从 3D 场景中移除该段艺术字对象，不影响其余文本。",
                                                "zh-Hant" => "從 3D 場景中移除該段藝術字物件，不影響其餘文字。",
                                                "en" => "Delete this 3D text object from the scene without affecting other objects.",
                                                "ja" => "この 3D テキストのみをシーンから削除します。",
                                                "ko" => "다른 텍스트에 영향을 주지 않고 이 3D 텍스트 객체만 제거합니다."
                                            },
                                        ) {
                                            IconButton(
                                                id: c3d_del_obj,
                                                icon: "assets/icons/trash.svg",
                                                font_size: 11,
                                                prominence: plain,
                                                variant: sharp_tool,
                                                label: tr! { "zh-Hans" => "删除对象", "zh-Hant" => "刪除物件", "en" => "Remove", "ja" => "削除", "ko" => "삭제" },
                                            ) => app.cube3d_remove_object(obj.id)
                                        }
                                    }
                                    }
                                }
                            }
                        }

                        Divider

                        // Geometry, Position, Rotation, Outline, Spacing & 8 Highlight Overlays
                        Column(gap: 6) {
                            Text(
                                content: tr! { "zh-Hans" => "当前对象文本、字体与变换", "zh-Hant" => "目前物件文字、字體與變換", "en" => "Active Text, Geometry & Transform", "ja" => "選択テキスト・形状・変換", "ko" => "선택 텍스트, 지오메트리 및 변환" },
                                style: caption,
                                bold: true,
                                lines: 1,
                            )
                            Row(gap: 8, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "3D 艺术字内容",
                                        "zh-Hant" => "3D 藝術字內容",
                                        "en" => "3D Text Content",
                                        "ja" => "3D テキスト内容",
                                        "ko" => "3D 아트 텍스트 내용"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "编辑当前选中对象的立体文字内容，实时重新生成 3D 网格。",
                                        "zh-Hant" => "編輯目前選中物件的立體文字內容，即時重新產生 3D 網格。",
                                        "en" => "Edit the text string of the active object and rebuild its 3D mesh in real time.",
                                        "ja" => "選択中オブジェクトの文字内容を編集し、3D メッシュをリアルタイム更新します。",
                                        "ko" => "선택한 객체의 텍스트를 편집하고 실시간으로 3D 메시를 다시 생성합니다."
                                    },
                                ) {
                                    TextInput(
                                        id: c3d_obj_text,
                                        label: tr! { "zh-Hans" => "对象文本", "zh-Hant" => "物件文字", "en" => "Content", "ja" => "テキスト", "ko" => "내용" },
                                        current: app.cube3d.active_object.content,
                                    ) => app.cube3d_set_active_text_font(app.cube3d.active_object.content, app.cube3d.active_object.font_id)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "3D 字体",
                                        "zh-Hant" => "3D 字體",
                                        "en" => "3D Font",
                                        "ja" => "3D フォント",
                                        "ko" => "3D 글꼴"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "切换当前立体文字使用的字形轮廓，支持内置及已导入字体。",
                                        "zh-Hant" => "切換目前立體文字使用的字形輪廓，支援內建及已匯入字體。",
                                        "en" => "Select the typeface outline for this 3D text object, including imported TTF/OTF fonts.",
                                        "ja" => "立体文字に使用するフォントを選択します（読み込み済み TTF/OTF にも対応）。",
                                        "ko" => "현재 입체 텍스트에 사용할 글꼴을 선택합니다(가져온 TTF/OTF 포함)."
                                    },
                                ) {
                                    Picker(
                                        id: c3d_obj_font,
                                        label: tr! { "zh-Hans" => "3D 字体", "zh-Hant" => "3D 字體", "en" => "Font", "ja" => "フォント", "ko" => "글꼴" },
                                        selected: app.cube3d.active_object.font_id,
                                        items: app.cube3d.font_items,
                                        key: name,
                                        item_label: name,
                                        style: menu,
                                    ) => app.cube3d_set_active_text_font(app.cube3d.active_object.content, app.cube3d.active_object.font_id)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "高光叠加",
                                        "zh-Hant" => "高光疊加",
                                        "en" => "Highlight Overlay",
                                        "ja" => "ハイライト重ね",
                                        "ko" => "하이라이트 오버레이"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "为立体字正面叠加顶部、底部、内描边或玻璃等风格化高光层。",
                                        "zh-Hant" => "為立體字正面疊加頂部、底部、內描邊或玻璃等風格化高光層。",
                                        "en" => "Add stylized specular overlays (top, bottom, inner stroke, glass shine) onto the front face.",
                                        "ja" => "前面に上部・下部・内枠・ガラス調などのハイライト効果を重ねます。",
                                        "ko" => "정면에 상단/하단 광택, 내부 테두리, 유리 반사 등의 하이라이트를 덧입힙니다."
                                    },
                                ) {
                                    Picker(
                                        id: c3d_ov,
                                        label: tr! { "zh-Hans" => "高光叠加", "zh-Hant" => "高光疊加", "en" => "Overlay", "ja" => "オーバーレイ", "ko" => "오버레이" },
                                        selected: app.cube3d.active_object.overlay,
                                        style: menu,
                                    ) => app.cube3d_set_active_geometry(
                                        app.cube3d.active_object.size,
                                        app.cube3d.active_object.depth,
                                        app.cube3d.active_object.outline_width,
                                        app.cube3d.active_object.letter_spacing,
                                        app.cube3d.active_object.spacing_width,
                                        app.cube3d.active_object.overlay,
                                    )
                                }
                            }
                            Row(gap: 8, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "文字尺寸",
                                        "zh-Hant" => "文字尺寸",
                                        "en" => "Text Size",
                                        "ja" => "文字サイズ",
                                        "ko" => "텍스트 크기"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "缩放当前 3D 文字的整体字号大小，数值越大网格占用画幅越大。",
                                        "zh-Hant" => "縮放目前 3D 文字的整體字號大小，數值越大網格佔用畫幅越大。",
                                        "en" => "Scale the overall glyph size of this 3D text object; larger values fill more of the frame.",
                                        "ja" => "現在の 3D テキストの全体サイズを調整します。大きいほど画面内で大きく表示されます。",
                                        "ko" => "현재 3D 텍스트의 전체 크기를 조절합니다. 값이 클수록 화면을 더 크게 채웁니다."
                                    },
                                ) {
                                    NumberInput(
                                        id: c3d_sz,
                                        label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                        current: app.cube3d.active_object.size,
                                        min: 0.1,
                                        max: 10,
                                        step: 0.1,
                                        precision: 2,
                                    ) => app.cube3d_set_active_geometry(
                                        app.cube3d.active_object.size,
                                        app.cube3d.active_object.depth,
                                        app.cube3d.active_object.outline_width,
                                        app.cube3d.active_object.letter_spacing,
                                        app.cube3d.active_object.spacing_width,
                                        app.cube3d.active_object.overlay,
                                    )
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "挤出厚度",
                                        "zh-Hant" => "擠出厚度",
                                        "en" => "Extrusion Depth",
                                        "ja" => "押し出しの厚み",
                                        "ko" => "돌출 두께"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "控制文字沿纵深方向的立体挤出深度，数值越大立体感越强。",
                                        "zh-Hant" => "控制文字沿縱深方向的立體擠出深度，數值越大立體感越強。",
                                        "en" => "Control how deeply glyphs extrude along Z; higher values create thicker 3D lettering.",
                                        "ja" => "奥行き方向の立体的な押し出し量を調整します。値が大きいほど重厚になります。",
                                        "ko" => "글자가 깊이 방향으로 돌출되는 두께를 조절합니다. 값이 클수록 입체감이 강해집니다."
                                    },
                                ) {
                                    NumberInput(
                                        id: c3d_dep,
                                        label: tr! { "zh-Hans" => "厚度", "zh-Hant" => "厚度", "en" => "Depth", "ja" => "厚み", "ko" => "두께" },
                                        current: app.cube3d.active_object.depth,
                                        min: 0.05,
                                        max: 5,
                                        step: 0.05,
                                        precision: 2,
                                    ) => app.cube3d_set_active_geometry(
                                        app.cube3d.active_object.size,
                                        app.cube3d.active_object.depth,
                                        app.cube3d.active_object.outline_width,
                                        app.cube3d.active_object.letter_spacing,
                                        app.cube3d.active_object.spacing_width,
                                        app.cube3d.active_object.overlay,
                                    )
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "立体描边",
                                        "zh-Hant" => "立體描邊",
                                        "en" => "3D Outline Width",
                                        "ja" => "立体輪郭",
                                        "ko" => "입체 외곽선"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "沿字形外缘扩展独立描边轮廓厚度，设为 0 时关闭外描边。",
                                        "zh-Hant" => "沿字形外緣擴展獨立描邊輪廓厚度，設為 0 時關閉外描邊。",
                                        "en" => "Expand an outer outline shell around glyphs; set to 0 to disable the outline.",
                                        "ja" => "文字の外側に独立した縁取りシェルを追加します。0 にすると輪郭なしになります。",
                                        "ko" => "글자 바깥쪽에 독립 외곽선 두께를 추가합니다. 0이면 외곽선을 끕니다."
                                    },
                                ) {
                                    NumberInput(
                                        id: c3d_out,
                                        label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Outline", "ja" => "輪郭", "ko" => "외곽선" },
                                        current: app.cube3d.active_object.outline_width,
                                        min: 0,
                                        max: 1,
                                        step: 0.01,
                                        precision: 2,
                                    ) => app.cube3d_set_active_geometry(
                                        app.cube3d.active_object.size,
                                        app.cube3d.active_object.depth,
                                        app.cube3d.active_object.outline_width,
                                        app.cube3d.active_object.letter_spacing,
                                        app.cube3d.active_object.spacing_width,
                                        app.cube3d.active_object.overlay,
                                    )
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "字间距",
                                        "zh-Hant" => "字間距",
                                        "en" => "Letter Spacing",
                                        "ja" => "字間",
                                        "ko" => "자간"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "调整相邻字符之间的水平间距，负值使字距更紧凑，正值更疏朗。",
                                        "zh-Hant" => "調整相鄰字元之間的水平間距，負值使字距更緊湊，正值更疏朗。",
                                        "en" => "Adjust horizontal spacing between characters; negative values tighten and positive values widen.",
                                        "ja" => "隣り合う文字の水平間隔を調整します。負の値で詰め、正の値で広げます。",
                                        "ko" => "글자 사이의 수평 간격을 조절합니다. 음수는 좁히고 양수는 넓힙니다."
                                    },
                                ) {
                                    NumberInput(
                                        id: c3d_lsp,
                                        label: tr! { "zh-Hans" => "字距", "zh-Hant" => "字距", "en" => "Letter Gap", "ja" => "字間", "ko" => "자간" },
                                        current: app.cube3d.active_object.letter_spacing,
                                        min: -0.5,
                                        max: 2,
                                        step: 0.05,
                                        precision: 2,
                                    ) => app.cube3d_set_active_geometry(
                                        app.cube3d.active_object.size,
                                        app.cube3d.active_object.depth,
                                        app.cube3d.active_object.outline_width,
                                        app.cube3d.active_object.letter_spacing,
                                        app.cube3d.active_object.spacing_width,
                                        app.cube3d.active_object.overlay,
                                    )
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "空格宽度",
                                        "zh-Hant" => "空格寬度",
                                        "en" => "Space Width",
                                        "ja" => "空白幅",
                                        "ko" => "공백 너비"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "设定空格字符占用的水平宽度比例，便于控制多词标题排版。",
                                        "zh-Hant" => "設定空格字元佔用的水平寬度比例，便於控制多詞標題排版。",
                                        "en" => "Control the horizontal width multiplier for space characters in multi-word titles.",
                                        "ja" => "スペース文字の横幅倍率を設定し、複数単語のタイトル間隔を整えます。",
                                        "ko" => "공백 문자가 차지하는 수평 너비 비율을 조절해 단어 간격을 맞춥니다."
                                    },
                                ) {
                                    NumberInput(
                                        id: c3d_spw,
                                        label: tr! { "zh-Hans" => "空格宽", "zh-Hant" => "空格寬", "en" => "Space Width", "ja" => "空白幅", "ko" => "공백 너비" },
                                        current: app.cube3d.active_object.spacing_width,
                                        min: 0.1,
                                        max: 3,
                                        step: 0.05,
                                        precision: 2,
                                    ) => app.cube3d_set_active_geometry(
                                        app.cube3d.active_object.size,
                                        app.cube3d.active_object.depth,
                                        app.cube3d.active_object.outline_width,
                                        app.cube3d.active_object.letter_spacing,
                                        app.cube3d.active_object.spacing_width,
                                        app.cube3d.active_object.overlay,
                                    )
                                }
                            }
                            // Compact 2×3 Transform grid: Row 1 (X / Y / Z) + Row 2 (Rot X / Rot Y / Rot Z)
                            Row(gap: 8, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "X 轴位置",
                                        "zh-Hant" => "X 軸位置",
                                        "en" => "Position X",
                                        "ja" => "X 位置",
                                        "ko" => "X 위치"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "沿左右方向平移当前 3D 文字对象，便于多段标题错位排版。",
                                        "zh-Hant" => "沿左右方向平移目前 3D 文字物件，便於多段標題錯位排版。",
                                        "en" => "Shift the active 3D text left or right for multi-object title layouts.",
                                        "ja" => "選択中の 3D テキストを左右に平行移動します。",
                                        "ko" => "선택한 3D 텍스트를 좌우로 이동해 다중 제목을 배치합니다."
                                    },
                                ) {
                                    NumberInput(
                                        id: c3d_x,
                                        label: tr! { "zh-Hans" => "X", "zh-Hant" => "X", "en" => "X", "ja" => "X", "ko" => "X" },
                                        current: app.cube3d.active_object.x,
                                        min: -50,
                                        max: 50,
                                        step: 0.5,
                                        precision: 2,
                                    ) => app.cube3d_set_active_transform(
                                        app.cube3d.active_object.x,
                                        app.cube3d.active_object.y,
                                        app.cube3d.active_object.z,
                                        app.cube3d.active_object.rot_x,
                                        app.cube3d.active_object.rot_y,
                                        app.cube3d.active_object.rot_z,
                                    )
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "Y 轴位置",
                                        "zh-Hant" => "Y 軸位置",
                                        "en" => "Position Y",
                                        "ja" => "Y 位置",
                                        "ko" => "Y 위치"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "沿上下方向平移当前 3D 文字对象，调整多行标题的垂直高度。",
                                        "zh-Hant" => "沿上下方向平移目前 3D 文字物件，調整多行標題的垂直高度。",
                                        "en" => "Shift the active 3D text vertically to align multi-line titles.",
                                        "ja" => "選択中の 3D テキストを上下に移動し、複数行の高さを揃えます。",
                                        "ko" => "선택한 3D 텍스트를 상하로 이동해 여러 줄 제목의 높이를 맞춥니다."
                                    },
                                ) {
                                    NumberInput(
                                        id: c3d_y,
                                        label: tr! { "zh-Hans" => "Y", "zh-Hant" => "Y", "en" => "Y", "ja" => "Y", "ko" => "Y" },
                                        current: app.cube3d.active_object.y,
                                        min: -50,
                                        max: 50,
                                        step: 0.5,
                                        precision: 2,
                                    ) => app.cube3d_set_active_transform(
                                        app.cube3d.active_object.x,
                                        app.cube3d.active_object.y,
                                        app.cube3d.active_object.z,
                                        app.cube3d.active_object.rot_x,
                                        app.cube3d.active_object.rot_y,
                                        app.cube3d.active_object.rot_z,
                                    )
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "Z 轴位置",
                                        "zh-Hant" => "Z 軸位置",
                                        "en" => "Position Z",
                                        "ja" => "Z 位置",
                                        "ko" => "Z 위치"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "沿前后纵深移动当前 3D 文字对象，控制多对象间的前后遮挡。",
                                        "zh-Hant" => "沿前後縱深移動目前 3D 文字物件，控制多物件間的前後遮擋。",
                                        "en" => "Move the active 3D text forward or backward to control depth layering.",
                                        "ja" => "選択中の 3D テキストを前後へ移動し、重なり順を調整します。",
                                        "ko" => "선택한 3D 텍스트를 앞뒤로 이동해 객체 간 깊이 겹침을 조절합니다."
                                    },
                                ) {
                                    NumberInput(
                                        id: c3d_z,
                                        label: tr! { "zh-Hans" => "Z", "zh-Hant" => "Z", "en" => "Z", "ja" => "Z", "ko" => "Z" },
                                        current: app.cube3d.active_object.z,
                                        min: -50,
                                        max: 50,
                                        step: 0.5,
                                        precision: 2,
                                    ) => app.cube3d_set_active_transform(
                                        app.cube3d.active_object.x,
                                        app.cube3d.active_object.y,
                                        app.cube3d.active_object.z,
                                        app.cube3d.active_object.rot_x,
                                        app.cube3d.active_object.rot_y,
                                        app.cube3d.active_object.rot_z,
                                    )
                                }
                            }
                            Row(gap: 8, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "X 轴旋转",
                                        "zh-Hant" => "X 軸旋轉",
                                        "en" => "Rotation X",
                                        "ja" => "X 回転",
                                        "ko" => "X축 회전"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "绕水平轴前后倾仰当前文字对象（-180° 至 180°）。",
                                        "zh-Hant" => "繞水平軸前後傾仰目前文字物件（-180° 至 180°）。",
                                        "en" => "Pitch the active 3D text forward or backward around the horizontal axis (-180° to 180°).",
                                        "ja" => "水平軸を中心にテキストを前後へ傾けます（-180°〜180°）。",
                                        "ko" => "수평축을 기준으로 텍스트를 앞뒤로 기울입니다(-180°~180°)."
                                    },
                                ) {
                                    NumberInput(
                                        id: c3d_rx,
                                        label: tr! { "zh-Hans" => "Rot X", "zh-Hant" => "Rot X", "en" => "Rot X", "ja" => "Rot X", "ko" => "Rot X" },
                                        current: app.cube3d.active_object.rot_x,
                                        min: -180,
                                        max: 180,
                                        step: 5,
                                        precision: 1,
                                    ) => app.cube3d_set_active_transform(
                                        app.cube3d.active_object.x,
                                        app.cube3d.active_object.y,
                                        app.cube3d.active_object.z,
                                        app.cube3d.active_object.rot_x,
                                        app.cube3d.active_object.rot_y,
                                        app.cube3d.active_object.rot_z,
                                    )
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "Y 轴旋转",
                                        "zh-Hant" => "Y 軸旋轉",
                                        "en" => "Rotation Y",
                                        "ja" => "Y 回転",
                                        "ko" => "Y축 회전"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "绕垂直轴左右偏转当前文字对象（-180° 至 180°）。",
                                        "zh-Hant" => "繞垂直軸左右偏轉目前文字物件（-180° 至 180°）。",
                                        "en" => "Turn the active 3D text left or right around the vertical axis (-180° to 180°).",
                                        "ja" => "垂直軸を中心にテキストを左右へ回転します（-180°〜180°）。",
                                        "ko" => "수직축을 기준으로 텍스트를 좌우로 회전합니다(-180°~180°)."
                                    },
                                ) {
                                    NumberInput(
                                        id: c3d_ry,
                                        label: tr! { "zh-Hans" => "Rot Y", "zh-Hant" => "Rot Y", "en" => "Rot Y", "ja" => "Rot Y", "ko" => "Rot Y" },
                                        current: app.cube3d.active_object.rot_y,
                                        min: -180,
                                        max: 180,
                                        step: 5,
                                        precision: 1,
                                    ) => app.cube3d_set_active_transform(
                                        app.cube3d.active_object.x,
                                        app.cube3d.active_object.y,
                                        app.cube3d.active_object.z,
                                        app.cube3d.active_object.rot_x,
                                        app.cube3d.active_object.rot_y,
                                        app.cube3d.active_object.rot_z,
                                    )
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "Z 轴旋转",
                                        "zh-Hant" => "Z 軸旋轉",
                                        "en" => "Rotation Z",
                                        "ja" => "Z 回転",
                                        "ko" => "Z축 회전"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "在屏幕平面内顺逆时针旋转当前文字对象（-180° 至 180°）。",
                                        "zh-Hant" => "在螢幕平面內順逆時針旋轉目前文字物件（-180° 至 180°）。",
                                        "en" => "Roll the active 3D text clockwise or counterclockwise in the view plane (-180° to 180°).",
                                        "ja" => "画面平面内でテキストを時計・反時計回りに回転します（-180°〜180°）。",
                                        "ko" => "화면 평면에서 텍스트를 시계/반시계 방향으로 회전합니다(-180°~180°)."
                                    },
                                ) {
                                    NumberInput(
                                        id: c3d_rz,
                                        label: tr! { "zh-Hans" => "Rot Z", "zh-Hant" => "Rot Z", "en" => "Rot Z", "ja" => "Rot Z", "ko" => "Rot Z" },
                                        current: app.cube3d.active_object.rot_z,
                                        min: -180,
                                        max: 180,
                                        step: 5,
                                        precision: 1,
                                    ) => app.cube3d_set_active_transform(
                                        app.cube3d.active_object.x,
                                        app.cube3d.active_object.y,
                                        app.cube3d.active_object.z,
                                        app.cube3d.active_object.rot_x,
                                        app.cube3d.active_object.rot_y,
                                        app.cube3d.active_object.rot_z,
                                    )
                                }
                            }
                        }

                        Divider

                        // 7 Independent Material Faces + 18 Built-in Presets + Font TTF Import
                        Column(gap: 6) {
                            Text(
                                content: tr! { "zh-Hans" => "7 面独立材质与 18 套预设", "zh-Hant" => "7 面獨立材質與 18 套預設", "en" => "7-Face Materials & 18 Presets", "ja" => "7面マテリアル・18プリセット", "ko" => "7면 재질 및 18개 프리셋" },
                                style: caption,
                                bold: true,
                                lines: 1,
                            )
                            Row(gap: 8, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "材质编辑面",
                                        "zh-Hant" => "材質編輯面",
                                        "en" => "Material Face",
                                        "ja" => "編集する面",
                                        "ko" => "재질 편집 면"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "选择正面、背面、四周侧面或描边面，分别配置独立表面材质。",
                                        "zh-Hant" => "選擇正面、背面、四周側面或描邊面，分別配置獨立表面材質。",
                                        "en" => "Choose Front, Back, Side, or Outline faces to style each surface independently.",
                                        "ja" => "前面・背面・各側面・輪郭面を選び、面ごとに異なる材質を設定します。",
                                        "ko" => "정면, 뒷면, 사방 측면 또는 외곽선 면을 선택해 면별 재질을 따로 지정합니다."
                                    },
                                ) {
                                    Picker(
                                        id: c3d_face,
                                        label: tr! { "zh-Hans" => "面", "zh-Hant" => "面", "en" => "Face", "ja" => "面", "ko" => "면" },
                                        selected: app.cube3d.active_face,
                                        style: segmented,
                                        label_hidden: true,
                                    ) => app.cube3d_select_material_face(app.cube3d.active_face)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "材质填充模式",
                                        "zh-Hant" => "材質填滿模式",
                                        "en" => "Material Fill Mode",
                                        "ja" => "塗りモード",
                                        "ko" => "재질 채우기 모드"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "切换当前面的着色方式：纯色、双色渐变或平铺纹理贴图。",
                                        "zh-Hant" => "切換目前面的著色方式：純色、雙色漸層或平鋪紋理貼圖。",
                                        "en" => "Switch how the active face is shaded: solid color, two-stop gradient, or tiled texture.",
                                        "ja" => "選択中の面の表現を単色・グラデーション・テクスチャから切り替えます。",
                                        "ko" => "선택한 면의 표현을 단색, 그라데이션 또는 타일 텍스처 중에서 전환합니다."
                                    },
                                ) {
                                    Picker(
                                        id: c3d_fmode,
                                        label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Fill", "ja" => "塗り", "ko" => "채우기" },
                                        selected: app.cube3d.active_face_slot.mode,
                                        style: segmented,
                                        label_hidden: true,
                                    ) => app.cube3d_set_active_face_material(
                                        app.cube3d.active_face,
                                        app.cube3d.active_face_slot.mode,
                                        app.cube3d.active_face_slot.color_hex,
                                        app.cube3d.active_face_slot.gradient_start_hex,
                                        app.cube3d.active_face_slot.gradient_end_hex,
                                        app.cube3d.active_face_slot.repeat,
                                        app.cube3d.active_face_slot.offset,
                                    )
                                }
                            }
                            Row(gap: 8, align: center) {
                                match app.cube3d.active_face_slot.mode {
                                    CubeMaterialMode::Color => {
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "面纯色",
                                                "zh-Hant" => "面純色",
                                                "en" => "Face Solid Color",
                                                "ja" => "面の単色カラー",
                                                "ko" => "면 단색"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "输入 HEX 色值设置当前选中表面的单色填充颜色。",
                                                "zh-Hant" => "輸入 HEX 色值設定目前選中表面的單色填滿顏色。",
                                                "en" => "Enter a HEX color value to fill the currently selected 3D face.",
                                                "ja" => "選択中の面を塗りつぶす HEX カラーコードを指定します。",
                                                "ko" => "선택한 3D 면을 채울 HEX 색상 코드를 입력합니다."
                                            },
                                        ) {
                                            TextInput(
                                                id: c3d_fc,
                                                label: tr! { "zh-Hans" => "面颜色", "zh-Hant" => "面顏色", "en" => "Color", "ja" => "カラー", "ko" => "색상" },
                                                current: app.cube3d.active_face_slot.color_hex,
                                            ) => app.cube3d_set_active_face_material(
                                                app.cube3d.active_face,
                                                app.cube3d.active_face_slot.mode,
                                                app.cube3d.active_face_slot.color_hex,
                                                app.cube3d.active_face_slot.gradient_start_hex,
                                                app.cube3d.active_face_slot.gradient_end_hex,
                                                app.cube3d.active_face_slot.repeat,
                                                app.cube3d.active_face_slot.offset,
                                            )
                                        }
                                    }
                                    CubeMaterialMode::Gradient => {
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "渐变起始色",
                                                "zh-Hant" => "漸層起始色",
                                                "en" => "Gradient Start Color",
                                                "ja" => "グラデーション開始色",
                                                "ko" => "그라데이션 시작색"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "设置当前表面方向性渐变的起始 HEX 色值。",
                                                "zh-Hant" => "設定目前表面方向性漸層的起始 HEX 色值。",
                                                "en" => "Set the starting HEX color for the active face gradient.",
                                                "ja" => "選択中の面のグラデーション開始 HEX カラーを設定します。",
                                                "ko" => "선택한 면 그라데이션의 시작 HEX 색상을 지정합니다."
                                            },
                                        ) {
                                            TextInput(
                                                id: c3d_gs,
                                                label: tr! { "zh-Hans" => "起始色", "zh-Hant" => "起始色", "en" => "Start", "ja" => "開始色", "ko" => "시작색" },
                                                current: app.cube3d.active_face_slot.gradient_start_hex,
                                            ) => app.cube3d_set_active_face_material(
                                                app.cube3d.active_face,
                                                app.cube3d.active_face_slot.mode,
                                                app.cube3d.active_face_slot.color_hex,
                                                app.cube3d.active_face_slot.gradient_start_hex,
                                                app.cube3d.active_face_slot.gradient_end_hex,
                                                app.cube3d.active_face_slot.repeat,
                                                app.cube3d.active_face_slot.offset,
                                            )
                                        }
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "渐变结束色",
                                                "zh-Hant" => "漸層結束色",
                                                "en" => "Gradient End Color",
                                                "ja" => "グラデーション終了色",
                                                "ko" => "그라데이션 끝색"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "设置当前表面渐变的终点 HEX 色值，与起始色平滑过渡。",
                                                "zh-Hant" => "設定目前表面漸層的終點 HEX 色值，與起始色平滑過渡。",
                                                "en" => "Set the ending HEX color that smoothly blends from the start color.",
                                                "ja" => "開始色から滑らかに移行する終端 HEX カラーを設定します。",
                                                "ko" => "시작색에서 부드럽게 이어지는 끝 HEX 색상을 지정합니다."
                                            },
                                        ) {
                                            TextInput(
                                                id: c3d_ge,
                                                label: tr! { "zh-Hans" => "结束色", "zh-Hant" => "結束色", "en" => "End", "ja" => "終了色", "ko" => "끝색" },
                                                current: app.cube3d.active_face_slot.gradient_end_hex,
                                            ) => app.cube3d_set_active_face_material(
                                                app.cube3d.active_face,
                                                app.cube3d.active_face_slot.mode,
                                                app.cube3d.active_face_slot.color_hex,
                                                app.cube3d.active_face_slot.gradient_start_hex,
                                                app.cube3d.active_face_slot.gradient_end_hex,
                                                app.cube3d.active_face_slot.repeat,
                                                app.cube3d.active_face_slot.offset,
                                            )
                                        }
                                    }
                                    CubeMaterialMode::Texture => {
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "贴图重复倍率",
                                                "zh-Hant" => "貼圖重複倍率",
                                                "en" => "Texture Repeat",
                                                "ja" => "テクスチャ反復",
                                                "ko" => "텍스처 반복 배율"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "控制表面纹理的平铺密度，数值越大纹理图案越密集细小。",
                                                "zh-Hant" => "控制表面紋理的平鋪密度，數值越大紋理圖案越密集細小。",
                                                "en" => "Control texture tiling density; higher values make the pattern repeat smaller and denser.",
                                                "ja" => "表面テクスチャの繰り返し密度を調整します。高いほど模様が細かくなります。",
                                                "ko" => "표면 텍스처의 타일링 밀도를 조절합니다. 값이 클수록 패턴이 촘촘해집니다."
                                            },
                                        ) {
                                            NumberInput(
                                                id: c3d_trep,
                                                label: tr! { "zh-Hans" => "重复", "zh-Hant" => "重複", "en" => "Repeat", "ja" => "反復", "ko" => "반복" },
                                                current: app.cube3d.active_face_slot.repeat,
                                                min: 0.1,
                                                max: 16,
                                                step: 0.1,
                                                precision: 2,
                                            ) => app.cube3d_set_active_face_material(
                                                app.cube3d.active_face,
                                                app.cube3d.active_face_slot.mode,
                                                app.cube3d.active_face_slot.color_hex,
                                                app.cube3d.active_face_slot.gradient_start_hex,
                                                app.cube3d.active_face_slot.gradient_end_hex,
                                                app.cube3d.active_face_slot.repeat,
                                                app.cube3d.active_face_slot.offset,
                                            )
                                        }
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "贴图偏移",
                                                "zh-Hant" => "貼圖偏移",
                                                "en" => "Texture Offset",
                                                "ja" => "テクスチャオフセット",
                                                "ko" => "텍스처 오프셋"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "沿纹理坐标平移贴图位置，微调图案在字面上的对齐效果。",
                                                "zh-Hant" => "沿紋理座標平移貼圖位置，微調圖案在字面上的對齊效果。",
                                                "en" => "Shift UV coordinates to fine-tune how the texture aligns across the glyphs.",
                                                "ja" => "UV 座標をずらし、文字面上のテクスチャ位置を微調整します。",
                                                "ko" => "UV 좌표를 이동해 글자 표면의 텍스처 정렬 위치를 미세 조정합니다."
                                            },
                                        ) {
                                            NumberInput(
                                                id: c3d_toff,
                                                label: tr! { "zh-Hans" => "偏移", "zh-Hant" => "偏移", "en" => "Offset", "ja" => "オフセット", "ko" => "오프셋" },
                                                current: app.cube3d.active_face_slot.offset,
                                                min: -4,
                                                max: 4,
                                                step: 0.1,
                                                precision: 2,
                                            ) => app.cube3d_set_active_face_material(
                                                app.cube3d.active_face,
                                                app.cube3d.active_face_slot.mode,
                                                app.cube3d.active_face_slot.color_hex,
                                                app.cube3d.active_face_slot.gradient_start_hex,
                                                app.cube3d.active_face_slot.gradient_end_hex,
                                                app.cube3d.active_face_slot.repeat,
                                                app.cube3d.active_face_slot.offset,
                                            )
                                        }
                                    }
                                }
                            }
                            // 18 Material presets quick chips (matching assets/cube_3d_text/materials/index.json)
                            Flow(gap: 4) {
                                Button(id: mp_1, label: tr! { "zh-Hans" => "默认灰白", "zh-Hant" => "預設灰白", "en" => "Default", "ja" => "デフォルト", "ko" => "기본" }, variant: sharp_micro) => app.cube3d_apply_material_preset("default")
                                Button(id: mp_2, label: tr! { "zh-Hans" => "红渐变", "zh-Hant" => "紅漸層", "en" => "Red Grad", "ja" => "赤グラデ", "ko" => "레드" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_red")
                                Button(id: mp_3, label: tr! { "zh-Hans" => "橙渐变", "zh-Hant" => "橙漸層", "en" => "Orange", "ja" => "橙グラデ", "ko" => "오렌지" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_orange")
                                Button(id: mp_4, label: tr! { "zh-Hans" => "绿渐变", "zh-Hant" => "綠漸層", "en" => "Green", "ja" => "緑グラデ", "ko" => "그린" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_green")
                                Button(id: mp_5, label: tr! { "zh-Hans" => "青渐变", "zh-Hant" => "青漸層", "en" => "Cyan", "ja" => "青緑グラデ", "ko" => "시안" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_cyan")
                                Button(id: mp_6, label: tr! { "zh-Hans" => "蓝渐变", "zh-Hant" => "藍漸層", "en" => "Blue", "ja" => "青グラデ", "ko" => "블루" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_blue")
                                Button(id: mp_7, label: tr! { "zh-Hans" => "紫渐变", "zh-Hant" => "紫漸層", "en" => "Purple", "ja" => "紫グラデ", "ko" => "퍼플" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_purple")
                                Button(id: mp_8, label: tr! { "zh-Hans" => "粉渐变", "zh-Hant" => "粉漸層", "en" => "Pink", "ja" => "ピンク", "ko" => "핑크" }, variant: sharp_micro) => app.cube3d_apply_material_preset("gradient_pink")
                                Button(id: mp_9, label: tr! { "zh-Hans" => "基岩预览", "zh-Hant" => "基岩預覽", "en" => "Bedrock", "ja" => "Bedrock", "ko" => "베드락" }, variant: sharp_micro) => app.cube3d_apply_material_preset("bedrock_preview")
                                Button(id: mp_10, label: tr! { "zh-Hans" => "教育版", "zh-Hant" => "教育版", "en" => "Education", "ja" => "教育版", "ko" => "교육용" }, variant: sharp_micro) => app.cube3d_apply_material_preset("education")
                                Button(id: mp_11, label: tr! { "zh-Hans" => "雪地", "zh-Hant" => "雪地", "en" => "Snow", "ja" => "雪", "ko" => "눈" }, variant: sharp_micro) => app.cube3d_apply_material_preset("snow")
                                Button(id: mp_12, label: tr! { "zh-Hans" => "樱花", "zh-Hant" => "櫻花", "en" => "Cherry", "ja" => "桜", "ko" => "벚꽃" }, variant: sharp_micro) => app.cube3d_apply_material_preset("cherry")
                                Button(id: mp_13, label: tr! { "zh-Hans" => "草方块", "zh-Hant" => "草方塊", "en" => "Grass", "ja" => "草ブロック", "ko" => "잔디" }, variant: sharp_micro) => app.cube3d_apply_material_preset("grass")
                                Button(id: mp_14, label: tr! { "zh-Hans" => "大气", "zh-Hant" => "大氣", "en" => "Atmosphere", "ja" => "大気", "ko" => "대기" }, variant: sharp_micro) => app.cube3d_apply_material_preset("atmosphere")
                                Button(id: mp_15, label: tr! { "zh-Hans" => "冬霜", "zh-Hant" => "冬霜", "en" => "Winter", "ja" => "冬", "ko" => "겨울" }, variant: sharp_micro) => app.cube3d_apply_material_preset("winter")
                                Button(id: mp_16, label: tr! { "zh-Hans" => "水晶", "zh-Hant" => "水晶", "en" => "Crystal", "ja" => "クリスタル", "ko" => "크리스탈" }, variant: sharp_micro) => app.cube3d_apply_material_preset("crystal")
                                Button(id: mp_17, label: tr! { "zh-Hans" => "深暗之域", "zh-Hant" => "深暗之域", "en" => "Deep Dark", "ja" => "ディープダーク", "ko" => "딥 다크" }, variant: sharp_micro) => app.cube3d_apply_material_preset("deepdark")
                                Button(id: mp_18, label: tr! { "zh-Hans" => "裂纹石", "zh-Hant" => "裂紋石", "en" => "Cracked", "ja" => "ひび割れ", "ko" => "균열" }, variant: sharp_micro) => app.cube3d_apply_material_preset("cracked")
                            }
                            Row(gap: 8, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "导入 TTF/OTF 字体",
                                        "zh-Hant" => "匯入 TTF/OTF 字體",
                                        "en" => "Import TTF/OTF Font",
                                        "ja" => "TTF/OTF フォント読込",
                                        "ko" => "TTF/OTF 글꼴 가져오기"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "加载本地字库文件并转换为 3D 轮廓，供当前与后续对象选用。",
                                        "zh-Hant" => "載入本機字庫檔案並轉換為 3D 輪廓，供目前與後續物件選用。",
                                        "en" => "Load a local font file and convert its glyphs into 3D contours for any text object.",
                                        "ja" => "ローカルのフォントファイルを読み込み、3D テキストの輪郭へ変換します。",
                                        "ko" => "로컬 글꼴 파일을 불러와 3D 텍스트 윤곽으로 변환해 사용합니다."
                                    },
                                ) {
                                    Button(
                                        id: c3d_ttf,
                                        label: tr! { "zh-Hans" => "导入 TTF/OTF 字体…", "zh-Hant" => "匯入 TTF/OTF 字體…", "en" => "Import TTF/OTF…", "ja" => "TTF/OTF 変換…", "ko" => "TTF/OTF 가져오기…" },
                                        pick: draft.cube3d_ttf_file,
                                        files: ".ttf .otf",
                                        variant: sharp_btn,
                                    ) => draft.pick_trigger.toggle()
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "导入工作区 JSON",
                                        "zh-Hant" => "匯入工作區 JSON",
                                        "en" => "Import Workspace JSON",
                                        "ja" => "ワークスペース読込",
                                        "ko" => "작업공간 JSON 가져오기"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "从 JSON 文件恢复完整的多对象排版、相机视角与全部材质配置。",
                                        "zh-Hant" => "從 JSON 檔案還原完整的多物件排版、相機視角與全部材質配置。",
                                        "en" => "Restore multi-object layout, camera angles, and material settings from a JSON file.",
                                        "ja" => "JSON ファイルから複数テキストの配置・カメラ・材質設定を丸ごと復元します。",
                                        "ko" => "JSON 파일에서 다중 객체 배치, 카메라 시점 및 전체 재질 설정을 복원합니다."
                                    },
                                ) {
                                    Button(
                                        id: c3d_ws_in,
                                        label: tr! { "zh-Hans" => "导入工作区 JSON…", "zh-Hant" => "匯入工作區 JSON…", "en" => "Import Workspace…", "ja" => "ワークスペース読込…", "ko" => "작업공간 가져오기…" },
                                        pick: draft.cube3d_json_in,
                                        files: ".json",
                                        variant: sharp_btn,
                                    ) => draft.pick_trigger.toggle()
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "导出工作区 JSON",
                                        "zh-Hant" => "匯出工作區 JSON",
                                        "en" => "Export Workspace JSON",
                                        "ja" => "ワークスペース書出",
                                        "ko" => "작업공간 JSON 내보내기"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "将当前 3D 场景中的文字、变换与材质保存为可复用的工程 JSON。",
                                        "zh-Hant" => "將目前 3D 場景中的文字、變換與材質儲存為可重複使用的專案 JSON。",
                                        "en" => "Save all 3D text objects, transforms, and materials as a reusable JSON project.",
                                        "ja" => "現在の 3D テキスト配置・変換・材質設定を JSON として保存します。",
                                        "ko" => "현재 3D 장면의 텍스트, 변환 및 재질 설정을 재사용 가능한 JSON으로 저장합니다."
                                    },
                                ) {
                                    Button(
                                        id: c3d_ws_out,
                                        label: tr! { "zh-Hans" => "导出工作区 JSON…", "zh-Hant" => "匯出工作區 JSON…", "en" => "Export Workspace…", "ja" => "ワークスペース書出…", "ko" => "작업공간 내보내기…" },
                                        save: draft.export_cube3d_json_path,
                                        suggested_name: tr! { "zh-Hans" => "cube3d_workspace.json", "zh-Hant" => "cube3d_workspace.json", "en" => "cube3d_workspace.json", "ja" => "cube3d_workspace.json", "ko" => "cube3d_workspace.json" },
                                        variant: sharp_btn,
                                    ) => app.cube3d_export_workspace_json(draft.export_cube3d_json_path)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "导出材质 JSON",
                                        "zh-Hant" => "匯出材質 JSON",
                                        "en" => "Export Material JSON",
                                        "ja" => "マテリアル書出",
                                        "ko" => "재질 JSON 내보내기"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "仅导出当前对象的 7 面材质配色方案，便于跨作品快速复用。",
                                        "zh-Hant" => "僅匯出目前物件的 7 面材質配色方案，便於跨作品快速重複使用。",
                                        "en" => "Export only the active object's 7-face material scheme for reuse across projects.",
                                        "ja" => "選択中オブジェクトの 7 面材質設定のみを JSON として書き出します。",
                                        "ko" => "선택한 객체의 7면 재질 배색만 JSON으로 저장해 다른 작품에 재사용합니다."
                                    },
                                ) {
                                    Button(
                                        id: c3d_mat_out,
                                        label: tr! { "zh-Hans" => "导出材质 JSON…", "zh-Hant" => "匯出材質 JSON…", "en" => "Export Material…", "ja" => "マテリアル書出…", "ko" => "재질 내보내기…" },
                                        save: draft.export_cube3d_json_path,
                                        suggested_name: tr! { "zh-Hans" => "cube3d_material.json", "zh-Hant" => "cube3d_material.json", "en" => "cube3d_material.json", "ja" => "cube3d_material.json", "ko" => "cube3d_material.json" },
                                        variant: sharp_btn,
                                    ) => app.cube3d_export_material_json(draft.export_cube3d_json_path)
                                }
                            }
                        }

                        Divider

                        // Export options (PNG / GLB / glTF / OBJ / STL)
                        Column(gap: 6) {
                            Text(
                                content: tr! { "zh-Hans" => "渲染与模型导出", "zh-Hant" => "算繪與模型匯出", "en" => "Render & Model Export", "ja" => "レンダリング・書き出し", "ko" => "렌더링 및 모델 내보내기" },
                                style: caption,
                                bold: true,
                                lines: 1,
                            )
                            Row(gap: 10, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "透明背景",
                                        "zh-Hant" => "透明背景",
                                        "en" => "Transparent Background",
                                        "ja" => "背景透過",
                                        "ko" => "투명 배경"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "导出或落层时去除背景色并保留 Alpha 通道，方便直接叠加合成。",
                                        "zh-Hant" => "匯出或落層時去除背景色並保留 Alpha 色版，方便直接疊加合成。",
                                        "en" => "Render with an alpha channel instead of a backdrop for effortless layer compositing.",
                                        "ja" => "背景色を抜いてアルファチャンネル付きで書き出し、合成しやすくします。",
                                        "ko" => "배경색을 제거하고 알파 채널을 유지해 레이어 합성에 바로 사용할 수 있습니다."
                                    },
                                ) {
                                    Switch(id: c3d_trans, label: tr! { "zh-Hans" => "透明背景", "zh-Hant" => "透明背景", "en" => "Transparent", "ja" => "背景透過", "ko" => "투명 배경" }, checked: app.cube3d.transparent_bg, style: checkbox) => app.cube3d_set_export_flags(app.cube3d.transparent_bg, app.cube3d.ssaa_2x, app.cube3d.trim_transparent)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "2×2 超采样抗锯齿",
                                        "zh-Hant" => "2×2 超取樣抗鋸齒",
                                        "en" => "2×2 Supersampling (SSAA)",
                                        "ja" => "2×2 スーパーサンプリング",
                                        "ko" => "2×2 슈퍼샘플링(SSAA)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "以 2 倍长宽渲染再下采样，显著消除 3D 斜边锯齿但耗时略增。",
                                        "zh-Hant" => "以 2 倍長寬算繪再降取樣，顯著消除 3D 斜邊鋸齒但耗時略增。",
                                        "en" => "Render at 2× resolution and downsample for crisp 3D edges at a slight speed cost.",
                                        "ja" => "2 倍解像度で描画して縮小し、3D の斜線ジャギーを滑らかに抑えます。",
                                        "ko" => "2배 해상도로 렌더링 후 축소해 3D 외곽 계단 현상을 크게 줄입니다."
                                    },
                                ) {
                                    Switch(id: c3d_ssaa, label: tr! { "zh-Hans" => "2×2 SSAA", "zh-Hant" => "2×2 SSAA", "en" => "2×2 SSAA", "ja" => "2×2 SSAA", "ko" => "2×2 SSAA" }, checked: app.cube3d.ssaa_2x, style: checkbox) => app.cube3d_set_export_flags(app.cube3d.transparent_bg, app.cube3d.ssaa_2x, app.cube3d.trim_transparent)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "自动裁边",
                                        "zh-Hant" => "自動裁邊",
                                        "en" => "Trim Transparent Margin",
                                        "ja" => "余白トリミング",
                                        "ko" => "여백 자동 자르기"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "导出前自动裁去四周完全透明的多余留白，紧贴文字边界输出。",
                                        "zh-Hant" => "匯出前自動裁去四周完全透明的多餘留白，緊貼文字邊界輸出。",
                                        "en" => "Automatically crop empty transparent padding around the rendered 3D text bounds.",
                                        "ja" => "周囲の完全透過な余白を自動で切り抜き、文字境界に密着させて出力します。",
                                        "ko" => "내보내기 전 사방의 투명한 빈 여백을 자동으로 잘라내 글자에 맞춥니다."
                                    },
                                ) {
                                    Switch(id: c3d_trim, label: tr! { "zh-Hans" => "自动裁边", "zh-Hant" => "自動裁邊", "en" => "Trim Alpha", "ja" => "余白トリミング", "ko" => "여백 자동 자르기" }, checked: app.cube3d.trim_transparent, style: checkbox) => app.cube3d_set_export_flags(app.cube3d.transparent_bg, app.cube3d.ssaa_2x, app.cube3d.trim_transparent)
                                }
                                Spacer
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "导出格式",
                                        "zh-Hant" => "匯出格式",
                                        "en" => "Export Format",
                                        "ja" => "書き出し形式",
                                        "ko" => "내보내기 형식"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "选择输出 PNG 渲染图，或 GLB/glTF/OBJ/STL 3D 模型。",
                                        "zh-Hant" => "選擇輸出 PNG 算繪圖，或 GLB/glTF/OBJ/STL 3D 模型。",
                                        "en" => "Choose between a rendered PNG image or 3D mesh formats (GLB, glTF, OBJ, STL).",
                                        "ja" => "PNG レンダリング画像、または GLB/glTF/OBJ/STL の 3D モデル形式を選択します。",
                                        "ko" => "PNG 렌더링 이미지 또는 GLB/glTF/OBJ/STL 3D 메시 형식을 선택합니다."
                                    },
                                ) {
                                    Picker(id: c3d_exp_fmt, label: tr! { "zh-Hans" => "导出格式", "zh-Hant" => "匯出格式", "en" => "Format", "ja" => "形式", "ko" => "형식" }, value: draft.cube3d_export_format, style: segmented, label_hidden: true)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "导出渲染或模型",
                                        "zh-Hant" => "匯出算繪或模型",
                                        "en" => "Export Render or Mesh",
                                        "ja" => "ファイルへ書き出し",
                                        "ko" => "파일 내보내기"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "按选定格式将当前 3D 艺术字保存到本地磁盘。",
                                        "zh-Hant" => "按選定格式將目前 3D 藝術字儲存至本機磁碟。",
                                        "en" => "Save the current 3D text to disk using the selected image or 3D model format.",
                                        "ja" => "選択した形式で現在の 3D テキストをローカルに保存します。",
                                        "ko" => "선택한 형식으로 현재 3D 아트 텍스트를 로컬 디스크에 저장합니다."
                                    },
                                ) {
                                    Button(
                                        id: c3d_export_btn,
                                        label: tr! { "zh-Hans" => "导出文件…", "zh-Hant" => "匯出檔案…", "en" => "Export…", "ja" => "書き出し…", "ko" => "내보내기…" },
                                        save: draft.export_cube3d_path,
                                        suggested_name: tr! { "zh-Hans" => "art_text.png", "zh-Hant" => "art_text.png", "en" => "art_text.png", "ja" => "art_text.png", "ko" => "art_text.png" },
                                        variant: sharp_primary,
                                    ) => app.cube3d_export_file(draft.cube3d_export_format, draft.export_cube3d_path)
                                }
                            }
                        }
                    }
                }

                Divider
                Row(gap: 8, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "刷新 3D 预览",
                            "zh-Hant" => "重新整理 3D 預覽",
                            "en" => "Render 3D Preview",
                            "ja" => "プレビューを更新",
                            "ko" => "3D 미리보기 갱신"
                        },
                        detail: tr! {
                            "zh-Hans" => "立即重新光栅化当前视角与材质参数，更新上方预览画面。",
                            "zh-Hant" => "立即重新光柵化目前視角與材質參數，更新上方預覽畫面。",
                            "en" => "Re-render the scene with the latest camera, geometry, and material settings.",
                            "ja" => "最新のカメラ・形状・材質設定で 3D プレビューを再描画します。",
                            "ko" => "최신 카메라, 형태 및 재질 설정으로 상단 미리보기를 다시 렌더링합니다."
                        },
                    ) {
                        Button(
                            id: c3d_render,
                            label: tr! { "zh-Hans" => "刷新预览", "zh-Hant" => "重新整理預覽", "en" => "Render Preview", "ja" => "プレビュー更新", "ko" => "미리보기 갱신" },
                            variant: sharp_btn,
                        ) => app.cube3d_render_preview()
                    }
                    Spacer
                    Button(
                        id: c3d_close,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                        role: cancel,
                        variant: sharp_btn,
                    ) => app.close_dialog()
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "落层渲染到画布",
                            "zh-Hant" => "落層算繪到畫布",
                            "en" => "Insert as Canvas Layer",
                            "ja" => "キャンバスへレイヤー挿入",
                            "ko" => "캔버스 레이어로 삽입"
                        },
                        detail: tr! {
                            "zh-Hans" => "将当前 3D 艺术字按设定渲染为位图并作为新图层插入当前画布。",
                            "zh-Hant" => "將目前 3D 藝術字按設定算繪為點陣圖並作為新圖層插入目前畫布。",
                            "en" => "Render the 3D text with current flags and place it onto a new layer in the canvas.",
                            "ja" => "現在の設定で 3D テキストをラスタライズし、新規レイヤーとして画布に配置します。",
                            "ko" => "현재 설정대로 3D 텍스트를 렌더링해 캔버스의 새 레이어로 삽입합니다."
                        },
                    ) {
                        Button(
                            id: c3d_insert_layer,
                            label: tr! { "zh-Hans" => "插入画布图层", "zh-Hant" => "插入畫布圖層", "en" => "Insert as Layer", "ja" => "レイヤーに挿入", "ko" => "레이어로 삽입" },
                            prominence: prominent,
                            variant: sharp_primary,
                        ) => app.cube3d_insert_to_canvas_layer()
                    }
                }
            }
            }
        } => app.close_dialog()
    }
}

/// 10. Minecraft Bedrock 3D Model & Offline Bake modal.
#[component]
pub fn bedrock_bake_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 720, height: 640, cover: compact) {
            Stack(variant: modal_surface) {
            Column(gap: 10, padding: 18) {
                Text(
                    content: tr! { "zh-Hans" => "Bedrock 3D 模型与离线烘焙", "zh-Hant" => "Bedrock 3D 模型與離線烘焙", "en" => "Bedrock 3D Offline Bake Studio", "ja" => "Bedrock 3D オフラインベイク", "ko" => "Bedrock 3D 오프라인 베이크" },
                    style: headline,
                )
                Divider

                ScrollView {
                    Column(gap: 12) {
                        Row(gap: 12, align: top) {
                            Image(
                                source: app.bedrock.bake.last_baked_url,
                                width: 340,
                                height: 220,
                                fit: contain,
                                label: tr! { "zh-Hans" => "离线烘焙预览", "zh-Hant" => "離線烘焙預覽", "en" => "Bake Preview", "ja" => "ベイクプレビュー", "ko" => "베이크 미리보기" },
                            )
                            Column(gap: 8) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "Bedrock 模型类型",
                                        "zh-Hant" => "Bedrock 模型類型",
                                        "en" => "Bedrock Model Type",
                                        "ja" => "Bedrock モデル種別",
                                        "ko" => "Bedrock 모델 종류"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "切换内置 Steve、Alex、方块或外部导入的基岩版几何模型。",
                                        "zh-Hant" => "切換內建 Steve、Alex、方塊或外部匯入的基岩版幾何模型。",
                                        "en" => "Switch between built-in Steve, Alex, Cube, or an imported Bedrock geometry model.",
                                        "ja" => "内蔵の Steve・Alex・ブロック、または読み込んだ Bedrock 幾何モデルを切り替えます。",
                                        "ko" => "기본 Steve, Alex, 블록 또는 가져온 베드락 지오메트리 모델 간에 전환합니다."
                                    },
                                ) {
                                    Picker(
                                        id: bk_model,
                                        label: tr! { "zh-Hans" => "模型", "zh-Hant" => "模型", "en" => "Model", "ja" => "モデル", "ko" => "모델" },
                                        selected: app.bedrock.model_kind,
                                        style: segmented,
                                    ) => app.select_bedrock_model(app.bedrock.model_kind)
                                }
                                Row(gap: 6, align: center) {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "姿态与动画预设",
                                            "zh-Hant" => "姿態與動畫預設",
                                            "en" => "Poses & Animations",
                                            "ja" => "ポーズ・アニメーション",
                                            "ko" => "포즈 및 애니메이션 프리셋"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "从 42 组动作与静态姿势中挑选目标姿态，用于参考或离线烘焙。",
                                            "zh-Hant" => "從 42 組動作與靜態姿勢中挑選目標姿態，用於參考或離線烘焙。",
                                            "en" => "Choose from 42 built-in poses and animation stances for reference or offline baking.",
                                            "ja" => "42 種類のポーズやモーションから参照・オフラインベイク用の姿勢を選択します。",
                                            "ko" => "42가지 포즈와 애니메이션 동작 중 참고 또는 오프라인 베이크용 자세를 선택합니다."
                                        },
                                    ) {
                                        Picker(
                                            id: bk_anim,
                                            label: tr! { "zh-Hans" => "42 组姿态与动画", "zh-Hant" => "42 組姿態與動畫", "en" => "Poses & Animations", "ja" => "ポーズ・アニメーション", "ko" => "포즈 및 애니메이션" },
                                            selected: app.bedrock.active_animation,
                                            items: app.bedrock.animations,
                                            key: name,
                                            item_label: name,
                                            style: menu,
                                        ) => app.select_bedrock_animation(app.bedrock.active_animation)
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "导入基岩模型 JSON",
                                            "zh-Hant" => "匯入基岩模型 JSON",
                                            "en" => "Import Bedrock JSON",
                                            "ja" => "Bedrock モデル JSON 読込",
                                            "ko" => "베드락 모델 JSON 가져오기"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "加载自定义基岩版几何体 JSON 文件，用于实时预览与离线烘焙。",
                                            "zh-Hant" => "載入自訂基岩版幾何體 JSON 檔案，用於即時預覽與離線烘焙。",
                                            "en" => "Load a custom Minecraft Bedrock geometry JSON file for preview and offline baking.",
                                            "ja" => "カスタムの Minecraft Bedrock ジオメトリ JSON を読み込んで表示・ベイクします。",
                                            "ko" => "사용자 지정 Minecraft Bedrock 지오메트리 JSON 파일을 불러와 렌더링합니다."
                                        },
                                    ) {
                                        Button(
                                            id: bk_json,
                                            label: tr! { "zh-Hans" => "导入 JSON…", "zh-Hant" => "匯入 JSON…", "en" => "Import JSON…", "ja" => "JSON 読込…", "ko" => "JSON 가져오기…" },
                                            pick: draft.bedrock_json_file,
                                            files: ".json",
                                            variant: sharp_btn,
                                        ) => draft.pick_trigger.toggle()
                                    }
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "多视图模式",
                                        "zh-Hant" => "多檢視模式",
                                        "en" => "Multi-View Mode",
                                        "ja" => "マルチビュー設定",
                                        "ko" => "다중 뷰포트 모드"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "在单视图、四视图与六视图间切换，一次性输出多角度正交参考。",
                                        "zh-Hant" => "在單檢視、四檢視與六檢視間切換，一次性輸出多角度正交參考。",
                                        "en" => "Switch between Single, Quad, and Six-View layouts to bake multi-angle sheets at once.",
                                        "ja" => "単一・4 面・6 面ビューを切り替え、多角度の三面図・六面図をまとめて出力します。",
                                        "ko" => "단일, 4분할, 6면 뷰를 전환해 여러 각도의 참고 이미지를 한 번에 출력합니다."
                                    },
                                ) {
                                    Picker(
                                        id: bk_vmode,
                                        label: tr! { "zh-Hans" => "多视图", "zh-Hant" => "多檢視", "en" => "Viewport", "ja" => "ビュー", "ko" => "뷰포트" },
                                        selected: app.bedrock.view_mode,
                                        style: segmented,
                                    ) => app.set_bedrock_view_mode(app.bedrock.view_mode)
                                }
                            }
                        }

                        Divider

                        Form {
                            Section(title: tr! { "zh-Hans" => "渲染预设与光照", "zh-Hant" => "算繪預設與光照", "en" => "Renderer & Lighting", "ja" => "レンダラーとライティング", "ko" => "렌더러 및 조명" }) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "烘焙渲染预设",
                                        "zh-Hant" => "烘焙算繪預設",
                                        "en" => "Bake Render Preset",
                                        "ja" => "ベイクプリセット",
                                        "ko" => "베이크 렌더 프리셋"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "切换普通实时、官方宣传片高对比光效或 Cycles 写实路径追踪风格。",
                                        "zh-Hant" => "切換普通即時、官方宣傳片高對比光效或 Cycles 寫實路徑追蹤風格。",
                                        "en" => "Choose Normal (fast preview), Cinematic (trailer lighting), or Cycles (realistic path-traced look).",
                                        "ja" => "通常（高速）・シネマティック（公式PV風）・Cycles（写実光影）を切り替えます。",
                                        "ko" => "일반(고속), 시네마틱(공식 트레일러 광원), Cycles(사실적 경로 추적) 중 선택합니다."
                                    },
                                ) {
                                    Picker(
                                        id: bk_preset,
                                        label: tr! { "zh-Hans" => "烘焙预设", "zh-Hant" => "烘焙預設", "en" => "Preset", "ja" => "プリセット", "ko" => "프리셋" },
                                        selected: app.bedrock.bake.preset,
                                        style: segmented,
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
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "24h 昼夜时间",
                                        "zh-Hant" => "24h 晝夜時間",
                                        "en" => "Time of Day (0–24h)",
                                        "ja" => "24 時間ライティング",
                                        "ko" => "24시간 낮/밤 시간대"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "调节场景太阳高度与天光色温（0–24 时），模拟黎明、正午到夜晚。",
                                        "zh-Hant" => "調節場景太陽高度與天光色溫（0–24 時），模擬黎明、正午到夜晚。",
                                        "en" => "Adjust sun elevation and sky color temperature from dawn and noon to night.",
                                        "ja" => "時刻（0〜24 時）に応じて太陽角度と空の色温度を朝・昼・夜へ変化させます。",
                                        "ko" => "0~24시 시간대에 맞춰 태양 각도와 하늘 색온도를 새벽·정오·밤으로 조절합니다."
                                    },
                                ) {
                                    Slider(
                                        id: bk_time,
                                        label: tr! { "zh-Hans" => "24h 昼夜时间", "zh-Hant" => "24h 晝夜時間", "en" => "Time of Day (0–24h)", "ja" => "時刻 (0–24h)", "ko" => "시간대 (0–24h)" },
                                        current: app.bedrock.bake.time_hours,
                                        continuous: true,
                                        min: 0,
                                        max: 24,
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
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "昼夜动画循环",
                                        "zh-Hant" => "晝夜動畫循環",
                                        "en" => "Animate Day-Night Cycle",
                                        "ja" => "昼夜サイクル再生",
                                        "ko" => "낮/밤 시간 애니메이션"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "开启后按时间轴循环演进昼夜光照，便于预览不同时段光影变化。",
                                        "zh-Hant" => "開啟後按時間軸循環演進晝夜光照，便於預覽不同時段光影變化。",
                                        "en" => "Continuously advance time-of-day lighting to preview shadow and color transitions.",
                                        "ja" => "時刻を自動で循環させ、時間帯ごとの光と影の変化を連続プレビューします。",
                                        "ko" => "시간대 조명을 순환 재생해 다양한 시간대의 빛과 그림자 변화를 미리 봅니다."
                                    },
                                ) {
                                    Switch(
                                        id: bk_anim_t,
                                        label: tr! { "zh-Hans" => "昼夜动画循环", "zh-Hant" => "晝夜動畫循環", "en" => "Animate Time", "ja" => "時間アニメーション", "ko" => "시간 애니메이션" },
                                        checked: app.bedrock.bake.animate_time,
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
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "体积云",
                                            "zh-Hant" => "體積雲",
                                            "en" => "Volumetric Clouds",
                                            "ja" => "ボリューム雲",
                                            "ko" => "볼륨 구름"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "在背景天空中渲染方块风格体积云层，增强场景纵深氛围。",
                                            "zh-Hant" => "在背景天空中算繪方塊風格體積雲層，增強場景縱深氛圍。",
                                            "en" => "Render blocky volumetric clouds across the sky dome to add atmospheric depth.",
                                            "ja" => "背景の空にブロック調の立体雲を描画し、シーンの奥行きを演出します。",
                                            "ko" => "배경 하늘에 블록 스타일 입체 구름을 렌더링해 공간감과 분위기를 더합니다."
                                        },
                                    ) {
                                        Switch(
                                            id: bk_clouds,
                                            label: tr! { "zh-Hans" => "体积云", "zh-Hant" => "體積雲", "en" => "Clouds", "ja" => "雲", "ko" => "구름" },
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
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "天空环境",
                                            "zh-Hant" => "天空環境",
                                            "en" => "Sky Backdrop",
                                            "ja" => "空の背景",
                                            "ko" => "하늘 배경"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "启用程序化天空穹顶与昼夜渐变背景；透明输出时可按需关闭。",
                                            "zh-Hant" => "啟用程序化天空穹頂與晝夜漸層背景；透明輸出時可按需關閉。",
                                            "en" => "Render a procedural day-night sky dome; disable when exporting isolated cutouts.",
                                            "ja" => "時刻に応じたプロシージャルな空を描画します。切り抜き時はオフにできます。",
                                            "ko" => "시간대에 따른 절차적 하늘 돔을 렌더링합니다. 투명 출력 시 끌 수 있습니다."
                                        },
                                    ) {
                                        Switch(
                                            id: bk_sky,
                                            label: tr! { "zh-Hans" => "天空", "zh-Hant" => "天空", "en" => "Sky", "ja" => "空", "ko" => "하늘" },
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
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "地面投影",
                                            "zh-Hant" => "地面投影",
                                            "en" => "Ground Shadow Plane",
                                            "ja" => "地面と落ち影",
                                            "ko" => "지면 그림자"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "在模型脚下生成接收阴影的地面平面，呈现更扎实的立体接触影。",
                                            "zh-Hant" => "在模型腳下產生接收陰影的地面平面，呈現更紮實的立體接觸影。",
                                            "en" => "Add a shadow-catching ground plane beneath the model for grounded contact shadows.",
                                            "ja" => "モデルの足元に影を受ける地面を配置し、接地感のある立体表現にします。",
                                            "ko" => "모델 발아래 그림자를 받는 지면을 생성해 안정적인 접촉 그림자를 표현합니다."
                                        },
                                    ) {
                                        Switch(
                                            id: bk_ground,
                                            label: tr! { "zh-Hans" => "地面投影", "zh-Hant" => "地面投影", "en" => "Ground", "ja" => "地面", "ko" => "지면" },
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
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "透明背景",
                                            "zh-Hant" => "透明背景",
                                            "en" => "Transparent Background",
                                            "ja" => "透過背景",
                                            "ko" => "투명 배경"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "输出带 Alpha 通道的透明底图，便于直接叠入插画或立绘工程。",
                                            "zh-Hant" => "輸出帶 Alpha 色版的透明底圖，便於直接疊入插畫或立繪專案。",
                                            "en" => "Bake with an alpha channel so the rendered model composites cleanly into illustrations.",
                                            "ja" => "アルファチャンネル付きの透過 PNG として出力し、イラストへ重ねやすくします。",
                                            "ko" => "알파 채널이 포함된 투명 배경으로 출력해 일러스트에 바로 합성할 수 있습니다."
                                        },
                                    ) {
                                        Switch(
                                            id: bk_trans,
                                            label: tr! { "zh-Hans" => "透明背景", "zh-Hant" => "透明背景", "en" => "Transparent", "ja" => "透過", "ko" => "투명" },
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
                                    }
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "烘焙亮度",
                                        "zh-Hant" => "烘焙亮度",
                                        "en" => "Bake Brightness",
                                        "ja" => "ベイクの明るさ",
                                        "ko" => "베이크 밝기"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "整体提亮或压暗渲染成片曝光（0.2–2.5），数值越高画面越明亮。",
                                        "zh-Hant" => "整體提亮或壓暗算繪成片曝光（0.2–2.5），數值越高畫面越明亮。",
                                        "en" => "Adjust overall output exposure (0.2–2.5); higher values brighten the baked render.",
                                        "ja" => "出力画像の全体的な露出を調整します（0.2〜2.5）。高いほど明るくなります。",
                                        "ko" => "렌더링 결과물의 전체 노출을 조절합니다(0.2~2.5). 값이 클수록 밝아집니다."
                                    },
                                ) {
                                    Slider(
                                        id: bk_bright,
                                        label: tr! { "zh-Hans" => "亮度", "zh-Hant" => "亮度", "en" => "Brightness", "ja" => "明るさ", "ko" => "밝기" },
                                        current: app.bedrock.bake.brightness,
                                        continuous: true,
                                        min: 0.2,
                                        max: 2.5,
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
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "烘焙对比度",
                                        "zh-Hant" => "烘焙對比度",
                                        "en" => "Bake Contrast",
                                        "ja" => "ベイクのコントラスト",
                                        "ko" => "베이크 대비"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "增强或柔化明暗反差（0.2–2.5），数值越高阴影与高光越分明。",
                                        "zh-Hant" => "增強或柔化明暗反差（0.2–2.5），數值越高陰影與高光越分明。",
                                        "en" => "Control light-to-shadow separation (0.2–2.5); higher values make highlights and shadows punchier.",
                                        "ja" => "明暗のメリハリを調整します（0.2〜2.5）。高いほど光影差が強調されます。",
                                        "ko" => "명암 대비를 조절합니다(0.2~2.5). 값이 클수록 하이라이트와 그림자가 또렷해집니다."
                                    },
                                ) {
                                    Slider(
                                        id: bk_contrast,
                                        label: tr! { "zh-Hans" => "对比度", "zh-Hant" => "對比度", "en" => "Contrast", "ja" => "コントラスト", "ko" => "대비" },
                                        current: app.bedrock.bake.contrast,
                                        continuous: true,
                                        min: 0.2,
                                        max: 2.5,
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
                            Section(title: tr! { "zh-Hans" => "输出分辨率 (最高 8192 px)", "zh-Hant" => "輸出解析度 (最高 8192 px)", "en" => "Resolution (up to 8192 px)", "ja" => "解像度 (最大 8192 px)", "ko" => "해상도 (최대 8192 px)" }) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "离线烘焙分辨率",
                                        "zh-Hant" => "離線烘焙解析度",
                                        "en" => "Offline Bake Resolution",
                                        "ja" => "オフラインベイク解像度",
                                        "ko" => "오프라인 베이크 해상도"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "选择 HD 至 4K 预设或自定义宽高（最高 8192 px）输出成图。",
                                        "zh-Hant" => "選擇 HD 至 4K 預設或自訂寬高（最高 8192 px）輸出成圖。",
                                        "en" => "Pick HD, FHD, QHD, 4K, or Custom dimensions (up to 8192 px) for offline rendering.",
                                        "ja" => "HD・FHD・QHD・4K、または最大 8192 px のカスタム解像度を指定します。",
                                        "ko" => "HD, FHD, QHD, 4K 또는 최대 8192 px 사용자 지정 해상도를 선택합니다."
                                    },
                                ) {
                                    Picker(
                                        id: bk_res,
                                        label: tr! { "zh-Hans" => "分辨率", "zh-Hant" => "解析度", "en" => "Resolution", "ja" => "解像度", "ko" => "해상도" },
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
                                }
                                if app.bedrock.bake.resolution == BakeResolution::Custom {
                                    Row(gap: 8, align: center) {
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "自定义烘焙宽度",
                                                "zh-Hant" => "自訂烘焙寬度",
                                                "en" => "Custom Bake Width",
                                                "ja" => "カスタムベイク幅",
                                                "ko" => "사용자 지정 베이크 너비"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "设定离线渲染成图的横向像素宽度（64–8192 px），越高越精细。",
                                                "zh-Hant" => "設定離線算繪成圖的橫向像素寬度（64–8192 px），越高越精細。",
                                                "en" => "Set the horizontal output width in pixels (64–8192 px) for custom offline bakes.",
                                                "ja" => "オフライン出力の横幅ピクセル数（64〜8192 px）を設定します。",
                                                "ko" => "오프라인 렌더링 결과물의 가로 픽셀 너비(64~8192 px)를 지정합니다."
                                            },
                                        ) {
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
                                        }
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "自定义烘焙高度",
                                                "zh-Hant" => "自訂烘焙高度",
                                                "en" => "Custom Bake Height",
                                                "ja" => "カスタムベイク高さ",
                                                "ko" => "사용자 지정 베이크 높이"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "设定离线渲染成图的纵向像素高度（64–8192 px），越高越耗时。",
                                                "zh-Hant" => "設定離線算繪成圖的縱向像素高度（64–8192 px），越高越耗時。",
                                                "en" => "Set the vertical output height in pixels (64–8192 px); larger sizes take longer to render.",
                                                "ja" => "オフライン出力の縦幅ピクセル数（64〜8192 px）を設定します。",
                                                "ko" => "오프라인 렌더링 결과물의 세로 픽셀 높이(64~8192 px)를 지정합니다."
                                            },
                                        ) {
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

                Divider
                Row(gap: 8, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "生成烘焙预览",
                            "zh-Hant" => "產生烘焙預覽",
                            "en" => "Render Bake Preview",
                            "ja" => "ベイクプレビュー生成",
                            "ko" => "베이크 미리보기 생성"
                        },
                        detail: tr! {
                            "zh-Hans" => "按当前渲染预设、光照与姿态执行离线烘焙并刷新预览图。",
                            "zh-Hant" => "按目前算繪預設、光照與姿態執行離線烘焙並重新整理預覽圖。",
                            "en" => "Run an offline bake with the current lighting and pose settings to update the preview.",
                            "ja" => "現在のプリセット・光影・ポーズでオフラインベイクを実行し、プレビューを更新します。",
                            "ko" => "현재 렌더 프리셋, 조명 및 포즈 설정으로 오프라인 베이크를 실행해 미리보기를 갱신합니다."
                        },
                    ) {
                        Button(
                            id: bk_preview_btn,
                            label: tr! { "zh-Hans" => "烘焙预览", "zh-Hant" => "烘焙預覽", "en" => "Bake Preview", "ja" => "ベイクプレビュー", "ko" => "베이크 미리보기" },
                            variant: sharp_btn,
                        ) => app.render_bedrock_bake_preview()
                    }
                    Spacer
                    Button(
                        id: bk_close,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                        role: cancel,
                        variant: sharp_btn,
                    ) => app.close_dialog()
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "导出烘焙 PNG",
                            "zh-Hant" => "匯出烘焙 PNG",
                            "en" => "Export Baked PNG",
                            "ja" => "ベイク PNG を書き出し",
                            "ko" => "베이크 PNG 내보내기"
                        },
                        detail: tr! {
                            "zh-Hans" => "按选定输出分辨率执行完整烘焙并保存为高质量 PNG 图像。",
                            "zh-Hant" => "按選定輸出解析度執行完整烘焙並儲存為高品質 PNG 圖像。",
                            "en" => "Render a full-resolution offline bake and save it as a lossless PNG image.",
                            "ja" => "指定解像度でフル品質ベイクを実行し、PNG 画像として保存します。",
                            "ko" => "설정한 출력 해상도로 전체 오프라인 베이크를 수행해 고화질 PNG로 저장합니다."
                        },
                    ) {
                        Button(
                            id: bk_export_png,
                            label: tr! { "zh-Hans" => "导出 PNG…", "zh-Hant" => "匯出 PNG…", "en" => "Export PNG…", "ja" => "PNG 書出…", "ko" => "PNG 내보내기…" },
                            prominence: prominent,
                            save: draft.export_bedrock_path,
                            suggested_name: tr! { "zh-Hans" => "bedrock_bake.png", "zh-Hant" => "bedrock_bake.png", "en" => "bedrock_bake.png", "ja" => "bedrock_bake.png", "ko" => "bedrock_bake.png" },
                            variant: sharp_primary,
                        ) => app.export_bedrock_bake_png(draft.export_bedrock_path)
                    }
                }
            }
            }
        } => app.close_dialog()
    }
}
