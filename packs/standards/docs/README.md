# Standards

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Read only the standards for your change or search by rule ID. Only the owner changes a rule. Each file has one rule prefix. [quality-measures.md](quality-measures.md) lists all numbers that checks enforce. Pack supplements (such as `rust` for Rust) keep the IDs listed under "Rules in language packs" in each file.

## Reading order

| File | Prefix | Read before |
| --- | --- | --- |
| README.md | `STD` | you write or change a rule |
| [writing.md](writing.md) | `ATE` | you write text that an agent or a person reads |
| [agent-conduct.md](agent-conduct.md) | `AGT` | you brief a subagent, or are unsure whether to ask or stop |
| [done.md](done.md) | `DONE` | you report that a change is done |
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

In a new clone, run `harness tools install` and `harness doctor`. Follow the hook setup instructions from `harness init` (install runbook `docs/runbooks/install-harness.md` of the docs pack). See `docs/research/open-spikes.md` (docs pack) for spike IDs `SQ-NN` and the roadmap (`docs/product/roadmap.md`, docs pack) for milestones.

## Status words and evidence labels

| Word | Meaning |
| --- | --- |
| **Decided** | The owner approved it. Only the owner changes it. |
| **Proposed** | An agent suggested it. Pending owner approval, the Decided text still applies. |
| **unverified** | No primary source yet. The text names the spike that checks the claim. |
| **Retired** | The rule no longer applies. Keep its ID and reason in the file's Retired IDs table. Never reuse the ID. |

An architecture decision record (ADR) is Proposed, Accepted, Rejected or Superseded ([docs.md](docs.md#3-adrs)).

Label each [research](research.md) claim **[V]** (primary source confirms it), **[A]** (abstract or post only) or **[U]** (unverified).

The stages of a quality measure (QM) are `planned`, `report`, `baseline`, `ratchet` and `gate` ([HAR-07](harness.md#har-07-a-new-measure-starts-at-report)).

### Source names

QM rows and research notes cite sources by short name. [quality-measures.md section 1.4](quality-measures.md#14-source-names) lists `R-...` notes. Find `ADR NNNN` in the ADR index `docs/decisions/README.md` (docs pack). The names `survey-*` refer to lead designer surveys outside the repository.

## Source order

If two sources disagree, quote both. Never decide the conflict alone. Use this order of authority, highest first.

1. The owner in the current task
2. Accepted ADRs
3. These standards, with [quality-measures.md](quality-measures.md) first for a number that a check enforces
4. Plans
5. Research notes

## Rule format

```text
### PREFIX-NN Title
- Rule: what must be true, in one to three sentences.
- Checked by: a comma list of tokens.
```

A rule without a `Checked by` line relies on review alone.

| Token | Meaning |
| --- | --- |
| `check:<step-id>` or a bare step ID | A `harness/gates.toml` step with a QM row. |
| `pack:<role>` | The pack maps these roles to steps in its harness supplement. Use `lint`, `test`, `test-all`, `doctest`, `deps-policy` and `diff-coverage`. Write the lint name in parentheses, as in `pack:lint (wildcard_enum_match_arm)`. |
| `hook:pre-commit`, `hook:commit-msg` | A git hook ([harness.md section 4](harness.md#4-hooks)). |
| `deny-list` | The command rules of `harness/policy.toml` ([harness.md section 6](harness.md#6-command-rules-and-protected-paths-harnesspolicytoml)). |
| `GATE-DIFF` | The `verify` row for a changed default-branch step. |
| `CODEOWNERS` | The owner named for a protected path ([harness.md section 8](harness.md#8-protected-files)). |
| `ruleset:<name>` | A forge ruleset rule on the default branch, such as `ruleset:linear-history` or `ruleset:signed-commits`. |
| `CI required` | The CI `required` job. |
| `review` | The independent reviewer agent. |

**Stage marks.** For a `check:` token below `gate` or `ratchet`, write the stage after the backticks. Examples include `check:scope` (report) and `check:adr` (planned). An unmarked token indicates a gate or ratchet. For several rows, mark the stage that the rule depends on.

Link to rule headings, as in [HAR-05](harness.md#har-05-only-the-owner-accepts). Link a QM row to its group heading with the ID as link text, as in [QM-10](quality-measures.md#32-size-and-complexity). A QM row counts as a rule. Its Step column gives the `Checked by` value. Cite pack rules by ID because each pack installs its own files.

Each file ends with up to three tables. "Rules in language packs" lists supplement IDs. "Not in the template" lists omitted product rules from the source project. "Retired IDs" lists retired rules.

## Rules

### STD-01 One prefix per file, IDs never reused

- Rule: Each file uses only its own prefix. Never reuse an ID or change its number. Mark a retired rule Retired and keep its ID in the file's Retired IDs table.

### STD-02 Checked by is true at the stage its row names

- Rule: Use only `Checked by` tokens from the table that match the stage of the QM row. Mark each stage below `gate` or `ratchet`. Each token must name an existing entry except a `(planned)` check, which gives no protection until it exists.

### STD-03 A review rule broken twice becomes a check

- Rule: If review finds two violations of the same review-only rule, add a check. Add the `Checked by` line in the same commit.

### STD-04 A checked number lives in quality-measures.md

- Rule: Put a number that a check enforces only in [quality-measures.md](quality-measures.md). Link to its QM row from other files. Put harness constants in [harness.md](harness.md) or `harness/project.toml`, review-only numbers in their rules and tool versions in `harness/tools.toml`.
