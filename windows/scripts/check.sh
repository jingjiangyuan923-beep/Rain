#!/bin/zsh
set -eu
cd "${0:A:h}/../.."

export PATH="$HOME/.cargo/bin:$(brew --prefix llvm 2>/dev/null)/bin:$PATH"

echo "==> 1. Rio core & syntax unit tests (no-default-features)"
cargo test --manifest-path windows/Cargo.toml --no-default-features --lib

echo "==> 2. Rio macOS UI check (GPUI Metal dev preview)"
cargo check --manifest-path windows/Cargo.toml --bin Rio

if command -v cargo-xwin >/dev/null 2>&1; then
  echo "==> 3. Rio Windows 11 ARM64 cross-check (cargo-xwin)"
  cargo xwin check --manifest-path windows/Cargo.toml --bin Rio --target aarch64-pc-windows-msvc

  echo "==> 4. Rio Windows 11 x64 cross-check (cargo-xwin)"
  cargo xwin check --manifest-path windows/Cargo.toml --bin Rio --target x86_64-pc-windows-msvc
else
  echo "WARN: cargo-xwin not installed; skipped Windows cross-checks."
fi

echo "==> All Rio checks passed."
