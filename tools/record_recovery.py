"""Trusted recovery tests with synthetic data. No production endpoints."""
from collections.abc import Mapping
from contextlib import closing
from dataclasses import dataclass
import hashlib
import json
import re
import sqlite3
from time import monotonic_ns

_MS = 1_000_000


def _report(revision, store, producer, version, run):
    return dict(format=1, revision=revision, store=store, complete=True,
                producer=producer, version=version, run=run)


def replicas(revision, store, markers, commit, readers, *, limit_ms, max_polls):
    """Measure from commit acknowledgement. Readers are keyed by replica."""
    markers = list(markers)
    if not isinstance(readers, Mapping):
        raise ValueError("use a mapping with one unique label per replica")
    readers = dict(readers)
    if not markers or not readers or len(set(markers)) != len(markers) or max_polls < 1:
        raise ValueError("use unique markers, a complete roster and a positive poll bound")
    samples = []
    for marker in markers:
        if any(read(marker) is not False for read in readers.values()):
            raise ValueError("the marker must be absent before the write")
        commit(marker)
        origin = monotonic_ns()
        polls = {name: [] for name in readers}
        pending = dict(readers)
        for _ in range(max_polls):
            for name, read in list(pending.items()):
                start = monotonic_ns() - origin
                seen = read(marker)
                end = monotonic_ns() - origin
                if type(seen) is not bool:
                    raise ValueError("a replica returned an uncertain observation")
                # Only a final confirmation rounds up. Rounding an earlier
                # absence up could put its end after the next poll starts.
                until = (end + _MS - 1) // _MS if seen else end // _MS
                polls[name].append([start // _MS, until, seen])
                if seen:
                    del pending[name]
            if not pending:
                break
        if pending:
            raise ValueError("a replica never confirmed the marker")
        samples.append(dict(marker=marker, polls=list(polls.items())))
    run = dict(limit_ms=limit_ms, replicas=list(readers), count=len(samples), samples=samples)
    return _report(revision, store, "marker_test", "1", run)


@dataclass(frozen=True)
class Backup:
    captured_ms: int
    expected: list
    open_copy: object


def _encode(value):
    if isinstance(value, bytes):
        return {"blob": value.hex()}
    raise ValueError("unsupported test value")


def manifest(db):
    """Record typed rows of ordinary fixture tables ordered by a unique id."""
    result = []
    tables = db.execute("SELECT name,sql FROM sqlite_schema WHERE type='table' ORDER BY name")
    for name, schema in tables:
        if name.startswith("sqlite_"):
            continue
        if not re.fullmatch(r"[a-zA-Z0-9_]+", name):
            raise ValueError("use a synthetic table label")
        digest = hashlib.sha256()
        digest.update(json.dumps(schema).encode() + b"\n")
        count, newest, previous = 0, None, None
        rows = db.execute(f'SELECT * FROM "{name}" ORDER BY id')
        columns = [field[0] for field in rows.description]
        key, stamp = columns.index("id"), columns.index("stamp_ms")
        for row in rows:
            if row[key] is None or row[key] == previous or type(row[stamp]) is not int:
                raise ValueError("use unique IDs and integer timestamps")
            previous = row[key]
            count += 1
            newest = row[stamp] if newest is None else max(newest, row[stamp])
            digest.update(json.dumps(row, default=_encode, allow_nan=False).encode() + b"\n")
        result.append(dict(name=name, rows=count, digest=digest.hexdigest(), newest_ms=newest))
    return result


def restore(revision, store, backups, *, incident_ms, time_limit_ms, age_limit_ms):
    """Restore a trusted synthetic snapshot to a new in-memory instance only."""
    backups = list(backups)
    stamps = [b.captured_ms for b in backups]
    if len(set(stamps)) != len(stamps):
        raise ValueError("ambiguous backup timestamps")
    selected = max((b for b in backups if b.captured_ms <= incident_ms),
                   key=lambda b: b.captured_ms)
    start = monotonic_ns()
    with closing(sqlite3.connect(":memory:")) as target, closing(selected.open_copy()) as source:
        if target.execute("SELECT 1 FROM sqlite_schema").fetchone() or source.in_transaction:
            raise ValueError("use an empty target and a completed backup")
        source.backup(target)
        if target.execute("PRAGMA integrity_check").fetchall() != [("ok",)]:
            raise ValueError("the restored store failed its integrity check")
        observed = manifest(target)
        duration = (monotonic_ns() - start + _MS - 1) // _MS
    run = dict(incident_ms=incident_ms, backups_ms=stamps, selected_ms=selected.captured_ms,
               duration_ms=duration, time_limit_ms=time_limit_ms, age_limit_ms=age_limit_ms,
               empty=True, expected=selected.expected, restored=observed)
    return _report(revision, store, "sqlite", sqlite3.sqlite_version, run)
