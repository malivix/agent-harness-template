"""Count calls during a trusted read on two fresh synthetic workloads."""
from contextlib import closing
from dataclasses import dataclass
import re
import sqlite3


class _Cursor(sqlite3.Cursor):
    def execute(self, sql, parameters=(), /):
        if self.connection.measuring:
            self.connection.calls += 1
        return super().execute(sql, parameters)

    def executemany(self, sql, parameters, /):
        if self.connection.measuring:
            raise ValueError("use individual reads during the measurement")
        return super().executemany(sql, parameters)

    def executescript(self, script, /):
        if self.connection.measuring:
            raise ValueError("prepare scripts during setup")
        return super().executescript(script)


class _Connection(sqlite3.Connection):
    # Count the application boundary once, including cursor reuse. Tracing
    # the backend would also count SQLite's own virtual-table statements.
    measuring = False
    calls = 0

    def cursor(self, factory=_Cursor):
        if factory is not _Cursor:
            raise ValueError("use the supplied cursor for measured reads")
        return super().cursor(factory)

    def execute(self, sql, parameters=(), /):
        return self.cursor().execute(sql, parameters)

    def executemany(self, sql, parameters, /):
        return self.cursor().executemany(sql, parameters)

    def executescript(self, script, /):
        return self.cursor().executescript(script)


@dataclass(frozen=True)
class Entry:
    path: str
    line: int
    channel: str
    page_limit: int
    batch: bool
    setup: object
    read: object

    def observe(self, revision, size, seed):
        if self.channel not in ("sql", "service") or size >= self.page_limit:
            raise ValueError("use a known channel and stay below the page limit")
        calls = 0

        def request(local_double, *args, **kwargs):
            nonlocal calls
            if self.channel == "service":
                calls += 1
            return local_double(*args, **kwargs)

        with closing(sqlite3.connect(":memory:", cached_statements=0, factory=_Connection)) as db:
            self.setup(db, revision, size, seed)
            if db.in_transaction:
                raise ValueError("finish setup before measuring the read")
            db.execute("PRAGMA query_only=ON")
            db.measuring = self.channel == "sql"
            try:
                returned = self.read(db, revision, size, request)
            finally:
                db.measuring = False
            if type(returned) is not int or returned != size:
                raise ValueError("read every requested record")
            return dict(size=size, returned=returned, calls=db.calls + calls, complete=True)


def record(head, bases, inventory, *, sizes, seed):
    """Use one complete inventory per revision and new stores for both sizes."""
    if not 1 <= len(bases) <= 4 or len(set(bases)) != len(bases):
        raise ValueError("list every merge base once")
    if len(sizes) != 2 or not all(type(n) is int for n in sizes) or not 0 < sizes[0] < sizes[1] < 2**32:
        raise ValueError("provide two increasing positive sizes")
    if type(seed) is not int or not 0 <= seed < 2**32:
        raise ValueError("use a common unsigned seed")

    def snapshot(revision):
        if not re.fullmatch(r"(?:[a-f0-9]{40}|[a-f0-9]{64})", revision):
            raise ValueError("use full commit IDs")
        entries = []
        for name, entry in sorted(inventory(revision).items()):
            if not re.fullmatch("[a-zA-Z0-9_]{1,128}", name):
                raise ValueError("use a stable entry name")
            entries.append(dict(name=name, path=entry.path, line=entry.line, channel=entry.channel,
                                page_limit=entry.page_limit, batch=entry.batch,
                                runs=[entry.observe(revision, n, seed) for n in sizes]))
        return dict(revision=revision, complete=True, count=len(entries), entries=entries, seed=seed)

    return dict(format=1, producer="sqlite", version=sqlite3.sqlite_version, complete=True,
                head=snapshot(head), bases=[snapshot(base) for base in bases])
