---
name: write-docs
description: Write or change a document, plan, decision record, prompt, skill or AGENTS.md. Use when the output is text that people or agents read later.
---

# Write a document

1. Name the reader and what they must do or decide. Put that answer in the first lines.
2. Search for the fact first. If it has a home, change it there and link to it. Do not write it twice.
3. Write, then cut. Delete each sentence that would not change what the reader does.
4. Check every command, path and number against the project. Run `harness verify fast`; it finds broken links.

## Form

| Content | Form |
| --- | --- |
| Steps | Numbered list, one action each, exact command |
| Three or more like items | Table |
| Flow with branches, states, or parts that call each other | Mermaid diagram of at most 12 nodes, then one sentence that says what to notice |
| One fact | One sentence |

## Text for agents

These rules apply to prompts, skills, `AGENTS.md` and error messages.

- Write a duty as a direct command that names the object: "Add a test for every bug you fix."
- Do not hide a duty in "never ... without ..." or "if you ...". Use "if" only for a real branch.
- Name the exact command, file, field or limit. Leave out words such as "appropriate", "relevant" and "as needed".
- Say which source wins when two can disagree.
- Forbid only concrete acts. Delete general advice such as "handle edge cases".
- Keep full grammar: remove rules, not articles.
- Start a skill description with what it does, then "Use when ..." with words the user or a check would print.

## Document kinds

- **Plan:** `docs/plans/active/YYYY-MM-DD-<title>.md` with goal, paths, steps (each with a proof command), gates, progress, decision log and what is out of scope. Replace the progress entry after each session and name the next step.
- **Decision (ADR):** `docs/decisions/NNNN-<title>.md` with the options, the costs, your recommendation and status **Proposed**. Only the owner accepts it.
- Copy the template of the folder, if any.
- **Research:** the question, the answer, then evidence. Mark each claim as measured, reported or your inference, with its source and date. Keep each result as one row in a findings table.

## Condense notes

When a folder of notes passes about 5,000 words:

1. Write one synthesis for its readers. Keep each number with its sample size.
2. If a commit holds the raw files, name it and delete them. Else keep them.
3. Let a fresh agent look for lost facts.
