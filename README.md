<h1 align="center">RainIDE</h1>

<p align="center">
  <strong>中文</strong> · <a href="docs/README.en.md">English</a>
</p>

<p align="center">
  在同一个原生窗口里写代码、运行命令、预览文档<br>
  <strong>macOS 用 Rain 或独立终端 Line · Windows 11 用 Rio</strong>
</p>

<p align="center">
  <img alt="macOS 14+ (Apple Silicon)" src="https://img.shields.io/badge/macOS-14%2B%20(Apple%20Silicon)-1f242b">
  <img alt="Windows 11 (ARM64 | x64)" src="https://img.shields.io/badge/Windows%2011-ARM64%20%7C%20x64-0067c0">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/License-MIT-2ea043"></a>
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.2/Rain.zip"><img src="docs/assets/dl-rain-1.3.2.svg" width="192" height="56" alt="下载 Rain 1.3.2 · macOS · 4.39 MB"></a>
  <a href="https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-x64.zip"><img src="docs/assets/dl-rio-x64.svg" width="204" height="56" alt="下载 Rio 0.2.0-rc.1 · Windows 11 x64 · 6.45 MB"></a>
  <a href="https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-arm64.zip"><img src="docs/assets/dl-rio-arm64.svg" width="214" height="56" alt="下载 Rio 0.2.0-rc.1 · Windows 11 ARM64 · 6.14 MB"></a>
</p>

<p align="center">
  <sub><a href="https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.2">Rain 1.3.2 · macOS 正式版</a> · <a href="https://github.com/jingjiangyuan923/Rain/tree/rio-downloads/0.2.0-rc.1">Rio 0.2.0-rc.1 · Windows 预发布版</a> · <a href="https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.1">历史版本</a></sub>
</p>

**最新开发包与 SHA-256**　[macOS · Rain](https://github.com/jingjiangyuan923/Rain/tree/rain-downloads/latest) · [Windows 11 · Rio（x64 和 ARM64）](https://github.com/jingjiangyuan923/Rain/tree/rio-downloads/latest)

**macOS 14+** · Rain 1.3.2（构建号 34）适用于 Apple 芯片。解压 `Rain.zip` 后，将 `Rain.app` 拖到「应用程序」。应用使用本机临时签名，未经 Apple 公证。[更新说明与 SHA-256](https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.2)

**Windows 11** · Intel 或 AMD 电脑选 x64，Windows on Arm 电脑选 ARM64。完整解压后运行 `Rio.exe`。本次预发布版在 macOS 上交叉构建，尚未在 Windows 实机验证。

[Windows 安装与校验](docs/Rain-Windows.md#下载与首次运行) · [macOS 首次打开](docs/Architecture.md#安装说明)

![RainIDE 原生项目编辑器与终端，左侧为 macOS 的 Rain，右侧为 Windows 11 的 Rio。](docs/assets/rain-rio.svg)

## 应用与平台

**Rain** 和 **Rio** 都可以在同一个窗口中编辑项目、运行命令和拆分终端。最大化终端后，标签与操作按钮并入顶栏。还原编辑区时，分屏与任务继续保留。

- **macOS · Rain 1.3.2**　右键点程序坞中的 Rain，选择「新建终端窗口」即可直接进入最大化终端。点击输出中的本地路径，文件会在编辑区打开，目录会在项目窗口打开。这版减少了切换终端标签时的重复绘制，并将前台进程名称查询移到后台。Rain 使用 Swift 和 AppKit。
- **Windows 11 · Rio 预发布版**　点击终端输出中的 Markdown 或图片路径，可在右侧只读预览。Rio 使用 Rust、GPUI 和 ConPTY。

| 应用 | 平台 | 定位 | 核心功能 | 直接下载 | 指南 |
|---|---|---|---|---|---|
| **Rain** | macOS 14+（Apple 芯片） | 项目编辑器 + 集成终端 | 目录树与 Git 状态、11 种语言离线高亮、跨文件搜索替换、Markdown / DOCX / PPTX 编辑与 HTML / PDF / 音视频预览、多标签分屏终端 | [Rain.zip](https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.2/Rain.zip) | [Rain 指南](docs/Rain.md) |
| **Line** | macOS 14+（Apple 芯片） | 独立终端 | 启动即进入登录 Shell，支持嵌套分屏、单屏放大、拖入路径和按需打开的 Markdown 与图片只读预览 | [从源码构建](docs/Architecture.md#构建与测试) | [Line 指南](docs/Line.md) |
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
