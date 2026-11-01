# Project verification workflow

The project implementation, benchmark and tests are Rust. `scripts/test-rust.sh` is the portable local check: it builds the LLVM pass plugin, runs the workspace tests, checks formatting and runs Clippy. LLVM 23, Rust, rustfmt and Clippy must be installed. `scripts/test-linux.sh` runs the same checks in an isolated Docker image and also checks the CMake build and installation.

For contributors who use the shared Codex/Claude agent-toolkit scheduler, set `AGENT_TOOLKIT` to your local toolkit checkout and use `scripts/agent-verify auto --tier targeted`. The wrapper runs the external scheduler; no scheduler implementation is vendored here. Collect the terminal result and run `scripts/agent-verify match JOB` before finishing. Both tools share the same `.agent/verify.json` profiles. Python is only a prerequisite for this optional external agent-toolkit, not for building or running MISLEAD.

No profile launches a macOS GUI. If a future profile drives a macOS application or UI, declare it as `macos-desktop` and use the scheduler's agent UI VM, never the user's desktop. For concurrent writers use separate treehouse worktrees and preserve uncommitted changes. Review substantial or risky changes independently and retain concrete test evidence.

| Correctness rule | Enforcement and evidence |
| --- | --- |
| Classify each actual input and output, including reports, as a file or stream before checking for aliases; never infer the meaning of `-` globally. Do not write diagnostics to an aliased stderr. | `files::Location` and the CLI integration tests cover real `-` filenames, links, redirected streams and report collisions. Earlier fixes protected config aliases and then `/dev/stdout` and report streams exposed the same class again. |
