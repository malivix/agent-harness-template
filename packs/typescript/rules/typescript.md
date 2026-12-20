---
paths:
  - "**/*.ts"
  - "**/*.tsx"
  - "**/tsconfig*.json"
---

# TypeScript code

prettier, eslint and tsc enforce most style; these are the judgment rules. With the standards pack installed, grep the ID in `docs/standards/`.

- CODE-01: one job per function and module, statable in one sentence without "and".
- CODE-05: parse untrusted input once, at the edge, with a schema; then pass the typed value. No `any` in a public signature.
- CODE-06: a state machine is one discriminated union; never two flags that can disagree.
- CODE-08: every queue, retry, fetch and wait has a named limit and a timeout.
- CODE-29, CODE-30: fakes over module mocks; fake timers; no real network in a unit test.
- TEST-02: every test asserts a value the code produced.
- SEC-03: no secret in a log line, an error message or a URL.
- A new dependency needs the owner's yes (T3) and a lock file entry.
