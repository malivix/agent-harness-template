---
paths:
  - "**/*.go"
  - "**/go.mod"
---

# Go code

gofmt, go vet and golangci-lint enforce most style; these are the judgment rules. With the standards pack installed, grep the ID in `docs/standards/`.

- CODE-01: one job per function and package, statable in one sentence without "and".
- CODE-05: parse untrusted input once, at the edge, into a struct with named types.
- CODE-08: every channel, goroutine pool, retry and wait has a named limit and a context deadline.
- CODE-18, CODE-19: wrap an error once with `%w` and what failed; never log and return the same error.
- CODE-29, CODE-30: small interfaces at the consumer with hand-written fakes; inject the clock.
- TEST-02: every test asserts a value the code produced; table tests name each case.
- SEC-03: no secret in a log line, an error string or argv.
- A new module dependency needs the owner's yes (T3) and a `go.sum` entry.
