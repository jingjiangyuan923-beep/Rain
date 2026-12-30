#!/bin/zsh
set -eu
cd "${0:A:h}/../.."

export PATH="$HOME/.cargo/bin:$(brew --prefix llvm 2>/dev/null)/bin:$PATH"

echo "==> 1. Rio formatting check (cargo fmt --check)"
cargo fmt --manifest-path windows/Cargo.toml --all -- --check

echo "==> 2. Rio core & non-UI clippy (no-default-features, -D warnings)"
cargo clippy --manifest-path windows/Cargo.toml --no-default-features --lib -- -D warnings

echo "==> 3. Rio core & syntax unit tests (no-default-features)"
cargo test --manifest-path windows/Cargo.toml --no-default-features --lib

echo "==> 4. Rio macOS UI clippy (--bin Rio, -D warnings)"
cargo clippy --manifest-path windows/Cargo.toml --bin Rio -- -D warnings

if command -v cargo-xwin >/dev/null 2>&1; then
  echo "==> 5. Rio Windows 11 ARM64 cross-clippy (cargo-xwin, -D warnings)"
  cargo xwin clippy --manifest-path windows/Cargo.toml --bin Rio --target aarch64-pc-windows-msvc -- -D warnings

  echo "==> 6. Rio Windows 11 x64 cross-clippy (cargo-xwin, -D warnings)"
  cargo xwin clippy --manifest-path windows/Cargo.toml --bin Rio --target x86_64-pc-windows-msvc -- -D warnings
elif [[ "${RIO_SKIP_XWIN:-}" == 1 ]]; then
  echo "NOTE: RIO_SKIP_XWIN=1; Windows targets are checked by a native Windows job instead."
else
  echo "ERROR: 未安装 cargo-xwin，无法检查 Windows 目标。请运行 cargo install cargo-xwin；确需跳过时设置 RIO_SKIP_XWIN=1。" >&2
  exit 1
fi

echo "==> All Rio checks passed."
