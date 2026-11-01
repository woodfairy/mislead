# Project instructions

Use woodfairy <66573402+woodfairy@users.noreply.github.com> as both author and committer for this user. Do not add assistant attribution trailers.

## Shared Codex / Claude Code workflow

Read `docs/agent-workflow.md` when implementing, verifying or handing off work. For isolated asynchronous tests, set `AGENT_TOOLKIT` to your local shared toolkit and use `scripts/agent-verify auto --tier targeted`; collect the result and match the final source. Use agent-review for substantial/risky changes. Keep the LLVM-specific unsafe Rust confined to the adapter and plugin boundary, with safety invariants documented. Use separate treehouse worktrees for simultaneous writers and preserve unrelated changes.
