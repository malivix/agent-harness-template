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

## How old is the latest event?

Yesterday’s events can be loaded again today. To detect that case, use
the time of each event and record the time the test observed the export.
Check partitions separately so that a new event in one region cannot
hide stale data in another.

```python
from tools.record_data_rows import freshness

def observe(revision):
    text, count = export_for(revision)
    fields = {"region": "text", "updated": "text"}
    windows = {"east": (3600, False), "west": (3600, closed_at(revision))}
    return freshness(revision, "items", fields, "region", "updated",
                     windows, clock_at(revision), "jsonl", text, count)

result = report(observe(head), *(observe(rev) for rev in bases))
Path("out/items.freshness.json").write_text(json.dumps(result))
```

Provide a trusted maximum age in seconds for each partition. Set the
second value to true only for a scheduled closure at the observation
time. Keep the same partition labels and limits across revisions.
Supply whole seconds and a time zone for all timestamps, such as
`2027-01-03T11:00:00Z` or `2027-01-03T12:00:00+01:00`.
Use an accurate clock. Clock errors affect the results.

Add `out/items.freshness.json` to the report step. The profile shows
the age in minutes even during a declared closure. A closure suspends
the usual limit. The limit includes the last allowed second. An empty
partition, an invalid time or a future event leaves that partition
open. An unknown partition, a missing clock or an incomplete export
prevents the comparison. The [example report](../../fixtures/measures/data_rows/data-freshness/cases.toml)
uses UTC seconds since 1970 for the clock and the latest event.

## Do the feature values match?

Save the numeric features served for a set of synthetic examples.
Recompute them for the same examples using the training code. Use
one unique text key per record and the same feature definitions and
units in both exports. For example, each export might start with
`id,weight` followed by a row such as `a,0.3`.

```python
from tools.record_data_rows import skew

def compare(revision):
    features = {"weight": ("kg", "v1", "0.0000001")}
    return skew(revision, "items", "id", features, "csv",
                served_for(revision), recomputed_for(revision))

result = report(compare(head), *(compare(rev) for rev in bases))
Path("out/items.skew.json").write_text(json.dumps(result))
```

Each export is a pair of text and expected row count. The feature
settings give the unit, definition version and absolute tolerance.
Use decimal strings with up to nine fractional places, including in
JSON Lines. The largest supported magnitude is 4611686018.427387903.
Keep the settings fixed across revisions. Add `out/items.skew.json`
to the report step. The [example report](../../fixtures/measures/data_rows/training-serving-skew/cases.toml)
expresses each tolerance in billionths of its unit.

The profile gives the fraction of paired records that differ per
feature. An exact tie at the tolerance counts as agreement. Two
missing values agree. A missing value and a number differ. Duplicate
or empty keys stop recording. Unpaired records stay open and are
counted separately on each side. With no pairs there is no fraction.
Each earlier sample has its own counts in `test_runs`, in the order
of the merge bases in the profile. Only a fully paired earlier sample
can establish a change.

## Did the distribution change?

Compare each numeric feature with a fixed synthetic reference. Use
the same decimal text format as for paired features. No key is
needed. Each export contains just the numeric columns and must be
complete, nonempty and free of missing values.

```python
from tools.record_samples import samples

def measure(revision):
    return samples(revision, "items", "winter", {"weight": "kg"}, "csv",
                   reference_export, export_for(revision),
                   bins={"weight": ["1", "5", "10"]},
                   seed=42, draws=500, percentile=95)

result = report(measure(head), *(measure(rev) for rev in bases))
Path("out/items.samples.json").write_text(json.dumps(result))
```

Provide the reference and current exports as pairs of text and row
count. Add `out/items.samples.json` to the report step. Use a new
reference name whenever you change the reference population or
feature definition. Keep the same reference for each revision in a
comparison. The recorder fingerprints the reference distribution for
each feature so the runner can reject mismatches across revisions.

- KS is the largest gap between the shares at or below any value.
  A gap of 0.1 means ten percentage points.
- W1 is the average distance between corresponding quantiles, in the
  feature's unit. A uniform increase of two kilograms gives a W1 of two.

The [two distances](../../fixtures/measures/data_rows/distribution-distance/cases.toml)
remain visible without a threshold. For a weekly comparison, record
one scheduled reading per week. The profile shows the mean, change
from the mean and standard deviation of the most recent 20 exact
scheduled readings under the same name and unit. It does not fill in
missing weeks. The runner keeps both distances for up to 128 features.
It shortens long labels to a digest in the local history only. If fewer
than 20 readings remain in the history window, it shows the current
value without the comparison.

### Compare shares in fixed bins

Omit the last four keyword arguments for distances alone. To measure
[stability](../../fixtures/measures/data_rows/population-stability-index/cases.toml),
choose fixed cut points from the reference, an integer percentile
from 1 to 99, a seed and a draw count. The numbers above are examples.
Choose between 1 and 127 increasing cut points per selected feature.
The value at a cut point goes into the higher bin.

The recorder pools the two samples and randomly splits them back
into groups of the original sizes. Each draw uses every observation
once. This comparison assumes the observations are interchangeable
when there is no shift. It can mislead for correlated measurements.
The runner adds half an observation per bin to each group, converts
the counts to shares and sums `(p - q) ln(p / q)` over the bins.
Only a result above the simulated percentile crosses the limit.
Small samples can have large scores by chance.

Keep the settings and Python version fixed for repeatable results.
Use up to 10,000 draws. For each feature the draw count times the sum
of the smaller sample size and the bin count must fit within five
million. The trusted test records aggregate counts for the observed
and selected simulated splits. The runner checks the totals and
reconstructs both scores. It relies on the test for the random draws.

## Do the probabilities match the outcomes?

Use the [calibration recorder](../../tools/record_calibration.py) on
saved predictions for a binary outcome. Each row has a probability
as decimal text between zero and one and an observed integer zero or
one. Use a fixed model label and the same column names across revisions.

```python
from tools.record_calibration import calibration

def observe(revision):
    text, count = predictions_for(revision)
    return calibration(revision, "items", "rank", "p", "y", "csv",
                       text, count, bins=10, seed=7, draws=200, percentile=95)

result = report(observe(head), *(observe(rev) for rev in bases))
Path("out/items.calibration.json").write_text(json.dumps(result))
```

Add `out/items.calibration.json` to the report step. The recorder sorts
probabilities into groups of roughly equal size. It assigns ties to
the bin containing their middle rank so that sorting by outcome cannot
change the result. Some bins can stay empty. Choose at most 128 bins
and no more bins than predictions. The draw count times the number of
predictions must fit within five million.

- Expected calibration error (ECE) averages each bin's absolute gap
  between mean prediction and observed frequency, weighted by bin size.
  Predicting 90% every time and observing 60% gives an error of 0.30.
- The Brier score averages the squared error of each prediction.
- The simulated mean ECE shows how much error to expect by chance.
  The recorder draws independent binary outcomes using the original
  probabilities, retaining the bin assignments and sample size.

Only the observed ECE is compared with the selected simulation
percentile by default. A tie stays within the limit. The comparison
depends on the binning choice and assumes independent outcomes.
The [aggregate report](../../fixtures/measures/data_rows/calibration-error/cases.toml)
uses summed errors in billionths to compare the values before rounding.

## How far apart are group results?

Choose public group labels, a binary success measure and a minimum
group size before collecting either revision. For example, give
`tools.record_groups.slices` one row per eligible trial, with a region
and a hit recorded as 0 or 1. Keep eligibility and the meaning of
success the same on both sides.

```python
from tools.record_groups import slices

def collect(revision):
    text, count = export_for(revision)
    return slices(revision, "items", "recall", "region", "hit",
                  ["east", "west"], 5, "csv", text, count)

result = report(collect(head), *(collect(rev) for rev in bases))
Path("out/items.slices.json").write_text(json.dumps(result))
```

Add the file to the report step. The example uses five as the owner's
disclosure floor. A smaller or absent group has no published counts.
The [report](../../fixtures/measures/data_rows/worst-slice-gap/cases.toml)
shows the largest difference only when all current groups are visible.
Each group has its own success rate and 95% Wilson interval. A decline
is counted only when its upper end is below the lower end for the same
group in every earlier snapshot. Overlap leaves the direction uncertain.
A project limit on this check applies to the gap alone. The comparison
assumes independent trials and cannot explain the cause of a difference.

## Which limits does a synthetic export meet?

Choose the grouping columns, a separate categorical column and all
three limits before measuring. Use only synthetic text values. The CSV
header lists the grouping columns in the supplied order, then the
category. Empty or missing fields stop the scan.

```python
from tools.record_groups import privacy

def collect(revision):
    text, count = export_for(revision)
    return privacy(revision, "items", ["postcode", "year"], "kind",
                   "csv", text, count, minimum_k=20, minimum_l=2,
                   maximum_t="0.5")

result = report(collect(head), *(collect(rev) for rev in bases))
Path("out/items.privacy.json").write_text(json.dumps(result))
```

Add the file to the report step. The [example limits](../../fixtures/measures/data_rows/k-anonymity/cases.toml)
apply only to this example. The report keeps three separate values.

- **k** counts rows in the smallest group, including repeats.
- **l** counts distinct categories in the least diverse group.
- **t** is the largest total variation distance between one group's
  category shares and the overall shares. Categories have no ordering.

The recorder exports no group keys or category values. The runner
checks each limit before rounding. Meeting all three limits says
nothing about other columns or what someone knows from outside data.

## Do the training and test exports overlap?

For the Python training check, supply two immutable synthetic exports
for each revision. Use the same typed columns. CSV column order can
vary. Each pair below contains export text and its expected row count.

```python
from tools.record_split import split

def collect(revision):
    training, testing = samples_for(revision)
    fields = {"sku": "text", "stock": "integer"}
    return split(revision, "items", fields, "csv", training, testing)

result = report(collect(head), *(collect(rev) for rev in bases))
Path("out/items.split.json").write_text(json.dumps(result))
```

Add the file to the data report step. The recorder counts distinct
complete rows present on both sides. A repeat within training alone
does not count. Missing values or an empty partition leave the question
open. The report retains the two sizes, shared count and schema digest.
It contains no records or row fingerprints.

Any overlap is one finding per dataset. Earlier overlap in the same
dataset makes the finding old even if the exact rows changed. A clear
result covers only the supplied columns and records. It cannot rule
out related examples, near duplicates or fitting before the split.
