<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/app_icon_dark.png" />
  <source media="(prefers-color-scheme: light)" srcset="assets/app_icon.png" />
  <img src="assets/app_icon.png" width="108" alt="MisaRin2 Logo" />
</picture>

# MisaRin2

**新一代纯 Rust + 原生界面跨平台 2D 赛璐璐插画与绘图工作室**  
**Next-generation native cross-platform 2D cel-art & illustration studio written in Rust + Bern.**

<p>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-black.svg?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/Rust-2024%20(1.99%2B)-DEA584.svg?style=flat-square&logo=rust&logoColor=white" alt="Rust 2024" />
  <a href="https://github.com/AimesSoft/Bern"><img src="https://img.shields.io/badge/UI-Bern%20Native-111111.svg?style=flat-square" alt="Bern Native UI" /></a>
  <img src="https://img.shields.io/badge/Platform-macOS%20%7C%20Windows%20%7C%20Linux%20%7C%20Web-2D2D2D.svg?style=flat-square" alt="macOS · Windows · Linux · Web" />
  <a href="https://misarin.aimes-soft.com"><img src="https://img.shields.io/badge/Web-misarin.aimes--soft.com-1A1A1A.svg?style=flat-square" alt="Web Online" /></a>
  <a href="https://github.com/AimesSoft/MisaRin2/releases"><img src="https://img.shields.io/github/v/release/AimesSoft/MisaRin2?include_prereleases&style=flat-square&color=4A4A4A&label=Releases" alt="Releases" /></a>
</p>

<p>
  <a href="https://misarin.aimes-soft.com">在线体验 (Web)</a> · <a href="#简体中文">简体中文</a> · <a href="#english">English</a>
</p>

<img src="docs/screenshots/macos-darkroom.png" alt="MisaRin2 macOS Darkroom Workspace" width="100%" />

</div>

---

## 简体中文

### 项目简介

**MisaRin2** 是面向赛璐璐上色、线稿勾勒与数字插画创作的新一代桌面绘图软件，也是初代 Flutter 版 [AimesSoft/MisaRin](https://github.com/AimesSoft/MisaRin) 的纯 Rust 原生重构演进版本。

初代 MisaRin 通过 Flutter 界面搭配 Rust 绘图内核探索了高性能跨平台绘图体验；而在 **MisaRin2** 中，我们将包括工程编解码、色彩算法、笔触动力学、图层合成、排版与 3D 参考渲染在内的全部业务逻辑下沉至纯 Rust 工作空间，并基于 [Bern](https://github.com/AimesSoft/Bern) 驱动三大桌面操作系统的**真实原生控件与原生图形管线**，在保持极简黑白灰暗房视觉秩序的同时，消除跨层桥接与自绘框架开销，实现跟手、低延迟的创作体验。

### 界面展示

| Windows 11 · 浅色主工作区 | Windows 11 · 偏好设置与压感曲线 |
| :---: | :---: |
| <img src="docs/screenshots/windows-light-workspace.png" alt="MisaRin2 Windows 11 Light Workspace" width="100%" /> | <img src="docs/screenshots/windows-preferences.png" alt="MisaRin2 Windows 11 Preferences" width="100%" /> |

### 核心亮点

- **纯 Rust 内核 + [Bern](https://github.com/AimesSoft/Bern) 原生三端壳体**
  - **macOS**：SwiftUI 原生界面 + Metal (`CAMetalLayer`) + `CADisplayLink` 原生刷新率自适应画布与 `NSEvent` 数位板压感/悬停/擦除端直连。
  - **Windows**：WinUI 3 原生界面 + Direct2D / SwapChain 高刷新率自适应独立渲染线程与 `WM_POINTER` 高精度压感输入。
  - **Linux**：GTK4 / libadwaita 原生界面 + Cairo 高响应绘图管线。
- **`64×64` 分块增量零拷贝 Undo**：按脏区域分块记录历史快照，大幅画布多步撤销/重做依然瞬时响应且低内存占用。
- **三次贝塞尔笔触平滑与 11 通道动力学引擎**：结合自定义三次样条传感器曲线（模拟压感与硬件数位板/倾角/笔杆旋转）、双笔尖动态遮罩、无缝纸张纹理、27 种笔刷级混合模式、厚涂混色（Color Smudge）、多帧 `.gih` / RGBA 彩色笔尖、防抖稳定器与喷枪粒子。
- **三段式图层并行合成 & 单 Pass GPU 字形图集标尺**：利用 `rayon` 多核并行分块合成，标尺刻度与游标通过单 Pass GPU 字形图集绘制，高刷新率缩放拖拽零掉帧。
- **完整专业绘画工具箱**：内置全 **17 种绘图与辅助工具**、**27 种图层混合模式**、14 类实时滤镜、多点透视尺、自由变换与选区工具，以及 **3D 艺术字**与 **Bedrock 3D 角色参考模型**（支持姿势、骨骼动画与昼夜体积云天空烘焙）工作台。
- **丰富工程与图像格式支持**：原生读写 `.rin`（v4–v9 工程格式）、`.psd`、`.ora`、`.sai2`、PNG、WebP（有损/无损）与 SVG 导入/矢量化导出，并支持 `.mrb` / `.abr` 笔刷包与 `.gpl` / `.ase` / `.aseprite` 调色盘。
- **多语言与渐进式交互提示**：完整支持 **简体中文、繁體中文、English、日本語、한국어** 5 种界面语言，并配备两段式渐进 Tooltip（悬停即显名称与快捷键，驻留展开功能详述）。

### 在线体验与下载

- **在线版（Web）**：无需安装，直接在浏览器中访问 [https://misarin.aimes-soft.com](https://misarin.aimes-soft.com) 即可体验 MisaRin2。
- **桌面端安装包**：前往 [GitHub Releases](https://github.com/AimesSoft/MisaRin2/releases) 下载对应平台的预编译安装包：

| 操作系统 | 架构 | 安装包格式 |
| :--- | :--- | :--- |
| **macOS** | Apple Silicon (`arm64`) / Intel (`x64`) | `.dmg` |
| **Windows** | `x64` / `arm64` | `setup.exe` 安装程序 / `.zip` 便携包 |
| **Linux** | `x64` / `arm64` | `.deb` 安装包 / `.tar.gz` 压缩包 |

### 仓库模块架构

| Crate | 路径 | 职责说明 |
| :--- | :--- | :--- |
| `misa-rin-protocol` | `crates/misa-rin-protocol` | Bern 强类型状态与命令协议定义（工具、图层、弹窗、偏好与多语言状态机契约） |
| `misa-rin-formats` | `crates/misa-rin-formats` | `.rin` / `.psd` / `.ora` / `.sai2` / `.mrb` / `.abr` / 调色盘 / PNG / WebP / SVG 编解码与导出 |
| `misa-rin-engine` | `crates/misa-rin-engine` | 纯 Rust + WGPU + Bevy 核心绘图引擎、`64×64` 分块合成、WGSL 着色器与 3D 艺术字管线 |
| `misa-rin-creative` | `crates/misa-rin-creative` | 笔触动力学与贝塞尔平滑、漫画横竖排文本引擎、色彩范围减色、Bedrock 3D 参考模型渲染器 |
| `misa-rin-core` | `crates/misa-rin-core` | 应用核心状态机、多标签文档管理、零拷贝增量 Undo/Redo 与跨平台 FFI 画布桥接 |
| `misa-rin-ui` | `crates/misa-rin-ui` | 基于 Bern 的原生桌面 UI 声明及三端 `NativeView` 画布壳体（SwiftUI / WinUI 3 / GTK4） |

### 从源码构建

#### 前置环境

- **Rust `1.99+`**（仓库已包含 `rust-toolchain.toml`，`rustup` 会自动拉取匹配工具链）
- **`bern-cli`**（需与 `Cargo.toml` 中锁定的 `Bern` 提交一致）
- **Linux 额外系统依赖**（Ubuntu / Debian）：
  ```bash
  sudo apt-get update
  sudo apt-get install -y pkg-config libdbus-1-dev libgtk-4-dev libadwaita-1-dev libsoup-3.0-dev
  ```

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
bern check --target macos   # 或 windows / linux

# 4. 本地开发运行
bern run

# 5. 构建 Release 版本
bern build --release

# 6. 生成当前平台的发行安装包（输出至 target/bern/dist/）
bern package --target macos # 或 windows / linux
```

#### 对照数位笔和虚拟压感

在画笔工具栏的「流线」旁开启「虚拟压感」，鼠标和手指绘制时会根据停留时间和移动速度估算笔压。数位笔继续使用设备上报的压力。

```bash
cargo run -p misa-rin-core --bin misarin-stylus-sim -- --preset all --compare-mouse --out-dir target/pressure-comparison
```

用 `--script stroke.json` 替换 `--preset all` 可回放自定义采样。带 `_mouse` 后缀的一组保留原轨迹和时间戳，移除压力与倾角。每组都会输出完整画布、局部刷新合成图和 `report.json` 中的指标。

### 交流

欢迎加入 QQ 群 **961207150**（AimesSoft 交流群）讨论。

### 开源协议

本项目基于 [MIT License](LICENSE) 开源。

---

## English

### Overview

**MisaRin2** is a next-generation desktop studio for 2D cel-art, line-art inking, and digital illustration, evolved as a pure-Rust, native-UI successor to the original Flutter-based [AimesSoft/MisaRin](https://github.com/AimesSoft/MisaRin).

While the first-generation MisaRin paired a Flutter UI with a Rust painting core, **MisaRin2** consolidates the entire domain stack — project codecs, brush dynamics, layer compositing, manga typography, color tools, and 3D reference rendering — into a pure Rust workspace driven by [Bern](https://github.com/AimesSoft/Bern). Every desktop platform runs genuine native system controls and a direct hardware graphics pipeline under a crisp, distraction-free darkroom aesthetic.

### Screenshots

| Windows 11 · Light Workspace | Windows 11 · Preferences & Pressure Curve |
| :---: | :---: |
| <img src="docs/screenshots/windows-light-workspace.png" alt="MisaRin2 Windows 11 Light Workspace" width="100%" /> | <img src="docs/screenshots/windows-preferences.png" alt="MisaRin2 Windows 11 Preferences" width="100%" /> |

### Key Highlights

- **Pure Rust Core + [Bern](https://github.com/AimesSoft/Bern) Native Desktop Shells**
  - **macOS**: Native SwiftUI chrome + Metal (`CAMetalLayer`) + `CADisplayLink` display-adaptive canvas with direct `NSEvent` stylus pressure, hover, and eraser input.
  - **Windows**: Native WinUI 3 chrome + Direct2D / SwapChain dedicated high-refresh-rate adaptive render thread with `WM_POINTER` high-precision pen input.
  - **Linux**: Native GTK4 / libadwaita chrome + Cairo responsive drawing pipeline.
- **`64×64` Tile-Incremental Zero-Copy Undo**: Dirty-tile snapshot history delivers instant undo/redo with minimal memory overhead even on large canvases.
- **Cubic Bézier Stroke Smoothing & 11-Channel Brush Dynamics**: Clean-room natural cubic spline sensor curves (pressure, speed, tilt, barrel rotation), dual-tip Masked Brush, seamless paper textures, 27 per-brush blend modes, Color Smudge impasto blending, multi-frame `.gih` & RGBA color tips, stabilizer filtering, and splatter airbrush dynamics.
- **3-Stage Parallel Layer Compositing & Single-Pass GPU Glyph-Atlas Rulers**: Multi-core `rayon` tile compositing paired with single-pass GPU glyph-atlas rulers for tear-free panning and zooming at high refresh rates.
- **Complete Illustration Toolset**: **17 painting & utility tools**, **27 layer blend modes**, 14 real-time filters, multi-point perspective rulers, free transform & selection tools, plus integrated **3D Typography** and **Bedrock 3D Reference Model** studios (poses, skeletal animations, and time-of-day sky lighting).
- **Broad Format Interoperability**: Native read/write support for `.rin` (v4–v9), `.psd`, `.ora`, `.sai2`, PNG, WebP (lossy & lossless), SVG import/vectorization, `.mrb` / `.abr` brush packs, and `.gpl` / `.ase` / `.aseprite` color palettes.
- **5 Languages & Two-Stage Progressive Tooltips**: Full localization in **Simplified Chinese, Traditional Chinese, English, Japanese, and Korean**, with progressive tooltips that show name + shortcut immediately and expand detailed guidance on linger.

### Try Online & Download

- **Web Version**: Try MisaRin2 directly in your browser without installation at [https://misarin.aimes-soft.com](https://misarin.aimes-soft.com).
- **Desktop Packages**: Prebuilt desktop packages are published on [GitHub Releases](https://github.com/AimesSoft/MisaRin2/releases):

| Platform | Architectures | Packages |
| :--- | :--- | :--- |
| **macOS** | Apple Silicon (`arm64`) / Intel (`x64`) | `.dmg` |
| **Windows** | `x64` / `arm64` | `setup.exe` installer / `.zip` portable archive |
| **Linux** | `x64` / `arm64` | `.deb` package / `.tar.gz` archive |

### Workspace Architecture

| Crate | Path | Responsibility |
| :--- | :--- | :--- |
| `misa-rin-protocol` | `crates/misa-rin-protocol` | Strongly-typed Bern state & command protocol definitions |
| `misa-rin-formats` | `crates/misa-rin-formats` | Codecs & exporters for `.rin`, `.psd`, `.ora`, `.sai2`, `.mrb`, `.abr`, palettes, PNG, WebP, and SVG |
| `misa-rin-engine` | `crates/misa-rin-engine` | Pure Rust + WGPU + Bevy painting engine, `64×64` tiled compositing, WGSL shaders, and 3D text renderer |
| `misa-rin-creative` | `crates/misa-rin-creative` | Stroke dynamics & Bézier smoothing, horizontal/vertical manga text layout, color-range quantization, and Bedrock 3D model renderer |
| `misa-rin-core` | `crates/misa-rin-core` | Core application state machine, multi-tab document lifecycle, incremental undo/redo, and native canvas FFI bridge |
| `misa-rin-ui` | `crates/misa-rin-ui` | Bern declarative desktop UI and native `NativeView` canvas shells (SwiftUI / WinUI 3 / GTK4) |

### Building from Source

#### Prerequisites

- **Rust `1.99+`** (pinned via `rust-toolchain.toml`)
- **`bern-cli`** matching the `Bern` commit pinned in `Cargo.toml`
- **Linux system libraries** (Ubuntu / Debian):
  ```bash
  sudo apt-get update
  sudo apt-get install -y pkg-config libdbus-1-dev libgtk-4-dev libadwaita-1-dev libsoup-3.0-dev
  ```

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
bern check --target macos   # or windows / linux

# 4. Run locally
bern run

# 5. Build in release mode
bern build --release

# 6. Create distributable packages (output in target/bern/dist/)
bern package --target macos # or windows / linux
```

#### Compare stylus and virtual pressure

Turn on **Pressure** next to **Flow** in the brush toolbar to estimate mouse and finger pressure from dwell time and movement speed. Stylus input keeps its device pressure.

```bash
cargo run -p misa-rin-core --bin misarin-stylus-sim -- --preset all --compare-mouse --out-dir target/pressure-comparison
```

Replace `--preset all` with `--script stroke.json` for custom samples. The `_mouse` replay preserves the path and timestamps and removes pressure and tilt. Each run produces a full canvas, a composite of incremental updates, and metrics in `report.json`.

### Community

Feel free to join QQ group **961207150** (AimesSoft交流群) for discussion.

### License

Licensed under the [MIT License](LICENSE).
