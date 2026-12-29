<h1 align="center">RainIDE</h1>

<p align="center">
  <strong>中文</strong> · <a href="docs/README.en.md">English</a>
</p>

<p align="center">
  <strong>面向 macOS 与 Windows 11 的原生项目编辑器与分屏终端</strong><br>
  macOS：Swift · AppKit　|　Windows 11：Rust · GPUI
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923/Rain/releases/latest"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/jingjiangyuan923/Rain"></a>
  <a href="https://github.com/jingjiangyuan923/Rain/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/jingjiangyuan923/Rain/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="macOS 14+" src="https://img.shields.io/badge/macOS-14%2B-24292f">
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11%20(ARM64%20%7C%20x64)-0078d4">
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.0/Rain-Line.zip"><img src="docs/assets/download-macos-zh.svg" width="280" height="60" alt="下载 macOS 合集 · Rain + Line · 6.81 MB"></a>
</p>

RainIDE 是一组面向本地开发的原生桌面工具，把项目文件、编辑器和终端放在同一个窗口里，适合配合命令行工具和 AI 编程助手（如 Codex、Claude Code）使用。

- **Rain**（macOS）：项目编辑器与集成终端，支持 Git 状态、跨文件查找替换、离线语法高亮和文档预览。
- **Line**（macOS）：多方向分屏终端，点击输出中的本地路径即可在侧栏预览 Markdown 和图片。
- **Rio**（Windows 11）：Rain 的 Windows 版，独立的 Rust 实现，内置可同时使用 Linux 与 Windows 命令的终端。

![界面示意图。左侧的 Rain 展示 Swift 项目、代码和运行结果，右侧的 Line 在两个终端分屏旁预览 Markdown 天气报告。](docs/assets/rain-line.svg)

<p align="center"><sub>界面示意图（非实际截图）· 左侧为 Rain 项目工作区，右侧为 Line 分屏终端与 Markdown 预览。</sub></p>

<p align="center">
  <a href="#下载与安装">下载与安装</a> ·
  <a href="#功能">功能</a> ·
  <a href="#从源码构建">从源码构建</a> ·
  <a href="#架构概览">架构概览</a> ·
  <a href="#性能与限制">性能与限制</a> ·
  <a href="#参与贡献">参与贡献</a>
</p>

## 下载与安装

### macOS：Rain 与 Line

适用于搭载 **Apple 芯片**、运行 **macOS 14 或更高版本** 的 Mac。一个压缩包包含两款应用，可只安装其中一个。

| [v1.3.0 发布包](https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.0) | 应用版本 | ZIP | 解压后 |
|---|---|---:|---:|
| [Rain-Line.zip](https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.0/Rain-Line.zip) | Rain 1.3.0 + Line 1.2.8 | 6.81 MB | 24.18 MB |

解压后将需要的应用拖入「应用程序」目录。应用使用本机临时签名，**未经 Apple 公证**，macOS 可能阻止首次打开。校验方法与首次打开的处理见 [安装说明](docs/Architecture.md#安装说明)。

<sub>解压后大小为应用包内文件的总字节数，1 MB = 1,000,000 字节。</sub>

### Windows 11：Rio

Rio 目前没有预编译发布包，请按 [Rio 构建与打包](docs/Rain-Windows.md#构建与打包) 从源码构建。支持 Windows 11 64 位（ARM64 与 x64）。

## 功能

| 场景 | [Rain · macOS](docs/Rain.md) | [Line · macOS](docs/Line.md) | [Rio · Windows 11](docs/Rain-Windows.md) |
|---|---|---|---|
| 项目与编辑 | 目录树与标签显示 Git 状态；11 种语言离线语法高亮；跨文件查找替换；自动保存并检测外部修改冲突 | — | 模糊快速打开（`Ctrl+P`）、跳转到行；离线语法高亮；跨文件查找替换；自动保存与冲突检测；Git 状态 |
| 终端 | 在项目根目录启动登录 Shell，多标签与左右分屏 | 启动登录 Shell，上下、左右任意分屏，新分屏沿用当前目录 | 多标签与左右分屏；内置 BusyBox Shell，可切换 Git Bash、PowerShell、CMD、WSL |
| 文档与产物 | 可编辑的 Markdown 预览；HTML、PDF、图片、视频与 Office 预览；编辑 DOCX、PPTX 正文 | 点击终端输出中的路径，在侧栏预览 Markdown 和图片 | Markdown、DOCX、PPTX 编辑；HTML、PDF、XLSX、视频预览；原生图片查看 |

将文件拖入任一应用的终端，会在光标处插入按当前 Shell 规则转义的路径，不会自动执行命令。完整用法与快捷键见各应用的使用指南。

## 从源码构建

### macOS

需要 Apple 芯片 Mac、macOS 14+ 与 **Swift 6.2 或更高版本**（随 Xcode 26 提供）。

```sh
git clone https://github.com/jingjiangyuan923/Rain.git
cd Rain
./build.sh rain        # 打包 dist/Release/Rain.app 与 Rain.zip
./build.sh line        # 打包 dist/Release/Line.app 与 Line.zip
open dist/Release/Rain.app
```

`./build.sh` 按 `Info.plist` 中的当前版本打包，不修改仓库文件；发布新版本时由维护者加 `--bump` 推进版本号。环境检查、常见问题与发布流程见 [开发指南](docs/Architecture.md#构建与测试)。

### Windows 11

Rio 的源码与脚本位于 [windows/](windows/)，可在 macOS 上交叉编译，也可在 Windows 11 上原生构建：

```sh
zsh windows/scripts/build-cross.sh arm64     # 在 macOS 上交叉编译，产物在 dist/Windows/
```

工具链准备与 Windows 原生构建见 [Rio 构建与打包](docs/Rain-Windows.md#构建与打包)。

## 架构概览

macOS 与 Windows 11 是两套独立的实现，分别使用各自平台的原生技术栈，只共享预构建的 Markdown 与 Office 编辑器脚本。

| 模块 | macOS（Rain / Line） | Windows 11（Rio） |
|---|---|---|
| 界面 | Swift + AppKit，`NSTextView` / TextKit | Rust + [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui)（Direct3D 11 + DirectWrite），`ropey` 文本缓冲 |
| 语法高亮 | Tree-sitter，后台增量解析 | Tree-sitter，独立后台线程 |
| 终端 | [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm) + PTY，高频输出时启用 Metal | `alacritty_terminal` + ConPTY + Job Object |
| 项目状态 | FSEvents、kqueue 与本机 Git | `ReadDirectoryChangesW` 与本机 Git |
| 文档 | WebKit、PDFKit、Quick Look、AVKit | 按需创建 WebView2，图片原生解码 |

模块划分与关键流程见 [开发指南](docs/Architecture.md) 和 [Rio 架构](docs/Rain-Windows.md#模块化架构)。

## 性能与限制

- **Rain**：语法高亮在后台增量解析，超过 1,000,000 个 UTF-16 码元的文件以纯文本显示。项目搜索最多使用 6 个工作线程，跳过超过 4 MiB 的文件，单次最多显示 5,000 处匹配。可见终端持续高频输出时切换到 Metal 渲染，空闲约 12 秒后释放。详见 [Rain 使用指南](docs/Rain.md#查找与替换)。
- **Rio**：不对文件大小、高亮长度或搜索命中数设置硬编码上限，超过 2 MiB 的文本文件在后台线程载入，实际可处理的规模取决于内存。编辑代码时不加载 WebView2，只在打开文档预览时创建。以下数据在 Windows 11 24H2 ARM64 虚拟机上、使用 Release 构建测得：发布包 5.82 MiB（ARM64 ZIP）/ 6.11 MiB（x64 ZIP）；打开一个项目与一个活动终端时工作集约 60–64 MB；关闭窗口约 22–30 ms。测量条件与已知限制见 [Rio 实测性能](docs/Rain-Windows.md#实测性能与边界)。

macOS 发布包仅支持 Apple 芯片；Rio 仅支持 Windows 11 64 位。

## 参与贡献

欢迎提交 Issue 和 Pull Request。开始之前请阅读 [贡献指南](CONTRIBUTING.md)，测试约定见 [测试指南](docs/Testing.md)。报告问题时请使用 [Issue 模板](https://github.com/jingjiangyuan923/Rain/issues/new/choose)，安全漏洞请按 [安全策略](SECURITY.md) 私密报告。

## 许可

RainIDE 以 [MIT 许可证](LICENSE) 发布。随产物分发的第三方组件及其许可见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)；其中 Rio 内置的 BusyBox-w32 以 GPL-2.0 许可发布。
