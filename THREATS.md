# Runner threats

Status: Proposed
Owner: agent
Date: 2026-12-14

## T-01

| Field | Value |
| --- | --- |
| Paths | [Gate settings](runner/src/config/gates.rs), [program launch](runner/src/commands/verify.rs), [step environment](runner/src/verify/run_step.rs), [test lists](runner/src/checks/test_lists.rs), [tool versions](runner/src/config/tools.rs), [doctor](runner/src/commands/doctor.rs), [setup probes](runner/src/commands/tool_probe.rs) |
| Asset | The parent review token and temporary service settings. |
| Attacker | A project contributor who changes a program, a test list command or a tool version command. |
| STRIDE | Information disclosure |
| Mitigation | Exclude the parent review token from program steps and test list commands. Remove it before each version or doctor command, including retries. Use exact variable names on each program step. Keep credentials off the worker. Run each job on a disposable worker. |
| Test | [Program inputs, version probes and logs](runner/tests/no_vcs.rs), [test list command](runner/tests/ci_base.rs), [project prefix](runner/tests/verify_runner.rs) |
| Last review | 2026-12-14 |

Program settings control inheritance. They cannot isolate arbitrary code.
Other checks can inherit the parent environment.

## T-02

| Field | Value |
| --- | --- |
| Paths | [CI timeout](runner/src/verify/run_step.rs), [output capture](runner/src/verify/run_step/listing.rs), [version checks](runner/src/commands/verify/pins.rs), [setup probes](runner/src/commands/tool_probe.rs), [installer](runner/src/commands/tools_install.rs), [init](runner/src/commands/init.rs), [doctor](runner/src/commands/doctor.rs) |
| Asset | Build locks and unrelated processes on the worker. |
| Attacker | A contributor whose test or version command keeps a pipe open, ignores termination or starts another group. |
| STRIDE | Denial of service |
| Mitigation | Bound each setup or verification probe. Wait for both streams and exit under one deadline. Keep the group leader until the final signal. Use `/bin/kill` with an empty environment. Bound the time for the test runner to stop its workers. Stop the original group in CI verification and in setup without a terminal on standard input. |
| Test | [Separate test group, resistant worker and stalled version command](runner/tests/ci_base.rs), [installer, init and doctor locks](runner/tests/install_tier.rs) |
| Last review | 2026-12-14 |

Detached workers can survive. Use disposable workers and isolate retries.
