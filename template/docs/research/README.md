# Research

Status: **Proposed**
Owner: agent
Date: 2026-12-05

This folder holds research notes, tool notes, spike notes and background research. The method is in [research.md](../standards/research.md): state the question first (RES-01), fetch each source you cite (RES-03) and keep findings apart from inference (RES-04).

## Folders

| Path | Holds | File name |
| --- | --- | --- |
| `topics/` | One note per topic that feeds a standard, an ADR or a QM row | `short-topic.md` |
| `tools/` | One note per outside tool: version, release date, read date, activity, cooldown (RES-06) | `tool-name.md` |
| `spikes/` | One dated note per spike; the spike code never merges (RES-11) | `YYYY-MM-DD-sq-NN-short-name.md` |
| [background/](background/quality-agent-harness.md) | Research this template was built on; read-only, kept unchanged | as copied |
| [open-spikes.md](open-spikes.md) | The index of open spikes and questions with no spike ID yet | |

## Note header

A research note opens with the common header lines of [DOC-02](../standards/docs.md#doc-02-each-doc-opens-with-status-and-date-and-each-folder-readme-links-every-file), then two more lines (RES-02):

```text
# Title

Status: research note, **Proposed**
Owner: agent
Date: YYYY-MM-DD
Recheck: YYYY-MM-DD
Scope: <the question, the size class and what is out of scope>
```

The recheck date is at most the number of months that `harness/project.toml` sets in `[docs] research_recheck_months` after the date. The note gives the answer first and ends with `## Sources`, one link and read date per source.

## Spikes

A spike answers one question that blocks a rule or a QM row. It runs on a `chore/sq-NN-<name>` branch that never merges. Only its dated note under `spikes/` merges, with these sections: Question, Setup, Method, Results, Inference, Answer, Unblocks, Still unverified, Proposed changes, Sources. The spike ID comes from [open-spikes.md](open-spikes.md). A spike proposes a rule change; it never makes one.
