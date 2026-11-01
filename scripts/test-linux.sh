#!/bin/sh
# Test exactly the immutable image built from this snapshot.
set -eu
tmp=$(mktemp -d "${TMPDIR:-/tmp}/mislead-linux.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
if [ -n "${MISLEAD_DOCKER_PLATFORM:-}" ]; then
  docker build --platform "$MISLEAD_DOCKER_PLATFORM" --iidfile "$tmp/image-id" .
else
  docker build --iidfile "$tmp/image-id" .
fi
image=$(cat "$tmp/image-id")
docker run --rm --network none --entrypoint sh "$image" -c '
  set -eu
  /src/scripts/test-rust.sh
  cmake -S /src -B /tmp/mislead-cmake -DLLVM_CONFIG=/usr/lib/llvm-23/bin/llvm-config
  cmake --build /tmp/mislead-cmake
  ctest --test-dir /tmp/mislead-cmake --output-on-failure
  cmake --install /tmp/mislead-cmake --prefix /tmp/mislead-install
  /tmp/mislead-install/bin/mislead --version
  /usr/lib/llvm-23/bin/clang -O0 -S -emit-llvm /src/examples/demo.c -o /tmp/demo.ll
  /usr/lib/llvm-23/bin/opt -load-pass-plugin /tmp/mislead-install/lib/libmislead_llvm_plugin.so -passes=mislead -verify-each -disable-output /tmp/demo.ll
'
