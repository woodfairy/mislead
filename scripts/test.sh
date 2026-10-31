#!/bin/sh
set -eu
if [ -z "${LLVM_CONFIG:-}" ]; then
  if command -v llvm-config-23 >/dev/null 2>&1; then LLVM_CONFIG=$(command -v llvm-config-23)
  elif command -v llvm-config >/dev/null 2>&1; then LLVM_CONFIG=$(command -v llvm-config)
  elif [ -x /opt/homebrew/opt/llvm/bin/llvm-config ]; then LLVM_CONFIG=/opt/homebrew/opt/llvm/bin/llvm-config
  else echo 'LLVM_CONFIG must point to LLVM 23 llvm-config' >&2; exit 1; fi
fi
export LLVM_CONFIG
scripts/build-direct.sh
case "$(uname -s)" in Darwin) ext=dylib;; *) ext=so;; esac
python3 tests/integration.py --cli "${BUILD_DIR:-build}/mislead" --plugin "${BUILD_DIR:-build}/libMISLEAD.$ext" --llvm-bin "$($LLVM_CONFIG --bindir)" "$@"
