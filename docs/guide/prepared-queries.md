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

## Can the previous release still run?

During a rollout an older caller may still read the original column.
The updated query can work while the old one fails. To check for this,
prepare the old queries twice on the same populated test database.

```python
from record_queries import Query, compatibility


def previous(db, revision):
    db.execute("CREATE TABLE orders (qty INTEGER)")
    db.execute("INSERT INTO orders VALUES (3)")
    db.commit()
    return {"quantity": Query("src/orders.py", 8, "SELECT qty FROM orders")}


def migrate(db, old, new):
    db.execute("ALTER TABLE orders RENAME COLUMN qty TO amount")
```

In the trusted test call `compatibility(head, bases, previous, migrate)`
and write its return value as JSON to `out/orders.compatibility.json`.
Include that file in the list of reports for the same adapter. For each
merge base, build its schema and seed representative synthetic data.
Apply only the migrations from that base to the change. Finish each
transaction in the callback. Both sides need populated tables.

Here the old query works before the rename and breaks afterward.
Adding a nullable column instead would keep this selection working.
An old insert that supplies values by position can still break when
that column is added. An insert that names only `qty` still works. The
`old-release-new-schema` row identifies the old caller. When there
are several bases its name includes the old revision. See
`test_runs.compatibility` for the working, broken and unresolved
counts across all upgrades. An already broken query or an unreadable
statement stays unresolved. This tests query preparation. It cannot
prove that a migration preserved the meaning of the stored data.
