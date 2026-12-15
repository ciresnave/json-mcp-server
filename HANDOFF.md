# HANDOFF: json-mcp-server lane (rewritten 2026-12-14)

Rules: ciresnave-bot only, never Opus (`--model sonnet`), short messages, PM allocates versions, merges and publishes. Reports go to cluster PM pm-platform@ciresnave; `[READY]` to pm-assist@ciresnave cc pm-platform. No `gh auth switch`. Sign posts `— lane: json-mcp-server`.

## State
- Row 8 remainder is on branch `feat/row8-remainder` (worktree `../json-mcp-server-wt-row8`), one PR. After it merges: delete the branch and the worktree, restore the primary's HANDOFF.md (`git checkout -- HANDOFF.md`) and fast-forward.
- 0.4.1 publish and tag are the PM's. CireSnave runs `mcp-publisher` (board 517); not us.
- v0.3.9 release carries a stray `json-mcp-server-0.3.8-1.x86_64.rpm` (reported to pm-platform, theirs to decide).

## Tasks held
- pm-platform's row 8 task: finished when the PR is merged. `gh pr list --repo ciresnave/json-mcp-server --head feat/row8-remainder --state all` shows where it stands.
- Unscheduled: pagination cursor only if a reviewer insists; subscriptions declined.

## Gotchas
- Primary stays on main; other work in worktrees. Untracked `supertool` is not ours.
- Run `lane-restart waits` from the primary: a worktree's HANDOFF.md is a stale committed copy.
- macOS runners have no `~/.cargo/env`; hosted ones are sometimes never acquired (fails at 15 min): `gh run rerun <id> --failed`.
- Run cargo through `python C:/Projects/tools/build-slot.py -- cargo ...`; `CARGO_BUILD_JOBS=2`; `cargo fmt --check` before push. `MSYS_NO_PATHCONV=1` for `git show origin/main:path`.
- server.json versions must equal Cargo.toml (CI gate `.github/server_json_gate.sh`; the gate bumps them).
- Patent records are private (board 635 A): `C:/Projects/patent-records/json-mcp-server/`, never in the repo, a PR or a commit. Re-check before a release adding a capability family, by 2027-10-25.
