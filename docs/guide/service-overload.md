# Does the service recover when demand falls?

Suppose a worker usually finishes 20 requests on time. At twice the
rate it rejects half and still finishes 20. Another worker accepts
everything, falls behind and delivers only five on time. The difference
shows up in the count of valid, timely replies and in the queue.

## Record the experiment

Keep [the recorder](../../tools/record_overload.py) and
[its worker](../../tools/record_load.py) together. Use a quiet machine
and a trusted test with one terminating local callback per revision.
Choose the same seed, host, build settings and deadlines for every run.
Use fresh synthetic state. The callback receives the index and seed.
It returns true only for a valid reply. Give each fixture a function
that reads its nondecreasing restart counter.

```python
import json
from pathlib import Path
from record_overload import Load, snapshot


def record(head, bases):
    load = Load("lookup", "local", "release", seed=5, count=20,
                period_us=4000, deadline_us=6000, dispatch_limit_us=1000)

    def test(fixture):
        revision, check, restarts = fixture
        return snapshot(revision, load, check, restarts)

    report = dict(format=1, producer="local_worker", version="1", complete=True,
                  head=test(head), bases=[test(base) for base in bases])
    Path("out").mkdir(exist_ok=True)
    Path("out/lookup.overload.json").write_text(json.dumps(report))
```

Pass a tuple of full commit ID, callback and counter for the change and
for each best merge base. See the [service step](service-load.md) and
use `reports = ["out/lookup.overload.json"]`. Include that step and
the measures step in the same explicit run. Plain verification starts
no load generator.

Each of four windows lasts 80 ms in this example. The intervals between
arrivals are 4, 2, 4 and 4 ms. Dispatch does not wait for a reply.
Use an even period in microseconds, at most 4,000 initial requests
and at most one minute of arrivals. A missed dispatch allowance,
interruption, duplicate ID or missing response invalidates the run.
Every response belongs to the window when it was due, even if it
finishes later. Each event uses the [load fields](service-load.md).

## Read the results

- **Timely replies** counts valid answers during double demand that
  met the deadline from their due time. See the late and invalid counts
  separately for each window.
- **Recovery** shows how many microseconds of normal service held
  through the end. Each restored window must equal or beat the initial
  timely count. If only the last window did, recovery took 80 ms.
  A restart or a final shortfall earns zero. See `test_runs.recovery`
  for the result even if the previous version also failed. Without an
  initial timely response the comparison stays open.
- **Resource use** shows each pool's highest busy percentage over
  the four windows. Divide busy slot time by window length and the
  current number of slots. Read this with peak queue length and total
  waiting time. Several requests can wait in the same microsecond.
  With no target the profile highlights use above 70% or any waiting.

For a batch worker expected to stay busy, declare its maximum in
`harness/declared.toml`. Waiting remains visible alongside the result.

```toml
[[limit]]
row = "resource-saturation"
place = "lookup worker"
unit = "percent"
value = 95
```

A custom recorder may include several named resources. List them
in `load.resources`. Supply a meter per resource, its slot count
and four samples of busy slot microseconds, waiting request
microseconds and peak number waiting, in that order. Clip intervals
at window edges. A missing meter leaves resource use unknown.
See the [examples](../../fixtures/measures/service_rig/resource-saturation/cases.toml).
One run describes this local workload only.
