# Do more test threads shorten the runner tests in CI?

Status: **Proposed**
Owner: agent
Date: 2026-12-18

The `runner-test` step is the longest part of `harness verify fast --ci`: 55 to 65 s of 70 to 82 s in three runs on `main`.

## Where the time goes

[V: two hosted Linux x64 jobs, 4 processors, Low] `cargo test --locked --offline` in `runner/`. The build parts come from the second job.

| Part | Time |
| --- | ---: |
| Build of all test targets, empty target folder | 32.1 s |
| of that: dependencies and library | 14.8 s |
| of that: library tests | 13.1 s |
| of that: 26 integration targets | under 5 s |
| Test run, default 4 threads | 44.9 s and 45.6 s |
| of that: library, 1,200 tests | 12.7 s wall, 39.9 s processor |
| of that: `ci_base`, 103 tests | 17.5 s wall, 17.6 s processor |

`ci_base` used one processor of four. The likely cause is that its tests wait for child processes and limits.
The library tests started at least 8,208 Git processes and `ci_base` 4,918, counted on `PATH`.
One start took 1.2 ms on this worker and 10 ms on macOS.

## Trial

**Rule.** Use more threads in CI only if the saving is 5 s or more and 20 more runs show no failure.
The rule was set after the first 12 runs and before the 20 repeats.

[V: matched order 4, 8, 16, 16, 8, 4, 4, 16, 8, 8, 4, 16 on one worker, Low] Whole test run after one warm-up, in seconds.

| Threads | Runs | Range | Failures |
| ---: | ---: | --- | ---: |
| 4 (default) | 4 | 36.18–36.65 | 0 |
| 8 | 4 | 27.20–27.33 | 0 |
| 16 | 4 | 27.61–27.89 | 0 |
| 8, repeats on a second worker | 20 | 27.43–28.45 | 0 |

## Conclusion

Met. Eight threads saved about 9 s per test run, 25 %. That is about 15 % of the step. No run failed: 24 runs at 8 threads and 4 at 16.
The trial did not record which test target gained the time.
In the CI run of the change, the step took 42.0 s. Six earlier CI runs took 55.0 to 64.7 s. That run is not a matched comparison.
`harness/gates.toml` now sets `RUST_TEST_THREADS = "8"` in `ci_env` of `runner-test` (R-326). Local runs do not change.

## Limits

- Three hosted jobs on one day. Worker speed differed by 9 s between the first and second measurement.
- 24 runs at 8 threads bound the failure rate at about 12 % per run. Four timeout tests failed under load before (#233).
- The library tests already use all four processors. A 50 ms timeout test there has a 1 s cleanup limit.
- An adopting project has other tests. This result is for this repository.
- An earlier trial of 8 threads on a 12-processor Mac showed no gain. That host already used 12 threads.
- For Git process starts, see [the count](2026-12-18-git-starts.md).
- The build did not change. It took 32 s with an empty target folder in the trial. Fewer integration targets would save under 5 s.
