<h1 align="center">RainIDE</h1>

<p align="center">
  <strong>中文</strong> · <a href="docs/README.en.md">English</a>
</p>

<p align="center">
  面向本地开发与 AI 命令行协作的轻量原生桌面工具<br>
  <strong>macOS 提供 Rain 与 Line · Windows 11 提供 Rio</strong>
</p>

<p align="center">
  <img alt="macOS 14+ (Apple Silicon)" src="https://img.shields.io/badge/macOS-14%2B%20(Apple%20Silicon)-1f242b">
  <img alt="Windows 11 (ARM64 | x64)" src="https://img.shields.io/badge/Windows%2011-ARM64%20%7C%20x64-0067c0">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/License-MIT-2ea043"></a>
</p>

![RainIDE 三款原生应用示意：左侧为 macOS 项目编辑器 Rain，中间为 macOS 分屏终端 Line，右侧为 Windows 11 项目编辑器 Rio。](docs/assets/overview.svg)

## 三款应用

所有应用均采用对应平台的原生图形与系统接口构建（macOS 为 **Swift + AppKit**，Windows 11 为 **Rust + GPUI / Direct3D 11**），编辑代码与运行终端时不常驻浏览器内核，可与本机工具链及 Codex、Claude Code 等命令行助手直接配合。

| 应用 | 平台 | 定位 | 核心功能 | 文档 |
|---|---|---|---|---|
| **Rain** | macOS 14+（Apple 芯片） | 项目编辑器 + 集成终端 | 目录树与 Git 状态、11 种语言离线高亮、跨文件搜索替换、Markdown / DOCX / PPTX 编辑与 HTML / PDF / 音视频预览、多标签分屏终端 | [Rain 指南](docs/Rain.md) |
| **Line** | macOS 14+（Apple 芯片） | 多向分屏终端 + 侧栏预览 | 登录 Shell 上下左右自由分屏、点击终端输出的本地路径即在侧栏预览 Markdown 与图片、拖入文件自动转义路径 | [Line 指南](docs/Line.md) |
| **Rio** | Windows 11（ARM64 / x64） | 项目编辑器 + 混合终端 | `Ctrl+P` 快开、离线高亮与跨文件搜索替换、按需挂载 WebView2 预览编辑文档、内置 BusyBox（Linux 命令）+ Windows 原生混合终端 | [Rio 指南](docs/Rain-Windows.md) |

## 下载与构建

### 下载预编译包

前往 [GitHub Releases](https://github.com/jingjiangyuan923/Rain/releases) 下载所需应用的独立压缩包（macOS：`Rain.zip`、`Line.zip`；Windows 11：`Rio-Windows-arm64.zip`、`Rio-Windows-x64.zip`）。macOS 构建暂未做 Apple 公证，首次打开若遇到系统拦截请参考[安装说明](docs/Architecture.md#安装说明)。

### 从源码构建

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

## 文档与参与

- **架构与开发**：[macOS 架构与开发指南](docs/Architecture.md) · [Windows 11 (Rio) 架构与实测指标](docs/Rain-Windows.md#模块化架构)
- **测试与贡献**：运行 `./test.sh all` 执行全仓轻量检查；详见 [测试指南](docs/Testing.md)、[贡献指南](CONTRIBUTING.md) 与 [安全策略](SECURITY.md)。
- **许可证**：[MIT License](LICENSE)。随应用分发的第三方组件许可见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)（Rio 内置的独立子进程 BusyBox-w32 为 GPL-2.0）。
