# Owner queue

Every item that waits for the owner (design D-6). Agents add T3 items to the Open table and ask one question for all of them.

The last column also gives the workaround for today. Raw trials for OQ-005 to OQ-010: `git show 719c3d4:docs/plans/active/production-readiness.md`.

## Open

| ID | Date | Item | Tier | Why | Proposed answer | Blocks |
| --- | --- | --- | --- | --- | --- | --- |
| OQ-003 | 2026-12-12 | Isolate concurrent runner test fixtures | T3 | Two test processes in one checkout can delete each other's fixtures. | **Proposed**: Reserve a separate folder for each fixture. Review other fixed test paths. | Concurrent suites in one checkout. Use separate checkouts. |
| OQ-005 | 2026-12-13 | Check shared Cargo inputs in workspaces with a root package | T3 | A shared lint or test input broke a member, but `harness verify fast` tested only the root and passed. | **Proposed**: Select all crates when a declared build input belongs to the root package or a member path is ambiguous. Repeat checks for old snapshots. Also evaluate selecting crates with unresolved local dependencies and their dependents on any edit; one unrelated edit then ran 17 tests among 64 members. | The fast check for shared Cargo changes. Use `harness verify --all-units`. |
| OQ-008 | 2026-12-13 | Isolate verification after an interrupted program | T3 | A process that survived an interruption replaced a later build. The next verification passed on broken input, and retries skipped the test. | **Proposed**: Invalidate the affected verification after an interruption or timeout. Reuse no shared output until all writers stop or are isolated. | Reuse of an interrupted checkout. Retry in an isolated folder. |
| OQ-009 | 2026-12-13 | Prevent stale Python bytecode in verification | T3 | After a quick edit of equal size, pytest passed on old bytecode. The step filters `PYTHONPYCACHEPREFIX`. | **Proposed**: Use a private bytecode cache for each Python run and its child processes. Keep project settings. | Python checks after rapid edits and restores. Repeat them with a new cache folder. |
| OQ-010 | 2026-12-13 | Verify that a test step produced its own JUnit report | T3 | Six quick retries that wrote no report inherited a pass. The default `py-test` and `go-test` steps use a fixed report path. | **Proposed**: Use an empty, exclusive report path for each attempt. Reject missing or ambiguous evidence. | Trust in JUnit results. Use `{junit}` or `{nextest-junit}`. |
| OQ-011 | 2026-12-13 | Keep project hooks that mention a former harness command | T3 | An installation removed a project hook that only printed an example, because the matcher accepts the text anywhere. | **Proposed**: Remove only the known generated forms. | Changing `runner/src/sync/hooks.rs` |
| OQ-012 | 2026-12-13 | Set full-tier deadlines for test discovery | T3 | The default `test-lists` step has no `timeout_s`. A stalled list can use the rest of the CI job. | **Proposed**: Measure cold and warm runs, then choose a limit by ADR. A short limit can stop a valid cold build. | Default limits. A project can set its own. |
| OQ-014 | 2026-12-19 | Decide the autonomy tiers that the template ships | T3 | `packs/standards/docs/agent-conduct.md` says **Decided**, but no owner decision is recorded. Which changes need a review is decided (R-364, 2026-12-28). | **Proposed**: Accept the five tiers T0 to T4 and the AGT-07 text as written. Cost: a stricter project must edit its own copy. | Nothing |
| OQ-015 | 2026-12-21 | Decide what the default keeps beyond the "How to work" lines | T3 | On small synthetic tasks the eight-line text and the full default gave the same results. For Codex the skills doubled session time, and their review fixed a real defect. With Opus 5.6 and skills on, the eight lines were as right and about twice as fast, but left half-written data in 5 of 5 answers of one task, the default in 0 of 5 ([findings 54 to 56](research/findings.md#does-the-harness-help-at-all)). | **Proposed**: (a) keep the default and the [text-only path](guide/text-only-start.md); (b) move "How to work" to the top of `AGENTS.md`; (c) make no further cut: on two real changes the eight lines let more attacks through in one (5.75 against 3.25 of 30) and saved 8 % of the time in the other (findings 58 and 60). | Nothing |
| OQ-016 | 2026-12-27 | Decide on the skipped comparison with free tools (X5) | T3 | The plan of the [measure engine](measure-engine.md) compares each unit with free tools before it is written. Waves 2 and 3 were written without it, so nobody knows which rows only repeat Clippy, Ruff, knip, jscpd or typos. | **Proposed**: Run X5 for the units that have code, about 6 machine hours and $60. Drop a row that a free tool covers in time. Write no unit of wave 4 without it. | Units of wave 4. The rows of today stay weak. |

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
| OQ-006 | 2026-12-23 | Check retained settings before the first installation write | Done without a recorded owner answer: `init` reads `gates.toml`, `quality.toml` and `tools.toml` before its first write (R-392). |
| OQ-007 | 2026-12-23 | Keep unit paths intact in generated CI setup | Done without a recorded owner answer: a folder path with a space or another special character is one quoted word (R-392). The unit folder itself still needs a kebab-case name. |
