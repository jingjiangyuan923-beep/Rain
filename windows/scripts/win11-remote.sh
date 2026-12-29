#!/bin/zsh
# Helper to sync windows/ and prebuilt JS assets to a Windows 11 host configured
# as SSH alias `win11` (in ~/.ssh/config), build Rio.exe natively, and fetch logs.
set -eu
cd "${0:A:h}/../.."

HOST="${RIO_WIN_HOST:-win11}"
REMOTE_DIR="${RIO_WIN_DIR:-C:/dev/RainIDE}"
ACTION="${1:-check}"

case "$ACTION" in
  sync)
    ssh "$HOST" "powershell -NoProfile -Command \"New-Item -ItemType Directory -Force -Path '$REMOTE_DIR/windows','$REMOTE_DIR/Sources/Rain/Assets' | Out-Null\""
    tar --exclude='windows/target' -cf - windows Sources/Rain/Assets | ssh "$HOST" "tar -xf - -C '$REMOTE_DIR'"
    echo "Synced windows/ and read-only Assets/ to $HOST:$REMOTE_DIR"
    ;;
  test)
    "$0" sync
    ssh "$HOST" "powershell -NoProfile -Command \"Set-Location '$REMOTE_DIR'; cargo test --manifest-path windows/Cargo.toml --no-default-features --lib\""
    ;;
  build)
    "$0" sync
    ARCH="${2:-aarch64-pc-windows-msvc}"
    ssh "$HOST" "powershell -NoProfile -Command \"Set-Location '$REMOTE_DIR'; cargo build --manifest-path windows/Cargo.toml --release --bin Rio --target $ARCH\""
    ;;
  package)
    "$0" sync
    ARCH="${2:-arm64}"
    ssh "$HOST" "powershell -NoProfile -Command \"Set-Location '$REMOTE_DIR'; & windows/scripts/build-win.ps1 -Arch $ARCH\""
    ;;
  fetch-shaders)
    mkdir -p windows/packaging/shaders
    ssh "$HOST" "powershell -NoProfile -Command \"\$d = Get-ChildItem -Path '$REMOTE_DIR/windows/target' -Recurse -Filter 'quad_vs.cso' | Select-Object -First 1 -ExpandProperty DirectoryName; if (-not \$d) { exit 1 }; tar -cf - -C \$d .\"" | tar -xf - -C windows/packaging/shaders
    ls -la windows/packaging/shaders
    ;;
  *)
    echo "Usage: $0 {sync|test|build [target]|package [arm64|x64]|fetch-shaders}"
    exit 1
    ;;
esac
