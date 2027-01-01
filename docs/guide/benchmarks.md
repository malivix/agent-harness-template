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
