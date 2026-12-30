# MisaRin → MisaRin2 全功能迁移与演进核对清单（Feature Parity & Evolution）

> 基准代码库：`AimesSoft/MisaRin`（`v1.0.13+1`，Flutter 初代）  
> 目标工程：`AimesSoft/MisaRin2`（`v0.7.3`，纯 Rust + [Bern](https://github.com/AimesSoft/Bern) 跨平台原生重构，纯中性黑白灰暗房锐利视觉秩序 + 轻量核心 / 沙箱插件生态）  
> 状态图例：`[x]` 已完成并通过验收 ｜ `[-]` 源码已实现，尚未纳入正式发版矩阵 ｜ `[ ]` 待实现
>
> **当前验收基线（`v0.7.3`）**：
> - **Workspace 测试**：6 个 Workspace Crate（`misa-rin-protocol` / `misa-rin-engine` / `misa-rin-formats` / `misa-rin-creative` / `misa-rin-core` / `misa-rin-ui`）累计 **426 项**单元与集成测试（`cargo test --workspace`）
> - **多端架构与原生视图**：**10 个 `NativeView`** 均已完整实现 **7 套平台后端**（SwiftUI / WinUI 3 / GTK 4 / Qt 6 / GPUI MD3E / Jetpack Compose / Web）
> - **正式发版矩阵（`.github/workflows/release.yml`）**：macOS（`arm64` / `x64` `.dmg`）、Windows（`x64` / `arm64` `.msi` & `.zip`）、Linux 三套 UI（GTK 4 / GNOME、Qt 6 / KDE、Material 3 Expressive，`x64` / `arm64` `.deb` & `.tar.gz`）、iPadOS（`.ipa`）、Web WASM（`https://misarin.aimes-soft.com` 与 `*-web.tar.gz`）

---

## 0. 分阶段工程路线图与当前状态

- `[x]` **M1 · 建仓与核心 Rust 引擎无损迁入**：标准 Bern Workspace、`misa-rin-engine` 纯 Rust 光栅核心、剥离 FRB 并同步全部基础资产。
- `[x]` **M2 · 原 Dart 侧核心算法与文件编解码 100% 迁入纯 Rust**（`misa-rin-formats` / `misa-rin-creative` / `misa-rin-core`）：
  - `[x]` `.rin` 原生工程编解码（升级至 **读取 v4–v10 / 写出 v10**，新增 `ALCK` 锁定透明像素与 `SC3D` v3 可绘制 3D 图层块）+ 自动保存项目管理与容量清理
  - `[x]` `.sai2` 完整编解码（`intg` DPCM / `layr` / `lpix`）
  - `[x]` `.psd` / `.psb` 多图层导入（1/8/16/32 位色深、15 种调整图层、`lfx2` 图层样式、`moxcms` ICC 色彩管理）+ 8BPS `.psd` 导出
  - `[x]` `.mrb` 笔刷包（`MRB-TEXT 1` / ZIP）读写 + `.abr` / `.kpp` / `.bundle` / `.myb`（含 `.gbr` / `.gih` / `.pat`）直接导入 + SVG/PNG 笔尖栅格化
  - `[x]` 调色盘 `.gpl` / `.ase` / `.aseprite` / `.json` 读写 + 画布智能提色/渐变生成
  - `[x]` Photoshop 同款动作系统（录制与回放、`.atn` / `.mra` / `.json` 导入、`.mra` / `.json` 导出、画布脚本执行与多文件批处理）
  - `[x]` 色彩范围 5-bit 分桶减色算法、位图 PNG/WebP（无损/有损）与 SVG 矢量化导出、SVG 自定义尺寸栅格化导入
  - `[x]` 漫画横排/竖排可编辑文字图层（`fontdb` / `swash` / `ttf-parser`）与光标旁原地定格防误触提示
  - `[x]` Clean-room 笔刷数学与笔触动力学（Wash / BuildUp、PCHIP C¹ 插值、11 通道传感器动力学、双笔尖 Masked Brush、无缝纸纹、27 种笔刷混合模式、Color Smudge 厚涂、实时流线与虚拟压感）
  - `[x]` 偏好配置、自定义快捷键方案与外置插件状态持久化
- `[x]` **M3 · Bern 框架原生能力升级（已升级至 `Bern 0.7.0+`）**：
  - `[x]` 原生 `MenuBar` 覆盖 macOS / Windows / Linux (GTK4 · Qt6 · MD3E) / iPadOS（多窗口原生菜单栏自动协作隐藏）
  - `[x]` `bern::platform` 扩展：系统位图剪贴板读写、系统字体枚举、全平台统一隐藏系统光标、外部 AI 对接提示词（`bern::external_ai`）
  - `[x]` 基于 `quickjs-ng`（`bern::script`）的沙箱插件运行时与[wgpu 与 WebGPU 路径追踪桥接](WGPU.md)
- `[x]` **M4 · `misa-rin-protocol` & `misa-rin-core` 全状态机**：完整覆盖 **22 项工具**、**11 通道笔刷动力学与图形化曲线编辑器**、**14 项滤镜**、**27 种图层/笔刷混合模式**、**64×64 分块增量零拷贝 Undo/Redo**、对称绘画、透视尺、自由变换、钢笔路径、动作批处理、可绘制 3D 图层、插件沙箱与加速商店客户端、5 语严格本地化、59 项自定义快捷键与偏好全文实时搜索。
- `[x]` **M5 · 10 类跨端 `NativeView` 与 7 套平台后端**：
  - `[x]` **macOS（SwiftUI + Metal）**：`CAMetalLayer` + `CADisplayLink` 高刷画布 + `NSEvent` 数位板压感/悬停/擦除端/笔杆旋转（已正式发版 `.dmg`）
  - `[x]` **Windows（WinUI 3 + XAML Islands + D3D11/D2D 1.1）**：独立高刷 SwapChainPanel 渲染线程、Wintab 批量直读、`WM_POINTER` 压感回退与 GPU 字形 FPS 角标。使用 [Windows 构建脚本](../tools/windows/build.ps1) 分别生成 `windows-win11`（纯 WinUI 3）与 `windows-win10`（纯 XAML Islands）独立版本。
  - `[x]` **Linux · GTK 4 / libadwaita（GNOME）**：零依赖 OpenGL/GLES GPU 画布（GLArea 裁剪 + 增量 GPU Mipmap）+ Cairo Mipmap 缓存回退 + Wayland GL 优先 + XInput2 压感（已正式发版 `-gtk(gnome)`）
  - `[x]` **Linux · Qt 6 Quick / QML（KDE）**：全套 10 个 `*.qt.cpp` 原生视图 + GPU 优先 Qt 6 RHI Scene Graph 高刷画布（`QPainter` 自动回退）+ KDE Breeze 自动主题（已正式发版 `-qt(kde)`）
  - `[x]` **Material 3 Expressive（GPUI）**：全套 10 个 `*.gpui.rs` 原生视图，Linux 端已正式发版 `-md3e`（源码亦含 `macos-md3e` / `windows-md3e` 目标）
  - `[x]` **iPadOS / iOS（SwiftUI）**：240Hz Coalesced/Predicted 采样 + 防误触 + Apple Pencil 2 双击 & Apple Pencil Pro 捏合/悬停/倾角/笔杆旋转（已正式发版 `.ipa`）
  - `[x]` **Web（WASM）**：浏览器端零安装运行、Pointer Events 压感、WebGPU/Canvas 渲染与 `IndexedDB` 离线插件持久化（已线上部署 `misarin.aimes-soft.com`）
  - `[-]` **Android（Jetpack Compose）**：`Bern.toml` 已定义 `android` 目标，全部 10 个 `NativeView` 已包含 `*.compose.kt` 实现（尚未纳入 CI 正式发版矩阵）
- `[x]` **M6 · 轻量核心与插件生态解耦（超越初代 MisaRin）**：
  - `[x]` 3D 艺术字生成器（`cube-3d-text`）与 Minecraft 3D 参考模型（`minecraft-bedrock-3d`）解耦迁入官方插件商店 `AimesSoft/misarin2_plugin`
  - `[x]` 新增旗舰 3D 插件：**3D 人头绘制参考（`anime-head-3d`）**（二次元少女模型 + 6×7 视角形变 + 双光阴影 + 四视图 + 全笔刷直绘 + LT 线稿网点提取）与 **二次元人偶与打光参考（`anime-pose-3d`）**（DQS 骨骼 + 30 根手指关节 + 胸围（6 档预设，支持 −1 至 2 连续调节）、腰围、臀宽、大腿粗细和小腿粗细形态键）
  - `[x]` 新增 4 套 CC-0 官方笔刷包（共 275 支）与独立插件详情大窗（支持 GIF 动图预览与 5 语 Markdown 渲染）
  - `[x]` 上线自托管双节点插件加速镜像服务（`server/plugin-mirror` + `aimes-plugin-mirror-client`，7 级回退、单请求 `v1/bootstrap.json`、Ed25519 验签与 ETag 缓存）

---

## 1. 全部绘画与编辑工具（22 项 `CanvasTool`）

| 状态 | # | 工具 | 预设 | 默认快捷键 | 关键参数与能力 |
|---|---|---|---|---|---|
| `[x]` | 1 | `LayerAdjust` 图层移动 | 否 | `V` | 裁剪超出画布开关、拖拽平移、`Cmd/Ctrl+T` 自由变换 |
| `[x]` | 2 | `Pen` 画笔 | 是 | `B` | 1–5000px（4 档量程）、预设、防抖、实时流线 + 虚拟压感双开关、数位笔压感、触控、全局橡皮模式、画布拖拽调尺寸 |
| `[x]` | 3 | `PerspectivePen` 透视笔 | 是 | `Y` | 复用画笔参数，吸附 1/2/3 点灭点及横竖辅助线（14° 容差）+ 实时预览线 |
| `[x]` | 4 | `Spray` 喷枪 | 否 | `A` | 1–5000px（默认 120），柔和 / 飞溅粒子（`splatter`）双引擎 |
| `[x]` | 5 | `Smudge` 涂抹 | 否 | `J` | 实时马克笔混色。沿色块交界拖动即可混合两侧颜色，横穿时笔尖会短暂带色，反复涂抹可拓宽过渡。大小 8–500px、强度 0–100%、柔边 0–100% |
| `[x]` | 6 | `Liquify` 液化 | 否 | `Ctrl/Cmd+Shift+X` | 推移、膨胀、收缩、顺时针旋转、逆时针旋转、局部恢复。大小 8–500px，强度和硬度 0–100%，尺寸与强度压感可独立开关。同一图层连续液化从原图实时采样，逐笔撤销。与拖拽共享原图和恢复范围，切到其他工具时保留变形结果。 |
| `[x]` | 7 | `CurvePen` 曲线笔 | 是 | `C` | 控制点交互式样条曲线路径 + 当前笔刷沿路径平滑落笔 |
| `[x]` | 8 | `VectorPen` 钢笔（新增） | 是 | `P` | Photoshop 风格贝塞尔矢量钢笔：尖角/平滑锚点、双控制柄编辑、Path / Shape 双模式、路径转选区 / 描边 / 填充 |
| `[x]` | 9 | `Shape` 形状工具 | 是 | `U` | 矩形 / 椭圆 / 三角形 / 直线、实心填充开关、动态工具图标 |
| `[x]` | 10 | `Eraser` 橡皮擦 | 是 | `E` | 独立 1–5000px 4 档量程、预设、防抖、流线、压感 |
| `[x]` | 11 | `IntersectEraser` 交叉线橡皮 | 否 | `Shift+E` | 擦除至交点 |
| `[x]` | 12 | `Bucket` 油漆桶 | 否 | `G` | 容差 0–255、按线头方向预测闭合（0–64 px，0 关闭）、抗锯齿 0–9、跨层采样、连续、吞并色线（all/red/green/blue），兼容可绘制 3D 图层 UV 填色 |
| `[x]` | 13 | `EncloseFill` 围住涂抹与穿线涂抹 | 否 | `Shift+G` | 围住白色或透明区域铺底，穿线划过多个区域预览并重新分色，默认忽略外部。按住 Shift 落笔临时切换。按线头方向预测闭合（0–64 px）、容差 0–255、扩缩 −16 到 +16 px、抗锯齿 0–9，可参照所有可见图层、沿画布边缘闭合 |
| `[x]` | 14 | `MagicWand` 魔棒 | 否 | `W` | 容差 0–255、连通选区蒙版 + 动态蚂蚁线 |
| `[x]` | 15 | `Eyedropper` 吸管 | 否 | `I` / `Alt` | 画布合成像素与浮动参考图卡片实时取色预览 |
| `[x]` | 16 | `Selection` 选区 | 否 | `M` | 矩形 / 椭圆 / 多边形套索、叠加选区开关 / `Shift`、动态工具图标 |
| `[x]` | 17 | `Lasso` 套索 | 否 | `L` | 自由手绘选区，可切换蒙版预览 |
| `[x]` | 18 | `SelectionPen` 选区笔 | 是 | `S` | 沿用当前笔刷预设、抗锯齿与防抖，尺寸和压感开关独立。按覆盖度增减选区，`Alt` 临时反转模式。使用选区笔时仅显示紫色蒙版，切换工具后恢复蚂蚁线 |
| `[x]` | 19 | `Text` 文本 | 否 | `T` | 系统字体、字号 6–200、行高 0.5–3.0、字距 -100..200、对齐、横/竖排、抗锯齿、描边、可编辑矢量文本层 + 光标旁原地定格防误触提示 + 栅格化 |
| `[x]` | 20 | `Hand` 抓手 | 否 | `H` / `Space` | 平移画布视口 |
| `[x]` | 21 | `Rotate` 旋转视图 | 否 | `R` | -180°..+180° 滑块、复位 0°、画布拖拽旋转 |
| `[x]` | 22 | `Grab` 拖拽 | 否 | `Shift+J` | 从落笔点实时牵拉，回到起点复原，抬笔定形。直径 8–500 px，支持对称、选区、锁定透明度和动作回放。与液化共享原图和局部恢复。 |

- `[x]` **Clean-room 笔刷生态**：内置 **11 支 `.mrb`**（`pencil`, `cel`, `pen`, `sumi_e`, `chalk`, `screentone`, `pixel`, `triangle`, `square`, `star`, `foam`）+ 4 个内置 `.svg` 笔尖 + 11 通道传感器动力学与全端图形化三次样条曲线编辑器 + 双笔尖 Masked Brush + 无缝纸纹 + 27 种笔刷级混合模式 + Color Smudge 厚涂 + 支持 `.mrb` / `.abr` / `.kpp` / `.bundle` / `.myb`（含 `.gbr` / `.gih` / `.pat`）导入，以及官方商店 275 支免费 CC-0 笔刷包。

---

## 2. 全部滤镜、调整与赛璐璐专用算法（14 项）

- **实时预览非模态图层滤镜（11 项，Photoshop 风格右上角浮动面板，60Hz 连续预览）**：
  - `[x]` [边缘柔化](EDGE_SOFTENING.md)（0 档关闭，1–9 档统一按铅笔笔尖重建轮廓覆盖率，默认 1 档，调高档位逐渐加宽过渡）
  - `[x]` 线条收窄（形态学腐蚀，0–20 px，步长 0.01 px）
  - `[x]` 填色扩展（形态学膨胀，0–20 px，步长 0.01 px）
  - `[x]` 高斯模糊（0–1000px）
  - `[x]` 去除漏色（0–20px 透明针眼填补）
  - `[x]` 色相/饱和度（H -180..180 / S -100..100 / L -100..100）
  - `[x]` 亮度/对比度（-100..100）
  - `[x]` 色彩范围减色（5-bit 分桶统计，1–256 色量化重映射）
  - `[x]` 黑白调整（黑场 / 白场 / 中间调）
  - `[x]` 二值化（Alpha 阈值 0–255）
  - `[x]` 提取线稿（扫描纸绘去背，保留黑/红/蓝/绿线稿）
- **即时执行图层滤镜（1 项）**：
  - `[x]` 颜色反相（立即生效）
- **导出管线滤镜（2 项）**：
  - `[x]` 导出前二次边缘柔化（0–9 级）
  - `[x]` 位图转 SVG 矢量化导出（2–16 色 + Douglas-Peucker `ε = 0.5–4.0`）

---

## 3. 图层、对称绘画、自由变换、选区、视图、色彩、参考图与 3D 插件生态

- `[x]` **27 种图层混合模式**：`normal`, `multiply`, `dissolve`, `darken`, `colorBurn`, `linearBurn`, `darkerColor`, `lighten`, `screen`, `colorDodge`, `linearDodge`, `lighterColor`, `overlay`, `softLight`, `hardLight`, `vividLight`, `linearLight`, `pinLight`, `hardMix`, `difference`, `exclusion`, `subtract`, `divide`, `hue`, `saturation`, `color`, `luminosity`
- `[x]` **图层全操作与增量历史**：`64×64` 分块增量零拷贝 Undo/Redo、`rayon` 并行合成、新建/删除/复制/向下合并/栅格化文本/整行拖拽重排/双击弹窗重命名/清空/填充/剪贴蒙版/锁定透明像素（Alpha Lock）/图层锁定/实时不透明度与 128px 缩略图/右键菜单
- `[x]` **可绘制 3D 图层（新增，`.rin` v10 `SC3D`）**：支持将 3D 场景作为原生图层管理，在模型表面直接使用全套笔刷绘制与油漆桶 UV 填色，并支持双光源阴影、同步四视图与 LT 线稿/网点提取管线
- `[x]` **对称绘画（新增）**：垂直 / 水平 / 四象限 / 3–16 折辐射万花筒对称轴实时绘制
- `[x]` **自由变换（`Cmd/Ctrl+T`）**：10 手柄（平移 + 4 角 + 4 边 + 顶部旋转）、0.02x–64x 缩放、复位 / Enter / Esc
- `[x]` **选区与剪贴板**：全选 / 取消 / 反选 / 剪切 / 复制 / 粘贴为新图层 / 删除选区 / 动态蚂蚁线
- `[x]` **视图与画布几何**：Krita 风格 `Smart` / `Smooth` / `Nearest` 视口缩放过滤、1:1 物理尺寸三环画笔光标、单 Pass GPU 字形图集标尺、双指捏合缩放旋转/轻拍撤销/快滑复位、顺逆 90°&180°、水平垂直翻转、图像/画布大小（9 宫格锚点）、1/2/3 点可拖透视尺、像素网格（`Q`）、黑白校色（`K`）、水平镜像（`F`）、平铺无缝预览、性能 HUD（FPS / 进程 CPU % / 笔迹延迟 / Rev）
- `[x]` **取色器与调色盘**：4 种取色模式（方框/色环/数值滑块/画板面板）、红蓝绿赛璐璐色线预设、最近颜色、独立浮动调色盘窗口（画布提色 2–32 色 / 渐变调色盘 / `.gpl` `.ase` `.aseprite` `.json` 读写）
- `[x]` **多实例浮动参考图窗口**：画布快照 / 本地导入、多卡并行、独立缩放平移、吸管直接取色
- `[x]` **沙箱插件生态与官方 3D 工作室**（托管于 `AimesSoft/misarin2_plugin`，免重启热重载，桌面和移动端使用 wgpu 路径追踪，浏览器使用 WebGPU）：
  - `[x]` **`anime-head-3d`（3D 人头绘制参考）**：二次元少女 3D 人头（6×7 视角形变、左右独立 UV）+ Face Mixer 混血 + 七大部位五官调节 + 双光阴影 + 四视图 + 全笔刷直绘 + 一键 LT 线稿网点提取
  - `[x]` **`anime-pose-3d`（二次元人偶与打光参考）**：6 头身二次元人偶、DQS 骨骼、30 根手指关节、胸围（6 档预设，支持 −1 至 2 连续调节）、腰围、臀宽、大腿粗细和小腿粗细形态键、7 机位视角、Cel/Sketch/Sculpt 三渲染模式、6 套打光预设与一键烘焙到图层
  - `[x]` **`cube-3d-text`（3D 艺术字生成器，已迁入插件）**：多文本对象、18 套材质预设与自定义贴图、系统字体转换、插入画布图层与 PNG / GLB / glTF / OBJ / STL 导出
  - `[x]` **`minecraft-bedrock-3d`（Minecraft 3D 参考模型，已迁入插件）**：Steve/Alex/方块/自定义 JSON 实时皮肤映射、悬浮 3D 视口、六视图、42 组姿势动画与原生 GPU 路径追踪光照（含体积云天空）烘焙

---

## 4. 文件格式与系统 I/O

- `[x]` `.rin` 原生工程读写（读 v4–v10 / 写 v10，含 `ALCK` 透明锁与 `SC3D` 可绘制 3D 图层块）+ 快速摘要 + 自动保存项目管理与容量清理（100–5000 MB）+ 最近项目索引
- `[x]` `.psd` / `.psb` 多图层导入（1/8/16/32 位色深、15 种调整图层、`lfx2` 样式、`moxcms` ICC）+ 8BPS `.psd` 导出
- `[x]` `.sai2` 完整导入 & 导出（`intg` / `layr` / `lpix`）
- `[x]` `.mrb` 笔刷包读写 + `.abr` / `.kpp` / `.bundle` / `.myb` / `.gbr` / `.gih` / `.pat` 导入 + `.msr` 插件/笔刷包导出打包
- `[x]` `.atn` / `.mra` / `.json` 动作导入与 `.mra` / `.json` 导出 + 多文件批处理
- `[x]` 常规图片（PNG / JPEG / BMP / GIF / WebP / SVG）导入 + PNG（无损）/ WebP（无损 & 有损）/ SVG（矢量化）导出
- `[x]` 桌面文件拖入、文件管理器定位（`reveal_project`）、系统位图剪贴板读写（桌面与 iPadOS 均已验收）；`[-]` Android 自定义导出目录（代码已实现，尚未纳入正式发版）

---

## 5. 菜单、弹窗、工作区、偏好设置、快捷键与 5 套本地化

- `[x]` **完整原生顶层菜单栏**：应用 / 文件 / 编辑 / 图像 / 图层 / 选择 / 滤镜 / 工具 / 视图 / 工作区 / 窗口（macOS / Windows / Linux GTK·Qt·MD3E / iPadOS 自适应应用内菜单栏均已正式上线）
- `[x]` **全新偏好设置系统（5 页 + 实时全文搜索）**：
  - 左侧导航目录（常规 / 画布 / 笔刷与压感 / 快捷键 / 存储与诊断），支持 24 项设置与 59 条快捷键的 5 语实时搜索直达；
  - 内置跨端交互式 **压感实验室（Pressure Lab）**、可导入导出的 **59 项自定义快捷键方案**、手写板诊断日志终端，以及整合六端真实渲染后端上报的 **渲染诊断**（支持一键复制诊断摘要）
- `[x]` **独立插件管理器与插件详情大窗**：支持 7 级镜像回退（双节点加速镜像 + Ed25519 签名校验 + 单请求 `v1/bootstrap.json` + ETag 缓存）、GIF 动图预览、5 语 Markdown README 渲染、本地 `.msr` 导入与打包
- `[x]` **全套工作台与弹窗**：`Floating` / `SAI2` / `CSP` 三种停靠布局 + 3 档纯中性暗房明度预设（`DeepGraphite` / `BalancedGray` / `SoftNeutral`）+ iPad 同源可折叠工作台 + iPhone 紧凑折叠布局；关于弹窗内置「对接外部 AI」提示词一键复制按钮
- `[x]` **5 套严格本地化**：`zh-Hans` / `zh-Hant` / `en` / `ja` / `ko`（`strict = true` 零遗漏，完整覆盖主程序 UI、内置笔刷、动作滤镜、偏好搜索与插件商店/详情）
