# Research

Status: **Proposed**
Owner: agent
Date: 2026-12-12

This folder contains project research. The research standard (RES) gives the method for each type of question; it is in the standards pack, added with `harness upgrade --packs standards`.

## Folders

| Path | Content | File name |
| --- | --- | --- |
| `topics/` | One topic for a standard, a decision record or a quality measure | `short-topic.md` |
| `tools/` | One tool with its version, release date, read date, activity and cooldown (RES-06) | `tool-name.md` |
| `spikes/` | One dated note per experiment (RES-11) | `YYYY-MM-DD-sq-NN-short-name.md` |
| [open-spikes.md](open-spikes.md) | Open experiments and questions without an ID | |

## Source notes

The original studies are in the [template history](https://github.com/malivix/agent-harness-template/tree/719c3d4/docs/archive/background).
Use the template revision for your project.

## Note header

Use the DOC-02 header with the two extra lines from RES-02.

```text
# Title

Status: research note, **Proposed**
Owner: agent
Date: YYYY-MM-DD
Recheck: YYYY-MM-DD
Scope: <the question, the size class and what is out of scope>
```

1. Before the search, state the question, criteria, size class, decision and exclusions (RES-01).
2. Set the recheck date within 6 months, or the value of `[docs] research_recheck_months` in `harness/project.toml`.
3. Open each source you cite in this session (RES-03). Give the answer first. Separate observations from inferences (RES-04).
4. End with `## Sources`. Give the link and read date for each source.

## Spikes

A spike is a short experiment. It answers one question that blocks a rule or a quality measure.

1. Get the ID from [open-spikes.md](open-spikes.md). Use a `chore/sq-NN-<name>` branch.
2. Run the smallest experiment that can answer the question. For a comparison, use the same cases for both versions.
3. Merge only the dated note in `spikes/`. Never merge the branch or its code. A spike can propose a rule change only.

| Section | Include |
| --- | --- |
| Question | What result would change the decision? |
| Setup | Inputs and versions |
| Method | Exact commands |
| Results | Observed values and units for each case |
| Inference | What the observations suggest |
| Answer | The shortest supported answer |
| Unblocks | The rule or measure that needs the answer |
| Still unverified | Missing cases or checks and the reasons |
| Proposed changes | What to keep, change or reject |
| Sources | Links and read dates |
