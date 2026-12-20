---
name: debug-a-failure
description: Find the cause of a failed test, a FAIL or UNKNOWN row, or a check that did not run.
---

# Debug a failure

For a timeout or cancellation, start with [After an interruption](../ship-a-change/SKILL.md#after-an-interruption).

1. Read the step log and the row in `.artifacts/verify/<time>/gate.json`. Report a missing record. Find the first unexpected result.
2. Select the failed tier and the step ID from `harness/gates.toml`. For `lint@api`, use `lint`.
3. For tests, [separate the reports](../ship-a-change/SKILL.md#check-test-reports) before each retry.
   Run `harness verify <tier> --step <id>`. For one failed test, use the package's test command.
4. Check the input and result. SKIP and DEFER give no result for that step.
   If no unit changed, try `--all-units`. For a `when_changed` skip, run the missing check directly.
   For DEFER, identify the necessary CI check.
5. Predict the effect of one change. Make the change and repeat the check. Undo the change if it did not help.
6. Fix the cause. Never weaken a test. If a test contradicts the specification and nothing newer in the project supports the test, correct the test and say so in your report. If the specification looks wrong, run `harness blocked "<reason>"` and stop.

For command options, see [verification](../../../docs/standards/harness.md#33-verify-fast-and-verify-full).
For test results and changed assertions, see [test measures](../../../docs/standards/quality-measures.md#35-tests-pass-integrity-and-hygiene).

## If the failure continues

- Compare an access denial with the same action before your change. Report the exact denial without private data.
- For an earlier defect in Git, repeat the input in a clean worktree at the merge base (AGT-06).
  Run `harness check <id>` only for a built-in check. For a program, use the same command and environment.
  If you cannot repeat the check, report the cause as unknown.
- For the same sandbox denial at the base, report the step as `not run`. Continue other work (DONE-03).
- If your change needs the denied action, identify the necessary CI check. For a policy denial, follow AGT-07.
- After two failed attempts on your own defect, run `harness blocked "<reason>"`. Report both attempts.

## Reporting

Name the step, cause and fix. Quote the repeat result.
For a gate run, cite the row in `.artifacts/verify/<time>/gate.json`.
Include the step log path for details. An exit code alone cannot establish the cause.
For a missing result, give the reason and evidence.
