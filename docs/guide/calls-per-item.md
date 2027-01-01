# Does each additional item need another call?

Measure the same read twice. If a list makes three calls for two
items and seven for six, each extra item cost one call. Two calls
at both sizes give zero. This compares two workloads. A different
page or a larger batch can give a different rate.

## Run the example

Use [the recorder](../../tools/record_calls.py) in a trusted CI test
with synthetic data. Supply the full commit ID being tested and the
full IDs of all merge bases. Use [the database steps](database-checks.md)
with `reports = ["out/orders.item-calls.json"]`. Keep the test out of
default verification.

```python
import json
from pathlib import Path
from record_calls import Entry, record


def check_calls(head, bases):
    def setup(db, revision, size, seed):
        db.execute("CREATE TABLE orders (id INTEGER PRIMARY KEY)")
        db.executemany("INSERT INTO orders VALUES (?)", [(i,) for i in range(size)])
        db.commit()

    def read(db, revision, size, request):
        rows = db.execute("SELECT id FROM orders").fetchall()
        if revision == head:
            for row in rows:
                db.execute("SELECT id FROM orders WHERE id=?", row).fetchone()
        else:
            db.execute("SELECT id FROM orders ORDER BY id").fetchall()
        return len(rows)

    def inventory(revision):
        return {"list_orders": Entry("src/orders.py", 5, "sql", 20, True, setup, read)}

    report = record(head, bases, inventory, sizes=(2, 6), seed=17)
    Path("out").mkdir(exist_ok=True)
    Path("out/orders.item-calls.json").write_text(json.dumps(report))
```

Return all operations for each revision. Use stable names, the source
path and line, the channel, the page limit, whether a batch form exists,
and the two callbacks. Each size starts with a fresh in-memory store.
Setup ends before counting begins. The read must return the actual
number of items it processed. An interrupted or short read, the same
size twice, or either size reaching the page limit gives no comparison.

For `sql`, each `execute` on the supplied connection or its cursor
counts once. SQLite's internal statements stay out of the count.
Use scripts and bulk operations only in setup.
For `service`, pass every local test-double call through
`request(double, *args)`. The wrapper counts each invocation including
retries. Do not call a live service. Use two names to measure both
channels on the same operation. The recorder depends on the fixture
routing every call through the measured connection or wrapper.

## Read the rate

The `calls-per-item` result shows the change in calls divided by the
change in items. See `test_runs` in the profile for the two sizes and
counts. The example changes from zero calls per extra item to one.
The runner compares the rate against every merge base that had the
operation. For a new operation with a batch form the target is zero.
Without that form the new rate is informational. A project can supply
its own limit.
