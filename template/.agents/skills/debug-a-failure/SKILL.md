---
name: debug-a-failure
description: Find the cause of a failing verify step or test. Use when a verify row shows FAIL or a test fails for an unclear reason.
---

# Debug a failure

1. Read the FAIL row: parsed diagnostics, a fix line, then a log path under `.artifacts/verify/<time>/`. Read the whole log.
2. Rerun only that step: `harness verify fast --step <id>`, or one test with the pack's one-test command (the rust pack: `cargo nextest run --locked -p <package> <test-name>`).
3. Form one hypothesis, change one thing, rerun. Undo a change that did not help.
4. Fix the cause, not the check.
5. After two failed attempts on the same step, run `harness blocked "<reason>"` and report.

## Reporting

The step, the log path, the cause, the fix and the passing rerun, or why you stopped.
