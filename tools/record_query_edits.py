"""Run trusted, local tests against one changed SQLite SELECT at a time."""
from collections import Counter
from contextlib import closing
from dataclasses import dataclass
import hashlib
import re
import sqlite3


@dataclass(frozen=True)
class Query:
    path: str
    line: int
    sql: str
    tests: tuple
    order_independent: bool = False


@dataclass(frozen=True)
class Edit:
    operator: str
    site: int
    sql: str


# Preserve offsets and leave strings, quoted names and comments untouched.
_QUOTED = re.compile(
    r"""'(?:''|[^'])*'|"(?:""|[^"])*"|""" +
    r"\x60[^\x60]*\x60|\[[^\]]*\]|--[^\n]*|/\*.*?(?:\*/|\Z)", re.DOTALL)
_OPERATORS = {
    "join": (r"\bLEFT\s+(?:OUTER\s+)?JOIN\b", "INNER JOIN"),
    "null": (r"\bIS\s+(?:NOT\s+)?NULL\b",
             lambda m: "IS NULL" if len(m[0].split()) == 3 else "IS NOT NULL"),
    "limit": (r"\bLIMIT\s+([0-9]{1,18})(?=\s*(?:$|;|\bOFFSET\b))",
              lambda m: "LIMIT " + str(int(m[1]) - 1 if int(m[1]) else 1)),
    "group": (r"\bGROUP\s+BY\s+\w+(?:\s*,\s*\w+)*(?=\s*(?:$|;|\b(?:HAVING|ORDER|LIMIT)\b))", ""),
    "order": (r"\bORDER\s+BY\s+\w+(?:\s+(?:ASC|DESC))?(?=\s*(?:$|;|\bLIMIT\b))", ""),
}


def _mask(sql):
    return _QUOTED.sub(lambda match: "#" * len(match[0]), sql)


def edits(sql):
    masked = _mask(sql)
    if not re.match(r"(?ai)^\s*SELECT\b", masked):
        return []
    result = []
    for operator, (pattern, replacement) in _OPERATORS.items():
        for match in re.finditer(pattern, masked, re.IGNORECASE | re.ASCII):
            text = replacement(match) if callable(replacement) else replacement
            changed = sql[:match.start()] + text + sql[match.end():]
            result.append(Edit(operator, match.start() + 1, changed))
    return result


class _Invalid(Exception):
    """The changed statement itself could not execute."""


def _attempt(setup, test, source, replacement):
    with closing(sqlite3.connect(":memory:", cached_statements=0)) as db:
        setup(db)
        if db.in_transaction:
            raise ValueError("commit the synthetic test data before running a check")
        db.execute("PRAGMA query_only=ON")
        seen = []

        def run(sql, bindings=()):
            if not re.match(r"(?ai)^\s*SELECT\b", sql):
                raise ValueError("use a literal SELECT")
            target = sql == source
            try:
                rows = db.execute(replacement if target else sql, bindings).fetchall()
            except sqlite3.OperationalError as error:
                if target and replacement != source:
                    raise _Invalid from error
                raise
            if target:
                # SQLite returns distinct storage classes that Python can compare equal.
                seen.append(tuple(
                    tuple((type(value), value.hex() if type(value) is float else value)
                          for value in row)
                    for row in rows
                ))
            return rows

        passed = test(run)
        if type(passed) is not bool:
            raise ValueError("the test must return its Boolean assertion result")
        return passed, seen


def _observe(query, change, reached, setup):
    result = dict(operator=change.operator, site=change.site, reached=len(reached), rerun=0)
    if not reached:
        return dict(result, outcome="unreached")
    caught = False
    equivalent = (query.order_independent and change.operator == "order" and
                  not re.search(r"(?i)\b(?:LIMIT|OFFSET)\b", _mask(query.sql)))
    invalid = False
    for test, baseline in reached:
        result["rerun"] += 1
        try:
            passed, seen = _attempt(setup, test, query.sql, change.sql)
        except _Invalid:
            invalid = True
            continue
        if not seen:
            raise ValueError("test stopped reaching the target")
        if not passed:
            if seen == baseline or _attempt(setup, test, query.sql, change.sql) != (False, seen):
                raise ValueError("the test did not reproducibly detect a changed result")
            caught = True
        if equivalent:
            equivalent = list(map(Counter, seen)) == list(map(Counter, baseline))
    if invalid:
        return dict(result, outcome="invalid")
    if caught:
        return dict(result, outcome="caught")
    return dict(result, outcome="equivalent" if equivalent else "survived")


def _trial(query, setup):
    changes = edits(query.sql)
    if not changes:
        return []
    reached = []
    for test in query.tests:
        passed, seen = _attempt(setup, test, query.sql, query.sql)
        if not passed:
            raise ValueError("the unmodified query must pass")
        if seen:
            reached.append((test, seen))
    results = [_observe(query, change, reached, setup) for change in changes]
    for test, baseline in reached:
        if _attempt(setup, test, query.sql, query.sql) != (True, baseline):
            raise ValueError("the unmodified test changed during the experiment")
    return results


def record(head, bases, inventory, setup):
    """Match stable query names and text identities. Do not retain SQL or rows."""
    if not 1 <= len(bases) <= 4 or len(set(bases)) != len(bases):
        raise ValueError("provide each merge base once")
    old = set()

    def snapshot(revision, current):
        if not re.fullmatch(r"(?:[a-f0-9]{40}|[a-f0-9]{64})", revision):
            raise ValueError("provide a full revision")
        items = []
        for name, query in sorted(inventory(revision).items()):
            if not re.fullmatch("[a-zA-Z0-9_]{1,128}", name):
                raise ValueError("use a stable query name")
            identity = hashlib.sha256(query.sql.encode()).hexdigest()
            trials = []
            if not current:
                old.add((name, identity))
            elif (name, identity) not in old:
                trials = _trial(query, setup)
            items.append(dict(name=name, path=query.path, line=query.line, identity=identity,
                              edits=trials, count=len(trials)))
        return dict(revision=revision, complete=True, count=len(items), queries=items)

    previous = [snapshot(revision, False) for revision in bases]
    return dict(format=1, producer="sqlite", version=sqlite3.sqlite_version, complete=True,
                head=snapshot(head, True), bases=previous)
