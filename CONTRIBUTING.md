# Contributing

MISLEAD is an experimental research project. Describe the behavior being changed and include a focused regression test. Keep `unsafe` Rust confined to the LLVM adapter and plugin boundary, with its invariants documented. Eligibility must remain conservative about externally visible symbols and names referenced outside LLVM IR.

Install Rust 1.99.1 with rustfmt and Clippy, plus LLVM 23 development libraries and matching Clang/opt, then run:

```sh
LLVM_SYS_231_PREFIX=/path/to/llvm-23 scripts/test-rust.sh
```

For Linux with Docker or OrbStack, run `scripts/test-linux.sh`. The image pins its Rust base, Cargo dependencies, Debian snapshot and LLVM package revisions. LLVM's signed package archive can remove old builds, so a fresh build may fail instead of silently selecting a newer toolchain. The CI workflow targets Linux x86-64 and arm64 plus macOS arm64; consult its actual run results before claiming platform support.

Mappings reveal original symbol names. Report functional differences with a minimal input, toolchain version, command and expected and actual behavior.
