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
  <img src="https://img.shields.io/badge/Rust-2024%20(1.99%2B)-DEA584.svg?style=flat-square&logo=rust&logoColor=white" alt="Rust 2024" />
  <a href="https://github.com/AimesSoft/Bern"><img src="https://img.shields.io/badge/UI-Bern%20Native-111111.svg?style=flat-square" alt="Bern Native UI" /></a>
  <img src="https://img.shields.io/badge/Platform-macOS%20%7C%20Windows%20%7C%20Linux%20%7C%20Web%20%7C%20iPadOS-2D2D2D.svg?style=flat-square" alt="macOS · Windows · Linux · Web · iPadOS" />
  <a href="https://misarin.aimes-soft.com"><img src="https://img.shields.io/badge/Web-misarin.aimes--soft.com-1A1A1A.svg?style=flat-square" alt="Web Online" /></a>
  <a href="https://github.com/AimesSoft/MisaRin2/releases"><img src="https://img.shields.io/github/v/release/AimesSoft/MisaRin2?include_prereleases&style=flat-square&color=4A4A4A&label=Releases" alt="Releases" /></a>
  <a href="https://github.com/AimesSoft/misarin2_plugin"><img src="https://img.shields.io/badge/Plugins-Official%20Store-333333.svg?style=flat-square" alt="Official Plugin Store" /></a>
</p>

<p>
  <a href="https://misarin.aimes-soft.com">在线体验 (Web)</a> · <a href="#简体中文">简体中文</a> · <a href="#english">English</a>
</p>

<img src="docs/screenshots/macos-darkroom.png" alt="MisaRin2 macOS Darkroom Workspace" width="100%" />

</div>

---

## 简体中文

### 项目简介

**MisaRin2** 是面向赛璐璐上色、线稿勾勒与数字插画创作的新一代跨平台绘图软件，也是初代 Flutter 版 [AimesSoft/MisaRin](https://github.com/AimesSoft/MisaRin) 的纯 Rust 原生演进版本。

在 **MisaRin2** 中，工程编解码、色彩算法、Clean-room 笔触动力学、图层并行合成、漫画排版与原生 3D 宿主均由纯 Rust 工作空间统一实现，并基于 [Bern](https://github.com/AimesSoft/Bern) 驱动各平台的**真实原生控件与硬件图形管线**，在保持纯中性黑白灰暗房视觉秩序的同时，带来低延迟、高跟手的绘图体验。

同时，MisaRin2 采用**「轻量核心 + 沙箱插件生态」**架构：将 3D 参考模型、3D 艺术字与大型笔刷包等可选重型能力解耦至官方插件商店按需安装，既保持主程序轻量迅速，又支持桌面端与 Web 端免重启热加载扩展。

### 界面展示

| Windows 11 · 浅色主工作区 | Windows 11 · 偏好设置与压感曲线 |
| :---: | :---: |
| <img src="docs/screenshots/windows-light-workspace.png" alt="MisaRin2 Windows 11 Light Workspace" width="100%" /> | <img src="docs/screenshots/windows-preferences.png" alt="MisaRin2 Windows 11 Preferences" width="100%" /> |

### 核心特性

#### 跨平台原生架构与输入设备
- **桌面端正式发行**：
  - **macOS** (`arm64` / `x64`)：SwiftUI 原生界面 + Metal (`CAMetalLayer`) + `CADisplayLink` 高刷自适应画布与 `NSEvent` 数位板压感/悬停/擦除端直连。
  - **Windows** (`x64` / `arm64`)：WinUI 3 原生界面 + Direct3D 11 / Direct2D 1.1 SwapChain 独立高刷渲染线程与 `WM_POINTER` 高精度数位笔输入。
  - **Linux** (`x64` / `arm64`)：GTK4 / libadwaita 原生界面 + Cairo 高响应绘图管线与 XInput2 压感适配。
- **Web 在线版（WASM）**：访问 [misarin.aimes-soft.com](https://misarin.aimes-soft.com) 零安装即开即用，支持浏览器画布、Pointer Events 压感与基于 `IndexedDB` 的离线插件持久化。
- **iPadOS 深度适配与 Apple Pencil Pro**：已适配 iPadOS 运行、240Hz Coalesced/Predicted 采样、防误触与自适应应用内横向菜单栏，完整支持 **Apple Pencil 2 双击**及 **Apple Pencil Pro 捏合（Squeeze）、悬停、倾角与笔杆旋转（Barrel Rotation）**（源码层亦包含 Android Jetpack Compose 目标定义）。
- **视口缩放滤镜与 1:1 光标**：五端实装 Krita 风格 **`Smart` / `Smooth` / `Nearest`** 视口缩放过滤（缩小采用三线性 Mipmap，小尺寸像素画自动保持清晰），搭配真实物理粗细 **1:1 三环画笔光标**与单 Pass GPU 字形图集标尺。

#### Clean-room 笔刷引擎与笔触操控
- **洁净室笔触数学内核**：支持 Wash / BuildUp 涂覆模式、亚像素超采样解析笔尖遮罩、Fritsch-Carlson PCHIP C¹ 半径插值、**11 通道传感器动力学**（压感/速度/倾角/笔杆旋转等）与五端原生图形化**三次样条曲线编辑器**。
- **丰富的笔刷表现力**：支持**双笔尖动态遮罩（Masked Brush）**、**无缝纸张纹理（`.pat` / 位图）**、HSV 色彩抖动、网点（Screentone）、**27 种笔刷级混合模式**、**厚涂混色（Color Smudge）**以及多帧 `.gih` / RGBA 彩色印章笔尖。
- **实时流线、防抖与虚拟压感**：画笔工具栏默认提供**实时笔触流线**与**虚拟压感**双开关联动控件（鼠标/手指可依停留时间与速度估算笔压，数位笔保持硬件压感），并支持画布拖拽实时调笔刷大小。
- **广泛笔刷格式兼容**：内置 11 支 `.mrb` 笔刷；原生读写 `.mrb`，并支持直接导入 **Photoshop `.abr`**、**Krita `.kpp` / `.bundle`**（含 `.gbr` / `.gih` / `.pat`）与 **MyPaint `.myb`**，商店另提供 275 支免费 CC-0 官方笔刷包。

#### 专业绘图工具箱与工作流
- **全套 18 种内置绘画与辅助工具**：
  - 选区（矩形/椭圆/套索 `M`）、魔棒 (`W`)、独立**选区笔 (`S`)**、图层移动 (`V`)；
  - 画笔 (`B`)、**透视笔 (`Y`)**、喷枪 (`J`，柔和/飞溅粒子)、涂抹 (`U`)、**液化 (`L`)**、橡皮擦 (`E` 及全局透明画笔切换)、油漆桶 (`G`，含闭合间隙/跨层采样/吞并色线)、吸管 (`I`)；
  - **曲线笔 (`C`)**、**PS 风格贝塞尔钢笔 (`P`)**（支持尖角/平滑锚点、手柄调节、Path/Shape 模式与路径转选区/描边/填充）、形状 (`R`)；
  - 漫画横竖排可编辑**文字图层 (`T`)**（带光标旁原地定格防误触提示）、抓手 (`H`) 与视图旋转 (`O`)。
- **图层、对称绘画与增量历史**：
  - **`64×64` 分块增量零拷贝 Undo/Redo** 与 `rayon` 多核并行图层合成；
  - **27 种图层混合模式**、**剪贴蒙版**、**锁定透明像素（Alpha Lock）**、图层锁定与缩略图预览；
  - **对称绘画**（垂直 / 水平 / 四象限 / 3–16 折辐射万花筒）、**1/2/3 点可拖拽透视尺**、10 手柄**自由变换**、水平镜像预览 (`F`)、像素网格 (`Q`) 与黑白校色 (`K`)。
- **14 项滤镜与色彩工具（非模态 60Hz 实时预览）**：
  - 12 项实时图层滤镜（Photoshop 风格右上角非模态浮层）：边缘柔化、线条收窄、填色扩展、去除漏色、高斯模糊、色相/饱和度、亮度/对比度、色彩范围减色、黑白、二值化、扫描纸绘提取线稿、颜色反相；
  - 2 项导出滤镜：导出前二次边缘柔化、位图转 SVG 矢量化。
- **Photoshop 同款动作系统与批处理**：支持动作录制与回放、导入 **`.atn` / `.mra`**、画布脚本执行与多文件批处理。
- **高度可定制的工作台**：
  - 多实例**浮动参考图像窗口**（支持画布快照、导入图片与吸管直接取色）、独立**调色盘窗口**；
  - 支持 `Floating` / `SAI2` / `CSP` 三种停靠布局、可调双栏与三档中性黑白灰暗房明度预设；
  - 内置五端交互式**压感实验室（Pressure Lab）**、**46 项可自定义快捷键**、**偏好设置全项多语言实时搜索定位**；
  - 完整支持 **简体中文、繁體中文、English、日本語、한국어** 5 种界面语言（涵盖 UI、内置笔刷与插件商店/详情）及两段式渐进 Tooltip。

#### 文件格式互通
| 类别 | 支持格式 |
| :--- | :--- |
| **多图层工程** | 原生 `.rin`（读取 v4–v10，写出 v10）、`.psd` / `.psb`（多图层导入，支持 1/8/16/32 位色深、15 种调整图层、`lfx2` 图层样式与 `moxcms` ICC 色彩管理；支持 8BPS `.psd` 导出）、`.sai2`（完整导入与导出） |
| **位图与矢量** | 导入：PNG、JPEG、BMP、GIF、WebP、SVG（自定义栅格尺寸）<br>导出：PNG（无损）、WebP（无损 / 有损）、SVG（矢量化导出） |
| **笔刷与纹理** | `.mrb`（读写）；导入 `.abr`、`.kpp`、`.bundle`、`.myb`、`.gbr`、`.gih`、`.pat` |
| **调色盘与动作** | 调色盘读写 `.gpl`、`.ase`、`.aseprite`、`.json`；动作导入 `.atn` / `.mra` / `.json`，导出 `.mra` / `.json` |

---

### 插件生态与官方插件商店

为了保持主程序包体精简与按需扩展，MisaRin2 内置完整的**插件管理器与官方插件商店**（数据源：[AimesSoft/misarin2_plugin](https://github.com/AimesSoft/misarin2_plugin)）：

- **安全沙箱与热重载**：基于 `quickjs-ng`（`bern::script`）运行插件脚本，实行默认拒绝（Deny-by-default）的细粒度权限声明与商店清单权限/SHA-256 强校验；安装、启停、更新后 3D 资产与笔刷库**免重启即时热重载**。
- **无缝界面融合**：插件可将入口精准挂载至参考图面板、文本工具栏、滤镜菜单或独立悬浮卡片/模态窗，并可调用宿主原生的 `viewport_3d` 与**四端原生 GPU Compute 路径追踪器**（Metal / D3D11 / EGL+GL4.3 / WebGPU + CPU 回退）。
- **商店体验与创作者工具**：官方仓库内置 **5 级镜像回退加速**，提供支持 **GIF 动图预览、多语言 Markdown README 渲染**的独立插件详情大窗；支持直接将本地或当前笔刷打包为 `.msr` 在插件管理器中导出/提交，桌面端与 Web 端（IndexedDB）均支持持久化。

#### 官方商店代表插件

> **迁移说明**：早期版本中宣传的 **「3D 艺术字生成器」** 与 **「Minecraft 3D 参考模型」** 现已从主程序安装包解耦并迁移至官方插件商店；同时新增了旗舰级 **「二次元人偶与打光参考」** 插件与 4 套官方 CC-0 笔刷包。所有扩展均可在应用内「插件管理器 → 插件商店」一键安装。

| 插件 ID | 名称 | 类型 | 状态说明 | 核心功能 |
| :--- | :--- | :--- | :--- | :--- |
| `anime-pose-3d` | **二次元人偶与打光参考** | 3D 插件 | 全新推出 | 6 头身二次元 3D 参考人偶，支持 DQS 骨骼、30 根手指关节、胸围/双向腰围体型形态键、7 机位视角、Cel/Sketch/Sculpt 三渲染模式、6 套打光预设与一键烘焙到图层 |
| `cube-3d-text` | **3D 艺术字生成器** | 3D 插件 | 已迁入插件 | 多对象 3D 像素/矢量艺术字排版、18 套材质预设与自定义贴图、系统字体转换、插入画布及 PNG/GLB/glTF/OBJ/STL 导出 |
| `minecraft-bedrock-3d` | **Minecraft 3D 参考模型** | 3D 插件 | 已迁入插件 | 画布实时皮肤映射（Steve/Alex/方块/自定义模型）、悬浮 3D 卡片、2×3 六视图、42 组姿势动画与四端原生 GPU 路径追踪光照（含体积云天空）烘焙 |
| `classic-collection-brushes` | **经典传统媒介笔刷包** | 笔刷包 | 官方 CC-0 | **131 支** KPP 笔刷：炭笔、粉笔、鬃毛刷、像素点绘、排线与自然肌理 |
| `studio-essentials-brushes` | **现代画室综合笔刷包** | 笔刷包 | 官方 CC-0 | **117 支** KPP 笔刷：铅笔、勾线钢笔、马克笔、喷枪、油画混色、水彩等 |
| `watercolor-sketch-brushes` | **水彩与素描扩展笔刷包** | 笔刷包 | 官方 CC-0 | **21 支**笔刷（16 KPP + 5 MYB）及配套无缝水彩纸纹理 |
| `rgba-impasto-brushes` | **RGBA 厚涂油画笔刷包** | 笔刷包 | 官方 CC-0 | **6 支** KPP 笔刷，支持多色 RGBA 彩色印章与立体涂抹厚涂肌理 |

---

### 在线体验与下载

- **在线版（Web）**：无需安装，直接在浏览器中访问 [https://misarin.aimes-soft.com](https://misarin.aimes-soft.com) 即可使用（含在线插件商店与本地离线持久化）。
- **桌面端安装包**：前往 [GitHub Releases](https://github.com/AimesSoft/MisaRin2/releases) 下载对应平台的预编译安装包（附 `SHA256SUMS.txt` 校验）：

| 平台 | 架构 / 形态 | 安装包格式 |
| :--- | :--- | :--- |
| **macOS** | Apple Silicon (`arm64`) / Intel (`x64`) | `.dmg` |
| **Windows** | `x64` / `arm64` | `setup.exe` 安装程序 / `.zip` 便携包 |
| **Linux** | `x64` / `arm64` | `.deb` 安装包 / `.tar.gz` 压缩包 |
| **Web (WASM)** | 现代桌面与平板浏览器 | 在线访问或自托管 `*-web.tar.gz` |
| **iPadOS / iOS** | Apple Silicon iPad（含 Apple Pencil Pro） | 源码经 `bern` 构建运行 |

### 仓库模块架构

| Crate | 路径 | 职责说明 |
| :--- | :--- | :--- |
| `misa-rin-protocol` | `crates/misa-rin-protocol` | Bern 强类型状态与命令协议定义（18 工具、27 混合模式、滤镜、偏好与 5 语契约） |
| `misa-rin-engine` | `crates/misa-rin-engine` | 纯 Rust CPU 光栅绘图引擎、Clean-room 笔刷数学与双笔尖/混色内核、滤镜、油漆桶与选区轮廓 |
| `misa-rin-formats` | `crates/misa-rin-formats` | `.rin` / `.psd` / `.sai2` / `.mrb` / `.abr` / `.kpp` / `.bundle` / `.myb` / 调色盘 / `.atn` / PNG / WebP / SVG 编解码与偏好存储 |
| `misa-rin-creative` | `crates/misa-rin-creative` | 虚拟压感与笔触动力学、曲线/透视/自由变换几何、漫画横竖排文本、3D 艺术字、Bedrock 与二次元人偶渲染及多端原生 GPU 路径追踪桥接 |
| `misa-rin-core` | `crates/misa-rin-core` | 应用核心状态机、`64×64` 分块增量 Undo、实时流线、钢笔路径、动作批处理、插件沙箱与官方商店客户端、快捷键/设置搜索、5 语本地化与跨平台原生画布桥接 |
| `misa-rin-ui` | `crates/misa-rin-ui` | 基于 Bern 的自适应多端声明式 UI 与 8 类原生视图组件（SwiftUI / WinUI 3 / GTK4 / Jetpack Compose / Web） |

### 从源码构建

#### 前置环境

- **Rust `1.99+`**（仓库已包含 `rust-toolchain.toml`，`rustup` 会自动拉取匹配工具链）
- **`bern-cli`**（需与 `Cargo.toml` 中锁定的 `Bern` 提交一致）
- **Linux 额外系统依赖**（Ubuntu / Debian）：
  ```bash
  sudo apt-get update
  sudo apt-get install -y pkg-config libdbus-1-dev libgtk-4-dev libadwaita-1-dev libsoup-3.0-dev libssl-dev
  ```
- **Web 目标额外依赖**：`rustup target add wasm32-unknown-unknown` 及与 `Cargo.lock` 同版本的 `wasm-bindgen-cli`

#### 安装 `bern-cli` 并构建运行

```bash
# 1. 克隆仓库
git clone https://github.com/AimesSoft/MisaRin2.git
cd MisaRin2

# 2. 按 Cargo.toml 锁定的提交安装匹配的 bern-cli
BERN_REV=$(sed -n '/^bern = /s/.*rev = "\([^"]*\)".*/\1/p' Cargo.toml)
cargo install --locked --force --git https://github.com/AimesSoft/Bern.git --rev "$BERN_REV" bern-cli

# 3. 校验工作空间与目标平台
cargo check --workspace
bern check --target macos   # 或 windows / linux / web / ios

# 4. 本地开发运行
bern run

# 5. 构建 Release 版本
bern build --release

# 6. 生成目标平台的发行安装包（输出至 target/bern/dist/）
bern package --target macos # 或 windows / linux / web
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

In **MisaRin2**, the entire domain stack — project codecs, color algorithms, clean-room brush dynamics, parallel layer compositing, manga typography, and native 3D hosts — lives inside a pure Rust workspace driven by [Bern](https://github.com/AimesSoft/Bern). Every platform renders genuine native system controls and direct hardware graphics under a sharp, neutral monochrome darkroom aesthetic for responsive, low-latency drawing.

MisaRin2 also embraces a **lean core + sandboxed plugin ecosystem** architecture: heavyweight optional studios such as 3D reference models, 3D typography, and large brush packs are decoupled into the official plugin store for on-demand, zero-restart installation across both desktop and web.

### Screenshots

| Windows 11 · Light Workspace | Windows 11 · Preferences & Pressure Curve |
| :---: | :---: |
| <img src="docs/screenshots/windows-light-workspace.png" alt="MisaRin2 Windows 11 Light Workspace" width="100%" /> | <img src="docs/screenshots/windows-preferences.png" alt="MisaRin2 Windows 11 Preferences" width="100%" /> |

### Key Features

#### Native Cross-Platform Architecture & Stylus Support
- **Desktop Releases**:
  - **macOS** (`arm64` / `x64`): Native SwiftUI chrome + Metal (`CAMetalLayer`) + `CADisplayLink` adaptive-refresh canvas with direct `NSEvent` stylus pressure, hover, and eraser input.
  - **Windows** (`x64` / `arm64`): Native WinUI 3 chrome + dedicated Direct3D 11 / Direct2D 1.1 SwapChain render thread with high-precision `WM_POINTER` pen input.
  - **Linux** (`x64` / `arm64`): Native GTK4 / libadwaita chrome + Cairo drawing pipeline with XInput2 tablet pressure support.
- **Web Edition (WASM)**: Launch immediately at [misarin.aimes-soft.com](https://misarin.aimes-soft.com) with no installation, featuring Pointer Events stylus support and `IndexedDB`-backed offline plugin persistence.
- **iPadOS & Apple Pencil Pro**: Tailored for iPadOS with 240Hz coalesced/predicted touch sampling, palm rejection, adaptive in-app menu bar, and full **Apple Pencil 2 (double-tap)** & **Apple Pencil Pro (squeeze, hover, tilt, barrel rotation)** support. (An Android Jetpack Compose target is also present in source.)
- **Mipmap Viewport Filtering & 1:1 Cursor**: Krita-style **`Smart` / `Smooth` / `Nearest`** viewport scaling filter (trilinear mipmaps when zoomed out, crisp nearest-neighbor for small pixel art), paired with a true physical-size **1:1 three-ring brush cursor** and single-pass GPU glyph-atlas rulers.

#### Clean-Room Brush Engine & Stroke Control
- **Clean-Room Brush Math Core**: Wash and BuildUp modes, subpixel-supersampled analytic masks, Fritsch-Carlson PCHIP C¹ radius interpolation, **11-channel sensor dynamics** (pressure, speed, tilt, barrel rotation, etc.), and a native **cubic spline curve editor** across all backends.
- **Expressive Brush Features**: Dual-tip **Masked Brush**, seamless **paper textures (`.pat` / bitmaps)**, HSV color jitter, screentone, **27 per-brush blend modes**, **Color Smudge impasto blending**, and multi-frame `.gih` / RGBA color tips.
- **Live Streamline, Stabilizer & Virtual Pressure**: The brush toolbar includes a paired **Flow (Live Streamline)** + **Pressure (Virtual Pressure)** toggle (estimating mouse/finger pressure from dwell time and speed while preserving native stylus pressure), plus canvas-drag brush resizing.
- **Broad Brush Ecosystem**: Ships with 11 built-in `.mrb` presets, native `.mrb` read/write, and direct import for **Photoshop `.abr`**, **Krita `.kpp` / `.bundle`** (including `.gbr` / `.gih` / `.pat`), and **MyPaint `.myb`**, plus 275 free CC-0 brushes in the official plugin store.

#### Complete Illustration Toolset & Workflow
- **18 Built-In Painting & Utility Tools**:
  - Selection (Rectangle / Ellipse / Lasso, `M`), Magic Wand (`W`), dedicated **Selection Pen (`S`)**, Layer Move (`V`);
  - Brush (`B`), **Perspective Pen (`Y`)**, Spray / Airbrush (`J`, soft & splatter), Smudge (`U`), **Liquify (`L`)**, Eraser (`E`, plus global transparent-brush toggle), Bucket Fill (`G`, gap closing, cross-layer sampling, color-line engulfing), Eyedropper (`I`);
  - **Curve Pen (`C`)**, **Photoshop-style Bézier Vector Pen (`P`)** (corner/smooth anchors, handle editing, Path/Shape modes, path-to-selection/stroke/fill), Shape (`R`);
  - Editable horizontal/vertical manga **Text Layers (`T`)** with inline cursor lock hints, Hand (`H`), and Rotate View (`O`).
- **Layers, Symmetry & Incremental History**:
  - **`64×64` tile-incremental zero-copy Undo/Redo** with multi-core `rayon` parallel layer compositing;
  - **27 layer blend modes**, **Clipping Masks**, **Alpha Lock**, layer locking, and live thumbnails;
  - **Symmetry Painting** (vertical, horizontal, quadrant, and 3–16 fold radial kaleidoscope), **1/2/3-point draggable perspective rulers**, 10-handle **Free Transform**, horizontal mirror preview (`F`), pixel grid (`Q`), and grayscale check (`K`).
- **14 Real-Time & Export Filters (Modeless 60Hz Preview)**:
  - 12 real-time layer filters in a Photoshop-style modeless floating panel: Edge Soften, Line Narrow, Fill Expand, Remove Color Leak, Gaussian Blur, Hue/Saturation, Brightness/Contrast, Color-Range Quantize, Black & White, Binarize, Extract Line Art (from scanned paper), and Invert;
  - 2 export filters: Pre-export Secondary Edge Soften and Bitmap-to-SVG Vectorization.
- **Actions & Batch Processing**: Record and replay Actions, import **Photoshop `.atn` / `.mra`**, run canvas scripts, and batch-process multiple files.
- **Customizable Studio Workspace**:
  - Multi-instance **Floating Reference Image Windows** (canvas snapshots, image import, direct eyedropper sampling) and standalone **Palette Windows**;
  - `Floating` / `SAI2` / `CSP` docking layouts, resizable dual sidebars, and three neutral monochrome darkroom brightness presets;
  - Built-in cross-platform interactive **Pressure Lab**, **46 customizable keyboard shortcuts**, and **real-time multilingual search across all Preferences & Shortcuts**;
  - Complete **5-language localization** (**Simplified Chinese, Traditional Chinese, English, Japanese, Korean**) across UI, built-in brushes, and the plugin store, with two-stage progressive tooltips.

#### Format Interoperability
| Category | Supported Formats |
| :--- | :--- |
| **Multi-Layer Projects** | Native `.rin` (read v4–v10, write v10), `.psd` / `.psb` (multi-layer import incl. 1/8/16/32-bit depth, 15 adjustment layers, `lfx2` layer styles & `moxcms` ICC profiles; 8BPS `.psd` export), `.sai2` (full import & export) |
| **Raster & Vector** | Import: PNG, JPEG, BMP, GIF, WebP, SVG (custom raster size)<br>Export: PNG (lossless), WebP (lossless & lossy), SVG (vectorization) |
| **Brushes & Patterns** | `.mrb` (read/write); import `.abr`, `.kpp`, `.bundle`, `.myb`, `.gbr`, `.gih`, `.pat` |
| **Palettes & Actions** | Palettes (read/write): `.gpl`, `.ase`, `.aseprite`, `.json`; Actions: import `.atn` / `.mra` / `.json`, export `.mra` / `.json` |

---

### Plugin Ecosystem & Official Store

To keep the core distribution fast and modular, MisaRin2 ships with a built-in **Plugin Manager & Official Plugin Store** (backed by [AimesSoft/misarin2_plugin](https://github.com/AimesSoft/misarin2_plugin)):

- **Sandboxed Runtime & Hot Reload**: Plugin scripts run in a `quickjs-ng` (`bern::script`) sandbox with deny-by-default permission policies, manifest permission verification, and SHA-256 checks. 3D assets and brush libraries **hot-reload instantly without restarting**.
- **Seamless UI Integration**: Plugins register entries directly into native slots (Reference panel, Text options bar, Filter menu, floating cards, or modal dialogs) and invoke native host primitives including `viewport_3d` and the **4-backend GPU Compute Path Tracer** (Metal / D3D11 / EGL+GL4.3 / WebGPU + CPU fallback).
- **Rich Store & Authoring UX**: Features **5-tier mirror fallback**, a dedicated **Plugin Detail Window** with animated **GIF previews and localized Markdown README rendering**, in-app `.msr` brush-pack packaging/upload, and persistent storage on both desktop and Web (`IndexedDB`).

#### Featured Official Store Plugins

> **Migration Note**: Previously bundled features **3D Typography (`cube-3d-text`)** and **Minecraft 3D Reference Model (`minecraft-bedrock-3d`)** have been decoupled from the core app into official plugins. They are joined by the new **Anime 3D Pose & Lighting Reference (`anime-pose-3d`)** studio and 4 official CC-0 brush packs — all installable in one click from **Plugin Manager → Store**.

| Plugin ID | Name | Type | Status | Highlights |
| :--- | :--- | :--- | :--- | :--- |
| `anime-pose-3d` | **Anime 3D Pose & Lighting** | 3D Plugin | New | 6-head anime 3D reference figure with DQS skinning, 30 finger joints, chest/waist body morphs, 7 camera angles, Cel/Sketch/Sculpt modes, 6 lighting presets, and one-click bake to layer |
| `cube-3d-text` | **3D Typography Studio** | 3D Plugin | Moved to Plugin | Multi-object 3D pixel/vector text layout, 18 material presets & custom textures, system font conversion, canvas insertion, and PNG/GLB/glTF/OBJ/STL export |
| `minecraft-bedrock-3d` | **Minecraft 3D Reference Model** | 3D Plugin | Moved to Plugin | Live canvas-to-skin mapping (Steve/Alex/blocks/custom models), floating 3D cards, 2×3 orthographic views, 42 pose animations, and native GPU path-traced sky lighting bake |
| `classic-collection-brushes` | **Classic Traditional Media** | Brush Pack | Official CC-0 | **131** KPP brushes: charcoal, chalk, bristles, pixel dither, hatching, and natural textures |
| `studio-essentials-brushes` | **Modern Studio Essentials** | Brush Pack | Official CC-0 | **117** KPP brushes: pencils, inking pens, markers, airbrushes, oil mixing, and watercolors |
| `watercolor-sketch-brushes` | **Watercolor & Sketch Expansion** | Brush Pack | Official CC-0 | **21** brushes (16 KPP + 5 MYB) bundled with seamless watercolor paper textures |
| `rgba-impasto-brushes` | **RGBA Impasto Oil Brushes** | Brush Pack | Official CC-0 | **6** KPP brushes with multicolor RGBA bristle stamps and dimensional impasto smudging |

---

### Try Online & Download

- **Web Edition**: Try MisaRin2 directly in your browser without installation at [https://misarin.aimes-soft.com](https://misarin.aimes-soft.com) (with online plugin store & local IndexedDB persistence).
- **Desktop Packages**: Download prebuilt packages (verified with `SHA256SUMS.txt`) from [GitHub Releases](https://github.com/AimesSoft/MisaRin2/releases):

| Platform | Architectures / Form | Packages |
| :--- | :--- | :--- |
| **macOS** | Apple Silicon (`arm64`) / Intel (`x64`) | `.dmg` |
| **Windows** | `x64` / `arm64` | `setup.exe` installer / `.zip` portable archive |
| **Linux** | `x64` / `arm64` | `.deb` package / `.tar.gz` archive |
| **Web (WASM)** | Modern desktop & tablet browsers | Online web app or self-hosted `*-web.tar.gz` |
| **iPadOS / iOS** | Apple Silicon iPad (with Apple Pencil Pro) | Build & run from source via `bern` |

### Workspace Architecture

| Crate | Path | Responsibility |
| :--- | :--- | :--- |
| `misa-rin-protocol` | `crates/misa-rin-protocol` | Strongly-typed Bern state & command protocol definitions (18 tools, 27 blend modes, filters, preferences & 5-language contracts) |
| `misa-rin-engine` | `crates/misa-rin-engine` | Pure-Rust CPU raster painting engine, clean-room brush math & dual-tip/smudge kernels, filters, flood fill & selection paths |
| `misa-rin-formats` | `crates/misa-rin-formats` | Codecs & persistence for `.rin`, `.psd`, `.sai2`, `.mrb`, `.abr`, `.kpp`, `.bundle`, `.myb`, palettes, `.atn`, PNG, WebP, SVG & preferences |
| `misa-rin-creative` | `crates/misa-rin-creative` | Virtual pressure & stroke dynamics, curve/perspective/transform geometry, manga typography, 3D text, Bedrock & Anime Pose renderers, and native GPU path-tracing bridges |
| `misa-rin-core` | `crates/misa-rin-core` | Application state machine, `64×64` tiled undo, live streamline, vector pen, actions & batching, plugin sandbox & store client, shortcuts/search, 5-language i18n & native canvas bridges |
| `misa-rin-ui` | `crates/misa-rin-ui` | Bern adaptive declarative UI and 8 native view components across SwiftUI, WinUI 3, GTK4, Jetpack Compose, and Web |

### Building from Source

#### Prerequisites

- **Rust `1.99+`** (pinned via `rust-toolchain.toml`)
- **`bern-cli`** matching the `Bern` commit pinned in `Cargo.toml`
- **Linux system libraries** (Ubuntu / Debian):
  ```bash
  sudo apt-get update
  sudo apt-get install -y pkg-config libdbus-1-dev libgtk-4-dev libadwaita-1-dev libsoup-3.0-dev libssl-dev
  ```
- **Web target extras**: `rustup target add wasm32-unknown-unknown` and `wasm-bindgen-cli` matching the version in `Cargo.lock`

#### Install `bern-cli`, Build, and Package

```bash
# 1. Clone the repository
git clone https://github.com/AimesSoft/MisaRin2.git
cd MisaRin2

# 2. Install bern-cli from the exact Bern revision pinned in Cargo.toml
BERN_REV=$(sed -n '/^bern = /s/.*rev = "\([^"]*\)".*/\1/p' Cargo.toml)
cargo install --locked --force --git https://github.com/AimesSoft/Bern.git --rev "$BERN_REV" bern-cli

# 3. Verify workspace and targets
cargo check --workspace
bern check --target macos   # or windows / linux / web / ios

# 4. Run locally
bern run

# 5. Build in release mode
bern build --release

# 6. Create distributable packages (output in target/bern/dist/)
bern package --target macos # or windows / linux / web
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
