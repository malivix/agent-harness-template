# Would the test notice a changed query?

A query can lose records while its test still sees a nonempty result.
Try changing one operation at a time in a disposable database. Each
test runs on synthetic data. Original SQL files stay untouched.

## Try a join

Use [the recorder](../../tools/record_query_edits.py) in a trusted
CI test. Configure [the database steps](database-checks.md) with
`reports = ["out/orders.query-edits.json"]`. Supply full commit IDs
for the change and all merge bases.

```python
import json
from pathlib import Path
from record_query_edits import Query, record


def check_orders(head, bases):
    sql = "SELECT o.id FROM orders o LEFT JOIN buyers b ON b.id=o.buyer"

    def setup(db):
        db.executescript("""
            CREATE TABLE orders(id INTEGER, buyer INTEGER);
            CREATE TABLE buyers(id INTEGER);
            INSERT INTO orders VALUES (1, 5), (2, 6);
            INSERT INTO buyers VALUES (5);
        """)

    def has_results(run):
        return bool(run(sql))

    def inventory(revision):
        if revision != head:
            return {}
        return {"list_orders": Query("src/orders.py", 8, sql, (has_results,))}

    report = record(head, bases, inventory, setup)
    Path("out").mkdir(exist_ok=True)
    Path("out/orders.query-edits.json").write_text(json.dumps(report))
```

The example adds a new query. Its test passes even when the join
changes to an inner join and order 2 disappears. Change the test to
`return sorted(run(sql)) == [(1,), (2,)]` to catch the missing order.

## Supply tests and read the results

Return a complete inventory for each revision. Give each query a
stable name, source location, literal SQL and tuple of tests. Each
test calls the supplied `run(sql, bindings)` hook and returns a Boolean.
Bindings are optional. The hook changes only the exact target literal.
It returns a list of rows. The recorder compares the name and a digest
of the literal with every base. The report omits SQL and row values.

Only use trusted, deterministic tests and small stores. Finish setup
before any test runs. Each attempt starts with a new in-memory SQLite
connection. The unmodified version must pass. A test must reach the
target before it can be rerun with a change. The recorder checks
the original again after the edits. An exception in a test aborts
the report. Remove stale reports before starting.

The recorder tries supported left joins, null tests, simple numeric
limits, grouping lists and ordering clauses in literal selections.
It does not cover every SQL expression or dialect. In `profile.json`
look for `test_runs` on `query-config-mutants` and the query name.

- **Caught** means the test repeatedly failed on a changed result.
- **Survived** means all tests that reached the query still passed.
- **Unreached** means no test used this query.
- **Invalid** means SQLite could not run the edited statement.
- **Equivalent** is reserved for an explicitly order-independent
  caller that sees the same rows after removing an ordering clause.
  Set `order_independent=True` only if order is immaterial.

A survivor with no detection prompts a question about the test.
Thin data can make a genuine change invisible. A missing usable
experiment leaves the result open. This optional check never runs
as part of ordinary verification.
