<h1 align="center">RainIDE</h1>

<p align="center">
  <a href="../README.md">中文</a> · <strong>English</strong>
</p>

<p align="center">
  <strong>Native project editors and a split-pane terminal for macOS and Windows 11</strong><br>
  macOS: Swift · AppKit &nbsp;|&nbsp; Windows 11: Rust · GPUI
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923/Rain/releases/latest"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/jingjiangyuan923/Rain"></a>
  <a href="https://github.com/jingjiangyuan923/Rain/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/jingjiangyuan923/Rain/actions/workflows/ci.yml/badge.svg"></a>
  <a href="../LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="macOS 14+" src="https://img.shields.io/badge/macOS-14%2B-24292f">
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11%20(ARM64%20%7C%20x64)-0078d4">
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.0/Rain-Line.zip"><img src="assets/download-macos-en.svg" width="280" height="60" alt="Download for macOS · Rain + Line · 6.81 MB"></a>
</p>

RainIDE is a set of native desktop tools for local development. Each keeps project files, an editor, and terminals in one window, and works well alongside command-line tools and AI coding assistants such as Codex and Claude Code.

- **Rain** (macOS): a project editor with an integrated terminal, Git status, project-wide search and replace, offline syntax highlighting, and document previews.
- **Line** (macOS): a split-pane terminal. Click a local path in the output to preview Markdown or images in a sidebar.
- **Rio** (Windows 11): the Windows edition of Rain, implemented separately in Rust, with a built-in terminal that runs both Linux-style and Windows commands.

![Interface illustration. Rain shows a Swift project, code, and output on the left. Line shows two shells beside a Markdown weather report on the right.](assets/rain-line.svg)

<p align="center"><sub>Interface illustration (not a screenshot) · Rain’s project workspace (left) and Line’s split panes with a Markdown preview (right).</sub></p>

<p align="center">
  <a href="#download-and-install">Download and install</a> ·
  <a href="#features">Features</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="#architecture-overview">Architecture overview</a> ·
  <a href="#performance-and-limits">Performance and limits</a> ·
  <a href="#contributing">Contributing</a>
</p>

> [!NOTE]
> The user guides and developer documentation are written in Chinese. Links marked (中文) lead to them.

## Download and install

### macOS: Rain and Line

For **Apple silicon Macs running macOS 14 or later**. One archive contains both apps; install either or both.

| [Release v1.3.0](https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.0) | App versions | ZIP | Unpacked |
|---|---|---:|---:|
| [Rain-Line.zip](https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.0/Rain-Line.zip) | Rain 1.3.0 + Line 1.2.8 | 6.81 MB | 24.18 MB |

Extract the archive and drag the apps you want to Applications. The apps are ad hoc signed and **not notarized by Apple**, so macOS may block the first launch. To verify the download, run `shasum -a 256 Rain-Line.zip` and compare the result with the SHA-256 value in the [release notes](https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.0). If macOS blocks the app, review [Apple’s guidance](https://support.apple.com/guide/mac-help/mh40616/mac). See also the [installation notes (中文)](Architecture.md#安装说明).

<sub>Unpacked size is the total size of the files in each app bundle. 1 MB = 1,000,000 bytes.</sub>

### Windows 11: Rio

Rio has no prebuilt release yet. Build it from source as described in [Rio build and packaging (中文)](Rain-Windows.md#构建与打包). It supports 64-bit Windows 11 on ARM64 and x64.

## Features

| Workflow | [Rain · macOS (中文)](Rain.md) | [Line · macOS (中文)](Line.md) | [Rio · Windows 11 (中文)](Rain-Windows.md) |
|---|---|---|---|
| Projects and editing | Git status in the file tree and tabs; offline highlighting for 11 languages; project-wide search and replace; autosave with external-change conflict detection | — | Fuzzy quick open (`Ctrl+P`) and go to line; offline highlighting; project-wide search and replace; autosave with conflict detection; Git status |
| Terminal | Your login shell in the project root, with tabs and side-by-side splits | Your login shell, split horizontally or vertically; new panes inherit the current directory | Tabs and side-by-side splits; a built-in BusyBox shell, with Git Bash, PowerShell, CMD, and WSL available |
| Documents and output | Editable Markdown preview; previews for HTML, PDF, images, video, and Office files; body-text editing for DOCX and PPTX | Click a path in terminal output to preview Markdown or images in a sidebar | Editing for Markdown, DOCX, and PPTX; previews for HTML, PDF, XLSX, and video; native image viewing |

Dropping files onto a terminal in any app inserts their paths at the cursor, escaped for the current shell, without running a command. See each app’s guide for full usage and keyboard shortcuts.

## Build from source

### macOS

Requires an Apple silicon Mac, macOS 14 or later, and **Swift 6.2 or later** (included with Xcode 26).

```sh
git clone https://github.com/jingjiangyuan923/Rain.git
cd Rain
./build.sh rain        # packages dist/Release/Rain.app and Rain.zip
./build.sh line        # packages dist/Release/Line.app and Line.zip
open dist/Release/Rain.app
```

`./build.sh` packages the version currently recorded in `Info.plist` and leaves the repository unchanged. Maintainers add `--bump` to advance the version for a release. Toolchain checks, troubleshooting, and the release process are covered in the [developer guide (中文)](Architecture.md#构建与测试).

### Windows 11

Rio’s sources and scripts live in [windows/](../windows/). You can cross-compile on macOS or build natively on Windows 11:

```sh
zsh windows/scripts/build-cross.sh arm64     # cross-compile on macOS; output in dist/Windows/
```

Toolchain setup and native Windows builds are described in [Rio build and packaging (中文)](Rain-Windows.md#构建与打包).

## Architecture overview

macOS and Windows 11 have separate implementations, each built on its platform’s native stack. They share only the prebuilt Markdown and Office editor scripts.

| Component | macOS (Rain / Line) | Windows 11 (Rio) |
|---|---|---|
| Interface | Swift + AppKit, `NSTextView` / TextKit | Rust + [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) (Direct3D 11 + DirectWrite), `ropey` text buffer |
| Syntax highlighting | Tree-sitter with incremental background parsing | Tree-sitter on a dedicated background thread |
| Terminal | [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm) + PTY, switching to Metal during heavy output | `alacritty_terminal` + ConPTY + Job Object |
| Project state | FSEvents, kqueue, and the local Git | `ReadDirectoryChangesW` and the local Git |
| Documents | WebKit, PDFKit, Quick Look, AVKit | WebView2 created on demand; native image decoding |

Module layout and key flows are described in the [developer guide (中文)](Architecture.md) and [Rio architecture (中文)](Rain-Windows.md#模块化架构).

## Performance and limits

- **Rain**: syntax highlighting is parsed incrementally in the background; files longer than 1,000,000 UTF-16 code units are shown as plain text. Project search uses up to 6 worker threads, skips files larger than 4 MiB, and shows at most 5,000 matches per search. A visible terminal switches to Metal rendering during sustained heavy output and releases it after about 12 seconds of idle time. See the [Rain guide (中文)](Rain.md#查找与替换).
- **Rio**: there are no hard-coded limits on file size, highlighted length, or search hits; text files larger than 2 MiB load on a background thread, and the practical limit is available memory. WebView2 is not loaded while editing code, only when a document preview opens. Measured on a Windows 11 24H2 ARM64 virtual machine with a Release build: release archives of 5.82 MiB (ARM64 ZIP) / 6.11 MiB (x64 ZIP); a working set of about 60–64 MB with one project and one active terminal; about 22–30 ms to close the window. See [Rio measurements (中文)](Rain-Windows.md#实测性能与边界) for conditions and known limits.

The macOS release supports Apple silicon only; Rio supports 64-bit Windows 11 only.

## Contributing

Issues and pull requests are welcome. Please read the [contributing guide (中文)](../CONTRIBUTING.md) first; testing conventions are in the [testing guide (中文)](Testing.md). Use the [issue templates](https://github.com/jingjiangyuan923/Rain/issues/new/choose) to report problems, and report security vulnerabilities privately as described in the [security policy (中文)](../SECURITY.md).

## License

RainIDE is released under the [MIT License](../LICENSE). Third-party components distributed with the apps, and their licenses, are listed in [THIRD_PARTY_NOTICES.md (中文)](../THIRD_PARTY_NOTICES.md). The BusyBox-w32 binary bundled with Rio is licensed under GPL-2.0.
