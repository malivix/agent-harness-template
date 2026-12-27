# Agent Technical English

Status: **Proposed**
Owner: the owner
Date: 2026-12-25
Recheck: 2027-06-25

These rules cover text that an agent reads: instructions, skills, plans, error messages and reports.

## Rules

- **ATE-01** Write a duty as a direct command that names its object: "Add a test for every bug you fix."
- **ATE-02** Replace "never ... without" and "never ... unless" by the command: "Run `make check` before you commit."
- **ATE-03** Use "if" and "when" only for a real branch: "If the project has a remote, open a pull request."
- **ATE-04** Name the exact command, file, field, limit or error text: "within 72 characters", not "short". Delete appropriate, relevant, properly and as needed.
- **ATE-06** Say which source wins when two can disagree.
- **ATE-07** Forbid only a concrete act. Delete advice such as "be careful".
- **ATE-09** State each rule and fact in one place. Link to it.
- **ATE-10** Write full sentences with articles. Shorten by removing rules, not words.
- **ATE-13** In an error message, say what is wrong, where, and what to do, each on its own line: `error[links]: the file b.md does not exist`, `--> docs/a.md:4`, `= help: correct the path, or restore the file`.
- **ATE-14** Start a skill description with what the skill does, then "Use when ..." with words that a user or a check prints.
- **ATE-15** In a report, give each feature one line, in plain words for a reader without context: what it does for the user, and whether it is merged. Then name what was checked, what was not, each failure and each unrequested choice. Leave out file lists, counts and internal names.
- **ATE-16** Keep at most 12 rules in one text, as a list and not a table. Remove one before you add one. Put a rule in the file that the agent reads when the rule applies.

Ask a fresh reader one question about the text. If the answer is wrong, rewrite it.

Word limits, with no check: root `AGENTS.md` 550, a skill 450, a reply after a change 100, a pull request body 150, a row in a decision log 60.

No study tested these rules as a whole. The [evidence](https://github.com/malivix/agent-harness-template/blob/main/docs/research/outside.md) is in the template repository.
