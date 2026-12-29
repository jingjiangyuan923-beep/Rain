<h1 align="center">RainIDE</h1>

<p align="center">
  <strong>中文</strong> · <a href="docs/README.en.md">English</a>
</p>

<p align="center">
  <strong>在 Mac 上写代码、跑命令、看文档，一个窗口就够了。</strong><br>
  Rain 是带终端的项目编辑器，Line 是带文档预览的分屏终端。两款原生应用可以单独使用。
</p>

![界面示意图。左侧的 Rain 展示 Swift 项目、代码和运行结果，右侧的 Line 在两个终端分屏旁预览 Markdown 天气报告。](docs/assets/rain-line.svg)

<p align="center"><sub>界面示意图 · 左侧用 Rain 编写天气脚本，右侧用 Line 查看报告。</sub></p>

<p align="center">
  <a href="#快速开始">快速开始</a> ·
  <a href="docs/Rain.md">Rain 使用指南</a> ·
  <a href="docs/Line.md">Line 使用指南</a> ·
  <a href="docs/Architecture.md">开发指南</a>
</p>

## 你习惯从哪里开始？

### Rain · 在项目里写代码、改文档

打开项目文件夹，在左侧找文件，右侧改代码，下方的终端已经位于项目根目录。比如写一个生成天气报告的脚本，运行后点开 `Today.md`，就能直接在预览里改标题和表格。

- **读代码，找改动**　目录树和标签显示 Git 状态。支持离线语法高亮、跨文件查找替换和自动保存，遇到外部修改冲突时会暂停写入。
- **拖入文件路径**　使用命令行工具或 AI 助手时，把文件拖到终端就能插入路径。Rain 会自动处理空格和引号，按回车前还可以检查和修改。
- **就地核对结果**　预览 HTML、PDF、图片和视频，也能查看 Word、PowerPoint 并修改 DOCX、PPTX 中的正文。[查看格式与限制](docs/Rain.md#文档预览)

### Line · 在终端里分屏工作、查看结果

启动后直接进入本机登录 Shell。可以在上方运行脚本，下方查看 Git 变更，点一下输出中的 `Today.md`，报告就会在右侧打开，两个终端都留在原位。

- **并排运行任务**　可以左右或上下分屏。新分屏沿用当前本地目录，各自运行独立的 Shell。需要看长日志时，可以临时放大一个分屏。
- **从路径打开文件**　点终端输出中的本地 Markdown 或图片路径即可在侧栏预览。目录会在访达中打开，其他文件交给系统默认应用。

## 快速开始

以下步骤适用于搭载 **Apple 芯片**、运行 **macOS 14 或更高版本** 的 Mac。请先安装 Swift 6.2 或更高版本的工具链，首次构建需要联网下载依赖。

```sh
git clone https://github.com/jingjiangyuan923-beep/Rain.git
cd Rain
./build.sh all
```

在 `dist/Release/` 中打开 `Rain.app` 或 `Line.app`。只需要一款应用时，把 `all` 换成 `rain` 或 `line` 即可。常规构建无需安装 Node.js，查看 Office 文档也无需安装 Office。

构建脚本会更新所选应用的版本号。生成的应用使用本机临时签名，未经 Apple 公证。详见[安装说明](docs/Architecture.md#安装说明)和[构建与测试](docs/Architecture.md#构建与测试)。

## 参与开发

两款应用使用 Swift 和 AppKit 构建，共用 [AppCore](Sources/AppCore) 和 [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm)。Rain 使用 [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) 做语法高亮。可以从[模块依赖图](docs/Architecture.md#模块依赖)找到对应功能的代码入口。

欢迎通过 [Issues](https://github.com/jingjiangyuan923-beep/Rain/issues) 分享使用场景或反馈问题。报告问题时，请附上应用名称和版本、macOS 版本、复现步骤，以及预期和实际结果。
