# Project instructions

Use woodfairy <66573402+woodfairy@users.noreply.github.com> as both author and committer. Do not add assistant attribution trailers.

<!-- agent-toolkit:start -->
## Shared Codex / Claude Code workflow

Read `docs/agent-workflow.md` when implementing, verifying or handing off work.
Use `python3 scripts/agent-verify.py auto --tier targeted` for isolated async tests.
Collect job results and match the final source before completion; use agent-review
for substantial/risky changes. Profiles: `python3 scripts/agent-verify.py --list`.
Use separate treehouse worktrees for simultaneous writers and return them when
done (see docs/agent-workflow.md); preserve unrelated changes.
<!-- agent-toolkit:end -->
