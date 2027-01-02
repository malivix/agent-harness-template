"""Exercise integer boundaries in a trusted, in-memory SQLite fixture."""
import re
import sqlite3
from contextlib import closing
from dataclasses import dataclass


def label(name):
    if not isinstance(name, str) or not re.fullmatch(r"[a-zA-Z0-9_]{1,128}", name):
        raise ValueError("use a stable table, column or constraint name")
    return name


@dataclass(frozen=True)
class Boundary:
    """The intended bound comes from the test, independently of the schema."""

    table: str
    column: str
    comparison: str
    bound: int
    other: dict

    def values(self):
        n = self.bound
        if type(n) is not int or not -(2**63) < n < 2**63 - 1:
            raise ValueError("choose a boundary with two representable neighbours")
        if self.comparison not in (">", ">=", "<", "<="):
            raise ValueError("expected an integer inequality")
        return {">": (n + 1, n), ">=": (n, n - 1), "<": (n - 1, n), "<=": (n, n + 1)}[self.comparison]

    def observe(self, db, value):
        columns = [label(c) for c in (*self.other, self.column)]
        if len(set(c.lower() for c in columns)) != len(columns):
            raise ValueError("provide each column once")
        names = ", ".join(f'"{c}"' for c in columns)
        slots = ", ".join("?" for _ in columns)
        sql = f'INSERT INTO "{label(self.table)}" ({names}) VALUES ({slots})'
        db.execute("BEGIN")
        try:
            inserted = db.execute(sql, (*self.other.values(), value))
            if inserted.rowcount != 1:
                raise ValueError("the test did not insert one row")
            # A deferred reference would normally be checked at commit.
            # This transaction will only ever roll back.
            if db.execute("PRAGMA foreign_key_check").fetchone() is not None:
                return "unknown"
            return "accepted"
        except sqlite3.IntegrityError as exc:
            if exc.sqlite_errorname == "SQLITE_CONSTRAINT_CHECK":
                match = re.fullmatch(r"CHECK constraint failed: ([a-zA-Z0-9_]{1,128})", str(exc))
                if match:
                    return {"refused": match[1]}
            return "unknown"
        finally:
            if not db.in_transaction:
                raise ValueError("the transaction ended before rollback")
            db.rollback()
            if db.in_transaction:
                raise ValueError("the test did not roll back")


def _load(db, revision, setup):
    db.execute("PRAGMA foreign_keys = ON")
    rules = setup(db, revision)
    if db.in_transaction or not isinstance(rules, dict):
        raise ValueError("finish setup and return the complete constraint inventory")
    for name, line in rules.items():
        label(name)
        if type(line) is not int or not 1 <= line <= 2**32 - 1:
            raise ValueError("give the source line of each rule")
    if len({key.lower() for key in rules}) != len(rules):
        raise ValueError("use distinct constraint names")
    return rules, dict(revision=revision, complete=True, count=len(rules), rules=sorted(rules))


def record(path, head, bases, setup, examples):
    """Call trusted test code for each revision. Never connect to a project database."""
    if not bases or len(set(bases)) != len(bases):
        raise ValueError("provide every merge base once")
    for rev in [head, *bases]:
        if not re.fullmatch(r"(?:[a-f0-9]{40}|[a-f0-9]{64})", rev):
            raise ValueError("use full commit IDs")
    history = []
    previous = set()
    for rev in bases:
        with closing(sqlite3.connect(":memory:")) as db:
            rules, snapshot = _load(db, rev, setup)
            previous.update(rules)
            history.append(snapshot)
    tests = []
    with closing(sqlite3.connect(":memory:")) as db:
        rules, current = _load(db, head, setup)
        if rules.keys() - previous != examples.keys():
            raise ValueError("supply one pair for every new rule")
        for rule, case in sorted(examples.items()):
            valid, invalid = case.values()
            tests.append(dict(rule=rule, line=rules[rule], valid=case.observe(db, valid),
                              invalid=case.observe(db, invalid), rolled_back=[True, True]))
    return dict(format=1, producer="sqlite", version=sqlite3.sqlite_version, path=path,
                head=current, bases=history, complete=True, tests=tests)
