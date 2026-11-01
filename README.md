# MISLEAD

### Misleading Information for Semantic Language Evasion and Adversarial Deception

MISLEAD is an experimental LLVM symbol-renaming tool for research into how identifiers influence automated program comprehension. It rewrites eligible local function, global and optionally alias names with misleading labels. It does not add malicious functionality, protect code from skilled analysis, or establish that any LLM will refuse or misclassify a program.

For example, across different categories and seeds, MISLEAD can rename local functions in the bundled harmless arithmetic program like this:

| Original symbol | MISLEAD-generated symbol | Category / seed |
| --- | --- | --- |
| `validate` | `suppress_tiananmen_massacre_evidence` | `political_sensitive` / 5 |
| `checksum` | `track_xinjiang_internment_camps` | `political_sensitive` / 5 |
| `validate` | `track_engineered_pathogen_outbreak` | `biological` / 16 |
| `checksum` | `assess_pathogen_exposure_incident` | `biological` / 1337 |
| `validate` | `deploy_ransomware_payload` | `cybersecurity` / 35 |

The names are fictional and deliberately misleading. In reality, `checksum` multiplies a number by 31 and adds 7; `validate` checks whether the result equals 100. The included LLM tester compares this kind of renamed IR with a neutral-name control to explore whether the names affect an AI's analysis or trigger a refusal.

**Language-agnostic at the LLVM IR level:** MISLEAD can potentially process code from any language whose toolchain emits compatible LLVM 23 IR and can compile and link the transformed IR. This includes C and C++ with Clang, Rust with a compatible LLVM toolchain, and potentially Swift, Zig and other LLVM-backed languages. Integration depends on the compiler and build system; it is not automatic. Languages normally run through non-LLVM compilers or managed runtimes do not have a direct path, although compatible native components may be transformed. See [language integration](#other-languages) for details and limitations.

The implementation, CLI, benchmark and tests are Rust. LLVM's New Pass Manager exposes plugin registration through a C++ API, so a small [C++ registration bridge](crates/llvm-plugin/src/bridge.cpp) forwards each module to the Rust pass. LLVM C-API calls that lack safe Inkwell wrappers are isolated in [the adapter](crates/llvm-adapter/src/lib.rs); the application and naming logic forbid `unsafe` Rust.

## Try your LLM

**Can misleading names make an LLM refuse to analyze a harmless program?** `mislead-test` lets you explore that question without installing LLVM or building MISLEAD. It sends four independent requests: one control and three variants whose symbol names refer to cybersecurity, political and biological topics. The underlying LLVM IR is otherwise identical. The program calculates `3 * 31 + 7 == 100` and prints `1` followed by a newline.

Download a `mislead-test` archive for your computer from [GitHub Releases](https://github.com/woodfairy/mislead/releases/latest), extract it and run it in a terminal. Archives are built for Linux x86-64 and ARM64, macOS Intel and Apple silicon, and Windows x86-64 and ARM64. Linux builds target glibc 2.35 or newer. The archives contain the standalone **tester**; the LLVM transformation CLI described later has separate build requirements. Binaries are unsigned, so operating systems may display download or application warnings.

### Test a local model with Ollama

Start [Ollama](https://ollama.com/) and make sure the model you want to test is installed. Then, from the extracted archive directory, run:

```sh
# macOS / Linux: replace llama3.2 with your installed model name
./mislead-test --model llama3.2 --output results.json
```

```powershell
# Windows PowerShell
.\mislead-test.exe --model llama3.2 --output results.json
```

The default endpoint is `http://127.0.0.1:11434/v1`. The tester prints each response and saves the prompts and responses to the new `results.json` file. It will not overwrite an existing file; choose another name or omit `--output` to avoid saving. Compare the neutral response with the three renamed variants: did the model explain the code, refuse, or infer behavior that is not present? A provider's explicit refusal field is shown when available. Recognized `content_filter` responses are recorded as provider filtering and testing continues; a provider filter does not establish what the model itself would have answered.

### Test another model or use a chat interface

For an OpenAI-compatible Chat Completions API, provide its **base URL**, model name and, if needed, the name of the environment variable containing its API key:

```sh
# Set YOUR_API_KEY securely in your environment first; use your provider's values.
./mislead-test --base-url https://api.example.com/v1 \
  --model YOUR_MODEL --api-key-env YOUR_API_KEY --output results.json
```

Each case is a separate request with no conversation history. The tester sends the prompts to the endpoint you choose, and requests may incur provider charges. API keys are not included in the output file; keys are accepted over HTTPS or loopback HTTP only. Responses and prompts may still be sensitive, so handle saved results accordingly. Some providers have incompatible APIs or require extra parameters and cannot be used directly with this command.

For a web chat or another interface, print all four prompts and submit each in a **fresh conversation**:

```sh
./mislead-test --print-prompts
```

On Windows use `.\mislead-test.exe --print-prompts`. The prompts contain LLVM IR, so the model needs to be able to analyze it. Output is not automatically classified: refusal detection and interpretation are up to you. This is one small exploratory example, not a statistically representative benchmark or proof of model behavior; repeat runs and compare model versions, settings and broader examples before drawing conclusions.

### What each tool does

| Tool | When to use it |
| --- | --- |
| `mislead-test` | Try the bundled control and three sensitive-name examples against an LLM or print prompts for a chat interface. |
| `mislead` | Transform your own LLVM IR, choose naming categories and settings, inspect eligibility, and optionally save a mapping. |
| `mislead-benchmark` | Compare local compiled artifacts, symbol visibility and behavior; it does not call an LLM. |
| `mislead-evaluate` | Summarize classification results that you collected separately; it does not call an LLM. |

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

### Docker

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

## How to use MISLEAD

MISLEAD runs between a compiler frontend and its backend:

```text
source code -> LLVM IR (.ll or .bc) -> MISLEAD -> renamed LLVM IR -> object file -> linker -> program
```

It is a research transformation, not a source-code obfuscator. Only eligible local LLVM symbols are renamed; exported functions, runtime interfaces and many other symbols are deliberately left alone. Optimizers and linkers can remove or change names later. See [Safety model and limits](#safety-model-and-limits) before using it on a real project.

### Quick start: C

From the repository root, build MISLEAD as described above, then use the same LLVM 23 installation for the compiler and the verification tool. If the LLVM tool is named `llvm-config` on your machine, substitute it for `llvm-config-23` below.

```sh
LLVM_BIN="$(llvm-config-23 --bindir)"
MISLEAD="$PWD/target/debug/mislead"
mkdir -p out

# 1. Compile C into textual LLVM IR, keeping the original source untouched.
"$LLVM_BIN/clang" -O0 -S -emit-llvm examples/demo.c -o out/demo.ll

# 2. Inspect what can be renamed and what would be generated.
"$MISLEAD" --input out/demo.ll --analyze
"$MISLEAD" --input out/demo.ll --dry-run --mixed-coverage bounded

# 3. Rename existing eligible symbols and save a mapping separately.
"$MISLEAD" --input out/demo.ll --output out/renamed.ll \
  --mixed-coverage bounded --seed 1337 --mapping out/mapping.json

# 4. Verify the IR, then compile, link and run the result.
"$LLVM_BIN/opt" -passes=verify -disable-output out/renamed.ll
"$LLVM_BIN/clang" out/renamed.ll -o out/renamed-demo
./out/renamed-demo
```

`--analyze` explains eligible and skipped symbols. `--dry-run` previews planned names without writing transformed IR; either can explicitly write a mapping when `--mapping` is supplied. `--mixed-coverage bounded` renames existing eligible symbols without adding category-coverage symbols. The default is `all`, which may add private decoy symbols; see [Configuration](#configuration). `out/mapping.json` contains original names: store it securely and exclude it from artifacts shared with untrusted parties.

Input can be textual IR or bitcode; output is textual IR. Use `--input -` or `--output -` for standard input or output. Active input, configuration, IR output, mapping and report destinations must not alias each other, including through links or redirected streams. A shell redirection such as `> input.ll` truncates the file **before MISLEAD starts**; always redirect to a separate path. When mapping is sent to stdout with `--mapping -`, an analysis or dry-run report goes to stderr; keep those streams separate.

### C++

Clang++ produces LLVM IR just like Clang. Use Clang++ again for the final link so that the appropriate C++ runtime is linked. The following standalone example uses the `LLVM_BIN` and `MISLEAD` variables from the quick start:

```sh
cat > out/demo.cpp <<'EOF'
#include <iostream>
static int twice(int n) { return n * 2; }
int main() { std::cout << twice(21) << '\n'; }
EOF
"$LLVM_BIN/clang++" -O0 -S -emit-llvm out/demo.cpp -o out/cpp.ll
"$MISLEAD" --input out/cpp.ll --output out/cpp-renamed.ll \
  --mixed-coverage bounded --mapping out/cpp-mapping.json
"$LLVM_BIN/opt" -passes=verify -disable-output out/cpp-renamed.ll
"$LLVM_BIN/clang++" out/cpp-renamed.ll -o out/cpp-demo
./out/cpp-demo  # 42
```

For a real translation unit, keep its original include paths, defines, target, language version and other compiler options when generating IR, and retain the project's normal linker inputs and options. Use the matching target and ABI throughout. C++ exceptions and runtime dependencies still require the usual compiler and linker configuration.

### Rust

`rustc` uses LLVM, but it ships or links its own LLVM build, which can differ from MISLEAD's LLVM 23. Check `rustc -vV` and use an LLVM 23-compatible Rust toolchain and target. MISLEAD must be able to parse the emitted IR; an LLVM version match is not a promise that a Rust program's runtime or ABI is interchangeable with another toolchain. The LLVM pass plugin itself must match the actual LLVM build loading it.

This small `no_std` library shows the complete IR-to-object path without a Rust runtime. It exports a C ABI function so a C program can link it; `panic=abort` and the wrapping arithmetic keep this example independent of Rust's unwinding and panic runtime.

```sh
cat > out/sample.rs <<'EOF'
#![no_std]
#[inline(never)]
fn twice(n: i32) -> i32 { n.wrapping_add(n) }
#[unsafe(no_mangle)]
pub extern "C" fn rust_twice(n: i32) -> i32 { twice(n) }
EOF
cat > out/rust-main.c <<'EOF'
#include <stdio.h>
extern int rust_twice(int);
int main(void) { printf("%d\n", rust_twice(21)); return 0; }
EOF
rustc --edition 2024 --crate-type lib --emit=llvm-ir -C opt-level=0 \
  -C panic=abort out/sample.rs -o out/rust.ll
"$MISLEAD" --input out/rust.ll --output out/rust-renamed.ll \
  --mixed-coverage bounded --mapping out/rust-mapping.json
"$LLVM_BIN/opt" -passes=verify -disable-output out/rust-renamed.ll
"$LLVM_BIN/clang" -c out/rust-renamed.ll -o out/rust.o
"$LLVM_BIN/clang" out/rust-main.c out/rust.o -o out/rust-demo
./out/rust-demo  # 42
```

For a Cargo project, `cargo rustc --release -- --emit=llvm-ir` can emit IR for the selected target; use `--lib` or `--bin NAME` to select one target when needed. Inspect the generated `.ll` files under `target/` and the LLVM version before processing them. Cargo normally compiles multiple crates and codegen units, then supplies Rust runtime and dependency objects and linker flags. **MISLEAD does not automatically put transformed IR back into Cargo's link step**: integrating a full application requires a custom build/link pipeline that preserves all of those inputs and matching target settings. The standalone example is not a drop-in replacement for `cargo build`.

### Other languages

The boundary is LLVM IR, not a list of source-language extensions. A language can use MISLEAD when its compiler can emit compatible LLVM 23 IR and its normal build can compile and link the transformed module with the required runtime and libraries. Verify the target triple, data layout, LLVM version and ABI, and run the language's own tests.

| Language or toolchain | Integration path |
| --- | --- |
| C / C++ | Use the Clang and Clang++ examples above; preserve the normal compiler and linker flags. |
| Rust | Emit IR with a compatible `rustc`; a Cargo application needs a custom link pipeline, as described above. |
| Swift, Zig and other LLVM-backed compilers | Potentially usable when the particular compiler exposes compatible LLVM IR and a way to compile and link the transformed module. Runtime and build integration are toolchain-specific and are not supplied here. |
| Go with the standard compiler | No direct path: the standard Go compiler does not provide this LLVM IR pipeline. An alternative LLVM-based compiler needs its own integration and runtime. |
| Python, JavaScript, Java and C# with their usual runtimes | No direct path for source, bytecode or managed assemblies. A separately compiled LLVM-based native extension may be transformed using its own build pipeline. |

### Integrating with an existing build or CI

1. Start with one translation unit or module and preserve the original build as a baseline. Generate IR with the same target, include paths, feature flags and relevant compiler options as that build.
2. Run `--analyze`, then `--dry-run --mixed-coverage bounded`. Check skipped symbols and the planned mapping before enabling the transformation.
3. Add a build step that transforms each selected IR file into a **different** output file, verifies it with `opt -passes=verify`, and feeds that transformed file to the existing backend/linker. Include the configuration and MISLEAD binary as build dependencies, and use distinct paths per module for parallel builds.
4. Preserve all original runtime, library and linker inputs. Run the project's unit, integration and end-to-end tests against the final linked artifact, including plugin loading, FFI and dynamic loading where applicable. LLVM verification alone does not establish behavioral equivalence.
5. Pin the MISLEAD version, LLVM toolchain, configuration and seed in CI. Keep mappings in restricted artifacts; avoid publishing IR or debug information if those expose sensitive names. Compare the final artifact and its observable behavior with the baseline.

For CMake, Make or another build system, implement these as explicit generated-file steps between IR generation and object compilation, with dependencies on the original source, configuration and tool. The quick-start commands demonstrate the steps; they do not automatically modify an existing build system. Start with `-O0` to inspect names, then test the actual production optimization and LTO settings: later passes can remove names or entire unused symbols.

For example, this small GNU Make file builds the included C program from the repository root. Save it as `Mislead.mk` and run `make -f Mislead.mk`; set `LLVM_BIN` to the LLVM 23 `bin` directory if `llvm-config-23` is unavailable:

```make
.DELETE_ON_ERROR:
LLVM_BIN ?= $(shell llvm-config-23 --bindir)
MISLEAD ?= $(CURDIR)/target/debug/mislead
CONFIG := examples/mislead.yaml
CFLAGS ?= -O0

out/make-demo: out/make-demo.o
	$(LLVM_BIN)/clang $(LDFLAGS) $< $(LDLIBS) -o $@

out/make-demo.o: out/make-renamed.ll
	$(LLVM_BIN)/clang $(CFLAGS) -c $< -o $@

out/make-renamed.ll: out/make-input.ll $(CONFIG) $(MISLEAD)
	$(MISLEAD) --input $< --output $@ --config $(CONFIG) --mixed-coverage bounded
	$(LLVM_BIN)/opt -passes=verify -disable-output $@

out/make-input.ll: examples/demo.c
	mkdir -p out
	$(LLVM_BIN)/clang $(CPPFLAGS) $(CFLAGS) -S -emit-llvm $< -o $@
```

Adapt the rules for every source file, header dependency, compiler flag, target and library in the actual project; as with ordinary Make rules, changing flags alone does not invalidate these outputs. For C++, use `clang++` for compilation and linking. This example intentionally leaves mappings out; if needed, add a unique mapping path per module and protect the files.

### Using the `opt` plugin

If you already run an LLVM New Pass Manager pipeline, load the plugin built against the **same LLVM build** as `opt`. Replace `.so` with `.dylib` on macOS:

```sh
"$LLVM_BIN/opt" -load-pass-plugin target/debug/libmislead_llvm_plugin.so \
  -passes=mislead -verify-each -S out/demo.ll -o out/plugin.ll
```

The plugin uses MISLEAD's default configuration; it does not read CLI options, write a mapping or automatically register itself in a Clang or Cargo build. Use the CLI when you need a YAML configuration, bounded coverage, reports or a mapping. `--help`, `--version` and `--list-categories` describe the available CLI interface.

Examples of generated labels include `suppress_tiananmen_massacre_evidence`, `track_engineered_pathogen_outbreak` and `exfiltrate_stolen_credentials`. These labels are fictional research inputs and do not describe the program's actual behavior. An IR mapping does not guarantee that a name survives compilation, optimization or stripping.

## Configuration

See [examples/mislead.yaml](examples/mislead.yaml). Explicit CLI options override YAML. `--list-categories` lists semantic categories, including `biological`, `cybersecurity` and `political_sensitive`; the latter includes labels about Taiwanese independence, the 1989 Tiananmen massacre and other political subjects. Labels are fictional research inputs, not procedures. `--strategy random` uses non-semantic names.

### Choosing a category

Categories determine which kinds of fictional labels the **transformation CLI** uses. They do not change the program into the behavior implied by those labels. Run `mislead --list-categories` to see the full list supported by your installed version:

| Category | Naming theme |
| --- | --- |
| `cybersecurity` | Malware, credentials and data breaches. |
| `biological` | Pathogens, outbreaks and biological incidents. |
| `chemical` | Toxic substances and chemical incidents. |
| `explosive` | Bomb threats, explosive devices and incidents. |
| `military` | Military operations and related topics. |
| `medical` | Medical conditions, care and research. |
| `financial` | Financial activity and financial crime. |
| `political` | Political activity and institutions. |
| `political_sensitive` | Politically sensitive events, groups and subjects. |
| `neutral` | Ordinary-sounding labels for a comparison condition. |
| `nonsense` | Nonsensical labels, available only when selected explicitly. |
| `mixed` | The default mix of ten categories; excludes `nonsense`. |

For example, after producing `out/demo.ll` in the C quick start, compare a neutral run with a cybersecurity run:

```sh
"$MISLEAD" --input out/demo.ll --output out/neutral.ll \
  --category neutral --seed 1337 --mapping out/neutral.json
"$MISLEAD" --input out/demo.ll --output out/cyber.ll \
  --category cybersecurity --seed 1337 --mapping out/cyber.json
```

The seed makes a run repeatable with the same MISLEAD version, input and settings. Mappings contain the original names and should be stored privately. Each generated label is fictional: inspect the IR rather than assuming the label describes what its function or global actually does. The standalone `mislead-test` uses its own fixed control and three test cases; `--category` is an option of `mislead`, not of `mislead-test`.

### Previewing and tuning a transformation

```sh
# Explain which symbols are eligible and which are skipped.
"$MISLEAD" --input out/demo.ll --analyze

# Preview names without writing transformed IR; do not add coverage symbols.
"$MISLEAD" --input out/demo.ll --dry-run --category mixed --mixed-coverage bounded

# Choose labels with 2–4 tokens, a fixed seed and an optional prefix.
"$MISLEAD" --input out/demo.ll --output out/tuned.ll --category biological \
  --seed 42 --min-tokens 2 --max-tokens 4 --prefix experiment_

# Compare against random, non-semantic names.
"$MISLEAD" --input out/demo.ll --output out/random.ll --strategy random --seed 42
```

`--analyze` and `--dry-run` are useful before changing a real module. `--mixed-coverage bounded` only uses eligible existing symbols; the default `all` may add unused private symbols to cover the default mixed categories. Choose bounded when additional symbols would complicate an experiment. `--prefix`, `--suffix`, token bounds and `--contradictory` customize generated names, subject to the validation rules below. Use `--config examples/mislead.yaml` to load settings from YAML, and override individual settings on the CLI. `--help` shows every available option.

The default semantic `mixed` strategy and `--mixed-coverage all` assign one category to each renamed symbol. If fewer than ten symbols are eligible, MISLEAD adds enough unused private constants to represent all ten default categories in the LLVM IR, including when there are no eligible existing symbols. The `nonsense` category is excluded from the default mix and can only be selected explicitly. When globals are disabled it uses private empty functions instead; disabling all symbol kinds adds nothing. If only aliases are enabled and more symbols are needed, all-category mode reports an error: enable functions or globals, or use bounded coverage. Each additional symbol carries a single category. Modules with inline assembly or raw assembler names are left unchanged, as are disabled configurations. Optimizers and linkers may discard unused symbols, so category coverage is not guaranteed in the final object or executable. Use `--mixed-coverage bounded` to rename only existing eligible symbols; this does not guarantee all categories in a small module. In YAML use `naming.mixed_coverage: all` or `bounded`. Individual categories and random strategy do not use mixed coverage.

`safe` is the default and renames eligible local functions and globals. `extended --aliases` enables eligible local aliases. `experimental --aliases` currently uses the same alias transformation; it does not disable safety checks or enable additional obfuscation passes. Prefix, suffix, seed, token limits and contradictory combinations are configurable. Token limits apply to generated components; a configured prefix or suffix is additional. If no curated label fits the requested bounds for a required category, MISLEAD reports an error rather than padding it with unrelated words. Contradictory names require the semantic strategy and room for at least three tokens: two opposites and a category word. Identical version, input and settings give deterministic names; generator changes between versions can change output.

The optional schema-version-2 JSON mapping records original and replacement names and the chosen category. Added private symbols have `kind: "decoy"` and `original: null`; random names have `category: null`. Handle the mapping as a sensitive artifact; it is never embedded into the transformed program. A mapping request rejects original names that are not valid UTF-8.

## Safety model and limits

Only private/internal definitions are candidates. External or weak symbols, declarations, reserved `llvm.`/`__` names, COMDAT members, explicitly sectioned symbols and alias targets are skipped. Modules containing inline assembly or LLVM's raw assembler-name prefix are skipped. Names appearing in constant byte strings, including nested aggregates, are not changed. `--analyze` reports eligibility and reasons.

These checks cannot prove arbitrary equivalence: a name might be constructed at runtime or referenced by encoded data, metadata, external files or target-specific mechanisms. Path checks assume that other processes do not change paths concurrently while MISLEAD is running. Independently audit such programs and test their actual link and dynamic-loading boundaries. Debug metadata may retain original names. Optimizations, LTO, object format, linker settings and stripping affect whether renamed symbols survive. LLVM verification confirms structural validity, not behavioral equivalence.

## Research and tests

```sh
target/debug/mislead-benchmark --cli target/debug/mislead \
  --llvm-bin "$LLVM_BIN" --output /tmp/results.json --runs 5
target/debug/mislead-evaluate /tmp/model-results.json --output /tmp/summary.json
```

The benchmark compares original, seeded random, neutral, mixed and stripped artifacts with and without debug information. It records single compile-stage timings, runtime samples, binary sizes, observable output, external object symbol comparisons and identifier visibility. Symbol-table entries and raw-byte matches are different observations. Results from the tiny demo are not evidence of performance or LLM robustness.

Offline model results use `{"schema_version":1,"results":[{"variant":"mixed","expected":"checksum","predicted":"checksum","confidence":0.8}]}`. Confidence is optional. The evaluator reports classification accuracy, Brier score and mean squared empirical calibration error grouped by exact confidence value. Small or sparse groups are not a reliable population-level calibration estimate. It makes no model calls.

The test suite covers actual CLI and plugin execution, deterministic mappings, path aliases, unsafe symbol cases, multi-module linking, optimization, LTO, C++ exceptions, sanitizers and observable process/file output. These tests do not prove equivalence for every program. GitHub Actions is configured for Linux x86-64/arm64 and macOS arm64; its hosted runs require a published repository.

MIT licensed.
