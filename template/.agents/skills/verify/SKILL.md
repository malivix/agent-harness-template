---
name: verify
description: Choose a check, read its result and find the cause of a failure. Use while you change code, before handover, when a test or `harness verify` fails, or when a check gave no result or did not run.
---

# Verify a change

## Choose the check

1. While you work, run the smallest check that can fail: one test, or steps from `harness/gates.toml`, such as `harness verify test clippy`.
2. Before handover, run `harness verify`.
3. Add what fits the change:

| Change | Also |
| --- | --- |
| Security | Steps with `secrets`, `security`, `audit` or `vuln` in the ID. Test hostile input. |
| Data on disk | Test a write that fails halfway. Read a file of the old version. |
| Public interface | Run all tests. Test the old call. |
| Performance | Time old and new five times on one input. Compare medians. |
| User interface | Use the changed screen by keyboard and at phone width. |
| Documents | Run each harmless example. |

## Read the result

The last line gives the result and names each failed check. `help: run only ...` repeats them. `--rerun` ignores reused passes.

- **`error[<check>]`**: Blocks. The lines below say where, why and what to do.
- **`warning[<check>]`**: Does not block. Repair it, or say why it stays.
- **`no result`**: It checked nothing. Treat it as failed.
- **`did not run`**: The reason follows.
- **`verify incomplete`**: A named check did not run. Never report a pass.
- **`only CI runs`**: Report it. Without CI, run the printed command.
- **Import error in a new worktree**: Run the project's install command.
- **Passes alone, fails together**: Give each test its own folder, port and data.
- **Timeout, or a result that changes**: Repeat in a [clean copy](../ship-a-change/SKILL.md#when-a-result-looks-wrong).
- **Permission denied by the sandbox**: Run it outside. If refused, report it as not run and name the CI check that covers it.

## Find the cause

1. Read the first `error[...]`, then its log.
2. Repeat only that step or test.
3. State one cause and the result you expect. Change one thing and repeat. Undo it if the result differs.
4. Fix the cause, not the check. For a wrong test or specification, follow Safety in `AGENTS.md`.
5. To see whether your change caused it, repeat in a clean copy of `"$(git merge-base <default-branch> HEAD)"` instead of `HEAD`. If it fails there too, report step and log, and continue.

After three wrong causes, read the code path from the start and list what you ruled out. Run `harness blocked "<reason>"` when no cause is left.
