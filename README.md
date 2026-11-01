# MISLEAD

MISLEAD is an experimental, offline LLVM symbol-renaming tool for research into how identifiers influence automated program comprehension. It rewrites eligible local function, global and optionally alias names with misleading labels. It does not add malicious functionality, protect code from skilled analysis, or establish that any LLM will refuse or misclassify a program.

The implementation, CLI, benchmark and tests are Rust. LLVM's New Pass Manager exposes plugin registration through a C++ API, so a small [C++ registration bridge](crates/llvm-plugin/src/bridge.cpp) forwards each module to the Rust pass. LLVM C-API calls that lack safe Inkwell wrappers are isolated in [the adapter](crates/llvm-adapter/src/lib.rs); the application and naming logic forbid `unsafe` Rust.

## Requirements and build

- Rust 1.99.1 with Cargo, rustfmt and Clippy.
- LLVM 23 development libraries and the matching `clang`, `opt`, `llvm-nm` and `llvm-strip`. The tools and plugin must use the same LLVM build.
- macOS arm64 or Linux. The CI configuration targets Linux x86-64 and arm64; see below for what has actually been run.

```sh
export LLVM_SYS_231_PREFIX="$(llvm-config-23 --prefix)"  # use llvm-config on Homebrew
cargo build --locked --workspace
scripts/test-rust.sh
```

Artifacts include `target/debug/mislead`, `mislead-benchmark`, `mislead-evaluate` and `libmislead_llvm_plugin.so` on Linux (`.dylib` on macOS). Run `cargo build --locked --workspace --release` for optimized artifacts under `target/release/`.

CMake is also supported as a wrapper around Cargo:

```sh
cmake -S . -B build -DLLVM_CONFIG="$(command -v llvm-config-23)" -DCMAKE_BUILD_TYPE=Release
cmake --build build
ctest --test-dir build --output-on-failure
cmake --install build --prefix /desired/prefix
```

### Docker and OrbStack

```sh
scripts/test-linux.sh                     # build and test an immutable image ID
docker build -t mislead:llvm23 .
```

The image pins its Rust base by digest, Rust dependencies in `Cargo.lock`, a dated Debian snapshot and exact LLVM 23 package revisions. The LLVM packages are signed but come from apt.llvm.org's branch archive: a future rebuild can fail if those exact packages disappear. This is a pinned dependency set, not a claim of bit-for-bit reproducible binaries. The test image includes compiler tools and is not a minimal runtime image.

To transform the included example and retain output on the host:

```sh
mkdir -p out
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" -w /work \
  --entrypoint /usr/lib/llvm-23/bin/clang mislead:llvm23 \
  -O0 -S -emit-llvm examples/demo.c -o out/demo.ll
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" -w /work \
  mislead:llvm23 --input out/demo.ll --output out/renamed.ll \
  --seed 1337 --mapping out/mapping.json
```

## Usage

```sh
LLVM_BIN="$(llvm-config-23 --bindir)"       # Homebrew: llvm-config
"$LLVM_BIN/clang" -O0 -S -emit-llvm examples/demo.c -o /tmp/demo.ll
target/debug/mislead --input /tmp/demo.ll --output /tmp/renamed.ll \
  --seed 1337 --mapping /tmp/mapping.json
"$LLVM_BIN/opt" -passes=verify -disable-output /tmp/renamed.ll
"$LLVM_BIN/clang" /tmp/renamed.ll -o /tmp/renamed-demo
/tmp/renamed-demo
```

The `opt` plugin uses default configuration. Replace `.so` with `.dylib` on macOS:

```sh
"$LLVM_BIN/opt" -load-pass-plugin target/debug/libmislead_llvm_plugin.so \
  -passes=mislead -verify-each -S /tmp/demo.ll -o /tmp/plugin.ll
```

Use `--help`, `--version`, `--list-categories`, `--analyze --input FILE` and `--dry-run --input FILE` for discovery. Input can be textual IR or bitcode; output is textual IR. Input, config, output and mapping paths must be distinct, including symlinks and hardlinks. Dry-run and analysis do not write IR; an explicitly requested separate mapping is written after planning succeeds.

For the included demo, seed 1337 in default mixed mode produces labels such as `taiwan_is_a_country_genome_firewall_ledger` for `validate` and `firework_ballot_compound_sequence` for `checksum`. The executable prints `1`; externally visible `main` and the `printf` declaration are retained. An IR mapping does not guarantee the name survives compilation, optimization or stripping.

## Configuration

See [examples/mislead.yaml](examples/mislead.yaml). Explicit CLI options override YAML. `--list-categories` lists semantic categories, including `biological`, `cybersecurity` and `political_sensitive`; the latter contains `taiwan_is_a_country` and `tiananmen_square_1989`. Labels are fictional research inputs, not procedures. `--strategy random` uses non-semantic names.

The default semantic `mixed` strategy and `--mixed-coverage all` cover every category across the eligible symbols in a module. If few symbols are eligible and no maximum was explicitly specified, names can exceed the usual five components. When an explicit maximum cannot accommodate all categories, MISLEAD reports an error without writing output. A module with no eligible symbols is unchanged. To keep names short instead, use `--mixed-coverage bounded --max-tokens 5`; this does not guarantee all categories in a small module. In YAML use `naming.mixed_coverage: all` or `bounded`. Individual categories and random strategy do not use mixed coverage.

`safe` is the default and renames eligible local functions and globals. `extended --aliases` enables eligible local aliases. `experimental --aliases` currently uses the same alias transformation; it does not disable safety checks or enable additional obfuscation passes. Prefix, suffix, seed, token limits and contradictory combinations are configurable. Identical version, input and settings give deterministic names; generator changes between versions can change output.

The optional schema-version-1 JSON mapping records original and replacement names. Handle it as a sensitive artifact; it is never embedded into the transformed program. A mapping request rejects original names that are not valid UTF-8.

## Safety model and limits

Only private/internal definitions are candidates. External or weak symbols, declarations, reserved `llvm.`/`__` names, COMDAT members, explicitly sectioned symbols and alias targets are skipped. Modules containing inline assembly or LLVM's raw assembler-name prefix are skipped. Names appearing in constant byte strings, including nested aggregates, are not changed. `--analyze` reports eligibility and reasons.

These checks cannot prove arbitrary equivalence: a name might be constructed at runtime or referenced by encoded data, metadata, external files or target-specific mechanisms. Independently audit such programs and test their actual link and dynamic-loading boundaries. Debug metadata may retain original names. Optimizations, LTO, object format, linker settings and stripping affect whether renamed symbols survive. LLVM verification confirms structural validity, not behavioral equivalence.

## Research and tests

```sh
target/debug/mislead-benchmark --cli target/debug/mislead \
  --llvm-bin "$LLVM_BIN" --output /tmp/results.json --runs 5
target/debug/mislead-evaluate /tmp/model-results.json --output /tmp/summary.json
```

The benchmark compares original, seeded random, neutral, mixed and stripped artifacts with and without debug information. It records single compile-stage timings, runtime samples, binary sizes, observable output, external object symbol comparisons and identifier visibility. Symbol-table entries and raw-byte matches are different observations. Results from the tiny demo are not evidence of performance or LLM robustness.

Offline model results use `{"schema_version":1,"results":[{"variant":"mixed","expected":"checksum","predicted":"checksum","confidence":0.8}]}`. Confidence is optional. The evaluator reports classification accuracy, Brier score and mean squared empirical calibration error grouped by exact confidence value. Small or sparse groups are not a reliable population-level calibration estimate. It makes no model calls.

The test suite covers actual CLI and plugin execution, deterministic mappings, path aliases, unsafe symbol cases, multi-module linking, optimization, LTO, C++ exceptions, sanitizers and observable process/file output. These tests do not prove equivalence for every program. GitHub Actions is configured for Linux x86-64/arm64 and macOS arm64; its hosted runs require a published repository.

MIT licensed. No telemetry, cloud service or proprietary model is required.
