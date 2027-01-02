"""Read bounded local snapshots using a fixed schema. Return aggregate counts only."""
import csv
import calendar
from datetime import datetime
import hashlib
import io
import json
import re
import sqlite3
from contextlib import closing, contextmanager


@contextmanager
def _memory():
    with closing(sqlite3.connect(":memory:")) as db:
        db.execute("PRAGMA temp_store=MEMORY")
        yield db


def _label(name):
    if not isinstance(name, str) or not re.fullmatch(r"[A-Za-z0-9_]{1,128}", name):
        raise ValueError("use a short label for each dataset, column and rule")
    return name


def _unique(items):
    result = {}
    for key, value in items:
        if key in result:
            raise ValueError("repeated JSON field")
        result[key] = value
    return result


def _field(kind, value, form):
    if value is None or (form == "csv" and value == r"\N"):
        return None
    if kind == "text" and isinstance(value, str):
        return value
    if kind == "integer":
        if form == "csv" and re.fullmatch(r"-?[0-9]{1,19}", value):
            value = int(value)
        if type(value) is int and -(2**63) <= value < 2**63:
            return value
    raise ValueError("wrong field type")


def _records(data, form, fields, count):
    if form == "csv":
        reader = csv.reader(io.StringIO(data, newline=""), strict=True)
        if next(reader, None) != list(fields):
            raise ValueError("column names or order do not match")
        records = reader
    elif form == "jsonl":
        records = (json.loads(line, object_pairs_hook=_unique)
                   for line in io.StringIO(data, newline=None))
    else:
        raise ValueError("expected csv or jsonl")
    seen = 0
    for seen, row in enumerate(records, 1):
        if form == "jsonl":
            if not isinstance(row, dict) or row.keys() != fields.keys():
                raise ValueError("missing or unexpected field")
            row = [row[k] for k in fields]
        if len(row) != len(fields) or seen > count:
            raise ValueError("unexpected snapshot size")
        yield tuple(_field(kind, value, form) for kind, value in zip(fields.values(), row))
    if seen != count:
        raise ValueError("incomplete snapshot")


def _broken(db, fields, column, check):
    # Only generated positional aliases appear in SQL. Bind limits as values.
    col = f"c{list(fields).index(column)}"
    args = ()
    if check == "required":
        condition = f"{col} IS NULL"
    elif check == "nonempty" and fields[column] == "text":
        condition = f"{col} = ''"
    elif isinstance(check, dict) and len(check) == 1:
        kind, arg = next(iter(check.items()))
        if kind == "depends_on":
            if _label(arg) == column or arg not in fields:
                raise ValueError("bad dependency")
            key = f"c{list(fields).index(arg)}"
            sql = f"""WITH groups AS (
                        SELECT {key} AS k, {col} AS v, count(*) AS n
                        FROM snapshot GROUP BY k, v
                      ), kept AS (
                        SELECT k, max(n) AS keep FROM groups GROUP BY k
                      )
                      SELECT CASE WHEN count({key})=count(*) AND count({col})=count(*)
                      THEN count(*)-(SELECT sum(keep) FROM kept) END FROM snapshot"""
            return db.execute(sql).fetchone()[0]
        if (kind not in ("minimum", "maximum") or fields[column] != "integer"
                or type(arg) is not int or not -(2**63) <= arg < 2**63):
            raise ValueError("bad integer bound")
        op = "<" if kind == "minimum" else ">"
        condition, args = f"{col} {op} ?", (arg,)
    else:
        raise ValueError("unknown or inapplicable check")
    return db.execute(f"SELECT count(*) FROM snapshot WHERE {condition}", args).fetchone()[0]


def _schema(revision, dataset, fields, data, rows, *, minimum=1):
    if (not re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", revision)
            or not 1 <= len(fields) <= 128
            or type(rows) is not int or not minimum <= rows <= 1_000_000
            or len(data) > 8 << 20 or len(data.encode()) > 8 << 20):
        raise ValueError("invalid revision or snapshot size")
    _label(dataset)
    for name, kind in fields.items():
        _label(name)
        if kind not in ("integer", "text"):
            raise ValueError("unknown field type")
    return hashlib.sha256(json.dumps(fields, sort_keys=True).encode()).hexdigest()


def snapshot(revision, dataset, fields, rules, form, data, rows):
    """Use one immutable CSV or JSON Lines string and its expected row count."""
    schema = _schema(revision, dataset, fields, data, rows)
    if not 1 <= len(rules) <= 128:
        raise ValueError("invalid number of rules")
    result = []
    unique = set()
    with _memory() as db:
        names = ",".join(f"c{i}" for i in range(len(fields)))
        db.execute(f"CREATE TABLE snapshot({names})")
        values = ",".join("?" for _ in fields)
        db.executemany(f"INSERT INTO snapshot VALUES ({values})", _records(data, form, fields, rows))
        for name, (column, check) in rules.items():
            _label(name)
            # Keep the definition used for this scan when a caller reuses its settings.
            if isinstance(check, dict):
                check = dict(check)
            identity = (_label(column), json.dumps(check, sort_keys=True))
            if column not in fields or identity in unique:
                raise ValueError("unknown column or duplicate check")
            unique.add(identity)
            count = _broken(db, fields, column, check)
            result.append(dict(name=name, column=column, check=check, broken=count))
    return dict(revision=revision, dataset=dataset, schema=schema, complete=True,
                rows=rows, count=len(result), rules=result)


def report(head, *bases):
    """Pair one snapshot with every best merge base."""
    if not 1 <= len(bases) <= 4:
        raise ValueError("expected one to four best merge bases")
    return dict(format=1, producer="sqlite", version=sqlite3.sqlite_version,
                complete=True, head=head, bases=list(bases))


def _epoch(text):
    if not isinstance(text, str) or not re.fullmatch(
            r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}"
            r"(?:Z|[+-](?:[01][0-9]|2[0-3]):[0-5][0-9])", text):
        return None
    try:
        return calendar.timegm(datetime.fromisoformat(text).utctimetuple())
    except (ValueError, OverflowError):
        return None


def freshness(revision, dataset, fields, partition, event, windows, clock, form, data, rows):
    """Keep the age of each declared partition separate, including closed partitions."""
    schema = _schema(revision, dataset, fields, data, rows)
    now = _epoch(clock)
    if (now is None or not 1 <= len(windows) <= 128 or partition == event
            or fields.get(partition) != "text" or fields.get(event) != "text"):
        raise ValueError("expected an observation time and two distinct text fields")
    key, stamp = list(fields).index(partition), list(fields).index(event)

    def events():
        for row in _records(data, form, fields, rows):
            if row[key] not in windows:
                raise ValueError("unexpected partition")
            yield row[key], _epoch(row[stamp])

    entries = []
    with _memory() as db:
        db.execute("CREATE TABLE events(part TEXT, event INTEGER)")
        db.executemany("INSERT INTO events VALUES (?,?)", events())
        groups = {name:(n, valid, latest) for name, n, valid, latest in db.execute(
            "SELECT part, count(*), count(event), max(event) FROM events GROUP BY part")}
    for name, (maximum, closed) in windows.items():
        _label(name)
        if type(closed) is not bool or type(maximum) is not int or not 0 <= maximum < 2**32:
            raise ValueError("expected maximum age in seconds and a closure flag")
        n, valid, latest = groups.get(name, (0, 0, None))
        entries.append(dict(name=name, rows=n, valid=valid, latest_s=latest,
                            maximum_s=maximum, closed=closed))
    return dict(revision=revision, dataset=dataset, schema=schema, complete=True, rows=rows,
                event=event, partition=partition, clock_s=now, count=len(entries), entries=entries)


def _simulation(seed, draws, percentile):
    if (type(seed) is not int or not 0 <= seed < 2**32
            or type(draws) is not int or not 1 <= draws <= 10000
            or type(percentile) is not int or not 1 <= percentile <= 99):
        raise ValueError("provide a seed, number of draws and comparison percentile")


def _nano(text):
    # Keep subtraction and abs exact within SQLite's signed 64-bit range.
    if not isinstance(text, str) or not re.fullmatch(r"-?[0-9]{1,10}(?:\.[0-9]{1,9})?", text):
        raise ValueError("use decimal text with up to nine fractional places")
    whole, _, fraction = text.lstrip("-").partition(".")
    scaled = int(whole + fraction.ljust(9, "0"))
    if scaled >= 2**62:
        raise ValueError("feature outside the supported range")
    return -scaled if text.startswith("-") else scaled


def _features(data, form, fields, rows):
    for key, *values in _records(data, form, fields, rows):
        if not key:
            raise ValueError("missing feature key")
        yield (key, *(None if x is None else _nano(x) for x in values))


def skew(revision, dataset, key, features, form, served, recomputed):
    """Compare two complete exports made under the same feature definitions."""
    if key in features or not 1 <= len(features) <= 127:
        raise ValueError("use one key and distinct feature names")
    fields = dict.fromkeys([key, *features], "text")
    entries, expressions, limits = [], [], []
    for i, (name, (unit, definition, tolerance)) in enumerate(features.items()):
        limit = _nano(tolerance)
        if limit < 0:
            raise ValueError("negative tolerance")
        entries.append(dict(name=name, unit=_label(unit), definition=_label(definition),
                            tolerance_nano=limit))
        limits.append(limit)
        expressions.append(f"count(*) FILTER (WHERE (s.c{i} IS NULL) != (r.c{i} IS NULL)"
                           f" OR abs(s.c{i} - r.c{i}) > ?)")
    with _memory() as db:
        columns = ",".join(f"c{i} INTEGER" for i in range(len(features)))
        values = ",".join("?" for _ in fields)
        for table, (data, rows) in (("served", served), ("recomputed", recomputed)):
            _schema(revision, dataset, fields, data, rows, minimum=0)
            db.execute(f"CREATE TABLE {table}(k TEXT PRIMARY KEY, {columns}) WITHOUT ROWID")
            try:
                db.executemany(f"INSERT INTO {table} VALUES ({values})",
                               _features(data, form, fields, rows))
            except sqlite3.IntegrityError as exc:
                raise ValueError("repeated feature key") from exc
        sql = ("SELECT count(*)," + ",".join(expressions)
               + " FROM served s JOIN recomputed r ON s.k = r.k")
        paired, *different = db.execute(sql, limits).fetchone()
    for entry, count in zip(entries, different):
        entry["different"] = count
    return dict(revision=revision, dataset=dataset, key=key, complete=True, paired=paired,
                served=served[1], recomputed=recomputed[1], count=len(entries), features=entries)
