# 第三方组件声明

RainIDE 自身以 [MIT 许可证](LICENSE) 发布。本文件列出随发布产物分发、或编译进产物的第三方组件。各组件的版权归原作者所有，完整许可文本以下表「许可文本位置」所指文件为准。

版本信息取自 [Package.resolved](Package.resolved)、[MarkdownEditor/package-lock.json](MarkdownEditor/package-lock.json) 与 [OfficeEditor/package-lock.json](OfficeEditor/package-lock.json)。升级依赖时请同步更新本文件。

- [macOS：Rain 与 Line](#macosrain-与-line)
- [Windows 11：Rio](#windows-11rio)
- [仅在构建期使用的工具](#仅在构建期使用的工具)

## macOS：Rain 与 Line

### Swift 依赖

由 SwiftPM 从源码编译并静态链接进可执行文件。

| 组件 | 版本 | 许可 | 用于 | 许可文本位置 |
|---|---|---|---|---|
| [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm) | 1.99.6 | MIT（含 xterm.js 等上游版权声明） | Rain、Line | 应用包内 `Contents/Resources/SwiftTerm-LICENSE.txt` |
| [tree-sitter](https://github.com/tree-sitter/tree-sitter) | 0.25.10 | MIT | Rain | Rain 应用包内 `Contents/Resources/NativeSyntax/Licenses/tree-sitter.txt` |
| tree-sitter 内附的 ICU Unicode 头文件（`lib/src/unicode`） | 随 tree-sitter | Unicode 许可（ICU 58 及以后版本） | Rain | `NativeSyntax/Licenses/unicode.txt` |
| [tree-sitter-swift](https://github.com/alex-pinkus/tree-sitter-swift) | 0.7.1-with-generated-files | MIT | Rain | `NativeSyntax/Licenses/swift.txt` |
| [tree-sitter-python](https://github.com/tree-sitter/tree-sitter-python) | 0.23.6 | MIT | Rain | `NativeSyntax/Licenses/python.txt` |
| [tree-sitter-javascript](https://github.com/tree-sitter/tree-sitter-javascript) | 0.23.1 | MIT | Rain | `NativeSyntax/Licenses/javascript.txt` |
| [tree-sitter-typescript](https://github.com/tree-sitter/tree-sitter-typescript) | 0.23.2 | MIT | Rain | `NativeSyntax/Licenses/typescript.txt` |
| [tree-sitter-c](https://github.com/tree-sitter/tree-sitter-c) | 0.24.2 | MIT | Rain | `NativeSyntax/Licenses/c.txt` |
| [tree-sitter-cpp](https://github.com/tree-sitter/tree-sitter-cpp) | 0.23.4 | MIT | Rain | `NativeSyntax/Licenses/cpp.txt` |
| [tree-sitter-go](https://github.com/tree-sitter/tree-sitter-go) | 0.25.0 | MIT | Rain | `NativeSyntax/Licenses/go.txt` |
| [tree-sitter-rust](https://github.com/tree-sitter/tree-sitter-rust) | 0.24.0 | MIT | Rain | `NativeSyntax/Licenses/rust.txt` |
| [tree-sitter-bash](https://github.com/tree-sitter/tree-sitter-bash) | 0.25.0 | MIT | Rain | `NativeSyntax/Licenses/bash.txt` |
| [tree-sitter-json](https://github.com/tree-sitter/tree-sitter-json) | 0.24.8 | MIT | Rain | `NativeSyntax/Licenses/json.txt` |

Rain 应用包还包含各语法仓库中的高亮查询文件（`queries/highlights*.scm`），与对应语法使用同一许可。上述许可文件由 [scripts/syntax-resources.sh](scripts/syntax-resources.sh) 在打包时从 SwiftPM 依赖目录复制。

### JavaScript 组件

预先打包为单个脚本，随应用资源分发，运行在 WebKit 或 JavaScriptCore 中。

| 组件 | 版本 | 许可 | 用于 | 许可文本位置 |
|---|---|---|---|---|
| [ProseMirror](https://prosemirror.net/)（`prosemirror-commands`、`-history`、`-inputrules`、`-keymap`、`-markdown`、`-model`、`-schema-list`、`-state`、`-transform`、`-view`） | 见锁文件 | MIT | Rain Markdown 编辑 | [Sources/Rain/Assets/Markdown/LICENSE](Sources/Rain/Assets/Markdown/LICENSE) |
| `orderedmap`、`rope-sequence`、`w3c-keyname`（ProseMirror 的依赖） | 2.1.1、1.3.4、2.2.8 | MIT | Rain Markdown 编辑 | 同上 |
| [markdown-it](https://github.com/markdown-it/markdown-it) 及其依赖 `linkify-it`、`mdurl`、`uc.micro`、`punycode.js` | 15.1.1 等 | MIT | Rain Markdown 编辑；Rain 与 Line 终端 Markdown 预览 | 同上；终端预览为 [Sources/AppCore/Assets/Markdown/LICENSE](Sources/AppCore/Assets/Markdown/LICENSE) |
| [entities](https://github.com/fb55/entities)（markdown-it 的依赖） | 8.1.0 | BSD-2-Clause | 同上 | 同上 |
| [fflate](https://github.com/101arrowz/fflate) | 0.8.4 | MIT | Rain DOCX / PPTX 编辑 | [Sources/Rain/Assets/Office/LICENSE](Sources/Rain/Assets/Office/LICENSE) |

`mdurl` 的许可文本中另含 Node.js `url` 模块（Joyent, Inc.）的 MIT 声明。Rain 的 Markdown 许可文件由 [MarkdownEditor/notices.mjs](MarkdownEditor/notices.mjs) 根据锁文件生成，因此也列出了 `argparse` 3.0.5（PSF-2.0）；它只被 markdown-it 的命令行工具使用，不进入打包后的编辑器脚本。

## Windows 11：Rio

Rio 的 Rust crate、预编译着色器、离线编辑脚本和内置工具清单见 [windows/packaging/THIRD-PARTY-LICENSES.md](windows/packaging/THIRD-PARTY-LICENSES.md)，打包脚本会把许可文本一并放入发布包。

> [!IMPORTANT]
> Rio 发布包内置未经修改的 [BusyBox-w32](https://github.com/rmyorston/busybox-w32) 可执行文件（`tools/busybox.exe`），它以 **GPL-2.0** 许可发布，作为独立进程运行，不与 Rio 链接。完整许可文本位于 [windows/packaging/tools/LICENSE-busybox.txt](windows/packaging/tools/LICENSE-busybox.txt)，对应源码可从上游仓库获取。

## 仅在构建期使用的工具

以下工具不随产物分发，列出以便核对：

- [esbuild](https://github.com/evanw/esbuild)（MIT）：把 `MarkdownEditor/` 与 `OfficeEditor/` 打包为单个脚本。
- [swift-argument-parser](https://github.com/apple/swift-argument-parser)、[swift-png](https://github.com/tayloraswift/swift-png) 与其依赖 [h](https://github.com/rarestype/h)（均为 Apache-2.0）：作为 SwiftTerm 的依赖出现在 `Package.resolved` 中，分别只用于 SwiftTerm 的命令行示例和非 Apple 平台，不会链接进 Rain 或 Line。
- [pngquant](https://pngquant.org/)（可选）：仅在本机已安装时用于压缩应用图标，不随源码或产物分发。
