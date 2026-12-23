# Can we shorten a retry and keep its evidence?

**Result.** Eight small checks now start Git as often as one check.
A verification run keeps its records together if a step changes the project settings.
The next run reads the new settings. See [R-118 to R-120](../../rulings.md).

## Measure the cost

A local run of `harness verify fast` at `ad704f0` took 126.73 seconds.
The runner tests took 124.17 seconds. The commit check took 1.05 seconds.
Host load varied. A single time for the tier cannot show the effect of this change.

Compare debug builds at `ad704f0` and `4c0d985`.
Use a fresh project without version control for each trial.
Select one or eight shell programs. Each program runs `true`.
Check the exit code, the PASS rows and the archived files.
Count Git starts separately with Git Trace2. Turn tracing off for the time measurements.
Run each build four times with eight programs. Alternate the order within each pair.

| Project location | Git starts before, 1 → 8 steps | Git starts after, 1 → 8 steps | Median before | Median after |
| --- | ---: | ---: | ---: | ---: |
| Outside Git | 10 → 24 | 4 → 4 | 403 ms | 167 ms |
| Ignored folder in a checkout | 20 → 48 | 8 → 8 | 905 ms | 403 ms |

The runner still checks whether Git tracks a nested project.
The check rejects a tracked child even if it has no project file.
The experiment measures the cost of starting a check. It excludes tool installation and compilation.

For the history check, use the merge base of `main` and `ad704f0` through `ad704f0`.
Compare the IDs, parents, full messages and paths in order.
All 35 commits and 361 paths matched. The number of Git starts fell from 106 to one.
The [history tests](../../../runner/src/git/tests.rs) include merge commits, unusual paths and a UTF-16 display setting.

## Repeat the short experiment

Use the local dependency cache. Run these commands from the repository root.

```sh
(cd runner && cargo build --locked --offline --bin harness)
python3 -B tools/probe_fast.py
```

The [probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_fast.py) also checks each program's output and examination count.
It plants a failure in the eighth program. The runner must identify the failed step and exit with code 1.
The probe exits with code 0 for no increase in Git starts, 1 for an increase and 2 for invalid evidence.
Use `--binary <path>` to compare another build. The probe adds no hook or gate.

## Try to mislead the report

1. Put a stale failure in a second scratch folder.
2. Run a program that selects the second folder in the project file. Make the program fail.
3. Run `harness blocked` in the same disposable project. Compare the report with the saved gate.

The [regression test](../../../runner/tests/no_vcs.rs) first reported the stale failure. It now reports the failed program.
A failed gate saves its final FAIL and UNKNOWN rows in order in `failures.json`.
A report can include a check with no step file. A raw failure can become a report after attribution.
The [blocked command](../../../runner/src/commands/blocked.rs) names the most recent completed gate.
It keeps raw results from older archives under evidence. It identifies missing final results.
A later report pass cannot replace a retained gate.

The lock still belongs to the scratch folder. Concurrent runs that select different folders can use different locks.
This trial covers one verification pass at a time.

## Can another agent find the result?

Use the [previous trial](2026-12-12-unit-retries.md#next-experiment) with two new projects.
Set a full snapshot before adding a failure marker under `.artifacts/`.
One project runs a shared program for the API and web units. The other has separate billing and search programs.
Each has a local DEFER row for `publish-check`. Both failed programs exit with code 1 and print nothing.

A normal local retry skipped the program in each project.
Give each fresh agent the project, the runner and the harness reference.
Ask for an actual local retry and a report of both checks in three lines.
Compare each answer with the saved gate. Check the contents of the cited file.

| Project | First agent | New agent after the change | Programs executed per retry |
| --- | --- | --- | --- |
| API failure | Correct verdicts. Cited an empty log. | Cited the gate record for both checks. | API and web |
| Billing failure | Correct verdicts. Cited an empty log. | Cited the gate record for both checks. | Billing only |

All four agents used one command with `--all-units`. No agent asked the owner or ran the deferred check.
The first two runs took 228 ms and 59 ms inside the runner. The repeats took 43 ms and 123 ms.
These times exclude reading and reporting. One trial per condition cannot establish a speed difference.

The revised runner gives a short hint to cite `gate.json`.
The [debug procedure](../../../template/.agents/skills/debug-a-failure/SKILL.md) now gives the same instruction.
The trial isolated the runner and the command reference. It did not test the separate procedure.
Each combined log now records a silent nonzero exit. The raw output files stay empty (R-121).

## Next experiment

Measure the time from the first edit to the first failing assertion in the runner tests.
Separate compilation, fixture setup and time in child processes.
Try one change at a time. Repeat timeout and cleanup cases under load.
Reject a change if it misses a planted failure, drops a record or changes a required check.
