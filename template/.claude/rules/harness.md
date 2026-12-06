---
paths:
  - "harness/**"
  - ".github/**"
  - ".githooks/**"
  - ".agents/**"
  - ".claude/**"
  - ".codex/**"
---

# Harness

`docs/standards/harness.md` describes the commands, hooks and gate config.

- HAR-03: removing a step, adding a ratchet entry or a suppression needs a reason in the commit body; raising a threshold needs an ADR the owner accepts.
- HAR-09, HAR-11: a step reports how many items it examined (zero fails) and reads its tool's parsed output, never the exit code alone.
- HAR-10: every step in `harness/gates.toml` has a row in `harness/quality.toml`.
- HAR-12: a new check has a test with a planted fault in two forms: the exact pattern and one written another way.
- SEC-09: workflow actions pinned by full SHA, images by digest; least permissions per job; no `pull_request_target` or `workflow_run` on fork code; no long-lived tokens.
- SEC-10: every outside tool has an exact version, source URL and SHA-256 in `harness/tools.toml`.
- HAR-15, HAR-16: measure an instruction, skill or hook change and record a verdict (`helped`, `hurt`, `no effect`, `confounded`, `not measured`); a line added to `AGENTS.md`, `CLAUDE.md` or a checklist replaces one or carries a verdict.
- `harness/policy.toml`, the gate files and the runner pin are on the critical list: a change to them is T3 and goes to `docs/owner-queue.md`.
- Generated files (`.claude/settings.json`, `.codex/**`, `.githooks/**`, CODEOWNERS, the CI workflow) come from `harness sync`; edit the source config, never the output (DOC-07).
