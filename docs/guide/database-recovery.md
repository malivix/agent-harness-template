# Do all copies catch up, and can you restore one?

Use disposable stores and synthetic rows. Run the tests outside the
runner in a trusted fixture. Keep the roster, backup inventory and
limits independent of the change under test. The runner reads a report
for the current revision. It cannot tell if a producer left a store out.

## Time the last replica

Use [replicas](../../tools/record_recovery.py) with a mapping from each
unique replica label to a read function. Pass a new integer marker for
each write. Each read must check that marker in a fresh view and return
a boolean. The marker must be absent everywhere before the write and
remain visible once applied. The commit callback must return as soon as
the primary acknowledges the write. Timing starts at that return.

Record each read's start, end and result on the same monotonic clock.
Round milliseconds down except for the end of the first successful
read, which rounds up. Stop each replica's list there. If any replica
fails to confirm within the poll budget, the test is incomplete.

For each marker, the latest start of an unsuccessful read gives a lower
bound, or zero when every first read succeeds. The latest confirmation
gives the upper bound. If a copy was still behind at 15 ms and caught
up by 26 ms, a 20 ms target is uncertain. The profile shows maximum
confirmation time and both bounds. With at least 299 distinct writes it
also gives the nearest-rank 99th percentile of each bound.

## Restore a backup

Use [manifest and restore](../../tools/record_recovery.py) for ordinary
SQLite fixture tables. Give every row a unique `id` and an integer
`stamp_ms` on the same timeline as captures and the incident. At backup
time save a separate manifest of table names, counts, latest record
times and SHA-256 checksums of the schema and ordered rows. Keep this
manifest independent of the copy you later open.

Pass a list of `Backup` objects. Each includes its capture time, manifest
and a function that opens a completed test copy. The recorder opens
the newest copy at or before the incident and restores it into a fresh
in-memory database. It times the work through integrity and content
checks. A missing, extra or changed table withholds both times. With a
match, compare the elapsed time and age of the newest restored row
against separate limits. Later writes to the original store are outside
the backup. Without a timestamped row the age is unknown.

## Read the results

Use a report-only step with program `harness`, arguments
`["adapter", "database_rig"]`, parser `facts` and the relevant files in
`reports`. Include the measures step in the extended run. See the example
[replica report](../../fixtures/measures/database_rig/replication-lag/cases.toml)
and [restore report](../../fixtures/measures/database_rig/restore-drill/cases.toml).
Use the actual revision and declare all limits in milliseconds. Failed
or interrupted tests must never claim completion. Both checks are
optional and start at weak confidence. Ordinary verification runs
neither test.
