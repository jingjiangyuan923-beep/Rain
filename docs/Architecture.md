# 开发指南

[项目首页](../README.md) · [Rain 使用指南](Rain.md) · [Line 使用指南](Line.md) · [Rio（Windows 11 版）](Rain-Windows.md) · [测试指南](Testing.md) · [贡献指南](../CONTRIBUTING.md)

本文介绍 macOS 端 Rain 与 Line 的安装、构建、架构和发布流程。两款应用共用一个 SwiftPM 工程：共享代码在 [AppCore](../Sources/AppCore)，Rain 的语法高亮与行号索引在独立库模块 [RainSyntax](../Sources/RainSyntax)，Rain 的非界面领域模型（文档持久化、Git 状态与仓库跟踪、项目文件与搜索、布局几何）封装在 [RainKit](../Sources/RainKit)。Windows 11 端的 Rio 是 [windows/](../windows/) 下独立的 Rust 工程，见 [Rio 指南与架构](Rain-Windows.md)。目录职责与模块边界的硬性规则见 [AGENTS.md 仓库地图](../AGENTS.md#仓库地图)。

[安装说明](#安装说明) · [构建与测试](#构建与测试) · [实现语言](#实现语言) · [模块依赖](#模块依赖) · [关键操作如何执行](#关键操作如何执行) · [资源维护](#资源维护) · [打包与发布](#打包与发布)

## 安装说明

发布包适用于搭载 Apple 芯片、运行 macOS 14 或更高版本的 Mac。Rain 和 Line 可以单独安装。

1. 从[项目首页](../README.md)顶部按钮或 [GitHub Releases](https://github.com/jingjiangyuan923/Rain/releases) 直接下载所需的 `Rain.zip` 或 `Line.zip`。GitHub 自动附带的 Source code 压缩包只含源码。
2. 如需校验，在下载目录运行 `shasum -a 256 Rain.zip`（或 `Line.zip`），将输出与对应版本发布说明中的 SHA-256 值比较。不一致时请停止安装并重新下载。
3. 解压后将 `.app` 拖入「应用程序」目录。发布包使用本机临时签名（ad hoc），未经 Apple 公证。若 macOS 阻止首次打开，请先确认下载来源，再参阅 [Apple 的说明](https://support.apple.com/zh-cn/guide/mac-help/mh40616/mac)。

文档预览和编辑使用系统框架及随应用打包的离线脚本，无需安装 Office、LibreOffice、WPS 或 Node.js。终端中运行的开发工具由本机提供。

## 构建与测试

以下命令均在仓库根目录（包含 [Package.swift](../Package.swift) 的目录）运行。

**准备环境**　需要 Apple 芯片 Mac、macOS 14+、Git、macOS SDK 和 **Swift 6.2 或更高版本**（随 Xcode 26 提供，见 [Swift 安装说明](https://www.swift.org/install/macos/)）。SwiftPM 首次构建时会联网获取 [Package.resolved](../Package.resolved) 锁定的依赖。

```sh
swift --version
xcrun --sdk macosx --show-sdk-path
```

**只编译代码**　`swift build -c release` 编译两个应用，也可用 `--product Rain` 或 `--product Line` 只编译其一；`swift build -c release --show-bin-path` 显示输出目录。直接运行 SwiftPM 生成的可执行文件会缺少打包阶段加入的语法高亮查询，日常试用请打包后运行。

**打包应用**　[build.sh](../build.sh) 必须指定 `rain` 或 `line`，两款应用分别构建和打包。脚本按 `Resources/<应用>/Info.plist` 中的当前版本打包，**不修改仓库中的任何文件**；只有加 `--bump` 时才推进版本号，见[打包与发布](#打包与发布)。

| 应用 | 打包 | 轻量测试 | `dist/Release/` 下的产物 |
|---|---|---|---|
| Rain | `./build.sh rain` | `./test.sh rain` | `Rain.app`、`Rain.zip` |
| Line | `./build.sh line` | `./test.sh line` | `Line.app`、`Line.zip` |

**运行测试**　[test.sh](../test.sh) 是唯一的检查入口，`./test.sh rain` 与 `./test.sh line` 分别运行对应应用及共享 AppCore 的 Swift Testing 测试。打包不会运行测试，测试也不会打包或改版本。测试策略、各目标覆盖范围和发布前人工验收清单见 [测试指南](Testing.md)。

Rio 的构建与检查见 [Rio 构建与打包](Rain-Windows.md#构建与打包)。

**常见问题**

| 现象 | 检查方法 |
|---|---|
| 提示 Swift tools version 过低或找不到 macOS SDK | 运行 `swift --version` 和 `xcrun --sdk macosx --show-sdk-path` 确认当前工具链；`xcode-select -p` 查看当前开发者目录 |
| 首次构建停在下载依赖或报错 | 单独运行 `swift package resolve`，根据报错检查网络和依赖仓库的访问权限 |
| 编译成功但找不到 `.app`，或 Rain 没有语法高亮 | 用上表的打包命令生成应用，打开 `dist/Release/` 下的 `.app` |
| 修改编辑器脚本后应用仍显示旧内容 | 构建使用已生成的 JavaScript 文件。先按[资源维护](#编辑器和语法高亮)重新生成脚本，再打包 |

## 实现语言

| 语言或工具 | 使用范围 | 代码入口 |
|---|---|---|
| Swift | 两个应用的主体。AppCore、RainSyntax 与 RainKit 使用 Swift 6 语言模式与严格并发检查；AppKit 管理窗口、菜单和文本控件，Foundation 处理数据与文件，Swift Concurrency、Dispatch 与 OperationQueue 执行后台任务 | [AppCore](../Sources/AppCore)、[RainSyntax](../Sources/RainSyntax)、[RainKit](../Sources/RainKit)、[Rain](../Sources/Rain)、[Line](../Sources/Line) |
| C | Tree-sitter 及各语言解析器由 SwiftPM 从源码编译，RainSyntax 通过 C 接口调用 | [TreeSyntax.swift](../Sources/RainSyntax/TreeSyntax.swift) |
| Tree-sitter 查询（`.scm`） | 从语法树提取关键字、字符串、注释等高亮范围，颜色映射由 Swift 完成 | [HighlightQuery.swift](../Sources/RainSyntax/HighlightQuery.swift) |
| JavaScript、HTML、CSS | 文档编辑和预览。Rain 的编辑组件运行在 WebKit 中；终端侧栏在 JavaScriptCore 中把 Markdown 转为 HTML，再用 WebKit 展示 | [Markdown 编辑器](../MarkdownEditor/editor.js)、[Office 编辑器](../OfficeEditor/main.js)、[终端预览脚本](../Sources/AppCore/Assets/Markdown/render.js) |
| zsh、Swift 脚本、Python | 构建、打包、图标、资源整理和文档检查 | [build.sh](../build.sh)、[test.sh](../test.sh)、[scripts](../scripts) |

Rain 可以高亮 Python、Rust、Go 等语言，但构建 Rain 不需要安装这些语言的工具链。支持的扩展名及语法映射见 [Grammar.swift](../Sources/RainSyntax/Grammar.swift)。

## 模块依赖

箭头从使用方指向依赖。两个应用各有独立入口；AppCore 不引用任何应用的类型；RainSyntax 封装 Tree-sitter 解析器、查询与文本索引；RainKit 承载 Rain 的非界面领域逻辑，与 AppKit 视图层隔离，可直接单测。

```mermaid
flowchart TD
    Rain["Rain · 项目编辑器"] --> Kit["RainKit · 领域模型与布局"]
    Rain --> Core["AppCore · 共享模块"]
    Rain --> SyntaxLib["RainSyntax · 语法与行索引"]
    Kit --> Core
    Kit --> SyntaxLib
    Line["Line · 分屏终端"] --> Core
    SyntaxLib --> Core
    SyntaxLib --> TS["Tree-sitter 与语言解析器"]
    Rain --> Term["SwiftTerm · 终端仿真"]
    Line --> Term
    Core --> Term
    Core --> Mac["AppKit / Foundation / WebKit"]
    Rain --> Docs["PDFKit / Quick Look / AVKit"]
    Line --> JS["JavaScriptCore"]
```

| 修改内容 | 从哪里开始 | 职责 |
|---|---|---|
| 应用启动、菜单和基础控件 | [AppCore/App](../Sources/AppCore/App)、[AppCore/UI](../Sources/AppCore/UI) | 共享应用启动（含提升文件描述符软上限 `RLIMIT_NOFILE`）、窗口级联、菜单过滤、编辑菜单、配色、弹窗和分割线控件。各应用声明自己的命令与快捷键 |
| 文件读取与监听 | [AppCore/IO](../Sources/AppCore/IO) | UTF-8 读取、格式判断（`FileFormats`）、SHA-256 指纹（`FileFingerprint`）和防抖的 kqueue 监听（`FileWatch`） |
| 微指标 | [AppCore/Stocks](../Sources/AppCore/Stocks) | 同一应用的所有窗口共用一次轮询和内存中的行情。Line 在终端区域右下角叠加浮层，Rain 在底栏显示。规则见 [Rain 微指标](Rain.md#微指标) |
| 终端基础设施 | [AppCore/Terminal](../Sources/AppCore/Terminal) | `TerminalHostWindow`、`ShellView`、登录 Shell 解析（`LoginShell`）、进程树清理（`ProcessTree`）、路径拖放转义（`FileDrop`）和自适应 Metal 渲染 |
| 语法高亮与文本索引 | [RainSyntax](../Sources/RainSyntax) | `Grammar`、`HighlightQuery`、`TreeSyntax`、`LineIndex` 与 `TextEdits` |
| Rain 领域模型与布局 | [RainKit](../Sources/RainKit) | 不依赖 AppKit 视图的纯领域层：文档内容载入与持久化（[Documents](../Sources/RainKit/Documents)）、带超时的 Git 状态与仓库生命周期（[Git](../Sources/RainKit/Git)）、项目文件规则（[Project](../Sources/RainKit/Project)）、并行搜索引擎（[Search](../Sources/RainKit/Search)）以及工作区与分屏几何计算（[Layout](../Sources/RainKit/Layout)） |
| Rain 窗口与工作区 | [Rain/Application](../Sources/Rain/Application) | 窗口接收命令，工作区调用 `RainKit` 布局几何并负责事件路由，`DocumentStore` 管理文档集合、标签与路径重定位 |
| Rain 界面 | [Rain/UI](../Sources/Rain/UI) | Rain 的配色与字号、标签栏、路径栏与保存提示 |
| Rain 文本编辑 | [Rain/Editor](../Sources/Rain/Editor) | `Document` 协调文本视图、行号槽与预览，并通过委托接入 `RainKit` 的 `DocumentPersistence`；`SyntaxCoordinator` 负责增量着色 |
| Rain 文件树与搜索界面 | [Rain/Project](../Sources/Rain/Project)、[Rain/Search](../Sources/Rain/Search) | 目录模型负责异步扫描与节点差异，资源管理器拆分为大纲视图（`Explorer.swift`）与菜单及文件操作（`ExplorerActions.swift`）；搜索视图展示 `RainKit` 的并行匹配结果并执行确认替换 |
| Rain 终端控制台 | [Rain/Terminal](../Sources/Rain/Terminal) | 复用 `RainKit` 的值类型 `ConsoleLayout` 管理标签和选择状态，每个标签由独立的画布管理分屏 |
| 终端分屏 | [Canvas](../Sources/AppCore/Terminal/Canvas.swift)、[TerminalWindow.swift](../Sources/Line/TerminalWindow.swift) | 布局树计算分屏尺寸和方向邻居，画布负责视图、焦点与拖动 |
| 文档预览 | [AppCore/Preview](../Sources/AppCore/Preview)、[Rain/Preview](../Sources/Rain/Preview) | 共享 `PreviewWebView`、受限的本地资源处理器与 HTML/CSP 构建；Rain 按格式分派渲染器，两款应用的终端侧栏负责只读预览与源码切换 |

## 关键操作如何执行

### 输入、着色与保存

1. `NSTextView` 接收输入，`NSTextStorage` 报告修改范围。[LineIndex](../Sources/RainSyntax/LineIndex.swift) 分块维护 UTF-16 行起点，[TextEdits](../Sources/RainSyntax/TextEdits.swift) 记录改动边界，供未保存状态判断和增量解析使用。
2. [SyntaxCoordinator](../Sources/Rain/Editor/SyntaxCoordinator.swift) 在后台串行队列调用 RainSyntax 解析。Tree-sitter 复用上次的语法树，只重新解析受影响的部分；跨行注释等改动可能扩大重绘范围。
3. 主线程只接受当前文档版本的解析结果，并在对应区间更新临时颜色属性。高亮上限见 [Rain 编辑与保存](Rain.md#编辑与保存)。
4. 停止输入约 1 秒、切换文件或在无冲突时按 ⌘S 保存，[DocumentPersistence](../Sources/RainKit/Documents/DocumentPersistence.swift) 都会通过 [BackgroundSave](../Sources/RainKit/Documents/BackgroundSave.swift) 在后台核对磁盘版本并写入，不阻塞主线程。写入期间继续编辑会保留新修改；检测到外部冲突时暂停覆盖；关闭、移动文件或退出前会等待进行中的写入结束。

### 文件变化、Git 和搜索

- 应用启动时在 [Desktop.swift](../Sources/AppCore/App/Desktop.swift) 中将进程文件描述符软上限（`RLIMIT_NOFILE`）提高到系统允许范围内的 8,192，避免展开大量目录时耗尽默认上限。[FileWatch](../Sources/AppCore/IO/FileWatch.swift) 监听打开的文件和已展开的目录。
- [GitTracker](../Sources/RainKit/Git/GitTracker.swift) 按仓库维护状态，用文件级 FSEvents 收集变化并通过 [GitCommand](../Sources/RainKit/Git/GitCommand.swift) 调用本机 `/usr/bin/git` 查询（禁用可选锁、hooks 与 fsmonitor，带 15 秒超时与 `SIGTERM` / `SIGKILL` 回收，防止卡死的子进程冻结刷新）：普通文件按路径增量刷新并更新祖先目录直方图，分支、索引、忽略规则和目录结构变化触发整仓刷新。项目外临时打开的文件关闭后，其所属仓库的 FSEvents 监听会被自动释放。
- [ProjectSearch](../Sources/RainKit/Search/ProjectSearch.swift) 分批并行扫描（最多 6 个工作线程），按目录遍历顺序合并结果。替换前按已展示的匹配范围和 [FileFingerprint](../Sources/AppCore/IO/FileFingerprint.swift) 核对，跳过未保存、有冲突或已变化的文件。限制见 [Rain 查找与替换](Rain.md#查找与替换)。

### 终端与渲染

[ShellView](../Sources/AppCore/Terminal/TerminalHostWindow.swift) 统一设置 PTY 环境、启动登录 Shell、读取本地工作目录与前台进程名，并向应用报告焦点变化和进程退出。环境保留 `TERM=xterm-256color` 与 `COLORTERM=truecolor`，清理从父进程继承的终端复用器变量，并将 `TERM_PROGRAM` 设为 `ghostty`，以便命令行程序启用 SwiftTerm 支持的 Kitty 图形协议。每屏 Kitty 图像缓存上限为 128 MiB，本地文件与共享内存传输保持禁用，以免 SSH 会话读取本机文件。

- **链接**：终端链接只在没有选区、没有拖动、未按住选择修饰键的单击时触发；未通过安全检查或不存在的目标会被忽略。
- **进程清理**：[ProcessTree](../Sources/AppCore/Terminal/ProcessTree.swift) 校验进程启动时间以防 PID 复用，依次发送 `SIGTERM`、`SIGHUP`，超时后发送 `SIGKILL`。
- **Shell**：[LoginShell](../Sources/AppCore/Terminal/LoginShell.swift) 统一从系统账户数据库与环境变量解析可执行的登录 Shell（回退 `/bin/zsh`）。Rain 的 [Console](../Sources/Rain/Terminal/Console.swift) 管理标签和终端侧边预览。每个标签与独立 Line 窗口都持有一个共享实现的 Canvas，由布局树管理各自的 [TerminalPane](../Sources/AppCore/Terminal/TerminalPane.swift)。最大化或还原只调整可用空间，标签、分屏树、预览和进程保持不变。
- **焦点**：[TerminalHostWindow](../Sources/AppCore/Terminal/TerminalHostWindow.swift) 在分发鼠标左键事件前把键盘焦点交给目标终端。窗口重新激活时，只在没有弹出表单、没有其他控件接收输入、目标终端仍可见时恢复焦点。
- **滚动**：用触控板或滚轮回看历史输出时，滚动距离为 SwiftTerm 默认值的 2 倍；使用备用屏幕或接管鼠标的程序保持原速。
- **路径拖放**：[FileDrop](../Sources/AppCore/Terminal/FileDrop.swift) 统一校验并转义路径，通过 SwiftTerm 的 `pasteText` 插入光标处。Rain 的目录树复制路径时，剪贴板附带路径标记，粘贴到终端时按同样规则转义。
- **渲染**：[TerminalRendering](../Sources/AppCore/Terminal/TerminalRendering.swift) 观察输出批次。可见终端持续高频输出时切换到 SwiftTerm 的 Metal 渲染，空闲约 12 秒后释放；初始化失败时保持常规渲染。

### 文档与脚本

Rain 和 Line 通过 SwiftPM 的 `Bundle.module` 读取随应用分发的资源。[PreviewWebView](../Sources/AppCore/Preview/PreviewWebView.swift) 使用非持久化的网站数据存储，默认禁用文档自带的脚本。[LocalAssetSchemeHandler](../Sources/AppCore/Preview/LocalAssetSchemeHandler.swift) 校验符号链接边界、扩展名白名单和文件大小上限，在后台线程加载本地资源。Rain 的编辑脚本注入 WebKit 的隔离环境运行。

| 功能 | 实现及资源 |
|---|---|
| Rain Markdown | [MarkdownPreview](../Sources/Rain/Preview/MarkdownPreview.swift) 用 ProseMirror 与 markdown-it 实现可编辑预览，通过脚本消息把修改传回 Swift。资源位于 [Assets/Markdown](../Sources/Rain/Assets/Markdown) |
| Rain Office | [OfficePreview](../Sources/Rain/Preview/OfficePreview.swift) 协调 Quick Look 静态预览与 DOCX/PPTX 正文编辑，后者用 fflate 读写压缩包，并负责备份、冲突检查和保存。资源位于 [Assets/Office](../Sources/Rain/Assets/Office) |
| Rain HTML | 按 256 KiB 分块向 WebKit 发送内容。只有用户选择交互预览时才为当前页面启用内嵌脚本，此模式不注册本地资源读取器或原生脚本桥，并用内容安全策略限制外部资源。用法见 [Rain 文档预览](Rain.md#文档预览) |
| Rain 视频、PDF 与图片 | 视频交给 AVPlayer；PDF 使用 PDFKit；图片在后台解码，长边最多 4,096 像素 |
| 终端 Markdown 预览 | [MarkdownRenderer](../Sources/AppCore/Preview/MarkdownRenderer.swift) 在 JavaScriptCore 中调用本地 markdown-it，[PreviewSidebar](../Sources/AppCore/Preview/PreviewSidebar.swift) 展示只读预览、源码或图片。资源位于 [Assets/Markdown](../Sources/AppCore/Assets/Markdown) |

## 资源维护

### 编辑器和语法高亮

`Sources/*/Assets/` 下的脚本是生成产物，禁止手改。修改 [MarkdownEditor](../MarkdownEditor) 或 [OfficeEditor](../OfficeEditor) 的源码后，在对应目录依次执行下表命令（需要 Node.js），然后一并提交源码、生成的脚本和许可文件。Rio 打包时复用同一份产物，修改后需同时考虑两端。

| 源码目录 | 依次执行 | 输出目录 |
|---|---|---|
| [MarkdownEditor](../MarkdownEditor) | `npm ci` → `npm run build` → `node notices.mjs` | [Rain Markdown](../Sources/Rain/Assets/Markdown) |
| [OfficeEditor](../OfficeEditor) | `npm ci` → `npm run build` | [Rain Office](../Sources/Rain/Assets/Office) |

新增高亮语言时，同步更新 [Package.swift](../Package.swift) 的依赖、[Grammar.swift](../Sources/RainSyntax/Grammar.swift) 的扩展名与查询映射、[syntax-resources.sh](../scripts/syntax-resources.sh) 和 [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md)。打包时查询文件和许可写入 Rain 的 `Contents/Resources/NativeSyntax/`。新增任何第三方依赖前须先在 Issue 中讨论。

### 应用图标

[Icon.swift](../scripts/Icon.swift) 负责圆角、留白、描边、阴影和多尺寸输出。构建脚本优先使用 [Resources](../Resources) 中已有的同名 `.icns` 文件。

**Rain**　修改 [RainIcon.jpg](../Resources/Rain/RainIcon.jpg) 后重新生成 [Rain.icns](../Resources/Rain/Rain.icns)：

```sh
swift scripts/Icon.swift Rain .build/Rain.iconset
iconutil -c icns .build/Rain.iconset -o Resources/Rain/Rain.icns
# 安装了 pngquant 时可选
swift scripts/CompactIcon.swift Resources/Rain/Rain.icns
```

**Line**　打包时从 [LineIcon.png](../Resources/Line/LineIcon.png) 生成 `Line.icns`。安装了 `pngquant` 时，[CompactIcon.swift](../scripts/CompactIcon.swift) 尝试压缩 128 像素及以上的图标，只有质量达标且文件变小时才采用。原画由图像生成模型绘制。

<details>
<summary>Line 图标生成提示词</summary>

参考 Rain 图标的黑色毛笔笔触、飞白和宣纸纹理，创作同系列方形图标原画。浅水墨灰、略带青色的细腻纤维宣纸铺满画布。正中用浓黑墨一气呵成地写出英文“Line”，大写 L、小写 ine，L 饱满有力，竖画高挑，底部长横顺势向右舒展，i 的墨点清晰。四个字母组成紧凑、厚重、自然略向右倾的手写字标，缩小后依然清晰。字标约占画布宽度 84%，高度 67%，四周留白，笔锋完整。仅此一个字标。正方形平面原画，四个直角，满版纸底。不要 R、其他文字、印章、边框、圆角、阴影、终端符号或样机。

</details>

## 打包与发布

### build.sh 做了什么

1. 以 `swift build -c release --arch arm64 --product <Rain|Line>` 编译所选应用。同一时间只允许一个打包进程（`dist/.pack.lock`）。
2. 在 `dist/Release/` 下的临时暂存目录中组装 `.app`：只对应用包内的可执行副本移除符号，SwiftPM 构建目录保留调试符号；加入 Info.plist、图标、共享终端资源包 `RainIDE_AppCore.bundle` 以及 `LICENSE.txt`、`THIRD_PARTY_NOTICES.md` 和 `SwiftTerm-LICENSE.txt`，Rain 另加入编辑器资源包 `RainIDE_Rain.bundle`、语法高亮查询与许可。
3. 校验 Info.plist，进行本机临时签名并验证签名，生成独立的 `.zip`。当前构建未做 Apple 公证。
4. [publish.sh](../scripts/publish.sh) 用同一磁盘内的重命名把新产物换入 `dist/Release/`。任一步骤失败时恢复原有产物（以及 `--bump` 时的 Info.plist），只替换所选应用的产物。

### 版本号

[Rain](../Resources/Rain/Info.plist) 与 [Line](../Resources/Line/Info.plist) 的 `Info.plist` 记录各自的**当前版本**。

| 命令 | 应用包内的版本 | 是否修改 `Resources/<应用>/Info.plist` |
|---|---|---|
| `./build.sh rain` | 当前版本 | 否 |
| `./build.sh rain --bump` | 下一个版本 | 打包与替换全部成功后写回；失败时保持原样 |

[next-version.sh](../scripts/next-version.sh) 计算下一个版本：`CFBundleShortVersionString` 按十进制逢十进一，后两段取 `0`–`9`（`1.2.9` → `1.3.0`，`1.9.9` → `2.0.0`）；`CFBundleVersion` 构建号加一。打包期间若 Info.plist 被其他进程修改，`--bump` 会取消发布并回滚。

两款应用共用[「关于」窗口](../Sources/AppCore/App/AboutPanel.swift)，图标、名称和版本号取自当前应用包。

### 发布步骤

1. 确认 `./test.sh all` 通过，并在真实设备上完成 [发布前人工验收清单](Testing.md#发布前人工验收清单)。
2. 运行 `./build.sh rain --bump` 和/或 `./build.sh line --bump`，提交更新后的 Info.plist。
3. 计算各独立发布包的 SHA-256 校验值：

   ```sh
   shasum -a 256 dist/Release/Rain.zip dist/Release/Line.zip
   ```

4. 创建 GitHub Release，上传 `Rain.zip`、`Line.zip`（若同版包含 Rio，一并上传 `Rio-Windows-arm64.zip`、`Rio-Windows-x64.zip` 及对应的 BusyBox 源码包），在发布说明中写明各应用版本号、构建号与 SHA-256。

Rio 的打包流程见 [Rio 构建与打包](Rain-Windows.md#构建与打包)。

### 持续集成

[ci.yml](../.github/workflows/ci.yml) 在推送到 `main` 和每个 Pull Request 上运行与本地相同的 `./test.sh` 入口：macOS runner 上编译并测试 Rain 与 Line、运行 Rio 的检查，Windows runner 上编译 Rio，Ubuntu runner 上检查文档链接。CI 不打包、不推进版本、不运行实机测试。
