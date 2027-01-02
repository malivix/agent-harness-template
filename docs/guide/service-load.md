# How long do requests wait?

A request is due at 10 ms. The driver sends it at 11 ms, the worker
starts at 18 ms and the answer arrives at 20 ms. The user waited 10 ms.
The service held the request for 9 ms, including 7 ms in its queue.
Timing the worker alone would report only 2 ms.

## Record a local experiment

Use [record_load.py](../../tools/record_load.py) with a terminating,
stateless in-process test callback. Keep all data synthetic. The test
must check the answer and return a boolean. An exception invalidates
the experiment. The example uses one worker. Run it from a trusted
test in a disposable folder.

```python
import json
from pathlib import Path
from record_load import Workload, record

def measure(revision, checked_lookup):
    plan = Workload(operation="lookup", host="local", build="release", seed=7,
                    count=300, period_us=1000, window_us=400000,
                    dispatch_limit_us=500, p95_us=3000, minimum_per_s=700)
    report = record(revision, plan, checked_lookup, steady=True)
    Path("out").mkdir(exist_ok=True)
    Path("out/lookup.load.json").write_text(json.dumps(report))
```

Choose the workload, interval and limits before the run. Replace the
example numbers with your own. The callback receives the request index
and seed. The generator submits each request when due, independently of
earlier completions. A late submission beyond the chosen allowance
invalidates the recording. Keep the machine quiet. Use `steady=True`
only for a steady window with no work left over at either boundary.

Use a report-only step with program `harness`, arguments
`["adapter", "service_rig"]`, parser `facts` and
`reports = ["out/lookup.load.json"]`. Include the measures step.
Ordinary verification starts no workload. The reader needs one complete
[report](../../fixtures/measures/service_rig/latency-percentile/cases.toml)
for the current revision, produced in this run.

Each event records the zero-based index, delay before dispatch, wait
after dispatch until service, total duration from the due time and
whether the answer was valid. Times are integer microseconds. The
index times the period gives the due time relative to the window start.
All indices must appear exactly once. Record responses even when they
finish outside the window. An unanswered request leaves the result
unknown.

## Read the results

- **Latency** includes waiting and error replies. The 95th percentile
  needs 59 observations and the 99th needs 299. The histogram keeps exact
  values within each bin. The selected rank rounds up. The interval uses
  binomial ranks with at most 5% in each tail under independent sampling.
  Queueing can make successive times dependent. Treat this as a local
  estimate.
- **Throughput** counts valid answers finished before the end of the
  window per second. It needs a declared latency limit and every
  declared percentile must be supported and meet its limit in every
  run. A quick error adds nothing.
- **Little's law** compares mean work inside the service with completion
  rate times mean time inside. All three cover the same steady window
  and include error replies. The worker records the area under the
  number waiting or running, beginning at admission. A ratio outside
  0.9 to 1.1 makes the latency and throughput readings unreliable.
  The profile retains the ratio for diagnosis. Without the separate
  counter the ratio stays unknown.

For a comparison, pass `previous` as a mapping from every best merge
base revision to its callback and set `pairs` to five through forty.
Use the same settings, seed and meter throughout. The recorder reverses
the order on alternate runs. Repeated runs show the median of the
per-run values and an interval for that median. The ratio shows the
run furthest from one. A declared limit takes precedence. Without one,
compare an interval of paired differences to zero for every base.
Conflicting or overlapping results stay undecided. All three checks
start at weak confidence and carry no automatic penalty.
