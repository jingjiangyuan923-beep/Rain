# Rio (RainIDE Windows 11 Edition) — Third-Party Notices

Rio itself is released under the MIT License (see `LICENSE.txt`). The Rio distribution archive
(`Rio-Windows-<arch>.zip`) also contains the third-party components listed below. Each remains
under its own license.

| File in the archive | Contents |
|---|---|
| `THIRD-PARTY-LICENSES.md` | This overview |
| `THIRD-PARTY-RUST-LICENSES.txt` | Every Rust crate linked into `Rio.exe`: name, version, license, repository and full license texts |
| `assets/Markdown/LICENSE` | Licenses of the bundled Markdown editor script (ProseMirror, markdown-it and their dependencies) |
| `assets/Office/LICENSE` | License of the bundled Office editor script (fflate) |
| `tools/LICENSE-busybox.txt` | GNU General Public License v2 for BusyBox-w32 |

## BusyBox-w32 (`tools/busybox.exe`) — GPL-2.0-only

Rio ships BusyBox-w32 as a separate, stand-alone program that provides the built-in Linux shell
and utilities of the integrated terminal. Rio starts it as a child process; it is not linked into
`Rio.exe`.

- **Version:** BusyBox-w32 `FRP-6354-g5f09fb446` (BusyBox 1.39.0, released 2026-10-27)
- **Upstream project:** <https://frippery.org/busybox/> — maintained by Ron Yorston,
  source repository <https://github.com/rmyorston/busybox-w32>
- **Binaries:** the official, unmodified prebuilt release binaries, renamed to `busybox.exe`:

  | Rio archive | Upstream file | SHA-256 |
  |---|---|---|
  | `Rio-Windows-arm64.zip` | `busybox-w64a-FRP-6354-g5f09fb446.exe` | `ef426a4967f0a4657343242e85c290a8fb3272c6145c230439c587a0a97f9969` |
  | `Rio-Windows-x64.zip` | `busybox-w64-FRP-6354-g5f09fb446.exe` | `95343c871869cc0ab57ecec26b2f9af0370eb9c954f7e5ddd017163e4e0d09a0` |

  The checksums match the upstream `SHA256SUM` file at <https://frippery.org/files/busybox/SHA256SUM>.

### Corresponding source code

BusyBox is free software: you can redistribute it and/or modify it under the terms of the GNU
General Public License version 2 as published by the Free Software Foundation. It is distributed
WITHOUT ANY WARRANTY; see `tools/LICENSE-busybox.txt` for the full license.

The complete corresponding source code for the binaries above is tag `FRP-6354-g5f09fb446`
(commit `5f09fb446`) of <https://github.com/rmyorston/busybox-w32>, archived alongside our
releases at:

- <https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.1/busybox-w32-FRP-6354-g5f09fb446.tar.gz>
  (SHA-256 `1e8060248bd5d05d402e93e86effa6f3ddca34b9254945bbf53e55772968a2c4`)

The binaries were built by the upstream maintainer with the default configuration of that release
(`make mingw64_defconfig` for x64, `make mingw64a_defconfig` for ARM64); Rio applies no patches.
The Rio project also provides this exact source tarball alongside each Rio release on
<https://github.com/jingjiangyuan923/Rain/releases>, and will supply it on request for at least
three years after the last Rio release that includes this BusyBox version.

## Major Rust components linked into `Rio.exe`

All Rust crates are used under permissive licenses (MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause,
Zlib, Unicode-3.0, Unlicense, CC0-1.0, BSL-1.0, 0BSD) except `option-ext` (MPL-2.0, unmodified;
source at <https://github.com/soc/option-ext>). The complete list with license texts is in
`THIRD-PARTY-RUST-LICENSES.txt`, generated from `Cargo.lock` by
`windows/scripts/third-party-licenses.py`.

| Component | Crates | License |
|---|---|---|
| GPUI UI framework (Zed Industries) | `gpui`, `gpui_platform` | Apache-2.0 |
| Alacritty terminal emulation | `alacritty_terminal` | Apache-2.0 |
| Tree-sitter parser and grammars (Swift, Python, JavaScript, TypeScript, C, C++, Go, Rust, Bash, JSON) | `tree-sitter`, `tree-sitter-*` | MIT |
| Rope text buffer | `ropey` | MIT |
| WebView2 embedding | `wry`, `webview2-com` | Apache-2.0 OR MIT / MIT |
| Windows API bindings (Microsoft) | `windows` | MIT OR Apache-2.0 |
| Image decoding | `image` | MIT OR Apache-2.0 |
| Data parallelism and concurrency | `rayon`, `crossbeam-channel`, `parking_lot` | MIT OR Apache-2.0 |
| Regular expressions | `regex` | MIT OR Apache-2.0 |
| Serialization | `serde`, `serde_json`, `base64` | MIT OR Apache-2.0 |
| Hashing and identifiers | `sha2`, `uuid` | MIT OR Apache-2.0 |
| Memory-mapped files | `memmap2` | MIT OR Apache-2.0 |
| Desktop integration | `open`, `trash`, `dirs`, `raw-window-handle` | MIT / MIT OR Apache-2.0 (OR Zlib) |
| Unicode text width | `unicode-width` | MIT OR Apache-2.0 |
| Unicode / ICU data (transitive) | `icu_*`, `zerovec`, `yoke`, … | Unicode-3.0 |

## Bundled JavaScript editors

- **Markdown editor** (`assets/Markdown/editor.js`): ProseMirror, markdown-it and their
  dependencies — MIT and other permissive licenses; full texts in `assets/Markdown/LICENSE`.
- **Office editor** (`assets/Office/main.js`): fflate — MIT; full text in `assets/Office/LICENSE`.
