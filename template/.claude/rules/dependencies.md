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

The pack's `deps-policy` step checks licences, bans and sources; the pack's package manager config enforces the publish-age cooldown (`dependency_cooldown_days` in `harness/project.toml`). Each pack names its manifest and lockfile.

- CODE-40: a new direct dependency needs the owner's yes (T3) and a row with a reason in `harness/allowlist.toml`. Prefer the standard library.
- SEC-05: never change a lockfile by a broad update; update one named package to one named version.
- SEC-07: a package that runs code at build or install time is listed in `build_time` and says so in its row.
- SEC-08: every ignore, skip, bypass or exemption has an ID, reason, owner and expiry; the count never rises without the owner's approval.
- API-12: a feature flag or optional extra only adds code.
