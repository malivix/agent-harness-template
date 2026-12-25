# Standards

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Read only the file for your change, or search by rule ID. Only the owner changes a rule.

| File and rules | Read before |
| --- | --- |
| [writing.md](writing.md) `ATE` | any text |
| [agent-conduct.md](agent-conduct.md) `AGT` | a subagent brief, or a doubt whether to ask |
| [done.md](done.md) `DONE` | a report that a change is done |
| [harness.md](harness.md) `HAR` | a harness change, or after a surprising result |
| [quality-measures.md](quality-measures.md) `QM` | a question about a limit or step |
| [code.md](code.md) `CODE` | code |
| [testing.md](testing.md) `TEST` | a test change |
| [performance.md](performance.md) `PERF` | a hot path |
| [security.md](security.md) `SEC` | a trust boundary, dependency or CI change |
| [git-review.md](git-review.md) `GIT` | a commit or review |
| [docs.md](docs.md) `DOC` | a new or moved doc |
| [research.md](research.md) `RES` | a research note or spike |
| [async.md](async.md) `ASYNC` | async code |
| [api-design.md](api-design.md) `API` | a public item or error code |
| [compatibility.md](compatibility.md) `COMPAT` | a change that a user or script can notice |
| [observability.md](observability.md) `OBS` | a span, log field or metric |
| [licensing.md](licensing.md) `LIC` | a dependency, outside code or release |
| [design.md](design.md) `DES` | a collection or algorithm |

## Status words and evidence labels

- **Decided**: the owner approved it.
- **Proposed**: an agent suggested it. It is not in force until the owner approves it.
- **unverified**: no primary source yet. The text names the spike that checks it.
- **Retired**: it no longer applies.

A [research](research.md) claim is **[V]** (a primary source confirms it), **[A]** (abstract or post only) or **[U]** (unverified).

## Source order

If two sources disagree, quote both and do not decide alone. The first in this list wins.

1. The owner in the current task
2. Accepted ADRs
3. These standards, with [quality-measures.md](quality-measures.md) first for a checked number
4. Plans
5. Research notes

## Rule format

```text
### PREFIX-NN Title
- Rule: what must be true, in one to three sentences.
- Checked by: a comma list of tokens.
```

A rule without a `Checked by` line relies on review alone. A token is one of these:

- `<step-id>` or `check:<step-id>`: a step in `harness/gates.toml`, with its stage if that is below `gate` or `ratchet`, as in `commits` (report).
- `pack:<role>`: the pack's step for `lint`, `test`, `test-all`, `doctest`, `deps-policy` or `diff-coverage`.
- `ruleset:<name>`: a forge rule on the default branch.
- `review`: the independent reviewer agent.

## Rules

### STD-01 One prefix per file, IDs never reused

- Rule: Each file uses only its own prefix. Never reuse an ID or change its number. List a retired ID below.

### STD-02 Checked by is true at the stage its row names

- Rule: Each token names an existing entry at the stage of its QM row. A `(planned)` check gives no protection yet.

### STD-03 A review rule broken twice becomes a check

- Rule: After two violations of a review-only rule, add a check and its `Checked by` line in one commit.

### STD-04 A checked number lives in quality-measures.md

- Rule: Put a number that a check enforces only in [quality-measures.md](quality-measures.md). Harness constants go in [harness.md](harness.md) or `harness/project.toml`, review-only numbers in their rules and tool versions in `harness/tools.toml`.

## Rules in language packs

| IDs | Pack |
| --- | --- |
| API-01 to API-06, API-09, API-12, API-13, ASYNC-01 to ASYNC-03, ASYNC-07 to ASYNC-10, CODE-07, CODE-13 to CODE-17, CODE-23, CODE-24, CODE-37 to CODE-39, CODE-45, COMPAT-07, DES-07, DES-08, DES-10, DES-11, DOC-08, DOC-12, HAR-04, PERF-08, PERF-09, PERF-13, SEC-04, SEC-12, TEST-15 | rust (`packs/rust/standards/`) |

## Retired IDs

| IDs | Why |
| --- | --- |
| CODE-48, CODE-49, DES-01 to DES-03, DES-06, DES-09, DES-12, DES-16, DES-18, DES-19, DOC-13, GIT-16, PERF-11, PERF-12, TEST-16, TEST-17 | Never approved |
| ASYNC-04, CODE-11, CODE-42, OBS-03, OBS-04 | They covered one product only. |
| DES-04, DES-05, DES-15, DONE-04 | They added no check. |
| WR-01 to WR-18 | ATE rules replace them. |
| ATE-05, ATE-08, ATE-11, ATE-12 | ATE-04 holds ATE-05. The others had no evidence that agents follow them. |
