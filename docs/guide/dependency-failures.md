# What happens when a helper fails?

A shop can still accept an order if a stock hint disappears. Test the
fallback and the alert separately. A timeout that succeeds on retry
inside the service objective may need no alert.

## Declare the calls and expectations

Use `harness/declared.toml`. Install the runner with support for
`call_alert` before using this table. Older versions reject the setting.

```toml
[[service]]
name='shop'
role='critical'
calls=[{to='stock',optional=true}]
[[service]]
name='stock'
[[call_alert]]
caller='shop'
to='stock'
name='availability'
metric='failures'
minimum=1
samples=2
step_ms=1
window_ms=3
objective_ms=4
```

Name both ends of each call. Use one declaration per directed link.
Mark the starting service of a critical path with `role = 'critical'`.
A `call_alert` marks a link for alert evaluation. Specify one rule per
monitored link. Existing alert requirements at the merge base take
precedence. Conflicting requirements leave the answer open.

## Run a disposable test

Use the [local recorder](../../tools/record_dependencies.py) with
trusted in-process callbacks and synthetic inputs. Each exercise
starts fresh. The callback receives a no-argument test double and
returns the result of the operation. Use a single logical request
per exercise. Catch simulated dependency errors where the fixture
normally handles them. Unhandled fixture errors stop the recording.

```python
from record_dependencies import attempt, disable, record

attempts = [
    attempt("shop", "stock", fault, checkout, expected, observe=observe)
    for fault in ("timeout", "refused", "server", "body")
]
blocked = [disable("shop", "shop", "stock", checkout, valid)]
snapshot = record(commit, 3, attempts, blocked)
```

The first call raises a timeout or refusal, returns 503, or returns
malformed JSON bytes. A retry gets the ordinary fixture answer.
`expected` checks the result of the particular test. Return a boolean.
Pass `None` if no assertion ran. For `disable`, the helper stays down
for the whole operation, including retries. `valid` checks both the
healthy response and the response during the outage.

For monitored links, `observe` returns the complete recording for
this attempt. Use the test clock. Start with a healthy sample at
time zero, just before injection. Supply the metric name, time and
integer value at each step, the names and times of actual local alert
firings, elapsed request time, whether the response met the service
contract and whether observation completed.

```python
def observe():
    return dict(metric="failures", points=[[0, 0], [1, 1], [2, 1], [3, 0]],
                alerts=[["availability", 2]], elapsed_ms=8,
                valid=False, complete=True)
```

A real test reads the local observations for each run. These values
illustrate one recording. The runner sends no notifications.

Write a fresh [report](../../fixtures/measures/service_rig/fault-visibility/cases.toml)
with format 1, producer, version, complete, head and all merge bases.
Use the same seed. Record every attempt, including ones that never
reached the double, and every blocked call. Use a report-only step
with program `harness`, arguments `["adapter", "service_rig"]`,
parser `facts` and `reports = ["out/test.dependencies.json"]`.
Include the measures step. The checks are available in CI.

## Read the results

- **Test coverage** counts each failure type once per current link.
  Credit requires an injection, a call that reached it and a passing
  assertion. A missing test on a new or changed link is new. For an
  unchanged link the report compares coverage with each merge base.
  Removing the call removes the obligation.
- **Optional helpers** compares each critical entry with each optional
  link it can reach. A failure matters only if the healthy control
  passed and the blocked call actually reached the helper. A valid
  degraded response is allowed.
- **Alert visibility** evaluates consecutive samples at or above the
  declared minimum. The expected alert must fire between that trigger
  and the end of the observation window, inclusive. A complete run
  with no qualifying signal or only an unrelated alert is a miss.
  A valid retry within the objective is exempt only after the
  matching series has been checked through the deadline. Missing observations
  leave the affected result unknown.
