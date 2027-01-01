# Which service calls changed?

Two calls take 7 ms and 5 ms. If the second starts after the first
finishes, the caller waits for one at a time. If both run together,
either can hold up the same operation. The trace reader checks which
case occurred, whether each span has its parent and whether the
project declared the calls.

## Record one workload

Use [record_spans.py](../../tools/record_spans.py) in a trusted local
integration test. Give it a callback for the current revision and for
each best merge base. Keep the workload, build settings, seed and slow
call threshold fixed. Use synthetic data and one monotonic clock.
The callback must finish all work before returning.

```python
def exercise(trace):
    with trace.entry("front") as root:
        with trace.client("front", "stock", root) as sent:
            check_local_answer()
    with trace.consumer("front", "stock", sent):
        check_local_delivery()
```

Record what crossed the boundary. If the message lost its context,
pass `None` to the consumer. Reserve an entry with no parent for a
genuine root. The recorder assigns IDs and records times in whole
microseconds. Use intervals long enough for the clock to resolve.
Capture every span. A sampled or incomplete run cannot establish these
results.

A trusted exporter can also supply the
[report directly](../../fixtures/measures/service_rig/broken-traces/cases.toml).
Each span lists the trace ID, span ID, kind, parent span ID or null,
caller, destination or null, start and end. Use stable logical labels
of up to 128 ASCII letters, digits, underscores, dots or hyphens.
Normalize aliases in test and deployment inventories before comparing
revisions. Leave unresolved mappings open by marking the report
incomplete. Omit request content, addresses and identifiers from real
systems.

Write the new report in a report-only step with program `harness`,
arguments `["adapter", "service_rig"]`, parser `facts` and
`reports = ["out/test.spans.json"]`. Include the measures step.
Call overlap and undeclared links are available in CI. Missing parents
are checked in the extended run.

## Interpret the results

- **Call overlap** groups client intervals by trace and parent. A finish
  at the next start has no overlap. For each caller, let `w` be the
  highest simultaneous count and `q` the share taking longer than
  `slow_us`. The estimate `1 - (1 - q)^w` assumes independent delays.
  It can be misleading when several calls slow down together. A missing
  parent leaves that caller's estimate unknown.
- **Missing parents** counts client and consumer spans on each logical
  link. A parent must belong to the same trace. A root needs none.
  The profile gives the missing and total counts for each link.
- **Undeclared calls** compares distinct observed and code links with
  the effective `[[service]]` calls in `harness/declared.toml`. Existing
  declarations at the merge base take precedence. Declare expected
  telemetry calls too. The profile includes how many observed links
  the code reader found. With no observations there is no recall estimate.

For the code inventory supply the complete Python fixture sources for
each revision. The example reader recognizes literal
`trace.client("caller", "peer", parent)` calls, including branches the
test did not take. An indirect call or an unresolved argument leaves
the code comparison open. Other exporters can supply their own complete
list of distinct caller and destination pairs in `code`. Omit this field
when the inventory is unavailable. The two span checks still work.
