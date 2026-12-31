# Rio（Windows 11 版）使用与架构指南

[项目首页](../README.md) · [Rain 使用指南](Rain.md) · [Line 使用指南](Line.md) · [开发指南](Architecture.md) · [测试指南](Testing.md) · [贡献指南](../CONTRIBUTING.md)

**Rio** 是 RainIDE 面向 **Windows 11（64 位 ARM64 / x64）** 的原生项目编辑器与集成终端，基于 **Rust + GPUI（Direct3D 11 + DirectWrite）+ `ropey` + Tree-sitter + `alacritty_terminal` + Win11 ConPTY** 构建。全部源码、打包资源、单元测试与脚本集中在 [windows/](../windows/) 目录下，与 macOS 工程相互独立。

[下载与首次运行](#下载与首次运行) · [设计特点](#设计特点) · [模块化架构](#模块化架构) · [内置混合终端](#内置混合终端) · [编辑与文档预览](#编辑与文档预览) · [常用快捷键](#常用快捷键) · [实测性能与边界](#实测性能与边界) · [构建与打包](#构建与打包)

## 下载与首次运行

**Rio 0.2.0-rc.1** 是 Windows 11 预发布版。本次在 macOS 上交叉构建，尚未在 Windows 实机验证。需要已发布的稳定版时，可下载 [Rio 0.1.0](https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.1)。

| 设置 → 系统 → 系统信息 → 系统类型 | 下载 | ZIP 大小 | 解压后 |
|---|---|---:|---:|
| 基于 x64 的处理器（Intel、AMD） | [Rio-Windows-x64.zip](https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-x64.zip) | 6.15 MiB | 28.06 MiB |
| 基于 ARM64 的处理器（如骁龙） | [Rio-Windows-arm64.zip](https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-arm64.zip) | 5.86 MiB | 27.22 MiB |

1. 在下载目录打开 PowerShell，运行以下命令。将输出与 [SHA-256 校验清单](https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/SHA256SUMS.txt) 中同名文件的值逐位核对。

   ```powershell
   Get-FileHash .\Rio-Windows-*.zip -Algorithm SHA256
   ```

2. 把 ZIP 完整解压到新目录，保留 `assets` 和 `tools`，双击 `Rio.exe`。升级时先退出旧版，确认新版本可用后再清理旧目录。
3. 按 `Ctrl+O` 打开项目，按 `Ctrl+T` 新建终端。按 `Ctrl+Shift+D` 向右分屏，按 `Ctrl+Shift+E` 向下分屏，再按 `Ctrl+Shift+J` 最大化或还原。更多操作见[内置混合终端](#内置混合终端)。

[本次更新说明与 BusyBox 源码](https://github.com/jingjiangyuan923/Rain/tree/rio-downloads/0.2.0-rc.1)

## 设计特点

- **按需挂载 WebView2**：编辑源码、浏览目录树、跨文件搜索和运行终端时不加载 WebView2；仅在打开 Markdown 文档预览或终端侧边预览、HTML、PDF、Office 文档或视频时按需创建系统自带的 WebView2 宿主，切回源码或关闭预览标签后立即销毁。
- **项目与编辑工作流**：支持 `Ctrl+P` 模糊快速打开项目文件、`Ctrl+G` 跳转到行与列、`Ctrl+F` / `Ctrl+H` 自动带入当前选中文本查找替换，以及 `Ctrl+Shift+F` / `Ctrl+Shift+H` 多线程跨文件查找与基于 SHA-256 指纹校验的替换。
- **目录树拖放**　打开项目后，可在目录树与桌面或文件资源管理器之间双向拖放文件和文件夹，两个方向都保留原件。拖入时，放在文件夹行会复制到该文件夹，放在文件行会复制到文件所在目录，放在树的空白处会复制到项目根目录。遇到同名项时，Rio 会给导入的副本加上「副本」或「副本 2」等后缀。
- **大文件处理**　超过 2 MiB 的文本文件由后台线程解码并构建 `ropey::Rope`。终端侧边的只读 Markdown 预览单独限制为 4 MiB。
- **原生 Windows 11 桌面集成**：36px 一体化深色自定义标题栏（菜单、项目切换按钮、面板开关与 `—`/`□`/`×` 窗口按钮合为一行）、DWM 暗黑圆角边框、Per-Monitor DPI v2 缩放与 Windows 11 TSF 输入法候选框跟随。
- **确定的进程与状态回收**：关闭标签或窗口前同步落盘未保存的文本修改，通过 Windows Job Object（`KILL_ON_JOB_CLOSE`）和非阻塞 ConPTY 关闭流程统一回收终端子进程树。

## 模块化架构

`windows/` 为单一 Cargo 工程（`package = rio`, `bin = Rio`, `default = ["ui"]`），按**跨平台核心逻辑 → 后台服务协调器 → 领域能力模块 → GPUI 视图层**四层划分。关闭默认 `ui` feature 时即可脱离 GPUI 和 Win32 界面层编译并运行核心单元测试。目录边界规则见 [AGENTS.md 仓库地图](../AGENTS.md#仓库地图)。

```mermaid
flowchart TD
    Main["main.rs · 入口与崩溃日志"] --> WS["ui/workspace/ · 工作区状态与事件编排"]
    WS --> UIViews["ui/ 视图与交互子模块<br/>titlebar / sidebar / editor_pane / terminal_pane / terminal_grid_view / terminal_preview<br/>statusbar / overlays / input / widgets / icons / state"]
    WS --> Services["services/ 后台服务层（BgMessage 通道）<br/>FsWatchService / GitService / SearchService<br/>StockService / SyntaxService"]
    Services --> Core["core/ 跨平台纯逻辑<br/>tree / git / search / persistence / layout / console_layout / keymap / scroll / prefs / stocks<br/>editor_geometry / edits / wake / theme"]
    Services --> Syntax["syntax/ Tree-sitter 11 种语法离线高亮"]
    WS --> Editor["editor/ ropey 文本缓冲 · 文档存储 · 虚拟行视口"]
    WS --> Term["terminal/ Win11 ConPTY · Job Object · alacritty_terminal · 混合 Shell"]
    WS --> Preview["preview/ 按需 WebView2 · rio-local 协议 · Office 备份会话 · HTTP Range 视频"]
    WS --> Plat["platform/ Win11 DWM · 重叠 I/O 目录监听 · 回收站"]
```

| 目录 / 模块 | 职责与关键不变量 |
|---|---|
| [windows/src/core/](../windows/src/core) | 不依赖 UI 的跨平台纯逻辑：目录树模型（预计算扁平可见列表）、Git 状态解析、并行字面搜索与 `fuzzy_match_path` 模糊评分、SHA-256 持久化冲突检测与短重试原子写入、工作区快捷键路由表（`keymap`）、平台滚轮换算（`scroll`）、终端标签与嵌套分屏几何（`console_layout`）、布局约束、偏好与微指标解析；`editor_geometry` 是编辑器、终端与窗口外框几何的唯一来源，渲染、命中测试、滚动限位、输入法定位和 PTY 尺寸都读取它；`edits` 以字节偏移记录编辑增量，让查找匹配与高亮区间跟随编辑而无需整体重扫或重解析；`wake` 让后台线程即时唤醒界面消息泵，终端输出不必等下一个轮询周期；`theme` 统一界面配色、圆角与间距档位及光标闪烁节拍 |
| [windows/src/services/](../windows/src/services) | 脱离 GPUI 的后台协调器，通过统一的 `BgMessage` 通道回传界面线程：`FsWatchService`（防抖与 `.git`/`target`/`node_modules` 噪声过滤）、`GitService`（按仓库合并并发刷新请求）、`SearchService`（防抖、原子取消与序号去重）、`SyntaxService`（独立高亮线程，按文档合并最新 `Rope` 快照）、`StockService`（30 秒轮询与并发保护）；`side_preview_loader` 在后台载入终端侧边预览的 Markdown 文本或图片，并按文件头识别图片格式 |
| [windows/src/syntax/](../windows/src/syntax) | 11 种语言离线 Tree-sitter 解析（Swift、Python、JS/JSX、TS/TSX、C、C++、Go、Rust、Bash、JSON）；`flatten_spans` 将嵌套或跨行捕获规整为有序不相交区间 |
| [windows/src/editor/](../windows/src/editor) | `ropey::Rope` 文本缓冲（单字合并撤销栈、词级移动与删除、多行缩进、基于 `unicode-width` 的宽字符列映射）、文档存储（异步大文件载入去重与路径重定位）及虚拟行渲染视口 |
| [windows/src/terminal/](../windows/src/terminal) | `session/`（Win11 ConPTY 与 `CREATE_SUSPENDED` 原子绑定 Job Object、读取线程与 VT 同步更新超时保护、网格渲染快照提取、Unix 回退）、目录上报解析、终端路径识别、应用光标模式（`DECCKM`）、TUI 程序的 xterm 鼠标上报（`mouse.rs`，含 SGR 编码）、选区与复制文本（`selection.rs`）、按固定列宽切分行渲染段使每个字形落在网格列上（`row_runs.rs`）及内置混合 Shell 环境构造（`env.rs`） |
| [windows/src/preview/](../windows/src/preview) | 按需 WebView2 生命周期管理（在 GPUI 实体借用外创建与销毁以避免 Win32 消息重入）、`rio-local` 自定义协议流式响应大体积 Office 文档与 HTTP `Range 206` 视频分片、复用仓库预构建的 `MarkdownEditor` 与 `OfficeEditor` 脚本 |
| [windows/src/platform/](../windows/src/platform) | Win11 平台封装与非 Windows 回退：DWM 暗黑圆角、异步窗口控制、跨客户区命中检测，以及基于 `FILE_FLAG_OVERLAPPED` + `CancelIoEx` 的可即时取消目录监听 |
| [windows/src/ui/](../windows/src/ui) | GPUI 界面编排与渲染：`workspace/`（状态、消息泵、项目、文档、预览、布局渲染）、`titlebar.rs`、`sidebar/`（资源管理器与搜索面板）、`editor_pane/`（标签栏、代码视口、查找替换栏与预览容器）、`terminal_pane.rs`、`terminal_grid_view.rs`（每个终端网格一个缓存视图，PTY 输出与光标闪烁只重绘该视图）、`terminal_preview.rs`（只读侧边预览）、`statusbar.rs`、`overlays/`（快速打开/跳行弹窗、顶部菜单与右键菜单）、`input/`（按键分发、编辑器与面板按键、TSF 输入法）、`widgets.rs`、`icons.rs` 与 `state.rs` |

## 内置混合终端

Windows 下开发时常需要同时调用 `ls`、`grep`、`cat`、`find`、`head`、`tail`、`sed`、`awk` 等 POSIX 工具与 `git`、`node`、`cargo`、`python`、`powershell`、`ipconfig`、`winget` 等 Windows 原生命令。

Rio 随发布包附带未经修改的 **BusyBox-w32**（`tools/busybox.exe`，GPL-2.0，作为独立子进程运行），默认启动 **Linux Shell (内置 sh)**：

1. **内置常用 POSIX 工具**：无需预先安装 Git Bash 或 WSL 即可使用常见命令行工具。
2. **保留系统与用户 `PATH`**：启动会话时读取并展开 Windows 注册表中的系统与用户环境变量，未内置的命令直接交由 Windows 原生可执行程序处理。
3. **多 Shell 切换**：可在顶部「终端」菜单或终端标签栏新建并切换默认 Shell：**Linux Shell (内置 sh)**、**Git Bash**（自动探测）、**PowerShell**、**命令提示符 (CMD)** 或 **WSL**。

**终端布局与会话**

- 每个标签都有独立的分屏、焦点和名称。可以在任一分屏继续向右或向下拆分，拖动分隔线改变大小，双击均分。空间不足时只显示当前分屏，拉大后恢复。各会话保留 10,000 行滚动历史。
- 分屏沿用当前 Shell 的启动配置。Rio 收到本地盘符目录上报（OSC 7 或 OSC 9;9）后，新分屏和相对路径预览使用该目录。未收到上报时使用会话启动目录。内置 sh 的默认提示符包含目录上报。
- 单击分屏或用方向快捷键切换焦点。只有一个分屏时，放大按钮切换整个终端的最大化状态。多个分屏时，放大按钮只作用于当前分屏，上下箭头切换整个终端。
- 最大化时收起编辑区和侧栏，终端标签与操作并入顶栏，保留底部状态栏。还原后继续使用原会话和预览。拖动底部终端的上沿或标签栏空白处可调整高度。普通布局下侧栏折叠后，可从窗口左侧向右拖出。
- 双击标签重命名，清空名称恢复自动标题。关闭分屏只结束一个会话。点击标签上的关闭按钮或用鼠标中键点击标签，会关闭该标签的全部分屏。检测到子任务时先确认。
- 从项目树拖动文件或文件夹，或从资源管理器拖入多个路径，可将按目标 Shell 转义后的路径插入指定分屏。松手不会执行命令。

**终端侧边预览**

单击终端输出中可识别的本地 Markdown 或图片路径，或选择「终端」里的「侧边打开 Markdown 或图片…」。含空格的路径请用引号包裹。预览在右侧独立打开，可拖动分隔线调整宽度。Markdown 以只读方式加载磁盘内容（上限 4 MiB），可切换源码或重新载入。终端内的鼠标跟踪程序运行时，请使用菜单打开预览。

## 编辑与文档预览

- **文本编辑与大文件**：小于或等于 2 MiB 的 UTF-8 文本文件直接打开；超过 2 MiB 的文本文件在后台线程解码并构建 `Rope`，加载期间窗口保持响应。实际可编辑与搜索的规模取决于可用内存。
- **自动保存与冲突保护**：停止输入约 1 秒后在后台校验磁盘文件指纹并写回（遇到杀毒软件临时句柄占用时做短延时重试）。检测到外部修改冲突时暂停自动覆盖，在界面提供重载磁盘内容或用当前缓冲覆盖的显式选项。
- **文档与媒体预览**：
  - **图片**：由 GPUI 原生解码、缩放与滚动，不启动 WebView2。
  - **Markdown**：支持源码与可编辑预览切换（ProseMirror + markdown-it），修改后同步回缓冲并自动保存。
  - **HTML**：支持源码、静态预览（禁用脚本）与交互预览（启用隔离 CSP）切换。
  - **DOCX / PPTX**：通过 `rio-local` 协议加载文档并复用 `OfficeEditor` 编辑正文，首次写回前在 `.rain-backups` 生成备份。
  - **XLSX**：离线只读表格预览。
  - **PDF 与视频**：通过按需 WebView2 查看 PDF；视频通过 `rio-local` 的 HTTP `Range 206`（2 MiB 分片）按需读取，支持拖动进度条。

## 常用快捷键

| 操作 | 快捷键 |
|---|---|
| 快速打开项目文件（模糊匹配） | `Ctrl+P`（终端聚焦时可用 `Ctrl+Shift+P`） |
| 打开文件夹 / 在新窗口打开项目 / 打开单个文件 | `Ctrl+O` / `Ctrl+N` / `Ctrl+Shift+O` |
| 跳转到行（支持 `行` 或 `行:列`） | `Ctrl+G` |
| 当前文件查找 / 替换 / 下一个 / 上一个 | `Ctrl+F` / `Ctrl+H`（或 `Ctrl+R`）/ `F3` / `Shift+F3` |
| 项目内查找 / 替换 | `Ctrl+Shift+F`（或 `Alt+F`）/ `Ctrl+Shift+H`（或 `Alt+R`） |
| 保存 / 关闭标签 / 切换标签 | `Ctrl+S` / `Ctrl+W` / `Ctrl+Tab`、`Ctrl+Shift+Tab` |
| 切换源码与预览 | `Ctrl+Shift+V` |
| 显示或隐藏侧边栏 / 显示或隐藏终端 / 最大化终端 | `Ctrl+B` / `Ctrl+J` / `Ctrl+Shift+J` |
| 在终端与编辑区之间切换焦点 | `` Ctrl+` `` |
| 新建终端标签 / 关闭当前分屏 | `Ctrl+T` / `Ctrl+Shift+W` |
| 向右分屏 / 向下分屏 | `Ctrl+Shift+D` / `Ctrl+Shift+E` |
| 切换分屏 / 放大或还原 | `Ctrl+Alt+方向键` / `Ctrl+Shift+Enter` |
| 侧边打开 Markdown 或图片 / 关闭侧边预览 | `Ctrl+Alt+O` / `Ctrl+Shift+B` |
| 终端侧边预览切换 Markdown 源码 / 重新载入 | `Ctrl+Alt+V` / `Ctrl+Alt+R` |
| 终端复制 / 粘贴（粘贴目录树复制的路径时按当前 Shell 转义） | `Ctrl+Shift+C` / `Ctrl+V` |

焦点在终端时，常规控制组合键（`Ctrl+C`、`Ctrl+D`、`Ctrl+P`、`Ctrl+R`、`Ctrl+L`、`Ctrl+A/E/U/K/W/Z` 等）直接送达终端会话，不被工作区快捷键拦截。

## 实测性能与边界

以下为早期版本数据，不代表 0.2.0-rc.1 的实机表现。测试在 **Windows 11 24H2 ARM64 虚拟机**（Release 构建，打开包含代码、文档与媒体的示例项目）下测得：

| 指标 | 测量结果 | 测量条件与说明 |
|---|---|---|
| 发布包大小（ZIP / 解压后） | ARM64：5.82 MiB / 27.22 MiB<br>x64：6.11 MiB / 28.00 MiB | Release 构建（`opt-level = "s"`、Fat LTO、原生 WinHTTP），含 `Rio.exe`、离线编辑脚本、全量许可文件与 `busybox.exe` |
| 常驻工作集内存 | 约 60–64 MB（私有内存约 37–40 MB） | 打开单个项目目录树、代码编辑器与 1 个活动内置终端，未打开 WebView2 文档预览 |
| 关闭窗口耗时 | 约 22–30 ms | 含落盘未保存修改、通过 Job Object 回收活动终端与停止目录监听 |
| 退出后残留子进程 | 0 | 关闭窗口后检查进程列表无残留 `Rio.exe` 或 `busybox.exe` |

**已知限制**：

- 仅支持 64 位 Windows 11（ARM64 与 x64），不支持 Windows 10 及更早版本。
- 旧版二进制 Office 格式（`.doc`、`.ppt`、`.xls`）不支持内置预览，交由系统默认应用打开。
- 文档预览依赖 Windows 11 预装的 WebView2 Runtime；若系统移除了 WebView2，源码编辑、搜索、Git 与终端仍可正常使用。

## 构建与打包

所有命令均在仓库根目录执行，构建与测试分离，打包产物输出至 `dist/Windows/`：

```sh
# 1. 运行格式检查、Clippy 静态检查、跨平台核心单元测试与编译检查（等价于 ./test.sh rio）
zsh windows/scripts/check.sh

# 2. 在 macOS 上交叉编译并打包 Windows 11 发布包（ARM64 或 x64）
zsh windows/scripts/build-cross.sh arm64
zsh windows/scripts/build-cross.sh x64
# 同时打两个包时，直接运行 zsh windows/scripts/build-cross.sh all
```

在 **Windows 11 本机**（已安装 Rust stable MSVC 工具链与 Visual Studio C++ 生成工具）可直接运行原生打包脚本：

```powershell
.\windows\scripts\build-win.ps1 -Arch arm64
.\windows\scripts\build-win.ps1 -Arch x64
```

**macOS 交叉编译准备**：安装 Rust stable 工具链、`llvm`、`cargo-xwin`，并通过 `rustup target add aarch64-pc-windows-msvc x86_64-pc-windows-msvc` 添加编译目标。确保构建时能在 `PATH` 中找到 `llvm-rc`，GPUI 的窗口清单与 Rio 的应用图标都需要资源编译器。

[windows/packaging/shaders/](../windows/packaging/shaders) 已包含 Direct3D 11 预编译着色器（`.cso`），[windows/packaging/tools/](../windows/packaging/tools) 已包含 ARM64 与 x64 的 `busybox.exe`。打包脚本会自动组装 `Rio.exe`、编辑器脚本、内置工具及开源许可声明（详见 [windows/packaging/THIRD-PARTY-LICENSES.md](../windows/packaging/THIRD-PARTY-LICENSES.md)），生成 `dist/Windows/Rio-Windows-<arch>.zip`。

通过 SSH 连接 Windows 11 虚拟机执行远程测试与桌面会话冒烟验证的方法见 [测试指南 · Windows 11 虚拟机验证](Testing.md#windows-11-虚拟机验证)。
