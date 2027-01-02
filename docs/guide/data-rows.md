# Are the records ready for a new constraint?

Check a local CSV or JSON Lines export before adding a constraint.
Use a trusted test to collect one immutable snapshot for each revision.
Choose a public label for the dataset, columns and rules. Keep the raw
files and any identifying values out of the report.

## Record the counts

This example uses the [Python recorder](../../tools/record_data_rows.py).
Supply the exact commit and each best merge base. For each revision
provide the export text and its expected row count from the completed
export job. Check that the job covered the intended population.
Counting lines in a partial download cannot establish completeness.

```python
import json
from pathlib import Path
from tools.record_data_rows import report, snapshot

fields = {"price": "integer", "code": "text", "zone": "text", "city": "text"}
rules = {
    "floor": ("price", {"minimum": 0}),
    "needed": ("code", "required"),
    "visible": ("code", "nonempty"),
    "mapping": ("city", {"depends_on": "zone"}),
}

def collect(revision):
    text, count = export_for(revision)
    return snapshot(revision, "items", fields, rules, "csv", text, count)

result = report(collect(head), *(collect(rev) for rev in bases))
Path("out/items.data-rows.json").write_text(json.dumps(result))
```

CSV starts with the field names in schema order. Use `\N` for a missing
value. For `jsonl`, supply one object per line with every field present
and use `null` for a missing value. Use signed 64-bit integers or text.
Choose labels of up to 128 letters, digits or underscores in ASCII.
The recorder accepts up to 128 fields and 128 rules, a million rows
and 8 MiB of UTF-8 input per snapshot. A missing field, a wrong type
or a row count mismatch stops recording. Let that stop the test too.

## Read the results

Run the trusted test and the report step together with `measures`.
Use a report-only step with program `harness`, arguments
`["adapter", "data_rows"]`, parser `facts` and
`reports = ["out/items.data-rows.json"]`. Select the steps explicitly,
for example `harness verify export check-data measures` for steps
named `export` and `check-data`. Keep them out of ordinary verification.
A different trusted producer can write the same
[aggregate format](../../fixtures/measures/data_rows/broken-data-rules/cases.toml).
Use a stable schema digest, the same rules for all revisions and
`complete` only for a complete scan. The runner never opens the export.

- Each rule has a broken count and total row count in `test_runs`.
  A failed rule is new if it passed at every base. Both `minimum` and
  `maximum` include the boundary. They ignore missing values.
- `required` counts missing values. `nonempty` counts empty strings.
  A blank string can be present and still fail the second rule.
  The fraction of filled required cells covers completeness only.
  It cannot establish compliance with a whole data quality standard.
- `depends_on` checks whether each key has a single value. For example,
  if one zone has cities A, B and B, removing one record would make
  that group consistent. The profile shows the smallest removal count
  divided by total rows. No records are changed. A missing key or
  value leaves that dependency open.

An empty export, different schema, incomplete history or changed rule
cannot establish a clean comparison. An undeclared question stays open.
