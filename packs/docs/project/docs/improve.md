# Improvement loop

Status: **Proposed**
Owner: agent
Date: 2026-12-12

Start with the smallest experiment that can change your decision. Use the normal review and approval process for each change.

## Short experiment

1. Name one failure and the outcome that the user needs.
2. Select a failing example and the closest valid example. Record the prediction and the reason to reject the change.
3. Run both examples on the original version. Identify the exact reason for the failure.
4. Change one item. Repeat the two checks under the same conditions.
5. Look for a separate case that could disprove the result. Record the cost of all attempts.
6. Use HAR-15 for the verdict. State what you will keep, remove or investigate next.

Use the fastest relevant check during the experiment. Keep the final checks for delivery.
A short experiment can rule out a bad idea. It cannot prove a general benefit.

## Ledger

The runner appends records to `.harness/ledger/<kind>.jsonl` in the workspace root or main checkout, one JSON object per line.
Git ignores this folder. A new CI checkout normally has no local history.
Read the files directly, or run `harness ledger list [--kind <kind>]`.

| Kind | Written by |
| --- | --- |
| `verify` | `harness verify`: one record per `FAIL` or `UNKNOWN` row, and one per run error |
| `run` | `harness verify`: one record per gate run, failing or not |
| `blocked` | `harness blocked` |
| `hook` | No new records. An older version wrote one record per command its policy hook denied |
| `owner` | `harness owner-queue add` and `ask` |
| `note` | `harness ledger add`: an agent's own note. `stats` excludes these notes. |

The command `harness ledger add` accepts notes only.
Each record has these fields.

```text
ts session repo harness_version kind check rules class summary head measured steps
```

The runner closes an incomplete last line before the next record.
A local writer can change a record. A failed append does not change the result of the original command.
The duration of each step is in `timing.json` of the run folder under `.artifacts/verify/`.

## Failure classes

The list is closed. Rules pick the class in this order, first match wins. A row no rule matches is `unknown`. No model guesses a class. A per-unit row `<step>@<unit>` is classed by `<step>`.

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

## From a failure to a change

| Seen | Candidate |
| --- | --- |
| once | fix it |
| repeated attempts on one clean commit | reproduce the failure |
| twice on separate commits or sessions | a rule, a gate or a report-stage check |

A session can contain several tasks. Two commits can concern one incident. Confirm the cause in the original logs.
Give each proposal one change with its rule ID, the ledger lines as evidence and a prediction that can prove it wrong.
A new check needs a planted fault, a valid control and the report stage. A change to a gate or threshold is T3.
Keep one harness change open at a time.

## Protect the judges

Follow the core check procedure (harness.md in the standards pack; add it with `harness upgrade --packs standards`).
To mark harness changes, list their paths in `[commits] harness_change_globs`; each commit that changes one then needs a `Harness-change: <rule ID or file>` trailer.
The runner reads the setting from the merge base. Empty globs, the default of a new project, disable the check.

## Owner queue

Follow the [owner queue procedure](owner-queue.md).
The `list` command shows the open items on that page.
The `ask` command formats a question from those items. It does not collect every branch.

## Measures

`harness stats [--since YYYY-MM-DD]` compares 14 days with the 14 before. Lower is better:

1. Code changes repaired within 3 days (Git)
2. Typed messages per merged change (Claude Code sessions)
3. Output tokens per merged change (the same)
4. Wait for `verify fast` (ledger)
5. Code changes that weaken a test without `Test-change:` (Git)

Never judge a harness change by them: use a trial.
Do not add lines of code, number of pull requests, share written by AI, revert rate alone, review comments or felt speed.
