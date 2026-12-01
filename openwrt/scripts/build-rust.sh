#!/usr/bin/env bash
set -euo pipefail

# Cross-compile tungboxd for OpenWrt ARM64 / x86_64 musl targets with size optimization.
# On macOS, automatically uses `zig cc` as the musl cross-linker if available.
# Usage:
#   ./openwrt/scripts/build-rust.sh host
#   ./openwrt/scripts/build-rust.sh aarch64
#   ./openwrt/scripts/build-rust.sh x86_64

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
CRATE_DIR="$ROOT_DIR/openwrt/tungboxd"
TARGET_ARCH="${1:-host}"

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"

cd "$CRATE_DIR"

build_musl_with_zig() {
  local rust_target="$1"
  local _zig_target="$2"
  local env_prefix="$3"

  rustup target add "$rust_target" >/dev/null

  # Rust's musl targets ship self-contained crt/libc objects; invoke rust-lld directly
  # (avoids duplicate _start from external C compiler drivers on macOS).
  export "${env_prefix}_LINKER=rust-lld"
  export "${env_prefix}_RUSTFLAGS=-C linker-flavor=ld.lld -C link-arg=-s"

  cargo build --release --target "$rust_target"
  ls -lh "$CRATE_DIR/target/$rust_target/release/tungboxd"
}

case "$TARGET_ARCH" in
  host)
    cargo build --release
    ls -lh "$CRATE_DIR/target/release/tungboxd"
    ;;
  aarch64)
    build_musl_with_zig "aarch64-unknown-linux-musl" "aarch64-linux-musl" "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL"
    ;;
  x86_64)
    build_musl_with_zig "x86_64-unknown-linux-musl" "x86_64-linux-musl" "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL"
    ;;
  *)
    echo "Unsupported target: $TARGET_ARCH (expected: host | aarch64 | x86_64)" >&2
    exit 1
    ;;
esac
