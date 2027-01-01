# Does the database enforce a new constraint?

A new rule can let a bad row through. For example, a quantity of zero
satisfies `qty >= 0` even when the order requires at least one item.

A trusted CI test can try both values in a disposable database. Run
the test step first, then a report-only step with program `harness`,
arguments `["adapter", "database_rig"]`, parser `facts` and
`reports = ["out/orders.constraints.json"]`. Include the `measures`
step in the same run. Keep these steps out of the default check.
Use one fresh report for the entire inventory. The runner reads the
report without connecting to a database.

## Try a boundary with SQLite

Copy [the recorder](../../tools/record_constraints.py) beside your trusted
test. Give `record` the full commit ID being tested and the IDs of all
best merge bases. The fixture below adds one constraint to a table
that had none at the base.

```python
import json
from pathlib import Path
from record_constraints import Boundary, record


def check_orders(head, bases):
    def setup(db, revision):
        if revision != head:
            db.execute("CREATE TABLE orders (qty INTEGER)")
            return {}
        db.execute("CREATE TABLE orders (qty INTEGER CONSTRAINT positive CHECK (qty >= 0))")
        return {"positive": 1}

    examples = {"positive": Boundary("orders", "qty", ">=", 1, {})}
    report = record("orders.sql", head, bases, setup, examples)
    Path("out").mkdir(exist_ok=True)
    Path("out/orders.constraints.json").write_text(json.dumps(report))
```

The example intentionally has the wrong condition. The test expects
a minimum of one, so it inserts one and zero. Both succeed. The
`constraint-coverage` finding points to line one of `orders.sql`.
Change the constraint to `qty > 0` and only one succeeds.

For a real test, let `setup` build the schema for the requested revision
on the supplied in-memory connection. Return the complete mapping of
stable constraint names to positive source line numbers. Each name
must be unique in the inventory and use only letters, digits and
underscores. Keep the same name across revisions. A name already
present at any base is outside this check, even if its condition changed.

Supply the intended integer boundary independently of the schema.
The last argument of `Boundary` gives the other columns and their
synthetic values. They stay fixed while the tested column changes.
The recorder supports `<`, `<=`, `>` and `>=`. It rolls back each
insert and closes each connection. The report contains no row values.

## Read the result

Look under `test_runs.constraints` for this row in `profile.json`.
Divide `covered` by `new` for the tested share when the denominator
is positive. The invalid row must fail on the intended constraint.
A different rejection or a failed valid example counts as
`unresolved`. A deferred foreign key violation also leaves the
example unresolved. Missing results, a failed rollback or a mismatched
revision leave the result unknown.

This is a low-confidence check. One pair exercises one boundary,
and the test depends on the fixture naming every constraint correctly.
Use only trusted fixture code and synthetic data.
