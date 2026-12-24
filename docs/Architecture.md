# RainIDE 技术架构与开发指南

[Rain 使用指南](Rain.md) · [Line 使用指南](Line.md)

Rain 和 Line 共用一个 SwiftPM 工程和 AppCore，分别管理窗口、终端会话和偏好设置。新增功能先放在对应应用目录，两个应用共用的逻辑再移入 AppCore。

[安装说明](#安装说明) · [构建与测试](#构建与测试) · [实现语言](#实现语言) · [模块依赖](#模块依赖) · [关键操作如何执行](#关键操作如何执行) · [资源维护](#资源维护) · [打包与发布](#打包与发布)

## 安装说明

发布包适用于搭载 Apple 芯片、运行 macOS 14 或更高版本的 Mac。Rain 和 Line 可以单独安装。解压 ZIP，将所需的应用移到「应用程序」目录。当前发布包使用本机临时签名，未经 Apple 公证。

文档预览和编辑使用系统框架及随应用打包的离线组件，无需安装 Office、LibreOffice、WPS 或 Node.js。终端中运行的开发工具由本机提供。

## 构建与测试

在 Mac 上安装 Swift 6.2 或更高版本的工具链。首次解析依赖需要联网。[Package.swift](../Package.swift) 定义目标和依赖，使用 Swift 5 语言模式，依赖版本锁定在 [Package.resolved](../Package.resolved)。常规构建直接使用仓库中的编辑器脚本，无需安装 Node.js。

在仓库根目录运行下列命令。[构建脚本](../build.sh) 和 [测试脚本](../test.sh) 独立执行，省略参数时均默认选择两个应用。构建不会自动运行测试。

| 目标 | 构建并打包 | 轻量测试 | `dist/Release/` 下的产物 |
|---|---|---|---|
| Rain | `./build.sh rain` | `./test.sh rain` | `Rain.app`、`Rain.zip` |
| Line | `./build.sh line` | `./test.sh line` | `Line.app`、`Line.zip` |
| 两个应用 | `./build.sh all` | `./test.sh all` | 上述四项及 `Rain-Line.zip` |

- **打开应用**　运行 `open dist/Release/Rain.app` 或 `open dist/Release/Line.app`。
- **仅编译**　运行 `swift build -c release --product Rain` 或 `swift build -c release --product Line`。单独编译 Line 时，SwiftPM 仍可能解析整个工程的依赖，Line 目标只链接自身所需的库。
- **测试范围**　[RainTests](../Tests/RainTests) 检查行号索引、文本改动、语言选择、侧边栏宽度和终端高度计算。[LineTests](../Tests/LineTests) 检查分屏布局、方向切换、菜单、字体样式、终端路径转义和微指标数据解析。测试约定见 [AGENTS.md](../AGENTS.md)。

## 实现语言

| 语言或工具 | 使用范围 | 代码入口 |
|---|---|---|
| Swift | 两个应用的主体。AppKit 管理窗口、菜单和文本控件，Foundation 处理数据与文件，Dispatch 和 OperationQueue 执行后台任务 | [AppCore](../Sources/AppCore)、[Rain](../Sources/Rain)、[Line](../Sources/Line) |
| C | Rain 用 Swift 调用 Tree-sitter 的 C 接口。SwiftPM 从依赖源码编译解析器，生成语法树 | [TreeSyntax.swift](../Sources/Rain/Editor/TreeSyntax.swift) |
| Tree-sitter 查询语言（`.scm`） | 描述如何从语法树提取关键字、字符串、注释等高亮范围，颜色映射由 Swift 完成 | [HighlightQuery.swift](../Sources/Rain/Editor/HighlightQuery.swift) |
| JavaScript、HTML、CSS | 文档编辑和预览。Rain 的编辑组件使用 WebKit，Line 用 JavaScriptCore 解析 Markdown，再用 WebKit 展示 | [Markdown 编辑器](../MarkdownEditor/editor.js)、[Office 编辑器](../OfficeEditor/main.js)、[Line 渲染脚本](../Sources/Line/Assets/Markdown/render.js) |
| zsh、Swift 脚本 | 选择构建目标、制作图标、整理资源、签名和发布 | [build.sh](../build.sh)、[scripts](../scripts) |

Rain 能高亮 Python、Rust 和 Go 源码，构建 Rain 本身无需安装 Python、Rust 或 Go 工具链。支持的扩展名及语法映射见 [Grammar](../Sources/Rain/Editor/TreeSyntax.swift)。

## 模块依赖

箭头从使用方指向依赖。两个应用各有独立入口，AppCore 不引用任何一个应用的窗口或工作区类型。

```mermaid
flowchart TD
    Rain["Rain · 项目编辑器"] --> Core["AppCore · 共享模块"]
    Line["Line · 分屏终端"] --> Core
    Rain --> Term["SwiftTerm · 终端仿真与伪终端"]
    Line --> Term
    Core --> Term
    Core --> Mac["AppKit / Foundation / WebKit"]
    Rain --> Syntax["Tree-sitter 与语言解析器"]
    Rain --> Docs["PDFKit / Core Graphics / Quick Look"]
    Line --> JS["JavaScriptCore"]
```

| 修改内容 | 从哪里开始 | 职责边界 |
|---|---|---|
| 两个应用的菜单和基础界面 | [Desktop.swift](../Sources/AppCore/Desktop.swift)、[Menus.swift](../Sources/AppCore/Menus.swift)、[Colors.swift](../Sources/AppCore/Colors.swift) | 共享启动和菜单过滤规则。各应用声明自己的命令与快捷键 |
| 微指标 | [StockQuote.swift](../Sources/AppCore/StockQuote.swift)、[StockStrip.swift](../Sources/AppCore/StockStrip.swift) | 每个应用的所有窗口共用一次轮询和内存中的行情。Line 在标题栏布局，Rain 在底栏布局。更新规则见[使用指南](Rain.md#微指标) |
| Rain 窗口与工作区 | [RainWindow.swift](../Sources/Rain/Application/RainWindow.swift)、[Workspace.swift](../Sources/Rain/Application/Workspace.swift) | 窗口接收命令，工作区协调文件树、标签、搜索和终端 |
| Rain 文本编辑 | [Document.swift](../Sources/Rain/Editor/Document.swift)、[Editor 目录](../Sources/Rain/Editor) | 每份文档维护编辑状态、行号索引、语法树、保存和冲突状态 |
| Rain 文件树、Git、搜索 | [Project](../Sources/Rain/Project)、[Search](../Sources/Rain/Search) | 文件树展示项目和版本状态。搜索引擎负责匹配与替换，侧栏负责交互 |
| Line 窗口和分屏 | [TerminalWindow.swift](../Sources/Line/TerminalWindow.swift)、[PaneLayout.swift](../Sources/Line/Terminal/PaneLayout.swift)、[Canvas.swift](../Sources/Line/Terminal/Canvas.swift) | 布局树计算分屏尺寸和方向邻居，画布负责视图、焦点与拖动 |
| 文档预览 | [PreviewWebView.swift](../Sources/AppCore/PreviewWebView.swift)、[Rain 预览](../Sources/Rain/Preview)、[Line 预览](../Sources/Line/Preview) | 共享网页控件和菜单策略。两边独立决定支持的格式、资源访问范围和编辑能力 |

## 关键操作如何执行

### 输入、着色与保存

1. AppKit 的 `NSTextView` 接收输入，`NSTextStorage` 报告修改范围。[LineIndex](../Sources/Rain/Editor/LineIndex.swift) 按块维护 UTF-16 行起点，[TextEdits](../Sources/Rain/Editor/TextEdits.swift) 记录改动边界，供未保存状态判断和增量解析使用。
2. [Syntax](../Sources/Rain/Editor/Syntax.swift) 在后台串行队列执行解析。Tree-sitter 复用上次已着色的语法树，合并文本改动和语法结构变化。跨行注释等改动可能扩大重绘范围。
3. 主线程只接受当前文档版本的解析结果，并在对应区间更新临时颜色属性。大文件按需排版。文本加载方式和高亮上限见 [Rain 编辑与保存](Rain.md#编辑与保存)。
4. 停止输入约一秒后尝试自动保存。较大的文本由 [BackgroundSave](../Sources/Rain/Editor/BackgroundSave.swift) 在后台核对磁盘版本并写入。写入期间继续编辑会保留新修改。检测到外部冲突时暂停覆盖，手动保存或关闭前会等待进行中的写入结束。

### 文件变化、Git 和搜索

- [Watch](../Sources/Rain/Project/Watch.swift) 监听打开的文件和已展开的目录。[GitTracker](../Sources/Rain/Project/Git.swift) 按仓库维护状态，使用 FSEvents 收集变化，调用本机 `/usr/bin/git` 查询。普通文件按路径刷新并更新父目录，分支、索引、忽略规则和目录结构变化触发整仓刷新。
- [ProjectSearch](../Sources/Rain/Search/ProjectSearch.swift) 分批并行扫描，最多使用 6 个工作线程，按目录遍历顺序合并结果。[ProjectSearchView](../Sources/Rain/Search/ProjectSearchView.swift) 取消过期请求并分批展示。确认替换前后按已展示的匹配范围和文件指纹核对，跳过未保存、冲突或已变化的文件。文件大小和结果数量限制见 [Rain 查找与替换](Rain.md#查找与替换)。

### 终端与渲染

[共享终端代码](../Sources/AppCore/Terminal.swift) 统一设置 PTY 环境并启动登录 Shell。Rain 的 [Console](../Sources/Rain/Terminal/Console.swift) 使用 `/bin/zsh`，管理标签和左右分屏。Line 的 [TerminalPane](../Sources/Line/Terminal/TerminalPane.swift) 读取用户的登录 Shell，分屏各自拥有工作目录和前台进程。

用触控板或鼠标滚轮回看历史输出时，指针所在终端的滚动距离为默认值的 2 倍。使用备用屏幕或接管鼠标的程序保留原速。两个应用的窗口都继承自 [TerminalHostWindow](../Sources/AppCore/Terminal.swift)，只在处理本次滚动事件期间调整 SwiftTerm 的滚动灵敏度。

[FileDrop](../Sources/AppCore/FileDrop.swift) 统一校验并转义终端路径。Rain 的[目录树](../Sources/Rain/Project/Explorer.swift)在拖拽期间保留源路径，向访达仍提供文件副本。复制路径时，剪贴板保留原始文本并附带路径标记。[Shell](../Sources/Rain/Terminal/Shell.swift) 对目录树拖放和带标记的粘贴使用 SwiftTerm 的 `pasteText`，其余粘贴交给 SwiftTerm 默认处理。

[TerminalRendering](../Sources/AppCore/TerminalRendering.swift) 观察输出批次。可见终端持续高频输出时尝试切换到 SwiftTerm 的 Metal 渲染路径，空闲约 12 秒后释放加速资源。初始化失败时保留常规渲染。

### 文档与脚本

Rain 和 Line 都通过 SwiftPM 的 `Bundle.module` 读取随应用分发的资源。共享网页控件禁用文档自带的页面脚本。Rain 将自己的编辑脚本注入 WebKit 的隔离环境。

| 功能 | 实现及资源 |
|---|---|
| Rain Markdown | ProseMirror 与 markdown-it 处理可编辑预览，通过 `rainChange` 消息把更改传回 Swift。打包资源位于 [Assets/Markdown](../Sources/Rain/Assets/Markdown) |
| Rain Office | Quick Look 生成静态预览。DOCX 和 PPTX 正文编辑使用 fflate 读写压缩包，[OfficeSession](../Sources/Rain/Preview/OfficeSession.swift) 负责备份、冲突检查和保存。打包资源位于 [Assets/Office](../Sources/Rain/Assets/Office) |
| Rain PDF 与图片 | [Pages.swift](../Sources/Rain/Preview/Pages.swift) 使用 PDFKit 和 Core Graphics 处理页面显示与文本选择。[ImageScroll.swift](../Sources/Rain/Preview/ImageScroll.swift) 负责图片缩放与滚动 |
| Line Markdown | [MarkdownRenderer](../Sources/Line/Preview/MarkdownRenderer.swift) 在 JavaScriptCore 中调用本地 markdown-it 15.1.1，侧栏展示只读预览或源码。资源位于 [Assets/Markdown](../Sources/Line/Assets/Markdown) |

## 资源维护

### 编辑器和语法高亮

修改 Rain 的 JavaScript 源码后，在对应目录执行下表中的命令，再构建应用。将源码、生成的脚本和许可一起维护。

| 源码目录 | 依次执行 | 输出目录 |
|---|---|---|
| [MarkdownEditor](../MarkdownEditor) | `npm ci` → `npm run build` → `node notices.mjs` | [Rain Markdown](../Sources/Rain/Assets/Markdown) |
| [OfficeEditor](../OfficeEditor) | `npm ci` → `npm run build` | [Rain Office](../Sources/Rain/Assets/Office) |

新增高亮语言时，同步更新 [SwiftPM 依赖](../Package.swift)、[Grammar 的扩展名与查询映射](../Sources/Rain/Editor/TreeSyntax.swift) 和 [语法资源脚本](../scripts/syntax-resources.sh)。SwiftPM 编译 Tree-sitter 及各语言解析器，打包时将查询和许可写入 Rain 的 `Contents/Resources/NativeSyntax/`。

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

[Rain](../Resources/Rain/Info.plist) 和 [Line](../Resources/Line/Info.plist) 各自记录上次打包的版本。每次成功运行 `./build.sh`，[版本脚本](../scripts/next-version.sh) 将所选应用的 `CFBundleShortVersionString` 末位和 `CFBundleVersion` 构建号各加一。例如，`1.1.9` 的下一版为 `1.1.10`。同时打包时每款应用只递增一次。普通编译和测试不改变版本。提交发布改动时一并提交更新后的 Info.plist。

两款应用共用[「关于」窗口](../Sources/AppCore/AboutPanel.swift)，图标、名称和对外版本号取自当前应用包。窗口按内容宽度布局，底部单独一行显示 GitHub 仓库链接。构建号保留在应用包中。

1. [build.sh](../build.sh) 用 Release 优化（`-O`）编译 arm64 版本，在临时目录中组装应用。仅对应用内的可执行副本移除符号表，保留 SwiftPM 构建目录中的原始文件和调试符号。
2. 脚本加入各自的 Info.plist、图标、资源包和 `Contents/Resources/SwiftTerm-LICENSE.txt`，校验 Info.plist，使用本机临时签名并验证，然后生成 ZIP。当前构建未做 Apple 公证。
3. [publish.sh](../scripts/publish.sh) 将产物替换到 `dist/Release/` 后回写版本信息，中途失败会尝试恢复原产物和版本号。单独打包只更新所选应用及其 ZIP，已有的双应用压缩包保持不变。
