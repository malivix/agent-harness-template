"""Compile trusted fixture queries in a fresh SQLite database per revision."""
from contextlib import closing
from dataclasses import dataclass
import re
import sqlite3

_IDENTIFIER = r"[A-Za-z_][A-Za-z0-9_]*"
_COLUMN = rf"(?:{_IDENTIFIER}\.)?{_IDENTIFIER}"
_SIMPLE_SELECT = re.compile(
    rf"\s*SELECT\s+(?:\*|{_COLUMN}(?:\s*,\s*{_COLUMN})*)\s+FROM\s+{_IDENTIFIER}\s*;?\s*",
    re.IGNORECASE | re.ASCII,
)


@dataclass(frozen=True)
class Query:
    """A stable source location and a literal statement, or None for dynamic SQL."""

    path: str
    line: int
    sql: str | None
    bindings: tuple | dict = ()
    types: tuple | None = None

    def prepare(self, db):
        # Some settings take effect during preparation itself. Accept only
        # ordinary query and write statements, even on this disposable store.
        if self.sql is None or not re.match(r"(?ai)^\s*(SELECT|WITH|INSERT|UPDATE|DELETE|REPLACE)\b", self.sql):
            return "unknown"
        try:
            db.execute("EXPLAIN " + self.sql, self.bindings).fetchall()
        except sqlite3.OperationalError as exc:
            # Unknown functions, missing extensions and driver errors are inconclusive.
            if str(exc).startswith(("no such table:", "no such column:", "ambiguous column name:")):
                return "invalid"
            if re.fullmatch(r"table .+ has no column named .+", str(exc)):
                return "invalid"
            return "unknown"
        except sqlite3.ProgrammingError:
            return "unknown"
        if self.types is None:
            return "fits"
        if self.bindings or not self.types or not _SIMPLE_SELECT.fullmatch(self.sql):
            return "unknown"
        # A temporary view exposes declared result types without stepping the query.
        if db.execute("SELECT 1 FROM sqlite_schema WHERE name = ? COLLATE NOCASE",
                      ("_harness_result",)).fetchone():
            return "unknown"
        try:
            db.execute("CREATE TEMP VIEW _harness_result AS " + self.sql)
        except sqlite3.Error:
            return "unknown"
        try:
            actual = [r[2].upper() for r in db.execute("PRAGMA temp.table_info('_harness_result')")]
            if not actual or not all(actual) or not all(self.types):
                return "unknown"
            return "fits" if actual == [s.upper() for s in self.types] else "wrong_type"
        except sqlite3.Error:
            return "unknown"
        finally:
            db.execute("DROP VIEW temp._harness_result")


def _snapshot(revision, setup):
    with closing(sqlite3.connect(":memory:", cached_statements=0)) as db:
        db.execute("PRAGMA foreign_keys = ON")
        queries = setup(db, revision)
        if db.in_transaction or not isinstance(queries, dict):
            raise ValueError("finish migrations and return the complete query inventory")
        results = []
        for name, query in sorted(queries.items()):
            if not re.fullmatch("[a-zA-Z0-9_]{1,128}", name):
                raise ValueError("use a stable query name")
            results.append(dict(name=name, path=query.path, line=query.line, result=query.prepare(db)))
        return dict(revision=revision, migrated=True, complete=True, count=len(results), queries=results)


def record(head, bases, setup):
    """The trusted callback applies the migrations and returns all queries for that revision."""
    if not 1 <= len(bases) <= 4 or len(set(bases)) != len(bases):
        raise ValueError("provide every merge base once")
    for revision in [head, *bases]:
        if not re.fullmatch(r"(?:[a-f0-9]{40}|[a-f0-9]{64})", revision):
            raise ValueError("use full commit IDs")
    return dict(format=1, producer="sqlite", version=sqlite3.sqlite_version, complete=True,
                head=_snapshot(head, setup), bases=[_snapshot(base, setup) for base in bases])
