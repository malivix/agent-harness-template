"""Summarize two bounded synthetic numeric exports without writing their rows."""
from bisect import bisect_right
from contextlib import closing
import hashlib
import math
import random
import sqlite3

from tools.record_data_rows import _label, _nano, _records, _schema


def _index(a, b):
    # A half observation in each bin keeps both logarithms finite.
    n, m = sum(a) + len(a)/2, sum(b) + len(b)/2
    terms = []
    for left, right in zip(a, b):
        p, q = (left + 0.5)/n, (right + 0.5)/m
        terms.append((p - q)*math.log(p/q))
    return math.fsum(terms)


def _boundary(a, b, seed, draws, percentile):
    # Under the null, assigning either group its original size is exchangeable.
    n, m = sum(a), sum(b)
    if draws * (min(n, m) + len(a)) > 5_000_000:
        raise ValueError("simulation exceeds the work limit")
    pool = [x+y for x, y in zip(a, b)]
    labels = [i for i, size in enumerate(pool) for _ in range(size)]
    rng = random.Random(seed)
    scores = []
    for _ in range(draws):
        small = [0]*len(pool)
        for label in rng.sample(labels, min(n, m)):
            small[label] += 1
        large = [x-y for x, y in zip(pool, small)]
        left, right = (small, large) if n <= m else (large, small)
        scores.append((_index(left, right), left))
    return sorted(scores)[(percentile*draws - 1)//100][1]


def _bins(edges, a, b, seed, draws, percentile):
    if (type(seed) is not int or not 0 <= seed < 2**32
            or type(draws) is not int or not 1 <= draws <= 10000
            or type(percentile) is not int or not 1 <= percentile <= 99):
        raise ValueError("provide a seed, number of draws and comparison percentile")
    return dict(scheme=hashlib.sha256(str(edges).encode()).hexdigest(),
                reference=a, current=b, seed=seed, draws=draws, percentile=percentile,
                boundary=_boundary(a, b, seed, draws, percentile))


def _feature(db, i, name, unit, n, m, bins, settings):
    edges = []
    if name in bins:
        cuts = bins[name]
        if not isinstance(cuts, (list, tuple)) or not 1 <= len(cuts) <= 127:
            raise ValueError("expected one to 127 reference cut points")
        edges = [_nano(x) for x in cuts]
        if sorted(set(edges)) != edges:
            raise ValueError("use strictly increasing reference cut points")
    a, b = [0]*(len(edges)+1), [0]*(len(edges)+1)
    signature = hashlib.sha256()
    previous = gap = largest = area = 0
    # Integers keep both empirical CDFs exact through ties and unequal sizes.
    query = (f"SELECT c{i},count(*)-sum(side),sum(side) FROM observations "
             f"GROUP BY c{i} ORDER BY c{i}")
    for value, left, right in db.execute(query):
        if left:
            signature.update(f"{value},{left}\n".encode())
        index = bisect_right(edges, value)
        a[index] += left
        b[index] += right
        area += abs(gap)*(value-previous)
        previous = value
        gap += left*m - right*n
        largest = max(largest, abs(gap))
    return dict(name=name, unit=unit, signature=signature.hexdigest(),
                ks=largest/(n*m), w1=area/(n*m*10**9),
                bins=_bins(edges, a, b, *settings) if edges else None)


def samples(revision, dataset, reference, units, form, baseline, current, *,
            bins=None, seed=None, draws=None, percentile=None):
    """Use a fixed reference export and optional stable reference cut points."""
    _label(reference)
    for unit in units.values():
        _label(unit)
    bins = {} if bins is None else bins
    if not isinstance(bins, dict) or not bins.keys() <= units.keys():
        raise ValueError("unknown feature for binning")
    fields = dict.fromkeys(units, "text")
    with closing(sqlite3.connect(":memory:")) as db:
        db.execute("PRAGMA temp_store=MEMORY")
        columns = ",".join(f"c{i} INTEGER" for i in range(len(fields)))
        values = ",".join("?" for _ in fields)
        for side, (data, count) in enumerate((baseline, current)):
            _schema(revision, dataset, fields, data, count)
            if side == 0:
                db.execute(f"CREATE TABLE observations(side INTEGER,{columns})")
            rows = _records(data, form, fields, count)
            db.executemany(f"INSERT INTO observations VALUES (?,{values})",
                           ((side, *map(_nano, row)) for row in rows))
        n, m = baseline[1], current[1]
        settings = seed, draws, percentile
        features = [_feature(db, i, key, unit, n, m, bins, settings)
                    for i, (key, unit) in enumerate(units.items())]
    return dict(revision=revision, dataset=dataset, reference=reference, complete=True,
                n=n, m=m, count=len(features), features=features)
