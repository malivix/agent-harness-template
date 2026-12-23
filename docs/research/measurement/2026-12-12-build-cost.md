# Clean builds and repeated checks

Status: Proposed
Date: 2026-12-12
Recheck: 2027-03-12
Scope: Small choice. Which compiler setting should we test next for CI? Runner at `5aaba60` on Linux ARM64.

**Proposed.** Test level 1 on hosted Linux. Keep the current CI settings.
[V: second comparison] Level 1 reduced total time relative to level 3 in both groups.
Level 0 had the shortest total time but slower checks after the build.
Compare correctness, total time, repeated use, runner size and snapshot memory. Exclude deployment and changes to gates.

## Why measure both?

[V: GitHub job records, Moderate] The [fast job for PR 37](https://github.com/malivix/agent-harness-template/actions/runs/49035292014/job/150828675747) took 142 seconds.
Installation took 61 seconds. The [merge base build](../../../runner/src/commands/verify/base_run.rs) took 63.5 seconds.
The [full job](https://github.com/malivix/agent-harness-template/actions/runs/49035292014/job/150828675960) took 132 seconds.
Installation took 55 seconds. Its merge base build took 58.5 seconds.
The jobs ran in parallel. Each built the branch and the merge base separately.
The times cover only one pull request. This limits the grade.

A clean build occurs once per trial. A local agent can reuse the runner many times.
The [probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_build.py) times one build and four workloads.
It does not change the workflow, reuse branch files for a base build or set an installation default.

## First comparison

**Prediction.** Level 0 reduces build time and increases the time for checks.
Require a shorter total in both pairs. Reject any incorrect outcome or memory finding.
Examine the cost of each workload separately before a decision.

[V: local trial, Low] Each row gives elapsed seconds in trial order. Total time includes the build and all four workloads.
The workloads include setup and evaluation. Rounding can affect the sum.
Both comparisons use one host and synthetic projects. These two limits reduce the grade for transfer to CI.

| Level | Build | Units | Snapshot | Recovery | Log | Total |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 3 | 17.44 | 6.98 | 0.45 | 0.28 | 0.10 | 25.25 |
| 0 | 6.47 | 7.67 | 2.13 | 0.35 | 0.50 | 17.12 |
| 0 | 6.59 | 7.73 | 2.13 | 0.38 | 0.51 | 17.35 |
| 3 | 17.38 | 7.13 | 0.46 | 0.34 | 0.12 | 25.43 |

Level 0 reduced the total by about 32 percent in both pairs.
Its runner occupied 26,154,368 bytes. The level 3 runner occupied 10,808,760 bytes.
The first check of the 32 MiB input took 1.01 to 1.02 seconds at level 0 and 0.18 seconds at level 3.
The snapshot probe reported peak memory of 16.28 to 16.44 MiB for that input across the four builds.
This is the maximum for a child process so far. The control ran first. It excludes compilation.

### Inference about repeated use

The build saved about 11 seconds. The four workloads then cost about 2.8 seconds more.
At these rates, four repetitions on the same binary would consume the saving.
This estimate assumes constant times. It excludes changes in the disk cache and machine load.

## Second comparison

**Prediction.** Level 1 reduces the cost of the snapshot and log workloads relative to level 0.
Its total must also beat level 3 in each group. Reject any incorrect outcome or memory finding.
We selected this comparison after the first results. Keep the two sets separate.

[V: local trial, Low] The same limits apply to these times in seconds.

| Level | Build | Units | Snapshot | Recovery | Log | Total |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 6.62 | 7.78 | 2.13 | 0.33 | 0.49 | 17.36 |
| 1 | 15.76 | 6.86 | 0.59 | 1.11 | 0.19 | 24.50 |
| 3 | 21.76 | 7.00 | 0.46 | 0.34 | 0.13 | 29.67 |
| 3 | 17.95 | 7.11 | 0.45 | 0.34 | 0.13 | 25.98 |
| 1 | 15.25 | 7.03 | 0.46 | 0.34 | 0.13 | 23.21 |
| 0 | 6.68 | 7.79 | 2.13 | 0.34 | 0.48 | 17.42 |

Level 1 met both conditions. Its runner occupied 12,025,656 bytes.
The first recovery trial at level 1 took 1.11 seconds. The second took 0.34 seconds. We kept both results.
All ten builds passed the four workloads. The same cases ran repeatedly. They do not represent ten independent projects.

After the timing trials, the log probe also began to reject Boolean exit codes and floating-point test counts.
A separate level 1 run passed the stricter checks. We excluded this confirmation from both comparisons.

### Inference for hosted CI

Compare level 1 with level 3 on a hosted runner.
Include level 0 for jobs that build once and discard the binary.
Level 0 had the shortest total time here. Its slower repeated checks make it a poor default for local work.
Use separate targets for the branch and the merge base. Measure both builds before changing a workflow.
[V: runner source] The [merge base command](../../../runner/src/commands/verify/base_run.rs) removes Cargo configuration variables from the branch environment.
A workflow variable alone cannot apply the experiment to that build.

The probe now checks the compiler commands for the runner library and binary before it reports a time.
The timed comparisons preceded this check. They used the requested settings in a container without inherited Rust flags.

[V: separate Linux confirmation] The updated probe passed at levels 0, 1 and 3.
A trial that requested level 3 with `RUSTFLAGS=-Copt-level=0` stopped before it reported a time.
These controls do not establish which options a custom compiler wrapper uses.

## Repeat the experiment

Use the repository root with Python 3, Git, the pinned Rust compiler and the locked dependencies available offline.
The Linux trials used the following setup.

- Docker on an ARM64 Mac with five CPUs and 6 GiB for the container, without network access.
- The `rust:1.100.0-bookworm` image for Linux ARM64, manifest `sha256:b820ae3ce24753f523e6f50391196a3ef2474b4bc067f1ff80080a4b000c6961`.
- Python 3.11.2, Rust 1.100.0, Git 2.39.5 and a local copy of the locked sources from `cargo vendor --locked --offline --versioned-dirs`.
- A new container for each comparison. Each build used a fresh target directory and five Cargo jobs.
  The probe sets `CARGO_PROFILE_RELEASE_OPT_LEVEL` only for the build process.

1. Run `python3 -B -m unittest tools.test_probe_build`. Expect `OK`.
2. Run `python3 -B tools/probe_build.py --level 3` for one sample.
   Expect exit code 0 and `CLEAR test log, 65536 tests, final failure detected`.
3. Repeat with the first sequence below for the initial comparison. Use the second sequence for the follow-up.
   Keep the results of every sample. Stop the comparison on any error.

```sh
(set -e; for level in 3 0 0 3; do python3 -B tools/probe_build.py --level "$level"; done)
(set -e; for level in 0 1 3 3 1 0; do python3 -B tools/probe_build.py --level "$level"; done)
```

The [unit trial](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_units.py) uses 256 folders with 32 files each and small shell programs.
The [snapshot trial](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_snapshot.py) changes the last byte of a 32 MiB file and checks the digests.
The [recovery trial](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_recovery.py) interrupts gate and snapshot writes.
The log trial uses a path with spaces and a synthetic summary of 65,536 tests. It runs no actual test suite.
The command returns zero for both inputs. The last summary changes from success to one failure.
The probe compares the captured bytes, count, cause, verdict, exit code and saved snapshot.

These are local comparisons. They omit dependency downloads, CI queue time, the second build of the runner and real team workloads.

## Sources

Search log for 2026-12-12. I compared the GitHub job durations with the merge base timings in both job logs.
I inspected the Cargo arguments in the runner and compared the local probe output across two orders.

- [Fast job for PR 37](https://github.com/malivix/agent-harness-template/actions/runs/49035292014/job/150828675747), read 2026-12-12.
- [Full job for PR 37](https://github.com/malivix/agent-harness-template/actions/runs/49035292014/job/150828675960), read 2026-12-12.
- [Merge base build and environment](../../../runner/src/commands/verify/base_run.rs), read at `5aaba60` on 2026-12-12.
- [Local trial procedure](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_build.py) and the two tables above, measured 2026-12-12.
