"""Run trusted Python callbacks against fresh, synthetic SQLite stores."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from dataclasses import dataclass
import hashlib
from pathlib import Path
from queue import SimpleQueue
import sqlite3
from tempfile import TemporaryDirectory
from threading import Barrier, BrokenBarrierError


@dataclass(frozen=True)
class Rule:
    store: str
    path: str
    line: int
    query: str
    setup: object
    operation: object
    control: object
    operation_id: str


def _round(rule, seed, workers, planted):
    start = Barrier(workers)
    read = Barrier(workers)
    failures = SimpleQueue()
    with TemporaryDirectory() as folder:
        path = Path(folder) / "fixture.sqlite"

        def connect():
            return closing(sqlite3.connect(path, isolation_level=None))

        def worker(index):
            waited = False

            def after_read():
                nonlocal waited
                if waited:
                    raise ValueError("the control must synchronize exactly once")
                waited = True
                read.wait()

            try:
                with connect() as db:
                    start.wait()
                    if planted:
                        rule.control(db, index, after_read)
                        if not waited:
                            raise ValueError("the control must synchronize after reading")
                    else:
                        rule.operation(db, index)
                    if db.in_transaction:
                        raise ValueError("the worker did not finish its transaction")
            except BaseException as error:
                # Publish the cause before waking peers. map yields in submission
                # order, so a waiter may otherwise report a broken barrier first.
                failures.put(error)
                start.abort()
                read.abort()
                raise

        with connect() as db:
            rule.setup(db, seed)
            if db.in_transaction or db.execute(rule.query).fetchone() is not None:
                raise ValueError("the rule must hold before workers start")
            with ThreadPoolExecutor(max_workers=workers) as pool:
                try:
                    list(pool.map(worker, range(workers)))
                except BaseException as error:
                    # A failed submission leaves earlier workers at the barrier.
                    # Release them before the executor waits for their return.
                    start.abort()
                    read.abort()
                    if isinstance(error, BrokenBarrierError) and not failures.empty():
                        raise failures.get_nowait() from None
                    raise
            violation = int(db.execute(rule.query).fetchone() is not None)
    return [workers, violation]


def record(head, bases, rules_at, *, workers, rounds, seed):
    """Supply trusted rule objects per revision, never SQL from the checkout."""
    if type(workers) is not int or workers < 2 or type(rounds) is not int or rounds < 1:
        raise ValueError("use at least two workers and a positive round count")
    if type(seed) is not int or not 0 <= seed < 2**32:
        raise ValueError("supply an unsigned seed")
    if not 1 <= len(bases) <= 4 or len(set(bases)) != len(bases) or head in bases:
        raise ValueError("use the distinct merge bases of this change")

    def snapshot(revision):
        entries = []
        for name, rule in rules_at(revision).items():
            control, actual = [], []
            for number in range(rounds):
                control.append(_round(rule, seed + number, workers, True))
                actual.append(_round(rule, seed + number, workers, False))
            if not any(failed for _, failed in control):
                raise ValueError("the planted control never broke the rule")
            entries.append(dict(store=rule.store, name=name, path=rule.path, operation=rule.operation_id,
                                query_hash=hashlib.sha256(rule.query.encode()).hexdigest(),
                                line=rule.line, control=control, actual=actual))
        if not entries:
            raise ValueError("supply a test for each declared rule")
        return dict(revision=revision, complete=True, count=len(entries), seed=seed,
                    workers=workers, rounds=rounds, entries=entries)

    return dict(format=1, producer="sqlite", version=sqlite3.sqlite_version,
                complete=True, head=snapshot(head), bases=[snapshot(base) for base in bases])
