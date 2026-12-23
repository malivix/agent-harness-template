# Docs

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Use these locations, headers and formats for project documents. Only the owner changes a rule. See the [writing rules](writing.md) and the [research method](research.md). Each pack supplement defines its API comment format.

## 1. Layout

| Path | Holds |
| --- | --- |
| `docs/standards/` | Normative rules with IDs ([README.md](README.md)) |
| `docs/decisions/` | ADRs `NNNN-short-title.md`, a `README.md` index, `_template.md` |
| `docs/plans/active/`, `docs/plans/done/` | Plans, from `docs/plans/_template.md` |
| `docs/runbooks/` | Numbered procedures, a `README.md` index |
| `docs/research/{topics,tools,spikes}/` | Research notes, tool facts and spike notes |
| `docs/product/`, `docs/architecture/` | Scope and roadmap, architecture and contracts |
| `docs/quality/history.jsonl` | Quality history. The ratchet writes it from the first run. |
| `docs/owner-queue.md` | T3 items waiting for the owner ([autonomy tiers](agent-conduct.md#autonomy-tiers)) |
| Root `README.md`, `SECURITY.md`, `THREATS.md` | Documents for people and the threat model ([SEC-01](security.md#sec-01-each-trust-boundary-has-a-threat-entry)) |
| Source doc comments | API docs, in the format of the pack supplement |

### DOC-01 Each kind of doc has one folder

- Rule: Use the folder for the document type. Add new types to the layout table first.

### DOC-03 One page owns each fact

- Rule: Keep each fact, number or decision on one page. Other pages link to it and never copy it.

## 2. File header

Use this header for all Markdown under `docs/`, plus `SECURITY.md` and `THREATS.md`. Start with `# Title` on line 1. Leave a blank line. Write `Status: <word>`, `Owner: <who>` and `Date: YYYY-MM-DD` on separate lines.

After `Date:`, add `Recheck:` and `Scope:` for a research note ([RES-02](research.md#res-02-each-note-has-date-recheck-date-scope-status-and-sources)). For an architecture decision record (ADR), add `Decision-makers:`. Leave a blank line after the header. Give the scope in one paragraph. For agent files, follow [harness.md section 2](harness.md#2-agentsmd-and-claudemd).

```text
# Title

Status: Proposed
Owner: the owner
Date: 2026-12-05

One paragraph of scope.
```

| Kind | Status words |
| --- | --- |
| standards, runbook | [README.md](README.md#status-words-and-evidence-labels) words |
| product, architecture | `draft`, or the README words |
| ADR | `Proposed`, `Accepted`, `Rejected`, `Superseded by NNNN` |
| plan | `active`, `done` |
| research note | [RES-02](research.md#res-02-each-note-has-date-recheck-date-scope-status-and-sources) fields |

### DOC-02 Each doc opens with status and date, and each folder README links every file

- Rule: Start each document above with this header. Each layout folder with a `README.md` must link every file from that index.

## 3. ADRs

An ADR records one decision. You need an ADR to raise a threshold ([HAR-03](harness.md#har-03-never-weaken-a-gate)) or to make a measure a gate ([HAR-07](harness.md#har-07-a-new-measure-starts-at-report)). Each decision that the architecture cites by number also needs an ADR.

Agents set the status to `Proposed`. Only the owner sets `Accepted` ([HAR-05](harness.md#har-05-only-the-owner-accepts)). After acceptance, only the status line can change. If the decision changes, write a new ADR that says `Supersedes NNNN`.

Add one to the highest file number in `docs/decisions/`. Use four digits. Never reserve or reuse numbers.

The template `docs/decisions/_template.md` follows MADR 4.0.0. Use the plain text header in section 2 with `Decision-makers:`. Include these sections.

- Context and Problem Statement
- Decision Drivers
- Considered Options (at least two)
- Decision Outcome with `Consequences` and `Confirmation`
- Pros and Cons (at least one con per option)
- More Information

### DOC-04 ADRs follow one template and name their confirmation

- Rule: Each ADR has the template parts and one `Status: <word>` line. Its `Confirmation` names a step ID or `manual: <who>`.
- Checked by: `protected-diff`, `review`.

## 4. Plans

Write a plan for work beyond one session or any irreversible change. Changes to public APIs, schemas or security code also require plans.

Start from `docs/plans/_template.md`. Save the plan in `docs/plans/active/YYYY-MM-DD-short-title.md`. Move it to `docs/plans/done/` in the commit that sets `done`. An approved plan covers every step in it ([autonomy tiers](agent-conduct.md#autonomy-tiers)).

Each plan requires these sections.

| Section | Content |
| --- | --- |
| Goal | The outcome and how the owner sees it |
| Paths | Globs the work may change |
| Steps | Checkboxes, each with one proof command |
| Gates | The `verify` tier and extra steps |
| Progress | One dated entry for the last session: the change, last proof and next step. Replace it each session. |
| Decision log | Each decision with its reason and date. Mark an agent's choice **Proposed**. |
| Not in scope | What the plan does not do |

Optional sections include Context, Design, Threat model, Options, Recommendation, Question for the owner and Harness suggestions. A harness plan also requires a Verdicts table and Lessons ([HAR-15](harness.md#har-15-keep-a-harness-change-only-on-evidence)).

### DOC-05 Plans are resumable

- Rule: Include the seven required sections. Name the next step in the Progress entry so another agent can resume without chat history.

## 5. Runbooks

A runbook explains how to operate the project or repository. Use these sections.

- When to use
- Before you start
- Steps (numbered, [WR-11](writing.md#wr-11-procedures))
- Check
- If a step fails
- Last run

### DOC-06 Runbooks are numbered procedures

- Rule: A runbook has the sections above, and each step ends with its proof.

## 6. Research notes

Keep project notes in `docs/research/`. Follow [research.md](research.md). The background studies are in the [template history](https://github.com/malivix/agent-harness-template/tree/719c3d4/docs/archive/background). Projects do not install them.

## 7. Generated files

Use `Generated by <command>. Do not edit by hand.` as a comment on line 1 of each generated file. The release tool generates `CHANGELOG.md` from commit messages ([GIT-13](git-review.md#git-13-the-changelog-is-generated-from-commits)). `harness sync` generates the files in [harness.md section 1](harness.md#1-file-tree).

### DOC-07 Generated files are never edited by hand

- Rule: Nobody edits a generated file by hand. Change the source and rerun the command.

### DOC-15 The config reference is generated from the schema

- Rule: **Proposed** Generate the user config reference from the config JSON Schema snapshot.

## 8. Docs that follow code

### DOC-09 A doc changes with the code it describes

- Rule: When a pull request changes documented behavior, update the document in that pull request or explain in the body why it remains correct.

### DOC-10 README and help examples run

- Rule: Every command example in `README.md` and `--help` text runs as a test and matches its stored output.

## 9. Comments

[CODE-34](code.md#code-34-comments-say-why) to [CODE-36](code.md#code-36-todo-names-an-issue) set what a comment says.

### DOC-11 No commented-out code

- Rule: Delete unused code. Never leave it in a comment. If a comment needs code, such as a grammar sample, use `code-comment: <reason>` in the language's comment format.

## 10. Incident notes

### DOC-14 An escaped defect has an incident note

- Rule: **Proposed** If a user encounters a defect in a release, include `docs/incidents/YYYY-MM-DD-short-title.md` in the fix. Give the severity, timeline, root cause, regression test path and the check that would have caught the defect.

## 11. Length and history

**Proposed.** Each extra word costs every reader time, and an agent loads the whole file into its context. Count words with `wc -w` on the whole file.

| Doc kind | Usual path | Maximum words |
| --- | --- | --- |
| Project README | `README.md` | 400 |
| Docs map | `docs/README.md` | 300 |
| Architecture doc | `docs/architecture/architecture.md` | 1,500 |
| Design page, one area | the project's design folder | 1,500 |
| Database doc | the project's schema or data folder | 1,500 |
| Roadmap | `docs/product/roadmap.md` | 800 |
| Plan | `docs/plans/active/*.md` | 1,500 |

A project that keeps design pages or a database doc adds the folder to the layout table first ([DOC-01](#doc-01-each-kind-of-doc-has-one-folder)).

### DOC-16 A doc stays within its word maximum

- Rule: **Proposed** Keep each doc in the table at or below its maximum. When a doc grows past it, cut text or split the doc by area.

### DOC-17 Reference docs say how things work today

- Rule: **Proposed** A reference doc describes the current state and holds no history. Reference docs are the README files, architecture, design and database docs, standards and runbooks. Git and pull requests keep the history. Dated entries belong in plans and decision records. The header `Date:` line stays, and a runbook's `Last run` section holds only the latest run.

## Rules in language packs

| ID | Pack |
| --- | --- |
| DOC-08 | rust (`packs/rust/standards/docs.md`) |
| DOC-12 | rust (`packs/rust/standards/docs.md`) |

## Retired IDs

IDs are never reused ([STD-01](README.md#std-01-one-prefix-per-file-ids-never-reused)).

| ID | Title | Why |
| --- | --- | --- |
| DOC-13 | Doc and data file names are lower-case kebab case | Never approved and no check exists. |
