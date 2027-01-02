"""Measure synthetic groups locally. Only aggregate observations leave memory."""
from fractions import Fraction

from tools.record_data_rows import _label, _memory, _nano, _records, _schema


def _positive(value):
    return type(value) is int and 1 <= value <= 1_000_000


def privacy(revision, dataset, keys, category, form, data, rows, *,
            minimum_k, minimum_l, maximum_t):
    """Return minima and maximum categorical total variation across groups."""
    limit = _nano(maximum_t)
    if (not _positive(minimum_k) or not _positive(minimum_l)
            or not 0 <= limit <= 1_000_000_000
            or not isinstance(keys, (list, tuple)) or not 1 <= len(keys) <= 127):
        raise ValueError("invalid limits or grouping columns")
    fields = dict.fromkeys([*keys, category], "text")
    _schema(revision, dataset, fields, data, rows)
    if len(fields) != len(keys) + 1:
        raise ValueError("fields must be distinct")

    def values():
        for row in _records(data, form, fields, rows):
            if not all(row):
                raise ValueError("incomplete group or category")
            yield row

    # Sum only positive differences. This avoids enumerating absent categories.
    names = ",".join(f"x{i}" for i in range(len(keys)))
    sql = f"""WITH cells AS (
                SELECT {names}, y, count(*) AS c FROM sample GROUP BY {names}, y
              ), totals AS (
                SELECT *, sum(c) OVER (PARTITION BY {names}) AS n,
                          sum(c) OVER (PARTITION BY y) AS g FROM cells
              )
              SELECT n, count(*), sum(max(0, c*? - n*g)) FROM totals GROUP BY {names}"""
    k = diversity = rows
    distance = Fraction(0)
    groups = 0
    with _memory() as db:
        db.execute(f"CREATE TABLE sample({names},y)")
        params = ",".join("?" for _ in fields)
        db.executemany(f"INSERT INTO sample VALUES ({params})", values())
        for size, distinct, positive in db.execute(sql, (rows,)):
            groups += 1
            k = min(k, size)
            diversity = min(diversity, distinct)
            distance = max(distance, Fraction(positive, size * rows))
    return dict(revision=revision, dataset=dataset, complete=True, keys=sorted(keys),
                category=category, minimum_k=minimum_k, minimum_l=minimum_l,
                maximum_t_nano=limit, rows=rows, groups=groups, k=k, l=diversity,
                t=[distance.numerator, distance.denominator])


def slices(revision, dataset, metric, partition, outcome, groups, minimum, form, data, rows):
    """Publish counts only at or above the declared disclosure floor."""
    fields = {partition: "text", outcome: "integer"}
    _schema(revision, dataset, fields, data, rows)
    _label(metric)
    if (partition == outcome or not _positive(minimum)
            or not isinstance(groups, (list, tuple)) or not 2 <= len(groups) <= 128):
        raise ValueError("expected a floor, distinct fields and group labels")
    declared = {_label(name) for name in groups}
    if len(declared) != len(groups):
        raise ValueError("repeated group")

    def values():
        for group, hit in _records(data, form, fields, rows):
            if group not in declared or hit not in (0, 1):
                raise ValueError("unexpected group or outcome")
            yield group, hit

    with _memory() as db:
        db.execute("CREATE TABLE sample(g, hit)")
        db.executemany("INSERT INTO sample VALUES (?, ?)", values())
        sql = "SELECT g, sum(hit), count(*) FROM sample GROUP BY g HAVING count(*) >= ?"
        visible = {g: [n, d] for g, n, d in db.execute(sql, (minimum,))}
    entries = [dict(name=g, counts=visible.get(g)) for g in sorted(declared)]
    return dict(revision=revision, dataset=dataset, metric=metric, partition=partition,
                outcome=outcome, complete=True, minimum=minimum, count=len(entries),
                groups=entries)
