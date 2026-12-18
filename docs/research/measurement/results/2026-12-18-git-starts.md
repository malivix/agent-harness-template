# Do Git process starts slow the runner and its tests?

Status: **Proposed**
Owner: agent
Date: 2026-12-18

## Baseline

[V: a `git` wrapper on `PATH` that counts starts, Low] One start took 10 ms on a 12-processor Mac and 1.2 ms on a hosted Linux worker.

| Scope | Git starts |
| --- | ---: |
| Library tests, 1,199 tests | 8,339 |
| of that: fixture setup (`init`, `add`, `commit`, `rev-parse HEAD`, `switch`) | about 2,400 |
| of that: `rev-parse --verify` | 1,382 |
| of that: `rev-parse --show-toplevel` | 930 |
| of that: `cat-file -e` and `cat-file blob` | 710 |
| of that: `check-ignore` | 605 |
| `ci_base` tests, 103 tests | 4,918 |
| One `harness verify fast --step links` in this repository | 30 |

## Trial 1: copy a prepared repository in the test fixtures

**Rule, set before the run.** Keep it only if the library tests start 2,000 fewer Git processes and run 2 s faster on the Mac.

A copy took 9.9 ms. A fresh build took 125.6 ms with 8 starts.
A template cache in the two main repository builders removed 205 starts: 8,339 to 8,134. All tests passed.

**Not met. Not adopted.** About 30 tests use those two builders. The other fixtures come from helpers in about 25 modules.
A change to all of them saves at most 2,400 starts. That is 24 s of processor time on the Mac and 3 s on Linux.
The tests run in parallel, so the wall time saved is a fraction of that. It was not measured.

## Trial 2: read a file from a commit with one start

`git::show` asked Git whether the file is present and then read it. It now reads first and asks only after a failed read.

**Rule, set before the run.** Keep it only if a present file needs one start less and every answer stays the same.

| Case | Before | After |
| --- | ---: | ---: |
| Present file | 3 starts | 2 |
| Missing file | 2 | 3 |
| Folder at the path | error | same error |
| Library tests | 8,339 | 8,088 |
| One verify run in this repository, `cat-file` starts | 6 | 3 |

**Met.** `harness verify fast --step links` reads three present configuration files here. It saves 3 of 30 starts: about 30 ms on the Mac and 4 ms on Linux, by the cost of one start. No matched timing was made.
The test covers a present file, a missing file and a folder. A review compared more cases with plain Git commands: a symbolic link, an empty file, a path with spaces, a submodule, a corrupt object and a partial clone. Old and new gave the same answer in each.

## Not changed

A verify run resolves `HEAD` and the default branch several times. Some of those lookups detect a change during the run.
They stay until each one is shown to be a repeat of a fixed input.

## Limits

- The counts include only starts that find `git` on `PATH`.
- One Mac and one hosted worker. The time per start is the mean of 300 `rev-parse` calls.
- Each missing file costs one more start. Examples: a project without `docs/harness/in-flight.md`, and each new Rust file that the doc example check reads at the base. A branch that adds many files can lose more starts than it saves.
- In a partial clone with an unreachable remote, a file that is not fetched yet causes two failed fetches, not one.
