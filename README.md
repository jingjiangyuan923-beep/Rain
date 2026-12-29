<h1 align="center">RainIDE</h1>

<p align="center">
  <strong>中文</strong> · <a href="docs/README.en.md">English</a>
</p>

<p align="center">
  <strong>面向 macOS 与 Windows 11 的原生项目编辑器与分屏终端</strong><br>
  macOS：Swift · AppKit · Apple silicon　|　Windows 11：Rust · GPUI · DX11
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923/Rain/releases/latest"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/jingjiangyuan923/Rain"></a>
  <a href="https://github.com/jingjiangyuan923/Rain/releases"><img alt="GitHub Downloads" src="https://img.shields.io/github/downloads/jingjiangyuan923/Rain/total"></a>
  <img alt="macOS 14+" src="https://img.shields.io/badge/macOS-14%2B-24292f">
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11%20(ARM64%20%7C%20x64)-0078d4">
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.0/Rain-Line.zip"><img src="docs/assets/download-macos-zh.svg" width="280" height="60" alt="下载 macOS 合集 · Rain + Line · 6.81 MB"></a>
</p>

RainIDE 为本地开发提供原生桌面工具：**macOS** 提供 **Rain**（项目编辑器与集成终端）和 **Line**（分屏终端与产物侧栏）；**Windows 11** 提供 **Rio**（基于 Rust + GPUI 的原生项目编辑器与 Linux/Windows 混合终端，源码隔离在独立目录 [windows/](windows/)）。

![界面示意图。左侧的 Rain 展示 Swift 项目、代码和运行结果，右侧的 Line 在两个终端分屏旁预览 Markdown 天气报告。](docs/assets/rain-line.svg)

<p align="center"><sub>界面示意图 · 左侧为 Rain 项目工作区，右侧为 Line 分屏终端与 Markdown 预览。</sub></p>

<p align="center">
  <a href="#下载与安装">下载与安装</a> ·
  <a href="#从源码构建">从源码构建</a> ·
  <a href="#技术架构">技术架构</a> ·
  <a href="#性能与限制">性能与限制</a> ·
  <a href="docs/Architecture.md">开发指南</a> ·
  <a href="docs/Rain-Windows.md">Rio（Windows 11）</a>
</p>

## 核心功能

| 使用场景 | [Rain · macOS 项目编辑器](docs/Rain.md) | [Line · macOS 分屏终端](docs/Line.md) | [Rio · Windows 11 项目编辑器](docs/Rain-Windows.md) |
|---|---|---|---|
| 项目开发 | 在目录树和标签中查看 Git 状态，跨文件查找替换，自动保存并检测外部修改冲突 | 在独立会话中同时运行构建、测试和日志监控，临时放大任一分屏 | 原生 DX11 渲染，支持 `Ctrl+P` 模糊快开、`Ctrl+G` 跳转行、无硬上限文本编辑与跨文件搜索替换、防抖自动保存与 Git 状态跟踪 |
| 终端操作 | 在项目根目录启动 zsh，支持多标签和左右分屏 | 启动本机登录 Shell，支持上下、左右分屏，新会话沿用当前本地目录 | ConPTY + Job Object 多标签左右分屏；默认内置零依赖 Linux + Windows 混合 Shell，可切换 Git Bash / PowerShell / CMD / WSL |
| 查看产物 | 直接编辑 Markdown 预览，查看 HTML、PDF、图片、视频和 Office 文档，修改 DOCX、PPTX 正文 | 点击终端输出中的本地路径，在右侧预览 Markdown 和图片 | 纯代码工作区零浏览器常驻；按需挂载 Win11 WebView2 支持 Markdown/DOCX/PPTX 编辑、XLSX/PDF/HTML 预览与视频流式播放，图片原生解码 |

所有应用都可配合本机安装的命令行工具和 AI 编程助手（如 Codex、Claude Code）使用。将文件拖入终端即可插入按当前 Shell 转义后的路径，由用户确认并执行命令。

## 下载与安装

适用于搭载 **Apple 芯片**、运行 **macOS 14 或更高版本** 的 Mac。下载一个合集即可获得两款应用，无需编译源码或安装 Xcode。

| [v1.3.0 发布包](https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.0) | 应用版本 | ZIP | 解压后 |
|---|---|---:|---:|
| [Rain-Line.zip](https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.0/Rain-Line.zip) | Rain 1.3.0 + Line 1.2.8 | **6.81 MB** | 24.18 MB |

解压后，将需要的应用拖到「应用程序」目录。应用使用本机临时签名，未经 Apple 公证，macOS 可能阻止首次打开。详见[安装与校验说明](docs/Architecture.md#安装说明)。

解压后大小按应用包内文件的总字节数计算，1 MB = 1,000,000 字节。

## 技术架构

macOS 与 Windows 11 源码物理隔离、独立构建，各自贴合本机图形与系统特性：

- **macOS（Rain / Line）**：使用 Swift Package Manager 管理依赖和构建目标，两款应用共用 [AppCore](Sources/AppCore) 的终端、文件监听与预览组件，各自管理窗口、会话和偏好设置。详见[开发指南](docs/Architecture.md)。
- **Windows 11（Rio）**：收口在独立目录 [windows/](windows/)，采用 **Rust + GPUI（DirectX 11 + DirectWrite）+ `ropey` + Tree-sitter + `alacritty_terminal` + Win11 ConPTY/Job Object**，纯代码场景零浏览器内核常驻，仅在预览文档时按需创建并释放 WebView2。详见 [Rio 指南与架构](docs/Rain-Windows.md)。

| 模块 | macOS 实现（Rain / Line） | Windows 11 实现（Rio） |
|---|---|---|
| 原生界面 | Swift + AppKit，`NSTextView` / TextKit | Rust + GPUI（DX11 + DirectWrite）+ `ropey` 虚拟行视图 |
| 语法分析 | [RainSyntax](Sources/RainSyntax) 调用 Tree-sitter（11 种语法） | [windows/src/syntax](windows/src/syntax) 内置 Tree-sitter 后台队列（11 种语法） |
| 终端 | [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm) + PTY + 自适应 Metal | `alacritty_terminal` + Win11 ConPTY + Job Object + 内置混合 Shell |
| 项目状态 | FSEvents + `/usr/bin/git` + kqueue | 重叠 I/O `ReadDirectoryChangesW` + 并发合并 `GitService` |
| 文档处理 | WebKit + ProseMirror + PDFKit + Quick Look + AVKit | GPUI 原生图片 + 按需 Win11 WebView2（复用 ProseMirror / OfficeEditor、HTTP Range 视频流） |

## 性能与限制

- **macOS Rain / Line**：[Tree-sitter 后台增量解析](Sources/RainSyntax/TreeSyntax.swift)（>100 万 UTF-16 码元按纯文本显示）；[项目搜索](Sources/Rain/Search/ProjectSearch.swift)最多 6 并行线程、单文件上限 4 MiB、单次最多 5,000 处匹配；可见终端高频输出时[启用 Metal](Sources/AppCore/Terminal/TerminalRendering.swift)，空闲约 12 秒释放。
- **Windows 11 Rio**：面向 Windows 11（64 位 ARM64 / x64）。**不设人工文件大小、高亮字数、搜索命中数或 XLSX 行列硬上限**，由用户自行控制；超过 2 MiB 的纯文本文件自动在后台线程载入，避免主线程卡顿。打包体积仅 **5.74 MiB（ARM64 ZIP）/ 6.03 MiB（x64 ZIP）**；Win11 ARM64 真机实测常驻工作集约 **62 MB**（私有内存 ~39 MB，单项目 + 活动终端）、关闭耗时 **~32–50 ms** 且零孤儿进程残留。详见 [Rio 架构与实测指标](docs/Rain-Windows.md#实测性能与边界)。

## 从源码构建

### macOS（Rain / Line 独立构建）

**1. 准备环境**　面向搭载 Apple 芯片、运行 macOS 14 或更高版本的 Mac。构建需要 Git、macOS SDK 和 **Swift 6.2 或更高版本**。可通过 [Xcode 安装开发工具](https://www.swift.org/install/macos/)。

```sh
swift --version
xcrun --sdk macosx --show-sdk-path
```

**2. 分别构建并打包**　[构建脚本](build.sh) 必须明确指定构建目标 `rain` 或 `line`（不再提供 `all` 合并构建）。每次打包成功后，脚本仅更新所选应用的 `Info.plist` 版本号与构建号，并输出到 `dist/Release/`。

```sh
git clone https://github.com/jingjiangyuan923/Rain.git
cd Rain
./build.sh rain   # 仅构建并打包 Rain.app / Rain.zip
./build.sh line   # 仅构建并打包 Line.app / Line.zip
```

| 应用 | 构建命令 | 测试命令 | 启动命令 | 产物压缩包 |
|---|---|---|---|---|
| Rain | `./build.sh rain` | `./test.sh rain` | `open dist/Release/Rain.app` | `dist/Release/Rain.zip` |
| Line | `./build.sh line` | `./test.sh line` | `open dist/Release/Line.app` | `dist/Release/Line.zip` |

### Windows 11（Rio）

Rio 全部代码与构建脚本位于 [windows/](windows/)，产物输出至 `dist/Windows/`，与 macOS 完全隔离：

```sh
# 跨平台核心单测 + macOS/Win11 ARM64/Win11 x64 编译检查
zsh windows/scripts/check.sh

# 在 macOS 上交叉构建并打包（支持 arm64 或 x64）
zsh windows/scripts/build-cross.sh arm64
```

Windows 11 本机原生打包（`windows/scripts/build-win.ps1`）及环境准备见 [Rio 构建与打包](docs/Rain-Windows.md#构建与打包)。

## 参与开发

macOS 只检查编译可运行 `swift build -c release`，独立轻量测试请按应用分别运行 `./test.sh rain` 或 `./test.sh line`；Windows 端运行 `zsh windows/scripts/check.sh`。打包不会自动运行测试。详见[构建与测试](docs/Architecture.md#构建与测试)、[模块依赖图](docs/Architecture.md#模块依赖)与 [Rio 架构指南](docs/Rain-Windows.md)。

欢迎通过 [Issues](https://github.com/jingjiangyuan923/Rain/issues) 分享使用场景或反馈问题。报告问题时，请附上应用名称（Rain / Line / Rio）和版本、操作系统版本、复现步骤，以及预期和实际结果。
