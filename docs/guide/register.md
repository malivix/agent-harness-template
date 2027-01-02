# Could these reads and writes have happened in order?

A test writes 1 and reads 0 from a key that started at 0. If the read
overlapped the write, it could have taken effect first. If the write
finished before the read began, the old value is impossible unless
another operation changed the value again.

## Record a complete history

Use [record_register.py](../../tools/record_register.py) with a fresh
in-process test store. Every key must start at zero. Use synthetic
signed 64-bit integers and public key labels consisting of letters,
digits or underscores. Use only individual reads and writes. The
check does not cover operations that change multiple keys at once.

```python
from record_register import record

def exercise(client):
    client.write("sample", 1)
    client.read("sample")

snapshot = record(commit, local_store.read, local_store.write, exercise)
```

A successful write must return `None`. Raise on any failure. Route
all access through the client. If the workload starts workers, join
them before returning. The recorder assigns a distinct sequence number
on invocation and return, without holding its lock during the call.
Use a single recorder so that every operation shares the same clock.

Write a fresh [report](../../fixtures/measures/service_rig/linearizability/cases.toml)
with format 1, producer, version, complete, the snapshot in `head`
and an empty `bases` list. Each event gives the two sequence numbers,
key, operation and the value read or written. Retain the report only
for this test. Use a report-only step with program `harness`, arguments
`["adapter", "service_rig"]`, parser `facts` and
`reports = ["out/test.register.json"]`. Include the measures step.
Request the longer checks explicitly to see this result.

## Interpret the result

The runner tries each possible next call whose predecessors have all
finished in the proposed order. Reads must match the value at that
point. Writes replace it. The runner remembers combinations of
remaining operations and current value that cannot work.

The result applies only to the recorded calls. Each key gets its own
answer. A partial recording, duplicate event number or unconfirmed
start cannot give a clean result. A key with more than 64 operations
or an exhausted search budget stays unknown. A separate key can still
show a definite failure. The profile lists the number of operations
and a result for each key. `too_many_operations` means the history
exceeded the size limit. `work_limit` means the search ran out of work.
