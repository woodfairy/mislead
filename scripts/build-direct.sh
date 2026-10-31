#!/bin/sh
# Fallback for development hosts lacking CMake. LLVM_CONFIG must match opt.
set -eu
LLVM_CONFIG=${LLVM_CONFIG:-llvm-config}
LLVM_VERSION=$($LLVM_CONFIG --version)
case "$LLVM_VERSION" in 23.*) ;; *) echo "LLVM 23.x required, found $LLVM_VERSION" >&2; exit 1;; esac
CXX=${CXX:-"$($LLVM_CONFIG --bindir)/clang++"}
BUILD_DIR=${BUILD_DIR:-build}
mkdir -p "$BUILD_DIR"
# llvm-config emits shell-safe flags for the installed toolchain.
CXXFLAGS="$($LLVM_CONFIG --cxxflags) -std=c++20 -fPIC -Iinclude"
LDFLAGS="$($LLVM_CONFIG --ldflags --system-libs --libs core passes irreader support)"
for src in src/Config.cpp src/SemanticRenamePass.cpp src/Plugin.cpp cli/main.cpp; do
  obj="$BUILD_DIR/$(basename "$src" .cpp).o"
  # Intentional splitting of llvm-config flags.
  # shellcheck disable=SC2086
  "$CXX" $CXXFLAGS -c "$src" -o "$obj"
done
# shellcheck disable=SC2086
"$CXX" "$BUILD_DIR/Config.o" "$BUILD_DIR/SemanticRenamePass.o" "$BUILD_DIR/main.o" $LDFLAGS -o "$BUILD_DIR/mislead"
case "$(uname -s)" in Darwin) flag=-dynamiclib; ext=dylib;; *) flag=-shared; ext=so;; esac
# shellcheck disable=SC2086
"$CXX" "$flag" "$BUILD_DIR/Config.o" "$BUILD_DIR/SemanticRenamePass.o" "$BUILD_DIR/Plugin.o" $LDFLAGS -o "$BUILD_DIR/libMISLEAD.$ext"
