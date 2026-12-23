---
paths:
  - "**/tests/**"
  - "**/test/**"
  - "**/*test*.*"
  - "**/*spec*.*"
---

# Tests

- Write expected values as literals from the specification or the issue.
- Assert a value that the code produced. A test without an assertion proves nothing.
- Give each test its own folder and data. Use no sleep, retry, real clock or network.
- Test one behavior per test, at the lowest layer that shows it.
- Replace an outside service with a small fake. Do not mock the project's own code.
- When you remove or skip a test, or change an assertion, add `Test-change: <why>` to the commit.
