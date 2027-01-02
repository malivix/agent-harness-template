"""Count distinct complete rows present on both sides of a synthetic split."""
import csv
import io

from tools.record_data_rows import _memory, _records, _schema


def _partition(fields, form, data, count):
    ordered = fields
    if form == "csv":
        header = next(csv.reader(io.StringIO(data, newline=""), strict=True), [])
        if len(header) != len(fields) or set(header) != fields.keys():
            raise ValueError("incompatible columns")
        ordered = {name: fields[name] for name in header}
    indexes = [list(ordered).index(k) for k in sorted(fields)]
    for row in _records(data, form, ordered, count):
        if None in row:
            raise ValueError("incomplete sample row")
        yield tuple(row[i] for i in indexes)


def split(revision, dataset, fields, form, training, testing):
    """The training and test exports each supply (text, expected number of rows)."""
    schema = _schema(revision, dataset, fields, *training)
    _schema(revision, dataset, fields, *testing)
    names = ",".join(f"c{i}" for i in range(len(fields)))
    params = ",".join("?" for _ in fields)
    with _memory() as db:
        for table, sample in (("train", training), ("test", testing)):
            db.execute(f"CREATE TABLE {table}({names})")
            db.executemany(f"INSERT INTO {table} VALUES ({params})",
                           _partition(fields, form, *sample))
        sql = "SELECT count(*) FROM (SELECT * FROM train INTERSECT SELECT * FROM test)"
        shared = db.execute(sql).fetchone()[0]
    return dict(revision=revision, dataset=dataset, complete=True, schema=schema,
                training=training[1], testing=testing[1], shared=shared)
