"""Compare synthetic amounts in two fresh, in-memory SQLite stores."""
from contextlib import ExitStack, closing
from dataclasses import dataclass
import hashlib
import re
import sqlite3


@dataclass(frozen=True)
class Pair:
    name: str
    fault: str
    settle_ms: int
    left: tuple
    right: tuple
    exercise: object


def _amounts(db, query):
    if db.in_transaction:
        raise ValueError("An unfinished transaction cannot supply totals")
    db.execute("PRAGMA query_only=ON")
    if query.split(maxsplit=1)[:1] not in (["SELECT"], ["select"]):
        raise ValueError("Expected a single read query")
    cursor = db.execute(query)
    if not cursor.description or len(cursor.description) != 1:
        raise ValueError("Expected one amount column")
    values = []
    for value, in cursor:
        if type(value) is not int:
            raise ValueError("Amounts must be integers")
        values.append(value)
    return values


def _run(pair, seed, fault, identity):
    with ExitStack() as stack:
        stores = {name: stack.enter_context(closing(sqlite3.connect(":memory:", isolation_level=None)))
                  for name, _ in (pair.left, pair.right)}
        triggered, advance = pair.exercise(stores.copy(), seed, fault)
        if triggered != fault:
            raise ValueError("The requested failure point was not reached")
        if advance(pair.settle_ms) is not True:
            raise ValueError("Pending work remains after the fixture clock advanced")
        values = [_amounts(stores[name], sql) for name, sql in (pair.left, pair.right)]
        if fault is None and sum(values[0]) != sum(values[1]):
            raise ValueError("The healthy control disagreed")
        return dict(id=identity, reset=True, settled=True, elapsed_ms=pair.settle_ms,
                    triggered=triggered, values=values)


def record(revision, seed, pairs):
    """Use only trusted callbacks and literal queries from the test fixture."""
    entries = []
    seen = set()
    for i, pair in enumerate(pairs):
        labels = (pair.name, pair.fault, pair.left[0], pair.right[0])
        if not all(re.fullmatch(r"[a-zA-Z0-9_.-]{1,128}", name) for name in labels):
            raise ValueError("Expected public fixture labels")
        if labels[:2] in seen or pair.left[0] == pair.right[0]:
            raise ValueError("Require one test per rule and failure with distinct stores")
        if type(pair.settle_ms) is not int or not 0 < pair.settle_ms < 2 ** 32:
            raise ValueError("Expected a positive interval on the test clock")
        seen.add(labels[:2])
        stores = [[name, hashlib.sha256(sql.encode()).hexdigest()] for name, sql in (pair.left, pair.right)]
        control = _run(pair, seed, None, f"control_{i}")
        trial = _run(pair, seed, pair.fault, f"trial_{i}")
        entries.append(dict(name=pair.name, fault=pair.fault, settle_ms=pair.settle_ms,
                            stores=stores, control=control, trial=trial))
    if not entries:
        raise ValueError("No rules to test")
    return dict(revision=revision, ready=True, complete=True, count=len(entries),
                seed=seed, entries=entries)
