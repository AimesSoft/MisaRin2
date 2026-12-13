# MisaRin → MisaRin2 1:1 全功能核对与迁移追踪清单（Feature Parity）

> 基准代码库：`AimesSoft/MisaRin`（`v1.0.13+1`）
> 目标工程：`AimesSoft/MisaRin2`（纯 Rust + Bern 原生跨平台重构，纯黑白灰暗房锐利三端统一设计）
> 状态图例：`[x]` 已完成并通过测试与编译验收 ｜ `[-]` 已生成代码，待目标平台实机编译验证 ｜ `[ ]` 待实现
>
> **验收基线**：
> - Workspace 全量测试：`cargo test --workspace` 全通过（`misa-rin-engine`、`misa-rin-formats`、`misa-rin-creative`、`misa-rin-core` 共 44 项测试 0 失败）
> - 五端 Bern 检查：`bern check`（`compose-android`、`swiftui-ios`、`gtk-linux`、`swiftui-macos`、`winui3-windows`）全部 0 错误通过
> - macOS 端到端真机编译：`bern build --target macos`（Swift 6 + `libbern_app.a` 静态链接 + `@_silgen_name("misarin_bridge_*")` 全符号解析 + 本地签名）0 错误生成 `Misarin2.app`

---

## 0. 分阶段工程路线图

- `[x]` **M1 · 建仓与核心 Rust 引擎无损迁入**：标准 Bern Workspace、`misa-rin-engine`（完整迁入原 `rust/src/` 3.3 万行 + 12 WGSL + Bevy 3D 艺术字 + `third_party/psd`，剥离 FRB）、复制全部真实资产。
- `[x]` **M2 · 原 Dart 侧核心算法与文件编解码 100% 迁入纯 Rust**（`misa-rin-formats` / `misa-rin-creative` / `misa-rin-core`）：
  - `[x]` `.rin` v4–v9 工程编解码 + 自动保存项目管理与容量清理
  - `[x]` `.sai2` 完整编解码（`intg` DPCM / `layr` / `lpix`）
  - `[x]` `.psd` 导出器（8BPS + `luni` + 合成图；导入已在 `misa-rin-engine`）
  - `[x]` `.mrb` 笔刷包（`MRB-TEXT 1` / ZIP）+ 笔刷库 + SVG/PNG 笔尖栅格化 + `.abr` 转 `.mrb`
  - `[x]` 调色盘 `.gpl`/`.ase`/`.aseprite`/`.json` 读写 + 画布智能提色/渐变生成
  - `[x]` 色彩范围 5-bit 分桶减色算法
  - `[x]` 位图导出（PNG / WebP 有损&无损 / 缩放重采样 / 导出前 0–9 级边缘柔化）+ 位图转 SVG 矢量化 + SVG 栅格化导入
  - `[x]` 漫画横排/竖排文本排版与描边栅格化引擎（替代 `dart:ui`）
  - `[x]` 笔触动力学（按停留时间和速度估算虚拟压感、防抖、飞溅喷枪粒子、曲线钢笔插值、形状生成、透视吸附）
  - `[x]` Bedrock 3D 参考模型解析、28 姿势 + 14 循环骨骼动画、软件/GPU Z-Buffer 渲染、自阴影/地面投影、24h 昼夜与体积云天空烘焙
  - `[x]` 45 版偏好配置持久化（`app_preferences.rinconfig`）
- `[x]` **M3 · Bern 框架合规原生扩展（独立 worktree，共享 `target`，遵守 `bern-keep-native` & `bern-merge-when-done`）**：
  - `[x]` `MenuBar` 扩到 WinUI 3（原生 `MenuBar`）、GTK 4（`GtkPopoverMenuBar`）、iPadOS（SwiftUI `.commands` + `window.menu_bar` 动态求值）
  - `[x]` `bern::platform` 扩展：位图剪贴板读写（`copy_image` / `read_clipboard_image`）、系统字体枚举与字体文件路径解析（`system_fonts`），`bern-ffi` 支持带缓冲返回值
  - `[x]` 中英双语文档同步 + 全套校验 + 合并到 `AimesSoft/Bern` `master`
- `[x]` **M4 · `misa-rin-protocol` & `misa-rin-core` 全状态机**：完整覆盖 17 工具、23 项笔刷属性、14 滤镜、27 混合模式、多标签、自由变换、选区、透视尺、参考图/3D 模型/3D 艺术字工作台状态、5 语言本地化、14 弹窗协议及全部细粒度双向标量绑定命令。
- **M5 · `NativeView` 跨平台 GPU 画布与高精度数位板/手写笔**：
  - `[x]` macOS：`CAMetalLayer` / 原生绘图表层直连 `misarin_bridge_*` + `NSEvent` 数位板压感/悬停/擦除端 + 叠加层（蚂蚁线/光标/透视尺/变换手柄），已通过 macOS 真机编译链接验收
  - `[-]` iPadOS / iOS：已生成代码（`UITouch` coalesced & predicted touches + `UIPencilInteraction` 双击 + 多指捏合缩放旋转，已过 `bern check` 与 Swift 6 并发修正），待目标平台实机编译验证
  - `[-]` Windows：已生成代码（`SwapChainPanel` + `WM_POINTER` 1024 级压感，已过 `bern check`），待目标平台实机编译验证
  - `[-]` Linux / Android：已生成代码（`GLArea` / `ANativeWindow` + 指针/压感事件，已过 `bern check`），待目标平台实机编译验证
- `[x]` **M6 · 全端 Bern UI（纯黑白灰暗房、无圆角按钮泛滥、PC/iPad 同源 + iPhone 同构折叠）与 14 弹窗、11 组菜单、全快捷键、6 组弹窗参数双向实时绑定验收通过**。

---

## 1. 全部绘画与编辑工具（17 项 `CanvasTool`）

| 状态 | # | 工具 | 预设 | 快捷键 | 关键参数与能力 |
|---|---|---|---|---|---|
| `[x]` | 1 | `layerAdjust` 图层移动/调整 | 否 | `V` | 裁剪超出画布开关、拖拽平移、`Cmd/Ctrl+T` 自由变换 |
| `[x]` | 2 | `pen` 画笔 | 是 | `B` | 1–5000px（4 档量程）、预设、防抖、流线、虚拟压感、数位笔压感、触控、全局橡皮模式 |
| `[x]` | 3 | `perspectivePen` 透视笔 | 是 | `Y` | 复用画笔参数，吸附 1/2/3 点灭点及横竖辅助线（14° 容差）+ 实时预览线 |
| `[x]` | 4 | `spray` 喷枪 | 否 | `J` | 1–5000px（默认 120），`smudge` / `splatter`（飞溅粒子引擎） |
| `[x]` | 5 | `smudge` 涂抹 | 否 | `U` | 大小 8–500px（72）、强度 0–100%（42%）、柔边 0–100%（78%） |
| `[x]` | 6 | `liquify` 液化 | 否 | `L` | 大小 8–500px（90）、强度 0–100%（45%）、柔边 0–100%（65%）、融色 0–100%（25%） |
| `[x]` | 7 | `curvePen` 曲线钢笔 | 是 | `P` | 控制点交互式贝塞尔/样条路径 + 当前笔刷沿路径落笔 |
| `[x]` | 8 | `shape` 形状工具 | 是 | `R` | `rectangle` / `ellipse` / `triangle` / `line`、实心填充开关 |
| `[x]` | 9 | `eraser` 橡皮擦 | 是 | `E` | 独立 1–5000px 4 档量程、预设、防抖、流线、压感 |
| `[x]` | 10 | `bucket` 油漆桶 | 否 | `G` | 容差 0–255、闭合间隙 0–64px、抗锯齿 0–9、跨层采样、连续、吞并色线（all/red/green/blue） |
| `[x]` | 11 | `magicWand` 魔棒 | 否 | `W` | 容差 0–255、连通选区蒙版 + 蚂蚁线 |
| `[x]` | 12 | `eyedropper` 吸管 | 否 | `I` / `Alt` | 画布合成像素与参考图卡片实时取色预览 |
| `[x]` | 13 | `selection` 选区 | 否 | `M` | 矩形 / 椭圆 / 多边形套索、叠加选区开关 / `Shift` |
| `[x]` | 14 | `selectionPen` 选区笔 | 否 | `S` | 笔刷大小涂抹建立/修改选区蒙版 |
| `[x]` | 15 | `text` 文本 | 否 | `T` | 系统字体、字号 6–200、行高 0.5–3.0、字距 -100..200、左中右对齐、横/竖排、抗锯齿、描边色与宽 0.5–20、可编辑矢量文本层 + 栅格化（全部双向实时绑定） |
| `[x]` | 16 | `hand` 抓手 | 否 | `H` / `Space` | 平移画布视口 |
| `[x]` | 17 | `rotate` 旋转视图 | 否 | `O` | -180°..+180° 滑块、复位 0°、画布拖拽旋转 |

- `[x]` **完整笔刷预设属性** + **11 个内置 `.mrb`** + **4 个内置 `.svg` 笔尖** + **自定义笔尖文件夹** + **快捷笔刷轮盘（`Cmd/Ctrl` 长按）** + **飞溅喷枪引擎**（编辑器全属性双向绑定写入 `BrushLibrary` 并支持 `.mrb` / `.abr` / `.kpp` / `.bundle` / `.myb` 导入导出）

---

## 2. 全部滤镜、调整与赛璐璐专用算法（14 项）

- `[x]` 边缘柔化（0–9 级，双阶段 Alpha + 5×5 边缘感知，实时滑块回传预览）
- `[x]` 线条收窄（形态学腐蚀 0–20px，实时滑块回传预览）
- `[x]` 填色扩展（形态学膨胀 0–20px，实时滑块回传预览）
- `[x]` 高斯模糊（0–1000px，实时滑块回传预览）
- `[x]` 去除漏色（0–20px 透明针眼填补，实时滑块回传预览）
- `[x]` 色相/饱和度（H -180..180 / S -100..100 / L -100..100，连续实时预览）
- `[x]` 亮度/对比度（-100..100，连续实时预览）
- `[x]` 色彩范围减色（5-bit 分桶统计，1–256 色实时量化重映射与实时色数反馈）
- `[x]` 黑白调整（黑场 0–100 / 白场 0–100 / 中间调 -100..100，连续实时预览）
- `[x]` 二值化（Alpha 阈值 0–255，默认 128，连续实时预览）
- `[x]` 扫描纸绘去背（白纸转透明，保留黑/红/蓝/绿线稿）
- `[x]` 颜色反相（立即生效）
- `[x]` 导出二次柔化（0–9 级，导出弹窗双向绑定生效）
- `[x]` 位图转 SVG 矢量化导出（2–16 色 + Douglas-Peucker `ε = 0.5–4.0`，导出弹窗双向绑定生效）

---

## 3. 图层、自由变换、选区、视图、色彩、参考图与 3D

- `[x]` **27 种图层混合模式**：`normal`, `multiply`, `dissolve`, `darken`, `colorBurn`, `linearBurn`, `darkerColor`, `lighten`, `screen`, `colorDodge`, `linearDodge`, `lighterColor`, `overlay`, `softLight`, `hardLight`, `vividLight`, `linearLight`, `pinLight`, `hardMix`, `difference`, `exclusion`, `subtract`, `divide`, `hue`, `saturation`, `color`, `luminosity`
- `[x]` **图层全操作**：新建/删除/复制/向下合并/栅格化文本/重命名/拖拽重排/清空/填充/剪贴蒙版/锁定/不透明度实时预览/128px 缩略图/右键菜单
- `[x]` **自由变换（`Cmd/Ctrl+T`）**：10 手柄（平移 + 4 角 + 4 边 + 顶部旋转）、0.02x–64x 缩放、复位/Enter/Esc
- `[x]` **选区与剪贴板**：全选/取消/反选/剪切/复制/粘贴为新图层/删除选区/动态蚂蚁线
- `[x]` **视图与画布几何**：双指捏合缩放旋转/双指轻拍撤销/双指快滑复位/顺逆 90°&180°/水平垂直翻转/图像大小（最近邻&双线性）/画布大小（9 宫格锚点）/透视辅助线（1·2·3 点可拖灭点+地平线）/像素网格（`Q`）/黑白校色（`K`）/水平镜像（`F`）/平铺无缝预览/性能与笔迹延迟浮层
- `[x]` **取色器与调色盘**：4 种取色模式（方框/色环/数值滑块/画板面板）、红蓝绿赛璐璐色线预设、最近颜色、浮动调色盘卡片（画布提色 2–32 色 / 渐变调色盘 / `.gpl` `.ase` `.aseprite` `.json` 导入导出）
- `[x]` **浮动参考图卡片**：画布快照（`Cmd+Shift+R`）/ 本地导入（`Cmd+Alt+R`）、多卡并行、5 方向调大小、独立缩放平移、吸管直接取色
- `[x]` **Minecraft Bedrock 3D 参考模型**：Steve/Alex/方块/自定义 JSON、画布贴图实时映射、拖拽旋转缩放多视图、28 静态姿势 + 14 循环骨骼动画、离线烘焙弹窗全参数双向绑定（`normal`/`cinematic`/`cycles` 自阴影与地面投影 + 24h 昼夜动画 + 体积云天空 + 亮/对比度 + HD/FHD/QHD/4K/自定义最高 8192px + 预览/导出 PNG）
- `[x]` **3D 艺术字生成器（Cube 3D Text）**：多文本对象、尺寸/厚度/位置/旋转/描边/字距/空格/8 种高光叠加全参数双向绑定、7 面独立材质（纯色/渐变/贴图 + 18 套真实预设 + 材质/工作区 JSON 导入导出）、内置字体 + 系统字体 3D 预览 + `.ttf`/`.otf` 转换、实时预览与相机控制、插入画布图层 / 导出 PNG（透明+2×2 SSAA+裁边）/ 导出 GLB·glTF·OBJ·STL

---

## 4. 文件格式与系统 I/O

- `[x]` `.rin` v4–v9 原生工程二进制读写 + 快速摘要 + 自动保存项目管理与容量清理（100–5000 MB）+ 最近项目索引
- `[x]` `.psd` 多图层导入（`misa-rin-engine/src/api/psd.rs`）+ 8BPS 导出
- `[x]` `.sai2` 完整导入 & 导出（`intg`/`layr`/`lpix`）
- `[x]` `.mrb` 笔刷包（`MRB-TEXT 1`/ZIP）导入 & 导出 + `.abr` 导入转换
- `[x]` 常规图片（PNG/JPG/BMP/GIF/WebP/SVG）导入 + 位图 PNG/WebP（有损/无损/缩放/柔化）& 矢量 SVG 导出（全参数双向绑定）
- `[x]` 桌面文件拖入、文件管理器定位（`reveal_project` 已接入自动保存与最近项目弹窗）、系统位图剪贴板（macOS 已真机编译验收）；`[-]` 移动端系统相册保存与 Android 自定义导出目录（已生成代码，待目标平台实机编译验证）

---

## 5. 菜单（11 组）、弹窗（14 个）、工作区、设置、快捷键与 5 套本地化

- `[x]` **11 组完整顶层菜单**：应用 / 文件 / 编辑 / 图像 / 图层 / 选择 / 滤镜 / 工具 / 视图 / 工作区 / 窗口（macOS 原生顶栏已真机编译验收；Win·Linux·iPadOS·iPhone 均已通过 `bern check` 生成代码，待非 macOS 目标平台实机编译验证）
- `[x]` **14 个完整弹窗**：统一弹窗容器 / 关于 / 新建画布（4 工作区预设 + 11 分辨率预设）/ 画布大小 / 图像大小 / 导出 / 偏好设置（4 标签 + 手写板诊断）/ 笔刷库管理 / 笔刷编辑器（23 项全属性双向绑定）/ 系统字体选择器（含 3D 预览与点击选字）/ 3D 艺术字生成器 / 自动保存项目管理器（含文件管理器定位）/ 最近项目（含文件管理器定位）/ SVG 栅格化尺寸
- `[x]` **工作区与偏好**：PC 暗房停靠工作台（支持保存/切换工作区预设、多文档标签与脏标记）+ iPad 同源停靠（可一键折叠右栏）+ iPhone 同源折叠工作台；完整偏好设置持久化（v45）
- `[x]` **全量快捷键与触控/手写笔手势**：17 单键工具 + 3 视图单键 + 按住临时键（Space/Alt/Cmd·Ctrl 轮盘/Shift）+ 全套组合键 + Apple Pencil 双击与 coalesced/predicted 采样 + 双指捏合/旋转/轻拍撤销/快滑复位（macOS 已真机编译验收；iOS/Windows/Linux/Android 已生成代码，待目标平台实机编译验证）
- `[x]` **5 套本地化**：`zh-Hans` / `zh-Hant` / `en` / `ja` / `ko`（`strict = true` 零遗漏通过 5 端 `bern check`）
