---
name: debug-a-failure
description: Find the cause of a failing verify step or test. Use when a verify row shows FAIL or a test fails for an unclear reason.
---

# Debug a failure

1. Read the FAIL row: parsed diagnostics, a fix line, then a log path under `.artifacts/verify/<time>/`. Read the whole log.
2. Rerun only that step: `harness verify fast --step <id>`, or one test with the pack's one-test command (the rust pack: `cargo nextest run --locked -p <package> <test-name>`).
3. Form one hypothesis, change one thing, rerun. Undo a change that did not help.
4. Fix the cause, not the check.
5. When the step still fails, name the case:
   - **A sandbox or OS denial.** The log shows the denial itself: `Operation not permitted`, `EPERM` or a sandbox message. If your diff does not add the denied action, confirm the same denial on the merge base (`harness check <id>` in a clean merge-base worktree). Do not ask and do not block. Report the step as not run, denied by the sandbox, with the quoted denial and the log path (DONE-03 in `docs/standards/done.md`), and continue. If your diff adds the denied action, say so: only CI can show that the step passes. A policy-hook deny is not this case: follow `docs/standards/agent-conduct.md`.
   - **A check your diff did not cause:** follow AGT-06 in `docs/standards/agent-conduct.md`.
   - **A failure in your own change:** after two failed attempts on the same step, run `harness blocked "<reason>"` and report. An attempt is a fix you tried; a timeout or a tool that failed to start is not one: find out why and rerun.

## Reporting

The step, the log path, the cause, the fix and the passing rerun, or why you stopped. For a denied step: the step, "not run", the quoted denial and the log path.
