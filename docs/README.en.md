<h1 align="center">RainIDE</h1>

<p align="center">
  <a href="../README.md">中文</a> · <strong>English</strong>
</p>

<p align="center">
  Lightweight native desktop tools for local development and AI CLI workflows<br>
  <strong>Rain &amp; Line for macOS · Rio for Windows 11</strong>
</p>

<p align="center">
  <img alt="macOS 14+ (Apple Silicon)" src="https://img.shields.io/badge/macOS-14%2B%20(Apple%20Silicon)-1f242b">
  <img alt="Windows 11 (ARM64 | x64)" src="https://img.shields.io/badge/Windows%2011-ARM64%20%7C%20x64-0067c0">
  <a href="../LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/License-MIT-2ea043"></a>
</p>

![Overview of the three RainIDE apps: Rain on macOS (left), Line on macOS (center), and Rio on Windows 11 (right).](assets/overview.svg)

## Applications

Every app is built natively for its OS (**Swift + AppKit** on macOS, **Rust + GPUI / Direct3D 11** on Windows 11) with no resident browser engine during code editing and terminal sessions, designed to pair cleanly with local toolchains and CLI coding agents such as Codex and Claude Code.

| App | Platform | Focus | Key Capabilities | Guide |
|---|---|---|---|---|
| **Rain** | macOS 14+ (Apple silicon) | Project editor + terminal | File tree with Git status, offline highlighting for 11 languages, project search & replace, Markdown / DOCX / PPTX editing, HTML / PDF / media previews, tabbed split terminal | [Rain Guide (中文)](Rain.md) |
| **Line** | macOS 14+ (Apple silicon) | Split terminal + preview sidebar | Arbitrary horizontal/vertical login-shell splits, click any local path in terminal output to preview Markdown or images, shell-escaped file drops | [Line Guide (中文)](Line.md) |
| **Rio** | Windows 11 (ARM64 / x64) | Project editor + hybrid terminal | `Ctrl+P` fuzzy quick open, offline highlighting, project search & replace, on-demand WebView2 document previews/editing, built-in BusyBox + Windows hybrid shell | [Rio Guide (中文)](Rain-Windows.md) |

## Download & Build

### Prebuilt Archives

Download standalone archives from [GitHub Releases](https://github.com/jingjiangyuan923/Rain/releases) (`Rain.zip` and `Line.zip` for macOS; `Rio-Windows-arm64.zip` and `Rio-Windows-x64.zip` for Windows 11). macOS builds are ad hoc signed without Apple notarization; if Gatekeeper blocks the first launch, see [Apple's guidance](https://support.apple.com/guide/mac-help/mh40616/mac) and the [installation notes (中文)](Architecture.md#安装说明).

### Build from Source

```sh
git clone https://github.com/jingjiangyuan923/Rain.git
cd Rain

# macOS (requires Apple silicon, macOS 14+, Swift 6.2+ / Xcode 26)
./build.sh rain                            # outputs dist/Release/Rain.app and Rain.zip
./build.sh line                            # outputs dist/Release/Line.app and Line.zip

# Windows 11 (cross-package from macOS via cargo-xwin, or run windows/scripts/build-win.ps1 on Win11)
zsh windows/scripts/build-cross.sh arm64   # outputs dist/Windows/Rio-Windows-arm64.zip
zsh windows/scripts/build-cross.sh x64     # outputs dist/Windows/Rio-Windows-x64.zip
```

## Documentation & Contributing

- **Architecture**: [macOS Architecture & Release Guide (中文)](Architecture.md) · [Windows 11 (Rio) Architecture & Benchmarks (中文)](Rain-Windows.md#模块化架构)
- **Testing & Contributing**: Run `./test.sh all` for all lightweight checks; see the [Testing Guide (中文)](Testing.md), [Contributing Guide (中文)](../CONTRIBUTING.md), and [Security Policy (中文)](../SECURITY.md).
- **License**: [MIT License](../LICENSE). Third-party notices are listed in [THIRD_PARTY_NOTICES.md (中文)](../THIRD_PARTY_NOTICES.md) (Rio's standalone `busybox.exe` helper is licensed under GPL-2.0).
