<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/app_icon_dark.png" />
  <source media="(prefers-color-scheme: light)" srcset="assets/app_icon.png" />
  <img src="assets/app_icon.png" width="108" alt="MisaRin2 Logo" />
</picture>

# MisaRin2

**新一代纯 Rust + 原生界面跨平台 2D 赛璐璐插画与数字绘图工作室**  
**Next-generation native cross-platform 2D cel-art & digital illustration studio written in Rust + Bern.**

<p>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-black.svg?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/Rust-2024%20(1.100%2B)-DEA584.svg?style=flat-square&logo=rust&logoColor=white" alt="Rust 2024 (1.100+)" />
  <a href="https://github.com/AimesSoft/Bern"><img src="https://img.shields.io/badge/UI-Bern%20Native-111111.svg?style=flat-square" alt="Bern Native UI" /></a>
  <img src="https://img.shields.io/badge/Platform-macOS%20%7C%20Windows%20%7C%20Linux%20(GTK%2FQt%2FMD3E)%20%7C%20iPadOS%20%7C%20Web-2D2D2D.svg?style=flat-square" alt="macOS · Windows · Linux · iPadOS · Web" />
  <a href="https://misarin.aimes-soft.com"><img src="https://img.shields.io/badge/Web-misarin.aimes--soft.com-1A1A1A.svg?style=flat-square" alt="Web Online" /></a>
  <a href="https://github.com/AimesSoft/MisaRin2/releases"><img src="https://img.shields.io/github/v/release/AimesSoft/MisaRin2?include_prereleases&style=flat-square&color=4A4A4A&label=Releases" alt="Releases" /></a>
  <a href="https://github.com/AimesSoft/misarin2_plugin"><img src="https://img.shields.io/badge/Plugins-Official%20Store-333333.svg?style=flat-square" alt="Official Plugin Store" /></a>
</p>

<p>
  <a href="https://misarin.aimes-soft.com">在线体验 (Web)</a> · <a href="#简体中文">简体中文</a> · <a href="#english">English</a> · <a href="docs/FEATURE_PARITY.md">功能追踪清单</a>
</p>

<img src="docs/screenshots/macos-darkroom.png" alt="MisaRin2 macOS Darkroom Workspace" width="100%" />

</div>

---

## 简体中文

### 项目简介

**MisaRin2** 是面向赛璐璐上色、线稿勾勒与数字插画创作的新一代跨平台绘图软件，也是初代 Flutter 版 [AimesSoft/MisaRin](https://github.com/AimesSoft/MisaRin) 的纯 Rust 原生演进版本。

在 **MisaRin2** 中，工程编解码、色彩算法、Clean-room 笔触动力学、图层并行合成、漫画排版、可绘制 3D 图层与原生 3D 宿主均由纯 Rust 工作空间统一实现，并基于 [Bern](https://github.com/AimesSoft/Bern) 驱动各平台的**真实原生控件与硬件图形管线**，在保持纯中性黑白灰暗房视觉秩序的同时，带来低延迟、高跟手的绘图体验。

同时，MisaRin2 采用**「轻量核心 + 沙箱插件生态」**架构：将 3D 人头绘制参考、二次元人偶打光参考、3D 艺术字、Minecraft 3D 参考模型与大型 CC-0 笔刷包等重型能力解耦至官方插件商店按需安装，既保持主程序轻量迅速，又支持桌面端与 Web 端免重启热加载扩展。

### 跨平台实机展示

| Windows 11 · WinUI 3（浅色工作区） | iPadOS · SwiftUI（Apple Pencil Pro 布局） |
| :---: | :---: |
| <img src="docs/screenshots/windows-light-workspace.png" alt="MisaRin2 Windows 11 WinUI 3 Light Workspace" width="100%" /> | <img src="docs/screenshots/ipados-workspace.png" alt="MisaRin2 iPadOS Adaptive Split Workspace" width="100%" /> |

| Linux · GTK 4 / GNOME | Linux · Qt 6 / KDE |
| :---: | :---: |
| <img src="docs/screenshots/linux-gtk-workspace.png" alt="MisaRin2 Linux GTK 4 GNOME Workspace" width="100%" /> | <img src="docs/screenshots/linux-qt-workspace.png" alt="MisaRin2 Linux Qt 6 KDE Workspace" width="100%" /> |

| Linux · Material 3 Expressive (GPUI) | 全新偏好设置与交互式压感实验室 |
| :---: | :---: |
| <img src="docs/screenshots/linux-md3e-workspace.png" alt="MisaRin2 Linux Material 3 Expressive GPUI Workspace" width="100%" /> | <img src="docs/screenshots/preferences-pressure-lab.png" alt="MisaRin2 Preferences & Pressure Lab" width="100%" /> |

| 官方插件商店（3D 扩展与 CC-0 笔刷包） | 二次元人偶与打光参考（官方 3D 插件） |
| :---: | :---: |
| <img src="docs/screenshots/plugin-store.png" alt="MisaRin2 Official Plugin Store" width="100%" /> | <img src="docs/screenshots/anime-pose-3d.png" alt="MisaRin2 Anime 3D Pose & Lighting Studio" width="100%" /> |

### 核心特性

#### 跨平台原生架构与输入设备
- **桌面端正式发行**：
  - **macOS** (`arm64` / `x64`)：SwiftUI 原生界面 + Metal (`CAMetalLayer`) + `CADisplayLink` 高刷自适应画布，直连 `NSEvent` 数位板压感、悬停、擦除端与笔杆旋转。
  - **Windows** (`x64` / `arm64`)：WinUI 3 原生界面 + Direct3D 11 / Direct2D 1.1 SwapChain 独立高刷渲染线程与 Wintab 直读数位笔输入，驱动或设备不可用时自动使用原有的 `WM_POINTER` 路径，提供用户级 `.msi` 安装程序与 `.zip` 便携包。
  - **Linux 三套 UI 版本** (`x64` / `arm64`，均提供 `.deb` 与 `.tar.gz`)：
    - **GTK 4 / libadwaita (`-gtk(gnome)`)**：零额外依赖 OpenGL/GLES GPU 画布（GLArea 视口裁剪 + 增量 GPU Mipmap）、Cairo Mipmap 缓存回退、Wayland GL 渲染优先与 XInput2 压感；
    - **Qt 6 Quick / QML (`-qt(kde)`)**：原生 Qt 6 后端与全套 10 个原生视图，GPU 优先 Qt 6 RHI Scene Graph 高刷画布（`QPainter` 自动无感回退）、KDE Breeze 自动主题，零 GTK 运行时依赖；
    - **Material 3 Expressive (`-md3e`)**：基于 GPUI 的跨桌面 GPU 界面版本（源码层亦包含 `macos-md3e` / `windows-md3e` 目标）。
- **iPadOS 正式发行版（`.ipa`）与 Apple Pencil Pro**：提供官方 `*-ipad.ipa` 安装包（ad-hoc 签名，可通过 AltStore / Sideloadly 或开发者证书重签安装），支持自适应分栏、可折叠检查器、多窗口协作自动隐藏的应用内菜单栏、240Hz Coalesced/Predicted 采样、防误触，以及 **Apple Pencil 2 双击**与 **Apple Pencil Pro 捏合（Squeeze）、悬停、倾角与笔杆旋转（Barrel Rotation）**（源码层亦包含 Android Jetpack Compose 目标及全套 10 个原生视图实现）。
- **Web 在线版（WASM）**：访问 [misarin.aimes-soft.com](https://misarin.aimes-soft.com) 零安装即开即用，支持浏览器画布、Pointer Events 压感与基于 `IndexedDB` 的离线插件持久化。
- **视口缩放滤镜、1:1 光标与渲染诊断**：全端实装 Krita 风格 **`Smart` / `Smooth` / `Nearest`** 视口缩放过滤（缩小采用三线性 Mipmap，小尺寸像素画自动保持清晰）、真实物理粗细 **1:1 三环画笔光标**与单 Pass GPU 字形图集标尺；偏好设置「存储与诊断」整合六端真实渲染后端诊断，性能 HUD 实时显示 FPS、进程 CPU 占用与笔迹延迟。

#### Clean-room 笔刷引擎与笔触操控
- **洁净室笔触数学内核**：支持 Wash / BuildUp 涂覆模式、亚像素超采样解析笔尖遮罩、Fritsch-Carlson PCHIP C¹ 半径插值、**11 通道传感器动力学**（压感/速度/倾角/笔杆旋转等）与全端原生图形化**三次样条曲线编辑器**。
- **丰富的笔刷表现力**：支持**双笔尖动态遮罩（Masked Brush）**、**无缝纸张纹理（`.pat` / 位图）**、HSV 色彩抖动、网点（Screentone）、**27 种笔刷级混合模式**、**厚涂混色（Color Smudge）**以及多帧 `.gih` / RGBA 彩色印章笔尖。
- **实时防抖**支持 0–100% 连续调节。拖动可微调到 1%，滚轮每格调整 4 个百分点。从零开始滚动 5 格为 20%，13 格为 52%。落笔即显示当前笔尖，新采样只修正尚未定形的线段。防抖和流线可以单独开启，也能共用一次轨迹拟合。
- **虚拟压感**根据鼠标或手指的停留时间与速度估算笔压，数位笔保留硬件压感。可在画布上拖动调节笔刷大小。
- **广泛笔刷格式兼容**：内置 11 支 `.mrb` 笔刷；原生读写 `.mrb`，并支持直接导入 **Photoshop `.abr`**、**Krita `.kpp` / `.bundle`**（含 `.gbr` / `.gih` / `.pat`）与 **MyPaint `.myb`**，商店另提供 275 支免费 CC-0 官方笔刷包。

#### 专业绘图工具箱、可绘制 3D 图层与工作流
- **全套 24 种内置绘画与辅助工具**：
  - 选区（`M`）、套索（`L`）、魔棒 (`W`)、独立**选区笔 (`S`)**、图层移动 (`V`)、**裁剪画布 (`C`)**。
  - 拖动边框或角点裁剪，可向外扩展透明画布。框内移动画面，框外旋转，或用「拉直」沿参照物画线。按住 Shift 保持比例，Alt/Option 从中心调整。双击或回车确认，Esc 取消。默认保留画布外内容，保存为 .rin 后仍可扩回。
  - 画笔 (`B`)、**透视笔 (`Y`)**、喷枪 (`A`，柔和/飞溅粒子)、涂抹 (`J`)、拖拽 (`Shift+J`)、**液化 (`Ctrl/Cmd+Shift+X`)**、橡皮擦 (`E` 及全局透明画笔切换)、交叉线橡皮 (`Shift+E`)、油漆桶 (`G`，含闭合间隙/跨层采样/吞并色线/3D 图层 UV 填色)、吸管 (`I`)；
  - **拖拽** 按住一个点，拖动周围的画面。拖回起点复原，松手定形，一次拖拽可一步撤销。直径 8–500 px，独立于液化。可以在拖拽和液化之间切换，用液化的「恢复」局部刷回原图。
  - **围住涂抹与穿线涂抹（`Shift+G`）** 共用油漆桶旁的工具。在线稿下方选中空白层，先圈住人物铺底，换色后用穿线模式划过发束等区域。可以直接在底色层分色，也可以在线稿与底色之间新建图层。拖动预览，抬笔一次填充，单击只填一块。默认跳过外部背景，已有选区限制落色范围。按住 `Shift` 落笔可临时切换模式，每笔可单独撤销。
  - **间隙** 控制油漆桶连续填充、围住涂抹和穿线涂抹的最大补线距离。两端相向时顺着线头的走势补出曲线，单个线头也可延伸到另一条线。补线只在填色时生效，原线稿保持不变。设为 0 关闭，最大 64 像素。
  - **曲线笔 (`Shift+C`)**、**PS 风格贝塞尔钢笔 (`P`)**（尖角/平滑锚点、手柄调节、Path/Shape 模式与路径转选区/描边/填充）、形状 (`U`)；
  - 漫画横竖排可编辑**文字图层 (`T`)**（带光标旁原地定格防误触提示）、抓手 (`H`) 与视图旋转 (`R`)。
- **图层、可绘制 3D 图层与增量历史**：
  - **`64×64` 分块增量零拷贝 Undo/Redo** 与 `rayon` 多核并行图层合成；
  - **27 种图层混合模式**、**剪贴蒙版**、**锁定透明像素（Alpha Lock）**、图层锁定、整行拖拽排序、双击重命名与实时缩略图；
  - **可绘制 3D 图层（`.rin` v10 `SC3D`）**：支持直接将 3D 参考模型作为原生图层管理，在模型表面使用全套笔刷直接绘制与 UV 油漆桶填色，配套视角形变与五官调节、双光源阴影、同步四视图以及一键 **LT 线稿与网点提取管线**；
  - **对称绘画**（垂直 / 水平 / 四象限 / 3–16 折辐射万花筒）、**1/2/3 点可拖拽透视尺**、10 手柄**自由变换（`Cmd/Ctrl+T`）**、水平镜像预览 (`F`)、像素网格 (`Q`) 与黑白校色 (`K`)。
- **14 项滤镜与色彩工具（非模态 60Hz 实时预览）**：
  - 11 项实时预览图层滤镜（Photoshop 风格右上角非模态浮层）：边缘柔化、线条收窄、填色扩展、去除漏色、高斯模糊、色相/饱和度、亮度/对比度、色彩范围减色、黑白、二值化、扫描纸绘提取线稿；
  - 1 项即时执行图层滤镜：颜色反相；
  - 2 项导出滤镜：导出前二次边缘柔化、位图转 SVG 矢量化。
- **Photoshop 同款动作系统与批处理**：支持动作录制与回放、导入 **`.atn` / `.mra`**、画布脚本执行与多文件批处理。
- **全新偏好设置与可定制工作台**：
  - 5 分类侧栏偏好设置（常规 / 画布 / 笔刷与压感 / 快捷键 / 存储与诊断），内置全端交互式**压感实验室（Pressure Lab）**、**59 项可自定义快捷键**、**24 项设置 + 59 条快捷键的 5 语实时全文搜索定位**与六端真实**渲染诊断**；
  - 多实例**浮动参考图像窗口**（画布快照、图片导入与吸管取色）、独立**调色盘窗口**；
  - **调色盘分组**。右键色块选择「编辑分组」，填写用途（如头发）、色组（如冰蓝）和明暗。相同用途与色组的色块会排在一起，完整的一套从左到右依次为亮部、中间色、暗部。导出 JSON 可保留分组；
  - 支持 `Floating` / `SAI2` / `CSP` 三种停靠布局、可调双栏与三档中性黑白灰暗房明度预设；关于弹窗提供**「对接外部 AI」**提示词一键复制入口；
  - 完整支持 **简体中文、繁體中文、English、日本語、한국어** 5 种界面语言（涵盖 UI、内置笔刷与插件商店/详情）及两段式渐进 Tooltip。

#### 文件格式互通
| 类别 | 支持格式 |
| :--- | :--- |
| **多图层工程** | 原生 `.rin`（读取 v4–v10，写出 v10，含 `ALCK` 透明锁与 `SC3D` 可绘制 3D 图层块）、`.psd` / `.psb`（多图层导入，支持 1/8/16/32 位色深、15 种调整图层、`lfx2` 图层样式与 `moxcms` ICC 色彩管理；支持 8BPS `.psd` 导出）、`.sai2`（完整导入与导出） |
| **位图与矢量** | 导入：PNG、JPEG、BMP、GIF、WebP、SVG（自定义栅格尺寸）<br>导出：PNG（无损）、WebP（无损 / 有损）、SVG（矢量化导出） |
| **笔刷与纹理** | `.mrb`（读写）；导入 `.abr`、`.kpp`、`.bundle`、`.myb`、`.gbr`、`.gih`、`.pat` |
| **调色盘与动作** | 调色盘读写 `.gpl`、`.ase`、`.aseprite`、`.json`；动作导入 `.atn` / `.mra` / `.json`，导出 `.mra` / `.json` |

---

### 插件生态与官方插件商店

为了保持主程序包体精简与按需扩展，MisaRin2 内置完整的**插件管理器与官方插件商店**（数据源：[AimesSoft/misarin2_plugin](https://github.com/AimesSoft/misarin2_plugin)）：

- **安全沙箱与热重载**：基于 `quickjs-ng`（`bern::script`）运行插件脚本，实行默认拒绝（Deny-by-default）的细粒度权限声明与商店清单权限/SHA-256 强校验；安装、启停、更新后 3D 资产与笔刷库**免重启即时热重载**。
- **无缝界面融合与 GPU 路径追踪**：插件可将入口精准挂载至参考图面板、文本工具栏、滤镜菜单、可绘制 3D 图层或独立悬浮卡片/模态窗，并可调用宿主原生的 `viewport_3d` 与**GPU 路径追踪器**（桌面与移动端使用 wgpu，浏览器使用 WebGPU，共用 WGSL 并支持 CPU 回退）。
- **双节点加速镜像与强验签**：内置日本上游 + 国内下游双节点加速镜像服务（[`server/plugin-mirror`](server/plugin-mirror/deploy/README.md)）与 **7 级镜像回退**，支持单请求 `v1/bootstrap.json` 聚合、**Ed25519 响应签名与 SHA-256 校验**、ETag 缓存与粘性健康源切换；提供支持 **GIF 动图预览与 5 语 Markdown README 渲染**的独立插件详情大窗，支持将本地笔刷打包为 `.msr` 导出/提交，桌面端与 Web 端（`IndexedDB`）均支持持久化。

#### 官方商店代表插件与笔刷包

> **说明**：早期版本中的 **「3D 艺术字生成器」** 与 **「Minecraft 3D 参考模型」** 现已解耦迁入官方插件商店，并新增旗舰级 **「3D 人头绘制参考」**、**「二次元人偶与打光参考」** 与 4 套官方 CC-0 笔刷包（共 275 支）。所有扩展均可在应用内「插件管理器 → 插件商店」一键安装。

| 插件 ID | 名称 | 类型 | 状态说明 | 核心功能 |
| :--- | :--- | :--- | :--- | :--- |
| `anime-head-3d` | **3D 人头绘制参考** | 3D 插件 | 全新推出 | 二次元少女 3D 人头（6×7 视角形变、左右独立 UV），支持 Face Mixer 混血、七大部位五官调节、双光源阴影、同步四视图、全笔刷直绘与一键 LT 线稿网点提取 |
| `anime-pose-3d` | **二次元人偶与打光参考** | 3D 插件 | 官方旗舰 | 6 头身二次元 3D 参考人偶，支持 DQS 骨骼、30 根手指关节、可独立调节的胸围（6 档预设，支持 −1 至 2 连续调节）、腰围、臀宽、大腿粗细和小腿粗细、7 机位视角、Cel/Sketch/Sculpt 三渲染模式、6 套打光预设与一键烘焙到图层 |
| `cube-3d-text` | **3D 艺术字生成器** | 3D 插件 | 已迁入插件 | 多对象 3D 像素/矢量艺术字排版、18 套材质预设与自定义贴图、系统字体转换、插入画布及 PNG/GLB/glTF/OBJ/STL 导出 |
| `minecraft-bedrock-3d` | **Minecraft 3D 参考模型** | 3D 插件 | 已迁入插件 | 画布实时皮肤映射（Steve/Alex/方块/自定义模型）、悬浮 3D 卡片、2×3 六视图、42 组姿势动画与[GPU 路径追踪](docs/WGPU.md)光照（含体积云天空）烘焙 |
| `classic-collection-brushes` | **经典传统媒介笔刷包** | 笔刷包 | 官方 CC-0 | **131 支** KPP 笔刷：炭笔、粉笔、鬃毛刷、像素点绘、排线与自然肌理 |
| `studio-essentials-brushes` | **现代画室综合笔刷包** | 笔刷包 | 官方 CC-0 | **117 支** KPP 笔刷：铅笔、勾线钢笔、马克笔、喷枪、油画混色、水彩等 |
| `watercolor-sketch-brushes` | **水彩与素描扩展笔刷包** | 笔刷包 | 官方 CC-0 | **21 支**笔刷（16 KPP + 5 MYB）及配套无缝水彩纸纹理 |
| `rgba-impasto-brushes` | **RGBA 厚涂油画笔刷包** | 笔刷包 | 官方 CC-0 | **6 支** KPP 笔刷，支持多色 RGBA 彩色印章与立体涂抹厚涂肌理 |

---

### 在线体验与下载

- **在线版（Web）**：无需安装，直接在浏览器中访问 [https://misarin.aimes-soft.com](https://misarin.aimes-soft.com) 即可使用（含在线插件商店与本地离线持久化）。
- **全平台安装包**：前往 [GitHub Releases](https://github.com/AimesSoft/MisaRin2/releases) 下载对应平台的预编译安装包（附 `SHA256SUMS.txt` 校验）：

| 平台 | 架构 / UI 形态 | 安装包格式 |
| :--- | :--- | :--- |
| **macOS** | Apple Silicon (`arm64`) / Intel (`x64`) | `.dmg` |
| **Windows** | `x64` / `arm64`（WinUI 3） | `.msi` 用户级安装程序 / `.zip` 便携包 |
| **Linux (GTK / GNOME)** | `x64` / `arm64`（GTK 4 + OpenGL/GLES） | `*-gtk(gnome).deb` / `.tar.gz` |
| **Linux (Qt / KDE)** | `x64` / `arm64`（Qt 6 QML + RHI） | `*-qt(kde).deb` / `.tar.gz` |
| **Linux (MD3E)** | `x64` / `arm64`（GPUI Material 3 Expressive） | `*-md3e.deb` / `.tar.gz` |
| **iPadOS** | Apple Silicon iPad（含 Apple Pencil Pro） | `*-ipad.ipa`（ad-hoc 签名，可通过 AltStore / Sideloadly 或开发者证书重签安装） |
| **Web (WASM)** | 现代桌面与平板浏览器 | 在线访问或自托管 `*-web.tar.gz` |

### 仓库模块架构

| Crate / 子目录 | 路径 | 职责说明 |
| :--- | :--- | :--- |
| `misa-rin-protocol` | `crates/misa-rin-protocol` | Bern 强类型状态与命令协议定义（22 工具、27 混合模式、滤镜、偏好、3D 图层与 5 语契约） |
| `misa-rin-engine` | `crates/misa-rin-engine` | 纯 Rust CPU 光栅绘图引擎、Clean-room 笔刷数学与双笔尖/混色内核、滤镜、油漆桶与选区轮廓 |
| `misa-rin-formats` | `crates/misa-rin-formats` | `.rin` (v4–v10) / `.psd` / `.sai2` / `.mrb` / `.abr` / `.kpp` / `.bundle` / `.myb` / 调色盘 / `.atn` / PNG / WebP / SVG 编解码与偏好存储 |
| `misa-rin-creative` | `crates/misa-rin-creative` | 虚拟压感与笔触动力学、曲线/透视/自由变换几何、漫画横竖排文本、可绘制 3D 图层、二次元 3D 人头与 LT 线稿/网点管线、3D 艺术字、Bedrock 与二次元人偶渲染及多端原生 GPU 路径追踪桥接 |
| `misa-rin-core` | `crates/misa-rin-core` | 应用核心状态机、`64×64` 分块增量 Undo、实时流线、钢笔路径、动作批处理、插件沙箱与签名加速商店客户端、59 项快捷键/偏好全文搜索、5 语本地化与跨平台原生画布桥接 |
| `misa-rin-ui` | `crates/misa-rin-ui` | 基于 Bern 的自适应多端声明式 UI 与 **10 类原生视图组件**（完整覆盖 SwiftUI / WinUI 3 / GTK 4 / Qt 6 / GPUI MD3E / Jetpack Compose / Web） |
| `misarin-plugin-mirror` | `server/plugin-mirror` | 独立 Axum/Tokio 插件商店双节点加速与 Ed25519 签名镜像服务端（部署说明见 [`server/plugin-mirror/deploy/README.md`](server/plugin-mirror/deploy/README.md)） |

更多功能核对与迁移演进详情请参阅 [`docs/FEATURE_PARITY.md`](docs/FEATURE_PARITY.md)。

### 从源码构建

#### 前置环境

- **Rust `1.100+`**（仓库已包含 `rust-toolchain.toml` 锁定 `1.100.1`，`rustup` 会自动拉取匹配工具链）
- **`bern-cli`**（需与 `Cargo.toml` 中锁定的 `Bern` 提交一致）
- **Linux 额外系统依赖**（Ubuntu / Debian）：
  - **GTK 4 目标 (`linux`)**：
    ```bash
    sudo apt-get update
    sudo apt-get install -y pkg-config libdbus-1-dev libgtk-4-dev libadwaita-1-dev libsoup-3.0-dev libssl-dev
    ```
  - **Qt 6 目标 (`linux-qt`)**：需安装 Qt 6 Quick / QML 与 CMake/Ninja 开发依赖；**MD3E 目标 (`linux-md3e`)** 需安装 Vulkan/Wayland/X11 开发库。
- **Web 目标额外依赖**：`rustup target add wasm32-unknown-unknown` 及与 `Cargo.lock` 同版本的 `wasm-bindgen-cli`

#### 构建 Windows 原生版

在仓库根目录用 PowerShell 运行下列命令。脚本在 `target/bern-windows` 中单独构建与 `Cargo.toml` 固定版本一致的 Bern 生成器。启动优化和手势卸载修复已包含在该版本中。脚本会校验提交号和源码状态，并保留全局 CLI 和 Cargo 检出的源码。

```powershell
.\tools\windows\build.ps1                                       # Windows 11 (WinUI 3) Release
.\tools\windows\build.ps1 -Target windows-win10                 # Windows 10 (XAML Islands) Release
.\tools\windows\build.ps1 -Action package -Target windows-win11 # Windows 11 MSI 与便携包
.\tools\windows\build.ps1 -Action package -Target windows-win10 # Windows 10 MSI 与便携包
```

Windows 的 MSI 和 ZIP 同时包含两套原生前端。程序优先使用 WinUI 3，只有已安装的和系统内置的 Windows App Runtime 2 均不可用时才自动回退到系统 XAML Islands。脚本启用 `BERN_WINDOWS_STARTUP=parallel`，让引擎与 WinUI 3 并行初始化。主窗口和原生控件始终由界面线程创建。文件激活和系统 XAML 回退保留同步启动顺序。开发测试可在单个进程中设置 `BERN_APP_RUNTIME=none` 来验证回退。

画布通过系统目录中的 `Wintab32.dll` 批量读取坐标、压感、时间戳及驱动支持的倾斜和旋转。没有兼容设备时仍可使用 Windows 笔输入、鼠标和触摸。驱动断开或窗口失焦会结束当前笔画。可在 Visual Studio 开发者命令提示符运行 [Wintab 测试](crates/misa-rin-core/tests/wintab_win32.cpp)，编译命令见文件头。

#### 复测首墨与连续绘制

在仓库根目录设置 `MISARIN_INK_CSV` 和 `MISARIN_DRAG_CSV` 为两个可写的 CSV 文件路径，然后运行以下测试。省略环境变量时只运行较短的正确性测试。

```sh
cargo test --locked --release -p misa-rin-core --test stabilizer_ink -- --test-threads=1
```

首墨测试逐档检查画笔、零压落笔、鼠标与虚拟压感，并分别打开和关闭流线。计时从原生输入接口开始，到返回包含笔迹的 BGRA 像素为止。连续绘制测试按 120–1000 Hz 输入重放，并检查逐帧预览、撤销和最终图层的一致性。两项测试均不包含显示器刷新时间。

#### 安装 `bern-cli` 并构建运行

```bash
# 1. 克隆仓库
git clone https://github.com/AimesSoft/MisaRin2.git
cd MisaRin2

# 2. 按 Cargo.toml 锁定的提交安装匹配的 bern-cli
BERN_REV=$(sed -n '/^bern = /s/.*rev = "\([^"]*\)".*/\1/p' Cargo.toml)
BERN_URL=$(sed -n '/^bern = /s/.*git = "\([^"]*\)".*/\1/p' Cargo.toml)
cargo install --locked --force --git "$BERN_URL" --rev "$BERN_REV" bern-cli

# 3. 校验工作空间与目标平台
cargo check --workspace
bern check --target macos   # 或 windows-win11 / windows-win10 / linux / linux-qt / linux-md3e / macos-md3e / windows-md3e / web / ios / android

# 4. 本地开发运行
bern run                    # 或 bern run --target macos-md3e / linux-qt / linux-md3e

# 5. 构建 Release 版本
bern build --release

# 6. 生成目标平台的发行安装包（输出至 target/bern/dist/）
bern package --target macos # 或 linux / linux-qt / linux-md3e / ios / web
```

#### 对照数位笔与虚拟压感

在画笔工具栏的「流线」旁开启「虚拟压感」，鼠标和手指绘制时会根据停留时间和移动速度估算笔压，数位笔继续使用设备上报的压力。

```bash
cargo run -p misa-rin-core --bin misarin-stylus-sim -- --preset all --compare-mouse --out-dir target/pressure-comparison
```

用 `--script stroke.json` 替换 `--preset all` 可回放自定义采样。带 `_mouse` 后缀的一组保留原轨迹和时间戳、移除压力与倾角，每组均会输出完整画布、局部刷新合成图及 `report.json` 中的指标。

### 交流与社区

欢迎加入 QQ 群 **961207150**（AimesSoft 交流群）反馈建议、分享笔刷或讨论插件开发。

### 开源协议

本项目基于 [MIT License](LICENSE) 开源。

---

## English

### Overview

**MisaRin2** is a next-generation cross-platform 2D cel-art, line-art inking, and digital illustration studio — a pure-Rust, native-UI evolution of the original Flutter-based [AimesSoft/MisaRin](https://github.com/AimesSoft/MisaRin).

In **MisaRin2**, the entire domain stack — project codecs, color algorithms, clean-room brush dynamics, parallel layer compositing, manga typography, paintable 3D layers, and native 3D hosts — lives inside a pure Rust workspace driven by [Bern](https://github.com/AimesSoft/Bern). Every platform renders genuine native system controls and direct hardware graphics under a sharp, neutral monochrome darkroom aesthetic for responsive, low-latency drawing.

MisaRin2 also embraces a **lean core + sandboxed plugin ecosystem** architecture: heavyweight optional studios such as 3D head & anime figure references, 3D typography, Minecraft 3D models, and large CC-0 brush packs are decoupled into the official plugin store for on-demand, zero-restart installation across both desktop and web.

### Cross-Platform Screenshots

| Windows 11 · WinUI 3 (Light Workspace) | iPadOS · SwiftUI (Apple Pencil Pro Layout) |
| :---: | :---: |
| <img src="docs/screenshots/windows-light-workspace.png" alt="MisaRin2 Windows 11 WinUI 3 Light Workspace" width="100%" /> | <img src="docs/screenshots/ipados-workspace.png" alt="MisaRin2 iPadOS Adaptive Split Workspace" width="100%" /> |

| Linux · GTK 4 / GNOME | Linux · Qt 6 / KDE |
| :---: | :---: |
| <img src="docs/screenshots/linux-gtk-workspace.png" alt="MisaRin2 Linux GTK 4 GNOME Workspace" width="100%" /> | <img src="docs/screenshots/linux-qt-workspace.png" alt="MisaRin2 Linux Qt 6 KDE Workspace" width="100%" /> |

| Linux · Material 3 Expressive (GPUI) | Redesigned Preferences & Interactive Pressure Lab |
| :---: | :---: |
| <img src="docs/screenshots/linux-md3e-workspace.png" alt="MisaRin2 Linux Material 3 Expressive GPUI Workspace" width="100%" /> | <img src="docs/screenshots/preferences-pressure-lab.png" alt="MisaRin2 Preferences & Pressure Lab" width="100%" /> |

| Official Plugin Store (3D Studios & CC-0 Brush Packs) | Anime 3D Pose & Lighting Studio (Official Plugin) |
| :---: | :---: |
| <img src="docs/screenshots/plugin-store.png" alt="MisaRin2 Official Plugin Store" width="100%" /> | <img src="docs/screenshots/anime-pose-3d.png" alt="MisaRin2 Anime 3D Pose & Lighting Studio" width="100%" /> |

### Key Features

#### Native Cross-Platform Architecture & Stylus Support
- **Desktop Releases**:
  - **macOS** (`arm64` / `x64`): Native SwiftUI chrome + Metal (`CAMetalLayer`) + `CADisplayLink` adaptive-refresh canvas with direct `NSEvent` stylus pressure, hover, eraser, and barrel rotation input.
  - **Windows** (`x64` / `arm64`): Native WinUI 3 with a dedicated Direct3D 11 / Direct2D 1.1 SwapChain render thread with direct Wintab pen input and automatic fallback to the existing `WM_POINTER` path, distributed as per-user `.msi` installers and portable `.zip` archives.
  - **Linux — Three Official UI Editions** (`x64` / `arm64`, `.deb` & `.tar.gz`):
    - **GTK 4 / libadwaita (`-gtk(gnome)`)**: Zero-dependency OpenGL/GLES GPU canvas (cropped GLArea + incremental GPU mipmaps), Cairo fallback mipmap cache, Wayland GL preference, and XInput2 tablet pressure;
    - **Qt 6 Quick / QML (`-qt(kde)`)**: Native Qt 6 backend with all 10 native views, GPU-first Qt 6 RHI Scene Graph high-refresh canvas (automatic `QPainter` CPU fallback), KDE Breeze theming, and zero GTK runtime dependency;
    - **Material 3 Expressive (`-md3e`)**: GPUI-powered cross-desktop GPU UI edition (`macos-md3e` and `windows-md3e` targets are also present in source).
- **iPadOS Official `.ipa` & Apple Pencil Pro**: Ships an official `*-ipad.ipa` package (ad-hoc signed; re-sign with AltStore / Sideloadly or a developer certificate), featuring adaptive split layout, collapsible inspector, auto-hiding in-app menu bar, 240Hz coalesced/predicted touch sampling, palm rejection, and full **Apple Pencil 2 (double-tap)** & **Apple Pencil Pro (squeeze, hover, tilt, barrel rotation)** support. (An Android Jetpack Compose target with all 10 native views is also implemented in source.)
- **Web Edition (WASM)**: Launch immediately at [misarin.aimes-soft.com](https://misarin.aimes-soft.com) with no installation, featuring Pointer Events stylus support and `IndexedDB`-backed offline plugin persistence.
- **Mipmap Viewport Filtering, 1:1 Cursor & Render Diagnostics**: Krita-style **`Smart` / `Smooth` / `Nearest`** viewport scaling filter (trilinear mipmaps when zoomed out, crisp nearest-neighbor for small pixel art), true physical-size **1:1 three-ring brush cursor**, and single-pass GPU glyph-atlas rulers. Integrated **Render Diagnostics** (in Preferences → Storage & Diagnostics) and performance HUD track live FPS, process CPU usage, and stroke latency.

#### Clean-Room Brush Engine & Stroke Control
- **Clean-Room Brush Math Core**: Wash and BuildUp modes, subpixel-supersampled analytic masks, Fritsch-Carlson PCHIP C¹ radius interpolation, **11-channel sensor dynamics** (pressure, speed, tilt, barrel rotation, etc.), and a native **cubic spline curve editor** across all backends.
- **Expressive Brush Features**: Dual-tip **Masked Brush**, seamless **paper textures (`.pat` / bitmaps)**, HSV color jitter, screentone, **27 per-brush blend modes**, **Color Smudge impasto blending**, and multi-frame `.gih` / RGBA color tips.
- **Live stabilization** supports every integer percentage from 0 to 100. Drag for fine adjustment or scroll by four percentage points per step. From zero, five steps reach 20% and thirteen reach 52%. The first contact draws immediately. Later samples can revise the trailing section. Streamline works independently or shares one fit with the stabilizer.
- **Virtual pressure** estimates mouse and finger pressure from dwell time and speed while retaining hardware stylus pressure. Drag on the canvas to resize the brush.
- **Broad Brush Ecosystem**: Ships with 11 built-in `.mrb` presets, native `.mrb` read/write, and direct import for **Photoshop `.abr`**, **Krita `.kpp` / `.bundle`** (including `.gbr` / `.gih` / `.pat`), and **MyPaint `.myb`**, plus 275 free CC-0 brushes in the official plugin store.

#### Complete Illustration Toolset, Paintable 3D Layers & Workflow
- **24 Built-In Painting & Utility Tools**:
  - Selection (`M`), Lasso (`L`), Magic Wand (`W`), dedicated **Selection Pen (`S`)**, Layer Move (`V`), **Crop (`C`)**.
  - Drag an edge or corner to crop or extend the canvas. Drag inside to move the image, outside to rotate it, or use Straighten along a reference line. Hold Shift to constrain the ratio or Alt/Option to resize from the center. Double-click or press Enter to apply, Esc to cancel. By default, .rin projects retain off-canvas pixels for later expansion.
  - Brush (`B`), **Perspective Pen (`Y`)**, Spray / Airbrush (`A`, soft & splatter), Smudge (`J`), Grab Warp (`Shift+J`), **Liquify (`Ctrl/Cmd+Shift+X`)**, Eraser (`E`, plus global transparent-brush toggle), Intersect Eraser (`Shift+E`), Bucket Fill (`G`, gap closing, cross-layer sampling, color-line engulfing, and 3D layer UV fill), Eyedropper (`I`);
  - **Grab Warp** pulls the pressed point and its surroundings along with the pointer. Return to the starting point to reset, or release to commit one undoable edit. Its 8–500 px diameter is independent of Liquify. Switch between both tools and use Liquify’s Restore mode to brush back parts of the original layer.
  - **Enclose & Fill and Cross & Fill (`Shift+G`)** share the tool next to Bucket Fill. On a blank layer below the line art, enclose the subject to lay down a base color. Choose another color and drag across regions to preview them on the base layer or a new layer between the base and the line art. Release to fill them in one undoable step, or tap a single region. Cross & Fill skips the exterior by default and respects selections. Hold `Shift` at the start of a stroke to switch modes for that stroke.
  - **Gap** sets the maximum distance for contiguous Bucket Fill, Enclose & Fill and Cross & Fill to bridge a break. The fill follows the directions of facing line ends to fit a curve, or extends a single end to meet another stroke. These temporary boundaries leave the original artwork intact. Set Gap to 0 to disable it or choose up to 64 pixels.
  - **Curve Pen (`Shift+C`)**, **Photoshop-style Bézier Vector Pen (`P`)** (corner/smooth anchors, handle editing, Path/Shape modes, path-to-selection/stroke/fill), Shape (`U`);
  - Editable horizontal/vertical manga **Text Layers (`T`)** with inline cursor lock hints, Hand (`H`), and Rotate View (`R`).
- **Layers, Paintable 3D Layers & Incremental History**:
  - **`64×64` tile-incremental zero-copy Undo/Redo** with multi-core `rayon` parallel layer compositing;
  - **27 layer blend modes**, **Clipping Masks**, **Alpha Lock**, layer locking, full-row drag reorder, double-click rename, and live thumbnails;
  - **Paintable 3D Layers (`.rin` v10 `SC3D`)**: Manage 3D reference models as native layers, paint directly on 3D surfaces with the full brush engine or UV bucket fill, and leverage view-dependent facial morphing, dual-light shadows, synced quad views, and one-click **LT line-art & screentone extraction**;
  - **Symmetry Painting** (vertical, horizontal, quadrant, and 3–16 fold radial kaleidoscope), **1/2/3-point draggable perspective rulers**, 10-handle **Free Transform (`Cmd/Ctrl+T`)**, horizontal mirror preview (`F`), pixel grid (`Q`), and grayscale check (`K`).
- **14 Real-Time & Export Filters (Modeless 60Hz Preview)**:
  - 11 real-time layer filters in a Photoshop-style modeless floating panel: Edge Soften, Line Narrow, Fill Expand, Remove Color Leak, Gaussian Blur, Hue/Saturation, Brightness/Contrast, Color-Range Quantize, Black & White, Binarize, and Extract Line Art (from scanned paper);
  - 1 instant layer filter: Invert;
  - 2 export filters: Pre-export Secondary Edge Soften and Bitmap-to-SVG Vectorization.
- **Actions & Batch Processing**: Record and replay Actions, import **Photoshop `.atn` / `.mra`**, run canvas scripts, and batch-process multiple files.
- **Redesigned Preferences & Customizable Workspace**:
  - 5-section sidebar Preferences (General / Canvas / Brush & Stylus / Shortcuts / Storage & Diagnostics) with a built-in cross-platform interactive **Pressure Lab**, **59 customizable shortcuts**, **real-time 5-language full-text search across 24 settings & 59 shortcuts**, and integrated **Render Diagnostics**;
  - Multi-instance **Floating Reference Image Windows** (canvas snapshots, image import, direct eyedropper sampling) and standalone **Palette Windows**;
  - **Grouped palettes**. Right-click a swatch and choose **Edit Group** to set a category, such as Hair, a set name, such as Ice Blue, and a tone. Each complete set appears in one row from light to midtone to shadow. JSON export preserves these groups.
  - `Floating` / `SAI2` / `CSP` docking layouts, resizable dual sidebars, three neutral monochrome darkroom brightness presets, and a one-click **External AI prompt copy** button in the About dialog;
  - Complete **5-language localization** (**Simplified Chinese, Traditional Chinese, English, Japanese, Korean**) across UI, built-in brushes, and the plugin store, with two-stage progressive tooltips.

#### Format Interoperability
| Category | Supported Formats |
| :--- | :--- |
| **Multi-Layer Projects** | Native `.rin` (read v4–v10, write v10, incl. `ALCK` Alpha Lock & `SC3D` paintable 3D layers), `.psd` / `.psb` (multi-layer import incl. 1/8/16/32-bit depth, 15 adjustment layers, `lfx2` layer styles & `moxcms` ICC profiles; 8BPS `.psd` export), `.sai2` (full import & export) |
| **Raster & Vector** | Import: PNG, JPEG, BMP, GIF, WebP, SVG (custom raster size)<br>Export: PNG (lossless), WebP (lossless & lossy), SVG (vectorization) |
| **Brushes & Patterns** | `.mrb` (read/write); import `.abr`, `.kpp`, `.bundle`, `.myb`, `.gbr`, `.gih`, `.pat` |
| **Palettes & Actions** | Palettes (read/write): `.gpl`, `.ase`, `.aseprite`, `.json`; Actions: import `.atn` / `.mra` / `.json`, export `.mra` / `.json` |

---

### Plugin Ecosystem & Official Store

To keep the core distribution fast and modular, MisaRin2 ships with a built-in **Plugin Manager & Official Plugin Store** (backed by [AimesSoft/misarin2_plugin](https://github.com/AimesSoft/misarin2_plugin)):

- **Sandboxed Runtime & Hot Reload**: Plugin scripts run in a `quickjs-ng` (`bern::script`) sandbox with deny-by-default permission policies, manifest permission verification, and SHA-256 checks. 3D assets and brush libraries **hot-reload instantly without restarting**.
- **Seamless UI Integration & GPU Path Tracing**: Plugins register entries directly into native slots (Reference panel, Text options bar, Filter menu, paintable 3D layers, floating cards, or modal dialogs) and invoke native host primitives including `viewport_3d` and the **GPU path tracer** (wgpu on desktop and mobile, WebGPU in browsers, shared WGSL and CPU fallback).
- **Accelerated Dual-Node Mirrors & Signature Verification**: Backed by self-hosted Japan upstream + China downstream mirrors ([`server/plugin-mirror`](server/plugin-mirror/deploy/README.md)) and **7-tier mirror fallback**, supporting single-request `v1/bootstrap.json` aggregation, **Ed25519 signature & SHA-256 verification**, ETag caching, and sticky healthy-source routing. Includes a dedicated **Plugin Detail Window** with animated **GIF previews and 5-language Markdown README rendering**, in-app `.msr` packaging, and persistent storage on both desktop and Web (`IndexedDB`).

#### Featured Official Store Plugins & Brush Packs

> **Note**: **3D Typography (`cube-3d-text`)** and **Minecraft 3D Reference Model (`minecraft-bedrock-3d`)** have been decoupled from the core app into official plugins, joined by the flagship **3D Head Drawing Reference (`anime-head-3d`)**, **Anime 3D Pose & Lighting (`anime-pose-3d`)**, and 4 official CC-0 brush packs (275 brushes) — all installable in one click from **Plugin Manager → Store**.

| Plugin ID | Name | Type | Status | Highlights |
| :--- | :--- | :--- | :--- | :--- |
| `anime-head-3d` | **3D Head Drawing Reference** | 3D Plugin | New | 3D anime girl head (6×7 view-dependent morphs, separate left and right UVs) with Face Mixer, 7-region facial sculpting, dual-light shadows, synced quad views, direct full-brush painting, and one-click LT line-art & screentone extraction |
| `anime-pose-3d` | **Anime 3D Pose & Lighting** | 3D Plugin | Flagship | 6-head anime 3D reference figure with DQS skinning, 30 finger joints, chest/bidirectional waist body morphs, 7 camera angles, Cel/Sketch/Sculpt modes, 6 lighting presets, and one-click bake to layer |
| `cube-3d-text` | **3D Typography Studio** | 3D Plugin | Moved to Plugin | Multi-object 3D pixel/vector text layout, 18 material presets & custom textures, system font conversion, canvas insertion, and PNG/GLB/glTF/OBJ/STL export |
| `minecraft-bedrock-3d` | **Minecraft 3D Reference Model** | 3D Plugin | Moved to Plugin | Live canvas-to-skin mapping (Steve/Alex/blocks/custom models), floating 3D cards, 2×3 orthographic views, 42 pose animations, and native GPU path-traced sky lighting bake |
| `classic-collection-brushes` | **Classic Traditional Media** | Brush Pack | Official CC-0 | **131** KPP brushes: charcoal, chalk, bristles, pixel dither, hatching, and natural textures |
| `studio-essentials-brushes` | **Modern Studio Essentials** | Brush Pack | Official CC-0 | **117** KPP brushes: pencils, inking pens, markers, airbrushes, oil mixing, and watercolors |
| `watercolor-sketch-brushes` | **Watercolor & Sketch Expansion** | Brush Pack | Official CC-0 | **21** brushes (16 KPP + 5 MYB) bundled with seamless watercolor paper textures |
| `rgba-impasto-brushes` | **RGBA Impasto Oil Brushes** | Brush Pack | Official CC-0 | **6** KPP brushes with multicolor RGBA bristle stamps and dimensional impasto smudging |

---

### Try Online & Download

- **Web Edition**: Try MisaRin2 directly in your browser without installation at [https://misarin.aimes-soft.com](https://misarin.aimes-soft.com) (with online plugin store & local IndexedDB persistence).
- **Prebuilt Packages**: Download packages for all platforms (verified with `SHA256SUMS.txt`) from [GitHub Releases](https://github.com/AimesSoft/MisaRin2/releases):

| Platform | Architectures / UI Edition | Packages |
| :--- | :--- | :--- |
| **macOS** | Apple Silicon (`arm64`) / Intel (`x64`) | `.dmg` |
| **Windows** | `x64` / `arm64` (WinUI 3) | `.msi` per-user installer / `.zip` portable archive |
| **Linux (GTK / GNOME)** | `x64` / `arm64` (GTK 4 + OpenGL/GLES) | `*-gtk(gnome).deb` / `.tar.gz` |
| **Linux (Qt / KDE)** | `x64` / `arm64` (Qt 6 QML + RHI) | `*-qt(kde).deb` / `.tar.gz` |
| **Linux (MD3E)** | `x64` / `arm64` (GPUI Material 3 Expressive) | `*-md3e.deb` / `.tar.gz` |
| **iPadOS** | Apple Silicon iPad (with Apple Pencil Pro) | `*-ipad.ipa` (ad-hoc signed; re-sign via AltStore, Sideloadly, or developer certificate) |
| **Web (WASM)** | Modern desktop & tablet browsers | Online web app or self-hosted `*-web.tar.gz` |

### Workspace Architecture

| Crate / Directory | Path | Responsibility |
| :--- | :--- | :--- |
| `misa-rin-protocol` | `crates/misa-rin-protocol` | Strongly-typed Bern state & command protocol definitions (22 tools, 27 blend modes, filters, preferences, 3D layers & 5-language contracts) |
| `misa-rin-engine` | `crates/misa-rin-engine` | Pure-Rust CPU raster painting engine, clean-room brush math & dual-tip/smudge kernels, filters, flood fill & selection paths |
| `misa-rin-formats` | `crates/misa-rin-formats` | Codecs & persistence for `.rin` (v4–v10), `.psd`, `.sai2`, `.mrb`, `.abr`, `.kpp`, `.bundle`, `.myb`, palettes, `.atn`, PNG, WebP, SVG & preferences |
| `misa-rin-creative` | `crates/misa-rin-creative` | Virtual pressure & stroke dynamics, curve/perspective/transform geometry, manga typography, paintable 3D layers, 3D anime head & LT pipeline, 3D text, Bedrock & Anime Pose renderers, and native GPU path-tracing bridges |
| `misa-rin-core` | `crates/misa-rin-core` | Application state machine, `64×64` tiled undo, live streamline, vector pen, actions & batching, plugin sandbox & signed accelerated store client, 59 shortcuts/preferences search, 5-language i18n & native canvas bridges |
| `misa-rin-ui` | `crates/misa-rin-ui` | Bern adaptive declarative UI and **10 native view components** across SwiftUI, WinUI 3, GTK 4, Qt 6, GPUI (MD3E), Jetpack Compose, and Web |
| `misarin-plugin-mirror` | `server/plugin-mirror` | Standalone Axum/Tokio dual-node plugin mirror & Ed25519 signing server (deployment guide in [`server/plugin-mirror/deploy/README.md`](server/plugin-mirror/deploy/README.md)) |

See [`docs/FEATURE_PARITY.md`](docs/FEATURE_PARITY.md) for the detailed feature parity and evolution checklist.

### Building from Source

#### Prerequisites

- **Rust `1.100+`** (pinned to `1.100.1` via `rust-toolchain.toml`)
- **`bern-cli`** matching the `Bern` commit pinned in `Cargo.toml`
- **Linux system libraries** (Ubuntu / Debian):
  - **GTK 4 target (`linux`)**:
    ```bash
    sudo apt-get update
    sudo apt-get install -y pkg-config libdbus-1-dev libgtk-4-dev libadwaita-1-dev libsoup-3.0-dev libssl-dev
    ```
  - **Qt 6 target (`linux-qt`)**: Qt 6 Quick / QML and CMake/Ninja dev packages; **MD3E target (`linux-md3e`)**: Vulkan / Wayland / X11 dev libraries.
- **Web target extras**: `rustup target add wasm32-unknown-unknown` and `wasm-bindgen-cli` matching the version in `Cargo.lock`

#### Build the native Windows app

From the repository root, run these commands in PowerShell. The script builds an isolated generator in `target/bern-windows` from the Bern revision pinned in `Cargo.toml`. That revision includes the startup optimization and gesture unload fix. The script checks the commit and working tree and leaves the installed CLI and Cargo checkout untouched.

```powershell
.\tools\windows\build.ps1                                       # Windows 11 (WinUI 3) Release
.\tools\windows\build.ps1 -Target windows-win10                 # Windows 10 (XAML Islands) Release
.\tools\windows\build.ps1 -Action package -Target windows-win11 # Windows 11 MSI and portable package
.\tools\windows\build.ps1 -Action package -Target windows-win10 # Windows 10 MSI and portable package
```

The Windows MSI and ZIP include both native frontends. The app prefers WinUI 3 and falls back to system XAML Islands when neither an installed nor an inbox Windows App Runtime 2 is available. The script enables `BERN_WINDOWS_STARTUP=parallel` to initialize the engine alongside WinUI 3. The UI thread creates the window and all native controls. File activation and the system XAML fallback keep their synchronous startup order. To test fallback, set `BERN_APP_RUNTIME=none` for a single process.

The canvas reads positions, pressure, timestamps and supported tilt and rotation in batches from the system `Wintab32.dll`. Windows pen, mouse and touch input remain available without a compatible tablet. Disconnecting or losing focus ends an active stroke. The [Wintab tests](crates/misa-rin-core/tests/wintab_win32.cpp) include build instructions for the Visual Studio Developer Command Prompt.

#### Measure first ink and continuous drawing

Set `MISARIN_INK_CSV` and `MISARIN_DRAG_CSV` to two writable CSV paths and run this test from the repository root. Without those variables the test runs shorter correctness checks.

```sh
cargo test --locked --release -p misa-rin-core --test stabilizer_ink -- --test-threads=1
```

The first-ink test exercises every percentage with pen, zero-pressure contact, mouse and virtual pressure, with Streamline both on and off. It measures the time from the native input call to the return of BGRA pixels containing ink. The drag test replays 120–1000 Hz input and checks preview reversibility, undo and final layer consistency. Neither test includes display refresh time.

#### Install `bern-cli`, Build, and Package

```bash
# 1. Clone the repository
git clone https://github.com/AimesSoft/MisaRin2.git
cd MisaRin2

# 2. Install bern-cli from the exact Bern revision pinned in Cargo.toml
BERN_REV=$(sed -n '/^bern = /s/.*rev = "\([^"]*\)".*/\1/p' Cargo.toml)
BERN_URL=$(sed -n '/^bern = /s/.*git = "\([^"]*\)".*/\1/p' Cargo.toml)
cargo install --locked --force --git "$BERN_URL" --rev "$BERN_REV" bern-cli

# 3. Verify workspace and targets
cargo check --workspace
bern check --target macos   # or windows-win11 / windows-win10 / linux / linux-qt / linux-md3e / macos-md3e / windows-md3e / web / ios / android

# 4. Run locally
bern run                    # or bern run --target macos-md3e / linux-qt / linux-md3e

# 5. Build in release mode
bern build --release

# 6. Create distributable packages (output in target/bern/dist/)
bern package --target macos # or linux / linux-qt / linux-md3e / ios / web
```

#### Compare Stylus and Virtual Pressure

Turn on **Pressure** next to **Flow** in the brush toolbar to estimate mouse and finger pressure from dwell time and movement speed. Stylus input keeps its device pressure.

```bash
cargo run -p misa-rin-core --bin misarin-stylus-sim -- --preset all --compare-mouse --out-dir target/pressure-comparison
```

Replace `--preset all` with `--script stroke.json` for custom samples. The `_mouse` replay preserves the path and timestamps while removing pressure and tilt. Each run produces a full canvas, a composite of incremental updates, and metrics in `report.json`.

### Community

Feel free to join QQ group **961207150** (AimesSoft交流群) for discussion, brush sharing, and plugin feedback.

### License

Licensed under the [MIT License](LICENSE).
