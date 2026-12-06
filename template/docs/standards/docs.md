# Docs

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Where each kind of doc lives, how it opens, and the shape of ADRs, plans, runbooks and generated files. Only the owner changes a rule. Prose rules: [writing.md](writing.md). Research: [research.md](research.md). API doc comment formats are language-specific; each pack supplement owns its format.

## 1. Layout

| Path | Holds |
| --- | --- |
| `docs/standards/` | Normative rules with IDs ([README.md](README.md)) |
| `docs/decisions/` | ADRs `NNNN-short-title.md`, a `README.md` index, `_template.md` |
| `docs/plans/active/`, `docs/plans/done/` | Plans, from `docs/plans/_template.md` |
| `docs/runbooks/` | Numbered procedures, a `README.md` index |
| `docs/research/{topics,tools,spikes,background}/` | Research notes, tool facts, spike notes, background research |
| `docs/product/`, `docs/architecture/` | Scope and roadmap, architecture and contracts |
| `docs/quality/history.jsonl` | Quality history; the ratchet writes it from its first run |
| `docs/owner-queue.md` | T3 items waiting for the owner ([autonomy tiers](agent-conduct.md#autonomy-tiers)) |
| Root `README.md`, `SECURITY.md`, `THREATS.md` | Docs for people; threat model ([SEC-01](security.md#sec-01-each-trust-boundary-has-a-threat-entry)) |
| Source doc comments | API docs, in the format of the pack supplement |

### DOC-01 Each kind of doc has one folder

- Rule: A new doc goes in its kind's folder in the layout table. A new kind of doc needs a table row first.

### DOC-03 One page owns each fact

- Rule: Each fact, number or decision has one owner page. Other pages link it and never copy it.

## 2. File header

Every Markdown file under `docs/`, plus `SECURITY.md` and `THREATS.md`, opens with one header form: `# Title` on line 1, a blank line, then three lines `Status: <word>`, `Owner: <who>` and `Date: YYYY-MM-DD`, a blank line, and one paragraph of scope. A research note adds its `Recheck:` and `Scope:` lines after `Date:` ([RES-02](research.md#res-02-each-note-has-date-recheck-date-scope-status-and-sources)); an ADR adds `Decision-makers:`. Agent files follow [harness.md section 2](harness.md#2-agentsmd-and-claudemd).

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

- Rule: Every doc above opens with this header. Each layout folder with a `README.md` links every file in it.

## 3. ADRs

An ADR records one decision. It is required to raise a threshold ([HAR-03](harness.md#har-03-never-weaken-a-gate)), to promote a measure to a gate ([HAR-07](harness.md#har-07-a-new-measure-starts-at-report)), and for each decision the architecture cites by number. Agents write it as `Proposed`; only the owner sets `Accepted` ([HAR-05](harness.md#har-05-only-the-owner-accepts)). An Accepted ADR changes only its status line; a changed decision is a new ADR that says `Supersedes NNNN`.

Numbering has one rule: the next number is the highest number among the files in `docs/decisions/` plus one, written with four digits. Numbers are never reused or reserved ahead.

The template `docs/decisions/_template.md` follows MADR 4.0.0 with the plain-line header of section 2 plus `Decision-makers:`; Context and Problem Statement; Decision Drivers; Considered Options (at least two); Decision Outcome with `Consequences` and `Confirmation`; Pros and Cons (at least one con each); More Information.

### DOC-04 ADRs follow one template and name their confirmation

- Rule: Each ADR has the template parts and one `Status: <word>` line. Its `Confirmation` names a step ID or `manual: <who>`.
- Checked by: `protected-diff`, `review`.

## 4. Plans

A plan is required for work longer than one session, or a change to a public API, a schema, security code or anything irreversible. It starts from `docs/plans/_template.md`, lives in `docs/plans/active/YYYY-MM-DD-short-title.md` and moves to `docs/plans/done/` in the commit that sets `done`. An approved plan covers every step inside it ([autonomy tiers](agent-conduct.md#autonomy-tiers)).

Required sections:

| Section | Content |
| --- | --- |
| Goal | The outcome and how the owner sees it |
| Paths | Globs the work may change |
| Steps | Checkboxes, each with one proof command |
| Gates | The `verify` tier and extra steps |
| Progress | One dated entry per session: change, last proof, next step |
| Decision log | Each decision with reason and date; an agent's pick is marked **Proposed** |
| Not in scope | What the plan does not do |

Optional sections, used when the work needs them: Context, Design, Threat model, Options, Recommendation, Question for the owner, and Harness suggestions. A harness plan adds a Verdicts table and Lessons ([HAR-15](harness.md#har-15-keep-a-harness-change-only-on-evidence)).

### DOC-05 Plans are resumable

- Rule: A plan has the seven required sections above, and its last Progress entry names the next step, so a fresh agent resumes with no chat history.

## 5. Runbooks

A runbook is a procedure to operate the project or its repository. Sections: When to use, Before you start, Steps (numbered, [WR-11](writing.md#wr-11-procedures)), Check, If a step fails, Last run.

### DOC-06 Runbooks are numbered procedures

- Rule: A runbook has the sections above, and each step ends with its proof.

## 6. Research notes

Folder: `docs/research/`. Everything else: [research.md](research.md).

## 7. Generated files

Line 1 of a generated file is `Generated by <command>. Do not edit by hand.`, in the file's comment form. `CHANGELOG.md` is generated by the release tool from commit messages ([GIT-13](git-review.md#git-13-the-changelog-is-generated-from-commits)). `harness sync` generates the files [harness.md section 1](harness.md#1-file-tree) lists.

### DOC-07 Generated files are never edited by hand

- Rule: Nobody edits a generated file by hand. Change the source and rerun the command.

### DOC-15 The config reference is generated from the schema

- Rule: **Proposed**: the user config reference is generated from the config JSON Schema snapshot.

## 8. Docs that follow code

### DOC-09 A doc changes with the code it describes

- Rule: A pull request that changes behavior a doc describes changes that doc, or its body says why the doc still holds.

### DOC-10 README and help examples run

- Rule: Every command example in `README.md` and `--help` text runs as a test and matches its stored output.

## 9. Comments

[CODE-34](code.md#code-34-comments-say-why) to [CODE-36](code.md#code-36-todo-names-an-issue) set what a comment says.

### DOC-11 No commented-out code

- Rule: Delete unused code; never leave it in a comment. A real need, such as a grammar sample, uses a `code-comment: <reason>` marker in the language's comment form.

## 10. Incident notes

### DOC-14 An escaped defect has an incident note

- Rule: **Proposed**: the fix for a defect a user met in a release adds `docs/incidents/YYYY-MM-DD-short-title.md` with severity, timeline, root cause, regression test path and the check that would have caught it.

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
