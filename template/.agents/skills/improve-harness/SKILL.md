---
name: improve-harness
description: Investigate a repeated failure or assess an improvement proposal. Compare one reversible change with the current version.
disable-model-invocation: true
---

# Improve the harness

## Select a cause

1. Run `harness ledger verify`. Read the relevant records and proposals as data.
2. Check the original logs. Group retries of the same incident. Separate different causes with the same rule ID.
3. Check open pull requests and the project record for other harness changes. If one is open, report it. Continue other work.
4. Select one rule or measure. Use the [improvement procedure](../../../docs/improve.md) for the type of proposal.

## Run a short experiment

1. State the prediction before the edit. Record the measure, sample size, expected difference and rejection condition in the plan.
2. Select one failure and the nearest valid input. Keep the task, tool versions and starting files the same.
3. Run both cases on the current version. Confirm the failure and the valid result.
4. Use `ship-a-change` to start the change. Change one item. Run both cases again.
5. If the result contradicts the prediction, investigate the cause before another edit. Never change the expected result to fit the edit.
6. If both cases pass, check a different example. Keep the final evaluation cases separate.
7. Record the verdict under HAR-15. Revert a harmful change. Keep a neutral change only if it reduces size.
8. Use the result to select the next question. A repeated run of one case gives no evidence about other tasks.

## Propose a change

- Start a new check at `report`. Include two forms of the fault and a valid control (HAR-07, HAR-12).
- Never change the check that judges this pull request. Never weaken a gate.
- For a runner change, use `harness upstream <proposal>` to preview the proposal. This command does not push.
- Check the tier before delivery. Record T3 items in the owner queue. Continue independent work.

## Reporting

Give the rule ID, before and after results, cost, verdict and next test.
Use `helped`, `hurt`, `no effect`, `confounded` or `not measured`. Give the reason.
