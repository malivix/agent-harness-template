# What did the test do?

A trusted test step can write event records as it runs. Pass fresh reports
to the `runtime_checkers` adapter in a report-only step. The runner reads
the records without starting a test. Give streams stable synthetic labels
and omit payloads and personal identifiers.

## Did the events happen in order?

This check earned medium for the recorded start, work and close rule.
Independent trials on Linux and Apple silicon used Rust, Go, Python and
TypeScript. In each language, five runs caught all five faults each time.
The trials covered work or close before start, a second start or close,
and work after close. None of the twenty valid examples per language
raised a warning. A separate comparison gave the same answer for
identical streams. These examples test the reader. A recorder that
omits an event can still change the answer.

Use one `.events.json` report per rule. It has a target `name`, a relative
source `path`, one-based `line` and a `language` of `rust`, `python`, `go`
or `typescript`. Give the same rule and stream names to both revisions.
Replace the example revision labels with full commit IDs.

```json
{
  "format": 1,
  "name": "batch",
  "language": "rust",
  "path": "src/lib.rs",
  "line": 4,
  "rule": ["open", "write", "close"],
  "streams": ["first"],
  "head": {
    "revision": "HEAD_ID",
    "complete": true,
    "count": 3,
    "events": [[1,"first","open"],[2,"first","close"],[3,"first","write"]]
  },
  "bases": [{
    "revision": "BASE_ID",
    "complete": true,
    "count": 3,
    "events": [[1,"first","open"],[2,"first","write"],[3,"first","close"]]
  }]
}
```

The example writes after closing. The first label starts a stream, the
second can occur any number of times while it is open and the third
closes it once. Each event gives the next number starting at one, a
stream name and a label. Events on different streams can interleave.
A stream still waiting to start or finish is unresolved. A broken
sequence stays broken. Set `complete` only if the step recorded all
events, including when a stream itself never closed.

## Did a callback run too long?

Write a `.steps.json` report for a named callback in a Rust, Python or
TypeScript test. Measure the callback itself. Queueing delay and the time
a future spends waiting between polls describe different work.

Give the target `name`, `language`, `path` and `line` as above. Set
`format` to 1, `scope` to `callback`, `revision` to the checked commit
and `limit` to a positive integer in the declared `unit` of `ns`, `us` or
`ms`. Include two entries in `runs` for the same workload.

```json
[
  {"id":"first", "complete":true, "steps":4, "buckets":[[0,10,3],[11,15,1]]},
  {"id":"second","complete":true, "steps":4, "buckets":[[9,9,2],[13,13,2]]}
]
```

Each bucket gives the lowest duration, the highest duration and a count.
Both ends are inclusive. Sort buckets by duration and keep them disjoint.
Use equal endpoints for an exact observation. Only durations strictly
above the limit count. A nonempty bucket spanning the limit leaves the
answer open.

With a limit of 10 the example has one slow step in the first run and
two in the second. The profile shows three slow steps across the two
runs and keeps the separate counts. A slow step in only one run is
visible without a mark. A busy host can affect both runs.

## Which thread schedules did the test finish?

Use a `.orders.json` report for an instrumented Rust Loom 0.7.3 model.
Count each completed schedule, even when two schedules lead to the same
final state. The project step records whether its assertion held at
the end of each schedule. A model that stopped early cannot supply a
complete count.

```json
{
  "format": 1,
  "name": "queue",
  "path": "tests/queue.rs",
  "line": 8,
  "revision": "HEAD_ID",
  "tool": "loom",
  "version": "0.7.3",
  "preemptions": 2,
  "completed": true,
  "cutoff": false,
  "schedules": 3,
  "checks": [[1,true],[2,false],[3,true]]
}
```

Replace `HEAD_ID` with the full checked commit ID. Give the configured
preemption bound in `preemptions`. Record the schedules consecutively
from one. Set `cutoff` if another limit ended the search. A failed
assertion or a completed search with a bound below two calls for review.
The profile keeps the bound, schedule count and failed count under
`test_runs`. These counts apply to the model that ran.

## Which blocks ran at a handoff?

For Rust or Go, write one `.handoffs.json` report per test. Record
completed visits in order. Each visit gives its number starting at one,
the worker, the lock instance and the block. List the changed blocks in
`blocks`. Use short labels made of letters, digits and underscores.

```json
{
  "format": 1, "name": "batch", "language": "go", "path": "queue.go",
  "line": 4, "revision": "HEAD_ID", "complete": true,
  "blocks": ["open", "read", "close"], "count": 3,
  "visits": [[1,"a","queue","open"],[2,"a","queue","read"],[3,"b","queue","close"]]
}
```

Here worker b follows worker a on the same lock. The test covered
`read` followed by `close`. It missed `open` at a handoff. The profile
keeps counts of distinct ordered pairs by lock, eligible changed blocks
and unpaired changed blocks. Locks used by one worker are exempt.
An absent changed block or a block label used for different locks leaves
the result open. The count describes this run alone.

## How long did workers wait?

For Rust or Go, give each lock one `.waits.json` report. Record one total
wait per worker in nanoseconds. Compare the same workload with the same
workers on a dedicated host. Use a short label for the machine. Replace
the revision labels with full commit IDs.

```json
{
  "format": 1, "name": "queue", "language": "go", "path": "queue.go",
  "line": 4, "unit": "ns", "workers": 2,
  "head": {"revision":"HEAD_ID","workload":"batch","host":"lab",
    "dedicated":true,"complete":true,"elapsed":10000,"waits":[500,1500]},
  "bases": [{"revision":"BASE_ID","workload":"batch","host":"lab",
    "dedicated":true,"complete":true,"elapsed":10000,"waits":[500,500]}]
}
```

The share rose from 5% to 10% of available worker time. The denominator
is elapsed time times the number of workers. A shared host, a missing
worker or a wait longer than elapsed time leaves the comparison open.

## Did the order of locks change?

A `.nesting.json` report compares two completed test runs. Record a
worker taking one or more distinct locks and releasing them in reverse
order before the next visit begins. Give each lock instance a stable
label across revisions. Use different labels for separate instances
of the same type.

```json
{
  "format": 1, "name": "batch", "language": "python", "path": "queue.py",
  "line": 4,
  "head": {
    "revision": "HEAD_ID", "complete": true,
    "locks": ["a","b"], "workers": ["x","y"], "count": 8,
    "events": [
      [1,"x","take","a"], [2,"x","take","b"],
      [3,"x","drop","b"], [4,"x","drop","a"],
      [5,"y","take","b"], [6,"y","take","a"],
      [7,"y","drop","a"], [8,"y","drop","b"]
    ]
  },
  "bases": [{
    "revision": "BASE_ID", "complete": true,
    "locks": ["a","b"], "workers": ["x","y"], "count": 8,
    "events": [
      [1,"x","take","a"], [2,"x","take","b"],
      [3,"x","drop","b"], [4,"x","drop","a"],
      [5,"y","take","a"], [6,"y","take","b"],
      [7,"y","drop","b"], [8,"y","drop","a"]
    ]
  }]
}
```

Replace both revision labels with full commit IDs. The new run shows a
cycle between a and b. The test can finish normally. A cycle describes
only the orders it observed. The runner groups locks that reach each
other, compares groups by their members and sets aside groups seen on
just one worker or inside a common outer lock. Interleaved workers,
reentrant locks, missing events and unmatched releases leave the order
open. A run can have up to 32 locks per visit and 262,144 ordered pairs
before duplicates are removed.

## Which Go counter test results are new?

Use a trusted step to summarize completed Go counter tests in a
`.counters.json` report. The runner compares the supplied results.
Give functions stable labels across revisions, even if a file moves.
List every changed function in the test scope. Use the same test list
on each side and give the report a location in the changed code.

```json
{
  "format": 1, "name": "batch", "language": "go", "path": "batch.go",
  "line": 4, "tool": "go-test-race", "tests": ["count"],
  "functions": ["left","right"], "changed": ["left"],
  "head": {
    "revision": "HEAD_ID", "ran": ["count"], "complete": true,
    "status": "reported", "count": 1, "pairs": [["left","right"]]
  },
  "bases": [{
    "revision": "BASE_ID", "ran": ["count"], "complete": true,
    "status": "passed", "count": 0, "pairs": []
  }]
}
```

Replace the revision labels with full commit IDs. Count all pairs
before removing repeats. Use `reported` for a completed run with recorded
pairs and `passed` for a completed run without any. An unrelated failure
or skipped test leaves the comparison open. A pair counts once in either
order, and at least one function must have changed. A clear result
covers only the tests and worker orders that ran.
