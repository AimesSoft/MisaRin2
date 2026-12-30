//! Tool rail cell wrapper and active/idle tool icon buttons.

use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CanvasTool, SelectionShape, ShapeVariant};

/// Crisp 32×32 tool cell inside the left rail.
#[component]
pub fn tool_rail_cell(app: misarin::Client, tool: CanvasTool) -> impl View {
    ui! {
        Stack(width: 32, height: 32, align: center) {
            if app.canvas_controls.active_tool == tool {
                tool_icon_button_active(app: app, tool: tool)
            } else {
                tool_icon_button_idle(app: app, tool: tool)
            }
        }
    }
}

#[component]
pub fn tool_icon_button_active(app: misarin::Client, tool: CanvasTool) -> impl View {
    ui! {
        match tool {
            CanvasTool::Crop => {
                Tooltip(
                    content: tr! { "zh-Hans" => "裁剪画布", "zh-Hant" => "裁剪畫布", "en" => "Crop", "ja" => "切り抜き", "ko" => "캔버스 자르기" },
                    keys: app.keymap.tool_crop,
                    detail: tr! { "zh-Hans" => "拖动边框调整范围，框内移动画面，框外旋转。双击或回车确认，Esc 取消。", "zh-Hant" => "拖曳邊框調整範圍，框內移動畫面，框外旋轉。按兩下或按 Enter 確認，Esc 取消。", "en" => "Drag the edges to crop, inside to move, or outside to rotate. Double-click or press Enter to apply. Esc cancels.", "ja" => "枠で範囲を調整、内側で移動、外側で回転。ダブルクリックまたは Enter で確定、Esc でキャンセル。", "ko" => "테두리를 드래그해 크기를 조절하고 안쪽에서 이동하거나 바깥쪽에서 회전합니다. 두 번 클릭하거나 Enter로 적용하고 Esc로 취소합니다." },
                ) {
                    IconButton(id: ta_crop, icon: "assets/icons/tool_crop.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "裁剪画布", "zh-Hant" => "裁剪畫布", "en" => "Crop", "ja" => "切り抜き", "ko" => "캔버스 자르기" }) => app.select_tool(CanvasTool::Crop)
                }
            }
            CanvasTool::LayerAdjust => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "图层移动",
                        "zh-Hant" => "圖層移動",
                        "en" => "Layer Adjust",
                        "ja" => "レイヤー移動",
                        "ko" => "레이어 이동",
                    },
                    keys: app.keymap.tool_layer_adjust,
                    detail: tr! {
                        "zh-Hans" => "有选区时，拖动当前图层的选中内容和选框。无选区时，移动所选图层。",
                        "zh-Hant" => "有選區時，拖曳目前圖層的選取內容和選框。無選區時，移動所選圖層。",
                        "en" => "Drag to move the selected pixels and outline on the active layer. With no selection, drag to move the selected layers.",
                        "ja" => "選択範囲があるときは、現在のレイヤーの選択部分を枠ごとドラッグして移動します。選択範囲がないときは、選択中のレイヤーを移動します。",
                        "ko" => "선택 영역이 있으면 현재 레이어의 선택한 픽셀과 테두리를 함께 드래그해 이동합니다. 선택 영역이 없으면 선택한 레이어를 이동합니다.",
                    },
                ) {
                    IconButton(id: ta_v, icon: "assets/icons/tool_move.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Layer Adjust", "ja" => "レイヤー移動", "ko" => "레이어 이동" }) => app.select_tool(CanvasTool::LayerAdjust)
                }
            }
            CanvasTool::Pen => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "画笔",
                        "zh-Hant" => "畫筆",
                        "en" => "Pen",
                        "ja" => "ペン",
                        "ko" => "펜",
                    },
                    keys: app.keymap.tool_pen,
                    detail: tr! {
                        "zh-Hans" => "使用当前笔刷绘制连续笔触，支持压感、防抖与流线控制。",
                        "zh-Hant" => "使用目前筆刷繪製連續筆觸，支援筆壓、防手震與流線控制。",
                        "en" => "Paint continuous strokes with the active brush, supporting pressure, stabilizer, and streamline.",
                        "ja" => "現在のブラシで滑らかな描線を描画します。筆圧・手ブレ補正・流線に対応します。",
                        "ko" => "현재 브러시로 연속 필선을 그립니다. 필압, 손떨림 보정, 스트림라인을 지원합니다.",
                    },
                ) {
                    IconButton(id: ta_b, icon: "assets/icons/tool_pen.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }) => app.select_tool(CanvasTool::Pen)
                }
            }
            CanvasTool::PerspectivePen => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "透视笔",
                        "zh-Hant" => "透視筆",
                        "en" => "Perspective Pen",
                        "ja" => "パースペン",
                        "ko" => "투시 펜",
                    },
                    keys: app.keymap.tool_perspective_pen,
                    detail: tr! {
                        "zh-Hans" => "沿透视尺辅助线绘制直线，先预览再落笔，确保精准对齐消失点。",
                        "zh-Hant" => "沿透視尺輔助線繪製直線，先預覽再落筆，確保精準對齊消失點。",
                        "en" => "Draw straight lines snapped to active perspective guides with live alignment preview.",
                        "ja" => "パース補助線に沿って直線をプレビュー描画し、消失点へ正確に揃えます。",
                        "ko" => "투시 안내선에 맞춰 직선을 미리 보며 소실점에 정확히 정렬해 그립니다.",
                    },
                ) {
                    IconButton(id: ta_y, icon: "assets/icons/tool_perspective_pen.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Perspective Pen", "ja" => "パースペン", "ko" => "투시 펜" }) => app.select_tool(CanvasTool::PerspectivePen)
                }
            }
            CanvasTool::Spray => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "喷枪",
                        "zh-Hant" => "噴槍",
                        "en" => "Spray",
                        "ja" => "エアブラシ",
                        "ko" => "에어브러시",
                    },
                    keys: app.keymap.tool_spray,
                    detail: tr! {
                        "zh-Hans" => "喷洒柔和渐变或网点纸渐变，支持纯色与网点纸纹理。",
                        "zh-Hant" => "噴灑柔和漸層或網點紙漸層，支援純色與網點紙紋理。",
                        "en" => "Airbrush soft color gradients or variable-dot halftone screentones.",
                        "ja" => "柔らかなグラデーションや網点トーンをエアブラシ描画します。",
                        "ko" => "부드러운 그라데이션이나 망점 스크린톤을 분사합니다.",
                    },
                ) {
                    IconButton(id: ta_j, icon: "assets/icons/tool_spray.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" }) => app.select_tool(CanvasTool::Spray)
                }
            }
            CanvasTool::Scatter => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "散布",
                        "zh-Hant" => "散布",
                        "en" => "Scatter",
                        "ja" => "散布",
                        "ko" => "분산",
                    },
                    keys: app.keymap.tool_scatter,
                    detail: tr! {
                        "zh-Hans" => "散布圆形颗粒或树叶，快速绘制树叶、草丛与杂色质感。",
                        "zh-Hant" => "散布圓形顆粒或樹葉，快速繪製樹葉、草叢與雜色質感。",
                        "en" => "Scatter circles or botanical leaves to paint foliage, grass, and speckle noise.",
                        "ja" => "円形や葉を散布し、葉・草むら・ノイズ質感を素早く描きます。",
                        "ko" => "원형 입자나 나뭇잎을 분산해 잎, 풀, 노이즈 질감을 빠르게 그립니다.",
                    },
                ) {
                    IconButton(id: ta_sc, icon: "assets/icons/tool_scatter.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "散布", "zh-Hant" => "散布", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }) => app.select_tool(CanvasTool::Scatter)
                }
            }
            CanvasTool::Smudge => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "涂抹",
                        "zh-Hant" => "塗抹",
                        "en" => "Smudge",
                        "ja" => "指先",
                        "ko" => "문지르기",
                    },
                    keys: app.keymap.tool_smudge,
                    detail: tr! {
                        "zh-Hans" => "模拟湿润马克笔实时混色：沿色块交界拖动即可混合两侧颜色，横穿时笔尖短暂带色，反复涂抹可拓宽柔和过渡。",
                        "zh-Hant" => "模擬濕潤馬克筆即時混色：沿色塊交界拖曳即可混合兩側顏色，橫穿時筆尖短暫帶色，反覆塗抹可拓寬柔和過渡。",
                        "en" => "Live wet-marker blending: drag along color edges to mix both sides, carry a touch of ink across boundaries, and widen soft transitions with repeated strokes.",
                        "ja" => "湿ったマーカーのようにリアルタイム混色。色面の境界に沿ってなぞると両側が馴染み、横切るとペン先が一時的に色を運び、重ね塗りで柔らかな移行幅を広げられます。",
                        "ko" => "젖은 마커처럼 실시간 혼색합니다. 색 경계를 따라 문지르면 양쪽 색이 섞이고, 가로지르면 펜촉이 잠시 색을 끌고 가며 반복할수록 부드러운 전환 폭이 넓어집니다.",
                    },
                ) {
                    IconButton(id: ta_u, icon: "assets/icons/tool_smudge.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" }) => app.select_tool(CanvasTool::Smudge)
                }
            }
            CanvasTool::Grab => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "拖拽",
                        "zh-Hant" => "拖曳",
                        "en" => "Grab Warp",
                        "ja" => "引き伸ばし",
                        "ko" => "당기기",
                    },
                    keys: app.keymap.tool_grab,
                    detail: tr! {
                        "zh-Hans" => "按住一个点，拖动周围的画面。松手前可随时调整方向，拖回起点即可复原。",
                        "zh-Hant" => "按住一個點，拖曳周圍的畫面。放開前可隨時調整方向，拖回起點即可復原。",
                        "en" => "Drag one point to stretch nearby pixels. Return to the starting point to reset, or release to apply.",
                        "ja" => "押した点をつかんで周囲を引き伸ばします。開始点に戻すと元に戻り、離すと確定します。",
                        "ko" => "한 지점을 누른 채 주변을 당깁니다. 시작점으로 돌아가면 원래대로 돌아오고, 놓으면 적용됩니다.",
                    },
                ) {
                    IconButton(id: ta_grab, icon: "assets/icons/tool_grab.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" }) => app.select_tool(CanvasTool::Grab)
                }
            }
            CanvasTool::Liquify => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "液化",
                        "zh-Hant" => "液化",
                        "en" => "Liquify",
                        "ja" => "ゆがみ",
                        "ko" => "유동화",
                    },
                    keys: app.keymap.tool_liquify,
                    detail: tr! {
                        "zh-Hans" => "支持推移、膨胀、收缩、旋转与局部恢复；连续液化全程从原图采样，切换工具前可随时刷回原状并逐笔撤销。",
                        "zh-Hant" => "支援推移、膨脹、收縮、旋轉與局部恢復；連續液化全程從原圖取樣，切換工具前可隨時刷回原狀並逐筆復原。",
                        "en" => "Push, expand, pinch, twirl, or locally restore pixels. Consecutive strokes sample from the original layer, undo stroke by stroke, and can be brushed back before switching tools.",
                        "ja" => "移動・膨張・収縮・回転・部分復元に対応。連続変形時も元画像から直接サンプリングし、ツールを切り替える前なら部分復元や一筆ごとの取り消しができます。",
                        "ko" => "밀기·팽창·수축·회전·부분 복원을 지원합니다. 연속 변형 시에도 원본 레이어에서 직접 샘플링하며, 도구를 바꾸기 전까지 부분 복원과 획별 실행 취소가 가능합니다.",
                    },
                ) {
                    IconButton(id: ta_l, icon: "assets/icons/tool_liquify.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" }) => app.select_tool(CanvasTool::Liquify)
                }
            }
            CanvasTool::CurvePen => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "曲线笔",
                        "zh-Hant" => "曲線筆",
                        "en" => "Curve Brush",
                        "ja" => "曲線ブラシ",
                        "ko" => "곡선 브러시",
                    },
                    keys: app.keymap.tool_curve_pen,
                    detail: tr! {
                        "zh-Hans" => "专为鼠标绘制平滑线稿设计：依次点击铺设弧线、拖动弯曲弧度，快速双击或按 Esc 结束落笔。",
                        "zh-Hant" => "專為滑鼠繪製平滑線稿設計：依序點擊鋪設弧線、拖曳彎曲弧度，快速雙擊或按 Esc 結束落筆。",
                        "en" => "Designed for smooth mouse line art: click to lay arcs, drag to bend curves, and double-click or press Esc to finish.",
                        "ja" => "マウスで滑らかな線画を描くためのツール：順にクリックして弧を引き、ドラッグで曲率を調整、ダブルクリックまたは Esc で確定します。",
                        "ko" => "마우스로 매끄러운 선화를 그리기 위한 도구: 차례로 클릭해 호를 잇고 드래그해 곡률을 조절하며, 더블클릭 또는 Esc로 마무리합니다.",
                    },
                ) {
                    IconButton(id: ta_p, icon: "assets/icons/tool_curve_pen.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" }) => app.select_tool(CanvasTool::CurvePen)
                }
            }
            CanvasTool::VectorPen => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "钢笔",
                        "zh-Hant" => "鋼筆",
                        "en" => "Pen Tool",
                        "ja" => "ペン",
                        "ko" => "펜 도구",
                    },
                    keys: app.keymap.tool_vector_pen,
                    detail: tr! {
                        "zh-Hans" => "Photoshop 风格贝塞尔钢笔：点击建尖角、拖拽拉手柄、Alt 断柄/转换、Cmd/Ctrl 调锚点，Cmd/Ctrl+Enter 转选区。",
                        "zh-Hant" => "Photoshop 風格貝茲鋼筆：點擊建尖角、拖曳拉控制柄、Alt 斷柄/轉換、Cmd/Ctrl 調錨點，Cmd/Ctrl+Enter 轉選區。",
                        "en" => "Photoshop-style Bézier pen: click for corners, drag for handles, Alt to break/convert handles, Cmd/Ctrl to move anchors, Cmd/Ctrl+Enter to make a selection.",
                        "ja" => "Photoshop 風ベジェペン：クリックで角、ドラッグでハンドル作成、Alt で片側解除・変換、Cmd/Ctrl でアンカー移動、Cmd/Ctrl+Enter で選択範囲化。",
                        "ko" => "Photoshop 스타일 베지어 펜: 클릭으로 각진 점, 드래그로 핸들 생성, Alt로 핸들 분리/전환, Cmd/Ctrl로 앵커 이동, Cmd/Ctrl+Enter로 선택 영역 변환.",
                    },
                ) {
                    IconButton(id: ta_vp, icon: "assets/icons/tool_vector_pen.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "钢笔", "zh-Hant" => "鋼筆", "en" => "Pen Tool", "ja" => "ペン", "ko" => "펜 도구" }) => app.select_tool(CanvasTool::VectorPen)
                }
            }
            CanvasTool::Shape => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "形状",
                        "zh-Hant" => "形狀",
                        "en" => "Shape",
                        "ja" => "図形",
                        "ko" => "도형",
                    },
                    keys: app.keymap.tool_shape,
                    detail: tr! {
                        "zh-Hans" => "绘制矩形、椭圆、三角形或直线段，可自由切换描边轮廓与实心填充。",
                        "zh-Hant" => "繪製矩形、橢圓、三角形或直線段，可自由切換描邊輪廓與實心填滿。",
                        "en" => "Draw rectangles, ellipses, triangles, or straight lines as outlines or solid fills.",
                        "ja" => "矩形・楕円・三角形・直線を描画し、輪郭線と塗りつぶしを切り替えられます。",
                        "ko" => "사각형, 타원, 삼각형, 직선을 윤곽선 또는 단색 채우기 형태로 그립니다.",
                    },
                ) {
                    match app.tools.shape_variant {
                        ShapeVariant::Rectangle => {
                            IconButton(id: ta_r_rect, icon: "assets/icons/tool_shape_rectangle.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Ellipse => {
                            IconButton(id: ta_r_ellipse, icon: "assets/icons/tool_shape_ellipse.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Triangle => {
                            IconButton(id: ta_r_tri, icon: "assets/icons/tool_shape_triangle.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Line => {
                            IconButton(id: ta_r_line, icon: "assets/icons/tool_shape_line.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                    }
                }
            }
            CanvasTool::Eraser => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "橡皮擦",
                        "zh-Hant" => "橡皮擦",
                        "en" => "Eraser",
                        "ja" => "消しゴム",
                        "ko" => "지우개",
                    },
                    keys: app.keymap.tool_eraser,
                    detail: tr! {
                        "zh-Hans" => "擦除当前图层像素内容，支持精密刻度与多档量程调节尺寸。",
                        "zh-Hant" => "擦除目前圖層像素內容，支援精密刻度與多檔量程調節尺寸。",
                        "en" => "Erase pixels on the active layer with adjustable size presets and slider ranges.",
                        "ja" => "現在のレイヤーのピクセルを消去します。サイズや範囲を自在に調整できます。",
                        "ko" => "현재 레이어의 픽셀을 지우며 크기 프리셋과 슬라이더 범위를 조절할 수 있습니다.",
                    },
                ) {
                    IconButton(id: ta_e, icon: "assets/icons/tool_eraser.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }) => app.select_tool(CanvasTool::Eraser)
                }
            }
            CanvasTool::IntersectEraser => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "交叉线橡皮",
                        "zh-Hant" => "交叉線橡皮",
                        "en" => "Intersect Eraser",
                        "ja" => "交差線消しゴム",
                        "ko" => "교차선 지우개",
                    },
                    keys: app.keymap.tool_intersect_eraser,
                    detail: tr! {
                        "zh-Hans" => "松手后自动擦除碰到的整段线条，并精准止步于与其他线条的交叉点（自动处理抗锯齿）。",
                        "zh-Hant" => "鬆手後自動擦除碰到的整段線條，並精準止步於與其他線條的交叉點（自動處理抗鋸齒）。",
                        "en" => "On release, erases touched line segments cleanly up to their intersections with other lines, preserving antialiasing.",
                        "ja" => "離したときに触れた線を他線との交点まで自動で消去し、アンチエイリアスも滑らかに保ちます。",
                        "ko" => "손을 떼면 닿은 선을 다른 선과의 교차점까지 자동으로 지우며 안티앨리어싱을 자연스럽게 유지합니다.",
                    },
                ) {
                    IconButton(id: ta_ie, icon: "assets/icons/tool_intersect_eraser.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "交叉线橡皮", "zh-Hant" => "交叉線橡皮", "en" => "Intersect Eraser", "ja" => "交差線消しゴム", "ko" => "교차선 지우개" }) => app.select_tool(CanvasTool::IntersectEraser)
                }
            }
            CanvasTool::Bucket => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "油漆桶",
                        "zh-Hant" => "油漆桶",
                        "en" => "Bucket",
                        "ja" => "塗りつぶし",
                        "ko" => "채우기",
                    },
                    keys: app.keymap.tool_bucket,
                    detail: tr! {
                        "zh-Hans" => "在闭合区域内填充当前前景色，支持容差、闭合间隙与吞并色线。",
                        "zh-Hant" => "在閉合區域內填充目前前景色，支援容差、閉合間隙與吞併色線。",
                        "en" => "Fill enclosed areas with the foreground color, with tolerance, gap closing, and color-line swallow.",
                        "ja" => "閉じた領域を描画色で塗りつぶします。許容値・隙間閉じ・色線塗りに対応します。",
                        "ko" => "닫힌 영역을 전경색으로 채우며 허용치·틈새 닫기·색선 포함 채우기를 지원합니다.",
                    },
                ) {
                    IconButton(id: ta_g, icon: "assets/icons/tool_bucket.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }) => app.select_tool(CanvasTool::Bucket)
                }
            }
            CanvasTool::EncloseFill => {
                Tooltip(
                    content: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" },
                    keys: app.keymap.tool_enclose_fill,
                    detail: tr! { "zh-Hans" => "围住涂抹铺底色，穿线涂抹填充划过的区域。落笔时按住 Shift 可临时切换模式。", "zh-Hant" => "圍住塗抹鋪底色，穿線塗抹填滿劃過的區域。落筆時按住 Shift 可暫時切換模式。", "en" => "Enclose areas to lay down a base color or cross them to recolor them. Hold Shift when starting a stroke to switch modes temporarily.", "ja" => "囲って下塗りするか、なぞって複数の領域を塗ります。Shift を押しながら描き始めると一時的にモードが切り替わります。", "ko" => "선화를 둘러 밑색을 칠하거나 가로지른 영역을 채웁니다. Shift를 누른 채 그리기 시작하면 모드가 일시적으로 전환됩니다." },
                ) {
                    IconButton(id: ta_ef, icon: "assets/icons/tool_enclose_fill.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" }) => app.select_tool(CanvasTool::EncloseFill)
                }
            }
            CanvasTool::MagicWand => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "魔棒",
                        "zh-Hant" => "魔棒",
                        "en" => "Magic Wand",
                        "ja" => "自動選択",
                        "ko" => "자동 선택",
                    },
                    keys: app.keymap.tool_magic_wand,
                    detail: tr! {
                        "zh-Hans" => "根据点击位置的颜色相似度自动生成选区，可调节容差范围。",
                        "zh-Hant" => "根據點擊位置的顏色相似度自動產生選區，可調節容差範圍。",
                        "en" => "Automatically create a selection from similarly colored pixels based on tolerance.",
                        "ja" => "クリックした色との近似度に応じて選択範囲を自動作成します。",
                        "ko" => "클릭한 위치의 색상 유사도와 허용치에 따라 선택 영역을 자동 생성합니다.",
                    },
                ) {
                    IconButton(id: ta_w, icon: "assets/icons/tool_magic_wand.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" }) => app.select_tool(CanvasTool::MagicWand)
                }
            }
            CanvasTool::Eyedropper => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "吸管",
                        "zh-Hant" => "吸管",
                        "en" => "Eyedropper",
                        "ja" => "スポイト",
                        "ko" => "스포이드",
                    },
                    keys: app.keymap.tool_eyedropper,
                    detail: tr! {
                        "zh-Hans" => "拾取画布任意位置的颜色并立即设置为当前前景色。",
                        "zh-Hant" => "拾取畫布任意位置的顏色並立即設為目前前景色。",
                        "en" => "Sample any pixel color from the canvas and set it as the active foreground color.",
                        "ja" => "キャンバス上の任意の色を吸い取り、現在の描画色として設定します。",
                        "ko" => "캔버스의 원하는 위치에서 색상을 추출해 즉시 현재 전경색으로 설정합니다.",
                    },
                ) {
                    IconButton(id: ta_i, icon: "assets/icons/tool_eyedropper.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }) => app.select_tool(CanvasTool::Eyedropper)
                }
            }
            CanvasTool::Selection => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选区",
                        "zh-Hant" => "選區",
                        "en" => "Selection",
                        "ja" => "選択範囲",
                        "ko" => "선택 영역",
                    },
                    keys: app.keymap.tool_selection,
                    detail: tr! {
                        "zh-Hans" => "创建矩形、椭圆或多边形套索选区，用于局部绘制、移动或裁剪。",
                        "zh-Hant" => "建立矩形、橢圓或多邊形套索選區，用於局部繪製、移動或裁剪。",
                        "en" => "Create rectangular, elliptical, or polygon lasso selections to isolate edits.",
                        "ja" => "矩形・楕円・多角形投げ縄で選択範囲を作成し、部分編集や移動に活用します。",
                        "ko" => "사각형·타원·다각형 올가미 선택 영역을 만들어 부분 편집이나 이동에 활용합니다.",
                    },
                ) {
                    match app.brush_options.selection_shape {
                        SelectionShape::Rectangle => {
                            IconButton(id: ta_m_rect, icon: "assets/icons/tool_selection.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Ellipse => {
                            IconButton(id: ta_m_ellipse, icon: "assets/icons/tool_selection_ellipse.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Polygon => {
                            IconButton(id: ta_m_poly, icon: "assets/icons/tool_selection_polygon.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                    }
                }
            }
            CanvasTool::Lasso => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "套索",
                        "zh-Hant" => "套索",
                        "en" => "Lasso",
                        "ja" => "投げ縄",
                        "ko" => "올가미",
                    },
                    keys: app.keymap.tool_lasso,
                    detail: tr! {
                        "zh-Hans" => "手绘自由圈选任意轮廓选区，松手即自动闭合生成蚂蚁线选区。",
                        "zh-Hant" => "手繪自由圈選任意輪廓選區，放開即自動閉合產生螞蟻線選區。",
                        "en" => "Draw a freehand selection loop that closes automatically into marching ants on release.",
                        "ja" => "フリーハンドで自由に囲んで選択範囲を作成し、離すと自動で閉じて選択します。",
                        "ko" => "자유롭게 그려 원하는 윤곽을 선택하며, 손을 떼면 자동으로 닫혀 선택 영역이 생성됩니다.",
                    },
                ) {
                    IconButton(id: ta_lasso, icon: "assets/icons/tool_lasso.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "套索", "zh-Hant" => "套索", "en" => "Lasso", "ja" => "投げ縄", "ko" => "올가미" }) => app.select_tool(CanvasTool::Lasso)
                }
            }
            CanvasTool::SelectionPen => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选区笔",
                        "zh-Hant" => "選區筆",
                        "en" => "Selection Pen",
                        "ja" => "選択ペン",
                        "ko" => "선택 펜",
                    },
                    keys: app.keymap.tool_selection_pen,
                    detail: tr! {
                        "zh-Hans" => "像画笔一样涂抹增加或擦除选区，可调尺寸，按住 Alt/Option 可临时切换擦除。",
                        "zh-Hant" => "像畫筆一樣塗抹增加或擦除選區，可調尺寸，按住 Alt/Option 可臨時切換擦除。",
                        "en" => "Paint like a brush to add or erase selections with adjustable size; hold Alt/Option to temporarily toggle erase.",
                        "ja" => "ブラシのように塗って選択範囲を追加・消去できます。サイズ調整が可能で、Alt/Option キーを押している間は一時的に消去へ切り替わります。",
                        "ko" => "브러시처럼 칠해 선택 영역을 추가하거나 지우며 크기를 조절할 수 있습니다. Alt/Option 키를 누르면 임시로 지우기로 전환됩니다.",
                    },
                ) {
                    IconButton(id: ta_s, icon: "assets/icons/tool_selection_pen.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" }) => app.select_tool(CanvasTool::SelectionPen)
                }
            }
            CanvasTool::Text => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "文本",
                        "zh-Hant" => "文字",
                        "en" => "Text",
                        "ja" => "テキスト",
                        "ko" => "텍스트",
                    },
                    keys: app.keymap.tool_text,
                    detail: tr! {
                        "zh-Hans" => "在画布上插入可编辑文本并切换字体样式，支持打开 3D 艺术字工坊。",
                        "zh-Hant" => "在畫布上插入可編輯文字並切換字體樣式，支援開啟 3D 藝術字工坊。",
                        "en" => "Insert text onto the canvas with custom fonts, or launch the 3D Art Text generator.",
                        "ja" => "キャンバスに文字を挿入してフォントを設定し、3D テキスト工房も開けます。",
                        "ko" => "캔버스에 텍스트를 삽입하고 글꼴을 변경하거나 3D 아트 텍스트 생성기를 엽니다.",
                    },
                ) {
                    IconButton(id: ta_t, icon: "assets/icons/tool_text.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }) => app.select_tool(CanvasTool::Text)
                }
            }
            CanvasTool::Hand => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "抓手",
                        "zh-Hant" => "抓手",
                        "en" => "Hand",
                        "ja" => "手のひら",
                        "ko" => "손바닥",
                    },
                    keys: app.keymap.tool_hand,
                    detail: tr! {
                        "zh-Hans" => "按住拖拽画布平移视图，快速浏览大尺寸画布的不同局部区域。",
                        "zh-Hant" => "按住拖曳畫布平移檢視，快速瀏覽大尺寸畫布的不同局部區域。",
                        "en" => "Drag to pan the canvas viewport smoothly without affecting any layer content.",
                        "ja" => "キャンバスをドラッグして表示位置を移動し、細部を自在に確認します。",
                        "ko" => "캔버스를 드래그해 화면을 부드럽게 이동하며 원하는 영역을 살펴봅니다.",
                    },
                ) {
                    IconButton(id: ta_h, icon: "assets/icons/tool_hand.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }) => app.select_tool(CanvasTool::Hand)
                }
            }
            CanvasTool::Rotate => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "旋转视图",
                        "zh-Hant" => "旋轉檢視",
                        "en" => "Rotate View",
                        "ja" => "回転表示",
                        "ko" => "화면 회전",
                    },
                    keys: app.keymap.tool_rotate,
                    detail: tr! {
                        "zh-Hans" => "自由旋转画布预览角度以配合顺手运笔方向，不会修改原图像素。",
                        "zh-Hant" => "自由旋轉畫布預覽角度以配合順手運筆方向，不會修改原圖像素。",
                        "en" => "Rotate the canvas view for ergonomic sketching angles without altering pixels.",
                        "ja" => "描きやすい角度へキャンバス表示を自由に回転します。元画像は変化しません。",
                        "ko" => "원본 픽셀을 바꾸지 않고 그리기 편한 각도로 캔버스 표시만 자유롭게 회전합니다.",
                    },
                ) {
                    IconButton(id: ta_o, icon: "assets/icons/tool_rotate.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }) => app.select_tool(CanvasTool::Rotate)
                }
            }
        }
    }
}

#[component]
pub fn tool_icon_button_idle(app: misarin::Client, tool: CanvasTool) -> impl View {
    ui! {
        match tool {
            CanvasTool::Crop => {
                Tooltip(
                    content: tr! { "zh-Hans" => "裁剪画布", "zh-Hant" => "裁剪畫布", "en" => "Crop", "ja" => "切り抜き", "ko" => "캔버스 자르기" },
                    keys: app.keymap.tool_crop,
                    detail: tr! { "zh-Hans" => "拖动边框调整范围，框内移动画面，框外旋转。双击或回车确认，Esc 取消。", "zh-Hant" => "拖曳邊框調整範圍，框內移動畫面，框外旋轉。按兩下或按 Enter 確認，Esc 取消。", "en" => "Drag the edges to crop, inside to move, or outside to rotate. Double-click or press Enter to apply. Esc cancels.", "ja" => "枠で範囲を調整、内側で移動、外側で回転。ダブルクリックまたは Enter で確定、Esc でキャンセル。", "ko" => "테두리를 드래그해 크기를 조절하고 안쪽에서 이동하거나 바깥쪽에서 회전합니다. 두 번 클릭하거나 Enter로 적용하고 Esc로 취소합니다." },
                ) {
                    IconButton(id: ti_crop, icon: "assets/icons/tool_crop.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "裁剪画布", "zh-Hant" => "裁剪畫布", "en" => "Crop", "ja" => "切り抜き", "ko" => "캔버스 자르기" }) => app.select_tool(CanvasTool::Crop)
                }
            }
            CanvasTool::LayerAdjust => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "图层移动",
                        "zh-Hant" => "圖層移動",
                        "en" => "Layer Adjust",
                        "ja" => "レイヤー移動",
                        "ko" => "레이어 이동",
                    },
                    keys: app.keymap.tool_layer_adjust,
                    detail: tr! {
                        "zh-Hans" => "有选区时，拖动当前图层的选中内容和选框。无选区时，移动所选图层。",
                        "zh-Hant" => "有選區時，拖曳目前圖層的選取內容和選框。無選區時，移動所選圖層。",
                        "en" => "Drag to move the selected pixels and outline on the active layer. With no selection, drag to move the selected layers.",
                        "ja" => "選択範囲があるときは、現在のレイヤーの選択部分を枠ごとドラッグして移動します。選択範囲がないときは、選択中のレイヤーを移動します。",
                        "ko" => "선택 영역이 있으면 현재 레이어의 선택한 픽셀과 테두리를 함께 드래그해 이동합니다. 선택 영역이 없으면 선택한 레이어를 이동합니다.",
                    },
                ) {
                    IconButton(id: ti_v, icon: "assets/icons/tool_move.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Layer Adjust", "ja" => "レイヤー移動", "ko" => "레이어 이동" }) => app.select_tool(CanvasTool::LayerAdjust)
                }
            }
            CanvasTool::Pen => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "画笔",
                        "zh-Hant" => "畫筆",
                        "en" => "Pen",
                        "ja" => "ペン",
                        "ko" => "펜",
                    },
                    keys: app.keymap.tool_pen,
                    detail: tr! {
                        "zh-Hans" => "使用当前笔刷绘制连续笔触，支持压感、防抖与流线控制。",
                        "zh-Hant" => "使用目前筆刷繪製連續筆觸，支援筆壓、防手震與流線控制。",
                        "en" => "Paint continuous strokes with the active brush, supporting pressure, stabilizer, and streamline.",
                        "ja" => "現在のブラシで滑らかな描線を描画します。筆圧・手ブレ補正・流線に対応します。",
                        "ko" => "현재 브러시로 연속 필선을 그립니다. 필압, 손떨림 보정, 스트림라인을 지원합니다.",
                    },
                ) {
                    IconButton(id: ti_b, icon: "assets/icons/tool_pen.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }) => app.select_tool(CanvasTool::Pen)
                }
            }
            CanvasTool::PerspectivePen => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "透视笔",
                        "zh-Hant" => "透視筆",
                        "en" => "Perspective Pen",
                        "ja" => "パースペン",
                        "ko" => "투시 펜",
                    },
                    keys: app.keymap.tool_perspective_pen,
                    detail: tr! {
                        "zh-Hans" => "沿透视尺辅助线绘制直线，先预览再落笔，确保精准对齐消失点。",
                        "zh-Hant" => "沿透視尺輔助線繪製直線，先預覽再落筆，確保精準對齊消失點。",
                        "en" => "Draw straight lines snapped to active perspective guides with live alignment preview.",
                        "ja" => "パース補助線に沿って直線をプレビュー描画し、消失点へ正確に揃えます。",
                        "ko" => "투시 안내선에 맞춰 직선을 미리 보며 소실점에 정확히 정렬해 그립니다.",
                    },
                ) {
                    IconButton(id: ti_y, icon: "assets/icons/tool_perspective_pen.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Perspective Pen", "ja" => "パースペン", "ko" => "투시 펜" }) => app.select_tool(CanvasTool::PerspectivePen)
                }
            }
            CanvasTool::Spray => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "喷枪",
                        "zh-Hant" => "噴槍",
                        "en" => "Spray",
                        "ja" => "エアブラシ",
                        "ko" => "에어브러시",
                    },
                    keys: app.keymap.tool_spray,
                    detail: tr! {
                        "zh-Hans" => "喷洒柔和渐变或网点纸渐变，支持纯色与网点纸纹理。",
                        "zh-Hant" => "噴灑柔和漸層或網點紙漸層，支援純色與網點紙紋理。",
                        "en" => "Airbrush soft color gradients or variable-dot halftone screentones.",
                        "ja" => "柔らかなグラデーションや網点トーンをエアブラシ描画します。",
                        "ko" => "부드러운 그라데이션이나 망점 스크린톤을 분사합니다.",
                    },
                ) {
                    IconButton(id: ti_j, icon: "assets/icons/tool_spray.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" }) => app.select_tool(CanvasTool::Spray)
                }
            }
            CanvasTool::Scatter => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "散布",
                        "zh-Hant" => "散布",
                        "en" => "Scatter",
                        "ja" => "散布",
                        "ko" => "분산",
                    },
                    keys: app.keymap.tool_scatter,
                    detail: tr! {
                        "zh-Hans" => "散布圆形颗粒或树叶，快速绘制树叶、草丛与杂色质感。",
                        "zh-Hant" => "散布圓形顆粒或樹葉，快速繪製樹葉、草叢與雜色質感。",
                        "en" => "Scatter circles or botanical leaves to paint foliage, grass, and speckle noise.",
                        "ja" => "円形や葉を散布し、葉・草むら・ノイズ質感を素早く描きます。",
                        "ko" => "원형 입자나 나뭇잎을 분산해 잎, 풀, 노이즈 질감을 빠르게 그립니다.",
                    },
                ) {
                    IconButton(id: ti_sc, icon: "assets/icons/tool_scatter.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "散布", "zh-Hant" => "散布", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }) => app.select_tool(CanvasTool::Scatter)
                }
            }
            CanvasTool::Smudge => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "涂抹",
                        "zh-Hant" => "塗抹",
                        "en" => "Smudge",
                        "ja" => "指先",
                        "ko" => "문지르기",
                    },
                    keys: app.keymap.tool_smudge,
                    detail: tr! {
                        "zh-Hans" => "模拟湿润马克笔实时混色：沿色块交界拖动即可混合两侧颜色，横穿时笔尖短暂带色，反复涂抹可拓宽柔和过渡。",
                        "zh-Hant" => "模擬濕潤馬克筆即時混色：沿色塊交界拖曳即可混合兩側顏色，橫穿時筆尖短暫帶色，反覆塗抹可拓寬柔和過渡。",
                        "en" => "Live wet-marker blending: drag along color edges to mix both sides, carry a touch of ink across boundaries, and widen soft transitions with repeated strokes.",
                        "ja" => "湿ったマーカーのようにリアルタイム混色。色面の境界に沿ってなぞると両側が馴染み、横切るとペン先が一時的に色を運び、重ね塗りで柔らかな移行幅を広げられます。",
                        "ko" => "젖은 마커처럼 실시간 혼색합니다. 색 경계를 따라 문지르면 양쪽 색이 섞이고, 가로지르면 펜촉이 잠시 색을 끌고 가며 반복할수록 부드러운 전환 폭이 넓어집니다.",
                    },
                ) {
                    IconButton(id: ti_u, icon: "assets/icons/tool_smudge.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" }) => app.select_tool(CanvasTool::Smudge)
                }
            }
            CanvasTool::Grab => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "拖拽",
                        "zh-Hant" => "拖曳",
                        "en" => "Grab Warp",
                        "ja" => "引き伸ばし",
                        "ko" => "당기기",
                    },
                    keys: app.keymap.tool_grab,
                    detail: tr! {
                        "zh-Hans" => "按住一个点，拖动周围的画面。松手前可随时调整方向，拖回起点即可复原。",
                        "zh-Hant" => "按住一個點，拖曳周圍的畫面。放開前可隨時調整方向，拖回起點即可復原。",
                        "en" => "Drag one point to stretch nearby pixels. Return to the starting point to reset, or release to apply.",
                        "ja" => "押した点をつかんで周囲を引き伸ばします。開始点に戻すと元に戻り、離すと確定します。",
                        "ko" => "한 지점을 누른 채 주변을 당깁니다. 시작점으로 돌아가면 원래대로 돌아오고, 놓으면 적용됩니다.",
                    },
                ) {
                    IconButton(id: ti_grab, icon: "assets/icons/tool_grab.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" }) => app.select_tool(CanvasTool::Grab)
                }
            }
            CanvasTool::Liquify => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "液化",
                        "zh-Hant" => "液化",
                        "en" => "Liquify",
                        "ja" => "ゆがみ",
                        "ko" => "유동화",
                    },
                    keys: app.keymap.tool_liquify,
                    detail: tr! {
                        "zh-Hans" => "支持推移、膨胀、收缩、旋转与局部恢复；连续液化全程从原图采样，切换工具前可随时刷回原状并逐笔撤销。",
                        "zh-Hant" => "支援推移、膨脹、收縮、旋轉與局部恢復；連續液化全程從原圖取樣，切換工具前可隨時刷回原狀並逐筆復原。",
                        "en" => "Push, expand, pinch, twirl, or locally restore pixels. Consecutive strokes sample from the original layer, undo stroke by stroke, and can be brushed back before switching tools.",
                        "ja" => "移動・膨張・収縮・回転・部分復元に対応。連続変形時も元画像から直接サンプリングし、ツールを切り替える前なら部分復元や一筆ごとの取り消しができます。",
                        "ko" => "밀기·팽창·수축·회전·부분 복원을 지원합니다. 연속 변형 시에도 원본 레이어에서 직접 샘플링하며, 도구를 바꾸기 전까지 부분 복원과 획별 실행 취소가 가능합니다.",
                    },
                ) {
                    IconButton(id: ti_l, icon: "assets/icons/tool_liquify.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" }) => app.select_tool(CanvasTool::Liquify)
                }
            }
            CanvasTool::CurvePen => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "曲线笔",
                        "zh-Hant" => "曲線筆",
                        "en" => "Curve Brush",
                        "ja" => "曲線ブラシ",
                        "ko" => "곡선 브러시",
                    },
                    keys: app.keymap.tool_curve_pen,
                    detail: tr! {
                        "zh-Hans" => "专为鼠标绘制平滑线稿设计：依次点击铺设弧线、拖动弯曲弧度，快速双击或按 Esc 结束落笔。",
                        "zh-Hant" => "專為滑鼠繪製平滑線稿設計：依序點擊鋪設弧線、拖曳彎曲弧度，快速雙擊或按 Esc 結束落筆。",
                        "en" => "Designed for smooth mouse line art: click to lay arcs, drag to bend curves, and double-click or press Esc to finish.",
                        "ja" => "マウスで滑らかな線画を描くためのツール：順にクリックして弧を引き、ドラッグで曲率を調整、ダブルクリックまたは Esc で確定します。",
                        "ko" => "마우스로 매끄러운 선화를 그리기 위한 도구: 차례로 클릭해 호를 잇고 드래그해 곡률을 조절하며, 더블클릭 또는 Esc로 마무리합니다.",
                    },
                ) {
                    IconButton(id: ti_p, icon: "assets/icons/tool_curve_pen.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" }) => app.select_tool(CanvasTool::CurvePen)
                }
            }
            CanvasTool::VectorPen => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "钢笔",
                        "zh-Hant" => "鋼筆",
                        "en" => "Pen Tool",
                        "ja" => "ペン",
                        "ko" => "펜 도구",
                    },
                    keys: app.keymap.tool_vector_pen,
                    detail: tr! {
                        "zh-Hans" => "Photoshop 风格贝塞尔钢笔：点击建尖角、拖拽拉手柄、Alt 断柄/转换、Cmd/Ctrl 调锚点，Cmd/Ctrl+Enter 转选区。",
                        "zh-Hant" => "Photoshop 風格貝茲鋼筆：點擊建尖角、拖曳拉控制柄、Alt 斷柄/轉換、Cmd/Ctrl 調錨點，Cmd/Ctrl+Enter 轉選區。",
                        "en" => "Photoshop-style Bézier pen: click for corners, drag for handles, Alt to break/convert handles, Cmd/Ctrl to move anchors, Cmd/Ctrl+Enter to make a selection.",
                        "ja" => "Photoshop 風ベジェペン：クリックで角、ドラッグでハンドル作成、Alt で片側解除・変換、Cmd/Ctrl でアンカー移動、Cmd/Ctrl+Enter で選択範囲化。",
                        "ko" => "Photoshop 스타일 베지어 펜: 클릭으로 각진 점, 드래그로 핸들 생성, Alt로 핸들 분리/전환, Cmd/Ctrl로 앵커 이동, Cmd/Ctrl+Enter로 선택 영역 변환.",
                    },
                ) {
                    IconButton(id: ti_vp, icon: "assets/icons/tool_vector_pen.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "钢笔", "zh-Hant" => "鋼筆", "en" => "Pen Tool", "ja" => "ペン", "ko" => "펜 도구" }) => app.select_tool(CanvasTool::VectorPen)
                }
            }
            CanvasTool::Shape => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "形状",
                        "zh-Hant" => "形狀",
                        "en" => "Shape",
                        "ja" => "図形",
                        "ko" => "도형",
                    },
                    keys: app.keymap.tool_shape,
                    detail: tr! {
                        "zh-Hans" => "绘制矩形、椭圆、三角形或直线段，可自由切换描边轮廓与实心填充。",
                        "zh-Hant" => "繪製矩形、橢圓、三角形或直線段，可自由切換描邊輪廓與實心填滿。",
                        "en" => "Draw rectangles, ellipses, triangles, or straight lines as outlines or solid fills.",
                        "ja" => "矩形・楕円・三角形・直線を描画し、輪郭線と塗りつぶしを切り替えられます。",
                        "ko" => "사각형, 타원, 삼각형, 직선을 윤곽선 또는 단색 채우기 형태로 그립니다.",
                    },
                ) {
                    match app.tools.shape_variant {
                        ShapeVariant::Rectangle => {
                            IconButton(id: ti_r_rect, icon: "assets/icons/tool_shape_rectangle.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Ellipse => {
                            IconButton(id: ti_r_ellipse, icon: "assets/icons/tool_shape_ellipse.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Triangle => {
                            IconButton(id: ti_r_tri, icon: "assets/icons/tool_shape_triangle.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Line => {
                            IconButton(id: ti_r_line, icon: "assets/icons/tool_shape_line.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                    }
                }
            }
            CanvasTool::Eraser => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "橡皮擦",
                        "zh-Hant" => "橡皮擦",
                        "en" => "Eraser",
                        "ja" => "消しゴム",
                        "ko" => "지우개",
                    },
                    keys: app.keymap.tool_eraser,
                    detail: tr! {
                        "zh-Hans" => "擦除当前图层像素内容，支持精密刻度与多档量程调节尺寸。",
                        "zh-Hant" => "擦除目前圖層像素內容，支援精密刻度與多檔量程調節尺寸。",
                        "en" => "Erase pixels on the active layer with adjustable size presets and slider ranges.",
                        "ja" => "現在のレイヤーのピクセルを消去します。サイズや範囲を自在に調整できます。",
                        "ko" => "현재 레이어의 픽셀을 지우며 크기 프리셋과 슬라이더 범위를 조절할 수 있습니다.",
                    },
                ) {
                    IconButton(id: ti_e, icon: "assets/icons/tool_eraser.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }) => app.select_tool(CanvasTool::Eraser)
                }
            }
            CanvasTool::IntersectEraser => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "交叉线橡皮",
                        "zh-Hant" => "交叉線橡皮",
                        "en" => "Intersect Eraser",
                        "ja" => "交差線消しゴム",
                        "ko" => "교차선 지우개",
                    },
                    keys: app.keymap.tool_intersect_eraser,
                    detail: tr! {
                        "zh-Hans" => "松手后自动擦除碰到的整段线条，并精准止步于与其他线条的交叉点（自动处理抗锯齿）。",
                        "zh-Hant" => "鬆手後自動擦除碰到的整段線條，並精準止步於與其他線條的交叉點（自動處理抗鋸齒）。",
                        "en" => "On release, erases touched line segments cleanly up to their intersections with other lines, preserving antialiasing.",
                        "ja" => "離したときに触れた線を他線との交点まで自動で消去し、アンチエイリアスも滑らかに保ちます。",
                        "ko" => "손을 떼면 닿은 선을 다른 선과의 교차점까지 자동으로 지우며 안티앨리어싱을 자연스럽게 유지합니다.",
                    },
                ) {
                    IconButton(id: ti_ie, icon: "assets/icons/tool_intersect_eraser.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "交叉线橡皮", "zh-Hant" => "交叉線橡皮", "en" => "Intersect Eraser", "ja" => "交差線消しゴム", "ko" => "교차선 지우개" }) => app.select_tool(CanvasTool::IntersectEraser)
                }
            }
            CanvasTool::Bucket => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "油漆桶",
                        "zh-Hant" => "油漆桶",
                        "en" => "Bucket",
                        "ja" => "塗りつぶし",
                        "ko" => "채우기",
                    },
                    keys: app.keymap.tool_bucket,
                    detail: tr! {
                        "zh-Hans" => "在闭合区域内填充当前前景色，支持容差、闭合间隙与吞并色线。",
                        "zh-Hant" => "在閉合區域內填充目前前景色，支援容差、閉合間隙與吞併色線。",
                        "en" => "Fill enclosed areas with the foreground color, with tolerance, gap closing, and color-line swallow.",
                        "ja" => "閉じた領域を描画色で塗りつぶします。許容値・隙間閉じ・色線塗りに対応します。",
                        "ko" => "닫힌 영역을 전경색으로 채우며 허용치·틈새 닫기·색선 포함 채우기를 지원합니다.",
                    },
                ) {
                    IconButton(id: ti_g, icon: "assets/icons/tool_bucket.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }) => app.select_tool(CanvasTool::Bucket)
                }
            }
            CanvasTool::EncloseFill => {
                Tooltip(
                    content: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" },
                    keys: app.keymap.tool_enclose_fill,
                    detail: tr! { "zh-Hans" => "围住涂抹铺底色，穿线涂抹填充划过的区域。落笔时按住 Shift 可临时切换模式。", "zh-Hant" => "圍住塗抹鋪底色，穿線塗抹填滿劃過的區域。落筆時按住 Shift 可暫時切換模式。", "en" => "Enclose areas to lay down a base color or cross them to recolor them. Hold Shift when starting a stroke to switch modes temporarily.", "ja" => "囲って下塗りするか、なぞって複数の領域を塗ります。Shift を押しながら描き始めると一時的にモードが切り替わります。", "ko" => "선화를 둘러 밑색을 칠하거나 가로지른 영역을 채웁니다. Shift를 누른 채 그리기 시작하면 모드가 일시적으로 전환됩니다." },
                ) {
                    IconButton(id: ti_ef, icon: "assets/icons/tool_enclose_fill.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" }) => app.select_tool(CanvasTool::EncloseFill)
                }
            }
            CanvasTool::MagicWand => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "魔棒",
                        "zh-Hant" => "魔棒",
                        "en" => "Magic Wand",
                        "ja" => "自動選択",
                        "ko" => "자동 선택",
                    },
                    keys: app.keymap.tool_magic_wand,
                    detail: tr! {
                        "zh-Hans" => "根据点击位置的颜色相似度自动生成选区，可调节容差范围。",
                        "zh-Hant" => "根據點擊位置的顏色相似度自動產生選區，可調節容差範圍。",
                        "en" => "Automatically create a selection from similarly colored pixels based on tolerance.",
                        "ja" => "クリックした色との近似度に応じて選択範囲を自動作成します。",
                        "ko" => "클릭한 위치의 색상 유사도와 허용치에 따라 선택 영역을 자동 생성합니다.",
                    },
                ) {
                    IconButton(id: ti_w, icon: "assets/icons/tool_magic_wand.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" }) => app.select_tool(CanvasTool::MagicWand)
                }
            }
            CanvasTool::Eyedropper => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "吸管",
                        "zh-Hant" => "吸管",
                        "en" => "Eyedropper",
                        "ja" => "スポイト",
                        "ko" => "스포이드",
                    },
                    keys: app.keymap.tool_eyedropper,
                    detail: tr! {
                        "zh-Hans" => "拾取画布任意位置的颜色并立即设置为当前前景色。",
                        "zh-Hant" => "拾取畫布任意位置的顏色並立即設為目前前景色。",
                        "en" => "Sample any pixel color from the canvas and set it as the active foreground color.",
                        "ja" => "キャンバス上の任意の色を吸い取り、現在の描画色として設定します。",
                        "ko" => "캔버스의 원하는 위치에서 색상을 추출해 즉시 현재 전경색으로 설정합니다.",
                    },
                ) {
                    IconButton(id: ti_i, icon: "assets/icons/tool_eyedropper.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }) => app.select_tool(CanvasTool::Eyedropper)
                }
            }
            CanvasTool::Selection => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选区",
                        "zh-Hant" => "選區",
                        "en" => "Selection",
                        "ja" => "選択範囲",
                        "ko" => "선택 영역",
                    },
                    keys: app.keymap.tool_selection,
                    detail: tr! {
                        "zh-Hans" => "创建矩形、椭圆或多边形套索选区，用于局部绘制、移动或裁剪。",
                        "zh-Hant" => "建立矩形、橢圓或多邊形套索選區，用於局部繪製、移動或裁剪。",
                        "en" => "Create rectangular, elliptical, or polygon lasso selections to isolate edits.",
                        "ja" => "矩形・楕円・多角形投げ縄で選択範囲を作成し、部分編集や移動に活用します。",
                        "ko" => "사각형·타원·다각형 올가미 선택 영역을 만들어 부분 편집이나 이동에 활용합니다.",
                    },
                ) {
                    match app.brush_options.selection_shape {
                        SelectionShape::Rectangle => {
                            IconButton(id: ti_m_rect, icon: "assets/icons/tool_selection.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Ellipse => {
                            IconButton(id: ti_m_ellipse, icon: "assets/icons/tool_selection_ellipse.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Polygon => {
                            IconButton(id: ti_m_poly, icon: "assets/icons/tool_selection_polygon.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                    }
                }
            }
            CanvasTool::Lasso => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "套索",
                        "zh-Hant" => "套索",
                        "en" => "Lasso",
                        "ja" => "投げ縄",
                        "ko" => "올가미",
                    },
                    keys: app.keymap.tool_lasso,
                    detail: tr! {
                        "zh-Hans" => "手绘自由圈选任意轮廓选区，松手即自动闭合生成蚂蚁线选区。",
                        "zh-Hant" => "手繪自由圈選任意輪廓選區，放開即自動閉合產生螞蟻線選區。",
                        "en" => "Draw a freehand selection loop that closes automatically into marching ants on release.",
                        "ja" => "フリーハンドで自由に囲んで選択範囲を作成し、離すと自動で閉じて選択します。",
                        "ko" => "자유롭게 그려 원하는 윤곽을 선택하며, 손을 떼면 자동으로 닫혀 선택 영역이 생성됩니다.",
                    },
                ) {
                    IconButton(id: ti_lasso, icon: "assets/icons/tool_lasso.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "套索", "zh-Hant" => "套索", "en" => "Lasso", "ja" => "投げ縄", "ko" => "올가미" }) => app.select_tool(CanvasTool::Lasso)
                }
            }
            CanvasTool::SelectionPen => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选区笔",
                        "zh-Hant" => "選區筆",
                        "en" => "Selection Pen",
                        "ja" => "選択ペン",
                        "ko" => "선택 펜",
                    },
                    keys: app.keymap.tool_selection_pen,
                    detail: tr! {
                        "zh-Hans" => "像画笔一样涂抹增加或擦除选区，可调尺寸，按住 Alt/Option 可临时切换擦除。",
                        "zh-Hant" => "像畫筆一樣塗抹增加或擦除選區，可調尺寸，按住 Alt/Option 可臨時切換擦除。",
                        "en" => "Paint like a brush to add or erase selections with adjustable size; hold Alt/Option to temporarily toggle erase.",
                        "ja" => "ブラシのように塗って選択範囲を追加・消去できます。サイズ調整が可能で、Alt/Option キーを押している間は一時的に消去へ切り替わります。",
                        "ko" => "브러시처럼 칠해 선택 영역을 추가하거나 지우며 크기를 조절할 수 있습니다. Alt/Option 키를 누르면 임시로 지우기로 전환됩니다.",
                    },
                ) {
                    IconButton(id: ti_s, icon: "assets/icons/tool_selection_pen.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" }) => app.select_tool(CanvasTool::SelectionPen)
                }
            }
            CanvasTool::Text => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "文本",
                        "zh-Hant" => "文字",
                        "en" => "Text",
                        "ja" => "テキスト",
                        "ko" => "텍스트",
                    },
                    keys: app.keymap.tool_text,
                    detail: tr! {
                        "zh-Hans" => "在画布上插入可编辑文本并切换字体样式，支持打开 3D 艺术字工坊。",
                        "zh-Hant" => "在畫布上插入可編輯文字並切換字體樣式，支援開啟 3D 藝術字工坊。",
                        "en" => "Insert text onto the canvas with custom fonts, or launch the 3D Art Text generator.",
                        "ja" => "キャンバスに文字を挿入してフォントを設定し、3D テキスト工房も開けます。",
                        "ko" => "캔버스에 텍스트를 삽입하고 글꼴을 변경하거나 3D 아트 텍스트 생성기를 엽니다.",
                    },
                ) {
                    IconButton(id: ti_t, icon: "assets/icons/tool_text.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }) => app.select_tool(CanvasTool::Text)
                }
            }
            CanvasTool::Hand => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "抓手",
                        "zh-Hant" => "抓手",
                        "en" => "Hand",
                        "ja" => "手のひら",
                        "ko" => "손바닥",
                    },
                    keys: app.keymap.tool_hand,
                    detail: tr! {
                        "zh-Hans" => "按住拖拽画布平移视图，快速浏览大尺寸画布的不同局部区域。",
                        "zh-Hant" => "按住拖曳畫布平移檢視，快速瀏覽大尺寸畫布的不同局部區域。",
                        "en" => "Drag to pan the canvas viewport smoothly without affecting any layer content.",
                        "ja" => "キャンバスをドラッグして表示位置を移動し、細部を自在に確認します。",
                        "ko" => "캔버스를 드래그해 화면을 부드럽게 이동하며 원하는 영역을 살펴봅니다.",
                    },
                ) {
                    IconButton(id: ti_h, icon: "assets/icons/tool_hand.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }) => app.select_tool(CanvasTool::Hand)
                }
            }
            CanvasTool::Rotate => {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "旋转视图",
                        "zh-Hant" => "旋轉檢視",
                        "en" => "Rotate View",
                        "ja" => "回転表示",
                        "ko" => "화면 회전",
                    },
                    keys: app.keymap.tool_rotate,
                    detail: tr! {
                        "zh-Hans" => "自由旋转画布预览角度以配合顺手运笔方向，不会修改原图像素。",
                        "zh-Hant" => "自由旋轉畫布預覽角度以配合順手運筆方向，不會修改原圖像素。",
                        "en" => "Rotate the canvas view for ergonomic sketching angles without altering pixels.",
                        "ja" => "描きやすい角度へキャンバス表示を自由に回転します。元画像は変化しません。",
                        "ko" => "원본 픽셀을 바꾸지 않고 그리기 편한 각도로 캔버스 표시만 자유롭게 회전합니다.",
                    },
                ) {
                    IconButton(id: ti_o, icon: "assets/icons/tool_rotate.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }) => app.select_tool(CanvasTool::Rotate)
                }
            }
        }
    }
}
