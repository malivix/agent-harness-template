# Read PostgreSQL plans

One query can take longer because it visits more pages as a table grows.
A poor estimate of how many rows match can also explain a slow plan.

Run a trusted test in a disposable local PostgreSQL database. Use synthetic
rows. Load the data, run `VACUUM ANALYZE`, then run each declared read twice
on one connection with `EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON)`. This executes
the query. Use only your own fixed test queries. Keep the two JSON objects
inside the returned arrays in execution order. Use the same cache setup and
server settings for each comparison. Check that the second run is warm.

Use a report-only step with program `harness`, arguments
`["adapter", "database_rig"]`, parser `facts` and
`reports = ["out/orders.pg-plans.json"]`. Include the measures step.
Keep the test and adapter out of ordinary verification. The adapter reads
the report locally. It never starts a server or copies query expressions
into the profile. Plans may contain literals, so keep the input private.

## Build one report

The [worked example](../../fixtures/measures/database_rig/pages-per-row/cases.toml)
uses short plans and placeholder revisions. Replace them with actual records.

- Set `format` to 1, `producer` to `postgresql` and `version` to the server
  version. Include `head` and a list of `bases`. Set `complete` only after
  verifying the whole run and its cleanup.
- Each snapshot needs its full `revision`, `complete`, `count` of declared
  queries, numeric `seed`, `conditions` label and `entries`. Use a stable label
  for the machine, workload, cache policy, fixture and server settings.
- Give each query a stable `name`, source `path`, positive `line`,
  `background` and `aggregate` flags and a list of `samples`. Use letters,
  digits and underscores for names and labels. Set `production_size` only
  when a synthetic sample matches the intended production scale. For a
  historical comparison supply `prior_errors`, one list of up to 20
  earlier ratios per measured node in parent-first order. Match each node
  to the same operator, query and workload in earlier plans. Supply an
  empty list for a node without matching history.
- Each sample records the loaded row count in `size`, the `analyzed` and
  `warm` flags and both plan objects in `runs`. Keep timing in milliseconds.
  A partial run, a changed root operator between repetitions or a different
  result count leaves the comparison open.

## Read the results

**Growth in CI.** Supply two increasing sizes for the same operation at
the head and each best merge base. Add the root's shared hits and reads,
divide by the number of returned rows (at least one for division), then
subtract the smaller workload's rate from the larger one's. A higher
increase than at every base deserves a look. A declared aggregate with
an aggregate root at both sizes is exempt. Layout and caching affect this
estimate.

**Row estimates.** On the larger sample, divide the greater of estimated
and actual rows by the smaller at each executed node with at least one
observed row. PostgreSQL gives rows per loop. An estimate of one and
5,000 observed rows gives 5,000 even if the node ran four times.
With 20 earlier ratios the profile also gives the change from their mean.
The value has no calibrated alarm.

**Time.** Read execution time from the second run at the declared scale.
Planning time is separate. Investigate interactive reads above 50 ms and
look for a faster query above 100 ms. The background guideline is one
second. Different hardware or data may give a different answer.

The estimate and time rows belong to the optional scheduled tier. A single
size is enough for those rows and `bases` may be empty.
