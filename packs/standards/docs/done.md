# Definition of done

Status: **Decided**
Owner: the owner
Date: 2026-12-05

### DONE-01 Built, verified, done and accepted are different

- Rule: Name the highest state the evidence proves. If `harness blocked` ends the turn, claim no state.

| State | True when |
| --- | --- |
| built | The new tests failed first and now pass. `harness verify` passes. |
| verified | CI `required` is green at the head commit. |
| done | It is verified and meets DONE-05. Unless the change is small, an independent review left no open blocker. |
| accepted | The owner, and only the owner, accepted the change. |

### DONE-02 Give the command and the value you saw

- Rule: For each claim, copy the exact command and the value it printed. For verified and done, give the CI `required` result at the head commit.

### DONE-03 Say what you did not run and why

- Rule: List the step ID and reason for each check you did not run. Count `UNKNOWN` as a failure.

### DONE-05 Each change type meets its checklist

- Rule: Before you claim done, meet every row that applies. Each language pack adds its own rows.

| Type | Meets |
| --- | --- |
| Every change | DONE-02, DONE-03, GIT-01, GIT-02, GIT-04, GIT-06, GIT-08, AGT-02, the pack's suppression rule (Rust HAR-04) |
| Feature | DONE-06, CODE-28, CODE-33, TEST-13 |
| User-facing | the pack's API doc rule (Rust DOC-08), TEST-14, CODE-43, CODE-44, DOC-09 |
| Trust boundary | SEC-01, SEC-03 |
| Hot path | PERF-04 |
| Bug fix | a regression test with `Fails-first:` (GIT-02), AGT-04, TEST-03 |
| Refactor | CODE-02, CODE-10, CODE-32, CODE-46, GIT-12 |
| Docs | DOC-01, DOC-02, DOC-04, the [writing rules](writing.md#rules) |
| Dependency | the owner's agreement first (AGT-07), CODE-40, SEC-05, SEC-06, SEC-07, PERF-07 |
| Gate change | an ADR the owner accepted, HAR-03, HAR-07, HAR-10, HAR-12 |
| Release | started by the owner (AGT-07), GIT-12, GIT-13, SEC-11, the last scheduled run green |
| Spike | RES-02, RES-11 |

### DONE-06 Write the acceptance check before the code

- Rule: Write the acceptance check first and see it fail. After two failed attempts to make it pass, stop, record both in the plan and return the work to the plan.

### DONE-07 A milestone is done when its acceptance tests pass and the owner accepts

- Rule: The acceptance tests in its plan and the shared exit checks of `docs/product/roadmap.md` (docs pack) pass, and the owner accepts it. Then move its plan to `docs/plans/done/`.
- Checked by: `test-all`.
