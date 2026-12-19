---
paths:
  - "**/*.md"
---

# Docs

- Use the writing guide in `docs/standards/writing.md`. Give the answer first. Give one action per sentence.
- DOC-02: a doc opens with `# Title`, then `Status:`, `Owner:` and `Date:` lines and one scope paragraph.
- DOC-03: each fact has one home. Link to it instead of copying it.
- WR-05: no em or en dashes.
- DOC-04, HAR-05: an ADR starts from `docs/decisions/_template.md` with status Proposed and the highest ADR number plus one. Only the owner accepts it.
- DOC-05: use `docs/plans/_template.md`. Include Goal, Paths, Steps, Gates, Progress, Decision log and Not in scope. Its one Progress entry, replaced each session, names the next step.
- The `links` step fails on a broken relative link, anchor or backticked repo path.
