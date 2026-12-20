# Improvement loop

Status: **Proposed**
Owner: agent
Date: 2026-12-12

Start with the smallest experiment that can change your decision. A proposal gives a possible cause.
The runner cannot adopt a proposal. Use the normal review and approval process for each change.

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

The runner uses `.harness/ledger/<kind>.jsonl` in the workspace root or main checkout.
Git ignores this folder. A new CI checkout normally has no local history.
In a linked worktree, the proposal command can also write to the main checkout.
Use `harness improve --max 0` for inspection without new proposals.

| Kind | Written by |
| --- | --- |
| `verify` | `harness verify`: one record per `FAIL` or `UNKNOWN` row, and one per run error |
| `run` | `harness verify`: one record per gate run, failing or not |
| `blocked` | `harness blocked` |
| `hook` | No new records. An older version wrote one record per command its policy hook denied |
| `owner` | `harness owner-queue add` and `ask` |
| `note` | `harness ledger add`: an agent's own note. Both `improve` and `stats` exclude these notes. |

The command `harness ledger add` accepts notes only.
Each record has these fields.

```text
ts session repo harness_version kind check rules class summary head measured steps prev
```

The `prev` field holds the SHA-256 digest of the previous line in lowercase hexadecimal.
The first line uses 64 zeros. The runner closes an incomplete last line before the next record.
Each append updates `.harness/state/ledger-anchor` with the count and last digest for each kind.

Run `harness ledger verify` before analysis. Exit 1 indicates a broken chain, incomplete record or discrepancy with the anchor.
The proposal command checks the ledger first. It writes no proposals if the check fails.
The chain can reveal accidental edits. A local writer can replace both records and anchor.
A failed append does not change the result of the original command. Check for missing records.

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

## Promotion ladder

`harness improve` groups failures by repository, class and rule ID. Without a rule ID, it uses the step ID.
It counts each clean commit once per group. If there is no clean commit, it counts each named session once.
It reports attempts with no identity and excludes them from the decision.

| Seen | Candidate | Tier |
| --- | --- | --- |
| once | fix it (printed, no proposal) | - |
| repeated attempts on one clean commit | reproduce the failure | T2 |
| twice, mechanical class | gate | T3 |
| twice, a finding with a value and a limit | ratchet | T3 |
| twice, `flaky` | fix the flaky step | T2 |
| twice, any other class | rule or report-stage check | T2 |
| 10 or more clean executions and no other recorded outcome in the period | planted test | T2 |
| independent evidence of a missed planted fault | review for retirement, pending manual evidence | T3 |

Review core and protected changes. A proposal that changes a gate or threshold is T3.

**Caution.** Check the original results before you act on a proposal.

- A session can contain several tasks. Two commits can concern one incident. Confirm the cause in the original logs.
- A `clean` result requires examined input and no findings. A pass with warnings records `findings`.
  A report row records `report`. The earlier `pass` outcome cannot prove a clean result.
  Use a complete period after the upgrade with `--since YYYY-MM-DD` for new evidence.
- The runner has no verified record for a missed planted fault. It keeps the proposal pending.
  Repeat the command with the same records. The proposal alone cannot cause a retirement recommendation.

## Proposal form

Run `harness improve [--max N] [--since YYYY-MM-DD]` where you intend to write proposals.
The command writes at most N files in `docs/harness/proposals/`. The default is three.
It skips a file name that already has a proposal. In a workspace, the name includes a digest of the repository name.

| Part | Content |
| --- | --- |
| Header | Status **Proposed**, tier, rule, ladder and target |
| Change | One item with its rule ID |
| Evidence | Ledger lines |
| Prediction | A result that can prove the proposal wrong. The check date is 14 days after the proposal. |
| Adoption door | A planted fault, a valid control, the report stage, a retirement rule and the check for other changes |

Record the actual adoption date separately. If there are too few later cases, say so.

## One change in flight

`docs/harness/in-flight.md` lists the harness changes under way, one list item each, with `Status: open|closed` and `Branch: <name>` lines:

```text
- docs/harness/proposals/2026-12-06-gate-fmt-qm-05.md
  Status: open
  Branch: harness/gate-fmt
```

An open entry stops new proposals. Only a person at a terminal outside an agent session can use `--force`.

The `in-flight` check reports multiple new entries.
It also reports a new entry or `Harness-change:` commit if the merge base lists another branch with an open entry. The commit half needs `harness_change_globs` set in `harness/project.toml`; with the default empty list it reports no commit.
A missing branch name counts as another branch. This check reports only.
It is no default step. Once you keep this file, add the step to `harness/gates.toml`:

```toml
[[fast]]
id = "in-flight"
check = "in-flight"
report_only = true
```

Add its report row to `harness/quality.toml`:

```toml
[[row]]
qm = "QM-91.in-flight"
step = "in-flight"
tier = "fast"
mode = "report"
stage = "report"
threshold = "0 harness changes added while another branch's change is open at the merge base"
direction = "down"
tool = "harness"
```

## Protect the judges

Follow the core check procedure (harness.md section 12.1 in the standards pack; add it with `harness upgrade --packs standards`).
To mark harness changes, list their paths in `[commits] harness_change_globs`; each commit that changes one then needs a `Harness-change: <rule ID or file>` trailer.
The runner reads the setting from the merge base. Empty globs, the default of a new project, disable the check.

## Owner queue

Follow the [owner queue procedure](owner-queue.md).
The `list` command shows the open items on that page.
The `ask` command formats a question from those items. It does not collect every branch.

## Measures

Run `harness stats [--since YYYY-MM-DD]` for event counts and rates.
With fewer than ten observations, the rate shows `not enough data`.
Compare the records with actual pull requests and questions.
Use `harness ledger verify` first. Notes do not contribute. Only named sessions contribute to session rates.
Git history supplies distinct PR numbers per repository from squash subjects and two-parent merge subjects.
The report cannot establish how often a person had to intervene.
