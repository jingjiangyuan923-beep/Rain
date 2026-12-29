<h1 align="center">RainIDE</h1>

<p align="center">
  <strong>中文</strong> · <a href="docs/README.en.md">English</a>
</p>

<p align="center">
  <strong>面向 macOS 的原生项目编辑器与分屏终端</strong><br>
  Swift · AppKit · Apple 芯片 · macOS 14+
</p>

RainIDE 为本地开发提供两款可独立安装的应用。**Rain** 把代码编辑、Git 状态、文档预览和终端集成到同一个项目窗口。**Line** 以命令行为主，支持并行运行多个 Shell 会话，在终端旁直接查看命令生成的文档和图片。

![界面示意图。左侧的 Rain 展示 Swift 项目、代码和运行结果，右侧的 Line 在两个终端分屏旁预览 Markdown 天气报告。](docs/assets/rain-line.svg)

<p align="center"><sub>界面示意图 · 左侧为 Rain 项目工作区，右侧为 Line 分屏终端与 Markdown 预览。</sub></p>

<p align="center">
  <a href="#从源码构建">从源码构建</a> ·
  <a href="#发布包大小">发布包大小</a> ·
  <a href="#技术架构">技术架构</a> ·
  <a href="#性能与限制">性能与限制</a> ·
  <a href="docs/Architecture.md">开发指南</a>
</p>

## 核心功能

| 使用场景 | [Rain · 项目编辑器](docs/Rain.md) | [Line · 分屏终端](docs/Line.md) |
|---|---|---|
| 项目开发 | 在目录树和标签中查看 Git 状态，跨文件查找替换，自动保存并检测外部修改冲突 | 在独立会话中同时运行构建、测试和日志监控，临时放大任一分屏 |
| 终端操作 | 在项目根目录启动 zsh，支持多标签和左右分屏 | 启动本机登录 Shell，支持上下、左右分屏，新会话沿用当前本地目录 |
| 查看产物 | 直接编辑 Markdown 预览，查看 HTML、PDF、图片、视频和 Office 文档，修改 DOCX、PPTX 正文 | 点击终端输出中的本地路径，在右侧预览 Markdown 和图片 |

两款应用都可配合本机安装的命令行工具和 AI 编程助手使用。将文件拖入终端即可插入转义后的路径，由用户确认并执行命令。

## 发布包大小

以下为本地 **arm64 Release** 构建的实测值。ZIP 列为压缩包大小，解压后为 `.app` 内所有文件的字节数之和，按 1 MB = 1,000,000 字节计算。

| 发布包 | 应用版本 | ZIP | 解压后 |
|---|---|---:|---:|
| `Rain.zip` | Rain 1.2.8 | **4.31 MB** | 19.50 MB |
| `Line.zip` | Line 1.2.6 | **2.49 MB** | 4.68 MB |
| `Rain-Line.zip` | Rain 1.2.7 + Line 1.2.6 | **6.80 MB** | 24.18 MB |

单独打包 Rain 或 Line 时，已有的双应用包会保留原版本。版本更新后体积可能变化。

## 技术架构

工程使用 Swift Package Manager 管理依赖和构建目标。两款应用共用 [AppCore](Sources/AppCore) 的终端、文件监听与预览组件，各自管理窗口、会话和偏好设置。

| 模块 | 技术与实现 |
|---|---|
| 原生界面 | Swift 与 AppKit 管理窗口、菜单和分屏。Rain 基于 `NSTextView` 和 TextKit 实现源码编辑 |
| 语法分析 | [RainSyntax](Sources/RainSyntax) 通过 C 接口调用 Tree-sitter，支持 Swift、Python、JavaScript、TypeScript、C/C++、Go、Rust、Shell 和 JSON 等格式的离线高亮 |
| 终端 | [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm) 提供终端仿真和伪终端（PTY），[AppCore](Sources/AppCore/Terminal) 管理进程、输入焦点和 Metal 渲染切换 |
| 项目状态 | FSEvents 监听仓库变更，本机 Git 提供分支和文件状态，kqueue 监听已打开的文件 |
| 文档处理 | WebKit 承载网页和文档视图，ProseMirror 与 markdown-it 支持 Markdown 编辑和渲染。PDFKit、Quick Look 和 AVKit 分别处理 PDF、Office 预览和视频 |

## 性能与限制

- **代码编辑**　[Tree-sitter 在后台增量解析](Sources/RainSyntax/TreeSyntax.swift)，复用已有语法树，按受影响的范围更新颜色。超过 100 万个 UTF-16 码元的文件以纯文本显示。编辑器仍会将整个文件载入内存。
- **项目搜索**　[搜索引擎](Sources/Rain/Search/ProjectSearch.swift)按可用处理器数量分配最多 6 个并行任务，分批返回结果。单个文件超过 4 MiB 时会跳过，每次最多显示 5,000 处匹配。
- **Git 刷新**　普通文件变更只查询受影响的路径。分支、索引或目录结构变化时，[Git 状态跟踪器](Sources/Rain/Project/Git.swift)会重新扫描仓库。
- **终端渲染**　可见终端持续高频输出时，两款应用都会[尝试启用 Metal](Sources/AppCore/Terminal/TerminalRendering.swift)，空闲约 12 秒后释放加速资源。Rain 每个终端保留 5,000 行历史输出，Line 每个分屏保留 10,000 行。

项目尚未发布可复现的启动耗时、峰值内存或终端吞吐量基准。以上数字描述当前实现中的阈值和容量。

## 从源码构建

**1. 准备环境**　发布包面向搭载 Apple 芯片、运行 macOS 14 或更高版本的 Mac。构建需要 Git、macOS SDK 和 **Swift 6.2 或更高版本**。可通过 [Xcode 安装开发工具](https://www.swift.org/install/macos/)。在终端确认 Swift 版本和 SDK 路径。

```sh
swift --version
xcrun --sdk macosx --show-sdk-path
```

**2. 获取源码并打包**　首次构建时，Swift Package Manager 会联网下载依赖。仓库已包含编译好的文档编辑脚本，常规构建无需安装 Node.js。

```sh
git clone https://github.com/jingjiangyuan923-beep/Rain.git
cd Rain
./build.sh all
```

只构建一款应用时，将最后一行替换为 `./build.sh rain` 或 `./build.sh line`。[构建脚本](build.sh) 以 Release 模式编译 arm64 程序，组装资源、签名并生成 ZIP。每次打包成功后，脚本会更新所选应用的 `Info.plist` 中的版本号和构建号。

**3. 打开应用**　构建产物位于 `dist/Release/`。按需执行下表中的启动命令，或将 `.app` 拖到「应用程序」目录。

| 应用 | 启动命令 | 压缩包 |
|---|---|---|
| Rain | `open dist/Release/Rain.app` | `Rain.zip` |
| Line | `open dist/Release/Line.app` | `Line.zip` |

同时打包会额外生成 `Rain-Line.zip`。应用使用本机临时签名，未经 Apple 公证。详见[安装说明](docs/Architecture.md#安装说明)。

## 参与开发

只检查编译时，运行 `swift build -c release`。该命令不会生成 `.app` 或修改版本号。打包不会自动运行测试，运行 `./test.sh all` 可单独执行轻量测试。详见[构建与测试](docs/Architecture.md#构建与测试)和[模块依赖图](docs/Architecture.md#模块依赖)。

欢迎通过 [Issues](https://github.com/jingjiangyuan923-beep/Rain/issues) 分享使用场景或反馈问题。报告问题时，请附上应用名称和版本、macOS 版本、复现步骤，以及预期和实际结果。
