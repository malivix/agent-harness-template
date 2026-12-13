# Owner queue

Every item that waits for the owner (design D-6). Agents add T3 items with `harness owner-queue add` and ask one consolidated question with `harness owner-queue ask`.

## Open

| ID | Date | Item | Tier | Why | Proposed answer | Blocks |
| --- | --- | --- | --- | --- | --- | --- |
| OQ-003 | 2026-12-12 | Isolate concurrent runner test fixtures | T3 | Two test processes can delete each other's active Git fixtures in one checkout. | **Proposed**: Reserve a separate directory for each fixture. Test two processes with the same fixture name. Review the other fixed test paths. | Concurrent test suites in one checkout, including direct Cargo and verification |
| OQ-004 | 2026-12-13 | Use the pinned compiler in the agent build instruction | T3 | At 25eea1a the command in AGENTS.md selected Rust 1.97 outside runner and failed with exit 101. | **Proposed**: Update the managed source in harness/templates/AGENTS.md.in and regenerate AGENTS.md. Use (cd runner && cargo install --locked --path .). | Agent setup from the repository root with an older default compiler |
| OQ-005 | 2026-12-13 | Check shared Cargo inputs in workspaces with a root package | T3 | At afe36d3 a workspace lint and a shared test input each broke a member. The fast check passed after testing only the root. | **Proposed**: Select all crates when a declared build input belongs to the root package. Repeat checks for old snapshots that can hide a failure. Check all crates for ambiguous member paths. Keep narrow selection for known member paths. Also evaluate selection of consumers with unresolved local dependencies and their dependents on any edit. One unrelated edit ran 17 of 64 tests. Nonmembers still need separate tests. See the [path trial](plans/active/production-readiness.md#can-an-excluded-package-break-a-workspace) and [upgrade trial](plans/active/production-readiness.md#can-an-upgrade-keep-a-false-pass). | Trust in the default fast check for shared Cargo changes. Use harness verify fast --all-units for these changes. |
| OQ-006 | 2026-12-13 | Check retained settings before the first installation write | T3 | At 2041cd1 an unsupported tools table stopped init after it changed eight tracked files and wrote the lock. A timeout above the runner limit escaped init. | **Proposed**: Use the existing readers for gates.toml, quality.toml and tools.toml before any write. Reject unreadable or linked inputs. Preserve all limits and local files. Test the first attempt and retry. | Safe direct installation over earlier settings. See the [installation trial](plans/active/production-readiness.md#can-an-installation-fail-after-it-writes-the-lock). |
| OQ-007 | 2026-12-13 | Keep unit paths intact in generated CI setup | T3 | At 9d3c5ec, init succeeded for Python and TypeScript units under folders with spaces. Both CI jobs used an unquoted path. The folder change failed in Bash. | **Proposed**: Render each unit path as one shell argument in CI setup. Test both jobs. Preserve local settings during upgrades. | Automatic CI setup for nested units under folders with spaces. See the [unit trial](plans/active/production-readiness.md#can-installation-succeed-with-a-broken-ci-path). |
| OQ-008 | 2026-12-13 | Isolate verification after an interrupted program | T3 | At b586f34 a surviving process replaced a later build. The next verification passed on broken input and saved a snapshot. Direct and workspace retries skipped the test. | **Proposed**: Invalidate affected verification after interruption or timeout. Prevent reuse of shared outputs until writers stop or the retry isolates them. Test both direct and workspace retries and confirm a fresh result after repair. | Reliable reuse of a checkout after interruption. See the [trial](plans/active/production-readiness.md#can-a-stopped-verifier-change-a-later-result). |
| OQ-009 | 2026-12-13 | Prevent stale Python bytecode in verification | T3 | At 3a80931, pytest passed for both consumers after a same-size edit within one second. A new bytecode cache exposed both failures. The default gate filters PYTHONPYCACHEPREFIX. | **Proposed**: Use a private bytecode cache per Python run. Verify the selected interpreter, child processes and fallback tools. Keep existing project settings. Cover restores, rapid edits and repair. | Reliable Python checks after restores and rapid edits. See the [cache trial](plans/active/production-readiness.md#can-python-run-old-code-after-a-fast-edit). |

## Answered

| ID | Date answered | Item | Owner's answer |
| --- | --- | --- | --- |
| OQ-001 | 2026-12-12 | Protected changes in [PR 33](https://github.com/malivix/agent-harness-template/pull/33) | The owner gave approval for `b13d491`. The [second attempt](https://github.com/malivix/agent-harness-template/actions/runs/49028346747) passed. |

## Closed without approval of the final commit

| ID | Date closed | Item | Result |
| --- | --- | --- | --- |
| OQ-002 | 2026-12-12 | Recovery changes in [PR 34](https://github.com/malivix/agent-harness-template/pull/34) | The owner gave approval for `11442e7`. The merge used `acad092`. The [final check](https://github.com/malivix/agent-harness-template/actions/runs/49032600969) failed on nine protected paths. |
