"""Private in-memory SQLite fixture. No external connection or user records."""
from contextlib import ExitStack, closing
from hashlib import sha256
from sqlite3 import Error, connect
from types import MappingProxyType
from uuid import uuid4


def _scan(db, patterns, sentinel):
    try:
        if db.in_transaction:
            return None, False
        count = 0
        control = False
        rows = db.execute("SELECT id, CAST(payload AS BLOB) FROM copies")
        for position, (key, payload) in enumerate(rows):
            if position >= 10000 or not isinstance(payload, bytes):
                return None, False
            if key == 0:
                control = payload == sentinel
            if any(pattern in payload for pattern in patterns):
                count += 1
        return count, control
    except Error:
        return None, False


def record(revision, names, create, erase):
    """Use trusted, synchronous test operations. Each must confirm its commit."""
    labels = tuple(names)
    if not 1 <= len(labels) <= 64 or len(set(labels)) != len(labels):
        raise ValueError("use one to 64 distinct local stores")
    marker = "synthetic_" + uuid4().hex
    sentinel = uuid4().bytes
    digest = sha256(marker.encode())
    patterns = (marker.encode(), digest.digest(), digest.hexdigest().encode(),
                digest.hexdigest().upper().encode())

    with ExitStack() as stack:
        stores = {}
        for name in labels:
            db = stack.enter_context(closing(connect(":memory:")))
            with db:
                db.execute("CREATE TABLE copies(id INTEGER PRIMARY KEY, payload BLOB NOT NULL)")
                db.execute("INSERT INTO copies VALUES (0,?)", (sentinel,))
            stores[name] = db
        local = MappingProxyType(stores)
        if create(local, marker) is not True:
            raise ValueError("creation did not complete")
        before = {name: _scan(db, patterns, sentinel) for name, db in stores.items()}
        if erase(local) is not True:
            raise ValueError("deletion did not complete")
        observations = []
        for name, db in stores.items():
            first, intact = before[name]
            last, remaining = _scan(db, patterns, sentinel)
            observations.append(dict(name=name, before=first, after=last,
                                     control=intact and remaining))
    return dict(revision=revision, created=True, erased=True,
                count=len(observations), stores=observations)
