# CI tool restore

Status: Proposed
Owner: agent
Date: 2026-12-13

## T-01

| Field | Value |
| --- | --- |
| Paths | [ci_tools.py](ci_tools.py) and [bounded_output.py](bounded_output.py) |
| Asset | The executable that the installer probes and the gate runs. |
| Attacker | A cache writer who can replace a program and its hash record. |
| STRIDE | Tampering |
| Mitigation | Check the staged copies against a separate trusted digest. Ignore supplied records. Use a fresh private checkout and a trusted compiler. |
| Test | [test_changed_binary_and_matching_sidecar](test_ci_tools.py) |
| Last review | 2026-12-13 |

The [worker setup](../docs/guide/ci-tools.md) assumes isolated workers.
The helper cannot protect a compromised builder, compiler, host or workflow.
