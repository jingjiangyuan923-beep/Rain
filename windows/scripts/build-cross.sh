#!/bin/zsh
# Cross-compile and package Rio.exe for Windows 11 (arm64 / x64 / all) directly from macOS via cargo-xwin.
# Requires precompiled DirectX 11 shader objects (.cso) from `gpui_renderer_d3d11` (copy once from a Windows
# build into `windows/packaging/shaders/` or set `GPUI_SHADERS_DIR`).
set -eu
cd "${0:A:h}/../.."

export PATH="$HOME/.cargo/bin:$(brew --prefix llvm 2>/dev/null)/bin:$PATH"

if [[ -z "${GPUI_SHADERS_DIR:-}" ]]; then
  if [[ -d "windows/packaging/shaders" ]]; then
    export GPUI_SHADERS_DIR="$PWD/windows/packaging/shaders"
  else
    echo "ERROR: gpui_renderer_d3d11 release cross-build needs precompiled DX11 .cso shaders."
    echo "Copy the 16 *.cso files once from a Windows build's target/.../build/gpui_renderer_d3d11-*/out/"
    echo "into windows/packaging/shaders/ (or build natively on Windows 11 via windows/scripts/build-win.ps1)."
    exit 1
  fi
fi

ARCH_ARG="${1:-all}"
case "$ARCH_ARG" in
  arm64) ARCHES=(arm64) ;;
  x64)   ARCHES=(x64) ;;
  all)   ARCHES=(arm64 x64) ;;
  *)
    echo "Usage: $0 {arm64|x64|all}"
    exit 1
    ;;
esac

mkdir -p dist/Windows

for arch in "${ARCHES[@]}"; do
  if [[ "$arch" == arm64 ]]; then
    target="aarch64-pc-windows-msvc"
  else
    target="x86_64-pc-windows-msvc"
  fi

  echo "==> Cross-building Rio ($arch / $target)..."
  cargo xwin build --manifest-path windows/Cargo.toml --release --bin Rio --target "$target"

  exe="windows/target/$target/release/Rio.exe"
  stage="dist/Windows/Rio-$arch"
  zip_out="dist/Windows/Rio-Windows-$arch.zip"

  rm -rf "$stage" "$zip_out"
  mkdir -p "$stage/assets/Markdown" "$stage/assets/Office" "$stage/tools"
  cp "$exe" "$stage/Rio.exe"
  cp Sources/Rain/Assets/Markdown/* "$stage/assets/Markdown/"
  cp Sources/Rain/Assets/Office/* "$stage/assets/Office/"
  if [[ -f "windows/packaging/tools/busybox-$arch.exe" ]]; then
    cp "windows/packaging/tools/busybox-$arch.exe" "$stage/tools/busybox.exe"
    cp "windows/packaging/tools/LICENSE-busybox.txt" "$stage/tools/LICENSE-busybox.txt"
  fi
  cp LICENSE "$stage/LICENSE.txt"
  cp windows/packaging/THIRD-PARTY-LICENSES.md "$stage/THIRD-PARTY-LICENSES.md"
  cp windows/packaging/THIRD-PARTY-RUST-LICENSES.txt "$stage/THIRD-PARTY-RUST-LICENSES.txt"

  (cd "$stage" && zip -q -r "../Rio-Windows-$arch.zip" .)
  echo "==> Packaged: $zip_out ($(ls -lh "$zip_out" | awk '{print $5}'))"
  shasum -a 256 "$zip_out"
done
