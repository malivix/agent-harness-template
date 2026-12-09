# Improvement loop

Status: **Proposed**
Owner: agent
Date: 2026-12-05

How the harness learns from its failures without changing itself in the agent's turn (design D-7). Every step is report-first: the runner records and proposes; a person or a reviewed pull request adopts.

## Ledger

Records live in `.harness/ledger/<kind>.jsonl`, at the workspace root when the checkout is a repo of a workspace, else at the main checkout. The folder holds a `.gitignore` of `*`.

| Kind | Written by |
| --- | --- |
| `verify` | `harness verify`: one record per `FAIL` or `UNKNOWN` row, and one per run error |
| `run` | `harness verify`: one record per gate run, failing or not |
| `blocked` | `harness blocked` |
| `hook` | the policy hook, which no agent runs by default: one record per denial, `policy-deny`, or `config-error` when it could not judge the call |
| `owner` | `harness owner-queue add` and `ask` |
| `note` | `harness ledger add`: an agent's own note; `improve` does not count notes as evidence |

Only the runner writes the first five kinds. `harness ledger add` takes `--kind note` or no kind, and refuses any other, so an agent cannot add evidence for a proposal.

Each record is one JSON object: `ts`, `session`, `repo`, `harness_version`, `kind`, `check`, `rules`, `class`, `summary`, `head`, `measured`, `steps`, `prev`.

The chain: `prev` is the lowercase hex SHA-256 of the line before, as written, and 64 zeros for the first line. A changed, removed or reordered line breaks the next `prev`. A last line with no line break (a torn write) is closed before the next record, and `ledger verify` reports it once.

The tail anchor: each append also rewrites `.harness/state/ledger-anchor`, which holds the line count and the hash of the last line of each kind. `harness ledger verify` checks every kind's chain and its tail against the anchor, and exits 1 on a break, a truncated file, a removed kind file, lines the anchor does not record, or records with no anchor. `harness improve` runs the same check first and writes no proposal when it fails.

What this protects, honestly: the chain and the anchor have no key, so they show accidents and casual edits (a truncated file, a hand-edited line), not a determined local agent, which can rewrite a file and its anchor together. The policy rule `harness-state` has the policy hook keep the agents' edit tools out of `.harness/`; a shell write is not stopped, and nothing stronger runs locally. The security boundary is CI and the merge base: the gates that decide a merge run there, from the merge-base copy of the harness.

Writing a record never changes the outcome of the command that writes it.

## Failure classes

The list is closed. Rules pick the class in this order, first match wins; a row no rule matches is `unknown`. No model guesses a class. A per-unit row `<step>@<unit>` is classed by `<step>`.

| Class | Rule |
| --- | --- |
| `timeout` | the step hit its timeout |
| `tool-missing` | the step's program could not start |
| `config-error` | a finding names a QM that has no quality row for the step |
| `unknown` | the row is `UNKNOWN` |
| `test-integrity` | the step is `test-integrity` or `fails-first` |
| `policy-deny` | the step is `protected-diff` |
| `fmt` | a word of the step ID names formatting |
| `lint` | a word of the step ID names linting, or a lint parser |
| `test-fail` | a word of the step ID names tests, or a test parser |
| `flaky` | written by `verify` when a row passes on the clean git head where it last failed |
| `blocked` | a `harness blocked` report |

Non-failure records use `run`, `owner-item` and `question`.

## Promotion ladder

`harness improve` reads the ledger and applies the ladder. A cause is a class plus a rule ID (the step ID when no rule is named).

| Seen | Candidate | Tier |
| --- | --- | --- |
| once | fix it (printed, no proposal) | - |
| twice, mechanical class | gate | T3 |
| twice, a finding with a value and a limit | ratchet | T3 |
| twice, `flaky` | fix the flaky step | T2 |
| twice, any other class | rule or report-stage check | T2 |
| a step ran 10 or more times and never failed | planted test | T2 |
| the same, and a planted-test proposal exists | retirement | T3 |

A proposal whose target is a core or protected path is T3 whatever its rung.

## Proposal form

`harness improve [--max N] [--since YYYY-MM-DD] [--force]` writes at most N (default 3) files `docs/harness/proposals/<date>-<slug>.md`. A slug that already has a file is not written again. Each file has:

- a header: `Status: **Proposed**`, `Tier`, `Rule`, `Ladder`, `Target`;
- `## Change`: one item, by rule ID;
- `## Evidence`: the ledger lines;
- `## Prediction`: what will change, falsifiable, with a check date 14 days ahead;
- `## Adoption door`: a planted violation the change must catch, a nearest valid input it must pass, report stage first, a retirement rule, and the in-flight step.

The command never edits a gate, a rule or a standard.

## One change in flight

`docs/harness/in-flight.md` lists the harness changes under way, one list item each, with `Status: open|closed` and `Branch: <name>` lines:

```text
- docs/harness/proposals/2026-12-06-gate-fmt-qm-05.md
  Status: open
  Branch: harness/gate-fmt
```

While it names an open entry, `harness improve` writes nothing. `--force` overrides that only for a person: stdin is a terminal and no agent session variable (`CLAUDECODE`, `CLAUDE_CODE_*`, `CODEX_*`) is set; an agent run cannot force it.

The `in-flight` check (fast tier, report stage) holds the same limit for every branch against the merge-base copy of the file. It reports a branch that opens more than one entry, and a branch that opens an entry or carries a `Harness-change:` commit while the merge base names an open entry of another branch. An open entry with no `Branch:` line counts as another branch's.

## Protect the judges

- Core checks run from the merge-base copy, so a branch cannot change the check that grades it.
- A commit that changes a harness path (`[commits] harness_change_globs`) carries a `Harness-change: <rule ID or file>` trailer (ruling R-11). The setting is read from the merge-base copy too. Empty globs turn the check off.

## Owner queue

`harness owner-queue add --item ... --why ... --proposed ... [--blocks ...]` adds a T3 row to [owner-queue.md](owner-queue.md) with the next `OQ-NNN`. `list` prints the open rows. `ask` prints one question that names every open row. A T4 act is never queued. `harness blocked` in a headless run (no terminal) treats ask as deny and records the report in the ledger.

## Measures

`harness stats [--since YYYY-MM-DD]` reports interventions per merged pull request, questions and denials per session, and failures by class. A rate whose denominator is below 10 prints "not enough data" with the count, never a number.
