# What changed in recorded operations?

Use a trusted local test to write a complete observation for the
current revision and each best merge base. Run the test and a
report-only step alongside `measures`. Set the report step's program
to `harness`, its arguments to `["adapter", "operations"]` and its
parser to `facts`. List the generated paths in `reports`. Select the
steps explicitly, for example `harness verify record read-operations measures`.
Keep these steps out of ordinary verification. The reader works offline.

Use the actual Git revisions in the [example format](../../fixtures/measures/operations/consumer-lag-slope/cases.toml).
Supply one matching report for the question. Include the producer and
its version. Mark each window and the entire report complete only after
checking every sample. Missing observations or an unmatched revision
leave the comparison open.

## Are more messages being set aside?

Write a [handler report](../../fixtures/measures/operations/dead-letter-share/cases.toml)
ending in `.letters.json`. Use the same public service label and window
length on both revisions. Put the handler version and count together
in each pair. The two versions in one observation must agree.
Use letters, digits and underscores for these labels.

```json
{"received":["v2",1000],"aside":["v2",50],"reset":false}
```

These are interval totals. Fifty of a thousand messages went to the
dead-letter queue. The report shows a 5% share and a 95% Wilson
interval. Compare the lower end with the upper end for each earlier
version. An increase with overlapping intervals stays uncertain.
Do not pool versions or count retries as new messages. A reset or
zero received messages leaves the share unknown.

## Did a cache miss more often?

Write a [cache report](../../fixtures/measures/operations/cache-hit-ratio/cases.toml)
ending in `.cache.json`. Give the start offset, end offset and count
for each counter. Both must cover the entire window in milliseconds.

```json
{"phase":"warm","hits":[0,1000,90],"misses":[0,1000,10],"reset":false}
```

Here 90 of 100 requests hit the cache. Use `cold` for start-up and
`warm` for normal operation. Compare the same phase and duration
across revisions. When twenty matched readings exist, the report
includes the earlier mean and the change. There is no default target.
A counter reset or a window with no requests leaves the ratio unknown.

## How long does it take to ship and restore a change?

Use one [deployment report](../../fixtures/measures/operations/lead-time-frequency/cases.toml)
ending in `.releases.json` for one service. Give the same window length
on each side in whole milliseconds, divisible by 1000. All the offsets
inside the observation are in **seconds** from the start. Use short
public aliases for each change, deployment and incident.

```json
{
  "changes": [["change_a", -3600]],
  "runs": [["delivery", 3600, ["change_a"], "live"], ["fix", 7200, [], "rework"]],
  "incidents": [["issue", "delivery", 9000]]
}
```

In this example the first delivery took two hours from commit.
The deployment needed intervention. Restoration took another hour
and a half from deployment. The fix counts as a second deployment.

- Give the commit time for each change first delivered in the window
  and for any changes in a skipped run. Link every listed change to
  a run. A change linked only to a skipped run has no lead time.
  A negative time means the commit predates the window. List each
  run with its delivery time, included changes and kind. A `skip`
  never reached users. A `live` or `rework` delivery counts once in
  deployments per day. Repeated deliveries use the first delivery for
  each change's lead time. Report the median and nearest-rank P90.
- Link each incident needing intervention to its deployment. A
  `null` link excludes an unrelated outage. Multiple incidents from
  one delivery count as one failure. Report the shares that failed
  and that were unplanned repairs, with separate 95% Wilson intervals.
- Give each restoration time or `null` if still open. Use the last
  confirmed restoration for each affected deployment. An open incident
  leaves median recovery time unknown. Count unresolved deployments
  separately. Do not infer completion from an attempted fix.

## How long did required checks take?

Use one [build report](../../fixtures/measures/operations/ci-wait-time/cases.toml)
ending in `.checks.json`. Use the same time units as the deployment
report. Each record names a distinct push, its time, the branch type
(`main` or `branch`) and all its attempts. Give each attempt's combined
required result and completion time. Use `optional` for a job outside
the required set.

```json
{
  "initial": "green",
  "goal_s": 600,
  "pushes": [["change_a", 10, "main", [["red", 20], ["green", 710]]]]
}
```

This push took 700 seconds including the retry. Main was broken for
690 seconds. Compare the nearest-rank P95 with the project goal. The
median gives the typical wait. A final `cancel`, `superseded` or
`["pending", null]` leaves that wait open. Only finished pushes
contribute times. Any open push leaves the comparison undecided.
An earlier window with open pushes supplies no comparison times.

Record whether main started `red` or `green`. Use the latest required
result for each push. After a newer main push has reported, ignore
later results from older pushes when measuring time with a broken
branch. When two results arrive together, use the newer push.
A repeat failure continues the same stretch. Report the share
of time and longest stretch. An unclosed stretch leaves both unknown.

## Did an alert detect an incident?

Run the monitoring tool's offline rule test first. Save its firing
periods and the independently labelled incidents in an
[alert report](../../fixtures/measures/operations/alert-precision-recall/cases.toml)
ending in `.alerts.json`. Use a separate label for each tested rule
and series. Only set `tested` after the replay finishes.

```json
{"rule":"slow","tested":true,"events":[[10,100]],"alerts":[[20,110]]}
```

Offsets are milliseconds. Each interval includes its start and
excludes its end. Each list must contain distinct, nonoverlapping
intervals. Match only the first firing that starts inside an incident.
Precision divides matches by all firings. Recall divides matches by
all incidents. A missing denominator leaves that share open. Here
the alert fired 10 ms after the start and cleared 10 ms after the
end. Report both median delays. An early reset counts as zero.

## Did failures follow the planned traffic split?

Use the [canary report](../../fixtures/measures/operations/canary-evidence/cases.toml)
ending in `.canary.json`. Give the constant planned fraction of
requests to the new version in parts per million. Record the request
counts and the two positive integer beta parameters in new, old
order. Give each failure a unique local number in observation order.

```json
{"share_ppm":500000,"constant":true,"prior":[1,1],"requests":[100,100],"failures":[[1,"new"],[2,"old"]]}
```

The evidence factor starts at one. At each failure, divide the
probability of that version under the updated beta model by its
planned share. Multiply the running factor by this ratio, then update
the model. The report shows the peak, the first failure where it
reached 20 and the final factor. A large value may favor either
version. Inspect both failure counts. If a factor exceeds the numeric
range, the reader shows natural logarithms on both sides and keeps
the first crossing. A custom limit on raw factors stays undecided in
that case. The reader takes no action.
Changed traffic assignments and missing request totals invalidate
this comparison.

## How fresh can a read be?

Use the [quorum report](../../fixtures/measures/operations/bounded-staleness/cases.toml)
ending in `.replicas-pbs.json`. Declare the replica count, read and
write quorum sizes, version bound and minimum probability in parts
per million. Use this model only for independent, uniformly random
quorums without repair. The reader supports up to 64 replicas.

```json
{"replicas":3,"read":1,"write":1,"versions":2,"goal_ppm":750000,"uniform":true,"repair":false,"time":null}
```

Here a read sees one of the last two writes with probability 5/9.
A time estimate requires measured delays. For example, replace
`null` with the following object.

```json
{"deadline_ms":10,"goal_ppm":800000,"seed":123,"samples":1000,"deliveries_ms":[[0,2,10],[0,9,20]]}
```

Each trace gives the delivery delay at every replica from the same
write origin in milliseconds. Use a matching seed, sample count,
deadline and goal on each revision. For each draw, pick a recorded
write and a random read quorum without replacement. Count a success
if any selected replica had the write by the deadline. The reported
simulation error describes repeated draws from these traces. It
cannot tell how representative the traces are.
A missing earlier trace leaves the time comparison open. The
version probability is still available.

## Are failures getting further apart?

Use an [execution record](../../fixtures/measures/operations/laplace-trend/cases.toml)
ending in `.failures.json`. Set the window to the observed execution
time in whole seconds multiplied by 1000. List the elapsed seconds
at each distinct failure, in increasing order from the same start.
Group repeated reports of one fault first. Include any observation
time after the last failure. Use at most 4096 failures.

```json
{"clock":"execution","grouped":true,"times_s":[2,4,6,8,10,14,20,30,55,90],"model":"constant_rate"}
```

In 100 seconds of exposure these times give a Laplace statistic of
about −2.86. Negative values mean failures concentrate near the
start. Positive values mean they concentrate near the end. The
reader checks both sides of ±1.96 and needs at least ten failures.

The other readings use the same event times.

- The exponential curve estimates expected failures still to come.
  Goel–Okumoto and basic Musa use the same curve on this clock.
  Jelinski–Moranda estimates an integer number of faults remaining
  under perfect repairs without new faults. With no finite fit, the
  corresponding estimate stays open.
- Crow–AMSAA reports the power and the estimated failure rate per
  hour at the end of observation. A power below one suggests a
  declining rate. Musa–Okumoto estimates the final hourly rate
  from a logarithmic curve. Compare the same quantity and window
  length across observations. Each model assumes stable exposure.
- To check a constant failure rate, estimate it again before each
  failure after the first. Divide the number of earlier failures by
  the elapsed time at the previous failure. Use this rate to predict
  the next gap. The report shows the largest difference between the
  resulting probability distribution and a uniform distribution.
  The two-sided 5% reference is approximate, particularly with few
  predictions and repeated fitting. A small difference does not
  establish that the model fits.

## Is a queue falling behind?

Write `out/tasks.lag.json` and list it in the report step. Supply a
public queue label and pairs of elapsed time and lag, both in whole
milliseconds. Start at zero and end at the declared window duration.
For example, the series `[[0,0],[10000,1000],[20000,2000]]` shows
one additional second of delay for every ten seconds of elapsed time.

- Use the same queue and duration on both sides. Take 2 to 512 samples
  in strictly increasing time order. Different gaps between samples are
  allowed. The duration must fit in 2,147,483,647 milliseconds. Lag can
  range from zero to 4,294,967,295 milliseconds.
- If the observation restarted, set `reset` to true. A reset or a missing
  time makes the result unknown. The reader cannot infer a reset from a
  falling value alone.
- The slope is the median change in lag per second across all pairs of
  times. For an even number of pairs it averages the middle two slopes.
  A positive slope means growing lag. A temporary spike can drain away.
- End lag is the last reading in milliseconds. It has no separate limit.
  Check whether work was arriving. If the event clock stands still,
  a quiet queue may look late.

## How quickly did requests finish?

Use the [local recorder](../../tools/record_operations.py) on a complete
set of requests for a single service. Give the service a public label.
Choose the response target and observation window before recording.
In this example each pair gives response time in milliseconds and
whether the request succeeded.

```python
import json
from pathlib import Path
from tools.record_data_rows import report
from tools.record_operations import apdex, availability, burn

def responses(revision):
    events = completed_requests(revision)
    return apdex(revision, "tasks", 3600000, 100, events)

def save(name, collect):
    result = report(collect(head), *(collect(rev) for rev in bases))
    Path(f"out/tasks.{name}.json").write_text(json.dumps(result))

save("responses", responses)
```

Add `out/tasks.responses.json` to the report step. With a target of
100 ms, a successful response up to 100 ms earns one point. One over
100 ms and up to 400 ms earns half a point. Every other response earns
zero, including a fast error. Apdex divides points by all requests.
With no requests the score is unknown.

Compare the same service, target and window length at every revision.
The [report](../../fixtures/measures/operations/apdex/cases.toml)
includes the class counts. After twenty comparable earlier readings,
the runner shows the change from their mean and their spread.
No score triggers a warning by default.

## Is the service using its error budget too quickly?

Use one complete, uninterrupted window. For this check and the next,
each request gives its offset from the start in milliseconds and its
success flag. The start belongs to the window and the end does not.
Include failures. Do not combine counts across resets.

```python
def budget(revision):
    events = request_offsets(revision)
    return burn(revision, "tasks", 3600000, events, goal_ppm=999000,
                budget_ppm=20000, period_ms=2592000000, recent_ms=300000)

save("burn", budget)
```

List `out/tasks.burn.json` in the report step. In this
[example](../../fixtures/measures/operations/error-budget-burn/cases.toml)
the service aims for 999,000 successes per million requests over 30 days.
The owner wants to know if one hour could use more than 2% of the
budget. The recorder also measures the last five minutes of that hour.

Each burn rate divides the observed failure share by the allowed
failure share. At this goal a 2% error rate gives a burn rate of 20.
The limit is the chosen budget fraction times the period divided by
the long window duration. Here it is 0.02 × 720 hours / 1 hour, or
14.4. Both windows must exceed the limit. Equality stays within it.
If the project sets a fixed limit in `harness/measures.toml`, that
limit replaces the calculated boundary for both windows.
Check both request counts before drawing conclusions from a small
sample. An empty window leaves the comparison open.

## How long was the service down?

Use recorded incidents and planned maintenance over the same period
as the request counts. Each interval gives the start and end offsets
in milliseconds. Use `None` for the end of an ongoing incident.

```python
def observed(revision):
    events = request_offsets(revision)
    incidents, maintenance = intervals_for(revision)
    return availability(revision, "tasks", 3600000, events, incidents,
                        maintenance, goal_ppm=999000)

save("incidents", observed)
```

Add `out/tasks.incidents.json` to the report step. The
[summary](../../fixtures/measures/operations/availability-mttr/cases.toml)
keeps the share of successful requests separate from the share of
time available. Only request success is compared with the goal.
If no traffic records exist, pass `None` for events. The request
comparison stays open.

The recorder excludes maintenance from traffic. The runner merges
overlapping or touching outages, then removes maintenance time. An
outage spanning maintenance still counts once. Planned downtime alone
does not count as a failure. The runner reports hours lost and the
share of observed time available.

For completed outages, mean time to failure divides available hours
by the number of failures. Mean repair time divides lost hours by the
same count. Mean time between failures includes both. With no
failures or an unfinished outage all three means remain unknown.

Use at most one million events per local recording and 4,096 combined
incident and maintenance intervals. Durations and offsets must fit
in unsigned 32-bit milliseconds. The recorder sends only counts,
settings and relative incident and maintenance times.
