---
paths:
  - "**/*.py"
  - "**/pyproject.toml"
---

# Python code

ruff and mypy enforce most style; these are the judgment rules. With the standards pack installed, grep the ID in `docs/standards/`.

- CODE-01: one job per function and module, statable in one sentence without "and".
- CODE-05: parse untrusted input once, at the edge, into a dataclass or enum; no dict passed deep.
- CODE-08: every queue, retry, read and wait has a named limit.
- CODE-18: an error a person sees names what failed and what to do; raise a project exception, not a bare `Exception`.
- CODE-29, CODE-30: fakes over `unittest.mock`; no sleep, real clock or network in a unit test.
- TEST-02: every test asserts a value the code produced.
- SEC-03: no secret in a log line, an exception message or argv.
- A new dependency needs the owner's yes (T3) and a lock file entry.
