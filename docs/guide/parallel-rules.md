# Can concurrent writes break a data rule?

Suppose two customers want the last item in stock. Both see one available
item. If each subtracts one, the store can accept two orders and finish
with negative stock.

Declare the query that finds a violation in `harness/declared.toml`.

```toml
[[rule]]
store = "stock"
name = "remaining"
query = "SELECT qty FROM stock WHERE qty < 0"
```

## Run the experiment

Use [the Python recorder](../../tools/record_parallel.py) in a trusted
test. The [example tests](../../tools/test_record_parallel.py) include a
guarded update, a faulty update and a control that waits until both
callers have read the stock. Replace the example operations with trusted
test callbacks for the revisions being compared. Use fixed test SQL
and synthetic rows. Never execute SQL taken from a proposed change.

```python
import json
from pathlib import Path
from record_parallel import Rule, record

def rules_at(revision):
    return {"remaining": Rule("stock", "reserve.py", 7,
        "SELECT qty FROM stock WHERE qty < 0",
        setup, operation_for(revision), planted, "reserve")}

report = record(head, bases, rules_at, workers=2, rounds=10, seed=7)
Path("out/reservations.parallel.json").write_text(json.dumps(report))
```

Supply the exact commit ID and all best merge bases. Use a unique name
for each rule. The recorder calls `setup(db, seed)` on a fresh SQLite
store before every attempt. It checks the rule before starting any
worker and again after all workers finish. Each worker uses a separate
connection with autocommit. The control receives `(db, worker, after_read)`
and must call `after_read()` once before its write. The operation receives
`(db, worker)`. Finish any explicit transactions before returning. Choose
a worker count the machine can run and bound the whole test with the
test step's timeout.

## Read the report

Run a report-only CI step with program `harness`, arguments
`["adapter", "database_rig"]`, parser `facts` and
`reports = ["out/reservations.parallel.json"]`. Include the measures step.
Keep the experiment out of ordinary verification.

A trusted producer in another language can use the same
[report format](../../fixtures/measures/database_rig/business-rule-under-parallel/cases.toml).
For each revision supply the same declarations, seeded workload and
worker and round counts. Give the operation a stable `operation` label
such as `reserve` so two writers cannot be compared just because they
share a rule. Use letters, digits and underscores for these labels and
the rule and store names. Each `control` and `actual` pair records the
number of workers that completed and a 1 if the query returned any
rows, otherwise 0. Compute `query_hash` as the lowercase SHA-256 digest
of the exact UTF-8 query. Set `complete` only after successful cleanup.

In the profile, `test_runs` shows how many rounds violated each rule
and how often the planted fault was caught. A missing participant,
a different query or a control that never fails leaves the comparison
unknown. A violation during concurrent calls deserves investigation
even if a single caller could cause it too. Zero violations cannot
establish that every possible ordering works.
