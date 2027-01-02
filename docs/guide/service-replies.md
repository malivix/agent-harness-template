# Do the replies match the API?

A test calls `GET /items/7` twice. It gets an integer ID once and a
string ID once. The second reply can break a client. Neither call
shows that a test reached the new `PUT /items/{id}`.

## Record a disposable test

Use [record_replies.py](../../tools/record_replies.py) with a trusted
in-process test callback. Use only synthetic examples and public labels.
The callback accepts method, path and decoded request body. Return
`Reply(200, {}, {"id": 7})` for JSON, `Reply(204, {})` for an empty
response and `Reply(200, {}, None)` for JSON null. Let transport and
setup errors stop the recording. Keep the report private and temporary.
It contains headers, payloads and the full contract.

```python
from record_replies import Reply, Request, record

snapshot = record(
    local_fixture, revision=commit, spec="api/openapi.json",
    document=contract_bytes.decode("utf-8"), prefix="/api", seed=3,
    ready=fixture_ready,
    examples={"lookup": ("GET", "/items/{id}")},
    tests=[Request("fetch", "GET", "/api/items/7")],
)
```

Use a complete OpenAPI 3 JSON document with literal `example` values
for required path and query parameters and any JSON request body.
The recorder supports text and integer parameters. It generates calls
only for the examples you select. Supply actual regression test cases
separately in `tests`. Only these calls count toward coverage.

Make a snapshot of the current commit and each best merge base. Use
the exact bytes of the tracked contract for that revision. Keep the
file path, prefix, seed and case labels stable. Write the snapshots to
a fresh report with format 1, producer, version, complete, head and
bases as in the [example](../../fixtures/measures/service_rig/operation-coverage/cases.toml).
Use a report-only step with program `harness`, arguments
`["adapter", "service_rig"]`, parser `facts` and
`reports = ["out/test.replies.json"]`. Include the measures step.
All three results are available in CI.

## Read the results

- The contract check compares the status, supported scalar headers and
  JSON body with the specified response. It uses exact status before
  a status range or default. An optional header may be absent.
- The status check flags a nonempty top-level error on success, a
  creation status on GET, an invalid status or a server error on a
  recorded input the fixture already marked invalid. These are clues.
  A field called `error` can have a business meaning.
- Coverage counts changed operations by method and path, including
  changes to supported input and output types. It strips the exact
  gateway prefix and query string. A literal path takes precedence
  over a whole-segment parameter. Repeated calls count once.

An ambiguous route, unavailable fixture, missing test history or stale
contract leaves the affected comparison open. A reported mismatch can
be new only when the earlier runs rule it out. This is a limited
schema check. Use a dedicated validator for the full OpenAPI language.
