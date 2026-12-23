---
paths:
  - "harness/**"
  - ".github/**"
  - ".githooks/**"
  - ".agents/**"
  - ".claude/**"
  - ".codex/**"
---

# Harness files

- `.claude/settings.json`, `.codex/**`, `.githooks/**`, `CODEOWNERS` and the CI workflow are generated. Edit `harness/project.toml` or `harness/policy.toml`, then run `harness sync`.
- A removed step, a higher limit or a new exception weakens a check. Give the reason in the commit body. The owner decides on limits and exceptions.
- A new check needs a test with a planted fault in two forms and a valid input that passes.
- Pin workflow actions by full commit SHA and tools by version and SHA-256. Pin images by digest. Give each job the least permissions and no long-lived token. Do not run fork code with `pull_request_target` or `workflow_run`.
- When you add a line to `AGENTS.md` or a skill, remove one that did not change behavior.
