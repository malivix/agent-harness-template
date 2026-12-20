---
name: write-docs
description: Write or change a document, prompt, plan, research note or architecture decision record (ADR).
---

# Write a document

1. Identify the reader and the action or decision. Give the answer first.
2. Use the writing rules (WR) and their glossary if the project has the standards pack (`harness upgrade --packs standards`). Keep each fact in one place.
3. For project documents, give the title, status, owner, date and scope (DOC-02).
4. Select the applicable procedure below. Preserve exact commands, IDs, field names and output.

## Plan

1. Write the plan in `docs/plans/active/YYYY-MM-DD-<title>.md`. With the docs pack (`harness upgrade --packs docs`), copy docs/plans/_template.md.
2. Complete all seven required sections of DOC-05. Give one proof command for each step.
3. For a harness plan, add the verdicts and at most one lesson per batch (HAR-15).
4. At the end of each session, replace the Progress entry with the date, last result and next step. Move a completed plan to docs/plans/done with its status change.

## ADR

1. Write the ADR in `docs/decisions/NNNN-<title>.md`, with the next unused number after the highest ID, four digits. With the docs pack, copy docs/decisions/_template.md.
2. With the docs pack, add the file to docs/decisions/README.md. Give the drivers, two or more options, costs, benefits and recommendation.
3. Set the status to **Proposed**. Only the owner accepts an ADR.

## Research

1. State the question, decision and criteria before the search. Use RES-01 for the size class.
2. With the docs pack, use the header in docs/research/README.md. Read each source. Mark evidence, inference and unknowns separately.
3. Give the source links and read dates. Set the recheck date within the project limit.

## Examine the text

1. For a prompt or agent map, give `fresh-reader` the files and one question. Do not include the expected answer.
2. Correct each ambiguity. Compare the result with the procedure.
3. Do a plain-language pass. Read the whole text again as a new reader. Rewrite each sentence that sounds inflated, padded or formulaic in plain words, and keep its meaning. Keep commands, IDs and numbers exact. Count the words with `wc -w` and compare the count with the maximum for the doc kind (DOC-16). If a humanizer skill is installed, you can use it as an aid. Then run `harness verify fast`.

## Reporting

Give the changed files, result and remaining limits. For an ADR, give the options and the decision for the owner.
