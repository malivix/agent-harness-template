# How much work did the change add?

Run a trusted benchmark step on the two revisions. Pass its fresh
reports to the `bench` adapter in a report-only step. The runner
compares the readings without executing the program. These reports
are optional.

## Count the same operation

Choose a fixed workload in Rust, Go, Python or TypeScript. Count calls,
statements or allocations. Keep the tool, settings, workload, unit and
input size unchanged. Use short labels with letters, digits and
underscores. Give each benchmark a unique name. Replace `HEAD_ID` and
`BASE_ID` with the full commit IDs.

Write one `.work.json` report per benchmark. Each trial starts with
its number and lists a pair of input size and observed count. Record
three trials after warm-up, in order.

```json
{
  "format": 1, "name": "sort", "language": "rust", "path": "src/list.rs",
  "line": 4, "size": 50,
  "head": {
    "revision": "HEAD_ID", "warm": true, "complete": true,
    "conditions": {"workload":"batch","settings":"fixed","tool":"native","counter":"calls"},
    "trials": [[1,[[50,100]]],[2,[[50,100]]],[3,[[50,100]]]]
  },
  "bases": [{
    "revision": "BASE_ID", "warm": true, "complete": true,
    "conditions": {"workload":"batch","settings":"fixed","tool":"native","counter":"calls"},
    "trials": [[1,[[50,50]]],[2,[[50,50]]],[3,[[50,50]]]]
  }]
}
```

The median rose from 50 calls to 100. This version made twice as many
calls for the same input. When the median rises and the ranges overlap,
the report shows the counts and leaves the increase unresolved.
Use positive sizes and counts up to 4,294,967,295. An incomplete run,
a missing base or a change of settings leaves the comparison open.

## Compare growth

Write a separate `.exponent.json` report. Follow the same format, with
three pairs in each trial at the starting size, twice that size and
four times that size. For example, each of the three trials on the
new revision could look like this first trial.

```json
[1, [[50,2500],[100,10000],[200,40000]]]
```

At the last two sizes the count grew by a factor of four. Its base-two
logarithm is 2. Compare that with a previous run where the count doubled
and the exponent was 1. The increase exceeds the limit of 0.25.
Repeated trials must agree at each size. The exponent describes the
observed sizes alone.

## Count allocations per operation

Use one `.allocations.json` report per benchmark. Record three windows
after warm-up. Each pair contains the window number and its reading.
The operation count applies to one window. The three readings must
agree on each side.

```json
{
  "format": 1, "name": "buffer", "language": "rust", "path": "src/list.rs",
  "line": 4,
  "head": {
    "revision": "HEAD_ID", "workload": "copy", "settings": "fixed",
    "tool": "allocation_counter", "scope": "thread", "unit": "events",
    "operations": 100, "warm": true, "complete": true,
    "samples": [[1,150],[2,150],[3,150]]
  },
  "bases": [{
    "revision": "BASE_ID", "workload": "copy", "settings": "fixed",
    "tool": "allocation_counter", "scope": "thread", "unit": "events",
    "operations": 100, "warm": true, "complete": true,
    "samples": [[1,100],[2,100],[3,100]]
  }]
}
```

The measured thread went from one allocation per operation to 1.5.
Keep the same scope and instrumentation across revisions.

| Language | Tool | Scope | Unit | What to record |
| --- | --- | --- | --- | --- |
| Rust | `allocation_counter` | `thread` | `events` | Total allocations by the measured thread |
| Python | `memray` | `payload` | `events` | Python allocation events for the declared buffer site, counted once |
| Go | `benchmem` | `benchmark` | `allocs_per_op` | The printed integer rate from the benchmark |

The Go rate has limited precision. Python snapshots of retained blocks
can miss a buffer freed before the end of the run.

## Compare peak memory

Use one `.peak.json` report per benchmark. Run the same workload three
times per revision. Launch a fresh child each time. Use a small
launcher whose own memory use cannot mask the child's peak. Record
only completed runs and include the child's startup. Report Linux
readings in `KiB` or macOS readings in `bytes`.

```json
{
  "format": 1, "name": "buffer", "language": "go", "path": "batch.go",
  "line": 4, "limit_bytes": 8388608,
  "head": {
    "revision": "HEAD_ID", "host": "lab", "platform": "linux",
    "workload": "copy", "settings": "fixed", "scope": "child",
    "isolated_launcher": true, "complete": true, "unit": "KiB",
    "peaks": [[1,9500],[2,9300],[3,9400]]
  },
  "bases": [{
    "revision": "BASE_ID", "host": "lab", "platform": "linux",
    "workload": "copy", "settings": "fixed", "scope": "child",
    "isolated_launcher": true, "complete": true, "unit": "KiB",
    "peaks": [[1,7100],[2,7200],[3,7100]]
  }]
}
```

Here the new median exceeds the declared eight MiB. The profile keeps
`limit_exceeded` under `test_runs`, with 1 for a breach and 0 otherwise.
A smaller peak that still exceeds the limit keeps that 1 even though
the change improved memory use. Without
`limit_bytes`, the runner flags an increase only when all three new
peaks exceed all three earlier peaks. The report shows the ranges in
bytes.

## How far was the numerical result from the reference?

Use a `.numeric.json` report for a Rust or Python calculation. Evaluate
each input independently with exact rational arithmetic or sufficient
decimal precision. Round the reference once to binary64. Give the
reference and both results as 16 hexadecimal digits, most significant
digit first. The runner compares the bit patterns supplied by the
trusted step. It cannot verify the independence of that calculation.

```json
{
  "format": 1, "name": "total", "language": "python", "path": "sum.py",
  "line": 4, "precision": "binary64", "reference": "rational", "limit": 1,
  "inputs": [["one","3ff0000000000000"]],
  "head": {
    "revision": "HEAD_ID", "complete": true,
    "results": [["one","3ff0000000000002"]]
  },
  "bases": [{
    "revision": "BASE_ID", "complete": true,
    "results": [["one","3ff0000000000000"]]
  }]
}
```

Here the new result is two representable steps above 1. The declared
allowance is one step. The runner counts both signs of zero as one
point. It compares each revision's largest distance across the input
list. Without a limit, the previous maximum is the comparison.
For a declared allowance the profile also shows `limit_exceeded`.
Keep the same ordered input labels for both runs. Missing inputs,
infinities and NaNs leave the comparison open. Use `decimal` for a
decimal reference.

## Was the same work slower?

Use one `.paired.json` report per comparison. Run 10 to 40 pairs on a
quiet host after warm-up. Keep the workload and settings unchanged.
Record times in nanoseconds. Each pair gives its number, which revision
ran first, the base duration and the new duration. Always put the base
duration first in the data. Alternate `AB` for base first and `BA` for
the change first.

```json
{
  "format": 1, "name": "sort", "language": "rust", "path": "src/list.rs",
  "line": 4, "revision": "HEAD_ID", "base": "BASE_ID", "unit": "ns",
  "host": "lab", "workload": "batch", "settings": "fixed",
  "load": "quiet", "warm": true, "complete": true, "count": 10,
  "pairs": [
    [1,"AB",1000,1110], [2,"BA",1010,1100],
    [3,"AB",1020,1100], [4,"BA",1020,1150],
    [5,"AB",1000,1100], [6,"BA",1010,1150],
    [7,"AB",1000,1100], [8,"BA",1020,1100],
    [9,"AB",1010,1120], [10,"BA",1020,1110]
  ]
}
```

The value is the lower end of a 95% interval for the geometric mean of
the paired ratios. The explanation gives the mean, both endpoints and
the mean for each order. The runner resamples whole pairs 4,096 times
with a fixed seed. A lower endpoint above 1.05 indicates a slowdown.
An upper endpoint at or below 1.05 meets the limit. An interval across
the limit leaves the question undecided. Conflicting results by order
or a host labelled `shared` leave the comparison open.

## What happens with more processors?

Use `.scaling.json` for the same amount of work on 1, 2, 4 and optionally
more processors, doubling each time. Each run gives the processor
count, the number of work items and elapsed nanoseconds. Keep settings
fixed. Report the available processor count in `processors`.

```json
{
  "format": 1, "name": "sort", "language": "go", "path": "batch.go",
  "line": 4, "revision": "HEAD_ID", "unit": "ns", "processors": 4,
  "host": "lab", "workload": "batch", "settings": "fixed",
  "load": "quiet", "warm": true, "complete": true,
  "runs": [[1,1000,90000],[2,1000,52000],[4,1000,30000]],
  "history": []
}
```

Here the work finished three times as fast on four processors. The
value is the speedup at the largest measured count. The explanation
shows each speedup S and the apparent serial share
`e = (p/S - 1)/(p - 1)` for p processors. The fit minimizes squared
errors in `p/S - 1 = a(p - 1) + bp(p - 1)`. Coordination costs can
raise e even when little work is serial.

For a trend, include the last 20 comparable readings from the same
host and workload. Each entry gives its sequence number starting at
one, the largest measured processor count, and the times for one
processor and that largest count. The runner reports the change from
the median without marking a regression.
