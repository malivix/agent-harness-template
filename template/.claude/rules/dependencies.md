---
paths:
  - "harness/allowlist.toml"
  - "**/Cargo.toml"
  - "Cargo.lock"
  - "deny.toml"
  - "**/package.json"
  - "**/*lock.json"
  - "**/*.lock"
  - "**/pyproject.toml"
  - "**/requirements*.txt"
  - "**/go.mod"
  - "**/go.sum"
---

# Dependencies

- Prefer the standard library or a package the project already has.
- A new direct dependency is the owner's decision. Add it to `docs/owner-queue.md` with your recommendation, and to `harness/allowlist.toml` with a reason once it is accepted.
- Pin an exact version that is at least `dependency_cooldown_days` old (`harness/project.toml`).
- Update one named package at a time. Do not refresh the whole lockfile.
- Name a package that runs code at install or build time in its allowlist row.
