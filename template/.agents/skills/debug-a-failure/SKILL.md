---
name: debug-a-failure
description: Find the cause of a failed test, a FAIL or UNKNOWN row, or a check that did not run.
---

# Debug a failure

1. Read the row in `.artifacts/verify/<time>/gate.json` and the step log. Find the first unexpected result.
2. Use the tier that failed. For a row such as `lint@api`, use the step ID `lint` from `harness/gates.toml`.
3. Use `harness verify <tier> --step <id>`. For one failed test, use the test command for that package.
4. Confirm that the intended step ran on the intended input. SKIP and DEFER give no result for that step.
5. Predict what one change will do. Make that change. Repeat the same check. Remove your change if it made no improvement.
6. Correct the cause. Never weaken a test. If the test or specification looks wrong, use `harness blocked "<reason>"` and stop.

## If the failure continues

- If the system denies access, compare the denied action with the actions before your change. Report the exact denial without private data.
- For an earlier defect, compare the same input in a clean worktree at the merge base (AGT-06).
  Use `harness check <id>` only for a built-in check. For a program, use the same command and environment.
  If you cannot repeat the check, report the cause as unknown.
- For an unchanged sandbox denial at the base, report the denied step as `not run`. Continue other work (DONE-03).
- If your change needs the denied action, state that CI must check it. For a policy denial, follow AGT-07.
- After two failed attempts on your own defect, use `harness blocked "<reason>"`. Report both attempts.

## Reporting

Name the step, cause, log path and fix. Quote the result of the repeat check.
For a check that did not run, give the reason and the evidence.
