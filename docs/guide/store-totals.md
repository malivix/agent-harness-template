# Do both stores agree after a failure?

A local test writes an amount to one store. The second store learns
about it through a queue. Interrupt delivery, let the fixture finish
its retry work and compare the totals. A pending message leaves the
result open.

Declare one comparison per failure point in `harness/declared.toml`.
Install the runner with support for `store_total` before using this
setting. Older versions reject the new table.

```toml
[[store_total]]
name='paired'
fault='after_first'
settle_ms=2
left={store='orders',query='SELECT amount FROM entries'}
right={store='receipts',query='SELECT amount FROM entries'}
```

Use a stable public name and failure label. Query each store for a
single column of signed integer amounts in the same unit. The runner
checks the store labels and the SHA-256 digest of each exact query.
Existing rules from a merge base take precedence. Conflicting
declarations leave the comparison open.

## Record the experiment

Use [record_totals.py](../../tools/record_totals.py) only with a
trusted fixture, literal read queries and synthetic data. Each run
starts with two new in-memory SQLite databases. The callback receives
the stores by label, a seed and the requested failure or `None` for
a healthy control. Set up the stores, exercise the operation and
return the failure point actually reached and a function that advances
the test clock. The function must process all work due by the end
of the interval and return `True` only if no work remains.

```python
from record_totals import Pair, record

query = "SELECT amount FROM entries"
pair = Pair("paired", "after_first", 2, ("orders", query),
            ("receipts", query), exercise)
snapshot = record(commit, 14, [pair])
```

See the [example callback](../../tools/test_record_totals.py).
The clock belongs to the test. The runner never waits for a real
service or executes SQL. The recorder reads both stores with writes
disabled. A write failure, open transaction, missing injection or
unsettled fixture must stop collection.

Use the same comparisons and seed for each revision. Write a fresh
[report](../../fixtures/measures/service_rig/cross-service-rule/cases.toml)
with format 1, producer, version, complete, head and all merge bases.
Use a report-only step with program `harness`, arguments
`["adapter", "service_rig"]`, parser `facts` and
`reports = ["out/test.totals.json"]`. Include the measures step.
The check runs in CI when a report is available.

## Read the result

The recorder keeps raw synthetic amounts in its temporary report. The
profile keeps the outcome and labels. A comparison needs equal totals
in the healthy control. A difference after the failure is new only
if no earlier run showed a difference and every earlier run could be
checked. Equal totals alone cannot show whether every individual
record was delivered exactly once.
