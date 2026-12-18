# Runner threats

Status: Proposed
Owner: agent
Date: 2026-12-14

## T-01

| Field | Value |
| --- | --- |
| Paths | [Installer](runner/src/commands/tools_install.rs), [gate settings](runner/src/config/gates.rs), [program launch](runner/src/commands/verify.rs), [CI step times](runner/src/commands/verify/step_time.rs), [step environment](runner/src/verify/run_step.rs), [test lists](runner/src/checks/test_lists.rs), [tool versions](runner/src/config/tools.rs), [doctor](runner/src/commands/doctor.rs), [setup probes](runner/src/commands/tool_probe.rs), [hash command](runner/src/hash/sha256.rs), [worktree setup](runner/src/commands/workon.rs) |
| Asset | The parent review token and temporary service settings. |
| Attacker | A project contributor who changes a program, a test list command or a tool version command. |
| STRIDE | Information disclosure |
| Mitigation | Exclude the parent review token from program steps, test list commands and the worktree setup. Read the worktree setup command from the default branch's copy. Remove it before each download, package install, hash, version or doctor command, including retries. Use exact variable names on each program step. Reject the review token name and case duplicates in `ci_env`. Apply fixed values before adding the pinned path. Pass the JUnit output path as an argument. Add no environment variables. Keep private data out of reports. Omit Git output from lockfile errors. Use the actual program path for fallback notes. Show positions in place of unit names on the timing line. Keep credentials off the worker. Run each job on a disposable worker. Keep [list checkouts](#t-06) private. Use the main checkout from the pin check. Reuse only the pinned search path during the check. Check the unit directories again before each command. Match the environment name and its contents, regardless of case. Clear inherited Git pathspec modes for that query. A failed timed query stops discovery. Do not copy its output into reports. Use short names and status codes in comparison notes. Exclude command arguments and tool output. |
| Test | [Installer clients](runner/tests/install_tier.rs), [program inputs, version probes and logs](runner/tests/no_vcs.rs), [CI program inputs and test list command](runner/tests/ci_base.rs), [list diagnostics and controls](runner/src/checks/test_lists.rs), [project prefix](runner/tests/verify_runner.rs), [index scope](runner/src/git/tests.rs), [literal pathspecs](runner/tests/ci_base.rs), [worktree setup](runner/tests/workon_cli.rs) |
| Last review | 2026-12-14 |

Program settings control inheritance. They cannot isolate arbitrary code.
Other checks can inherit the parent environment.

## T-02

| Field | Value |
| --- | --- |
| Paths | [Merge-base build](runner/src/commands/verify/base_run.rs), [reservation](runner/src/verify/base.rs), [registration query](runner/src/git/worktree.rs), [child wait](runner/src/child.rs), [CI timeout](runner/src/verify/run_step.rs), [base lockfiles](runner/src/commands/verify/base_locks.rs), [Git tree query](runner/src/git.rs), [output capture](runner/src/verify/run_step/listing.rs), [version checks](runner/src/commands/verify/pins.rs), [setup probes](runner/src/commands/tool_probe.rs), [installer](runner/src/commands/tools_install.rs), [init](runner/src/commands/init.rs), [doctor](runner/src/commands/doctor.rs), [worktree setup](runner/src/commands/workon.rs) |
| Asset | Build locks and unrelated processes on the worker. |
| Attacker | A contributor whose build, test or version command keeps a pipe open, ignores termination or starts another group. |
| STRIDE | Denial of service |
| Mitigation | Share the program deadline with the Git lockfile query. Keep only successful results for that base and path. Stop before Cargo on a failed query. Keep only three timing entries for display during selection. Give the merge-base Cargo build its own setup deadline and a [private checkout](#t-06). Reserve separate paths for test discovery. Bound the registration query by the inventory deadline or the base setup limit. Keep the stream limits. Request plain compiler output and select a complete error with its location from the last 4 KiB. Limit the Git output for project tools to matching environment paths. For timed test lists, use the same deadline and stream limits for the index query. Share a deadline across the registry request, download and build of each missing tool. Stream build logs through the [output module](runner/src/output.rs). Share each CLI version deadline with its file hashes. Check the clock after parsing. Stop on the first read error. Require both streams to close and the process to exit before the deadline for success. Keep the group leader until the final signal. Use `/bin/kill` with an empty environment. Bound the time for the test runner to stop its workers. Stop the original group in CI verification and in setup without a terminal on standard input. Give the worktree setup a 600 s deadline. |
| Test | [Deadline before reap](runner/src/child.rs), [index query](runner/src/git/tests.rs), [stalled index and lockfile reads](runner/tests/ci_base.rs), [Compiler diagnostic limits](runner/src/commands/verify/base_run.rs), [registration overflow and timeout, forced color, base build overflow, separate test group, resistant worker and stalled version command](runner/tests/ci_base.rs), [registry overflow, download, package, init and doctor locks](runner/tests/install_tier.rs) |
| Local verification | With `HARNESS_SUPERVISE_LOCAL=1` on Linux and macOS, use the [verifier socket](runner/src/verify/cancellation.rs) to detect caller exit. Stop the active program group on cancellation or timeout. Test [both lock releases](runner/tests/ci_base.rs). |
| Paired Go checks | Use the [same step runner](runner/src/commands/verify/go_pairs.rs) in both modules. Join the worker before writing the final gate. Each child keeps its own deadline. Check [overlap and timeout](runner/src/commands/verify/tests/go_pairs.rs). Sibling paths cannot prove that tests use separate resources. |
| Last review | 2026-12-15 |

Detached workers can survive. Use disposable workers and isolate retries.

## T-03

| Field | Value |
| --- | --- |
| Paths | [Tool](runner/src/config/tools/tool.rs), [installed copy](runner/src/config/tools.rs), [installer](runner/src/commands/tools_install.rs), [pins](runner/src/commands/verify/pins.rs), [probes](runner/src/commands/tool_probe.rs), [hash](runner/src/hash.rs), [hash command](runner/src/hash/sha256.rs) |
| Asset | The executable for a pinned program step. |
| Attacker | A cache writer who supplies an older binary with its local record and the same version. |
| STRIDE | Tampering |
| Mitigation | For a direct binary, compare the file with the project SHA-256 before and after the version command. Use the original path bytes. On a failed fetch, remove the partial executable and its record. Give the worker a trusted system path and one writer. |
| Test | [Incomplete downloads and builds](runner/tests/install_tier.rs), [digest change and replacement](runner/tests/no_vcs.rs), [linked checkout](runner/src/commands/verify/pins.rs), [path bytes](runner/src/hash/sha256.rs), [binary length and deadline](runner/src/commands/tool_probe.rs) |
| Last review | 2026-12-15 |

The project pin and the system hash program must be trustworthy.
The [optional system command](docs/guide/ci-tools.md#measure-tool-checks) uses a fixed path and an empty environment.
Only a successful command with exactly 32 output bytes can supply a binary digest. A failure stops the check.
A writer can still replace a file between checks or after verification.
Use isolated workers. A Cargo source build has no fixed binary digest.

## T-04

| Field | Value |
| --- | --- |
| Paths | [Generator](runner/src/sync/ci.rs), [CI](.github/workflows/ci.yml) |
| Asset | The running PR checks and the required result. |
| Attacker | A reviewer submits comments during verification. A pull request author tries to plant build output for later runs. |
| STRIDE | Denial of service, tampering |
| Mitigation | Separate comment runs by group and job name. Recheck dismissed reviews. Require both tiers to pass. Save the opt-in build cache only after a passing push to the default branch, so a pull request can restore an entry but never write one. Accept only letters, digits and `._-/*` in cache paths and key files, keep paths inside the checkout, and quote the key. Rely on the build tool to rebuild the project's own units, whose checked-out sources are newer than restored outputs. |
| Test | [Comment and dismissal trials](docs/plans/active/production-readiness.md#can-a-review-comment-replace-required-checks), [build cache](runner/src/sync/ci.rs) |
| Last review | 2026-12-18 |

Check the job result for the reviewed commit. A successful workflow alone cannot prove that the jobs ran.
The owner controls required checks and review rules on the forge.
[Branch builds](runner/ci-branch.py) can inherit shared Cargo output. Reserve a new job folder.
Pass its target to later fast steps only after installation. Keep the merge-base build separate.
The [Linux test](runner/tests/dogfood.rs) checks conflicting paths, a broken build and a child that ignores TERM.
The branch controls its own script. Review changes and discard the worker after the job.
For the generated install path and archive settings, see [T-05](tools/THREATS.md#t-05).

## T-05

| Field | Value |
| --- | --- |
| Paths | [Gate settings](runner/src/config/gates.rs), [unit expansion](runner/src/commands/verify/per_unit.rs), [report paths](runner/src/commands/verify/junit.rs), [program launch](runner/src/commands/verify.rs), [JUnit parser](runner/src/parsers/generic.rs), [shared case reader](runner/src/parsers/test.rs) |
| Asset | The result of the current test attempt. |
| Attacker | A worker that overwrites a result, hides a failed attempt or prints a misleading panic location. |
| STRIDE | Tampering |
| Mitigation | Check the expanded ID before using it as a file component. Create the report path only after the lockfile query succeeds. Offer a new directory per invocation. Check for a regular file and reject symbolic links. On Unix reject multiple hard links. Keep the exit status. Read failure and error elements for all attempts. Only built-in checks can mark a comparison incomplete. External JUnit steps keep their exit and attempt checks. Keep attempt directories in the current checkout when tools come from the main checkout. Never use step times to determine test outcomes. Ignore examples in captured output when counting failures. Read nextest locations from failure text or stderr. Ignore attributes and stdout. Require a path and positive coordinates. |
| Test | [Runner](runner/tests/no_vcs.rs), [late writer](tools/probe_interruption.py), [retry cases](runner/src/parsers/generic.rs) and [panic paths](runner/src/parsers/test.rs) |
| Last review | 2026-12-15 |

Both JUnit readers reject a clean result if a suite reports failures or errors.
For nextest, [check the root counts and case identities](runner/src/parsers/test.rs) before accepting a pass.
Reject control characters in literal and decoded names. Keep the failed attempt.
The [command trial](runner/tests/no_vcs.rs) checks the saved line and rejects a partial report with a successful exit.
This check does not compare the report with a separate inventory. A consistent omission can go undetected.
The checks cannot prove who wrote a file or prevent a replacement during a read.
Use isolated workers. Fixed filenames still require exclusive access.
With [nextest isolation](docs/packs.md#isolate-nextest-reports), check the store and profile directories for links.
A project can redirect writes. Never substitute the project's fixed report for a missing result.

## T-06

| Field | Value |
| --- | --- |
| Paths | [Base checkout](runner/src/commands/verify/base_run.rs), [exclusive reservation](runner/src/verify/base.rs), [registration query](runner/src/git/worktree.rs), [Git cleanup](runner/src/git.rs), [inventory checkout](runner/src/checks/inventory_checkout.rs), [Rust inventory](runner/src/checks/test_integrity.rs), [Rust listing](runner/src/checks/test_integrity/listing.rs), [list reader](runner/src/checks/test_integrity/listing/decode.rs), [language listing](runner/src/checks/test_lists.rs), [check state](runner/src/checks/check_run.rs), [built-in checks](runner/src/commands/verify/builtin.rs), [workspace runs](runner/src/commands/verify/workspace.rs), [run records](runner/src/commands/verify/ledger_rows.rs), [ledger](runner/src/ledger.rs), [check output](runner/src/checks/check_output.rs), [row header](runner/src/verify/render.rs) |
| Asset | Active builds, test lists, shared run records, offline worktree registrations and the base runner's Cargo settings. |
| Attacker | A repeated name hides a removed test. An invalid field puts its value in a diagnostic. One unit lacks a test list while a second loses a test. A project generates tests that the syntax reader cannot count. A concurrent job shares a temporary folder. A path alias points into the branch checkout. A repeated Git lookup fails or stalls after an index error. |
| STRIDE | Tampering, denial of service |
| Mitigation | Validate both nextest lists before comparison (R-245). Reject invalid UTF-8, repeated names, conflicting totals and missing or unknown filter states. Report the location of a decoding error without the input value. Use a literal path in the base tree for each lockfile query. Keep the configured flag for existing entries. Resolve the runner build parent outside the checkout. Give each test inventory its own folder under project scratch. Reserve each folder exclusively. Use a unique name when the preferred path exists or Git lists it. Never reuse Cargo output from another checkout. Keep verifier caches separate from PR writers. Remove only the job's own worktree without a global prune. Count selected head cases only when source parsing succeeds. Keep removal findings and report missing comparisons together. A skip cannot hide an empty head count. A failed head command still blocks the run. Omit the timing line on a failed base or branch pass. Compare units that listed successfully. Keep the main checkout path for both lists. Share run and error records across linked worktrees. Keep nested members without their own Git metadata in the workspace ledger. Resolve the executable for each list, including the base list. Check the current index each time. Ignore inherited pathspec settings in that query. Clean up the base checkout after an index timeout. |
| Test | [Invalid head and base lists, cleanup, linked tools and records, partial lists, fresh output, overlap, failed hook, offline registration and alias](runner/tests/ci_base.rs), [two active inventories](runner/src/checks/inventory_checkout.rs), [duplicate names, diagnostic text, counts and generated cases](runner/src/checks/test_integrity/tests.rs), [language test removal](runner/src/checks/test_lists.rs), [Git call count and index refresh](runner/src/git/tests.rs) |
| Last review | 2026-12-15 |

Use trusted temporary and scratch folders. A writer with the same permissions can replace files during the build.
Discard the worker after interruption. A new job cannot know whether an older worktree is still in use.
The count assumes accurate nextest output. A list cannot prove that a test ran or that every case appeared.

## T-07

| Field | Value |
| --- | --- |
| Paths | [Staged tree](runner/src/git/staged.rs), [verification](runner/src/commands/verify.rs) |
| Asset | The files selected by the pre-commit hook and the result of the check. |
| Attacker | A second writer changes the working files or stages a different version. |
| STRIDE | Tampering |
| Mitigation | Read the hook index. Use a private checkout for divergent files. Disable checkout hooks. Recheck the tree and head. Keep staged runs out of clean commit evidence. |
| Test | [CLI](runner/tests/first_run.rs), [Git cases](tools/probe_gate_reports.py) |
| Last review | 2026-12-14 |

A private copy shares Git objects. Use trusted local programs and a trusted temporary folder.
A forced stop can leave the folder behind. A matching checkout can expose ignored inputs.
Checks at the start and end can miss a temporary edit. A local pass cannot replace CI.

## T-08

| Field | Value |
| --- | --- |
| Paths | [CI status line](runner/src/commands/verify/step_results.rs), [merge reader](tools/THREATS.md#t-03) |
| Asset | The distinction between gate passes and reports. Unit names and finding details. |
| Attacker | A job emits private text or reports an advisory result as a pass. |
| STRIDE | Information disclosure and tampering |
| Mitigation | Read typed outcomes. Check the step ID format. Replace unit names and long IDs with positions. Omit the line if it cannot fit. Keep the saved gate unchanged. |
| Test | [Runner cases](runner/src/commands/verify/step_results.rs), [both CI paths](runner/tests/ci_base.rs), [record comparison](tools/test_ci_checkouts.py) |
| Last review | 2026-12-15 |

The configured step ID can appear in the job log. Keep private data out of IDs.
Positions count rows in this pass. They do not identify a unit across runs.
The line cannot authenticate a job or prove that a missing step ran.

## T-09

| Field | Value |
| --- | --- |
| Paths | [Runner upgrade](runner/src/config/project/runner_upgrade.rs), [trusted settings](runner/src/config/project/trusted.rs), [pin validation](runner/src/config/project/next_ci.rs) |
| Asset | The runner revision and binary that CI installs. |
| Attacker | A branch author substitutes an unreviewed archive, changes setup or applies part of an old proposal. |
| STRIDE | Tampering |
| Mitigation | Read pins from the merge base policy. Require the exact starting revision and new pins. Reject extra keys, partial changes and simultaneous proposals. Compare the generated workflows. |
| Test | [Two merges, stale base and rejected changes](runner/src/sync/tests/runner_upgrade.rs) |
| Last review | 2026-12-15 |

The old runner ignores the proposal. Review its values before merge.
A matching digest alone cannot establish who built the binary.

## T-10

| Field | Value |
| --- | --- |
| Paths | [Linux transfer trial](.github/workflows/build-reuse.yml), [measurement](tools/probe_build_reuse.py) |
| Asset | The identity of each measured build and its timing record. |
| Attacker | A contributor supplies a different binary or a stale result. |
| STRIDE | Tampering |
| Mitigation | Use disposable public workers with read access. Leave compiler cache settings out of the transfer control. Give the download step the job token. Match the run and attempt. Fetch the exact upload ID. Check the ZIP digest before reading its sole member. Compare the returned bytes with the original digest on the worker. Never run the downloaded file. Exclude trial artifacts from verification and release. |
| Test | [Revision, attempt and damaged file checks](tools/test_probe_build_reuse.py) |
| Last review | 2026-12-15 |

The trial runs branch code. Its numbers cannot authorize a build or a release.

## T-11

| Field | Value |
| --- | --- |
| Paths | [Linux compiler trial](.github/workflows/compiler-cache.yml), [cache probe](tools/probe_compiler_cache.py), [trial pin](tools/compiler-cache/harness/tools.toml), [install control](tools/probe_build_reuse.py) |
| Asset | The executable, its revision and the comparison between builds. |
| Attacker | A changed tool download or a stale compiler result can invalidate the trial. |
| STRIDE | Tampering |
| Mitigation | Verify the SHA-256 before extraction. Use a private socket and local cache on a disposable worker. Restore only that worker's archive. Supply no cache credentials. Compare each restored executable digest with a fresh control. Never publish or reuse trial output. |
| Test | [Hash mismatch, error and source controls](tools/test_probe_compiler_cache.py) |
| Last review | 2026-12-15 |

The trial runs branch code. Keep all trial inputs and outputs out of release jobs.
