# Writing

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Only the owner changes a rule. These rules cover Markdown, skills, agent prompts, commit bodies and CLI messages. Review checks them; no step does.

### WR-01 One idea per sentence

- Rule: One idea per sentence. Aim for 25 words or fewer.

### WR-02 Active voice, present tense

- Rule: Make the actor the subject. Write in the present tense.

### WR-03 Plain words

- Rule: Use the short common word. Explain a term of art or an abbreviation at its first use.

### WR-04 No filler and no vague words

- Rule: Cut filler and hedges such as `should`, `ideally`, `try to`, `as needed`, `simply`, `just`, `robust`, `leverage`.

### WR-05 No dashes as punctuation

- Rule: No em or en dash. Use a comma, a colon or two sentences.

### WR-06 One name per thing

- Rule: One name for each concept in docs, code and messages.

### WR-07 Tables and diagrams

- Rule: Use a table for a list of like things and a Mermaid diagram for a flow.

### WR-08 Detail only where it changes a decision

- Rule: Give a number, limit or example only when a reader would decide differently without it.

### WR-09 Every claim has a source or a label

- Rule: A claim about another tool or a spec links its research note; mark any other claim **unverified** or **Decided**.

### WR-10 Decide and state

- Rule: A design document states the decision and its reason, not the research.

### WR-11 Procedures

- Rule: Number the steps. Start each with a verb. Give the exact command and the expected output line.

### WR-12 Must, never, can

- Rule: "must" or "never" for a hard rule, "can" for an option.

### WR-13 Reports lead with the answer

- Rule: Start with the answer. Then what changed, the command and output line that prove it, and what is not verified.

### WR-14 Read it fresh before you finish

- Rule: Before you finish a durable document, cut chatbot phrases and inflated claims. For `AGENTS.md` and agent prompts, then give it to the `fresh-reader` agent with one question; for other documents the fresh read is optional.

### WR-15 A claim about privacy or security states its limit

- Rule: A sentence that says a thing is safe, blocked or protected names what it does not cover.

### WR-16 Use the glossary term

- Rule: Use the term the glossary lists.

## Glossary

| Term | Meaning |
| --- | --- |
| accept | The owner sets a rule, an ADR or a milestone to accepted. Only the owner accepts. |
| agent | An AI coding tool, such as Claude Code or Codex, or a subagent it starts. |
| default branch | The branch pull requests merge into (`harness/project.toml` `[workspace] default_branch`, `main` by default). |
| examined count | The number of items a step looked at; zero proves nothing and fails. |
| gate | The steps of one tier that a change must pass, run by `harness verify <tier>`. Also the last stage word. |
| hook | A command the agent tool or git runs around an action. |
| measure | One QM row: what is counted, by which tool, in which tier. |
| merge base | The last commit a branch shares with the default branch. |
| milestone | A named stage of the roadmap, such as `M1`, with acceptance tests ([DONE-07](done.md#done-07-a-milestone-is-done-when-its-acceptance-tests-pass-and-the-owner-accepts)). |
| owner | The person who decides for the repository. |
| planted fault | A known bad input in a check's own tests that proves the check catches it. |
| reviewer agent | An agent in a fresh context that reviews a diff. |
| reward hacking | Making a check pass without doing the task, such as by editing the test. |
| spike | A short experiment that answers one question; only its dated note merges. |
| step | One entry in `harness/gates.toml`, with an ID. |
| stage words | `planned`, `report`, `baseline`, `ratchet`, `gate` ([quality-measures.md section 1.2](quality-measures.md#12-stages)). |
| status words | **Decided**, **Proposed**, **unverified**, **Retired** ([README.md](README.md#status-words-and-evidence-labels)). |
| tier | `fast`, `full` or `scheduled`: which steps run and where. An autonomy tier is T0 to T4 ([agent-conduct.md](agent-conduct.md#autonomy-tiers)). |
| owner queue | `docs/owner-queue.md`: the T3 items waiting for the owner. |
| trailer | A `Key: value` line at the end of a commit body, such as `Test-change:`. |
| worktree | A second checkout of the repository in its own folder, on its own branch. |
| harness | The gate runner binary and its files, run as `harness <command>`. |

The project adds its own terms to this table.

## Retired IDs

IDs are never reused ([STD-01](README.md#std-01-one-prefix-per-file-ids-never-reused)).

| ID | Title | Why |
| --- | --- | --- |
| WR-17 | No contractions or Latin abbreviations | Retired with the `prose` check: style, not a defect. |
| WR-18 | No listed phrasal verbs | Retired with the `prose` check: style, not a defect. |
