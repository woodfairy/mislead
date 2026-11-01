#!/bin/sh
set -eu
if [ -z "${LLVM_SYS_231_PREFIX:-}" ]; then
  if command -v llvm-config-23 >/dev/null 2>&1; then config=$(command -v llvm-config-23)
  elif command -v llvm-config >/dev/null 2>&1; then config=$(command -v llvm-config)
  elif [ -x /opt/homebrew/opt/llvm/bin/llvm-config ]; then config=/opt/homebrew/opt/llvm/bin/llvm-config
  else echo 'LLVM 23 llvm-config was not found' >&2; exit 1; fi
  LLVM_SYS_231_PREFIX=$($config --prefix)
fi
export LLVM_SYS_231_PREFIX
LLVM_CONFIG=${LLVM_CONFIG:-"$LLVM_SYS_231_PREFIX/bin/llvm-config"}
export LLVM_CONFIG
cargo fmt --all -- --check
cargo build --locked -p mislead-llvm-plugin
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
