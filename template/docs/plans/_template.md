# Plan: Short title in sentence case

Status: active
Owner: agent
Date: YYYY-MM-DD

This file is the template for every plan. Copy it to `docs/plans/active/YYYY-MM-DD-short-title.md` and replace each line in angle brackets. A plan is required for work longer than one session, or for a change to a public API, a schema, security code or anything hard to reverse ([DOC-05](../standards/docs.md#doc-05-plans-are-resumable)). The plan moves to `docs/plans/done/` in the commit that sets `Status: done`. A milestone plan moves when the owner accepts the milestone.

The seven sections from Goal to Not in scope are required. The sections after them are optional: keep one only when it changes a decision, and delete the rest. An approved plan covers every step inside it, so the agent does not ask the owner again for those steps.

## Goal

<The outcome, and how the owner sees it. A command block that shows the result is best.>

## Paths

<The globs the work may change, in backticks. An agent edits only files these match (AGT-02).>

- `<glob>`

## Steps

- [ ] 1. <What to do>. Proof: `<one command>`
- [ ] 2. <What to do>. Proof: `<one command>`

## Gates

<The `harness verify` tier, and any extra step this plan adds.>

## Progress

<One dated entry per session: what changed, the last proof and the next step.>

- YYYY-MM-DD: <change>. Proof: `<command>` printed `<line>`. Next: step <N>.

## Decision log

Agent picks are marked **Proposed**. A row the owner decided starts with "Owner:".

| Date | Decision | Why |
| --- | --- | --- |

## Not in scope

- <What this plan does not do.>

## Context

<Optional. Facts a fresh reader needs before the steps make sense. Link, never copy (DOC-03).>

## Design

<Optional. One table per area. Every row is **Proposed** unless it names the owner.>

## Threat model

<Optional. For security work.>

| Who | What they can do | What this design does |
| --- | --- | --- |

## Options

<Optional. At least two options, each with its cost.>

## Recommendation

<Optional. The pick and the reason, marked **Proposed**.>

## Question for the owner

<Optional. One question per decision, with the agent's pick marked **Proposed**. A tier T3 item also goes into the [owner queue](../owner-queue.md).>

## Verdicts

<Required for a harness plan ([HAR-15](../standards/harness.md#har-15-keep-a-harness-change-only-on-evidence)); optional otherwise. A verdict is `helped`, `hurt`, `no effect`, `confounded` or `not measured`.>

| Change | Before → after | Verdict | Why |
| --- | --- | --- | --- |

## Lessons

<Harness plans. At most one lesson per batch. A lesson that rests only on `confounded` rows is marked "(hypothesis)".>

- Cue: <what you saw>. Lesson: <what to do next time>. Evidence: <verdict rows>.

## Harness suggestions

<Optional. Harness defects seen during the work. Suggestions only; the owner decides.>

| Seen | Suggestion |
| --- | --- |
