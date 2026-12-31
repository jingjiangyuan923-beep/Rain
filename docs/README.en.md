<h1 align="center">RainIDE</h1>

<p align="center">
  <a href="../README.md">中文</a> · <strong>English</strong>
</p>

<p align="center">
  Edit code, run commands and preview documents in one native window.<br>
  <strong>Rain and the standalone Line terminal on macOS · Rio on Windows 11</strong>
</p>

<p align="center">
  <img alt="macOS 14+ (Apple Silicon)" src="https://img.shields.io/badge/macOS-14%2B%20(Apple%20Silicon)-1f242b">
  <img alt="Windows 11 (ARM64 | x64)" src="https://img.shields.io/badge/Windows%2011-ARM64%20%7C%20x64-0067c0">
  <a href="../LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/License-MIT-2ea043"></a>
</p>

<p align="center">
  <a href="https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.2/Rain.zip"><img src="assets/dl-rain-1.3.2.svg" width="192" height="56" alt="Download Rain 1.3.2 · macOS · 4.39 MB"></a>
  <a href="https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-x64.zip"><img src="assets/dl-rio-x64.svg" width="204" height="56" alt="Download Rio 0.2.0-rc.1 · Windows 11 x64 · 6.45 MB"></a>
  <a href="https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-arm64.zip"><img src="assets/dl-rio-arm64.svg" width="214" height="56" alt="Download Rio 0.2.0-rc.1 · Windows 11 ARM64 · 6.14 MB"></a>
</p>

<p align="center">
  <sub><a href="https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.2">Rain 1.3.2 · macOS</a> · <a href="https://github.com/jingjiangyuan923/Rain/tree/rio-downloads/0.2.0-rc.1">Rio 0.2.0-rc.1 · Windows preview</a> · <a href="https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.1">Previous releases</a></sub>
</p>

**Latest development builds and SHA-256**　[macOS · Rain](https://github.com/jingjiangyuan923/Rain/tree/rain-downloads/latest) · [Windows 11 · Rio (x64 and ARM64)](https://github.com/jingjiangyuan923/Rain/tree/rio-downloads/latest)

**macOS 14+** · Rain 1.3.2 (build 34) requires Apple silicon. Extract `Rain.zip` and move `Rain.app` to Applications. The build is ad hoc signed and has not been notarized. [Release notes and SHA-256](https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.2)

**Windows 11** · Choose x64 for Intel or AMD PCs and ARM64 for Windows on Arm. Extract the entire ZIP and run `Rio.exe`. This preview was cross-built on macOS and has not been tested on Windows hardware.

[Windows installation and verification](Rain-Windows.md#下载与首次运行) · [First launch on macOS](Architecture.md#安装说明)

![Rain on macOS (left) and Rio on Windows 11 (right).](assets/rain-rio.svg)

## Applications

**Rain** and **Rio** keep the project editor and split terminals in one window. Maximizing the terminal moves its tabs and controls into the title bar. Your panes and running tasks stay in place when you restore the editor.

- **macOS · Rain 1.3.2** — Right-click Rain in the Dock and choose “新建终端窗口” to start in a maximized terminal. Select a local path in the output to open a file in the editor or a directory in a project window. This build reduces redraws when switching terminal tabs and moves foreground process lookups off the main thread. Rain uses Swift and AppKit.
- **Windows 11 · Rio preview** — Click a Markdown or image path in the terminal to open a read-only preview beside it. Rio uses Rust, GPUI and ConPTY.

| App | Platform | Focus | Key Capabilities | Direct Download | Guide |
|---|---|---|---|---|---|
| **Rain** | macOS 14+ (Apple silicon) | Project editor + terminal | File tree with Git status, offline highlighting for 11 languages, project search & replace, Markdown / DOCX / PPTX editing, HTML / PDF / media previews, tabbed split terminal | [Rain.zip](https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.2/Rain.zip) | [Rain Guide (中文)](Rain.md) |
| **Line** | macOS 14+ (Apple silicon) | Standalone terminal | Starts in a login shell with nested splits, pane zoom, path drops and optional read-only Markdown and image previews | [Build from source](Architecture.md#构建与测试) | [Line Guide (中文)](Line.md) |
| **Rio** | Windows 11 (x64 / ARM64) | Project editor + hybrid terminal | Project search, offline highlighting, document editing, BusyBox and Windows shells. The preview adds nested splits, pane zoom, file drops and read-only side previews. | [x64](https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-x64.zip) · [ARM64](https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/0.2.0-rc.1/Rio-Windows-arm64.zip) | [Rio Guide (中文)](Rain-Windows.md) |

## Build from Source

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

On Windows 11, use PowerShell from the repository root with the Rust MSVC toolchain and Visual Studio C++ Build Tools installed. Replace `x64` with `arm64` for Windows on Arm.

```powershell
.\windows\scripts\build-win.ps1 -Arch x64
```

## Documentation & Contributing

- **Architecture**: [macOS Architecture & Release Guide (中文)](Architecture.md) · [Windows 11 (Rio) Architecture & Benchmarks (中文)](Rain-Windows.md#模块化架构)
- **Testing & Contributing**: Run `./test.sh all` for all lightweight checks; see the [Testing Guide (中文)](Testing.md), [Contributing Guide (中文)](../CONTRIBUTING.md), and [Security Policy (中文)](../SECURITY.md).
- **License**: [MIT License](../LICENSE). Third-party notices are listed in [THIRD_PARTY_NOTICES.md (中文)](../THIRD_PARTY_NOTICES.md) (Rio's standalone `busybox.exe` helper is licensed under GPL-2.0).
