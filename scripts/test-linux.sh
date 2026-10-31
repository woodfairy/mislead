#!/bin/sh
# Build an isolated snapshot and run its CMake/LLVM tests on Linux (OrbStack or Docker).
set -eu
tmp=$(mktemp -d "${TMPDIR:-/tmp}/mislead-linux.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
docker build --iidfile "$tmp/image-id" .
image=$(cat "$tmp/image-id")
docker run --rm --network none --entrypoint ctest "$image" --test-dir /src/build --output-on-failure
docker run --rm --network none --entrypoint sh "$image" -c '
  set -eu
  cmake --install /src/build --prefix /tmp/mislead-install
  /tmp/mislead-install/bin/mislead --version
  /usr/lib/llvm-23/bin/clang -O0 -S -emit-llvm /src/examples/demo.c -o /tmp/demo.ll
  /usr/lib/llvm-23/bin/opt -load-pass-plugin /tmp/mislead-install/lib/libMISLEAD.so -passes=mislead -verify-each -disable-output /tmp/demo.ll
  mkdir /tmp/llvm-shim
  printf "#!/bin/sh\necho 18.1.0\n" > /tmp/llvm-shim/llvm-config
  chmod +x /tmp/llvm-shim/llvm-config
  env -u LLVM_CONFIG PATH="/tmp/llvm-shim:$PATH" BUILD_DIR=/tmp/mislead-direct /src/scripts/test.sh
'
