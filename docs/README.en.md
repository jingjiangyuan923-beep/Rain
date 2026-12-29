<h1 align="center">RainIDE</h1>

<p align="center">
  <a href="../README.md">中文</a> · <strong>English</strong>
</p>

<p align="center">
  <strong>A native project editor and split-pane terminal for macOS</strong><br>
  Swift · AppKit · Apple silicon
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923-beep/Rain/releases/latest"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/jingjiangyuan923-beep/Rain"></a>
  <a href="https://github.com/jingjiangyuan923-beep/Rain/releases"><img alt="GitHub Downloads" src="https://img.shields.io/github/downloads/jingjiangyuan923-beep/Rain/total"></a>
  <img alt="macOS 14+" src="https://img.shields.io/badge/macOS-14%2B-24292f">
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923-beep/Rain/releases/download/v1.2.9/Rain-Line.zip"><img src="assets/download-macos-en.svg" width="280" height="60" alt="Download for macOS · Rain + Line · 6.81 MB"></a>
  <a href="https://github.com/jingjiangyuan923-beep/Rain/releases/download/v1.2.9/Rain.zip"><img src="assets/download-rain.svg" width="144" height="60" alt="Download Rain 1.2.9 · 4.31 MB"></a>
  <a href="https://github.com/jingjiangyuan923-beep/Rain/releases/download/v1.2.9/Line.zip"><img src="assets/download-line.svg" width="144" height="60" alt="Download Line 1.2.7 · 2.49 MB"></a>
</p>

RainIDE provides two independently installable apps for local development. **Rain** brings code editing, Git status, document previews, and a terminal into one project window. **Line** runs multiple shell sessions side by side and lets you inspect generated documents and images alongside the commands that produced them.

![Interface illustration. Rain shows a Swift project, code, and output on the left. Line shows two shells beside a Markdown weather report on the right.](assets/rain-line.svg)

<p align="center"><sub>Interface illustration · Rain’s project workspace (left) and Line’s split panes with a Markdown preview (right).</sub></p>

<p align="center">
  <a href="#download-and-install">Download and install</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#performance-and-limits">Performance and limits</a> ·
  <a href="Architecture.md">Developer guide (中文)</a>
</p>

## Core features

| Workflow | [Rain · Project editor (中文)](Rain.md) | [Line · Terminal (中文)](Line.md) |
|---|---|---|
| Development | Track Git status in the file tree and tabs, search and replace across files, and autosave with conflict detection | Run builds, tests, and log monitors in separate sessions and zoom in on any pane |
| Shell sessions | Start zsh in the project root, open tabs, and split the terminal side by side | Start your local login shell, split horizontally or vertically, and inherit the current local directory in new panes |
| Output review | Edit rendered Markdown, preview HTML, PDFs, images, video, and Office documents, and edit body text in DOCX and PPTX files | Click local paths in terminal output to preview Markdown and images in a sidebar |

Both apps work with locally installed command-line tools and AI coding assistants. Drag files into a terminal to insert escaped paths, then review the command before running it.

## Download and install

For **Apple silicon Macs running macOS 14 or later**. Download a ZIP to install the apps without Xcode or a local build.

| [Release v1.2.9](https://github.com/jingjiangyuan923-beep/Rain/releases/tag/v1.2.9) | App versions | ZIP | Unpacked |
|---|---|---:|---:|
| [Rain-Line.zip](https://github.com/jingjiangyuan923-beep/Rain/releases/download/v1.2.9/Rain-Line.zip) | Rain 1.2.9 + Line 1.2.7 | **6.81 MB** | 24.18 MB |
| [Rain.zip](https://github.com/jingjiangyuan923-beep/Rain/releases/download/v1.2.9/Rain.zip) | Rain 1.2.9 | **4.31 MB** | 19.50 MB |
| [Line.zip](https://github.com/jingjiangyuan923-beep/Rain/releases/download/v1.2.9/Line.zip) | Line 1.2.7 | **2.49 MB** | 4.68 MB |

Extract the archive and drag the apps you want to Applications. The apps are ad hoc signed and have not been notarized by Apple. If macOS blocks the first launch, review [Apple’s guidance](https://support.apple.com/guide/mac-help/mh40616/mac).

[SHA-256 checksums](https://github.com/jingjiangyuan923-beep/Rain/releases/download/v1.2.9/SHA256SUMS.txt) · To verify a download, run `shasum -a 256 Rain-Line.zip` with the name of your archive and compare the matching entry. Unpacked sizes sum the files in each app bundle. One MB equals 1,000,000 bytes.

## Architecture

Swift Package Manager manages dependencies and build targets. Both apps share terminal, file monitoring, and preview components in [AppCore](../Sources/AppCore). Each app manages its own windows, sessions, and preferences.

| Component | Implementation |
|---|---|
| Native interface | Swift and AppKit manage windows, menus, and split views. Rain uses `NSTextView` and TextKit for source editing. |
| Syntax analysis | [RainSyntax](../Sources/RainSyntax) calls Tree-sitter through its C API for offline highlighting of Swift, Python, JavaScript, TypeScript, C/C++, Go, Rust, shell scripts, and JSON. |
| Terminal | [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm) provides terminal emulation and pseudo-terminals (PTYs). [AppCore](../Sources/AppCore/Terminal) manages processes, input focus, and Metal rendering. |
| Project state | FSEvents tracks repository changes, local Git supplies branch and file status, and kqueue watches open files. |
| Document processing | WebKit hosts web and document views. ProseMirror and markdown-it support Markdown editing and rendering. PDFKit, Quick Look, and AVKit handle PDFs, Office previews, and video respectively. |

## Performance and limits

- **Editing.** [Tree-sitter parses incrementally](../Sources/RainSyntax/TreeSyntax.swift) in the background. Rain reuses the previous syntax tree and updates highlighting in affected ranges. Files over one million UTF-16 code units open as plain text. The editor still loads the entire file into memory.
- **Project search.** The [search engine](../Sources/Rain/Search/ProjectSearch.swift) uses up to six parallel workers based on available processors and returns results in batches. It skips files larger than 4 MiB and displays up to 5,000 matches per query.
- **Git updates.** For ordinary file edits, Rain queries only the affected paths. The [Git tracker](../Sources/Rain/Project/Git.swift) rescans the repository when the branch, index, or directory structure changes.
- **Terminal rendering.** Both apps [try to enable Metal](../Sources/AppCore/Terminal/TerminalRendering.swift) during sustained high-volume output in visible terminals and release rendering resources after about 12 seconds of inactivity. Rain retains 5,000 lines of scrollback per terminal and Line retains 10,000 per pane.

The project has yet to publish reproducible benchmarks for startup time, peak memory use, or terminal throughput. The figures above describe implementation thresholds and capacity limits.

## Build from source

**1. Check the toolchain.** The packaged apps target Apple silicon Macs running macOS 14 or later. Building requires Git, the macOS SDK, and **Swift 6.2 or later**. You can [install the developer tools with Xcode](https://www.swift.org/install/macos/). Check the active Swift version and SDK path in Terminal.

```sh
swift --version
xcrun --sdk macosx --show-sdk-path
```

**2. Clone the repository and package the apps.** Swift Package Manager downloads dependencies on the first build. The repository includes the bundled document editor scripts, so the standard build requires no Node.js installation.

```sh
git clone https://github.com/jingjiangyuan923-beep/Rain.git
cd Rain
./build.sh all
```

To build one app, replace the last line with `./build.sh rain` or `./build.sh line`. The [build script](../build.sh) compiles for arm64 in Release mode, assembles the resources, signs the apps, and creates ZIP archives. Each successful packaging run increments the version and build number in each selected app’s `Info.plist`.

**3. Launch an app.** The script writes the build products to `dist/Release/`. Run the command for the app you built or drag its `.app` bundle to Applications.

| App | Launch command | Archive |
|---|---|---|
| Rain | `open dist/Release/Rain.app` | `Rain.zip` |
| Line | `open dist/Release/Line.app` | `Line.zip` |

Building both apps also produces `Rain-Line.zip`. Building a single app leaves the existing combined archive unchanged.

## Contributing

To check compilation without creating app bundles or changing version numbers, run `swift build -c release`. Packaging skips tests. Run `./test.sh all` separately for the lightweight checks. See the [build and test instructions (中文)](Architecture.md#构建与测试) and [module map (中文)](Architecture.md#模块依赖).

Share a use case or report a bug in [Issues](https://github.com/jingjiangyuan923-beep/Rain/issues). For bugs, please include the app name and version, your macOS version, steps to reproduce, and what you expected and observed.
