# Did the test delete every copy?

An application can remove a record from its primary table and leave a
copy in a search index. Use the same public creation and deletion
operations as an ordinary test, backed entirely by disposable stores.
Never use a real account, production data or a live database.

## List the stores

In `harness/declared.toml`, give each test store a public label.

```toml
[[erasure_store]]
name = "primary"

[[erasure_store]]
name = "index"
```

Include every store in the change or any best merge base. If a separate
store must retain a record, use a short reason such as
`retain = "receipt"` in its entry. Only the same reason for the same
store in the change and every base allows retention. An exception
covers the entire named store. Use a separate fixture for records
subject to different requirements.

## Try a local example

The [recorder](../../tools/record_erasure.py) opens fresh SQLite
databases in memory and closes them after each run. Each has a table
`copies(id, payload)`. Leave row zero in place as an independent control.
The example deliberately forgets the entry in the second store.

```python
import hashlib
import json
from pathlib import Path
from record_erasure import record


def create(stores, marker):
    digest = hashlib.sha256(marker.encode()).digest()
    for name, value in [("primary", marker), ("index", digest)]:
        with stores[name] as db:
            db.execute("INSERT INTO copies VALUES (1, ?)", (value,))
    return True


def erase(stores):
    with stores["primary"] as db:
        db.execute("DELETE FROM copies WHERE id = 1")
    return True


def check(revision):
    run = record(revision, ["primary", "index"], create, erase)
    report = dict(format=1, producer="example", version="1", complete=True,
                  head=run, bases=[])
    Path("out").mkdir(exist_ok=True)
    Path("out/test.erasure.json").write_text(json.dumps(report))
```

Pass the full revision ID. Use trusted callbacks that finish all work
and confirm success only after committing. Use a report-only step with
program `harness`, arguments `["adapter", "service_rig"]`, parser `facts`
and `reports = ["out/test.erasure.json"]`. Include the measures step.
See the [examples](../../fixtures/measures/service_rig/erasure-completeness/cases.toml).

## Read the result

The profile names the index and shows the number of matching rows.
The report leaves out the marker and its digest. The recorder looks
for the original bytes and SHA-256 in binary, uppercase or lowercase
hexadecimal. Other transformations and unlisted stores are outside
the test. Each run supports up to 64 stores and reads up to 10,000
rows per store, including the control.

A store with no match before deletion cannot demonstrate successful
removal. A copy that first appears during deletion is still a finding.
An unread store, a missing control, incomplete history or unfinished
work leaves a gap. A confirmed leftover in a different store stays visible.
The runner reads the local report and never deletes any records.
