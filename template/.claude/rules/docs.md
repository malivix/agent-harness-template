---
paths:
  - "**/*.md"
---

# Docs

- Write short, plain, direct sentences. Lead with the point. Prefer a table or list to prose.
- DOC-02: a doc opens with `# Title`, then `Status:`, `Owner:` and `Date:` lines and one scope paragraph.
- DOC-03: each fact has one home; link to it instead of copying it.
- WR-05: no em or en dashes.
- DOC-04, HAR-05: an ADR starts from `docs/decisions/_template.md` with status Proposed and the highest ADR number plus one; only the owner accepts it.
- DOC-05: a plan starts from `docs/plans/_template.md` and states Goal, Paths, Steps, Gates, Progress, Decision log and Not in scope; its last Progress entry names the next step.
- The `links` step fails on a broken relative link, anchor or backticked repo path.
