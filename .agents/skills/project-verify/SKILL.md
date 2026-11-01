---
name: project-verify
description: Run isolated verification for MISLEAD and assess final-source results.
---

Read `AGENTS.md`, `docs/agent-workflow.md` and `.agent/verify.json`. Set
`AGENT_TOOLKIT` to the shared toolkit checkout, then use `scripts/agent-verify
select --tier targeted` and `scripts/agent-verify auto --tier targeted`. The
external scheduler freezes the current source and runs the Rust and Linux
profiles in isolation. Collect the job result, inspect its log, and run
`scripts/agent-verify match JOB` before finishing. The project itself requires no
Python to build or run; the optional external scheduler has its own dependencies.

Use small focused checks during a batch and run affected profiles once at the end.
Any future macOS UI profile must use the `macos-desktop` resource and the agent UI
VM, never the user's desktop. Use agent-review for substantial changes and report
unverified platforms or blocked checks rather than claiming success.
