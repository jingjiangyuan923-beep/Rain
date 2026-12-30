<h1 align="center">RainIDE</h1>

<p align="center">
  <strong>中文</strong> · <a href="docs/README.en.md">English</a>
</p>

<p align="center">
  原生项目编辑器与分屏终端，适合本地开发和 AI 命令行协作<br>
  <strong>macOS 用 Rain 和 Line · Windows 11 用 Rio</strong>
</p>

<p align="center">
  <img alt="macOS 14+ (Apple Silicon)" src="https://img.shields.io/badge/macOS-14%2B%20(Apple%20Silicon)-1f242b">
  <img alt="Windows 11 (ARM64 | x64)" src="https://img.shields.io/badge/Windows%2011-ARM64%20%7C%20x64-0067c0">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/License-MIT-2ea043"></a>
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.1/Rain.zip"><img src="docs/assets/dl-rain.svg" width="192" height="56" alt="下载 Rain 1.3.1 · macOS · 4.36 MB"></a>
  <a href="https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.1/Line.zip"><img src="docs/assets/dl-line.svg" width="192" height="56" alt="下载 Line 1.2.9 · macOS · 2.50 MB"></a>
  <a href="https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-x64.zip"><img src="docs/assets/dl-rio-x64.svg" width="204" height="56" alt="下载 Rio 0.2.0-rc.1 · Windows 11 x64 · 6.45 MB"></a>
  <a href="https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-arm64.zip"><img src="docs/assets/dl-rio-arm64.svg" width="214" height="56" alt="下载 Rio 0.2.0-rc.1 · Windows 11 ARM64 · 6.14 MB"></a>
</p>

<p align="center">
  <sub><a href="https://github.com/jingjiangyuan923/Rain/tree/rio-downloads/0.2.0-rc.1">Rio 0.2.0-rc.1 · Windows 预发布说明与 SHA-256</a> · <a href="https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.1">稳定版下载 · Rain 1.3.1、Line 1.2.9、Rio 0.1.0</a></sub>
</p>

**Windows 11** · Intel 或 AMD 电脑选 x64，Windows on Arm 电脑选 ARM64。完整解压后运行 `Rio.exe`。本次预发布版在 macOS 上交叉构建，尚未在 Windows 实机验证。

[Windows 安装与校验](docs/Rain-Windows.md#下载与首次运行) · [macOS 首次打开](docs/Architecture.md#安装说明)

![RainIDE 三款原生应用示意：左侧为 macOS 项目编辑器 Rain，中间为 macOS 分屏终端 Line，右侧为 Windows 11 项目编辑器 Rio。](docs/assets/overview.svg)

## 三款应用

用 **Rain** 或 **Rio** 打开项目，在编辑器里改代码，在下方终端运行命令。最大化终端后，标签移到顶栏。你可以向右或向下继续分屏，点输出中的 Markdown 或图片路径，在旁边查看结果。还原编辑区时，命令继续运行。只需要终端时，macOS 上还可以用 **Line**。

这些终端功能可在 Rain 的最新源码和 Rio 预发布版中使用。Rain 与 Line 采用 Swift 和 AppKit，Rio 采用 Rust、GPUI 和 ConPTY。

| 应用 | 平台 | 定位 | 核心功能 | 直接下载 | 指南 |
|---|---|---|---|---|---|
| **Rain** | macOS 14+（Apple 芯片） | 项目编辑器 + 集成终端 | 目录树与 Git 状态、11 种语言离线高亮、跨文件搜索替换、Markdown / DOCX / PPTX 编辑与 HTML / PDF / 音视频预览、多标签分屏终端 | [Rain.zip](https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.1/Rain.zip) | [Rain 指南](docs/Rain.md) |
| **Line** | macOS 14+（Apple 芯片） | 多向分屏终端 + 侧栏预览 | 登录 Shell 上下左右自由分屏、点击终端输出的本地路径即在侧栏预览 Markdown 与图片、拖入文件自动转义路径 | [Line.zip](https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.1/Line.zip) | [Line 指南](docs/Line.md) |
| **Rio** | Windows 11（x64 / ARM64） | 项目编辑器 + 混合终端 | 项目搜索、离线高亮、文档编辑、内置 BusyBox 与 Windows Shell。预发布版新增嵌套分屏、单屏放大、文件拖入和只读侧边预览。 | [x64](https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-x64.zip) · [ARM64](https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-arm64.zip) | [Rio 指南](docs/Rain-Windows.md) |

## 从源码构建

```sh
git clone https://github.com/jingjiangyuan923/Rain.git
cd Rain

# macOS（需 Apple 芯片、macOS 14+、Swift 6.2+ / Xcode 26）
./build.sh rain                            # 产出 dist/Release/Rain.app 与 Rain.zip
./build.sh line                            # 产出 dist/Release/Line.app 与 Line.zip

# Windows 11（在 macOS 上通过 cargo-xwin 交叉打包，或在 Win11 本机运行 windows/scripts/build-win.ps1）
zsh windows/scripts/build-cross.sh arm64   # 产出 dist/Windows/Rio-Windows-arm64.zip
zsh windows/scripts/build-cross.sh x64     # 产出 dist/Windows/Rio-Windows-x64.zip
```

在 Windows 11 本机安装 Rust MSVC 工具链和 Visual Studio C++ 生成工具后，在仓库根目录用 PowerShell 打包。ARM64 电脑把 `x64` 换成 `arm64`。

```powershell
.\windows\scripts\build-win.ps1 -Arch x64
```

## 文档与参与

- **架构与开发**：[macOS 架构与开发指南](docs/Architecture.md) · [Windows 11 (Rio) 架构与实测指标](docs/Rain-Windows.md#模块化架构)
- **测试与贡献**：运行 `./test.sh all` 执行全仓轻量检查；详见 [测试指南](docs/Testing.md)、[贡献指南](CONTRIBUTING.md) 与 [安全策略](SECURITY.md)。
- **许可证**：[MIT License](LICENSE)。随应用分发的第三方组件许可见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)（Rio 内置的独立子进程 BusyBox-w32 为 GPL-2.0）。
