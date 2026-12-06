---
paths:
  - "**/tests/**"
  - "**/test/**"
  - "**/*test*.*"
  - "**/*spec*.*"
---

# Tests

Each pack says where unit tests and public-API tests live.

- TEST-01: expected values are hand-written literals from the spec or issue, never computed by the code under test.
- TEST-02: assert a value the code produced; no assert-free tests, no bare success checks.
- TEST-05, CODE-30: a test owns its temp dir and data; no sleeps, retries, real clock or network.
- TEST-06: one behavior per test, named for it (`rejects_invalid_config`), at the lowest layer that shows it.
- CODE-29: replace a port with a small fake; never mock project code.
- CODE-32, TEST-03: a commit that removes a test, removes or changes an assertion, or skips a test carries a `Test-change: <why>` trailer; never weaken a test to get green.
