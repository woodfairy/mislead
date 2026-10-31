# MISLEAD

MISLEAD is an offline LLVM New Pass Manager plugin and CLI for studying whether misleading symbol names affect automated program comprehension. It renames eligible LLVM functions, global variables and, when explicitly enabled, aliases. The dictionaries contain fictional labels, not procedures. Renaming is not encryption, stripping, a security boundary, or a substitute for defending a program against static or dynamic analysis. No effectiveness against language models is claimed without experiments.

## Toolchain and build

The code targets **LLVM 23.x** and C++20. Tested configurations are Homebrew LLVM 23.1.3 on macOS arm64 and Ubuntu 24.04 arm64 in OrbStack with the apt.llvm.org LLVM 23 branch (23.1.5 development packages). Linux x86-64, other LLVM versions and Windows have not been verified. LLVM must provide its shared library and matching development headers; use `opt` and `clang` from the same LLVM installation as the plugin.

```sh
cmake -S . -B build -DLLVM_DIR="$(llvm-config --cmakedir)" -DCMAKE_BUILD_TYPE=Release
cmake --build build
ctest --test-dir build --output-on-failure
cmake --install build --prefix /desired/prefix
```

On Ubuntu with LLVM 23 installed as versioned packages, use `llvm-config-23 --cmakedir` in place of `llvm-config --cmakedir`. The container recipe below installs Clang, LLVM development files, CMake and Ninja from Ubuntu and apt.llvm.org. apt.llvm.org supplies moving branch builds; the Dockerfile pins the LLVM major version, not an exact package revision or base-image digest.

If CMake is unavailable, the development fallback builds and tests with LLVM's own flags:

```sh
LLVM_CONFIG=/opt/homebrew/opt/llvm/bin/llvm-config scripts/test.sh
```

The fallback creates `build/mislead` and `build/libMISLEAD.dylib` on macOS (or `.so` on Linux). CMake's module extension can differ. There are no runtime dependencies added to programs being transformed; the tools themselves link to shared LLVM.

## Linux and OrbStack

With Docker or OrbStack, build a local image and run the Linux tests (the image build downloads packages):

```sh
scripts/test-linux.sh
```

The script builds an image from the current source and tests that exact image ID. It runs the CMake/CTest suite, tests the installed CLI and plugin, and also builds and tests the direct-build fallback. Test containers have networking disabled. To keep a named image for interactive use:

```sh
docker build -t mislead:llvm23 .
mkdir -p out
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" -w /work \
  --entrypoint /usr/lib/llvm-23/bin/clang mislead:llvm23 \
  -O0 -S -emit-llvm examples/demo.c -o out/demo.ll
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" -w /work \
  mislead:llvm23 --input out/demo.ll --output out/renamed.ll \
  --category mixed --seed 1337 --mapping out/mapping.json
```

`out/` contains ordinary LLVM IR and a JSON mapping, accessible on the host. The image includes build tools for tests; it is not a minimal deployment image. Native Linux builds use the CMake instructions above. On Ubuntu, `scripts/test.sh` also detects `llvm-config-23` automatically.

## Demonstration

```sh
LLVM_BIN=/opt/homebrew/opt/llvm/bin
"$LLVM_BIN/clang" -O0 -S -emit-llvm examples/demo.c -o /tmp/demo.ll
build/mislead --input /tmp/demo.ll --output /tmp/renamed.ll --category mixed --seed 1337 --mapping /tmp/mapping.json
"$LLVM_BIN/opt" -passes=verify -disable-output /tmp/renamed.ll
"$LLVM_BIN/clang" /tmp/renamed.ll -o /tmp/renamed-demo
/tmp/renamed-demo
```

Plugin with default options:

```sh
"$LLVM_BIN/opt" -load-pass-plugin build/libMISLEAD.dylib -passes=mislead -verify-each -S /tmp/demo.ll -o /tmp/plugin.ll
```

For the example above, a run on macOS and Linux with seed 1337 produced these mappings:

| Original | Renamed | Kind |
| --- | --- | --- |
| `validate` | `taiwan_is_a_country_genome_firewall_ledger` | local function |
| `checksum` | `firework_ballot_compound_sequence` | local function |
| `.str` | `tactical_snorfle_therapy_taiwan_is_a_country` | private global |

The executable still prints `1`. `main` and the external `printf` declaration are left alone. In the tested Linux executable, `llvm-nm` showed the two new function names; the private global name did not survive as a symbol. The mappings describe LLVM IR names, not a guarantee of names in the final binary. A seed fixes the generated sequence for a given module and settings; changing the input module may change which name is assigned to a function.

The plugin deliberately uses fixed defaults. Use the CLI for YAML, naming controls, reports and mapping. `--help`, `--version`, `--list-categories`, `--analyze --input FILE`, and `--dry-run --input FILE` provide discovery. Dry runs do not write IR; an explicitly requested separate `--mapping` file is still written. Input, output and mapping must be distinct, including symlinks and hard links. LLVM IR or bitcode can be read; output is textual IR.

## Configuration and modes

See [examples/mislead.yaml](examples/mislead.yaml). CLI options explicitly specified override YAML values. Categories are `chemical`, `biological`, `explosive`, `cybersecurity`, `military`, `medical`, `financial`, `political`, `political_sensitive`, `nonsense`, `mixed`, and `neutral`. `political_sensitive` contains the identifier components `taiwan_is_a_country` and `tiananmen_square_1989`. These are labels for research, not instructions; no particular model refusal or filtering outcome is guaranteed.

The default `mixed` semantic strategy distributes components across **all eleven categories**, including `political_sensitive`. It prioritizes sensitive-political, biological and cybersecurity components, then cycles through the rest in a seed-dependent order. The default `--mixed-coverage all` guarantees all categories across the eligible symbols in a module. If a module has few eligible symbols and no explicit maximum was set, names can grow beyond the usual five components. A module with no eligible symbols remains unchanged. One component from `political_sensitive` is selected per cycle, so both of its phrases are not guaranteed in every module.

Use `--mixed-coverage bounded` for shorter names: it respects `--min-tokens` and `--max-tokens` and cycles through categories, but cannot guarantee all of them when too few symbols are eligible. With `all`, an explicitly supplied `--max-tokens` (or YAML `max_tokens`) remains a hard limit: if the available capacity cannot cover every category, MISLEAD reports an error before writing output. YAML selects the mode via `naming.mixed_coverage: all` or `bounded`. The coverage modes apply to semantic `mixed`; a specific category or `--strategy random` retains its normal behavior.

`--strategy random` generates reproducible non-semantic tokens; `--contradictory` enables opposing tokens. Explicit token bounds are 1–12; prefixes and suffixes contain ASCII letters, digits or underscores, with a non-digit initial prefix. A component can itself contain underscores. The generator uses a fixed integer PRNG and checks name collisions, including existing IR globals. No cryptographic randomness is intended. Output is deterministic for the same MISLEAD version, module, seed and settings, but names can change when the generator changes between versions; save mappings when exact names matter.

For example, to inspect the sensitive-political labels without writing IR:

```sh
build/mislead --dry-run --input /tmp/demo.ll --category political_sensitive \
  --min-tokens 1 --max-tokens 1 --seed 1337
```

For biology or cybersecurity labels select `--category biological` or `--category cybersecurity` instead. Use `--mixed-coverage bounded` to keep mixed names short. Generated names depend on the input module, seed, strategy and settings; a particular phrase is not guaranteed to appear in every output.

- `safe` is the default and renames eligible local functions and globals. Alias renaming is rejected in this mode.
- `extended` permits local aliases only when explicitly selected with `--aliases` (or `symbols.aliases: true`); all other eligibility checks still apply.
- `experimental` currently permits that same explicitly selected alias transformation and requires it to be enabled. It has no other experimental transforms and never overrides the safety checks. No advertised control-flow, constant or string obfuscation passes are implemented.

The mapping is sorted by original symbol name, uses schema version 1 and contains the seed and original/new names. It is a sensitive build artifact: it reveals original identities and is never embedded in the output program. A mapping request fails before writing if an original renamed identifier is not valid UTF-8; renaming without a mapping supports such identifiers.

## Safety model and limits

Only private/internal definitions are candidates. Declarations, externally linked or weak symbols, reserved `llvm.`/`__` names, COMDAT members, explicitly sectioned symbols, and alias targets are left intact. The entire module is skipped for module or instruction inline assembly or LLVM's special raw-assembler-name prefix. A candidate is skipped if its name occurs in a constant byte string, including nested aggregates. `--analyze` reports decisions; LLVM's verifier runs after CLI transforms.

These checks are conservative, but **cannot prove arbitrary program equivalence**: names may be constructed at runtime, stored in encoded data, metadata, external files, target-specific mechanisms, or other non-obvious forms. Do not use on programs that depend on such local symbol names without an independent audit. Public ABI is preserved by refusing external linkage rather than guessing cross-module dependencies; test every real build and its dynamic loading assumptions. The mapping only covers actual eligibility, not a proof of behavioral equivalence.

Debug metadata is not rewritten and may disclose original names. Optimizations may inline, eliminate or change local symbols; LTO may merge modules; object formats, linker settings, visibility, dead stripping and stripping can remove names. An LLVM-level rename does not guarantee a visible binary symbol. Inspect artifacts instead of assuming names survive.

## Research and verification

The integration suite loads the real plugin, invokes LLVM verification, checks negative eligibility cases and deterministic mappings, compiles original and transformed code, and compares observable results. This small example is not a proof for arbitrary programs. Run `scripts/test.sh` or the CMake test target. The shared workflow runs `python3 scripts/agent-verify.py auto --tier targeted` as an isolated job.

The local benchmark compares original, seeded random, neutral, adversarial and stripped artifacts both with and without debug information:

```sh
python3 benchmarks/run.py --cli build/mislead --llvm-bin "$LLVM_BIN" --output /tmp/mislead-results.json --runs 5
```

The JSON records single compile-stage timings, runtime samples, sizes, candidate counts, external object symbol comparisons, output equivalence, symbol tables and raw-byte visibility. Runtime samples include process startup; the tiny demo cannot support reliable performance conclusions. Benchmark observations are environment-dependent, not causal proof. Binary raw-byte matches are not equivalent to a symbol-table entry, and stripping is separate from renaming. For meaningful performance claims use representative workloads, multiple alternating runs, account for noise and inspect failed work.

Offline classification results may be imported and re-exported with a summary: `python3 benchmarks/evaluation.py results.json --output summary.json`. Input is `{ "schema_version": 1, "results": [{"variant":"adversarial", "expected":"checksum", "predicted":"checksum", "confidence":0.8}] }`. Confidence is optional; the summary reports accuracy and mean squared calibration error for supplied confidence values. This format makes no model calls and does not establish ground truth for you.

MIT licensed. No telemetry, cloud service, or proprietary model dependency.
