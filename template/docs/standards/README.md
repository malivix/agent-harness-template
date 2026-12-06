# Standards

Status: **Decided**
Owner: the owner
Date: 2026-12-05

The normative rules for the project. Only the owner changes a rule. Each file owns one rule prefix. Every machine-checked number lives in [quality-measures.md](quality-measures.md). Read a file only when your change touches its area, or grep a rule ID. Each language pack adds a supplement per file, with Rust in the `rust` pack; a supplement keeps the IDs of the rules it holds, and the file here lists them under "Rules in language packs".

## Reading order

| File | Prefix | Read before |
| --- | --- | --- |
| README.md | `STD` | you write or change a rule |
| [writing.md](writing.md) | `WR` | you write docs prose |
| [agent-conduct.md](agent-conduct.md) | `AGT` | you brief a subagent, or are unsure whether to ask or stop |
| [done.md](done.md) | `DONE` | you report done |
| [harness.md](harness.md) | `HAR` | a command, hook or check surprises you, or you change the harness |
| [quality-measures.md](quality-measures.md) | `QM` | you need a threshold or step ID |
| [code.md](code.md) | `CODE` | code |
| [testing.md](testing.md) | `TEST` | a test change |
| [performance.md](performance.md) | `PERF` | a hot path or dependency |
| [security.md](security.md) | `SEC` | a trust boundary, dependency or CI change |
| [git-review.md](git-review.md) | `GIT` | a commit or review |
| [docs.md](docs.md) | `DOC` | you add or move a doc |
| [research.md](research.md) | `RES` | a research note or spike |
| [async.md](async.md) | `ASYNC` | async code or a spawn |
| [api-design.md](api-design.md) | `API` | a public item, feature or error code |
| [compatibility.md](compatibility.md) | `COMPAT` | a flag, output, exit code, config key, file format, wire message or target |
| [observability.md](observability.md) | `OBS` | a span, log field or metric |
| [licensing.md](licensing.md) | `LIC` | a dependency, outside code or release |
| [design.md](design.md) | `DES` | a design choice, package, interface, collection or algorithm |

On a fresh clone, run `harness tools install`, `harness doctor` and the hook setup that `harness init` prints ([install runbook](../runbooks/install-harness.md)). Spike IDs `SQ-NN` are in [open-spikes.md](../research/open-spikes.md). Milestones are in the [roadmap](../product/roadmap.md).

## Status words and evidence labels

| Word | Meaning |
| --- | --- |
| **Decided** | Owner approved. Only the owner changes it. |
| **Proposed** | Suggested by an agent, not yet approved. The Decided text stays in force. |
| **unverified** | No primary source yet. Names the spike that checks it. |
| **Retired** | No longer applies. Its ID is listed in the file's Retired IDs table with its reason and is never reused. |

An ADR is Proposed, Accepted, Rejected or Superseded ([docs.md](docs.md#3-adrs)). Research claims carry **[V]** (confirmed at the primary source), **[A]** (abstract or post only) or **[U]** (unverified); [research.md](research.md) owns the method. QM stages are `planned`, `report`, `baseline`, `ratchet` and `gate` ([HAR-07](harness.md#har-07-a-new-measure-starts-at-report)).

### Source names

QM rows and research notes cite sources by short name. [quality-measures.md section 1.4](quality-measures.md#14-source-names) lists `R-...` notes. `ADR NNNN` is in [docs/decisions](../decisions/README.md); `survey-*` names lead designer surveys kept outside the repository.

## Source order

When two documents disagree, the higher wins: the owner in the current task, accepted ADRs, these standards, plans, research notes. Within the standards, [quality-measures.md](quality-measures.md) wins for a checked number. On a conflict, quote both sources and never pick a side alone.

## Rule format

```text
### PREFIX-NN Title
- Rule: what must be true, in one to three sentences.
- Checked by: a comma list of tokens.
```

A rule without a `Checked by` line is checked by review only. Tokens:

| Token | Meaning |
| --- | --- |
| `check:<step-id>` or a bare step ID | A `harness/gates.toml` step with a QM row. |
| `pack:<role>` | The step a language pack assigns to a role: `lint`, `test`, `test-all`, `doctest`, `deps-policy` or `diff-coverage`. A lint goes inside: `pack:lint (wildcard_enum_match_arm)`. The pack's harness supplement maps each role to its step. |
| `hook:pre-commit`, `hook:commit-msg` | A git hook ([harness.md section 4.2](harness.md#42-hook-events)). |
| `deny-list` | The command rules of `harness/policy.toml` ([harness.md section 6](harness.md#6-command-rules-and-protected-paths-harnesspolicytoml)). |
| `GATE-DIFF` | The `verify` row for a changed default-branch step. |
| `CODEOWNERS` | The owner named for a protected path ([harness.md section 8](harness.md#8-protected-files)). |
| `ruleset:<name>` | A forge ruleset rule on the default branch, such as `ruleset:linear-history` or `ruleset:signed-commits`. |
| `CI required` | The CI `required` job. |
| `review` | The independent reviewer agent. |

**Stage marks.** A `check:` token whose QM row is below `gate` or `ratchet` carries its stage after the backticks, as in `check:scope` (report) or `check:adr` (planned). An unmarked token gates or ratchets. With several rows, the mark follows the row the rule relies on.

Link a rule by its heading, as in [HAR-05](harness.md#har-05-only-the-owner-accepts). Link a QM row by its group anchor with the ID in the link text, as in [QM-10](quality-measures.md#32-size-and-complexity). A QM row counts as a rule, with its Step column as `Checked by`. A rule in a pack supplement is cited by ID in text, since its file installs per pack.

Each standards file ends with up to three tables: "Rules in language packs" (IDs held by a pack supplement), "Not in the template" (IDs of the source project's product rules, dropped), and "Retired IDs".

## Rules

### STD-01 One prefix per file, IDs never reused

- Rule: Each file uses only its own prefix. An ID is never reused or renumbered; a retired rule keeps its ID in the file's Retired IDs table and is marked Retired.

### STD-02 Checked by is true at the stage its row names

- Rule: Each `Checked by` token comes from the token table and is true at the stage its QM row names: below `gate` or `ratchet` it carries a stage mark, and a `(planned)` check gives no protection until it exists. Any other token names an entry that exists.

### STD-03 A review rule broken twice becomes a check

- Rule: When review catches the same review-only rule broken twice, someone adds a check. The commit that adds it also adds the `Checked by` line.

### STD-04 A checked number lives in quality-measures.md

- Rule: A number a check enforces appears only in [quality-measures.md](quality-measures.md); other files link its QM row. A harness constant lives in [harness.md](harness.md) or `harness/project.toml`, a review-only number in its rule, a tool version in `harness/tools.toml`.
