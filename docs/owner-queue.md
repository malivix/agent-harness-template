# Owner queue

Every item that waits for the owner (design D-6). Agents add T3 items with `harness owner-queue add` and ask one question with `harness owner-queue ask`.

The last column also gives the workaround for today. Raw trials for OQ-005 to OQ-010: `git show 719c3d4:docs/plans/active/production-readiness.md`.

## Open

| ID | Date | Item | Tier | Why | Proposed answer | Blocks |
| --- | --- | --- | --- | --- | --- | --- |
| OQ-003 | 2026-12-12 | Isolate concurrent runner test fixtures | T3 | Two test processes in one checkout can delete each other's fixtures. | **Proposed**: Reserve a separate folder for each fixture. Review other fixed test paths. | Concurrent suites in one checkout. Use separate checkouts. |
| OQ-005 | 2026-12-13 | Check shared Cargo inputs in workspaces with a root package | T3 | A shared lint or test input broke a member, but `harness verify fast` tested only the root and passed. | **Proposed**: Select all crates when a declared build input belongs to the root package or a member path is ambiguous. Repeat checks for old snapshots. Also evaluate selecting crates with unresolved local dependencies and their dependents on any edit; one unrelated edit then ran 17 tests among 64 members. | The fast check for shared Cargo changes. Use `harness verify fast --all-units`. |
| OQ-006 | 2026-12-13 | Check retained settings before the first installation write | T3 | A bad tools table stopped `init` after it had changed eight tracked files and written the lock. | **Proposed**: Read `gates.toml`, `quality.toml` and `tools.toml` before any write. Reject unreadable or linked files. Keep all limits and local files. | Safe installation over old settings. Run [check_existing.py](../tools/check_existing.py) first. |
| OQ-007 | 2026-12-13 | Keep unit paths intact in generated CI setup | T3 | For units in folders with spaces, the Python and TypeScript CI jobs fail, because the path is not quoted. | **Proposed**: Render each unit path as one shell argument. Keep local settings on an upgrade. | CI for such units. Find them with `check_existing.py --unit-paths`. |
| OQ-008 | 2026-12-13 | Isolate verification after an interrupted program | T3 | A process that survived an interruption replaced a later build. The next verification passed on broken input, and retries skipped the test. | **Proposed**: Invalidate the affected verification after an interruption or timeout. Reuse no shared output until all writers stop or are isolated. | Reuse of an interrupted checkout. Retry in an isolated folder. |
| OQ-009 | 2026-12-13 | Prevent stale Python bytecode in verification | T3 | After a quick edit of equal size, pytest passed on old bytecode. The step filters `PYTHONPYCACHEPREFIX`. | **Proposed**: Use a private bytecode cache for each Python run and its child processes. Keep project settings. | Python checks after rapid edits and restores. Repeat them with a new cache folder. |
| OQ-010 | 2026-12-13 | Verify that a test step produced its own JUnit report | T3 | Six quick retries that wrote no report inherited a pass. The default `py-test` and `go-test` steps use a fixed report path. | **Proposed**: Use an empty, exclusive report path for each attempt. Reject missing or ambiguous evidence. | Trust in JUnit results. Use `{junit}` or `{nextest-junit}`. |
| OQ-011 | 2026-12-13 | Keep project hooks that mention a former harness command | T3 | An installation removed a project hook that only printed an example, because the matcher accepts the text anywhere. | **Proposed**: Remove only the known generated forms. | Changing `runner/src/sync/hooks.rs` |
| OQ-012 | 2026-12-13 | Set full-tier deadlines for test discovery | T3 | The default `test-integrity` and `test-lists` steps have no `timeout_s`. A stalled list can use the rest of the CI job. | **Proposed**: Measure cold and warm runs, then choose a limit for each step by ADR. A short limit can stop a valid cold build. | Default limits. A project can set its own. |
| OQ-014 | 2026-12-19 | Decide the autonomy tiers that the template ships | T3 | `template/docs/standards/agent-conduct.md` says **Decided**, but no owner decision is recorded. A small change needs no review (R-364, Proposed). | **Proposed**: Accept the five tiers T0 to T4 and the AGT-07 text as written. Cost: a stricter project must edit its own copy. | Nothing |
| OQ-015 | 2026-12-21 | Decide what the default keeps beyond the "How to work" lines | T3 | On small synthetic tasks the eight-line text and the full default gave the same results. For Codex the skills doubled session time, and their review fixed a real defect. Claude Code with skills is not yet compared with the eight lines ([findings](research/findings.md)). | **Proposed**: (a) keep the default and the [text-only path](guide/text-only-start.md); (b) move "How to work" to the top of `AGENTS.md`; (c) make that comparison before any cut ([step 1](plans/active/next-steps.md#steps-in-order)). | Nothing |

## Answered

| ID | Date answered | Item | Owner's answer |
| --- | --- | --- | --- |
| OQ-001 | 2026-12-12 | Protected changes in [PR 33](https://github.com/malivix/agent-harness-template/pull/33) | Approved for `b13d491`. |
| OQ-013 | 2026-12-15 | Measure sccache on a hosted Linux worker | Allowed the pinned sccache 0.21.0 binary for a separate experiment, with no shared service or credentials. |

## Closed without approval of the final commit

| ID | Date closed | Item | Result |
| --- | --- | --- | --- |
| OQ-002 | 2026-12-12 | Recovery changes in [PR 34](https://github.com/malivix/agent-harness-template/pull/34) | Approved for `11442e7`; the merge used `acad092`. The final check failed on nine protected paths. |

## Closed, already done

| ID | Date closed | Item | Result |
| --- | --- | --- | --- |
| OQ-004 | 2026-12-23 | Use the pinned compiler in the agent build instruction | Done in 819647b without a recorded owner answer: the build command runs inside `runner/`, where `rust-toolchain.toml` pins the compiler. |
