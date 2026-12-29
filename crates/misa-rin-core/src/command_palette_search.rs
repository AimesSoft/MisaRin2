use crate::core_state::CoreState;
use crate::engine::MisaRinEngine;
use bern::CommandError;
use misa_rin_protocol::misarin::{
    self, CanvasTool, CommandPaletteEntry, Commands as _, DialogKind, FilterKind, PerspectiveMode,
    ShortcutKeys, WorkspaceLayout,
};

#[derive(Clone, Copy)]
enum PaletteCategory {
    FileImage,
    LayerSelect,
    Filters,
    Tools,
    ViewWorkspace,
    Plugins,
}

impl PaletteCategory {
    fn label(self, lang: usize) -> &'static str {
        let labels = match self {
            Self::FileImage => [
                "文件与图像",
                "檔案與圖像",
                "File & Image",
                "ファイル・画像",
                "파일 및 이미지",
            ],
            Self::LayerSelect => [
                "图层与选区",
                "圖層與選區",
                "Layer & Selection",
                "レイヤー・選択",
                "레이어 및 선택",
            ],
            Self::Filters => [
                "滤镜与赛璐璐算法",
                "濾鏡與賽璐璐演算法",
                "Filters & Cel Algorithms",
                "フィルター・セル処理",
                "필터 및 셀 알고리즘",
            ],
            Self::Tools => ["绘图工具", "繪圖工具", "Tools", "ツール", "그리기 도구"],
            Self::ViewWorkspace => [
                "视图与工作区",
                "檢視與工作區",
                "View & Workspace",
                "表示・ワークスペース",
                "보기 및 작업공간",
            ],
            Self::Plugins => ["插件", "外掛", "Plugins", "プラグイン", "플러그인"],
        };
        labels[lang]
    }
}

#[derive(Clone, Copy)]
enum Availability {
    Always,
    CanUndo,
    CanRedo,
    PaletteArea,
    PluginsFeature,
    ActiveLayer3d,
    ActiveLayer3dWithAsset,
    HasSelection,
    CanGroupLayers,
    CanUngroupLayers,
}

struct CommandCatalogEntry {
    id: &'static str,
    category: PaletteCategory,
    /// Order: `[zh-Hans, zh-Hant, en, ja, ko]`
    titles: [&'static str; 5],
    /// Cross-language synonyms, pinyin hints, and aliases.
    keywords: &'static str,
    shortcut: fn(&ShortcutKeys) -> &str,
    availability: Availability,
    special_kind: &'static str,
}

fn no_shortcut(_: &ShortcutKeys) -> &str {
    ""
}

const CATALOG: &[CommandCatalogEntry] = &[
    // =========================================================================
    // File & Image
    // =========================================================================
    CommandCatalogEntry {
        id: "file.new_canvas",
        category: PaletteCategory::FileImage,
        titles: [
            "新建画布",
            "新建畫布",
            "New Canvas",
            "新規キャンバス",
            "새 캔버스",
        ],
        keywords: "new canvas create xinjian huabu file 文档 新建 画布",
        shortcut: |k| k.mb_new.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "file.new_from_clipboard",
        category: PaletteCategory::FileImage,
        titles: [
            "从剪贴板新建画布",
            "從剪貼簿新建畫布",
            "New from Clipboard",
            "クリップボードから新規作成",
            "클립보드에서 새 캔버스",
        ],
        keywords: "clipboard paste new canvas 剪贴板 粘贴 新建",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "file.recent_projects",
        category: PaletteCategory::FileImage,
        titles: [
            "最近项目…",
            "最近專案…",
            "Recent Projects…",
            "最近使った項目…",
            "최근 프로젝트…",
        ],
        keywords: "recent history project open 最近 项目 历史",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "file.autosave_manager",
        category: PaletteCategory::FileImage,
        titles: [
            "自动保存管理…",
            "自動儲存管理…",
            "Autosave Manager…",
            "自動保存管理…",
            "자동 저장 관리…",
        ],
        keywords: "autosave backup recovery 自动保存 恢复 备份",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "file.save",
        category: PaletteCategory::FileImage,
        titles: [
            "保存 .rin",
            "儲存 .rin",
            "Save .rin",
            ".rin 保存",
            ".rin 저장",
        ],
        keywords: "save project rin baocun 保存 工程",
        shortcut: |k| k.mb_save.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "file.export",
        category: PaletteCategory::FileImage,
        titles: [
            "导出作品",
            "匯出作品",
            "Export Artwork",
            "作品を書き出す",
            "작품 내보내기",
        ],
        keywords: "export png webp svg output daochu 导出 输出",
        shortcut: |k| k.mb_export.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "file.timelapse",
        category: PaletteCategory::FileImage,
        titles: [
            "作画过程…",
            "作畫過程…",
            "Timelapse…",
            "タイムラプス…",
            "타임랩스…",
        ],
        keywords: "timelapse record video mp4 录屏 延时 作画过程",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "file.actions_panel",
        category: PaletteCategory::FileImage,
        titles: [
            "动作面板",
            "動作面板",
            "Actions Panel",
            "アクションパネル",
            "액션 패널",
        ],
        keywords: "actions macro script automation 动作 宏 脚本",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "file.batch_process",
        category: PaletteCategory::FileImage,
        titles: ["批处理…", "批次處理…", "Batch…", "バッチ…", "일괄 처리…"],
        keywords: "batch process bulk 批处理 批量",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "file.undo",
        category: PaletteCategory::FileImage,
        titles: ["撤销", "還原", "Undo", "取り消す", "실행 취소"],
        keywords: "undo revert back chexiao 撤销 回退",
        shortcut: |_| "cmd+z",
        availability: Availability::CanUndo,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "file.redo",
        category: PaletteCategory::FileImage,
        titles: ["重做", "重做", "Redo", "やり直す", "다시 실행"],
        keywords: "redo restore forward chongzuo 重做 恢复",
        shortcut: |_| "cmd+shift+z",
        availability: Availability::CanRedo,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "image.size",
        category: PaletteCategory::FileImage,
        titles: [
            "图像大小",
            "圖像大小",
            "Image Size",
            "画像解像度",
            "이미지 크기",
        ],
        keywords: "image size resize resolution scale dpi 图像 大小 分辨率 缩放",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "image.canvas_size",
        category: PaletteCategory::FileImage,
        titles: [
            "画布大小",
            "畫布大小",
            "Canvas Size",
            "キャンバスサイズ",
            "캔버스 크기",
        ],
        keywords: "canvas size crop expand huabu daxiao 画布 大小 裁剪",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "image.rotate_cw",
        category: PaletteCategory::FileImage,
        titles: [
            "旋转 90° CW",
            "旋轉 90° CW",
            "Rotate 90° CW",
            "90° 右回転",
            "90° 시계 회전",
        ],
        keywords: "rotate clockwise 90 right xuanzhuan 顺时针 右旋转 旋转",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "image.rotate_ccw",
        category: PaletteCategory::FileImage,
        titles: [
            "旋转 90° CCW",
            "旋轉 90° CCW",
            "Rotate 90° CCW",
            "90° 左回転",
            "90° 반시계 회전",
        ],
        keywords: "rotate counterclockwise 90 left xuanzhuan 逆时针 左旋转 旋转",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "image.rotate_180",
        category: PaletteCategory::FileImage,
        titles: [
            "旋转 180°",
            "旋轉 180°",
            "Rotate 180°",
            "180° 回転",
            "180° 회전",
        ],
        keywords: "rotate 180 upside down xuanzhuan 旋转 倒转",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "image.flip_h",
        category: PaletteCategory::FileImage,
        titles: [
            "水平翻转",
            "水平翻轉",
            "Flip Horizontal",
            "左右反転",
            "가로 뒤집기",
        ],
        keywords: "flip horizontal mirror canvas fanzhuan 水平 翻转 左右",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "image.flip_v",
        category: PaletteCategory::FileImage,
        titles: [
            "垂直翻转",
            "垂直翻轉",
            "Flip Vertical",
            "上下反転",
            "세로 뒤집기",
        ],
        keywords: "flip vertical canvas fanzhuan 垂直 上下 翻转",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "file.preferences",
        category: PaletteCategory::FileImage,
        titles: [
            "偏好设置…",
            "偏好設定…",
            "Preferences…",
            "環境設定…",
            "환경설정…",
        ],
        keywords: "preferences settings config options shortcut shezhi pianhao 偏好 设置 快捷键 语言 主题",
        shortcut: |k| k.mb_prefs.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    // =========================================================================
    // Layer & Selection
    // =========================================================================
    CommandCatalogEntry {
        id: "layer.add",
        category: PaletteCategory::LayerSelect,
        titles: [
            "新建图层",
            "新建圖層",
            "New Layer",
            "新規レイヤー",
            "새 레이어",
        ],
        keywords: "new add layer xinjian tuceng 新建 图层",
        shortcut: |k| k.mb_add_layer.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "layer.duplicate",
        category: PaletteCategory::LayerSelect,
        titles: [
            "复制图层",
            "複製圖層",
            "Duplicate Layer",
            "レイヤー複製",
            "레이어 복제",
        ],
        keywords: "duplicate copy layer fuzhi tuceng 复制 图层",
        shortcut: |k| k.mb_dup_layer.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "layer.merge_down",
        category: PaletteCategory::LayerSelect,
        titles: [
            "向下合并",
            "向下合併",
            "Merge Down",
            "下のレイヤーと結合",
            "아래로 병합",
        ],
        keywords: "merge down combine layer hebing tuceng 合并 图层",
        shortcut: |k| k.mb_merge_down.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "layer.group",
        category: PaletteCategory::LayerSelect,
        titles: [
            "编组图层",
            "群組圖層",
            "Group Layers",
            "レイヤーをグループ化",
            "레이어 그룹화",
        ],
        keywords: "group folder layer 编组 文件夹 图层组",
        shortcut: |k| k.mb_group_layers.as_str(),
        availability: Availability::CanGroupLayers,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "layer.ungroup",
        category: PaletteCategory::LayerSelect,
        titles: [
            "取消编组",
            "取消群組",
            "Ungroup Layers",
            "グループ解除",
            "그룹 해제",
        ],
        keywords: "ungroup folder layer 取消编组 解散 图层组",
        shortcut: |k| k.mb_ungroup_layers.as_str(),
        availability: Availability::CanUngroupLayers,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "layer.fill",
        category: PaletteCategory::LayerSelect,
        titles: [
            "前景色填充",
            "前景色填滿",
            "Fill Primary",
            "描画色で塗る",
            "전경색 채우기",
        ],
        keywords: "fill primary color tianchong 填充 前景色",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "layer.clear",
        category: PaletteCategory::LayerSelect,
        titles: [
            "清空图层",
            "清空圖層",
            "Clear Layer",
            "レイヤー消去",
            "레이어 지우기",
        ],
        keywords: "clear erase empty layer qingkong 清空 图层",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "layer.import_3d_glb",
        category: PaletteCategory::LayerSelect,
        titles: [
            "导入 3D 模型 (.glb)…",
            "匯入 3D 模型 (.glb)…",
            "Import 3D Model (.glb)…",
            "3Dモデル読込 (.glb)…",
            "3D 모델 가져오기 (.glb)…",
        ],
        keywords: "3d model glb import scene 导入 模型",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "pick_3d_glb",
    },
    CommandCatalogEntry {
        id: "layer.scene3d_persp",
        category: PaletteCategory::LayerSelect,
        titles: [
            "从 3D 图层生成透视尺",
            "從 3D 圖層產生透視尺",
            "Perspective from 3D",
            "3Dからパース定規",
            "3D에서 투시 자 생성",
        ],
        keywords: "3d perspective ruler guide sync 透视尺 透视",
        shortcut: no_shortcut,
        availability: Availability::ActiveLayer3dWithAsset,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "layer.scene3d_rasterize",
        category: PaletteCategory::LayerSelect,
        titles: [
            "栅格化 3D 图层",
            "柵格化 3D 圖層",
            "Rasterize 3D Layer",
            "3Dレイヤーをラスタライズ",
            "3D 레이어 래스터화",
        ],
        keywords: "3d rasterize flatten layer 栅格化 光栅化",
        shortcut: no_shortcut,
        availability: Availability::ActiveLayer3d,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "edit.cut",
        category: PaletteCategory::LayerSelect,
        titles: ["剪切", "剪下", "Cut", "切り取り", "잘라내기"],
        keywords: "cut clipboard selection jianqie 剪切",
        shortcut: |k| k.mb_cut.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "edit.copy",
        category: PaletteCategory::LayerSelect,
        titles: ["复制", "複製", "Copy", "コピー", "복사"],
        keywords: "copy clipboard selection fuzhi 复制",
        shortcut: |k| k.mb_copy.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "edit.paste",
        category: PaletteCategory::LayerSelect,
        titles: [
            "粘贴为新图层",
            "貼上為新圖層",
            "Paste as New Layer",
            "新規レイヤーに貼り付け",
            "새 레이어로 붙여넣기",
        ],
        keywords: "paste clipboard layer zhantie 粘贴",
        shortcut: |k| k.mb_paste.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "edit.free_transform",
        category: PaletteCategory::LayerSelect,
        titles: [
            "自由变换",
            "自由變形",
            "Free Transform",
            "自由変形",
            "자유 변형",
        ],
        keywords: "free transform scale rotate warp bianhuan 自由变换 变形 缩放 扭曲",
        shortcut: |k| k.mb_free_transform.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "select.all",
        category: PaletteCategory::LayerSelect,
        titles: ["全选", "全選", "Select All", "すべて選択", "모두 선택"],
        keywords: "select all quanxuan 全选 选区",
        shortcut: |k| k.mb_sel_all.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "select.deselect",
        category: PaletteCategory::LayerSelect,
        titles: ["取消选区", "取消選區", "Deselect", "選択解除", "선택 해제"],
        keywords: "deselect clear selection quxiao 取消选区 清除选区",
        shortcut: |k| k.mb_desel.as_str(),
        availability: Availability::HasSelection,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "select.invert",
        category: PaletteCategory::LayerSelect,
        titles: ["反选", "反選", "Invert Selection", "選択反転", "선택 반전"],
        keywords: "invert selection reverse fanxuan 反选 反向选择",
        shortcut: |k| k.mb_inv_sel.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "select.color_range",
        category: PaletteCategory::LayerSelect,
        titles: [
            "色彩范围…",
            "色彩範圍…",
            "Color Range…",
            "色域指定…",
            "색상 범위…",
        ],
        keywords: "color range selection magic 色域 色彩范围 选区",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "select.delete_pixels",
        category: PaletteCategory::LayerSelect,
        titles: [
            "删除选区像素",
            "刪除選區像素",
            "Delete Selection",
            "選択範囲を削除",
            "선택 삭제",
        ],
        keywords: "delete erase selection pixels 删除 选区 像素",
        shortcut: no_shortcut,
        availability: Availability::HasSelection,
        special_kind: "",
    },
    // =========================================================================
    // Filters & Cel Algorithms
    // =========================================================================
    CommandCatalogEntry {
        id: "filter.edge_softening",
        category: PaletteCategory::Filters,
        titles: [
            "边缘柔化",
            "邊緣柔化",
            "Edge Softening",
            "エッジの滑らか化",
            "가장자리 부드럽게",
        ],
        keywords: "filter edge soften smooth antialias 滤镜 边缘 柔化 抗锯齿",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "filter.line_narrow",
        category: PaletteCategory::Filters,
        titles: [
            "线条收窄",
            "線條收窄",
            "Line Narrow",
            "線幅修正(細く)",
            "선 가늘게",
        ],
        keywords: "filter line narrow thin ink cel 滤镜 线条 收窄 变细 线稿",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "filter.fill_expand",
        category: PaletteCategory::Filters,
        titles: [
            "填色扩展",
            "填色擴展",
            "Fill Expand",
            "塗り拡張",
            "채우기 확장",
        ],
        keywords: "filter fill expand dilate cel 滤镜 填色 扩展 上色",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "filter.gaussian_blur",
        category: PaletteCategory::Filters,
        titles: [
            "高斯模糊",
            "高斯模糊",
            "Gaussian Blur",
            "ガウスぼかし",
            "가우시안 블러",
        ],
        keywords: "filter gaussian blur gaosi mohu 滤镜 高斯 模糊 虚化",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "filter.leak_removal",
        category: PaletteCategory::Filters,
        titles: [
            "去除漏色",
            "去除漏色",
            "Leak Removal",
            "塗り残し除去",
            "빈틈 채우기",
        ],
        keywords: "filter leak gap removal cel 滤镜 漏色 缝隙 杂点",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "filter.hue_saturation",
        category: PaletteCategory::Filters,
        titles: [
            "色相/饱和度",
            "色相/飽和度",
            "Hue / Saturation",
            "色相・彩度",
            "색조/채도",
        ],
        keywords: "filter hue saturation lightness hsl hsv color adjust sexiang baohedu 滤镜 调色 色相 饱和度 明度",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "filter.brightness_contrast",
        category: PaletteCategory::Filters,
        titles: [
            "亮度/对比度",
            "亮度/對比度",
            "Brightness / Contrast",
            "明るさ・コントラスト",
            "밝기/대비",
        ],
        keywords: "filter brightness contrast adjust liangdu duibidu 滤镜 亮度 对比度 调色",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "filter.color_range",
        category: PaletteCategory::Filters,
        titles: [
            "色彩范围减色",
            "色彩範圍減色",
            "Color Range Quantize",
            "減色",
            "색상 범위 축소",
        ],
        keywords: "filter posterize quantize reduce colors 滤镜 减色 色阶 色彩范围",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "filter.black_white",
        category: PaletteCategory::Filters,
        titles: [
            "黑白调整",
            "黑白調整",
            "Black & White",
            "白黒調整",
            "흑백 조정",
        ],
        keywords: "filter black white grayscale monochrome heibai 滤镜 黑白 灰度 去色",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "filter.binarize",
        category: PaletteCategory::Filters,
        titles: ["二值化", "二值化", "Binarize", "二値化", "이진화"],
        keywords: "filter binarize threshold manga erzhihua 滤镜 二值化 阈值 网点",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "filter.scan_paper_drawing",
        category: PaletteCategory::Filters,
        titles: [
            "提取线稿（扫描纸绘）",
            "擷取線稿（掃描紙繪）",
            "Extract Line Art (Scan Paper)",
            "線画抽出（紙スキャン）",
            "선화 추출 (스캔 종이)",
        ],
        keywords: "filter extract lineart scan paper xiangao 滤镜 提取 线稿 扫描 纸绘 透明",
        shortcut: |k| k.mb_f_scan.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "filter.invert",
        category: PaletteCategory::Filters,
        titles: [
            "颜色反相",
            "顏色反相",
            "Invert Colors",
            "階調の反転",
            "색상 반전",
        ],
        keywords: "filter invert negative color fanxiang 滤镜 颜色 反相 负片",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    // =========================================================================
    // Drawing Tools
    // =========================================================================
    CommandCatalogEntry {
        id: "tool.pen",
        category: PaletteCategory::Tools,
        titles: [
            "画笔 / 钢笔工具",
            "畫筆 / 鋼筆工具",
            "Pen / Brush Tool",
            "ペン・ブラシツール",
            "펜 / 브러시 도구",
        ],
        keywords: "tool pen brush draw huabi gangbi 工具 画笔 钢笔 笔刷 绘画",
        shortcut: |k| k.tool_pen.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.eraser",
        category: PaletteCategory::Tools,
        titles: [
            "橡皮擦工具",
            "橡皮擦工具",
            "Eraser Tool",
            "消しゴムツール",
            "지우개 도구",
        ],
        keywords: "tool eraser xiangpi 工具 橡皮 擦除",
        shortcut: |k| k.tool_eraser.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.intersect_eraser",
        category: PaletteCategory::Tools,
        titles: [
            "交叉线橡皮工具",
            "交叉線橡皮工具",
            "Intersect Eraser Tool",
            "交差線消しゴム",
            "교차선 지우개 도구",
        ],
        keywords: "tool intersect vector eraser 交叉线 橡皮 擦除 出头线",
        shortcut: |k| k.tool_intersect_eraser.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.perspective_pen",
        category: PaletteCategory::Tools,
        titles: [
            "透视笔工具",
            "透視筆工具",
            "Perspective Pen Tool",
            "パースペンツール",
            "투시 펜 도구",
        ],
        keywords: "tool perspective pen ruler 透视笔 工具",
        shortcut: |k| k.tool_perspective_pen.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.spray",
        category: PaletteCategory::Tools,
        titles: [
            "喷枪工具",
            "噴槍工具",
            "Spray / Airbrush Tool",
            "エアブラシツール",
            "에어브러시 도구",
        ],
        keywords: "tool spray airbrush penqiang 工具 喷枪",
        shortcut: |k| k.tool_spray.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.smudge",
        category: PaletteCategory::Tools,
        titles: [
            "涂抹工具",
            "塗抹工具",
            "Smudge / Blend Tool",
            "指先・ぼかしツール",
            "문지르기 도구",
        ],
        keywords: "tool smudge blend blur tumo 工具 涂抹 混色 水彩",
        shortcut: |k| k.tool_smudge.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.grab",
        category: PaletteCategory::Tools,
        titles: [
            "拖拽工具",
            "拖曳工具",
            "Grab Warp Tool",
            "引き伸ばしツール",
            "당기기 도구",
        ],
        keywords: "tool grab drag pull warp tuozhuai 工具 拖拽 拖曳 拉伸 变形 扯脸",
        shortcut: |k| k.tool_grab.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.liquify",
        category: PaletteCategory::Tools,
        titles: [
            "液化工具",
            "液化工具",
            "Liquify Tool",
            "ゆがみツール",
            "픽셀 유동화 도구",
        ],
        keywords: "tool liquify push warp yehua 工具 液化 推拉 整形",
        shortcut: |k| k.tool_liquify.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.curve_pen",
        category: PaletteCategory::Tools,
        titles: [
            "曲线笔工具",
            "曲線筆工具",
            "Curve Pen Tool",
            "曲線ツール",
            "곡선 펜 도구",
        ],
        keywords: "tool curve bezier line quxian 工具 曲线 折线",
        shortcut: |k| k.tool_curve_pen.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.vector_pen",
        category: PaletteCategory::Tools,
        titles: [
            "矢量钢笔工具",
            "向量鋼筆工具",
            "Vector Pen Tool",
            "ベクターペンツール",
            "벡터 펜 도구",
        ],
        keywords: "tool vector path anchor bezier shiliang 工具 矢量 钢笔 路径",
        shortcut: |k| k.tool_vector_pen.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.shape",
        category: PaletteCategory::Tools,
        titles: [
            "形状工具",
            "形狀工具",
            "Shape Tool",
            "図形ツール",
            "도형 도구",
        ],
        keywords: "tool shape rect ellipse line xingzhuang 工具 形状 矩形 圆形 直线",
        shortcut: |k| k.tool_shape.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.bucket",
        category: PaletteCategory::Tools,
        titles: [
            "油漆桶工具",
            "油漆桶工具",
            "Bucket Fill Tool",
            "塗りつぶしツール",
            "페인트통 도구",
        ],
        keywords: "tool bucket flood fill youqitong 工具 油漆桶 填色",
        shortcut: |k| k.tool_bucket.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.enclose_fill",
        category: PaletteCategory::Tools,
        titles: [
            "围住涂抹工具",
            "圍住塗抹工具",
            "Enclose & Fill Tool",
            "囲って塗るツール",
            "에워싸고 칠하기 도구",
        ],
        keywords: "tool enclose fill lasso fill 工具 围住涂抹 闭合填色",
        shortcut: |k| k.tool_enclose_fill.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.magic_wand",
        category: PaletteCategory::Tools,
        titles: [
            "魔棒工具",
            "魔棒工具",
            "Magic Wand Tool",
            "自動選択ツール",
            "자동 선택 도구",
        ],
        keywords: "tool magic wand select mobang 工具 魔棒 自动选择",
        shortcut: |k| k.tool_magic_wand.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.eyedropper",
        category: PaletteCategory::Tools,
        titles: [
            "吸管工具",
            "吸管工具",
            "Eyedropper Tool",
            "スポイトツール",
            "스포이드 도구",
        ],
        keywords: "tool eyedropper color picker xiguan 工具 吸管 取色",
        shortcut: |k| k.tool_eyedropper.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.selection",
        category: PaletteCategory::Tools,
        titles: [
            "选区工具",
            "選區工具",
            "Selection Tool",
            "選択範囲ツール",
            "선택 영역 도구",
        ],
        keywords: "tool selection marquee rect xuanqu 工具 选区 框选",
        shortcut: |k| k.tool_selection.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.lasso",
        category: PaletteCategory::Tools,
        titles: [
            "套索工具",
            "套索工具",
            "Lasso Tool",
            "投げ縄ツール",
            "올가미 도구",
        ],
        keywords: "tool lasso select taosuo 工具 套索 自由选区",
        shortcut: |k| k.tool_lasso.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.selection_pen",
        category: PaletteCategory::Tools,
        titles: [
            "选区笔工具",
            "選區筆工具",
            "Selection Pen Tool",
            "選択ペンツール",
            "선택 펜 도구",
        ],
        keywords: "tool selection pen paint mask 工具 选区笔",
        shortcut: |k| k.tool_selection_pen.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.text",
        category: PaletteCategory::Tools,
        titles: [
            "文本工具",
            "文字工具",
            "Text Tool",
            "テキストツール",
            "텍스트 도구",
        ],
        keywords: "tool text font type wenben wenzi 工具 文本 文字 打字 字体",
        shortcut: |k| k.tool_text.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.layer_adjust",
        category: PaletteCategory::Tools,
        titles: [
            "移动 / 图层调整工具",
            "移動 / 圖層調整工具",
            "Move / Layer Adjust Tool",
            "レイヤー移動ツール",
            "레이어 이동 도구",
        ],
        keywords: "tool move layer adjust yidong 工具 移动 图层调整",
        shortcut: |k| k.tool_layer_adjust.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.hand",
        category: PaletteCategory::Tools,
        titles: [
            "抓手工具",
            "抓手工具",
            "Hand / Pan Tool",
            "手のひらツール",
            "손바닥 도구",
        ],
        keywords: "tool hand pan drag zhuashou 工具 抓手 拖动 平移",
        shortcut: |k| k.tool_hand.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.rotate",
        category: PaletteCategory::Tools,
        titles: [
            "旋转视图工具",
            "旋轉檢視工具",
            "Rotate View Tool",
            "回転ツール",
            "화면 회전 도구",
        ],
        keywords: "tool rotate canvas view xuanzhuan 工具 旋转视图",
        shortcut: |k| k.tool_rotate.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.brush_library",
        category: PaletteCategory::Tools,
        titles: [
            "笔刷库…",
            "筆刷庫…",
            "Brush Library…",
            "ブラシライブラリ…",
            "브러시 라이브러리…",
        ],
        keywords: "brush library preset abr kpp bishua 笔刷库 预设",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.brush_editor",
        category: PaletteCategory::Tools,
        titles: [
            "笔刷编辑器…",
            "筆刷編輯器…",
            "Brush Editor…",
            "ブラシエディター…",
            "브러시 편집기…",
        ],
        keywords: "brush editor studio settings 笔刷 编辑器 笔刷设置",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "tool.font_picker",
        category: PaletteCategory::Tools,
        titles: [
            "系统字体选择…",
            "系統字體選擇…",
            "Font Picker…",
            "フォント選択…",
            "글꼴 선택…",
        ],
        keywords: "font picker typography text ziti 字体 选择",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "color.swap",
        category: PaletteCategory::Tools,
        titles: [
            "交换前景色与背景色",
            "交換前景色與背景色",
            "Swap Primary & Secondary Colors",
            "描画色と背景色を入れ替え",
            "전경색과 배경색 전환",
        ],
        keywords: "swap colors primary secondary 交换 颜色 前景色 背景色",
        shortcut: |k| k.swap_colors.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "color.reset",
        category: PaletteCategory::Tools,
        titles: [
            "重置默认黑白色",
            "重設預設黑白色",
            "Reset Default Colors",
            "カラーを初期設定にリセット",
            "기본 색상으로 초기화",
        ],
        keywords: "reset default colors black white 重置 颜色 黑白",
        shortcut: |k| k.reset_colors.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    // =========================================================================
    // View & Workspace
    // =========================================================================
    CommandCatalogEntry {
        id: "view.reset",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "复位视图",
            "重設檢視",
            "Reset View",
            "表示リセット",
            "보기 초기화",
        ],
        keywords: "reset view fit zoom fuwei 复位 视图 适应窗口",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "view.pixel_grid",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "像素网格",
            "像素網格",
            "Pixel Grid",
            "ピクセルグリッド",
            "픽셀 격자",
        ],
        keywords: "pixel grid toggle xiangsu wangge 像素 网格",
        shortcut: |k| k.pixel_grid.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "view.bw_proof",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "黑白校色",
            "黑白校色",
            "B&W Proof",
            "グレースケール校正",
            "흑백 교정",
        ],
        keywords: "black white grayscale proof value check 黑白 校色 灰阶 明度",
        shortcut: |k| k.grayscale.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "view.mirror",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "水平镜像",
            "水平鏡像",
            "Mirror View",
            "左右反転表示",
            "좌우 반전 보기",
        ],
        keywords: "mirror flip view preview jingxiang 水平 镜像 翻转 预览",
        shortcut: |k| k.mirror.as_str(),
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "view.tile_preview",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "平铺预览",
            "平鋪預覽",
            "Tile Preview",
            "タイリング表示",
            "타일 미리보기",
        ],
        keywords: "tile pattern seamless preview pingpu 平铺 预览 纹理 无缝",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "view.perspective_1",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "一点透视",
            "一點透視",
            "1-Point Perspective",
            "1点透視",
            "1점 투시",
        ],
        keywords: "perspective ruler 1 point toushi 一点透视 透视尺",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "view.perspective_2",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "两点透视",
            "兩點透視",
            "2-Point Perspective",
            "2点透視",
            "2점 투시",
        ],
        keywords: "perspective ruler 2 point toushi 两点透视 透视尺",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "view.perspective_3",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "三点透视",
            "三點透視",
            "3-Point Perspective",
            "3点透視",
            "3점 투시",
        ],
        keywords: "perspective ruler 3 point toushi 三点透视 透视尺",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "palette.window",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "浮动调色盘",
            "浮動調色盤",
            "Floating Palette",
            "フローティングパレット",
            "플로팅 팔레트",
        ],
        keywords: "floating palette swatch color tiaosepan 浮动 调色盘 色卡",
        shortcut: no_shortcut,
        availability: Availability::PaletteArea,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "palette.extract",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "画布提色生成调色盘",
            "畫布提色產生調色盤",
            "Extract Palette from Canvas",
            "キャンバスから抽出",
            "캔버스 팔레트 추출",
        ],
        keywords: "extract palette canvas colors 提色 调色盘 生成",
        shortcut: no_shortcut,
        availability: Availability::PaletteArea,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "palette.gradient",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "主色渐变调色盘",
            "主色漸層調色盤",
            "Gradient Palette",
            "グラデーションパレット",
            "그라데이션 팔레트",
        ],
        keywords: "gradient palette ramp color 渐变 调色盘",
        shortcut: no_shortcut,
        availability: Availability::PaletteArea,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "palette.import",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "导入调色盘…",
            "匯入調色盤…",
            "Import Palette…",
            "パレット読込…",
            "팔레트 가져오기…",
        ],
        keywords: "import palette gpl ase aseprite json 导入 调色盘 色板",
        shortcut: no_shortcut,
        availability: Availability::PaletteArea,
        special_kind: "pick_palette",
    },
    CommandCatalogEntry {
        id: "palette.manager",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "调色盘管理…",
            "調色盤管理…",
            "Palette Manager…",
            "パレット管理…",
            "팔레트 관리…",
        ],
        keywords: "palette manager swatches edit 调色盘 管理",
        shortcut: no_shortcut,
        availability: Availability::PaletteArea,
        special_kind: "open_palette_manager",
    },
    CommandCatalogEntry {
        id: "reference.snapshot",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "创建参考图像",
            "建立參考圖像",
            "Create Reference Image",
            "参照画像を作成",
            "레퍼런스 이미지 만들기",
        ],
        keywords: "reference image snapshot canvas cankao 参考图像 截图",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "reference.import",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "导入参考图像…",
            "匯入參考圖像…",
            "Import Reference Image…",
            "参照画像を読み込み…",
            "레퍼런스 이미지 가져오기…",
        ],
        keywords: "import reference image picture cankao 导入 参考图像",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "pick_ref_image",
    },
    CommandCatalogEntry {
        id: "reference.window",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "打开参考图像浮窗",
            "開啟參考圖像浮動視窗",
            "Open Reference Window",
            "参照画像ウィンドウ",
            "레퍼런스 창 열기",
        ],
        keywords: "open reference window floating cankao 参考 浮窗",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "workspace.layout_sai2",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "SAI2 布局",
            "SAI2 版面",
            "SAI2 Layout",
            "SAI2 レイアウト",
            "SAI2 레이아웃",
        ],
        keywords: "workspace layout sai2 工作区 布局",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "workspace.layout_csp",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "CSP 布局",
            "CSP 版面",
            "CSP Layout",
            "CSP レイアウト",
            "CSP 레이아웃",
        ],
        keywords: "workspace layout csp clip studio 工作区 布局",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "workspace.layout_floating",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "MisaRin2 工作区",
            "MisaRin2 工作區",
            "MisaRin2 Workspace",
            "MisaRin2 ワークスペース",
            "MisaRin2 작업 영역",
        ],
        keywords: "workspace layout default misarin floating 默认 工作区 布局",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "workspace.toggle_left_panel",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "切换左侧工具栏",
            "切換左側工具列",
            "Toggle Left Tool Rail",
            "左ツールバー切替",
            "왼쪽 도구 모음 전환",
        ],
        keywords: "toggle hide show left tool rail panel 左侧 工具栏 折叠 隐藏",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "workspace.toggle_right_panel",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "切换右侧面板",
            "切換右側面板",
            "Toggle Right Inspector",
            "右インスペクタ切替",
            "오른쪽 패널 전환",
        ],
        keywords: "toggle hide show right inspector dock panel 右侧 面板 折叠 隐藏 侧栏",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    CommandCatalogEntry {
        id: "workspace.toggle_navigator",
        category: PaletteCategory::ViewWorkspace,
        titles: [
            "切换导航器",
            "切換導覽器",
            "Toggle Navigator",
            "ナビゲーター切替",
            "내비게이터 전환",
        ],
        keywords: "toggle hide show navigator preview 导航器 缩略图",
        shortcut: no_shortcut,
        availability: Availability::Always,
        special_kind: "",
    },
    // =========================================================================
    // Plugins
    // =========================================================================
    CommandCatalogEntry {
        id: "plugins.manager",
        category: PaletteCategory::Plugins,
        titles: [
            "插件管理…",
            "外掛管理…",
            "Plugin Manager…",
            "プラグイン管理…",
            "플러그인 관리…",
        ],
        keywords: "plugin store extension manager chajian 插件 管理 商店",
        shortcut: no_shortcut,
        availability: Availability::PluginsFeature,
        special_kind: "",
    },
];

fn locale_index(locale: &str) -> usize {
    let tag = locale.trim().to_ascii_lowercase();
    if tag.starts_with("zh-hant")
        || tag.starts_with("zh-tw")
        || tag.starts_with("zh-hk")
        || tag.starts_with("zh-mo")
    {
        1
    } else if tag.starts_with("zh") {
        0
    } else if tag.starts_with("ja") {
        3
    } else if tag.starts_with("ko") {
        4
    } else {
        2
    }
}

fn split_tokens(query: &str) -> Vec<String> {
    query
        .replace('\u{3000}', " ")
        .split_whitespace()
        .map(|part| part.to_lowercase())
        .filter(|part| !part.is_empty())
        .collect()
}

fn score_match(
    tokens: &[String],
    title_lower: &str,
    all_titles_lower: &[String],
    category_lower: &str,
    shortcut_lower: &str,
    keywords_lower: &str,
) -> Option<u32> {
    if tokens.is_empty() {
        return Some(1);
    }

    let mut total_score: u32 = 0;
    for tok in tokens {
        let token_score = if title_lower == tok {
            1000
        } else if title_lower.starts_with(tok.as_str()) {
            700
        } else if title_lower.contains(tok.as_str()) {
            500
        } else if !shortcut_lower.is_empty() && shortcut_lower == tok {
            450
        } else if all_titles_lower.iter().any(|t| t == tok) {
            420
        } else if all_titles_lower.iter().any(|t| t.contains(tok.as_str())) {
            340
        } else if !shortcut_lower.is_empty() && shortcut_lower.contains(tok.as_str()) {
            280
        } else if category_lower.contains(tok.as_str()) {
            200
        } else if keywords_lower.contains(tok.as_str()) {
            160
        } else {
            return None;
        };
        total_score = total_score.saturating_add(token_score);
    }

    Some(total_score)
}

pub(crate) fn search_commands(core: &CoreState, query: &str) -> Vec<CommandPaletteEntry> {
    let lang = locale_index(core.effective_locale_tag());
    let tokens = split_tokens(query);
    let keymap = core.shortcut_profile.keys();

    let doc = core.active_doc();
    let can_undo = !doc.undo_stack.is_empty();
    let can_redo = !doc.redo_stack.is_empty();
    let has_selection = doc.selection_state().has_selection;
    let active_layer_is_3d = doc
        .selected_layer()
        .is_some_and(|layer| layer.scene_3d.is_some());
    let active_3d_has_asset = doc
        .selected_layer()
        .and_then(|layer| layer.scene_3d.as_deref())
        .is_some_and(|s| !s.missing_asset);
    let can_group = !doc.layers.is_empty();
    let can_ungroup = doc.effective_selected_layer_ids().iter().any(|id| {
        doc.layer_index(id)
            .is_some_and(|i| doc.layers[i].is_group || doc.layers[i].parent_id.is_some())
    });

    let mut ranked: Vec<(u32, usize, CommandPaletteEntry)> = Vec::new();
    let mut seq: usize = 0;

    for entry in CATALOG {
        let (visible, enabled) = match entry.availability {
            Availability::Always => (true, true),
            Availability::CanUndo => (true, can_undo),
            Availability::CanRedo => (true, can_redo),
            Availability::PaletteArea => (core.appearance_tuning.feature_palette_area, true),
            Availability::PluginsFeature => (core.appearance_tuning.feature_plugins, true),
            Availability::ActiveLayer3d => (true, active_layer_is_3d),
            Availability::ActiveLayer3dWithAsset => {
                (true, active_layer_is_3d && active_3d_has_asset)
            }
            Availability::HasSelection => (true, has_selection),
            Availability::CanGroupLayers => (true, can_group),
            Availability::CanUngroupLayers => (true, can_ungroup),
        };
        if !visible {
            continue;
        }

        let title = entry.titles[lang];
        let category = entry.category.label(lang);
        let shortcut = (entry.shortcut)(&keymap);
        let title_lower = title.to_lowercase();
        let all_titles_lower: Vec<String> = entry.titles.iter().map(|t| t.to_lowercase()).collect();
        let category_lower = category.to_lowercase();
        let shortcut_lower = shortcut.to_lowercase();
        let keywords_lower = entry.keywords.to_lowercase();

        if let Some(score) = score_match(
            &tokens,
            &title_lower,
            &all_titles_lower,
            &category_lower,
            &shortcut_lower,
            &keywords_lower,
        ) {
            ranked.push((
                score,
                seq,
                CommandPaletteEntry {
                    id: entry.id.to_string(),
                    title: title.to_string(),
                    category: category.to_string(),
                    shortcut: shortcut.to_string(),
                    enabled,
                    special_kind: entry.special_kind.to_string(),
                },
            ));
            seq += 1;
        }
    }

    // Also include all enabled external plugin menu commands.
    if core.appearance_tuning.feature_plugins {
        let plugins_state = core
            .plugins
            .build_protocol_state(&core.floating_cards, &core.plugin_modal);
        let plugin_cat = PaletteCategory::Plugins.label(lang);
        let plugin_cat_lower = plugin_cat.to_lowercase();

        for menu in &plugins_state.enabled_menus {
            let title_lower = menu.label.to_lowercase();
            let extra_kw = format!(
                "plugin 插件 {} {} {}",
                menu.plugin_id.to_lowercase(),
                menu.action_id.to_lowercase(),
                menu.target_menu.to_lowercase()
            );
            if let Some(score) =
                score_match(&tokens, &title_lower, &[], &plugin_cat_lower, "", &extra_kw)
            {
                let special_kind = if menu.plugin_id == "minecraft-bedrock-3d"
                    && menu.action_id == "import_model"
                {
                    "pick_plugin_bedrock"
                } else {
                    ""
                };
                ranked.push((
                    score,
                    seq,
                    CommandPaletteEntry {
                        id: format!("plugin::{}::{}", menu.plugin_id, menu.action_id),
                        title: menu.label.clone(),
                        category: plugin_cat.to_string(),
                        shortcut: String::new(),
                        enabled: true,
                        special_kind: special_kind.to_string(),
                    },
                ));
                seq += 1;
            }
        }
    }

    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    ranked.into_iter().map(|(_, _, item)| item).collect()
}

pub(crate) fn execute_command_palette_item(
    engine: &mut MisaRinEngine,
    command_id: &str,
) -> Result<(), CommandError> {
    let id = command_id.trim();
    if let Some(rest) = id.strip_prefix("plugin::") {
        if let Some((plugin_id, action_id)) = rest.split_once("::") {
            engine.invoke_plugin_menu(
                plugin_id.to_string(),
                action_id.to_string(),
                "{}".to_string(),
            )?;
            engine.bump_command_palette_close_revision();
            return Ok(());
        }
    }

    let (selected_layer_id, selected_brush_id) = engine.active_ids_for_command_palette();

    let result = match id {
        // File & Image
        "file.new_canvas" => engine.open_dialog(DialogKind::NewCanvas),
        "file.new_from_clipboard" => engine.new_canvas_from_clipboard(),
        "file.recent_projects" => engine.open_dialog(DialogKind::RecentProjects),
        "file.autosave_manager" => engine.open_dialog(DialogKind::AutosaveManager),
        "file.save" => engine.save_project(),
        "file.export" => engine.open_dialog(DialogKind::Export),
        "file.timelapse" => engine.open_timelapse_dialog(),
        "file.actions_panel" => engine.open_actions_panel(),
        "file.batch_process" => engine.open_dialog(DialogKind::BatchProcess),
        "file.undo" => engine.undo(),
        "file.redo" => engine.redo(),
        "image.size" => engine.open_dialog(DialogKind::ImageSize),
        "image.canvas_size" => engine.open_dialog(DialogKind::CanvasSize),
        "image.rotate_cw" => engine.rotate_canvas_90_cw(),
        "image.rotate_ccw" => engine.rotate_canvas_90_ccw(),
        "image.rotate_180" => engine.rotate_canvas_180(),
        "image.flip_h" => engine.flip_canvas_horizontal(),
        "image.flip_v" => engine.flip_canvas_vertical(),
        "file.preferences" => engine.open_dialog(DialogKind::Preferences),

        // Layer & Selection
        "layer.add" => engine.add_layer(),
        "layer.duplicate" => engine.duplicate_layer(selected_layer_id),
        "layer.merge_down" => engine.merge_layer_down(selected_layer_id),
        "layer.group" => engine.group_selected_layers(),
        "layer.ungroup" => engine.ungroup_selected_layers(),
        "layer.fill" => engine.fill_layer(selected_layer_id),
        "layer.clear" => engine.clear_layer(selected_layer_id),
        "layer.scene3d_persp" => engine.scene3d_sync_perspective_guide(),
        "layer.scene3d_rasterize" => engine.scene3d_rasterize_layer(selected_layer_id),
        "edit.cut" => engine.cut_selection(),
        "edit.copy" => engine.copy_selection(),
        "edit.paste" => engine.paste_as_new_layer(),
        "edit.free_transform" => engine.begin_free_transform(),
        "select.all" => engine.select_all(),
        "select.deselect" => engine.deselect(),
        "select.invert" => engine.invert_selection(),
        "select.color_range" => engine.begin_color_range_selection(),
        "select.delete_pixels" => engine.delete_selection_pixels(),

        // Filters
        "filter.edge_softening" => engine.begin_filter(FilterKind::EdgeSoftening),
        "filter.line_narrow" => engine.begin_filter(FilterKind::LineNarrow),
        "filter.fill_expand" => engine.begin_filter(FilterKind::FillExpand),
        "filter.gaussian_blur" => engine.begin_filter(FilterKind::GaussianBlur),
        "filter.leak_removal" => engine.begin_filter(FilterKind::LeakRemoval),
        "filter.hue_saturation" => engine.begin_filter(FilterKind::HueSaturation),
        "filter.brightness_contrast" => engine.begin_filter(FilterKind::BrightnessContrast),
        "filter.color_range" => engine.begin_filter(FilterKind::ColorRange),
        "filter.black_white" => engine.begin_filter(FilterKind::BlackWhite),
        "filter.binarize" => engine.begin_filter(FilterKind::Binarize),
        "filter.scan_paper_drawing" => engine.begin_filter(FilterKind::ScanPaperDrawing),
        "filter.invert" => engine.apply_invert_immediately(),

        // Tools
        "tool.pen" => engine.select_tool(CanvasTool::Pen),
        "tool.eraser" => engine.select_tool(CanvasTool::Eraser),
        "tool.intersect_eraser" => engine.select_tool(CanvasTool::IntersectEraser),
        "tool.perspective_pen" => engine.select_tool(CanvasTool::PerspectivePen),
        "tool.spray" => engine.select_tool(CanvasTool::Spray),
        "tool.smudge" => engine.select_tool(CanvasTool::Smudge),
        "tool.grab" => engine.select_tool(CanvasTool::Grab),
        "tool.liquify" => engine.select_tool(CanvasTool::Liquify),
        "tool.curve_pen" => engine.select_tool(CanvasTool::CurvePen),
        "tool.vector_pen" => engine.select_tool(CanvasTool::VectorPen),
        "tool.shape" => engine.select_tool(CanvasTool::Shape),
        "tool.bucket" => engine.select_tool(CanvasTool::Bucket),
        "tool.enclose_fill" => engine.select_tool(CanvasTool::EncloseFill),
        "tool.magic_wand" => engine.select_tool(CanvasTool::MagicWand),
        "tool.eyedropper" => engine.select_tool(CanvasTool::Eyedropper),
        "tool.selection" => engine.select_tool(CanvasTool::Selection),
        "tool.lasso" => engine.select_tool(CanvasTool::Lasso),
        "tool.selection_pen" => engine.select_tool(CanvasTool::SelectionPen),
        "tool.text" => engine.select_tool(CanvasTool::Text),
        "tool.layer_adjust" => engine.select_tool(CanvasTool::LayerAdjust),
        "tool.hand" => engine.select_tool(CanvasTool::Hand),
        "tool.rotate" => engine.select_tool(CanvasTool::Rotate),
        "tool.brush_library" => engine.open_dialog(DialogKind::BrushLibrary),
        "tool.brush_editor" => engine.begin_edit_brush(selected_brush_id),
        "tool.font_picker" => engine.open_dialog(DialogKind::FontPicker),
        "color.swap" => engine.swap_primary_secondary_colors(),
        "color.reset" => engine.reset_default_colors(),

        // View & Workspace
        "view.reset" => engine.reset_view(),
        "view.pixel_grid" => engine.toggle_pixel_grid(),
        "view.bw_proof" => engine.toggle_black_white_preview(),
        "view.mirror" => engine.toggle_mirror_preview(),
        "view.tile_preview" => engine.toggle_tile_preview(),
        "view.perspective_1" => engine.set_perspective_mode(PerspectiveMode::OnePoint),
        "view.perspective_2" => engine.set_perspective_mode(PerspectiveMode::TwoPoint),
        "view.perspective_3" => engine.set_perspective_mode(PerspectiveMode::ThreePoint),
        "palette.window" => engine.open_palette_window_from_command_palette(),
        "palette.extract" => engine.extract_palette_from_canvas(8),
        "palette.gradient" => engine.generate_gradient_palette(),
        "reference.snapshot" => engine.add_reference_from_canvas(),
        "reference.window" => engine.open_reference_window_from_command_palette(),
        "workspace.layout_sai2" => engine.set_workspace_layout(WorkspaceLayout::Sai2),
        "workspace.layout_csp" => engine.set_workspace_layout(WorkspaceLayout::Csp),
        "workspace.layout_floating" => engine.set_workspace_layout(WorkspaceLayout::Floating),
        "workspace.toggle_left_panel" => engine.toggle_panel("left".to_string()),
        "workspace.toggle_right_panel" => engine.toggle_panel("right".to_string()),
        "workspace.toggle_navigator" => engine.toggle_panel("navigator".to_string()),

        // Plugins
        "plugins.manager" => engine.open_dialog(DialogKind::PluginManager),

        _ => Err(CommandError::invalid_params(format!(
            "unknown command palette item: {id}"
        ))),
    };

    if result.is_ok() {
        engine.bump_command_palette_close_revision();
    }
    result
}

#[allow(dead_code)]
fn _assert_protocol_types_linked(_: &misarin::CommandPaletteEntry) {}

#[cfg(test)]
mod tests {
    use super::*;
    use misa_rin_protocol::misarin::{AppLocale, Engine as _};
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "misarin2-cmd-palette-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn search_matches_chinese_english_aliases_multi_token_and_shortcuts() {
        let dir = temp_dir("search");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.set_locale(AppLocale::ZhHans).unwrap();

        // Chinese exact/substring title match ranks first.
        let blur_hits = engine.search_command_palette("高斯模糊");
        assert!(!blur_hits.is_empty());
        assert_eq!(blur_hits[0].id, "filter.gaussian_blur");
        assert_eq!(blur_hits[0].title, "高斯模糊");

        // English & alias matching works even under zh-Hans UI locale.
        let eraser_hits = engine.search_command_palette("eraser");
        assert!(eraser_hits.iter().any(|h| h.id == "tool.eraser"));

        for query in ["拖拽", "grab warp", "shift+j"] {
            let hits = engine.search_command_palette(query);
            assert!(hits.iter().any(|h| h.id == "tool.grab"), "{query}");
        }

        let hsl_hits = engine.search_command_palette("hsl");
        assert!(hsl_hits.iter().any(|h| h.id == "filter.hue_saturation"));

        // Multi-token AND search with whitespace.
        let merge_hits = engine.search_command_palette("图层 合并");
        assert!(merge_hits.iter().any(|h| h.id == "layer.merge_down"));

        // Shortcut matching.
        let save_key = engine.state().keymap.mb_save.clone();
        if !save_key.is_empty() {
            let key_hits = engine.search_command_palette(&save_key);
            assert!(key_hits.iter().any(|h| h.id == "file.save"));
        }

        // Unmatched query yields empty results; whitespace-only yields catalog.
        assert!(
            engine
                .search_command_palette("xyz_nonexistent_cmd_999")
                .is_empty()
        );
        assert!(!engine.search_command_palette("   ").is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn execute_command_palette_item_runs_action_and_bumps_close_revision() {
        let dir = temp_dir("execute");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        let rev0 = engine.state().panels.command_palette_close_revision;

        // Switch tool via command palette item.
        engine
            .execute_command_palette_item("tool.eraser".to_string())
            .unwrap();
        assert_eq!(
            engine.state().canvas_controls.active_tool,
            CanvasTool::Eraser
        );
        assert_eq!(
            engine.state().panels.command_palette_close_revision,
            rev0 + 1
        );

        // Toggle right inspector panel (also used by touch landscape top-right button).
        let open_before = engine.state().panels.right_panel_open;
        engine
            .execute_command_palette_item("workspace.toggle_right_panel".to_string())
            .unwrap();
        assert_eq!(engine.state().panels.right_panel_open, !open_before);
        assert_eq!(
            engine.state().panels.command_palette_close_revision,
            rev0 + 2
        );

        // Open dialog via command palette item.
        engine
            .execute_command_palette_item("file.export".to_string())
            .unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::Export);
        assert_eq!(
            engine.state().panels.command_palette_close_revision,
            rev0 + 3
        );

        // Unknown command fails without bumping revision.
        assert!(
            engine
                .execute_command_palette_item("unknown.invalid".to_string())
                .is_err()
        );
        assert_eq!(
            engine.state().panels.command_palette_close_revision,
            rev0 + 3
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
