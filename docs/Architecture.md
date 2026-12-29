# RainIDE 技术架构与开发指南

[项目首页](../README.md) · [Rain 使用指南](Rain.md) · [Line 使用指南](Line.md) · [Rio（Windows 11 版）](Rain-Windows.md)

macOS 端的 Rain 和 Line 共用一个 SwiftPM 工程和 AppCore，分别管理窗口、终端会话和偏好设置；Rain 的 Tree-sitter 语法高亮与行号索引封装在独立库模块 RainSyntax 中。Windows 11 端的 **Rio** 为独立 Rust + GPUI 工程，收口在仓库 [windows/](../windows/) 目录，详见 [Rio 指南与架构](Rain-Windows.md)。

[安装说明](#安装说明) · [构建与测试](#构建与测试) · [实现语言](#实现语言) · [模块依赖](#模块依赖) · [关键操作如何执行](#关键操作如何执行) · [资源维护](#资源维护) · [打包与发布](#打包与发布)

## 安装说明

发布包适用于搭载 Apple 芯片、运行 macOS 14 或更高版本的 Mac。Rain 和 Line 可以单独安装。

1. 从[首页下载区](../README.md#下载与安装)下载包含两款应用的 `Rain-Line.zip`。GitHub 自动提供的 Source code 压缩包仅含源码。
2. 如需校验，请在下载目录中运行 `shasum -a 256 Rain-Line.zip`，将输出与[对应版本发布说明](https://github.com/jingjiangyuan923/Rain/releases)中的 SHA-256 校验值比较。若不一致，请停止安装并重新下载。
3. 解压 ZIP，将所需的 `.app` 拖入「应用程序」目录。当前发布包使用本机临时签名，未经 Apple 公证。若 macOS 阻止首次打开，请先确认下载来源，再参阅 [Apple 的说明](https://support.apple.com/zh-cn/guide/mac-help/mh40616/mac)。

文档预览和编辑使用系统框架及随应用打包的离线组件，无需安装 Office、LibreOffice、WPS 或 Node.js。终端中运行的开发工具由本机提供。

## 构建与测试

首次构建可按[首页的步骤](../README.md#从源码构建)检查开发环境、克隆仓库并启动应用。以下命令均在包含 [Package.swift](../Package.swift) 的仓库根目录运行。工程使用 Swift 5 语言模式，解析工程清单仍需要 **Swift 6.2 或更高版本**。SwiftPM 首次构建时联网获取 [Package.resolved](../Package.resolved) 锁定的依赖。

**仅编译代码**　运行 `swift build -c release` 编译两个目标，或指定 `swift build -c release --product Rain`、`swift build -c release --product Line`。用 `swift build -c release --show-bin-path` 查看输出目录。单独编译 Line 时，SwiftPM 仍可能解析整个工程的依赖，Line 目标只链接自身所需的库。

**构建可安装的应用**　[构建脚本](../build.sh) 必须通过参数明确指定 `rain` 或 `line`（取消 `all` 合并模式，两款应用始终分别构建和打包）。脚本以 `swift build -c release --arch arm64 --product <Rain|Line>` 编译，再把可执行文件、图标、资源包和许可组装为 `.app`。Rain 的 Tree-sitter 高亮查询也在这一步放入应用包。打包成功后仅回写所选应用的 `Resources/<应用名>/Info.plist`。版本规则和签名流程见[打包与发布](#打包与发布)。

**独立运行测试**　[测试脚本](../test.sh) 同样必须明确传入 `rain` 或 `line`，分别调用 `swift test -c release` 运行对应目标及共享的 `AppCoreTests`。构建脚本不会自动运行测试，仅编译或运行测试不会生成安装包或更新版本号。

| 目标 | 构建并打包 | 轻量测试 | `dist/Release/` 下的产物 |
|---|---|---|---|
| Rain（macOS） | `./build.sh rain` | `./test.sh rain` | `Rain.app`、`Rain.zip` |
| Line（macOS） | `./build.sh line` | `./test.sh line` | `Line.app`、`Line.zip` |

Windows 11 端（Rio）的构建、交叉打包与核心单测命令请参见 [Rio 构建与打包](Rain-Windows.md#构建与打包)。

**常见问题**

| 现象 | 检查方法 |
|---|---|
| 提示 Swift tools version 过低或找不到 macOS SDK | 运行 `swift --version` 和 `xcrun --sdk macosx --show-sdk-path`，确认终端正在使用的工具链和 SDK。可用 `xcode-select -p` 查看当前开发者目录 |
| 首次构建停在下载依赖或报错 | 在仓库根目录单独运行 `swift package resolve`，根据报错检查对应依赖仓库的网络连接和访问权限 |
| 编译成功但找不到 `.app` 或 Rain 没有语法高亮 | 运行上表对应的打包命令，打开 `dist/Release/` 下的应用。直接运行 SwiftPM 生成的可执行文件会缺少打包阶段加入的高亮查询 |
| 修改编辑器脚本后应用仍显示旧内容 | 常规构建使用已生成的 JavaScript 文件。先按[资源维护](#编辑器和语法高亮)重新生成对应脚本，再打包 Rain。只有重建这些脚本时才需要 Node.js |

**测试范围**　单独测试任一应用时也会运行 [AppCoreTests](../Tests/AppCoreTests)，检查终端焦点恢复、终端环境与图像协议配置、链接点击保护、路径转义、文件格式分类、本地资源路径校验和微指标数据解析。[RainSyntaxTests](../Tests/RainSyntaxTests) 检查语法映射、行号索引与文本改动跟踪。[RainTests](../Tests/RainTests) 检查侧边栏宽度、终端高度、终端路径拖放、编辑区文件拖放与目录树导入后的预览选择、标签复用与标记、预览策略与内存分块、控制台分屏状态机、Git 状态解析与增量合并以及项目文件名校验。[LineTests](../Tests/LineTests) 检查分屏布局、点击位置、方向切换、本地路径解析、菜单和字体样式。测试约定见 [AGENTS.md](../AGENTS.md)。

## 实现语言

| 语言或工具 | 使用范围 | 代码入口 |
|---|---|---|
| Swift | 两个应用的主体。AppKit 管理窗口、菜单和文本控件，Foundation 处理数据与文件，Dispatch 和 OperationQueue 执行后台任务 | [AppCore](../Sources/AppCore)、[RainSyntax](../Sources/RainSyntax)、[Rain](../Sources/Rain)、[Line](../Sources/Line) |
| C | RainSyntax 用 Swift 调用 Tree-sitter 的 C 接口。SwiftPM 从依赖源码编译解析器，生成语法树 | [TreeSyntax.swift](../Sources/RainSyntax/TreeSyntax.swift) |
| Tree-sitter 查询语言（`.scm`） | 描述如何从语法树提取关键字、字符串、注释等高亮范围，颜色映射由 Swift 完成 | [HighlightQuery.swift](../Sources/RainSyntax/HighlightQuery.swift) |
| JavaScript、HTML、CSS | 文档编辑和预览。Rain 的编辑组件使用 WebKit，Line 用 JavaScriptCore 解析 Markdown，再用 WebKit 展示 | [Markdown 编辑器](../MarkdownEditor/editor.js)、[Office 编辑器](../OfficeEditor/main.js)、[Line 渲染脚本](../Sources/Line/Assets/Markdown/render.js) |
| zsh、Swift 脚本 | 选择构建目标、制作图标、整理资源、签名和发布 | [build.sh](../build.sh)、[scripts](../scripts) |

Rain 能高亮 Python、Rust 和 Go 源码，构建 Rain 本身无需安装 Python、Rust 或 Go 工具链。支持的扩展名及语法映射见 [Grammar](../Sources/RainSyntax/Grammar.swift)。

## 模块依赖

箭头从使用方指向依赖。两个应用各有独立入口，AppCore 不引用任何一个应用的窗口或工作区类型；RainSyntax 封装 Tree-sitter 解析器、查询与文本索引，与 Rain 的界面层隔离。

```mermaid
flowchart TD
    Rain["Rain · 项目编辑器"] --> Core["AppCore · 共享模块"]
    Rain --> SyntaxLib["RainSyntax · 语法与行索引"]
    Line["Line · 分屏终端"] --> Core
    SyntaxLib --> Core
    SyntaxLib --> TS["Tree-sitter 与语言解析器"]
    Rain --> Term["SwiftTerm · 终端仿真与伪终端"]
    Line --> Term
    Core --> Term
    Core --> Mac["AppKit / Foundation / WebKit"]
    Rain --> Docs["PDFKit / Core Graphics / Quick Look / AVKit"]
    Line --> JS["JavaScriptCore"]
```

| 修改内容 | 从哪里开始 | 职责边界 |
|---|---|---|
| 两个应用的启动、菜单和基础控件 | [AppCore/App](../Sources/AppCore/App)、[AppCore/UI](../Sources/AppCore/UI) | 共享应用启动、窗口级联、菜单过滤、编辑菜单、配色、弹窗和分割线控件。各应用声明自己的命令与快捷键 |
| 通用文件与监听能力 | [AppCore/IO](../Sources/AppCore/IO) | 共享 UTF-8 读取、统一格式判断（`FileFormats`）、SHA-256 指纹（`FileFingerprint`）和防抖 kqueue 监听（`FileWatch`） |
| 微指标 | [StockQuote.swift](../Sources/AppCore/Stocks/StockQuote.swift)、[StockStrip.swift](../Sources/AppCore/Stocks/StockStrip.swift) | 每个应用的所有窗口共用一次轮询和内存中的行情。Line 在[终端区域右下角](../Sources/Line/TerminalWindow.swift)叠加可穿透鼠标事件的浮层，Rain 在底栏布局。更新规则见[使用指南](Rain.md#微指标) |
| 终端基础设施 | [AppCore/Terminal](../Sources/AppCore/Terminal) | 共享 `TerminalHostWindow`、`ShellView`、进程树与安全终止（`ProcessTree`）、路径拖放转义（`FileDrop`）和自适应 Metal 渲染 |
| 语法高亮与文本索引 | [RainSyntax](../Sources/RainSyntax) | 独立库模块，维护 `Grammar`、`HighlightQuery`、`TreeSyntax`、`LineIndex` 与 `TextEdits` |
| Rain 窗口与工作区 | [RainWindow.swift](../Sources/Rain/Application/RainWindow.swift)、[Workspace.swift](../Sources/Rain/Application/Workspace.swift)、[WorkspaceLayout.swift](../Sources/Rain/Application/WorkspaceLayout.swift)、[DocumentStore.swift](../Sources/Rain/Application/DocumentStore.swift) | 窗口接收命令，工作区负责布局与事件路由，`DocumentStore` 管理文档集合、标签与路径重定位 |
| Rain 界面 | [Chrome.swift](../Sources/Rain/UI/Chrome.swift)、[Tabs.swift](../Sources/Rain/UI/Tabs.swift)、[PathBar.swift](../Sources/Rain/UI/PathBar.swift) | Rain 独立定义配色与字号。文档和终端各自提供标签状态，`Strip` 复用标签按钮，`PathBar` 分开布局文件路径和保存提示 |
| Rain 文本编辑 | [Document.swift](../Sources/Rain/Editor/Document.swift)、[DocumentPersistence.swift](../Sources/Rain/Editor/DocumentPersistence.swift)、[SyntaxCoordinator.swift](../Sources/Rain/Editor/SyntaxCoordinator.swift) | 文档协调文本视图、行号槽与预览；持久化模块管理自动保存、后台写入与磁盘冲突；语法协调器管理增量着色 |
| Rain 文件树、Git、搜索 | [DirectoryTreeModel.swift](../Sources/Rain/Project/DirectoryTreeModel.swift)、[Explorer.swift](../Sources/Rain/Project/Explorer.swift)、[Git.swift](../Sources/Rain/Project/Git.swift)、[Search](../Sources/Rain/Search) | 目录模型负责异步扫描与节点差异，资源管理器负责树视图交互；Git 按仓库维护状态；搜索引擎负责匹配与替换 |
| Rain 终端控制台 | [Console.swift](../Sources/Rain/Terminal/Console.swift)、[ConsoleLayout.swift](../Sources/Rain/Terminal/ConsoleLayout.swift)、[Shell.swift](../Sources/Rain/Terminal/Shell.swift) | 纯值类型 `ConsoleLayout` 管理标签与左右分屏状态，控制台视图负责界面与内联重命名 |
| Line 窗口和分屏 | [TerminalWindow.swift](../Sources/Line/TerminalWindow.swift)、[PaneLayout.swift](../Sources/Line/Terminal/PaneLayout.swift)、[Canvas.swift](../Sources/Line/Terminal/Canvas.swift) | 布局树计算分屏尺寸和方向邻居，画布负责视图、焦点与拖动 |
| 文档预览 | [AppCore/Preview](../Sources/AppCore/Preview)、[Rain 预览](../Sources/Rain/Preview)、[Line 预览](../Sources/Line/Preview) | 共享 `PreviewWebView`、受限本地资源处理器（`LocalAssetSchemeHandler`）与 HTML/CSP 构建器。Rain 通过 `PreviewRenderer` 协议分派各格式渲染器，Line 侧栏负责只读预览与源码切换 |

## 关键操作如何执行

### 输入、着色与保存

1. AppKit 的 `NSTextView` 接收输入，`NSTextStorage` 报告修改范围。[LineIndex](../Sources/RainSyntax/LineIndex.swift) 按块维护 UTF-16 行起点，[TextEdits](../Sources/RainSyntax/TextEdits.swift) 记录改动边界，供未保存状态判断和增量解析使用。
2. [SyntaxCoordinator](../Sources/Rain/Editor/SyntaxCoordinator.swift) 调用 [RainSyntax](../Sources/RainSyntax/TreeSyntax.swift) 在后台串行队列执行解析。Tree-sitter 复用上次已着色的语法树，合并文本改动和语法结构变化。跨行注释等改动可能扩大重绘范围。
3. 主线程只接受当前文档版本的解析结果，并在对应区间更新临时颜色属性。大文件按需排版。文本加载方式和高亮上限见 [Rain 编辑与保存](Rain.md#编辑与保存)。
4. 停止输入约一秒或切换文件时，[DocumentPersistence](../Sources/Rain/Editor/DocumentPersistence.swift) 通过 [BackgroundSave](../Sources/Rain/Editor/BackgroundSave.swift) 在后台核对磁盘版本并写入文本。写入期间继续编辑会保留新修改。检测到外部冲突时暂停覆盖，手动保存、关闭或移动文件前会等待进行中的写入结束。

### 文件变化、Git 和搜索

- [FileWatch](../Sources/AppCore/IO/FileWatch.swift) 监听打开的文件和已展开的目录。[GitTracker](../Sources/Rain/Project/Git.swift) 按仓库维护状态，使用文件级 FSEvents 收集变化，调用本机 `/usr/bin/git` 查询。普通文件按路径增量刷新并更新父目录直方图，分支、索引、忽略规则和目录结构变化触发整仓刷新。
- [ProjectSearch](../Sources/Rain/Search/ProjectSearch.swift) 分批并行扫描，最多使用 6 个工作线程，按目录遍历顺序合并结果。[ProjectSearchView](../Sources/Rain/Search/ProjectSearchView.swift) 取消过期请求并分批展示。确认替换前后按已展示的匹配范围和 [FileFingerprint](../Sources/AppCore/IO/FileFingerprint.swift) 核对，跳过未保存、冲突或已变化的文件。文件大小和结果数量限制见 [Rain 查找与替换](Rain.md#查找与替换)。

### 终端与渲染

[ShellView](../Sources/AppCore/Terminal/TerminalHostWindow.swift) 统一设置 PTY 环境、启动登录 Shell，读取本地工作目录与前台进程名，向应用报告焦点变更和进程退出。环境保留 `TERM=xterm-256color` 与 `COLORTERM=truecolor`，清理父进程继承的终端或复用器变量，并将 `TERM_PROGRAM` 设为 `ghostty` 以匹配 SwiftTerm 的 Kitty 图形协议能力；同时将每屏 Kitty 图像缓存上限提高到 128 MiB（仍禁用本地文件/共享内存传输，保持 SSH 会话安全）。终端链接仅在无选区、无拖动且未按住选择修饰键的单击时触发，未通过安全检查或不存在的目标静默忽略，不弹出系统拦截提示。[ProcessReaper](../Sources/AppCore/Terminal/ProcessTree.swift) 统一管理子进程树清理（校验进程启动时间防 PID 复用，依次发送 `SIGTERM` / `SIGHUP` 并在超时后升级 `SIGKILL`）。Rain 的 [Console](../Sources/Rain/Terminal/Console.swift) 使用 `/bin/zsh`，由 [ConsoleLayout](../Sources/Rain/Terminal/ConsoleLayout.swift) 管理标签和左右分屏；Line 的 [TerminalPane](../Sources/Line/Terminal/TerminalPane.swift) 读取用户的登录 Shell，分屏各自拥有工作目录和前台进程。

[TerminalHostWindow](../Sources/AppCore/Terminal/TerminalHostWindow.swift) 在分发鼠标左键事件前将键盘焦点交给目标终端。Rain 从点击命中的子视图向上查找终端，覆盖 Metal 绘图区域。Line 按[分屏布局](../Sources/Line/Terminal/PaneLayout.swift)定位，包含分屏留白和放大区域。

窗口重新激活时，仅在没有弹出表单、没有其他控件接收输入且目标终端仍在本窗口可见时恢复焦点。Rain 只恢复切走前持有焦点的终端，Line 使用当前活动分屏。

用触控板或鼠标滚轮回看历史输出时，指针所在终端的滚动距离为默认值的 2 倍。使用备用屏幕或接管鼠标的程序保留原速。TerminalHostWindow 只在处理本次滚动事件期间调整 SwiftTerm 的滚动灵敏度。

[FileDrop](../Sources/AppCore/Terminal/FileDrop.swift) 统一校验并转义终端路径。Rain 的[目录树](../Sources/Rain/Project/Explorer.swift)在拖拽期间保留源路径，向访达仍提供文件副本。复制路径时，剪贴板保留原始文本并附带路径标记。[Shell](../Sources/Rain/Terminal/Shell.swift) 同时接收目录树拖放、访达或桌面的本地文件拖放以及带标记的粘贴，并通过 [ShellView](../Sources/AppCore/Terminal/TerminalHostWindow.swift) 使用 SwiftTerm 的 `pasteText` 插入路径并在需要时激活窗口，其余粘贴交给 SwiftTerm 默认处理。

[TerminalRendering](../Sources/AppCore/Terminal/TerminalRendering.swift) 观察输出批次。可见终端持续高频输出时尝试切换到 SwiftTerm 的 Metal 渲染路径，空闲约 12 秒后释放加速资源。初始化失败时保留常规渲染。

### 文档与脚本

Rain 和 Line 都通过 SwiftPM 的 `Bundle.module` 读取随应用分发的资源。[PreviewWebView](../Sources/AppCore/Preview/PreviewWebView.swift) 使用非持久化网站数据存储，默认禁用文档自带的页面脚本。[LocalAssetSchemeHandler](../Sources/AppCore/Preview/LocalAssetSchemeHandler.swift) 校验符号链接边界、扩展名白名单和配置的文件大小上限，在后台线程加载本地资源。Rain 将自己的编辑脚本注入 WebKit 的隔离环境。

[DocumentContent](../Sources/Rain/Editor/DocumentContent.swift) 先判断打开方式。HTML 和二进制文档直接交给对应渲染器。HTML 首次进入源码模式时再在后台读取 UTF-8 文本并构建行号索引。加载途中切换标签会取消待显示的源码。切换到其他文件时，Rain 暂停当前预览的媒体播放。

| 功能 | 实现及资源 |
|---|---|
| Rain Markdown | [MarkdownPreview](../Sources/Rain/Preview/MarkdownPreview.swift) 结合 ProseMirror 与 markdown-it 处理可编辑预览，通过 `rainChange` 消息把更改传回 Swift。打包资源位于 [Assets/Markdown](../Sources/Rain/Assets/Markdown) |
| Rain Office | [OfficePreview](../Sources/Rain/Preview/OfficePreview.swift) 协调 Quick Look 静态预览（[OfficeCopy](../Sources/Rain/Preview/OfficeCopy.swift)）与 DOCX/PPTX 正文编辑（[OfficeSession](../Sources/Rain/Preview/OfficeSession.swift)），后者使用 fflate 读写压缩包并负责备份、冲突检查和保存。打包资源位于 [Assets/Office](../Sources/Rain/Assets/Office) |
| Rain HTML | [HTMLPageHandler](../Sources/Rain/Preview/HTMLPageHandler.swift) 按 256 KiB 分块向 WebKit 发送文件或编辑缓冲区内容。[HTMLPreview](../Sources/Rain/Preview/HTMLPreview.swift) 仅在用户选择交互预览时为当前主页面启用内嵌脚本，此模式不注册本地资源读取器或原生脚本桥，内容安全策略限制外部资源。使用方式见 [Rain 文档预览](Rain.md#文档预览) |
| Rain 视频 | [VideoPreview](../Sources/Rain/Preview/VideoPreview.swift) 将本地文件 URL 交给 AVPlayer 和 AVPlayerView，解码和进度控制由系统处理 |
| Rain PDF 与图片 | [PDFPreview](../Sources/Rain/Preview/PDFPreview.swift) 使用 PDFKit 和 Core Graphics 处理页面显示与文本选择。[ImagePreview](../Sources/Rain/Preview/ImagePreview.swift) 负责图片后台解码、缩放与滚动 |
| Line Markdown | [MarkdownRenderer](../Sources/Line/Preview/MarkdownRenderer.swift) 在 JavaScriptCore 中调用本地 markdown-it 15.1.1，[PreviewSidebar](../Sources/Line/Preview/PreviewSidebar.swift) 展示只读预览、源码或图片。资源位于 [Assets/Markdown](../Sources/Line/Assets/Markdown) |

## 资源维护

### 编辑器和语法高亮

修改 Rain 的 JavaScript 源码后，在对应目录执行下表中的命令，再构建应用。将源码、生成的脚本和许可一起维护。

| 源码目录 | 依次执行 | 输出目录 |
|---|---|---|
| [MarkdownEditor](../MarkdownEditor) | `npm ci` → `npm run build` → `node notices.mjs` | [Rain Markdown](../Sources/Rain/Assets/Markdown) |
| [OfficeEditor](../OfficeEditor) | `npm ci` → `npm run build` | [Rain Office](../Sources/Rain/Assets/Office) |

新增高亮语言时，同步更新 [SwiftPM 依赖](../Package.swift)、[Grammar 的扩展名与查询映射](../Sources/RainSyntax/Grammar.swift) 和 [语法资源脚本](../scripts/syntax-resources.sh)。SwiftPM 编译 Tree-sitter 及各语言解析器，打包时将查询和许可写入 Rain 的 `Contents/Resources/NativeSyntax/`。

### 应用图标

[Icon.swift](../scripts/Icon.swift) 负责圆角、留白、描边、阴影和多尺寸输出。构建脚本优先使用 [Resources](../Resources) 中已有的同名 `.icns` 文件。

**Rain**　修改 [RainIcon.jpg](../Resources/Rain/RainIcon.jpg) 后，在仓库根目录重新生成 [Rain.icns](../Resources/Rain/Rain.icns)。

```sh
swift scripts/Icon.swift Rain .build/Rain.iconset
iconutil -c icns .build/Rain.iconset -o Resources/Rain/Rain.icns
# 安装了 pngquant 时可选
swift scripts/CompactIcon.swift Resources/Rain/Rain.icns
```

**Line**　构建时从 [LineIcon.png](../Resources/Line/LineIcon.png) 生成 `Line.icns`。安装了 `pngquant` 时，[CompactIcon.swift](../scripts/CompactIcon.swift) 会尝试压缩 128 像素及以上的图标，只有质量达标且文件变小时才采用压缩结果。原画使用 imagegen 生成。

<details>
<summary>Line 图标生成提示词</summary>

参考 Rain 图标的黑色毛笔笔触、飞白和宣纸纹理，创作同系列方形图标原画。浅水墨灰、略带青色的细腻纤维宣纸铺满画布。正中用浓黑墨一气呵成地写出英文“Line”，大写 L、小写 ine，L 饱满有力，竖画高挑，底部长横顺势向右舒展，i 的墨点清晰。四个字母组成紧凑、厚重、自然略向右倾的手写字标，缩小后依然清晰。字标约占画布宽度 84%，高度 67%，四周留白，笔锋完整。仅此一个字标。正方形平面原画，四个直角，满版纸底。不要 R、其他文字、印章、边框、圆角、阴影、终端符号或样机。

</details>

## 打包与发布

macOS 端的 Rain 和 Line 通过 `./build.sh rain` 与 `./build.sh line` 分别独立构建与打包，各自产出 `dist/Release/Rain.zip` 与 `dist/Release/Line.zip`（不再提供 `all` 合并构建）。发布前使用 `shasum -a 256 dist/Release/<应用>.zip` 计算校验值写入发布说明。Windows 11 端 Rio 的独立打包流程见 [Rio 构建与打包](Rain-Windows.md#构建与打包)。

[Rain](../Resources/Rain/Info.plist) 和 [Line](../Resources/Line/Info.plist) 各自记录上次打包的版本。每次成功运行 `./build.sh rain` 或 `./build.sh line`，[版本脚本](../scripts/next-version.sh) 仅将所选应用的 `CFBundleShortVersionString` 按十进制逢十进一（后两段取 `0`–`9`，例如 `1.1.9` 的下一版为 `1.2.0`，`1.9.9` 的下一版为 `2.0.0`），并将 `CFBundleVersion` 构建号加一。普通编译和测试不改变版本。提交发布改动时一并提交更新后的 Info.plist。

两款应用共用[「关于」窗口](../Sources/AppCore/App/AboutPanel.swift)，图标、名称和对外版本号取自当前应用包。窗口按内容宽度布局，底部单独一行显示 GitHub 仓库链接。构建号保留在应用包中。

1. [build.sh](../build.sh) 用 Release 优化（`-O`）编译所选目标的 arm64 版本，在临时目录中组装应用。仅对应用内的可执行副本移除符号表，保留 SwiftPM 构建目录中的原始文件和调试符号。
2. 脚本加入对应的 Info.plist、图标、资源包和 `Contents/Resources/SwiftTerm-LICENSE.txt`，校验 Info.plist，使用本机临时签名并验证，然后生成独立的 `.zip`。当前构建未做 Apple 公证。
3. [publish.sh](../scripts/publish.sh) 将产物替换到 `dist/Release/` 后回写版本信息，中途失败会尝试恢复原产物和版本号，只更新所选应用及其 ZIP。
