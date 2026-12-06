---
paths:
  - "crates/**/*.rs"
  - "src/**/*.rs"
  - "tests/**/*.rs"
---

# Rust code

clippy and rustfmt enforce most style; these are the judgment rules. Grep the ID in `docs/standards/` for detail.

- CODE-01: one job per function and module, statable in one sentence without "and".
- CODE-04: a new unit hides real work behind a smaller interface; no one-line helper with one caller.
- CODE-05: parse untrusted input once, at the edge, into a precise type; enums, not bools or number codes, for modes and outcomes.
- CODE-06: a state machine is one enum; never two flags that can disagree.
- CODE-08: every queue, buffer, input length, retry and wait has a named limit; at the limit return a typed error.
- CODE-09: write only what the goal needs; no option, trait, generic or feature for a future use.
- CODE-10: search for an existing function before writing one; never copy a body.
- CODE-14: private by default, `pub(crate)` before `pub`; public items have docs (CODE-35).
- CODE-15: a library crate returns its own `thiserror` enum named for what failed; one cause per variant, source kept. Adding `thiserror` still needs its allowlist row and a lock entry from `cargo update --offline --workspace` (SEC-05).
- CODE-16: `anyhow` only in binary crates and harness crates; never `Box<dyn Error>`.
- CODE-19: return an error with context or log and recover, never both.
- CODE-25: full English words; unit last (`timeout_ms`); functions are verbs, types nouns, bools `is_`/`has_`/`can_`.
- CODE-28: see each new test fail before the change makes it pass; a bug-fix commit carries a `Fails-first:` trailer with the command and output line.
- CODE-34: a comment says why, a limit, an invariant or a source; never restates code or history.
- CODE-43: user-facing error text starts lowercase, no final period, names in backticks, a separate fix line.
- HAR-04: suppress a lint with `#[expect(lint, reason = "...")]`.
- CODE-37: `unsafe` only in crates with `unsafe = true` in `harness/architecture.toml`.
- Unit tests live in a `#[cfg(test)] mod tests` of the file they test; public-API tests live in the crate's `tests` folder.
