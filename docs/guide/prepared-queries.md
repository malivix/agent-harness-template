# Will the queries still work after a migration?

A migration can drop a column that a caller still needs. A test can
prepare its literal queries on the new schema without executing them.
The runner reads the recorded results. It never opens a database.

## Prepare a query in SQLite

Use [the recorder](../../tools/record_queries.py) in a trusted test.
This example creates a fresh in-memory database for each revision.
The change removes a column that the query still reads.

```python
import json
from pathlib import Path
from record_queries import Query, record


def check_queries(head, bases):
    def setup(db, revision):
        db.execute("CREATE TABLE orders (id INTEGER, qty INT)")
        if revision == head:
            db.execute("ALTER TABLE orders DROP COLUMN qty")
        return {
            "quantity": Query("src/orders.py", 8, "SELECT qty FROM orders"),
            "details": Query("src/orders.py", 13, None),
        }

    report = record(head, bases, setup)
    Path("out").mkdir(exist_ok=True)
    Path("out/orders.prepared.json").write_text(json.dumps(report))
```

Supply full commit IDs for the change and all best merge bases. For
each revision, apply its migrations to the supplied connection and
return all queries with stable names. Include queries built at run
time with `None`. Use the caller's source path and line. Names may
contain letters, digits and underscores. Use synthetic bindings only.

The recorder compiles ordinary queries and writes using SQLite's
`EXPLAIN` with the statement cache disabled. Statements that begin
with a comment, a setting or an unsupported command stay unresolved.
Pass a tuple or dictionary of bindings as
the fourth argument. To check the exact declared result types of a
simple unbound selection, add `types=("INTEGER", "TEXT")`. This checks
column order and type names without checking the values in any row.
Type checks support a plain list of columns or `*` from one table
or view. Expressions and compound selections stay unresolved.
A failed migration aborts the recording. Keep previous reports out
of the output directory.

## Read the result

Use [the same optional CI steps](database-checks.md) with
`reports = ["out/orders.prepared.json"]`. You can include a separate
constraints report in the same list. Each kind needs one complete
report. Only use the SQLite example for an application that uses
SQLite. A different engine needs observations from that engine.

The profile shows the fraction checked. In this example one of two
queries was checked and it broke. The dynamic query stays open.
In `profile.json`, see `test_runs.queries` on `queries-off-schema` for
the total, readable and broken counts. The same kind of failure on
the same query at any base counts as existing. If an earlier result
is missing from an incomplete report, the change cannot earn a pass.

Without a usable report, the runner can compare simple
`SELECT column FROM table` names in SQL files with one declared
PostgreSQL migration history. This partial check skips scripts
that may create their own tables. A name match cannot prove that
the database accepts the query.
