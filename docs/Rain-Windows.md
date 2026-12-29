# Rio（Rain Windows 11 版）使用与架构指南

[项目首页](../README.md) · [Rain 使用指南](Rain.md) · [Line 使用指南](Line.md) · [开发指南](Architecture.md)

**Rio** 是 RainIDE 面向 **Windows 11（64 位 ARM64 / x64）** 的原生项目编辑器与集成终端，采用 **Rust + GPUI（DirectX 11 + DirectWrite）+ `ropey` + Tree-sitter + `alacritty_terminal` + Win11 ConPTY** 构建。全部源码、资源、测试与脚本物理隔离在仓库独立目录 [windows/](../windows/) 下，与 macOS 工程互不干扰。

[核心体验与优势](#核心体验与优势) · [模块化架构](#模块化架构) · [内置混合终端](#内置混合终端) · [无硬上限与文档预览](#无硬上限与文档预览) · [常用快捷键](#常用快捷键) · [实测性能与边界](#实测性能与边界) · [构建与打包](#构建与打包)

## 核心体验与优势

相比基于 Electron / JVM 的重型编辑器，Rio 的定位是**极轻、秒开、秒关、高帧率且开箱即用**：

- **纯代码零浏览器内核常驻**：编辑代码、浏览目录树、搜索项目和运行多终端时完全不加载 Chromium / WebView2；仅在打开 Markdown 可编辑预览、HTML、PDF、Office 或视频时按需挂载系统自带的 Win11 WebView2，切回代码或关闭标签后立即释放。
- **高频开发流顺手**：支持 `Ctrl+P` 后台索引模糊快开文件、`Ctrl+G` 跳转到行:列、`Ctrl+F` / `Ctrl+H` 自动带入当前选中文本并居中定位、`Ctrl+Shift+F` / `Ctrl+Shift+H` 并行跨文件搜索与指纹校验安全替换。
- **文件大小完全由人控制**：不设置文件读取、语法高亮、搜索文件大小、搜索命中条数或 XLSX 行列硬上限；超过 2 MiB 的纯文本文件自动切入后台线程异步载入，主线程全程不卡顿。
- **原生 Windows 11 质感**：36px 一体化深色自定义标题栏（菜单、项目切换胶囊、布局开关与 Fluent `—`/`□`/`×` 窗控按钮合为一行）、DWM 暗黑圆角、Per-Monitor DPI v2 与 Windows 11 TSF 中文输入法候选框跟随。
- **零残留瞬时退出**：关闭窗口或标签时同步落盘未保存编辑，借助 Windows Job Object（`KILL_ON_JOB_CLOSE`）与非阻塞 ConPTY 回收机制，带多个活动终端退出也可在 **100 ms 内**完成且不留孤儿进程。

## 模块化架构

`windows/` 为单一 Cargo 包（`package = rio`, `bin = Rio`, `default = ["ui"]`），按**数据模型 → 后台协调服务 → 能力引擎 → 视图表现层**四层解耦，确保核心状态机和后台并发策略均可脱离 UI 秒级单测：

```mermaid
flowchart TD
    Main["main.rs · 入口与崩溃日志"] --> WS["ui/workspace.rs · 工作区编排与主事件泵"]
    WS --> UIViews["ui/ 视图子模块<br/>titlebar / sidebar / editor_pane / terminal_pane<br/>statusbar / overlays / input / widgets / icons / state"]
    WS --> Services["services/ 后台服务层（BgMessage 统一总线）<br/>FsWatchService / GitService / SearchService<br/>StockService / SyntaxService"]
    Services --> Core["core/ 跨平台纯逻辑<br/>tree / git / search / persistence / layout / prefs / stocks"]
    Services --> Syntax["syntax/ Tree-sitter 11 语法离线高亮"]
    WS --> Editor["editor/ ropey 文本缓冲 · 文档存储 · 虚拟行视口"]
    WS --> Term["terminal/ Win11 ConPTY · Job Object · alacritty_terminal · 混合 Shell"]
    WS --> Preview["preview/ 按需 WebView2 · rio-local 协议 · Office 备份会话 · HTTP Range 视频"]
    WS --> Plat["platform/ Win11 DWM · 重叠 I/O 目录监听 · 回收站"]
```

| 目录 / 模块 | 职责与关键不变量 |
|---|---|
| [windows/src/core/](../windows/src/core) | 纯跨平台逻辑：目录树（预计算 `flat_cache`）、Git 状态解析（缓存 `git.exe` 与路径前缀）、并行字面搜索与 `fuzzy_match_path` 模糊评分、SHA-256 持久化冲突保护、文件写入重试（兼容 Defender 占用）、布局约束与微指标解析 |
| [windows/src/services/](../windows/src/services) | 脱离 GPUI 的独立后台服务协调器，通过统一 `BgMessage` 通道回传主线程：`FsWatchService`（300ms 防抖 + `.git`/`target`/`node_modules` 噪声过滤）、`GitService`（按仓库 `in_flight + pending` 合并防并发风暴）、`SearchService`（160ms 防抖 + 原子取消 + ticket 去重）、`SyntaxService`（独立 `rio-syntax` 线程，按 `doc_id` 队列合并 O(1) `Rope` 快照）、`StockService`（30s 轮询 + 原子并发保护） |
| [windows/src/syntax/](../windows/src/syntax) | 11 种语言离线 Tree-sitter 解析（Swift、Python、JS/JSX、TS/TSX、C、C++、Go、Rust、Bash、JSON）；`flatten_spans` 将嵌套/跨行捕获规范为严格不相交有序区间 |
| [windows/src/editor/](../windows/src/editor) | `ropey::Rope` 文本缓冲（带单字合并撤销栈、词级移动/删除、多行缩进、基于 `unicode-width` 的中文精确点击列映射）、文档存储（支持异步载入去重与路径重定位）及虚拟行渲染视图（零抖动绝对定位光标、查找高亮与滚动条） |
| [windows/src/terminal/](../windows/src/terminal) | Win11 ConPTY + `CREATE_SUSPENDED` 原子绑定 Job Object（防止子进程逃逸）、`alacritty_terminal` 状态机、`DECCKM` 应用光标序列支持、非阻塞释放 `ClosePseudoConsole` 与内置混合 Shell 环境构造 |
| [windows/src/preview/](../windows/src/preview) | 按需 WebView2 生命周期管理（始终在 GPUI 实体借用外创建/销毁，避免 Win32 重入）、`rio-local` 自定义协议流式读取 >2 MB Office 文档与 HTTP `Range 206` 视频播放、复用仓库已编译的 `MarkdownEditor` 与 `OfficeEditor` 脚本 |
| [windows/src/platform/](../windows/src/platform) | Win11 专属封装：DWM 暗黑圆角、异步最大化/关闭（`ShowWindowAsync`/`PostMessageW`）、光标窗口命中检测（修补 GPUI 跨客户区悬停状态）、基于 `FILE_FLAG_OVERLAPPED` + `CancelIoEx` 的瞬时退出目录监听 |
| [windows/src/ui/](../windows/src/ui) | 精简解耦的 GPUI 界面层：`workspace.rs`（编排与事件泵）、`titlebar.rs`、`sidebar.rs`、`editor_pane.rs`、`terminal_pane.rs`、`statusbar.rs`、`overlays.rs`、`input.rs`（快捷键与 TSF 中文 IME）、`widgets.rs`（强制唯一 ID 的按钮/菜单/滚动条组件）、`icons.rs`（静态零分配 SVG 图标源）与 `state.rs` |

## 内置混合终端

Windows 下开发者常习惯使用 `ls`、`grep`、`cat`、`find`、`head`、`tail`、`sed`、`awk` 等 Linux 指令，同时也需要直接运行 `codex`、`npm`、`git`、`powershell`、`ipconfig`、`winget` 等 Windows 原生工具。

Rio 内置精简的 **BusyBox-w32**（打包在应用旁的 `tools/busybox.exe`），默认启动 **Linux Shell (内置 sh)** 并提供混合兼容体验：

1. **优先识别常用 Linux 指令**：内置 100+ 常见 POSIX/GNU 风格工具，零外部依赖、开箱即用，无需强制安装 Git Bash 或 WSL。
2. **完整保留 Windows 生态指令**：启动时实时合并 Windows 注册表（系统 + 用户）最新 `PATH`，并生成轻量启动桥接；凡是 Linux 内置未覆盖或属于 Windows 原生程序（如 `codex`、`node`、`python`、`cargo`、`ipconfig`、`pwsh`、`cmd` 等），直接透传给 Windows 执行，不会抹除任何系统指令。
3. **随时切换或指定 Shell**：可在顶部「终端」菜单或终端右键菜单新建或设为默认：**Linux Shell (内置 sh)**、**Git Bash**（自动探测）、**PowerShell**、**命令提示符 (CMD)** 或 **WSL**。

## 无硬上限与文档预览

- **文本编辑与大文件**：打开、编辑、Tree-sitter 语法高亮、文件内查找替换与项目级搜索替换均**不设硬编码文件大小或命中数限制**。小于等于 2 MiB 的文本文件在主线程即时打开（< 2 ms）；大于 2 MiB 的文本文件自动在后台线程解码与建 `Rope`，加载期间界面依然可操作。
- **自动保存与冲突保护**：编辑防抖约 1 秒后在后台校验 SHA-256 指纹并原子写回（针对 Windows Defender 临时占用自动短重试）；文件修改前通过 O(1) `mtime + size` 令牌快速跳过无变化文件，检测到外部修改冲突时暂停覆盖并给出「重载磁盘 / 覆盖磁盘」操作。
- **文档与媒体预览**：
  - **图片**：GPUI 原生解码与缩放，不启 WebView2。
  - **Markdown**：支持「源码 / 可编辑预览」切换（复用 ProseMirror + markdown-it），编辑内容实时同步并自动保存。
  - **HTML**：支持「源码 / 静态预览 / 交互预览」三态切换，交互模式启用隔离 CSP。
  - **DOCX / PPTX**：通过 `rio-local` 协议直接支持任意大小文档，复用 `OfficeEditor` 正文编辑与自动备份（`.rain-backups`）。
  - **XLSX**：离线只读表格预览，不裁切行列数，使用 `DocumentFragment` 批量挂载保持流畅。
  - **PDF / 视频**：通过按需 WebView2 查看 PDF，视频采用 HTTP `Range 206`（2 MiB 分片流式响应），支持任意大视频拖拽进度条。

## 常用快捷键

| 操作 | 快捷键 |
|---|---|
| 快速打开项目文件（模糊匹配） | `Ctrl+P`（终端聚焦时可用 `Ctrl+Shift+P`） |
| 打开文件夹 / 打开新项目 / 打开文件 | `Ctrl+O` / `Ctrl+N` / `Ctrl+Shift+O` |
| 跳转到行（支持 `行` 或 `行:列`） | `Ctrl+G` |
| 文件内查找 / 替换 / 下一个 / 上一个 | `Ctrl+F` / `Ctrl+H`（或 `Ctrl+R`）/ `F3` / `Shift+F3` |
| 项目内查找 / 替换 | `Ctrl+Shift+F`（或 `Alt+F`）/ `Ctrl+Shift+H`（或 `Alt+R`） |
| 保存 / 关闭标签 / 切换标签 | `Ctrl+S` / `Ctrl+W` / `Ctrl+Tab`、`Ctrl+Shift+Tab` |
| 切换源码与预览 | `Ctrl+Shift+V` |
| 切换侧边栏 / 切换终端 / 最大化终端 | `Ctrl+B` / `Ctrl+J` / `Ctrl+Shift+J` |
| 聚焦终端与编辑区互切 | `` Ctrl+` `` |
| 新建终端 / 左右分屏终端 / 关闭当前终端 | `Ctrl+T` / `Ctrl+Shift+D` / `Ctrl+Shift+W` |
| 快速切换到第 1–9 个终端 | `Ctrl+1` … `Ctrl+9` |
| 终端复制可见输出 / 粘贴（支持目录树复制路径自动转义） | `Ctrl+Shift+C` / `Ctrl+V` |

> 焦点在终端时，常规控制键（`Ctrl+C`、`Ctrl+D`、`Ctrl+P`、`Ctrl+R`、`Ctrl+L`、`Ctrl+A/E/U/K/W/Z` 等）均原样送达 Shell / vim / AI CLI，不被编辑器拦截。

## 实测性能与边界

以下数据采自真实 Windows 11 ARM64 虚拟机（24H2，Release 构建，加载含代码/文档/媒体的示例项目）：

| 指标 | 实测结果 | 说明 |
|---|---|---|
| 发布包体积（ZIP / 解压） | **ARM64：5.74 MiB / 26.57 MiB**<br>**x64：6.03 MiB / 27.35 MiB** | 含 `Rio.exe`（`opt-level="s"` + Fat LTO + 原生 WinHTTP TLS）、离线编辑脚本与内置 `busybox.exe` |
| 常驻工作集内存（RSS） | **~62.1 MB**（私有内存 ~39.4 MB） | 打开项目目录树 + 编辑器 + 活动内置终端，未打开 WebView2 预览 |
| 关闭窗口耗时 | **~32–50 ms** | 含同步保存未落盘编辑、回收活动 Shell 会话及目录监听 |
| 退出后残留进程 | **0** | Job Object 保证无残留 `Rio.exe` 或 `busybox.exe` / 子进程 |
| 跨平台核心逻辑单测 | **42 / 42 通过（< 0.7 s）** | 覆盖布局、文档重定位、持久化冲突、模糊搜索、Tree-sitter 11 语法与全部后台服务 |

**已知边界**：仅支持 Windows 11 64 位（不兼容 Windows 10 及更早版本）；旧版二进制 Office 格式（`.doc` / `.ppt` / `.xls`）交给系统默认应用打开；文档预览依赖 Windows 11 预装的 WebView2 Runtime（如被精简系统卸载，纯代码编辑与终端仍正常工作）。

## 构建与打包

全部命令在仓库根目录执行，构建与测试保持分离，产物统一输出至 `dist/Windows/`：

```sh
# 1. 运行跨平台核心单测 + macOS UI + Win11 ARM64 / x64 编译检查
zsh windows/scripts/check.sh

# 2. 在 macOS 上交叉编译并打包 Windows 11（ARM64 或 x64）
zsh windows/scripts/build-cross.sh arm64
zsh windows/scripts/build-cross.sh x64
```

在 **Windows 11 本机**（已安装 Rust MSVC 工具链与 Visual Studio C++ Build Tools）可直接运行原生打包脚本：

```powershell
.\windows\scripts\build-win.ps1 -Arch arm64
# 或
.\windows\scripts\build-win.ps1 -Arch x64
```

**macOS 交叉编译依赖**：需预先安装 `llvm`、`cargo-xwin` 及对应 Rust target（`aarch64-pc-windows-msvc` / `x86_64-pc-windows-msvc`）；`windows/packaging/shaders/` 已缓存 DirectX 11 预编译着色器（`.cso`），`windows/packaging/tools/` 已内含 ARM64/x64 精简 `busybox.exe`，打包脚本会自动组装 `Rio.exe`、预览脚本、内置工具与开源许可并生成 `dist/Windows/Rio-Windows-<arch>.zip`。
