# Plan: Short title in sentence case

Status: active
Owner: agent
Date: YYYY-MM-DD

Use this form for work across sessions and changes that are hard to reverse.
Include changes to public APIs, schemas or security code (DOC-05 in `docs/standards/docs.md`).
A small change needs no plan (AGT-01 in `docs/standards/agent-conduct.md`).

1. Copy this file to `docs/plans/active/YYYY-MM-DD-short-title.md`.
2. Replace the text in angle brackets. Keep the seven sections from Goal to Not in scope.
   Keep the plan within its word maximum (DOC-16 in `docs/standards/docs.md`).
3. For harness plans, keep Verdicts and Lessons. Remove optional sections that do not affect a decision.
4. At completion, set `Status: done`. Move the file to `docs/plans/done/` in the same commit.
   For a milestone, wait for the owner to accept it first.

Do not ask again about steps in an approved plan.
Check project and forge rules for required reviews.

## Goal

<What result will the owner see? Show the command if possible.>

## Paths

<List permitted patterns in backticks. Edit only files that match (AGT-02).>

- `<glob>`

## Steps

- [ ] 1. <What to do>. Proof: `<one command>`
- [ ] 2. <What to do>. Proof: `<one command>`

## Gates

<Give the `harness verify` tier and any extra steps.>

## Progress

<Keep one dated entry for the last session. Replace it each session. Git keeps the earlier entries.>

- YYYY-MM-DD: <change>. Proof: `<command>` printed `<line>`. Next: step <N>.

## Decision log

Mark agent decisions **Proposed**. Start each owner decision with `Owner:`.

| Date | Decision | Why |
| --- | --- | --- |

## Not in scope

- <What this plan does not do.>

## Context

<Optional. Link to facts that a new reader needs (DOC-03).>

## Design

<Optional. Use one table per area. Mark each row **Proposed** unless it names the owner.>

## Threat model

<Optional. For security work.>

| Who | What they can do | What this design does |
| --- | --- | --- |

## Options

<Optional. Give at least two options and the cost of each.>

## Recommendation

<Optional. Mark the choice **Proposed**. Give the reason.>

## Question for the owner

<Optional. Give one question per decision. Mark the recommendation **Proposed**.
Add T3 items to `docs/owner-queue.md`. Continue independent work.>

## Verdicts

<Required for harness plans (HAR-15 in `docs/standards/harness.md`). Optional otherwise.>

<Before an experiment, state the prediction, sample size and result that would disprove it.>
<Compare both versions on the same inputs. Give counts, cost and limits.>
<Use `helped`, `hurt`, `no effect`, `confounded` or `not measured`.>

| Change | Before → after | Verdict | Why |
| --- | --- | --- | --- |

## Lessons

<For harness plans, keep at most one lesson per batch. If all its evidence is `confounded`, add "(hypothesis)".>

- Cue: <what you saw>. Lesson: <what to do next time>. Evidence: <verdict rows>.

## Harness suggestions

<Optional. Record defects and possible changes. The owner decides.>

| Seen | Suggestion |
| --- | --- |
