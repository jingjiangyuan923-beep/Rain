<h1 align="center">RainIDE</h1>

<p align="center">
  <a href="../README.md">中文</a> · <strong>English</strong>
</p>

<p align="center">
  <strong>Native project editors and split-pane terminal for macOS and Windows 11</strong><br>
  macOS: Swift · AppKit · Apple silicon &nbsp;|&nbsp; Windows 11: Rust · GPUI · DX11
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923/Rain/releases/latest"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/jingjiangyuan923/Rain"></a>
  <a href="https://github.com/jingjiangyuan923/Rain/releases"><img alt="GitHub Downloads" src="https://img.shields.io/github/downloads/jingjiangyuan923/Rain/total"></a>
  <img alt="macOS 14+" src="https://img.shields.io/badge/macOS-14%2B-24292f">
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11%20(ARM64%20%7C%20x64)-0078d4">
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.0/Rain-Line.zip"><img src="assets/download-macos-en.svg" width="280" height="60" alt="Download for macOS · Rain + Line · 6.81 MB"></a>
</p>

RainIDE provides native desktop tools for local development across two platforms: **Rain** (project editor) and **Line** (split-pane terminal) for **macOS**, and **Rio** (a Rust + GPUI project editor with a built-in hybrid Linux/Windows terminal, isolated under [windows/](../windows/)) for **Windows 11**.

![Interface illustration. Rain shows a Swift project, code, and output on the left. Line shows two shells beside a Markdown weather report on the right.](assets/rain-line.svg)

<p align="center"><sub>Interface illustration · Rain’s project workspace (left) and Line’s split panes with a Markdown preview (right).</sub></p>

<p align="center">
  <a href="#download-and-install">Download and install</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#performance-and-limits">Performance and limits</a> ·
  <a href="Architecture.md">Developer guide (中文)</a> ·
  <a href="Rain-Windows.md">Rio · Windows 11 (中文)</a>
</p>

## Core features

| Workflow | [Rain · macOS editor (中文)](Rain.md) | [Line · macOS terminal (中文)](Line.md) | [Rio · Windows 11 editor (中文)](Rain-Windows.md) |
|---|---|---|---|
| Development | Track Git status in the file tree and tabs, search and replace across files, and autosave with conflict detection | Run builds, tests, and log monitors in separate sessions and zoom in on any pane | Native DX11 rendering, `Ctrl+P` fuzzy quick open, `Ctrl+G` go to line, uncapped user-controlled editing & search, debounced autosave, and Git tracking |
| Shell sessions | Start zsh in the project root, open tabs, and split the terminal side by side | Start your local login shell, split horizontally or vertically, and inherit the current local directory in new panes | Multi-tab & split ConPTY + Job Object console; built-in zero-dependency hybrid Linux + Windows shell with Git Bash, PowerShell, CMD, and WSL switching |
| Output review | Edit rendered Markdown, preview HTML, PDFs, images, video, and Office documents, and edit body text in DOCX and PPTX files | Click local paths in terminal output to preview Markdown and images in a sidebar | Zero resident browser engine for code tabs; on-demand Win11 WebView2 for Markdown/DOCX/PPTX editing, XLSX/PDF/HTML preview, HTTP Range video, and native image rendering |

All apps work with locally installed CLI tools and AI coding assistants (such as Codex and Claude Code). Drag files into a terminal to insert properly escaped paths without auto-running commands.

## Download and install

For **Apple silicon Macs running macOS 14 or later**. One ZIP includes both apps. Install either or both without Xcode or a local build.

| [Release v1.3.0](https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.0) | App versions | ZIP | Unpacked |
|---|---|---:|---:|
| [Rain-Line.zip](https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.0/Rain-Line.zip) | Rain 1.3.0 + Line 1.2.8 | **6.81 MB** | 24.18 MB |

Extract the archive and drag the apps you want to Applications. The apps are ad hoc signed and have not been notarized by Apple. If macOS blocks the first launch, review [Apple’s guidance](https://support.apple.com/guide/mac-help/mh40616/mac).

To verify the archive, run `shasum -a 256 Rain-Line.zip` and compare the result with the SHA-256 value in the [release notes](https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.0). Unpacked sizes sum the files in each app bundle. One MB equals 1,000,000 bytes.

## Architecture

macOS and Windows 11 codebases are physically isolated and built independently using each platform's native stack:

- **macOS (Rain & Line)**: Swift Package Manager targets sharing terminal, file monitoring, and preview components in [AppCore](../Sources/AppCore). See the [Developer Guide (中文)](Architecture.md).
- **Windows 11 (Rio)**: Standalone Rust package in [windows/](../windows/) built on **GPUI (DirectX 11 + DirectWrite) + `ropey` + Tree-sitter + `alacritty_terminal` + Win11 ConPTY/Job Object**, spawning WebView2 strictly on demand for document previews. See [Rio Architecture & Guide (中文)](Rain-Windows.md).

| Component | macOS (Rain & Line) | Windows 11 (Rio) |
|---|---|---|
| Native interface | Swift + AppKit (`NSTextView` / TextKit) | Rust + GPUI (DX11 + DirectWrite) + `ropey` virtualized viewport |
| Syntax analysis | [RainSyntax](../Sources/RainSyntax) C API Tree-sitter (11 grammars) | [windows/src/syntax](../windows/src/syntax) dedicated background Tree-sitter worker (11 grammars) |
| Terminal | [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm) + PTY + adaptive Metal | `alacritty_terminal` + Win11 ConPTY + Job Object + hybrid Linux/Windows shell |
| Project state | FSEvents, local Git, and kqueue | Overlapped `ReadDirectoryChangesW` + coalescing `GitService` |
| Document processing | WebKit, ProseMirror, PDFKit, Quick Look, AVKit | Native image decoding + on-demand Win11 WebView2 (ProseMirror / OfficeEditor, HTTP Range video) |

## Performance and limits

- **macOS (Rain & Line)**: [Incremental background Tree-sitter](../Sources/RainSyntax/TreeSyntax.swift) (plain text above 1M UTF-16 code units); [project search](../Sources/Rain/Search/ProjectSearch.swift) with up to 6 workers, 4 MiB per-file limit, and 5,000-match cap; adaptive [Metal terminal rendering](../Sources/AppCore/Terminal/TerminalRendering.swift) releasing after ~12s idle.
- **Windows 11 (Rio)**: Targets Windows 11 64-bit (ARM64 & x64). **No artificial file-size, highlight-size, search-hit, or XLSX row/column limits** — file sizes are left under user control, with files >2 MiB loaded asynchronously off the UI thread. Release archives are **5.74 MiB (ARM64 ZIP) / 6.03 MiB (x64 ZIP)**; measured on Win11 ARM64: **~62 MB** RSS (~39 MB private) with an active project & terminal and **~32–50 ms** clean shutdown with zero orphan processes. See [Rio guide (中文)](Rain-Windows.md).

## Build from source

### macOS (independent Rain / Line builds)

**1. Check the toolchain.** Requires Apple silicon macOS 14+, Git, the macOS SDK, and **Swift 6.2 or later**.

```sh
swift --version
xcrun --sdk macosx --show-sdk-path
```

**2. Build and package each app separately.** The [build script](../build.sh) requires an explicit target argument (`rain` or `line`; combined `all` builds have been removed). Each run compiles arm64 Release, signs, creates a ZIP under `dist/Release/`, and increments only that app's `Info.plist` version.

```sh
git clone https://github.com/jingjiangyuan923/Rain.git
cd Rain
./build.sh rain   # Builds dist/Release/Rain.app & Rain.zip
./build.sh line   # Builds dist/Release/Line.app & Line.zip
```

| App | Build | Test | Launch | Archive |
|---|---|---|---|---|
| Rain | `./build.sh rain` | `./test.sh rain` | `open dist/Release/Rain.app` | `dist/Release/Rain.zip` |
| Line | `./build.sh line` | `./test.sh line` | `open dist/Release/Line.app` | `dist/Release/Line.zip` |

### Windows 11 (Rio)

All Rio sources and scripts live in [windows/](../windows/) and emit artifacts into `dist/Windows/`:

```sh
# Cross-platform core tests + macOS / Win11 ARM64 / Win11 x64 checks
zsh windows/scripts/check.sh

# Cross-compile & package on macOS (arm64 or x64)
zsh windows/scripts/build-cross.sh arm64
```

Native Windows packaging (`windows/scripts/build-win.ps1`) and prerequisites are documented in [Rio Architecture & Guide (中文)](Rain-Windows.md).

## Contributing

To check macOS compilation without creating bundles or changing version numbers, run `swift build -c release`. Packaging skips tests; run `./test.sh rain` or `./test.sh line` on macOS and `zsh windows/scripts/check.sh` for Rio. See the [build and test instructions (中文)](Architecture.md#构建与测试) and [module map (中文)](Architecture.md#模块依赖).

Share a use case or report a bug in [Issues](https://github.com/jingjiangyuan923/Rain/issues). For bugs, please include the app name (Rain / Line / Rio) and version, your OS version, steps to reproduce, and what you expected and observed.
