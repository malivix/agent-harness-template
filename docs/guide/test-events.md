# What did the test do?

A trusted test step can write event records as it runs. Pass fresh reports
to the `runtime_checkers` adapter in a report-only step. The runner reads
the records without starting a test. Give streams stable synthetic labels
and omit payloads and personal identifiers.

## Did the events happen in order?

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
